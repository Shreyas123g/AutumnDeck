//! GPU-Accelerated Window Minimize & Restore Effects Engine (`Genie`, `Scale`, `Vortex`,
//! `PaperFold`, `CrtSnap`, `GlassDissolve`).
//!
//! 100% pure Win32 + Direct3D 11 + DirectComposition inside `AutumnDeck.exe`:
//! - ZERO XAML tapping (`AutumnXamlTap.dll` not required)
//! - ZERO Explorer/DWM DLL injection
//! - 0% idle CPU/GPU (worker thread blocks on channel & overlay stays hidden when idle)
//! - Multi-monitor & all 4 Dock edges (`Bottom`, `Top`, `Left`, `Right`) native support.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11InputLayout, ID3D11PixelShader, ID3D11RasterizerState, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_INDEX_BUFFER, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BIND_VERTEX_BUFFER, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE,
    D3D11_BLEND_OP_ADD, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL,
    D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_WRITE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_INPUT_ELEMENT_DESC,
    D3D11_INPUT_PER_VERTEX_DATA, D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RASTERIZER_DESC, D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_USAGE_IMMUTABLE, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_TRANSITIONS_FORCEDISABLED,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R32G32_FLOAT,
    DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateEventW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
    OpenProcess, OpenProcessToken, SetEvent, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LEFT, VK_LWIN, VK_RIGHT, VK_RWIN, VK_TAB,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetClassNameW, GetForegroundWindow, GetLastActivePopup, GetWindowLongW,
    GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow, IsIconic,
    IsWindow, IsWindowVisible, IsZoomed, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW,
    SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync, TranslateMessage, ASFW_ANY,
    GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, MSG, PM_REMOVE, QS_ALLINPUT, SHOW_WINDOW_CMD,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOWMAXIMIZED,
    WINDOWPLACEMENT, WNDCLASSW, WPF_RESTORETOMAXIMIZED, WS_CAPTION, WS_CHILD, WS_DISABLED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};

use crate::config::{AppConfig, MacDockEdge, WindowMinimizeFx};

const GRID_COLS: u32 = 44;
const GRID_ROWS: u32 = 30;
const PW_RENDERFULLCONTENT_FLAG: u32 = 0x0000_0002;
const MAX_CAPTURE_DIM: u32 = 960;
const MAX_CACHED_SNAPSHOTS: usize = 12;

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: windows::Win32::Graphics::Gdi::HDC, flags: u32) -> i32;
}

// ============================================================================
// Shared Pure Deformation Math (Used by Unit Tests AND Studio Live D2D Preview)
// ============================================================================

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, Debug)]
pub struct FxVertexEval {
    pub x: f32,
    pub y: f32,
    pub alpha: f32,
    pub shade: f32,
    pub glow: f32,
}

/// Evaluates the deformed screen/preview position `(x, y)` and visual multipliers for normalized
/// window UV `(u, v)` (`0..1` left-to-right, top-to-bottom) transitioning from `src` (`x0,y0,x1,y1`)
/// into `dst` (`x0,y0,x1,y1`) at normalized progress `p` (`0.0` = full window, `1.0` = inside icon).
#[allow(clippy::too_many_arguments)]
pub fn eval_fx_vertex(
    u: f32,
    v: f32,
    src: (f32, f32, f32, f32),
    dst: (f32, f32, f32, f32),
    p_raw: f32,
    intensity_raw: f32,
    fx: WindowMinimizeFx,
    edge: MacDockEdge,
) -> FxVertexEval {
    let p = p_raw.clamp(0.0, 1.0);
    let inten = intensity_raw.clamp(0.0, 1.0);
    let (sx0, sy0, sx1, sy1) = src;
    let (dx0, dy0, dx1, dy1) = dst;
    let sw = (sx1 - sx0).max(1.0);
    let sh = (sy1 - sy0).max(1.0);
    let dw = (dx1 - dx0).max(1.0);
    let dh = (dy1 - dy0).max(1.0);

    let ox = sx0 + u * sw;
    let oy = sy0 + v * sh;

    match fx {
        WindowMinimizeFx::Off => {
            let k = smoothstep(0.0, 1.0, p);
            FxVertexEval {
                x: ox + (dx0 + u * dw - ox) * k,
                y: oy + (dy0 + v * dh - oy) * k,
                alpha: 1.0 - k,
                shade: 1.0,
                glow: 0.0,
            }
        }
        WindowMinimizeFx::Genie => {
            // Canonicalize to a flow axis `along` (`0` = far edge, `1` = dock edge)
            // and perpendicular axis `cross` (`0..1`).
            let (along, cross, s_a0, s_a1, s_c0, s_c1, d_a0, d_a1, d_c0, d_c1, vert_flow) =
                match edge {
                    MacDockEdge::Bottom => (v, u, sy0, sy1, sx0, sx1, dy0, dy1, dx0, dx1, true),
                    MacDockEdge::Top => {
                        (1.0 - v, u, sy1, sy0, sx0, sx1, dy1, dy0, dx0, dx1, true)
                    }
                    MacDockEdge::Right => (u, v, sx0, sx1, sy0, sy1, dx0, dx1, dy0, dy1, false),
                    MacDockEdge::Left => {
                        (1.0 - u, v, sx1, sx0, sy0, sy1, dx1, dx0, dy0, dy1, false)
                    }
                };
            // Phase 1 (0..0.38): Bottom throat pinches quickly & crisply to exact Dock icon width
            let p_pinch = smoothstep(0.0, 0.38, p);
            // Phase 2 (0.16..1.0): Window glides smoothly down the hourglass neck into the icon
            let p_slide = smoothstep(0.16, 1.0, p);
            let slide_ease = p_slide * p_slide * (2.2 - 1.2 * p_slide);
            let near_ease = smoothstep(0.0, 0.42, p);

            // Along-axis coordinate slides from src_far..src_near into dst_near
            let far_now = s_a0 + (d_a1 - s_a0) * slide_ease;
            let near_now = s_a1 + (d_a1 - s_a1) * near_ease;
            let a_pos = far_now + (near_now - far_now) * along;

            // Normalized depth inside the funnel (`0` = top of funnel, `1` = icon throat)
            let denom = (d_a1 - s_a0).abs().max(1.0);
            let funnel_y = ((a_pos - s_a0).abs() / denom).clamp(0.0, 1.0);
            let curve_exp = 1.65 - 0.85 * inten; // higher intensity = deeper dramatic genie waist
            let s_curve = 0.5 - 0.5 * (std::f32::consts::PI * funnel_y.powf(curve_exp)).cos();
            let pinch_w = (s_curve * p_pinch).clamp(0.0, 1.0);

            let c_left = s_c0 + (d_c0 - s_c0) * pinch_w;
            let c_right = s_c1 + (d_c1 - s_c1) * pinch_w;
            let c_pos = c_left + (c_right - c_left) * cross;

            let (x, y) = if vert_flow { (c_pos, a_pos) } else { (a_pos, c_pos) };
            // Subtle 3D optical sheen along the curved pinch walls
            let wall_curve = (cross - 0.5).abs() * 2.0;
            let shade = 1.0 - 0.14 * pinch_w * (1.0 - wall_curve) + 0.10 * pinch_w * wall_curve;
            let alpha = (1.0 - smoothstep(0.84, 1.0, p)).clamp(0.0, 1.0);
            let _ = d_a0;
            FxVertexEval {
                x,
                y,
                alpha,
                shade: shade.clamp(0.75, 1.18),
                glow: 0.16 * pinch_w * wall_curve * (1.0 - p * 0.4),
            }
        }
        WindowMinimizeFx::Scale => {
            let e = smoothstep(0.0, 1.0, p);
            let pop = (p * std::f32::consts::PI).sin() * 0.08 * inten;
            let sc = (1.0 - e) * (1.0 + pop);
            let scx = sx0 + sw * 0.5;
            let scy = sy0 + sh * 0.5;
            let dcx = dx0 + dw * 0.5;
            let dcy = dy0 + dh * 0.5;
            let cx = scx + (dcx - scx) * e;
            let cy = scy + (dcy - scy) * e;
            let cur_w = dw + (sw - dw) * sc.max(0.0);
            let cur_h = dh + (sh - dh) * sc.max(0.0);
            FxVertexEval {
                x: cx + (u - 0.5) * cur_w,
                y: cy + (v - 0.5) * cur_h,
                alpha: (1.0 - smoothstep(0.76, 1.0, p)).clamp(0.0, 1.0),
                shade: 1.0,
                glow: 0.0,
            }
        }
        WindowMinimizeFx::Vortex => {
            let e = smoothstep(0.0, 1.0, p);
            let scx = sx0 + sw * 0.5;
            let scy = sy0 + sh * 0.5;
            let dcx = dx0 + dw * 0.5;
            let dcy = dy0 + dh * 0.5;
            let cx = scx + (dcx - scx) * e;
            let cy = scy + (dcy - scy) * e;

            let lx = (u - 0.5) * sw;
            let ly = (v - 0.5) * sh;
            let r_norm = (((u - 0.5) * 2.0).powi(2) + ((v - 0.5) * 2.0).powi(2))
                .sqrt()
                .min(1.42);
            let pull = smoothstep(0.0, 1.0, (p * 1.35 - r_norm * 0.25).clamp(0.0, 1.0));
            let scale = (1.0 - pull * 0.96).max(0.02);
            let swirl = (2.4 + 4.8 * inten) * pull * (1.15 - 0.45 * r_norm);
            let (sn, cs) = swirl.sin_cos();
            let rx = (lx * cs - ly * sn) * scale;
            let ry = (lx * sn + ly * cs) * scale;
            FxVertexEval {
                x: cx + rx,
                y: cy + ry,
                alpha: (1.0 - smoothstep(0.78, 1.0, p)).clamp(0.0, 1.0),
                shade: 0.92 + 0.16 * (1.0 - pull),
                glow: 0.32 * (p * std::f32::consts::PI).sin() * (0.4 + 0.6 * inten),
            }
        }
        WindowMinimizeFx::PaperFold => {
            let e = smoothstep(0.0, 1.0, p);
            let folds = (3.0 + (inten * 3.0).round()) as f32;
            let phase = v * folds;
            let seg = phase.fract();
            // Triangle wave 0..1..0 across each origami pleat
            let z_tri = if seg < 0.5 { seg * 2.0 } else { (1.0 - seg) * 2.0 };
            let fold_amt = smoothstep(0.0, 0.72, p) * (0.55 + 0.45 * inten);
            let z_depth = (z_tri - 0.5) * fold_amt;
            let persp = 1.0 / (1.0 + z_depth * 0.65);

            let scx = sx0 + sw * 0.5;
            let dcx = dx0 + dw * 0.5;
            let cx = scx + (dcx - scx) * e;
            let cur_w = (sw + (dw - sw) * e) * persp;

            let y_top = sy0 + (dy0 - sy0) * (e * e);
            let y_bot = sy1 + (dy1 - sy1) * smoothstep(0.0, 0.85, p);
            let cur_y = y_top + (y_bot - y_top) * v;

            // Directional fold facet lighting (alternating lit & shadowed origami planes)
            let is_front_facet = seg < 0.5;
            let shade = if is_front_facet {
                1.0 + 0.14 * fold_amt
            } else {
                1.0 - 0.28 * fold_amt
            };
            FxVertexEval {
                x: cx + (u - 0.5) * cur_w,
                y: cur_y,
                alpha: (1.0 - smoothstep(0.82, 1.0, p)).clamp(0.0, 1.0),
                shade: shade.clamp(0.55, 1.22),
                glow: 0.0,
            }
        }
        WindowMinimizeFx::CrtSnap => {
            let scx = sx0 + sw * 0.5;
            let scy = sy0 + sh * 0.5;
            let dcx = dx0 + dw * 0.5;
            let dcy = dy0 + dh * 0.5;

            let p_vert = smoothstep(0.0, 0.46, p);
            let p_horiz = smoothstep(0.40, 0.76, p);
            let p_zip = smoothstep(0.66, 1.0, p);

            let cur_h = (sh * (1.0 - p_vert)).max(3.0);
            let cur_w = (sw * (1.0 - p_horiz)).max(5.0);
            let cx = scx + (dcx - scx) * p_zip;
            let cy = scy + (dcy - scy) * (p_zip * p_zip);
            let flash = (smoothstep(0.22, 0.52, p) * (1.0 - smoothstep(0.75, 1.0, p)))
                * (0.45 + 0.55 * inten);
            FxVertexEval {
                x: cx + (u - 0.5) * cur_w,
                y: cy + (v - 0.5) * cur_h,
                alpha: (1.0 - smoothstep(0.84, 1.0, p)).clamp(0.0, 1.0),
                shade: 1.0 + flash * 0.6,
                glow: flash,
            }
        }
        WindowMinimizeFx::GlassDissolve => {
            // Smooth wave pulling vertices slightly toward dock icon with subtle tile dispersion
            let along = match edge {
                MacDockEdge::Bottom => v,
                MacDockEdge::Top => 1.0 - v,
                MacDockEdge::Right => u,
                MacDockEdge::Left => 1.0 - u,
            };
            let local_p = smoothstep(0.0, 1.0, (p * 1.55 - (1.0 - along) * 0.55).clamp(0.0, 1.0));
            let dcx = dx0 + dw * 0.5;
            let dcy = dy0 + dh * 0.5;
            let spread = (0.35 + 0.65 * inten) * local_p * local_p;
            let x = ox + (dcx - ox) * spread * 0.88;
            let y = oy + (dcy - oy) * spread * 0.88;
            FxVertexEval {
                x,
                y,
                alpha: (1.0 - smoothstep(0.32, 0.96, local_p)).clamp(0.0, 1.0),
                shade: 1.0 + 0.14 * local_p,
                glow: 0.35 * local_p * (1.0 - local_p),
            }
        }
    }
}

// ============================================================================
// HLSL Shader (Vertex Mesh Deformation + Per-Effect Shading & Premult Alpha)
// ============================================================================

const WINDOW_FX_HLSL: &str = r#"
cbuffer FxParams : register(b0) {
    float4 src_rect;      // (x0, y0, x1, y1) normalized 0..1 on monitor overlay
    float4 dst_rect;      // (x0, y0, x1, y1) normalized 0..1 on monitor overlay
    float4 params0;       // x = progress (0..1), y = intensity (0..1), z = fx_id, w = edge_id
    float4 params1;       // x = aspect (w/h), y = is_demo, z = 0, w = 0
};

Texture2D win_tex : register(t0);
SamplerState lin_samp : register(s0);

struct VSIn {
    float2 uv : TEXCOORD0;
};

struct VSOut {
    float4 pos   : SV_POSITION;
    float2 uv    : TEXCOORD0;
    float4 fx    : TEXCOORD1; // x = alpha, y = shade, z = glow, w = clip_dist (negative = clip past dock edge)
};

static const float PI = 3.14159265359;

float sstep(float e0, float e1, float x) {
    float t = saturate((x - e0) / max(e1 - e0, 1e-5));
    return t * t * (3.0 - 2.0 * t);
}

VSOut vs_main(VSIn inp) {
    VSOut o;
    float u = inp.uv.x;
    float v = inp.uv.y;
    float p = saturate(params0.x);
    float inten = saturate(params0.y);
    int fx_id = (int)(params0.z + 0.5);
    int edge_id = (int)(params0.w + 0.5);

    float sx0 = src_rect.x, sy0 = src_rect.y, sx1 = src_rect.z, sy1 = src_rect.w;
    float dx0 = dst_rect.x, dy0 = dst_rect.y, dx1 = dst_rect.z, dy1 = dst_rect.w;
    float sw = max(sx1 - sx0, 1e-4);
    float sh = max(sy1 - sy0, 1e-4);
    float dw = max(dx1 - dx0, 1e-4);
    float dh = max(dy1 - dy0, 1e-4);

    float ox = sx0 + u * sw;
    float oy = sy0 + v * sh;
    float x = ox;
    float y = oy;
    float alpha = 1.0;
    float shade = 1.0;
    float glow = 0.0;
    float clip_d = 1.0;

    if (fx_id == 1) {
        // GENIE (macOS curved S-curve funnel into Dock icon)
        float along, cross_u;
        float s_a0, s_a1, s_c0, s_c1, d_a1, d_c0, d_c1;
        bool vert_flow;
        if (edge_id == 0) { // Bottom
            along = v; cross_u = u; s_a0 = sy0; s_a1 = sy1; s_c0 = sx0; s_c1 = sx1;
            d_a1 = dy1; d_c0 = dx0; d_c1 = dx1; vert_flow = true;
        } else if (edge_id == 1) { // Top
            along = 1.0 - v; cross_u = u; s_a0 = sy1; s_a1 = sy0; s_c0 = sx0; s_c1 = sx1;
            d_a1 = dy0; d_c0 = dx0; d_c1 = dx1; vert_flow = true;
        } else if (edge_id == 3) { // Right
            along = u; cross_u = v; s_a0 = sx0; s_a1 = sx1; s_c0 = sy0; s_c1 = sy1;
            d_a1 = dx1; d_c0 = dy0; d_c1 = dy1; vert_flow = false;
        } else { // Left
            along = 1.0 - u; cross_u = v; s_a0 = sx1; s_a1 = sx0; s_c0 = sy0; s_c1 = sy1;
            d_a1 = dx0; d_c0 = dy0; d_c1 = dy1; vert_flow = false;
        }

        float p_pinch = sstep(0.0, 0.38, p);
        float p_slide = sstep(0.16, 1.0, p);
        float slide_ease = p_slide * p_slide * (2.2 - 1.2 * p_slide);
        float near_ease = sstep(0.0, 0.42, p);

        float far_now = lerp(s_a0, d_a1, slide_ease);
        float near_now = lerp(s_a1, d_a1, near_ease);
        float a_pos = lerp(far_now, near_now, along);

        float denom = max(abs(d_a1 - s_a0), 1e-4);
        float funnel_y = saturate(abs(a_pos - s_a0) / denom);
        float curve_exp = 1.65 - 0.85 * inten;
        float s_curve = 0.5 - 0.5 * cos(PI * pow(funnel_y, curve_exp));
        float pinch_w = saturate(s_curve * p_pinch);

        float c_left = lerp(s_c0, d_c0, pinch_w);
        float c_right = lerp(s_c1, d_c1, pinch_w);
        float c_pos = lerp(c_left, c_right, cross_u);

        x = vert_flow ? c_pos : a_pos;
        y = vert_flow ? a_pos : c_pos;

        float wall = abs(cross_u - 0.5) * 2.0;
        shade = clamp(1.0 - 0.10 * pinch_w * (1.0 - wall) + 0.09 * pinch_w * wall, 0.82, 1.15);
        glow = 0.14 * pinch_w * wall * (1.0 - p * 0.35);
        alpha = 1.0 - sstep(0.84, 1.0, p);
        // Cleanly clip right as pixels dive into the Dock icon midline (never spill below the Dock)
        if (edge_id == 0) clip_d = (dy0 + dh * 0.55) - y;
        else if (edge_id == 1) clip_d = y - (dy1 - dh * 0.55);
        else if (edge_id == 3) clip_d = (dx0 + dw * 0.55) - x;
        else clip_d = x - (dx1 - dw * 0.55);
    } else if (fx_id == 2) {
        // SCALE (Crisp macOS elastic zoom straight into icon)
        float e = sstep(0.0, 1.0, p);
        float pop = sin(p * PI) * 0.08 * inten;
        float sc = max((1.0 - e) * (1.0 + pop), 0.0);
        float cx = lerp(sx0 + sw * 0.5, dx0 + dw * 0.5, e);
        float cy = lerp(sy0 + sh * 0.5, dy0 + dh * 0.5, e);
        x = cx + (u - 0.5) * lerp(dw, sw, sc);
        y = cy + (v - 0.5) * lerp(dh, sh, sc);
        alpha = 1.0 - sstep(0.76, 1.0, p);
    } else if (fx_id == 3) {
        // VORTEX (Swirl gravity portal into Dock icon)
        float e = sstep(0.0, 1.0, p);
        float cx = lerp(sx0 + sw * 0.5, dx0 + dw * 0.5, e);
        float cy = lerp(sy0 + sh * 0.5, dy0 + dh * 0.5, e);
        float aspect = max(params1.x, 0.25);
        float lx = (u - 0.5) * sw * aspect;
        float ly = (v - 0.5) * sh;
        float r_norm = min(length(float2((u - 0.5) * 2.0, (v - 0.5) * 2.0)), 1.42);
        float pull = sstep(0.0, 1.0, saturate(p * 1.35 - r_norm * 0.25));
        float scale = max(1.0 - pull * 0.96, 0.02);
        float swirl = (2.4 + 4.8 * inten) * pull * (1.15 - 0.45 * r_norm);
        float sn = sin(swirl), cs = cos(swirl);
        float rx = (lx * cs - ly * sn) * scale / aspect;
        float ry = (lx * sn + ly * cs) * scale;
        x = cx + rx;
        y = cy + ry;
        shade = 0.92 + 0.16 * (1.0 - pull);
        glow = 0.34 * sin(p * PI) * (0.4 + 0.6 * inten);
        alpha = 1.0 - sstep(0.78, 1.0, p);
    } else if (fx_id == 4) {
        // PAPER FOLD (3D origami accordion pleats with directional facet shading)
        float e = sstep(0.0, 1.0, p);
        float folds = 3.0 + round(inten * 3.0);
        float seg = frac(v * folds);
        float z_tri = (seg < 0.5) ? (seg * 2.0) : ((1.0 - seg) * 2.0);
        float fold_amt = sstep(0.0, 0.72, p) * (0.55 + 0.45 * inten);
        float z_depth = (z_tri - 0.5) * fold_amt;
        float persp = 1.0 / (1.0 + z_depth * 0.65);
        float cx = lerp(sx0 + sw * 0.5, dx0 + dw * 0.5, e);
        float cur_w = lerp(sw, dw, e) * persp;
        float y_top = lerp(sy0, dy0, e * e);
        float y_bot = lerp(sy1, dy1, sstep(0.0, 0.85, p));
        x = cx + (u - 0.5) * cur_w;
        y = lerp(y_top, y_bot, v);
        shade = (seg < 0.5) ? (1.0 + 0.14 * fold_amt) : (1.0 - 0.30 * fold_amt);
        alpha = 1.0 - sstep(0.82, 1.0, p);
    } else if (fx_id == 5) {
        // CRT SNAP (Glowing horizontal TV beam collapsing into a spark that zips to icon)
        float p_vert = sstep(0.0, 0.46, p);
        float p_horiz = sstep(0.40, 0.76, p);
        float p_zip = sstep(0.66, 1.0, p);
        float cur_h = max(sh * (1.0 - p_vert), 0.004);
        float cur_w = max(sw * (1.0 - p_horiz), 0.005);
        float cx = lerp(sx0 + sw * 0.5, dx0 + dw * 0.5, p_zip);
        float cy = lerp(sy0 + sh * 0.5, dy0 + dh * 0.5, p_zip * p_zip);
        x = cx + (u - 0.5) * cur_w;
        y = cy + (v - 0.5) * cur_h;
        float flash = sstep(0.22, 0.52, p) * (1.0 - sstep(0.75, 1.0, p)) * (0.45 + 0.55 * inten);
        shade = 1.0 + flash * 0.75;
        glow = flash;
        alpha = 1.0 - sstep(0.84, 1.0, p);
    } else {
        // GLASS DISSOLVE (Frosted vapor drift wave into Dock icon)
        float along = (edge_id == 0) ? v : ((edge_id == 1) ? (1.0 - v) : ((edge_id == 3) ? u : (1.0 - u)));
        float lp = sstep(0.0, 1.0, saturate(p * 1.55 - (1.0 - along) * 0.55));
        float spread = (0.35 + 0.65 * inten) * lp * lp;
        x = lerp(ox, dx0 + dw * 0.5, spread * 0.88);
        y = lerp(oy, dy0 + dh * 0.5, spread * 0.88);
        shade = 1.0 + 0.14 * lp;
        glow = 0.40 * lp * (1.0 - lp);
        alpha = 1.0 - sstep(0.32, 0.96, lp);
    }

    // Convert normalized screen coordinates (0..1, top-down) to NDC (-1..+1, bottom-up)
    o.pos = float4(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = float2(u, v);
    o.fx = float4(saturate(alpha), shade, glow, clip_d);
    return o;
}

float hash21(float2 p) {
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}

float4 ps_main(VSOut inp) : SV_TARGET {
    if (inp.fx.w < -0.002) {
        discard;
    }
    int fx_id = (int)(params0.z + 0.5);
    float p = saturate(params0.x);
    float inten = saturate(params0.y);
    int edge_id = (int)(params0.w + 0.5);

    float4 tex = win_tex.Sample(lin_samp, inp.uv);
    float a = inp.fx.x * saturate(tex.a);
    float3 col = tex.rgb * inp.fx.y;

    // Subtle per-effect optical accents
    if (fx_id == 1) {
        // Soft curved optical edge highlight on Genie funnel
        col += float3(0.78, 0.88, 1.0) * inp.fx.z;
    } else if (fx_id == 3) {
        // Warm-cyan portal rim glow during Vortex swirl
        float r = length(inp.uv - 0.5) * 2.0;
        col += lerp(float3(0.42, 0.82, 1.0), float3(1.0, 0.72, 0.34), saturate(r)) * inp.fx.z * 0.55;
    } else if (fx_id == 5) {
        // Luminous white-cyan CRT beam flash
        col = lerp(col, float3(0.88, 0.97, 1.0), saturate(inp.fx.z * 0.85));
    } else if (fx_id == 6) {
        // Frosted mosaic tile dissolve wave
        float2 cell = floor(inp.uv * float2(20.0, 13.0));
        float rnd = hash21(cell);
        float along = (edge_id == 0) ? inp.uv.y : ((edge_id == 1) ? (1.0 - inp.uv.y) : ((edge_id == 3) ? inp.uv.x : (1.0 - inp.uv.x)));
        float wave = p * 1.55 - (1.0 - along) * 0.55 - rnd * (0.22 + 0.25 * inten);
        float tile_a = 1.0 - sstep(0.05, 0.62, wave);
        float edge_glow = sstep(0.0, 0.28, wave) * (1.0 - sstep(0.28, 0.62, wave));
        col += float3(0.86, 0.92, 1.0) * edge_glow * 0.55;
        a *= tile_a;
    }

    // Soft feathered 1.5px border anti-alias around window perimeter
    float2 bdist = min(inp.uv, 1.0 - inp.uv);
    float edge_aa = saturate(min(bdist.x, bdist.y) * 90.0);
    a *= edge_aa;

    // Output premultiplied BGRA for DirectComposition DXGI_ALPHA_MODE_PREMULTIPLIED
    return float4(saturate(col) * a, saturate(a));
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct FxVertex {
    u: f32,
    v: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FxConstBuf {
    src_rect: [f32; 4],
    dst_rect: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
}

#[derive(Clone)]
struct CapturedFrame {
    w: u32,
    h: u32,
    bgra: Vec<u8>,
}

enum FxCommand {
    Minimize {
        hwnd: isize,
        pre_src_rc: Option<RECT>,
        icon_rect: RECT,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
        do_minimize: bool,
    },
    Restore {
        hwnd: isize,
        icon_rect: RECT,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
    },
    WarmSnapshot {
        hwnd: isize,
    },
    CancelNativeBurst,
    Demo {
        studio_hwnd: isize,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
    },
    Shutdown,
}

struct WakeEvent(isize);

impl WakeEvent {
    fn new() -> Self {
        let h = unsafe { CreateEventW(None, false, false, PCWSTR::null()).unwrap_or_default() };
        Self(h.0 as isize)
    }

    fn signal(&self) {
        if self.0 != 0 {
            unsafe {
                let _ = SetEvent(HANDLE(self.0 as *mut c_void));
            }
        }
    }

    fn raw_handle(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }
}

impl Drop for WakeEvent {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.0 as *mut c_void));
            }
            self.0 = 0;
        }
    }
}

#[derive(Clone)]
struct FxTx {
    tx: Sender<FxCommand>,
    wake: Arc<WakeEvent>,
}

impl FxTx {
    fn send(&self, cmd: FxCommand) -> Result<(), mpsc::SendError<FxCommand>> {
        let res = self.tx.send(cmd);
        self.wake.signal();
        res
    }
}

static WORKER_TX: OnceLock<Mutex<Option<FxTx>>> = OnceLock::new();
static RECENT_DOCK_MINIMIZE_FX: OnceLock<Mutex<HashMap<isize, Instant>>> = OnceLock::new();
static LAST_ONSCREEN_RECTS: OnceLock<Mutex<HashMap<isize, RECT>>> = OnceLock::new();
static LAST_WARM_CAPTURE: OnceLock<Mutex<HashMap<isize, Instant>>> = OnceLock::new();
static RECENT_NATIVE_MIN_BURST: OnceLock<Mutex<VecDeque<(isize, Instant)>>> = OnceLock::new();
static SUPPRESS_NATIVE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static LAST_VIRTUAL_DESKTOP_GUID: OnceLock<Mutex<Option<[u8; 16]>>> = OnceLock::new();
static LAST_WINDOW_DESKTOP_GUID: OnceLock<Mutex<HashMap<isize, [u8; 16]>>> = OnceLock::new();

thread_local! {
    static VDM_TLS: RefCell<Option<IVirtualDesktopManager>> = const { RefCell::new(None) };
}

fn clear_thread_vdm() {
    VDM_TLS.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = None;
        }
    });
}

fn last_virtual_desktop_lock() -> &'static Mutex<Option<[u8; 16]>> {
    LAST_VIRTUAL_DESKTOP_GUID.get_or_init(|| Mutex::new(None))
}

fn last_window_desktop_map() -> &'static Mutex<HashMap<isize, [u8; 16]>> {
    LAST_WINDOW_DESKTOP_GUID.get_or_init(|| Mutex::new(HashMap::new()))
}

fn read_current_virtual_desktop_guid() -> Option<[u8; 16]> {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops"),
            None,
            KEY_READ,
            &mut hk,
        )
        .is_err()
        {
            return None;
        }
        let mut typ = REG_BINARY;
        let mut buf = [0u8; 16];
        let mut len = buf.len() as u32;
        let ok = RegQueryValueExW(
            hk,
            w!("CurrentVirtualDesktop"),
            None,
            Some(&mut typ),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
        .is_ok();
        let _ = RegCloseKey(hk);
        if ok && len == 16 && buf.iter().any(|&b| b != 0) {
            Some(buf)
        } else {
            None
        }
    }
}

/// Pure helper for virtual-desktop switch transition tracking (unit-testable).
fn update_tracked_virtual_desktop(
    slot: &mut Option<[u8; 16]>,
    cur: Option<[u8; 16]>,
) -> bool {
    let Some(cur_guid) = cur else {
        return false;
    };
    let changed = match *slot {
        Some(prev) => prev != cur_guid,
        None => false,
    };
    *slot = Some(cur_guid);
    changed
}

/// Polls Windows' active Virtual Desktop GUID (`HKCU\...\VirtualDesktops\CurrentVirtualDesktop`).
/// Whenever the user switches Virtual Desktops (via `Win+Ctrl+Left/Right`, touchpad 4-finger swipe,
/// or Task View), suppresses native Genie animations for 1.2s and cancels any in-flight native FX
/// so games/apps auto-minimizing on the old desktop never hijack the new desktop!
pub fn poll_virtual_desktop_change() -> bool {
    let cur = read_current_virtual_desktop_guid();
    let changed = if let Ok(mut guard) = last_virtual_desktop_lock().lock() {
        update_tracked_virtual_desktop(&mut guard, cur)
    } else {
        false
    };
    if changed {
        suppress_native_fx_for_ms(1200);
    }
    changed
}

/// Records the Virtual Desktop GUID on which `hwnd` was visibly active.
fn record_window_desktop_guid(hwnd_key: isize, cur_guid: Option<[u8; 16]>) {
    let Some(guid) = cur_guid else {
        return;
    };
    if let Ok(mut map) = last_window_desktop_map().lock() {
        if map.len() > 256 {
            map.clear();
        }
        map.insert(hwnd_key, guid);
    }
}

fn is_window_from_other_tracked_desktop(hwnd_key: isize, cur_guid: Option<[u8; 16]>) -> bool {
    let Some(cur) = cur_guid else {
        return false;
    };
    if let Ok(map) = last_window_desktop_map().lock() {
        if let Some(&seen) = map.get(&hwnd_key) {
            return seen != cur;
        }
    }
    false
}

/// Returns `true` when DWM has cloaked `hwnd` (e.g. Shell-cloaked window on an inactive Virtual Desktop).
pub(crate) fn is_window_cloaked(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let mut cloaked: u32 = 0;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32) as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

/// Queries Windows' documented `IVirtualDesktopManager::IsWindowOnCurrentVirtualDesktop`.
/// Returns `Some(true)` if confirmed on the current desktop, `Some(false)` if confirmed on
/// another Virtual Desktop (even when minimized!), or `None` if COM/UIPI prevented lookup
/// (for example on elevated anti-cheat games like Genshin Impact).
fn query_vdm_on_current_desktop(hwnd: HWND) -> Option<bool> {
    if hwnd.0.is_null() {
        return None;
    }
    // Clone the COM interface pointer and drop the RefCell borrow BEFORE calling
    // `IsWindowOnCurrentVirtualDesktop`, because STA COM calls can re-entrantly pump
    // WinEvents back into `win_event_proc` on the same thread!
    let vdm = VDM_TLS.with(|cell| {
        let mut opt = cell.try_borrow_mut().ok()?;
        if opt.is_none() {
            let created: Result<IVirtualDesktopManager, _> = unsafe {
                CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER)
            };
            if let Ok(v) = created {
                *opt = Some(v);
            }
        }
        opt.clone()
    })?;
    unsafe { vdm.IsWindowOnCurrentVirtualDesktop(hwnd).ok().map(|b| b.as_bool()) }
}

/// Pure decision helper combining DWM cloak, `IVirtualDesktopManager`, and per-HWND registry tracking.
fn classify_window_off_current_desktop(
    cloaked: bool,
    vdm_on_current: Option<bool>,
    tracked_on_other_desktop: bool,
) -> bool {
    if cloaked {
        return true;
    }
    match vdm_on_current {
        Some(false) => true,
        Some(true) => false,
        None => tracked_on_other_desktop,
    }
}

/// Returns `true` if `hwnd` is cloaked or belongs to another Virtual Desktop and therefore
/// must NEVER trigger a minimize/restore animation on the user's currently active desktop.
pub(crate) fn is_window_off_current_virtual_desktop(hwnd: HWND) -> bool {
    let cloaked = is_window_cloaked(hwnd);
    if cloaked {
        return true;
    }
    let vdm = query_vdm_on_current_desktop(hwnd);
    let tracked_other = if vdm.is_none() {
        let cur = read_current_virtual_desktop_guid();
        is_window_from_other_tracked_desktop(hwnd.0 as isize, cur)
    } else {
        false
    };
    classify_window_off_current_desktop(cloaked, vdm, tracked_other)
}

fn is_virtual_desktop_switch_active() -> bool {
    unsafe {
        let win_down = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;
        if win_down {
            let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let left_right = (GetAsyncKeyState(VK_LEFT.0 as i32) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(VK_RIGHT.0 as i32) as u16 & 0x8000) != 0;
            let tab_down = (GetAsyncKeyState(VK_TAB.0 as i32) as u16 & 0x8000) != 0;
            if (ctrl_down && left_right) || tab_down {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            let mut buf = [0u16; 64];
            let len = GetClassNameW(fg, &mut buf).max(0) as usize;
            if len > 0 {
                let cls = String::from_utf16_lossy(&buf[..len]);
                if matches!(
                    cls.as_str(),
                    "MultitaskingViewFrame"
                        | "XamlExplorerHostIslandWindow"
                        | "TaskListThumbnailWnd"
                        | "ForegroundStaging"
                ) {
                    return true;
                }
            }
        }
        false
    }
}

/// Pure helper distinguishing exclusive/borderless fullscreen games (which have no titlebar
/// minimize button and only fire `EVENT_SYSTEM_MINIMIZESTART` on automatic focus loss like
/// Alt+Tab or Virtual Desktop switch) from normal desktop/maximized apps.
fn classify_captionless_fullscreen_game(
    src_rc: RECT,
    mon_rc: RECT,
    style: u32,
    restores_to_maximized: bool,
) -> bool {
    let covers_monitor = src_rc.left <= mon_rc.left + 2
        && src_rc.top <= mon_rc.top + 2
        && src_rc.right >= mon_rc.right - 2
        && src_rc.bottom >= mon_rc.bottom - 2;
    if !covers_monitor {
        return false;
    }
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    let has_thickframe = (style & WS_THICKFRAME.0) != 0;
    !has_caption && !has_thickframe && !restores_to_maximized
}

fn is_captionless_fullscreen_game_window(hwnd: HWND, src_rc: RECT, mon_rc: RECT) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let mut wp = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let restores_max = IsZoomed(hwnd).as_bool()
            || (GetWindowPlacement(hwnd, &mut wp).is_ok()
                && (wp.flags.0 & WPF_RESTORETOMAXIMIZED.0) != 0);
        classify_captionless_fullscreen_game(src_rc, mon_rc, style, restores_max)
    }
}

/// Fast early filter invoked directly from `EVENT_SYSTEM_MINIMIZESTART` before posting
/// `WM_APP_WIN_MIN_FX` to the main thread.
pub fn should_skip_native_minimize_early(hwnd: HWND) -> bool {
    if poll_virtual_desktop_change() || is_virtual_desktop_switch_active() {
        suppress_native_fx_for_ms(1200);
        return true;
    }
    if is_native_fx_suppressed() || is_window_off_current_virtual_desktop(hwnd) {
        return true;
    }
    false
}
static OVERLAY_VISIBLE: AtomicBool = AtomicBool::new(false);
static OWN_ELEVATED_CACHE: OnceLock<bool> = OnceLock::new();

fn recent_native_burst_queue() -> &'static Mutex<VecDeque<(isize, Instant)>> {
    RECENT_NATIVE_MIN_BURST.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Suppresses native `EVENT_SYSTEM_MINIMIZESTART` GPU animations for `ms` milliseconds
/// (e.g. during `Win+D` / Show Desktop so multiple minimizing windows never queue chaotic overlays).
pub fn suppress_native_fx_for_ms(ms: u64) {
    let now = unsafe { GetTickCount64() };
    let until = now.saturating_add(ms);
    let _ = SUPPRESS_NATIVE_UNTIL_MS.fetch_max(until, Ordering::AcqRel);
    if let Some(lock) = WORKER_TX.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(FxCommand::CancelNativeBurst);
            }
        }
    }
}

#[inline]
fn is_native_fx_suppressed() -> bool {
    let until = SUPPRESS_NATIVE_UNTIL_MS.load(Ordering::Acquire);
    if until == 0 {
        return false;
    }
    unsafe { GetTickCount64() < until }
}

fn is_win_show_desktop_keys_held() -> bool {
    unsafe {
        let win_down = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;
        if !win_down {
            return false;
        }
        let d_down = (GetAsyncKeyState(0x44) as u16 & 0x8000) != 0; // 'D'
        let m_down = (GetAsyncKeyState(0x4D) as u16 & 0x8000) != 0; // 'M'
        d_down || m_down
    }
}

fn is_desktop_shell_foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 48];
        let len = GetClassNameW(fg, &mut buf).max(0) as usize;
        if len == 0 {
            return false;
        }
        matches!(
            String::from_utf16_lossy(&buf[..len]).as_str(),
            "Progman" | "WorkerW"
        )
    }
}

/// Pure burst-detector helper: returns `true` if `>= 2` distinct windows fired native minimize
/// within 160ms (the signature of `Win+D` Show Desktop / `Win+M` Minimize All).
fn record_native_minimize_and_check_burst(hwnd_key: isize, now: Instant) -> bool {
    let Ok(mut q) = recent_native_burst_queue().lock() else {
        return false;
    };
    while let Some(&(_, t)) = q.front() {
        if now.duration_since(t) > Duration::from_millis(160) {
            q.pop_front();
        } else {
            break;
        }
    }
    if !q.iter().any(|&(h, _)| h == hwnd_key) {
        q.push_back((hwnd_key, now));
    }
    q.len() >= 2
}

fn recent_minimize_fx_map() -> &'static Mutex<HashMap<isize, Instant>> {
    RECENT_DOCK_MINIMIZE_FX.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_onscreen_rects_map() -> &'static Mutex<HashMap<isize, RECT>> {
    LAST_ONSCREEN_RECTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_warm_capture_map() -> &'static Mutex<HashMap<isize, Instant>> {
    LAST_WARM_CAPTURE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Returns `true` if the current `AutumnDeck.exe` process is running elevated (Administrator).
pub fn is_current_process_elevated() -> bool {
    *OWN_ELEVATED_CACHE.get_or_init(|| unsafe {
        let mut tok = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            tok,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION) as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(tok);
        ok && elev.TokenIsElevated != 0
    })
}

/// Returns `true` when `hwnd` belongs to an elevated / higher-integrity process (such as
/// Task Manager, Registry Editor, Device Manager, Admin Terminal, or UAC installers) that
/// Windows UIPI protects from cross-process `ShowWindowAsync` / `PostMessageW` calls by a
/// standard-user (Medium-integrity) AutumnDeck process.
///
/// Always returns `false` if AutumnDeck itself is running elevated (Administrator), or for our own
/// process's windows.
pub fn is_window_uipi_protected(hwnd: HWND) -> bool {
    if hwnd.0.is_null() || is_current_process_elevated() {
        return false;
    }
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            // Access denied opening limited query handle => PPL / SYSTEM / higher integrity
            return true;
        };
        let mut tok = HANDLE::default();
        if OpenProcessToken(hproc, TOKEN_QUERY, &mut tok).is_err() {
            let _ = CloseHandle(hproc);
            // Access denied inspecting process token => higher integrity / elevated
            return true;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            tok,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION) as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(tok);
        let _ = CloseHandle(hproc);
        ok && elev.TokenIsElevated != 0
    }
}

fn mark_dock_initiated_minimize_fx(hwnd: HWND) {
    if let Ok(mut map) = recent_minimize_fx_map().lock() {
        let now = Instant::now();
        map.retain(|_, t| now.duration_since(*t) < Duration::from_millis(650));
        map.insert(hwnd.0 as isize, now);
    }
}

fn was_recently_dock_minimized(hwnd: HWND) -> bool {
    if let Ok(mut map) = recent_minimize_fx_map().lock() {
        let now = Instant::now();
        map.retain(|_, t| now.duration_since(*t) < Duration::from_millis(650));
        map.contains_key(&(hwnd.0 as isize))
    } else {
        false
    }
}

#[inline]
pub(crate) fn rect_is_valid_onscreen(rc: RECT) -> bool {
    (rc.right - rc.left) >= 64
        && (rc.bottom - rc.top) >= 48
        && rc.left > -10_000
        && rc.top > -10_000
        && rc.right > -10_000
        && rc.bottom > -10_000
}

/// Records `hwnd`'s live onscreen rectangle if it is currently visible and non-minimized.
pub fn note_window_rect_if_visible(hwnd: HWND) -> Option<RECT> {
    let rc = visible_window_rect(hwnd)?;
    if let Ok(mut map) = last_onscreen_rects_map().lock() {
        if map.len() >= 64 {
            map.retain(|&k, _| unsafe { IsWindow(Some(HWND(k as *mut c_void))).as_bool() });
            if map.len() >= 64 {
                map.clear();
            }
        }
        map.insert(hwnd.0 as isize, rc);
    }
    Some(rc)
}

/// Returns the most recently observed valid onscreen rectangle for `hwnd`, if any.
pub fn last_known_window_rect(hwnd: HWND) -> Option<RECT> {
    if hwnd.0.is_null() {
        return None;
    }
    last_onscreen_rects_map()
        .lock()
        .ok()?
        .get(&(hwnd.0 as isize))
        .copied()
        .filter(|&rc| rect_is_valid_onscreen(rc))
}

/// Called from `EVENT_SYSTEM_FOREGROUND` / `EVENT_SYSTEM_MOVESIZEEND` so native titlebar `—`
/// minimize clicks always have both the exact pre-minimize onscreen rect AND a live snapshot even
/// when Windows marks `IsIconic(hwnd)` before the async `EVENT_SYSTEM_MINIMIZESTART` hook arrives.
pub fn track_active_window(hwnd: HWND, cfg: &AppConfig) {
    // Always detect Virtual Desktop switches (even when landing on an empty desktop!)
    // so auto-minimizing fullscreen games on the previous desktop never trigger Genie FX.
    if poll_virtual_desktop_change() || is_virtual_desktop_switch_active() {
        suppress_native_fx_for_ms(1200);
        return;
    }
    if hwnd.0.is_null() {
        return;
    }
    if is_window_cloaked(hwnd) {
        return;
    }
    let Some(rc) = note_window_rect_if_visible(hwnd) else {
        return;
    };
    if !is_window_fx_eligible(hwnd) {
        return;
    }
    record_window_desktop_guid(hwnd.0 as isize, read_current_virtual_desktop_guid());
    if !cfg.dock_active_enabled()
        || cfg.dock_win_fx == WindowMinimizeFx::Off
        || !cfg.dock_win_fx_on_minimize
        || !cfg.dock_win_fx_hook_native
    {
        return;
    }
    if cfg.game_mode_pause {
        let (mon_rc, _) = monitor_rect_for_point_or_hwnd(
            hwnd,
            POINT {
                x: (rc.left + rc.right) / 2,
                y: (rc.top + rc.bottom) / 2,
            },
        );
        if crate::taskbar_hide::is_fullscreen_game_on_monitor(mon_rc) {
            return;
        }
    }
    let should_warm = if let Ok(mut map) = last_warm_capture_map().lock() {
        let now = Instant::now();
        map.retain(|_, t| now.duration_since(*t) < Duration::from_secs(60));
        let key = hwnd.0 as isize;
        let ok = map
            .get(&key)
            .map(|t| now.duration_since(*t) >= Duration::from_millis(450))
            .unwrap_or(true);
        if ok {
            map.insert(key, now);
        }
        ok
    } else {
        false
    };
    if should_warm {
        if let Some(tx) = ensure_worker_tx() {
            let _ = tx.send(FxCommand::WarmSnapshot {
                hwnd: hwnd.0 as isize,
            });
        }
    }
}

fn ensure_worker_tx() -> Option<FxTx> {
    let lock = WORKER_TX.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    if let Some(ref tx) = *guard {
        return Some(tx.clone());
    }
    let (tx, rx) = mpsc::channel::<FxCommand>();
    let wake = Arc::new(WakeEvent::new());
    let wake_worker = Arc::clone(&wake);
    let spawn_res = std::thread::Builder::new()
        .name("autumn-win-fx".to_string())
        .spawn(move || {
            let mut worker = WindowFxWorker::new();
            worker.run(rx, wake_worker);
        });
    if spawn_res.is_ok() {
        let fx_tx = FxTx { tx, wake };
        *guard = Some(fx_tx.clone());
        Some(fx_tx)
    } else {
        None
    }
}

/// Returns `true` when `hwnd` is a normal visible user window eligible for GPU minimize/restore FX.
fn is_window_fx_eligible(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CHILD.0) != 0 {
            return false;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        let mut buf = [0u16; 96];
        let len = GetClassNameW(hwnd, &mut buf).max(0) as usize;
        if len > 0 {
            let cls = String::from_utf16_lossy(&buf[..len]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "AutumnMacDockWnd"
                    | "AutumnCleanTopBarWnd"
                    | "AutumnTopPopoverWnd"
                    | "AutumnDockThumbWnd"
                    | "AutumnDesktopWidgetsWnd"
                    | "AutumnVideoWallpaperWnd"
                    | "AutumnWindowFxWnd"
                    | "RainmeterMeterWindow"
            ) {
                return false;
            }
        }
        true
    }
}

fn monitor_rect_for_point_or_hwnd(hwnd: HWND, fallback_pt: POINT) -> (RECT, RECT) {
    unsafe {
        let hmon = if !hwnd.0.is_null()
            && IsWindow(Some(hwnd)).as_bool()
            && !IsIconic(hwnd).as_bool()
        {
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromPoint(fallback_pt, MONITOR_DEFAULTTONEAREST)
        };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            (mi.rcMonitor, mi.rcWork)
        } else {
            let r = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            };
            (r, r)
        }
    }
}

fn visible_window_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        if hwnd.0.is_null()
            || !IsWindow(Some(hwnd)).as_bool()
            || IsIconic(hwnd).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || is_window_cloaked(hwnd)
        {
            return None;
        }
        let mut rc = RECT::default();
        let ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rc as *mut RECT) as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .is_ok()
            || GetWindowRect(hwnd, &mut rc).is_ok();
        if ok && rect_is_valid_onscreen(rc) {
            Some(rc)
        } else {
            None
        }
    }
}

/// Resolves the best onscreen source rectangle for a window being minimized — even if Windows
/// has already marked `IsIconic(hwnd) == true` and moved `GetWindowRect` to `(-32000, -32000)`.
fn resolve_minimize_src_rect(hwnd: HWND, mon_rc: RECT, work_rc: RECT) -> Option<RECT> {
    if let Some(rc) = visible_window_rect(hwnd) {
        return Some(rc);
    }
    if let Some(rc) = last_known_window_rect(hwnd) {
        return Some(rc);
    }
    let (_, wp_rc) = resolve_restore_cmd_and_rect(hwnd, mon_rc, work_rc);
    if rect_is_valid_onscreen(wp_rc) {
        Some(wp_rc)
    } else {
        None
    }
}

/// Triggers GPU minimize animation from `hwnd`'s live rect into `icon_rect` and minimizes `hwnd`.
/// Returns `true` if handled asynchronously; returns `false` so caller performs normal minimize.
pub fn trigger_minimize_fx(
    hwnd: HWND,
    icon_rect: RECT,
    edge: MacDockEdge,
    cfg: &AppConfig,
) -> bool {
    if cfg.dock_win_fx == WindowMinimizeFx::Off || !cfg.dock_win_fx_on_minimize {
        return false;
    }
    if !is_window_fx_eligible(hwnd)
        || is_window_uipi_protected(hwnd)
        || is_window_off_current_virtual_desktop(hwnd)
    {
        return false;
    }
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return false;
        }
    }
    let pre_src_rc = note_window_rect_if_visible(hwnd).or_else(|| last_known_window_rect(hwnd));
    let focus_pt = pre_src_rc
        .map(|r| POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        })
        .unwrap_or(POINT {
            x: (icon_rect.left + icon_rect.right) / 2,
            y: (icon_rect.top + icon_rect.bottom) / 2,
        });
    let (mon_rc, _) = monitor_rect_for_point_or_hwnd(hwnd, focus_pt);
    if cfg.game_mode_pause && crate::taskbar_hide::is_fullscreen_game_on_monitor(mon_rc) {
        return false;
    }
    let Some(tx) = ensure_worker_tx() else {
        return false;
    };
    mark_dock_initiated_minimize_fx(hwnd);
    tx.send(FxCommand::Minimize {
        hwnd: hwnd.0 as isize,
        pre_src_rc,
        icon_rect,
        edge,
        fx: cfg.dock_win_fx,
        speed_ms: cfg.dock_win_fx_speed_ms.clamp(160, 650),
        intensity_pct: cfg.dock_win_fx_intensity_pct.min(100),
        do_minimize: true,
    })
    .is_ok()
}

/// Triggers reverse GPU restore animation out of `icon_rect` up to `hwnd`'s restore rect, then
/// reveals and focuses `hwnd`. Returns `true` if handled; `false` falls back to instant restore.
pub fn trigger_restore_fx(
    hwnd: HWND,
    icon_rect: RECT,
    edge: MacDockEdge,
    cfg: &AppConfig,
) -> bool {
    if cfg.dock_win_fx == WindowMinimizeFx::Off || !cfg.dock_win_fx_on_restore {
        return false;
    }
    // Never hijack UIPI-protected elevated windows (e.g. Task Manager, Regedit, Admin Terminal):
    // Windows UIPI blocks ShowWindowAsync from our standard-user worker thread, so Dock clicks
    // must go straight to the UI-thread elevated activation path in `bring_window_to_front`!
    if !is_window_fx_eligible(hwnd)
        || is_window_uipi_protected(hwnd)
        || is_window_off_current_virtual_desktop(hwnd)
    {
        return false;
    }
    unsafe {
        if !IsIconic(hwnd).as_bool() {
            return false;
        }
    }
    let (mon_rc, _) = monitor_rect_for_point_or_hwnd(
        hwnd,
        POINT {
            x: (icon_rect.left + icon_rect.right) / 2,
            y: (icon_rect.top + icon_rect.bottom) / 2,
        },
    );
    if cfg.game_mode_pause && crate::taskbar_hide::is_fullscreen_game_on_monitor(mon_rc) {
        return false;
    }
    let Some(tx) = ensure_worker_tx() else {
        return false;
    };
    tx.send(FxCommand::Restore {
        hwnd: hwnd.0 as isize,
        icon_rect,
        edge,
        fx: cfg.dock_win_fx,
        speed_ms: cfg.dock_win_fx_speed_ms.clamp(160, 650),
        intensity_pct: cfg.dock_win_fx_intensity_pct.min(100),
    })
    .is_ok()
}

/// Called from `EVENT_SYSTEM_MINIMIZESTART` when the user clicks a window's own `—` button.
pub fn trigger_native_minimize_fx(
    hwnd: HWND,
    icon_rect: RECT,
    edge: MacDockEdge,
    cfg: &AppConfig,
) {
    if cfg.dock_win_fx == WindowMinimizeFx::Off
        || !cfg.dock_win_fx_on_minimize
        || !cfg.dock_win_fx_hook_native
    {
        return;
    }
    if poll_virtual_desktop_change() || is_virtual_desktop_switch_active() {
        suppress_native_fx_for_ms(1200);
        return;
    }
    if is_native_fx_suppressed() {
        return;
    }
    if is_win_show_desktop_keys_held() || is_desktop_shell_foreground() {
        suppress_native_fx_for_ms(750);
        return;
    }
    if was_recently_dock_minimized(hwnd)
        || !is_window_fx_eligible(hwnd)
        || is_window_off_current_virtual_desktop(hwnd)
    {
        return;
    }
    // Win+D / Win+M batch-minimize detector: if >=2 distinct windows minimize within 160ms,
    // immediately suppress native Genie animations so Show Desktop stays instant & clean!
    if record_native_minimize_and_check_burst(hwnd.0 as isize, Instant::now()) {
        suppress_native_fx_for_ms(750);
        return;
    }
    let pre_src_rc = note_window_rect_if_visible(hwnd).or_else(|| last_known_window_rect(hwnd));
    let focus_pt = pre_src_rc
        .map(|r| POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        })
        .unwrap_or(POINT {
            x: (icon_rect.left + icon_rect.right) / 2,
            y: (icon_rect.top + icon_rect.bottom) / 2,
        });
    let (mon_rc, _) = monitor_rect_for_point_or_hwnd(hwnd, focus_pt);
    if let Some(src_rc) = pre_src_rc {
        if is_captionless_fullscreen_game_window(hwnd, src_rc, mon_rc) {
            return;
        }
    }
    if cfg.game_mode_pause && crate::taskbar_hide::is_fullscreen_game_on_monitor(mon_rc) {
        return;
    }
    if let Some(tx) = ensure_worker_tx() {
        let _ = tx.send(FxCommand::Minimize {
            hwnd: hwnd.0 as isize,
            pre_src_rc,
            icon_rect,
            edge,
            fx: cfg.dock_win_fx,
            speed_ms: cfg.dock_win_fx_speed_ms.clamp(160, 650),
            intensity_pct: cfg.dock_win_fx_intensity_pct.min(100),
            do_minimize: false,
        });
    }
}

/// Plays a non-destructive live minimize -> restore demonstration of the selected GPU effect
/// using the Studio window's live capture so users can test the real GPU shader immediately!
pub fn trigger_demo_fx(studio_hwnd: HWND, edge: MacDockEdge, cfg: &AppConfig) {
    let fx = if cfg.dock_win_fx == WindowMinimizeFx::Off {
        WindowMinimizeFx::Genie
    } else {
        cfg.dock_win_fx
    };
    if let Some(tx) = ensure_worker_tx() {
        let _ = tx.send(FxCommand::Demo {
            studio_hwnd: studio_hwnd.0 as isize,
            edge,
            fx,
            speed_ms: cfg.dock_win_fx_speed_ms.clamp(160, 650),
            intensity_pct: cfg.dock_win_fx_intensity_pct.min(100),
        });
    }
}

/// Cleanly stops the background GPU worker thread during application exit.
pub fn shutdown() {
    if let Some(lock) = WORKER_TX.get() {
        if let Ok(mut guard) = lock.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(FxCommand::Shutdown);
            }
        }
    }
}

// ============================================================================
// Window Capture & Frosted Fallback
// ============================================================================

fn capture_window_bgra(hwnd: HWND, screen_rc: RECT, allow_screen_fallback: bool) -> CapturedFrame {
    capture_window_bgra_live(hwnd, screen_rc, allow_screen_fallback).unwrap_or_else(|| {
        let raw_w = (screen_rc.right - screen_rc.left).max(64) as u32;
        let raw_h = (screen_rc.bottom - screen_rc.top).max(48) as u32;
        build_frosted_glass_fallback(raw_w.min(480), raw_h.min(320))
    })
}

fn capture_window_bgra_live(
    hwnd: HWND,
    screen_rc: RECT,
    prefer_screen_bitblt: bool,
) -> Option<CapturedFrame> {
    let raw_w = (screen_rc.right - screen_rc.left).max(64) as u32;
    let raw_h = (screen_rc.bottom - screen_rc.top).max(48) as u32;

    // For currently foreground unobstructed windows (and when our own FX overlay is hidden),
    // screen BitBlt FIRST is ~10x faster (~1.5ms) and captures 100% authentic live GPU pixels
    // for Chromium/Electron/Antigravity/WinUI 3 AND elevated Task Manager (eliminating black
    // PrintWindow captures and grey fallback cards!).
    if prefer_screen_bitblt && !OVERLAY_VISIBLE.load(Ordering::Acquire) {
        if let Some(frame) = unsafe { capture_via_screen_bitblt(screen_rc, raw_w, raw_h) } {
            return Some(downscale_frame_if_needed(frame, MAX_CAPTURE_DIM));
        }
    }
    if let Some(frame) = unsafe { capture_via_print_window(hwnd, screen_rc) } {
        return Some(downscale_frame_if_needed(frame, MAX_CAPTURE_DIM));
    }
    None
}

unsafe fn capture_via_print_window(hwnd: HWND, crop_rc: RECT) -> Option<CapturedFrame> {
    if hwnd.0.is_null()
        || !IsWindow(Some(hwnd)).as_bool()
        || IsIconic(hwnd).as_bool()
        || !IsWindowVisible(hwnd).as_bool()
    {
        return None;
    }
    let mut full_rc = RECT::default();
    if GetWindowRect(hwnd, &mut full_rc).is_err() {
        return None;
    }
    let fw = (full_rc.right - full_rc.left).max(1) as u32;
    let fh = (full_rc.bottom - full_rc.top).max(1) as u32;
    if fw < 32 || fh < 32 || fw > 7680 || fh > 4320 {
        return None;
    }

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    let _ = ReleaseDC(None, screen_dc);
    if mem_dc.0.is_null() {
        return None;
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = fw as i32;
    bmi.bmiHeader.biHeight = -(fh as i32); // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let Ok(hbmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        return None;
    };
    if bits_ptr.is_null() {
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = DeleteDC(mem_dc);
        return None;
    }
    let old = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
    let ok = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT_FLAG) != 0
        || PrintWindow(hwnd, mem_dc, 0) != 0;

    let mut out = None;
    if ok {
        let len = (fw as usize) * (fh as usize) * 4;
        let src = std::slice::from_raw_parts(bits_ptr as *const u8, len);
        if frame_has_real_content(src, fw, fh) {
            // Crop invisible 7px DWM resize shadow border when extended frame bounds are inset
            // inside GetWindowRect so Frame 0 aligns pixel-for-pixel with the live window!
            let cx0 = (crop_rc.left - full_rc.left).clamp(0, (fw as i32).saturating_sub(32)) as u32;
            let cy0 = (crop_rc.top - full_rc.top).clamp(0, (fh as i32).saturating_sub(32)) as u32;
            let cx1 = (crop_rc.right - full_rc.left).clamp(cx0 as i32 + 32, fw as i32) as u32;
            let cy1 = (crop_rc.bottom - full_rc.top).clamp(cy0 as i32 + 32, fh as i32) as u32;
            let cw = cx1 - cx0;
            let ch = cy1 - cy0;
            let use_crop = (cx0 > 0 || cy0 > 0 || cx1 < fw || cy1 < fh) && cw >= 64 && ch >= 48;
            if use_crop {
                let mut bgra = vec![0u8; (cw as usize) * (ch as usize) * 4];
                let src_stride = (fw as usize) * 4;
                let dst_stride = (cw as usize) * 4;
                for y in 0..ch as usize {
                    let s_off = (cy0 as usize + y) * src_stride + (cx0 as usize) * 4;
                    let d_off = y * dst_stride;
                    bgra[d_off..d_off + dst_stride]
                        .copy_from_slice(&src[s_off..s_off + dst_stride]);
                }
                for px in bgra.chunks_exact_mut(4) {
                    px[3] = 255;
                }
                out = Some(CapturedFrame { w: cw, h: ch, bgra });
            } else {
                let mut bgra = src.to_vec();
                for px in bgra.chunks_exact_mut(4) {
                    px[3] = 255;
                }
                out = Some(CapturedFrame {
                    w: fw,
                    h: fh,
                    bgra,
                });
            }
        }
    }
    SelectObject(mem_dc, old);
    let _ = DeleteObject(HGDIOBJ(hbmp.0));
    let _ = DeleteDC(mem_dc);
    out
}

unsafe fn capture_via_screen_bitblt(rc: RECT, w: u32, h: u32) -> Option<CapturedFrame> {
    if w < 32 || h < 32 || w > 7680 || h > 4320 {
        return None;
    }
    let screen_dc = GetDC(None);
    if screen_dc.0.is_null() {
        return None;
    }
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    if mem_dc.0.is_null() {
        let _ = ReleaseDC(None, screen_dc);
        return None;
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32);
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let Ok(hbmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        return None;
    };
    let old = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
    let ok = BitBlt(mem_dc, 0, 0, w as i32, h as i32, Some(screen_dc), rc.left, rc.top, SRCCOPY)
        .is_ok();
    let mut out = None;
    if ok && !bits_ptr.is_null() {
        let len = (w as usize) * (h as usize) * 4;
        let src = std::slice::from_raw_parts(bits_ptr as *const u8, len);
        if frame_has_real_content(src, w, h) {
            let mut bgra = src.to_vec();
            for px in bgra.chunks_exact_mut(4) {
                px[3] = 255;
            }
            out = Some(CapturedFrame { w, h, bgra });
        }
    }
    SelectObject(mem_dc, old);
    let _ = DeleteObject(HGDIOBJ(hbmp.0));
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
    out
}

/// Validates that a captured window bitmap contains real interior pixels rather than a failed
/// pitch-black GPU/Electron `PrintWindow` surface with only a thin border or titlebar stub.
fn frame_has_real_content(bgra: &[u8], w: u32, h: u32) -> bool {
    if w < 32 || h < 32 {
        return false;
    }
    let x0 = (w as usize) / 10;
    let x1 = ((w as usize) * 9) / 10;
    let y0 = ((h as usize) * 15) / 100;
    let y1 = ((h as usize) * 9) / 10;
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let step_x = ((x1 - x0) / 16).max(1);
    let step_y = ((y1 - y0) / 12).max(1);
    let stride = (w as usize) * 4;
    let mut total = 0usize;
    let mut non_black = 0usize;
    let mut luma_bins = 0u32;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let o = y * stride + x * 4;
            if o + 3 < bgra.len() {
                total += 1;
                let (b, g, r) = (bgra[o], bgra[o + 1], bgra[o + 2]);
                if r > 6 || g > 6 || b > 6 {
                    non_black += 1;
                }
                let luma = ((r as u32 * 3 + g as u32 * 6 + b as u32) / 10) >> 3; // 0..31
                luma_bins |= 1u32 << (luma & 31);
            }
            x += step_x;
        }
        y += step_y;
    }
    let min_non_black = (total / 8).max(12);
    non_black >= min_non_black && (luma_bins.count_ones() >= 2 || non_black * 4 >= total * 3)
}

fn downscale_frame_if_needed(frame: CapturedFrame, max_dim: u32) -> CapturedFrame {
    let longest = frame.w.max(frame.h);
    if longest <= max_dim {
        return frame;
    }
    let scale = max_dim as f32 / longest as f32;
    let nw = ((frame.w as f32 * scale).round() as u32).clamp(32, max_dim);
    let nh = ((frame.h as f32 * scale).round() as u32).clamp(24, max_dim);
    let mut out = vec![0u8; (nw as usize) * (nh as usize) * 4];
    let src_stride = (frame.w as usize) * 4;
    let dst_stride = (nw as usize) * 4;
    for y in 0..nh as usize {
        let sy = ((y as u64 * frame.h as u64) / nh as u64).min((frame.h - 1) as u64) as usize;
        for x in 0..nw as usize {
            let sx = ((x as u64 * frame.w as u64) / nw as u64).min((frame.w - 1) as u64) as usize;
            let so = sy * src_stride + sx * 4;
            let doff = y * dst_stride + x * 4;
            out[doff..doff + 4].copy_from_slice(&frame.bgra[so..so + 4]);
        }
    }
    CapturedFrame {
        w: nw,
        h: nh,
        bgra: out,
    }
}

/// Sleek opaque studio window card used only when Windows blocks pixel capture (e.g. untouched DRM window).
fn build_frosted_glass_fallback(w: u32, h: u32) -> CapturedFrame {
    let w = w.max(64);
    let h = h.max(48);
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let title_h = (h / 10).clamp(18, 32);
    for y in 0..h {
        let fy = y as f32 / h as f32;
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let o = ((y * w + x) * 4) as usize;
            let border = x < 2 || x + 2 >= w || y < 2 || y + 2 >= h;
            let (r, g, b, a): (u8, u8, u8, u8) = if border {
                (238, 212, 168, 255)
            } else if y < title_h {
                (44, 38, 34, 255)
            } else {
                let r = (26.0 + 18.0 * (1.0 - fy) + 10.0 * fx) as u8;
                let g = (28.0 + 16.0 * (1.0 - fy) + 8.0 * fx) as u8;
                let b = (36.0 + 22.0 * (1.0 - fy)) as u8;
                (r, g, b, 255)
            };
            bgra[o] = b;
            bgra[o + 1] = g;
            bgra[o + 2] = r;
            bgra[o + 3] = a;
        }
    }
    CapturedFrame { w, h, bgra }
}

// ============================================================================
// Direct3D 11 + DirectComposition GPU Overlay Renderer
// ============================================================================

struct GpuOverlay {
    hwnd: HWND,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dxgi_device: IDXGIDevice,
    dxgi_factory: IDXGIFactory2,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    dcomp_visual: IDCompositionVisual,
    swapchain: Option<IDXGISwapChain1>,
    rtv: Option<ID3D11RenderTargetView>,
    width: u32,
    height: u32,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    vb: ID3D11Buffer,
    ib: ID3D11Buffer,
    index_count: u32,
    cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
}

unsafe extern "system" fn fx_overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "window_fx::fx_overlay_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || DefWindowProcW(hwnd, msg, wparam, lparam),
    )
}

impl GpuOverlay {
    fn new() -> Result<Self, String> {
        unsafe {
            let hmod = GetModuleHandleW(None).map_err(|e| format!("hmod: {}", e))?;
            let hinst = HINSTANCE(hmod.0);
            let cls_name = w!("AutumnWindowFxWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(fx_overlay_wnd_proc),
                hInstance: hinst,
                lpszClassName: cls_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOREDIRECTIONBITMAP,
                cls_name,
                w!("AutumnDeck Window FX"),
                WS_POPUP | WS_DISABLED,
                0,
                0,
                64,
                64,
                None,
                None,
                Some(hinst),
                None,
            )
            .map_err(|e| format!("CreateWindowExW: {}", e))?;

            let feature_levels = [
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let mut dev_opt: Option<ID3D11Device> = None;
            let mut ctx_opt: Option<ID3D11DeviceContext> = None;
            let created = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut dev_opt),
                None,
                Some(&mut ctx_opt),
            )
            .or_else(|_| {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&feature_levels),
                    D3D11_SDK_VERSION,
                    Some(&mut dev_opt),
                    None,
                    Some(&mut ctx_opt),
                )
            });
            if let Err(e) = created {
                let _ = DestroyWindow(hwnd);
                return Err(format!("D3D11CreateDevice: {}", e));
            }
            let device = dev_opt.ok_or_else(|| "null D3D11 device".to_string())?;
            let ctx = ctx_opt.ok_or_else(|| "null D3D11 ctx".to_string())?;

            let dxgi_device: IDXGIDevice = device.cast().map_err(|e| format!("dxgi_dev: {}", e))?;
            let adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| format!("adapter: {}", e))?;
            let dxgi_factory: IDXGIFactory2 = adapter
                .GetParent()
                .map_err(|e| format!("dxgi_factory: {}", e))?;

            let dcomp_device: IDCompositionDevice =
                DCompositionCreateDevice(&dxgi_device).map_err(|e| format!("dcomp: {}", e))?;
            let dcomp_target = dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("dcomp_target: {}", e))?;
            let dcomp_visual = dcomp_device
                .CreateVisual()
                .map_err(|e| format!("dcomp_visual: {}", e))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("set_root: {}", e))?;
            dcomp_device.Commit().map_err(|e| format!("commit: {}", e))?;

            let vs_bytes =
                crate::live_wallpaper_shaders::compile_hlsl(WINDOW_FX_HLSL, "vs_main", "vs_4_0")?;
            let ps_bytes =
                crate::live_wallpaper_shaders::compile_hlsl(WINDOW_FX_HLSL, "ps_main", "ps_4_0")?;

            let mut vs_opt = None;
            device
                .CreateVertexShader(&vs_bytes, None, Some(&mut vs_opt))
                .map_err(|e| format!("CreateVS: {}", e))?;
            let vs = vs_opt.ok_or_else(|| "null VS".to_string())?;

            let mut ps_opt = None;
            device
                .CreatePixelShader(&ps_bytes, None, Some(&mut ps_opt))
                .map_err(|e| format!("CreatePS: {}", e))?;
            let ps = ps_opt.ok_or_else(|| "null PS".to_string())?;

            let sem = b"TEXCOORD\0";
            let layout_desc = [D3D11_INPUT_ELEMENT_DESC {
                SemanticName: windows::core::PCSTR(sem.as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R32G32_FLOAT,
                InputSlot: 0,
                AlignedByteOffset: 0,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            }];
            let mut il_opt = None;
            device
                .CreateInputLayout(&layout_desc, &vs_bytes, Some(&mut il_opt))
                .map_err(|e| format!("CreateInputLayout: {}", e))?;
            let input_layout = il_opt.ok_or_else(|| "null IL".to_string())?;

            // Build subdivided mesh (GRID_COLS x GRID_ROWS quads)
            let mut verts = Vec::with_capacity(((GRID_COLS + 1) * (GRID_ROWS + 1)) as usize);
            for r in 0..=GRID_ROWS {
                let v = r as f32 / GRID_ROWS as f32;
                for c in 0..=GRID_COLS {
                    let u = c as f32 / GRID_COLS as f32;
                    verts.push(FxVertex { u, v });
                }
            }
            let mut indices = Vec::with_capacity((GRID_COLS * GRID_ROWS * 6) as usize);
            let stride = GRID_COLS + 1;
            for r in 0..GRID_ROWS {
                for c in 0..GRID_COLS {
                    let i0 = r * stride + c;
                    let i1 = i0 + 1;
                    let i2 = i0 + stride;
                    let i3 = i2 + 1;
                    indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
                }
            }
            let vb_desc = D3D11_BUFFER_DESC {
                ByteWidth: (verts.len() * size_of::<FxVertex>()) as u32,
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                ..Default::default()
            };
            let vb_init = D3D11_SUBRESOURCE_DATA {
                pSysMem: verts.as_ptr() as *const c_void,
                ..Default::default()
            };
            let mut vb_opt = None;
            device
                .CreateBuffer(&vb_desc, Some(&vb_init), Some(&mut vb_opt))
                .map_err(|e| format!("CreateVB: {}", e))?;
            let vb = vb_opt.ok_or_else(|| "null VB".to_string())?;

            let ib_desc = D3D11_BUFFER_DESC {
                ByteWidth: (indices.len() * size_of::<u32>()) as u32,
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_INDEX_BUFFER.0 as u32,
                ..Default::default()
            };
            let ib_init = D3D11_SUBRESOURCE_DATA {
                pSysMem: indices.as_ptr() as *const c_void,
                ..Default::default()
            };
            let mut ib_opt = None;
            device
                .CreateBuffer(&ib_desc, Some(&ib_init), Some(&mut ib_opt))
                .map_err(|e| format!("CreateIB: {}", e))?;
            let ib = ib_opt.ok_or_else(|| "null IB".to_string())?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<FxConstBuf>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut cb_opt = None;
            device
                .CreateBuffer(&cb_desc, None, Some(&mut cb_opt))
                .map_err(|e| format!("CreateCB: {}", e))?;
            let cb = cb_opt.ok_or_else(|| "null CB".to_string())?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut samp_opt = None;
            device
                .CreateSamplerState(&samp_desc, Some(&mut samp_opt))
                .map_err(|e| format!("CreateSampler: {}", e))?;
            let sampler = samp_opt.ok_or_else(|| "null sampler".to_string())?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend_opt = None;
            device
                .CreateBlendState(&blend_desc, Some(&mut blend_opt))
                .map_err(|e| format!("CreateBlend: {}", e))?;
            let blend = blend_opt.ok_or_else(|| "null blend".to_string())?;

            let raster_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut raster_opt = None;
            device
                .CreateRasterizerState(&raster_desc, Some(&mut raster_opt))
                .map_err(|e| format!("CreateRaster: {}", e))?;
            let raster = raster_opt.ok_or_else(|| "null raster".to_string())?;

            Ok(Self {
                hwnd,
                device,
                ctx,
                dxgi_device,
                dxgi_factory,
                dcomp_device,
                _dcomp_target: dcomp_target,
                dcomp_visual,
                swapchain: None,
                rtv: None,
                width: 0,
                height: 0,
                vs,
                ps,
                input_layout,
                vb,
                ib,
                index_count: indices.len() as u32,
                cb,
                sampler,
                blend,
                raster,
            })
        }
    }

    fn pump_messages(&self) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn ensure_monitor(&mut self, mon_rc: RECT) -> bool {
        let w = (mon_rc.right - mon_rc.left).max(64) as u32;
        let h = (mon_rc.bottom - mon_rc.top).max(64) as u32;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                mon_rc.left,
                mon_rc.top,
                w as i32,
                h as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if self.swapchain.is_some() && self.rtv.is_some() && self.width == w && self.height == h
            {
                self.pump_messages();
                return true;
            }
            self.ctx.OMSetRenderTargets(None, None);
            self.rtv = None;
            self.ctx.Flush();

            if let Some(ref sc) = self.swapchain {
                if sc
                    .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))
                    .is_err()
                {
                    let _ = self.dcomp_visual.SetContent(None);
                    let _ = self.dcomp_device.Commit();
                    self.swapchain = None;
                }
            }
            if self.swapchain.is_none() {
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: w,
                    Height: h,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    Stereo: false.into(),
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    Flags: 0,
                };
                let Ok(sc) =
                    self.dxgi_factory
                        .CreateSwapChainForComposition(&self.dxgi_device, &desc, None)
                else {
                    return false;
                };
                if self.dcomp_visual.SetContent(&sc).is_err()
                    || self.dcomp_device.Commit().is_err()
                {
                    return false;
                }
                self.swapchain = Some(sc);
            }
            let Some(ref sc) = self.swapchain else {
                return false;
            };
            let Ok(backbuf) = sc.GetBuffer::<ID3D11Texture2D>(0) else {
                return false;
            };
            let mut rtv_opt = None;
            if self
                .device
                .CreateRenderTargetView(&backbuf, None, Some(&mut rtv_opt))
                .is_err()
            {
                return false;
            }
            self.rtv = rtv_opt;
            self.width = w;
            self.height = h;
            let _ = self.dcomp_device.Commit();
            self.pump_messages();
            self.rtv.is_some()
        }
    }

    fn upload_frame_srv(&self, frame: &CapturedFrame) -> Option<ID3D11ShaderResourceView> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: frame.w,
                Height: frame.h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let init = D3D11_SUBRESOURCE_DATA {
                pSysMem: frame.bgra.as_ptr() as *const c_void,
                SysMemPitch: frame.w * 4,
                ..Default::default()
            };
            let mut tex_opt = None;
            self.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut tex_opt))
                .ok()?;
            let tex = tex_opt?;
            let mut srv_opt = None;
            self.device
                .CreateShaderResourceView(&tex, None, Some(&mut srv_opt))
                .ok()?;
            srv_opt
        }
    }

    fn draw_frame(&self, srv: &ID3D11ShaderResourceView, cb_data: &FxConstBuf, sync_interval: u32) {
        let (Some(ref rtv), Some(ref sc)) = (&self.rtv, &self.swapchain) else {
            return;
        };
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .ctx
                .Map(&self.cb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .is_ok()
                && !mapped.pData.is_null()
            {
                std::ptr::copy_nonoverlapping(
                    cb_data as *const FxConstBuf,
                    mapped.pData as *mut FxConstBuf,
                    1,
                );
                self.ctx.Unmap(&self.cb, 0);
            }
            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            let clear = [0.0f32, 0.0, 0.0, 0.0];
            self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            self.ctx.ClearRenderTargetView(rtv, &clear);
            self.ctx.RSSetViewports(Some(&[vp]));
            self.ctx.RSSetState(&self.raster);
            self.ctx.OMSetBlendState(&self.blend, None, 0xFFFF_FFFF);
            self.ctx.IASetInputLayout(&self.input_layout);
            let stride = size_of::<FxVertex>() as u32;
            let offset = 0u32;
            self.ctx.IASetVertexBuffers(
                0,
                1,
                Some(&Some(self.vb.clone())),
                Some(&stride),
                Some(&offset),
            );
            self.ctx
                .IASetIndexBuffer(&self.ib, DXGI_FORMAT_R32_UINT, 0);
            self.ctx
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.ctx.VSSetShader(&self.vs, None);
            self.ctx.PSSetShader(&self.ps, None);
            self.ctx.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            self.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            self.ctx
                .PSSetShaderResources(0, Some(&[Some(srv.clone())]));
            self.ctx
                .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.ctx.DrawIndexed(self.index_count, 0, 0);
            OVERLAY_VISIBLE.store(true, Ordering::Release);
            let _ = sc.Present(sync_interval, DXGI_PRESENT(0));
            let _ = self.dcomp_device.Commit();
        }
    }

    fn clear_and_hide(&self) {
        unsafe {
            if let (Some(ref rtv), Some(ref sc)) = (&self.rtv, &self.swapchain) {
                let clear = [0.0f32, 0.0, 0.0, 0.0];
                self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                self.ctx.ClearRenderTargetView(rtv, &clear);
                let _ = sc.Present(0, DXGI_PRESENT(0));
                let _ = self.dcomp_device.Commit();
            }
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            OVERLAY_VISIBLE.store(false, Ordering::Release);
        }
    }
}

impl Drop for GpuOverlay {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

// ============================================================================
// Worker Thread (0% Idle CPU, LRU Snapshot Cache, Zero-Flicker Hand-off)
// ============================================================================

struct WindowFxWorker {
    gpu: Option<GpuOverlay>,
    gpu_init_failed: bool,
    snapshots: HashMap<isize, CapturedFrame>,
    snapshot_lru: VecDeque<isize>,
}

impl WindowFxWorker {
    fn new() -> Self {
        Self {
            gpu: None,
            gpu_init_failed: false,
            snapshots: HashMap::new(),
            snapshot_lru: VecDeque::new(),
        }
    }

    fn ensure_gpu(&mut self) -> Option<&mut GpuOverlay> {
        if self.gpu.is_none() && !self.gpu_init_failed {
            match GpuOverlay::new() {
                Ok(g) => self.gpu = Some(g),
                Err(_) => self.gpu_init_failed = true,
            }
        }
        self.gpu.as_mut()
    }

    fn cache_snapshot(&mut self, hwnd_key: isize, frame: CapturedFrame) {
        self.snapshots.insert(hwnd_key, frame);
        self.snapshot_lru.retain(|&k| k != hwnd_key);
        self.snapshot_lru.push_back(hwnd_key);
        while self.snapshot_lru.len() > MAX_CACHED_SNAPSHOTS {
            if let Some(old) = self.snapshot_lru.pop_front() {
                self.snapshots.remove(&old);
            }
        }
    }

    fn pump_overlay_messages(&self) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn run(&mut self, rx: mpsc::Receiver<FxCommand>, wake: Arc<WakeEvent>) {
        // Initialize STA COM on the FX worker so IVirtualDesktopManager queries work reliably here too.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        let mut pending: Option<FxCommand> = None;
        loop {
            // CRITICAL: This worker thread owns top-level HWND `"AutumnWindowFxWnd"`. Always
            // wait with MsgWaitForMultipleObjects(..., QS_ALLINPUT) and pump messages while idle
            // so Windows broadcast messages (WM_SETTINGCHANGE/WM_THEMECHANGED/ENDTASK) never stall
            // 5 seconds and trigger `APPLICATION_HANG_ENDTASK_HungThreadIsIdle`!
            self.pump_overlay_messages();
            let cmd = match pending.take() {
                Some(c) => c,
                None => match rx.try_recv() {
                    Ok(c) => c,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                    Err(mpsc::TryRecvError::Empty) => {
                        unsafe {
                            let h = wake.raw_handle();
                            if !h.0.is_null() {
                                let handles = [h];
                                let _ = MsgWaitForMultipleObjects(
                                    Some(&handles),
                                    false,
                                    INFINITE,
                                    QS_ALLINPUT,
                                );
                            } else {
                                let _ = MsgWaitForMultipleObjects(None, false, 40, QS_ALLINPUT);
                            }
                        }
                        self.pump_overlay_messages();
                        continue;
                    }
                },
            };
            match cmd {
                FxCommand::Shutdown => break,
                FxCommand::CancelNativeBurst => {
                    if let Some(ref gpu) = self.gpu {
                        gpu.clear_and_hide();
                    }
                    // Drain any queued native minimizes from a Win+D / Win+M batch!
                    while let Ok(next) = rx.try_recv() {
                        match next {
                            FxCommand::Shutdown => {
                                self.gpu = None;
                                clear_thread_vdm();
                                if com_ok {
                                    unsafe { CoUninitialize(); }
                                }
                                return;
                            }
                            FxCommand::Minimize {
                                do_minimize: false, ..
                            }
                            | FxCommand::CancelNativeBurst
                            | FxCommand::WarmSnapshot { .. } => {}
                            other => {
                                pending = Some(other);
                                break;
                            }
                        }
                    }
                }
                FxCommand::WarmSnapshot { hwnd } => {
                    // Never delay an interactive Minimize/Restore/Demo behind a warm snapshot!
                    if let Ok(next) = rx.try_recv() {
                        pending = Some(next);
                        continue;
                    }
                    self.handle_warm_snapshot(HWND(hwnd as *mut c_void));
                }
                FxCommand::Minimize {
                    hwnd,
                    pre_src_rc,
                    icon_rect,
                    edge,
                    fx,
                    speed_ms,
                    intensity_pct,
                    do_minimize,
                } => self.handle_minimize(
                    HWND(hwnd as *mut c_void),
                    pre_src_rc,
                    icon_rect,
                    edge,
                    fx,
                    speed_ms,
                    intensity_pct,
                    do_minimize,
                ),
                FxCommand::Restore {
                    hwnd,
                    icon_rect,
                    edge,
                    fx,
                    speed_ms,
                    intensity_pct,
                } => self.handle_restore(
                    HWND(hwnd as *mut c_void),
                    icon_rect,
                    edge,
                    fx,
                    speed_ms,
                    intensity_pct,
                ),
                FxCommand::Demo {
                    studio_hwnd,
                    edge,
                    fx,
                    speed_ms,
                    intensity_pct,
                } => self.handle_demo(
                    HWND(studio_hwnd as *mut c_void),
                    edge,
                    fx,
                    speed_ms,
                    intensity_pct,
                ),
            }
        }
        self.gpu = None;
        clear_thread_vdm();
        if com_ok {
            unsafe { CoUninitialize(); }
        }
    }

    fn handle_warm_snapshot(&mut self, hwnd: HWND) {
        if OVERLAY_VISIBLE.load(Ordering::Acquire) {
            return;
        }
        let Some(src_rc) = note_window_rect_if_visible(hwnd) else {
            return;
        };
        let is_fg = unsafe { GetForegroundWindow() == hwnd };
        // Prefer fast ~1.5ms screen BitBlt when foreground so Chromium/Electron (Antigravity/Edge)
        // AND elevated windows (Task Manager) cache crisp, real full-color screenshots!
        if let Some(frame) = capture_window_bgra_live(hwnd, src_rc, is_fg) {
            self.cache_snapshot(hwnd.0 as isize, frame);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_minimize(
        &mut self,
        hwnd: HWND,
        pre_src_rc: Option<RECT>,
        icon_rect: RECT,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
        do_minimize: bool,
    ) {
        // For native `EVENT_SYSTEM_MINIMIZESTART` (`do_minimize == false`), pause 48ms before
        // touching the GPU so any `Win+D` / `Win+M` multi-window burst OR Virtual Desktop switch
        // settles and triggers suppression FIRST!
        if !do_minimize {
            let burst_wait = Instant::now();
            while burst_wait.elapsed() < Duration::from_millis(48) {
                self.pump_overlay_messages();
                if poll_virtual_desktop_change()
                    || is_native_fx_suppressed()
                    || is_win_show_desktop_keys_held()
                    || is_desktop_shell_foreground()
                    || is_virtual_desktop_switch_active()
                    || is_window_off_current_virtual_desktop(hwnd)
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            // Wait up to 96ms for Windows to actually finish minimizing the window; if the window
            // stays visible & non-iconic (e.g. Win+D z-order raise or cancelled minimize), NEVER
            // play a ghost Genie overlay on top of a still-visible window!
            let hide_wait = Instant::now();
            let mut actually_hidden = unsafe {
                !IsWindow(Some(hwnd)).as_bool()
                    || IsIconic(hwnd).as_bool()
                    || !IsWindowVisible(hwnd).as_bool()
            };
            while !actually_hidden && hide_wait.elapsed() < Duration::from_millis(96) {
                self.pump_overlay_messages();
                if poll_virtual_desktop_change()
                    || is_native_fx_suppressed()
                    || is_desktop_shell_foreground()
                    || is_virtual_desktop_switch_active()
                    || is_window_off_current_virtual_desktop(hwnd)
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(4));
                actually_hidden = unsafe {
                    !IsWindow(Some(hwnd)).as_bool()
                        || IsIconic(hwnd).as_bool()
                        || !IsWindowVisible(hwnd).as_bool()
                };
            }
            if !actually_hidden
                || poll_virtual_desktop_change()
                || is_native_fx_suppressed()
                || is_virtual_desktop_switch_active()
                || is_window_off_current_virtual_desktop(hwnd)
            {
                return;
            }
        }

        let focus_pt = pre_src_rc
            .filter(|&r| rect_is_valid_onscreen(r))
            .map(|r| POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            })
            .unwrap_or(POINT {
                x: (icon_rect.left + icon_rect.right) / 2,
                y: (icon_rect.top + icon_rect.bottom) / 2,
            });
        let (mon_rc, work_rc) = monitor_rect_for_point_or_hwnd(hwnd, focus_pt);
        let Some(src_rc) = pre_src_rc
            .filter(|&r| rect_is_valid_onscreen(r))
            .or_else(|| resolve_minimize_src_rect(hwnd, mon_rc, work_rc))
        else {
            if do_minimize {
                unsafe {
                    let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                }
            }
            return;
        };
        // Final fullscreen-game auto-minimize check once src_rc is resolved
        if !do_minimize && is_captionless_fullscreen_game_window(hwnd, src_rc, mon_rc) {
            return;
        }
        // Persist the resolved pre-minimize onscreen rect so subsequent Restore animates to the exact spot
        if let Ok(mut map) = last_onscreen_rects_map().lock() {
            map.insert(hwnd.0 as isize, src_rc);
        }

        let is_iconic_now = unsafe { IsIconic(hwnd).as_bool() };
        let is_fg = unsafe { GetForegroundWindow() == hwnd };
        let frame = if !is_iconic_now {
            if let Some(live) = capture_window_bgra_live(hwnd, src_rc, is_fg) {
                self.cache_snapshot(hwnd.0 as isize, live.clone());
                live
            } else if let Some(cached) = self.snapshots.get(&(hwnd.0 as isize)).cloned() {
                cached
            } else {
                build_frosted_glass_fallback(
                    ((src_rc.right - src_rc.left).max(160) as u32).min(480),
                    ((src_rc.bottom - src_rc.top).max(120) as u32).min(320),
                )
            }
        } else if let Some(cached) = self.snapshots.get(&(hwnd.0 as isize)).cloned() {
            cached
        } else {
            build_frosted_glass_fallback(
                ((src_rc.right - src_rc.left).max(160) as u32).min(480),
                ((src_rc.bottom - src_rc.top).max(120) as u32).min(320),
            )
        };

        let Some(gpu) = self.ensure_gpu() else {
            if do_minimize {
                unsafe {
                    let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                }
            }
            return;
        };
        if !gpu.ensure_monitor(mon_rc) {
            if do_minimize {
                unsafe {
                    let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                }
            }
            return;
        }
        let Some(srv) = gpu.upload_frame_srv(&frame) else {
            gpu.clear_and_hide();
            if do_minimize {
                unsafe {
                    let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                }
            }
            return;
        };

        let cb0 = make_cb(mon_rc, src_rc, icon_rect, 0.0, intensity_pct, fx, edge);
        let uipi = is_window_uipi_protected(hwnd);
        let mut disabled_dwm_trans = false;

        if do_minimize {
            // 1. Present Frame 0 pixel-perfectly over the window and wait 1 VSync so DWM visibly
            //    composites our frozen copy BEFORE touching the real window (zero flicker!).
            gpu.draw_frame(&srv, &cb0, 1);
            if !uipi {
                set_dwm_transitions_disabled(hwnd, true);
                disabled_dwm_trans = true;
            }
            let min_ok = unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE).as_bool() };
            // 2. Wait cleanly for the real window to ACTUALLY minimize behind Frame 0 before
            //    starting the animation clock! Without this wait, heavy windows stay visible
            //    behind the GPU overlay for 40-100ms and mask the Genie curve!
            let wait_start = Instant::now();
            let mut actually_minimized = unsafe {
                !IsWindow(Some(hwnd)).as_bool()
                    || IsIconic(hwnd).as_bool()
                    || !IsWindowVisible(hwnd).as_bool()
            };
            while min_ok && !actually_minimized && wait_start.elapsed() < Duration::from_millis(140)
            {
                self.pump_overlay_messages();
                std::thread::sleep(Duration::from_millis(4));
                actually_minimized = unsafe {
                    !IsWindow(Some(hwnd)).as_bool()
                        || IsIconic(hwnd).as_bool()
                        || !IsWindowVisible(hwnd).as_bool()
                };
            }
            if !actually_minimized {
                // Window refused to minimize (modal dialog / UIPI) — never play a fake animation!
                if let Some(ref gpu) = self.gpu {
                    gpu.clear_and_hide();
                }
                if disabled_dwm_trans {
                    set_dwm_transitions_disabled(hwnd, false);
                }
                return;
            }
            // Give DWM ~8ms to flush the minimized window out from underneath Frame 0
            std::thread::sleep(Duration::from_millis(8));
        }

        self.animate_loop(
            &srv,
            mon_rc,
            src_rc,
            icon_rect,
            edge,
            fx,
            speed_ms,
            intensity_pct,
            false,
            !do_minimize,
        );
        if let Some(ref gpu) = self.gpu {
            gpu.clear_and_hide();
        }
        if disabled_dwm_trans {
            set_dwm_transitions_disabled(hwnd, false);
        }
    }

    fn handle_restore(
        &mut self,
        hwnd: HWND,
        icon_rect: RECT,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
    ) {
        let focus_pt = last_known_window_rect(hwnd)
            .map(|r| POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            })
            .unwrap_or(POINT {
                x: (icon_rect.left + icon_rect.right) / 2,
                y: (icon_rect.top + icon_rect.bottom) / 2,
            });
        let (mon_rc, work_rc) = monitor_rect_for_point_or_hwnd(hwnd, focus_pt);
        let (restore_cmd, dst_win_rc) = resolve_restore_cmd_and_rect(hwnd, mon_rc, work_rc);
        let frame = self
            .snapshots
            .get(&(hwnd.0 as isize))
            .cloned()
            .unwrap_or_else(|| {
                build_frosted_glass_fallback(
                    ((dst_win_rc.right - dst_win_rc.left).max(160) as u32).min(480),
                    ((dst_win_rc.bottom - dst_win_rc.top).max(120) as u32).min(320),
                )
            });

        let Some(gpu) = self.ensure_gpu() else {
            restore_and_focus_window(hwnd, restore_cmd);
            return;
        };
        if !gpu.ensure_monitor(mon_rc) {
            restore_and_focus_window(hwnd, restore_cmd);
            return;
        }
        let Some(srv) = gpu.upload_frame_srv(&frame) else {
            gpu.clear_and_hide();
            restore_and_focus_window(hwnd, restore_cmd);
            return;
        };

        self.animate_loop(
            &srv,
            mon_rc,
            dst_win_rc,
            icon_rect,
            edge,
            fx,
            speed_ms,
            intensity_pct,
            true,
            false,
        );

        // Reveal the real window cleanly underneath our final Frame 0, wait until !IsIconic +
        // 16ms DWM settle so slow-waking Electron/UWP apps never flash blank!
        set_dwm_transitions_disabled(hwnd, true);
        restore_and_focus_window(hwnd, restore_cmd);
        let wait_start = Instant::now();
        while wait_start.elapsed() < Duration::from_millis(90) {
            if unsafe { !IsWindow(Some(hwnd)).as_bool() || !IsIconic(hwnd).as_bool() } {
                break;
            }
            self.pump_overlay_messages();
            std::thread::sleep(Duration::from_millis(4));
        }
        std::thread::sleep(Duration::from_millis(16));
        if let Some(ref gpu) = self.gpu {
            gpu.clear_and_hide();
        }
        set_dwm_transitions_disabled(hwnd, false);
    }

    fn handle_demo(
        &mut self,
        studio_hwnd: HWND,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
    ) {
        let (mon_rc, _) = monitor_rect_for_point_or_hwnd(studio_hwnd, POINT { x: 0, y: 0 });
        let mw = (mon_rc.right - mon_rc.left).max(640);
        let mh = (mon_rc.bottom - mon_rc.top).max(480);
        let src_rc = visible_window_rect(studio_hwnd).unwrap_or(RECT {
            left: mon_rc.left + mw / 4,
            top: mon_rc.top + mh / 6,
            right: mon_rc.left + (mw * 3) / 4,
            bottom: mon_rc.top + (mh * 5) / 6,
        });
        let icon_rect = match edge {
            MacDockEdge::Bottom => RECT {
                left: mon_rc.left + mw / 2 - 26,
                top: mon_rc.bottom - 58,
                right: mon_rc.left + mw / 2 + 26,
                bottom: mon_rc.bottom - 6,
            },
            MacDockEdge::Top => RECT {
                left: mon_rc.left + mw / 2 - 26,
                top: mon_rc.top + 6,
                right: mon_rc.left + mw / 2 + 26,
                bottom: mon_rc.top + 58,
            },
            MacDockEdge::Left => RECT {
                left: mon_rc.left + 6,
                top: mon_rc.top + mh / 2 - 26,
                right: mon_rc.left + 58,
                bottom: mon_rc.top + mh / 2 + 26,
            },
            MacDockEdge::Right => RECT {
                left: mon_rc.right - 58,
                top: mon_rc.top + mh / 2 - 26,
                right: mon_rc.right - 6,
                bottom: mon_rc.top + mh / 2 + 26,
            },
        };
        let frame = capture_window_bgra(studio_hwnd, src_rc, true);
        let Some(gpu) = self.ensure_gpu() else {
            return;
        };
        if !gpu.ensure_monitor(mon_rc) {
            return;
        }
        let Some(srv) = gpu.upload_frame_srv(&frame) else {
            gpu.clear_and_hide();
            return;
        };
        // Play Minimize -> brief hold -> Restore demo!
        self.animate_loop(&srv, mon_rc, src_rc, icon_rect, edge, fx, speed_ms, intensity_pct, false, false);
        if let Some(ref gpu) = self.gpu {
            gpu.clear_and_hide();
        }
        std::thread::sleep(Duration::from_millis(180));
        if let Some(ref mut gpu) = self.gpu {
            let _ = gpu.ensure_monitor(mon_rc);
        }
        self.animate_loop(&srv, mon_rc, src_rc, icon_rect, edge, fx, speed_ms, intensity_pct, true, false);
        if let Some(ref gpu) = self.gpu {
            gpu.clear_and_hide();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn animate_loop(
        &mut self,
        srv: &ID3D11ShaderResourceView,
        mon_rc: RECT,
        src_rc: RECT,
        icon_rect: RECT,
        edge: MacDockEdge,
        fx: WindowMinimizeFx,
        speed_ms: u16,
        intensity_pct: u8,
        reverse: bool,
        abort_on_native_suppress: bool,
    ) {
        let dur = Duration::from_millis(speed_ms.clamp(160, 650) as u64);
        let start = Instant::now();
        loop {
            self.pump_overlay_messages();
            if abort_on_native_suppress && is_native_fx_suppressed() {
                break;
            }
            let elapsed = start.elapsed();
            let raw_t = (elapsed.as_secs_f32() / dur.as_secs_f32()).clamp(0.0, 1.0);
            let p = if reverse { 1.0 - raw_t } else { raw_t };
            let cb = make_cb(mon_rc, src_rc, icon_rect, p, intensity_pct, fx, edge);
            if let Some(ref gpu) = self.gpu {
                gpu.draw_frame(srv, &cb, 1);
            }
            if raw_t >= 1.0 {
                break;
            }
        }
    }
}

fn make_cb(
    mon_rc: RECT,
    src_rc: RECT,
    dst_rc: RECT,
    progress: f32,
    intensity_pct: u8,
    fx: WindowMinimizeFx,
    edge: MacDockEdge,
) -> FxConstBuf {
    let mw = (mon_rc.right - mon_rc.left).max(1) as f32;
    let mh = (mon_rc.bottom - mon_rc.top).max(1) as f32;
    let norm = |r: RECT| -> [f32; 4] {
        [
            (r.left - mon_rc.left) as f32 / mw,
            (r.top - mon_rc.top) as f32 / mh,
            (r.right - mon_rc.left) as f32 / mw,
            (r.bottom - mon_rc.top) as f32 / mh,
        ]
    };
    let edge_id = match edge {
        MacDockEdge::Bottom => 0.0,
        MacDockEdge::Top => 1.0,
        MacDockEdge::Left => 2.0,
        MacDockEdge::Right => 3.0,
    };
    FxConstBuf {
        src_rect: norm(src_rc),
        dst_rect: norm(dst_rc),
        params0: [
            progress.clamp(0.0, 1.0),
            (intensity_pct.min(100) as f32) / 100.0,
            fx.fx_id() as f32,
            edge_id,
        ],
        params1: [mw / mh, 0.0, 0.0, 0.0],
    }
}

fn set_dwm_transitions_disabled(hwnd: HWND, disabled: bool) {
    unsafe {
        let val: u32 = if disabled { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&val as *const u32) as *const c_void,
            size_of::<u32>() as u32,
        );
    }
}

fn primary_work_origin() -> (i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            (mi.rcWork.left, mi.rcWork.top)
        } else {
            (0, 0)
        }
    }
}

fn clamp_rect_into_monitor_if_offscreen(rc: RECT, mon_rc: RECT, work_rc: RECT) -> RECT {
    let w = (rc.right - rc.left).max(64);
    let h = (rc.bottom - rc.top).max(48);
    if !rect_is_valid_onscreen(rc)
        || rc.right <= mon_rc.left + 16
        || rc.left >= mon_rc.right - 16
        || rc.bottom <= mon_rc.top + 16
        || rc.top >= mon_rc.bottom - 16
    {
        return work_rc;
    }
    let _ = (w, h);
    rc
}

fn resolve_restore_cmd_and_rect(
    hwnd: HWND,
    mon_rc: RECT,
    work_rc: RECT,
) -> (SHOW_WINDOW_CMD, RECT) {
    unsafe {
        let mut wp = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(hwnd, &mut wp).is_ok() {
            let was_max = (wp.flags.0 & WPF_RESTORETOMAXIMIZED.0) != 0;
            if was_max {
                return (SW_SHOWMAXIMIZED, work_rc);
            }
            if let Some(cached) = last_known_window_rect(hwnd) {
                return (
                    SW_RESTORE,
                    clamp_rect_into_monitor_if_offscreen(cached, mon_rc, work_rc),
                );
            }
            let nr = wp.rcNormalPosition;
            if (nr.right - nr.left) >= 64 && (nr.bottom - nr.top) >= 48 {
                // `rcNormalPosition` is in primary-monitor workspace coordinates (NOT secondary
                // monitor `work_rc.left`, which would double-offset multi-monitor windows!).
                let (ox, oy) = primary_work_origin();
                let screen_rc = RECT {
                    left: nr.left + ox,
                    top: nr.top + oy,
                    right: nr.right + ox,
                    bottom: nr.bottom + oy,
                };
                return (
                    SW_RESTORE,
                    clamp_rect_into_monitor_if_offscreen(screen_rc, mon_rc, work_rc),
                );
            }
        }
        (SW_RESTORE, work_rc)
    }
}

fn restore_and_focus_window(hwnd: HWND, cmd: SHOW_WINDOW_CMD) {
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let _ = ShowWindowAsync(hwnd, cmd);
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
        let _ = SetForegroundWindow(target);
        if GetForegroundWindow() == target {
            return;
        }
        // Background FX worker thread did not directly receive the mouse click, so safely attach
        // to non-hung foreground/target queues to ensure restored apps reliably take focus.
        let fg = GetForegroundWindow();
        let fg_hung = !fg.0.is_null() && IsHungAppWindow(fg).as_bool();
        let tgt_hung = IsHungAppWindow(target).as_bool();
        if !fg_hung && !tgt_hung {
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
        }
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fx_hlsl_compiles_cleanly() {
        let vs = crate::live_wallpaper_shaders::compile_hlsl(WINDOW_FX_HLSL, "vs_main", "vs_4_0")
            .expect("window_fx VS HLSL must compile");
        let ps = crate::live_wallpaper_shaders::compile_hlsl(WINDOW_FX_HLSL, "ps_main", "ps_4_0")
            .expect("window_fx PS HLSL must compile");
        assert!(vs.len() > 64 && ps.len() > 64);
    }

    #[test]
    fn all_6_window_fx_evaluate_cleanly_across_all_4_dock_edges() {
        let src = (120.0, 80.0, 920.0, 620.0);
        let dsts = [
            (MacDockEdge::Bottom, (500.0, 740.0, 548.0, 788.0)),
            (MacDockEdge::Top, (500.0, 12.0, 548.0, 60.0)),
            (MacDockEdge::Left, (12.0, 360.0, 60.0, 408.0)),
            (MacDockEdge::Right, (1220.0, 360.0, 1268.0, 408.0)),
        ];
        for &fx in &WindowMinimizeFx::ALL {
            for &(edge, dst) in &dsts {
                // At p = 0.0, every corner matches src_rect closely and alpha == 1.0
                for &(u, v) in &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let e0 = eval_fx_vertex(u, v, src, dst, 0.0, 0.68, fx, edge);
                    assert!(e0.x.is_finite() && e0.y.is_finite());
                    assert!((e0.x - (src.0 + u * (src.2 - src.0))).abs() < 2.0);
                    assert!((e0.y - (src.1 + v * (src.3 - src.1))).abs() < 2.0);
                    assert!(e0.alpha >= 0.99);

                    // Mid-flight finite & visible
                    let em = eval_fx_vertex(u, v, src, dst, 0.48, 0.68, fx, edge);
                    assert!(em.x.is_finite() && em.y.is_finite());
                    assert!(em.alpha >= 0.0 && em.alpha <= 1.0);

                    // End of animation fades cleanly to 0
                    let e1 = eval_fx_vertex(u, v, src, dst, 1.0, 0.68, fx, edge);
                    assert!(e1.x.is_finite() && e1.y.is_finite());
                    assert!(e1.alpha <= 0.01);
                }
            }
        }
    }

    #[test]
    fn genie_funnel_narrows_strictly_toward_dock_icon() {
        let src = (100.0, 60.0, 900.0, 600.0);
        let dst = (480.0, 740.0, 520.0, 780.0);
        let top_l = eval_fx_vertex(0.0, 0.0, src, dst, 0.42, 0.72, WindowMinimizeFx::Genie, MacDockEdge::Bottom);
        let top_r = eval_fx_vertex(1.0, 0.0, src, dst, 0.42, 0.72, WindowMinimizeFx::Genie, MacDockEdge::Bottom);
        let mid_l = eval_fx_vertex(0.0, 0.5, src, dst, 0.42, 0.72, WindowMinimizeFx::Genie, MacDockEdge::Bottom);
        let mid_r = eval_fx_vertex(1.0, 0.5, src, dst, 0.42, 0.72, WindowMinimizeFx::Genie, MacDockEdge::Bottom);
        let bot_l = eval_fx_vertex(0.0, 1.0, src, dst, 0.42, 0.72, WindowMinimizeFx::Genie, MacDockEdge::Bottom);
        let bot_r = eval_fx_vertex(1.0, 1.0, src, dst, 0.42, 0.72, WindowMinimizeFx::Genie, MacDockEdge::Bottom);
        let w_top = top_r.x - top_l.x;
        let w_mid = mid_r.x - mid_l.x;
        let w_bot = bot_r.x - bot_l.x;
        assert!(
            w_top > w_mid && w_mid > w_bot,
            "Genie funnel must pinch monotonically toward dock icon: top={}, mid={}, bot={}",
            w_top,
            w_mid,
            w_bot
        );
    }

    #[test]
    fn rect_validation_rejects_minimized_minus_32000_coords_and_accepts_onscreen() {
        let iconic_rc = RECT {
            left: -32000,
            top: -32000,
            right: -31840,
            bottom: -31972,
        };
        assert!(!rect_is_valid_onscreen(iconic_rc));
        let iconic_tall = RECT {
            left: -32000,
            top: -32000,
            right: -31000,
            bottom: -31200,
        };
        assert!(!rect_is_valid_onscreen(iconic_tall));
        let normal_rc = RECT {
            left: 120,
            top: 80,
            right: 980,
            bottom: 720,
        };
        assert!(rect_is_valid_onscreen(normal_rc));
        // Secondary monitor to the left of primary (e.g. -1920..0) must still be accepted!
        let left_mon_rc = RECT {
            left: -1800,
            top: 100,
            right: -400,
            bottom: 850,
        };
        assert!(rect_is_valid_onscreen(left_mon_rc));
    }

    #[test]
    fn minimize_src_rect_recovers_after_window_already_minimized() {
        unsafe {
            let hmod = GetModuleHandleW(None).unwrap();
            let hinst = HINSTANCE(hmod.0);
            let cls = w!("AutumnFxMinTestWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(fx_overlay_wnd_proc),
                hInstance: hinst,
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls,
                w!("FX Min Test"),
                windows::Win32::UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW,
                160,
                120,
                640,
                420,
                None,
                None,
                Some(hinst),
                None,
            )
            .expect("create test window");
            let _ = ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE);
            assert!(!is_window_uipi_protected(hwnd), "Own process window must never be UIPI-protected");

            let live = note_window_rect_if_visible(hwnd).expect("visible rect before minimize");
            assert!(rect_is_valid_onscreen(live));

            // Simulate Windows minimizing the window BEFORE async EVENT_SYSTEM_MINIMIZESTART runs
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
            assert!(IsIconic(hwnd).as_bool());
            assert!(
                visible_window_rect(hwnd).is_none(),
                "visible_window_rect must reject minimized window"
            );

            let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
            let resolved_cached = resolve_minimize_src_rect(hwnd, mon, mon)
                .expect("must recover pre-minimize rect from cache");
            assert!(rect_is_valid_onscreen(resolved_cached));
            assert_eq!(resolved_cached, live);

            // Even with cache cleared (first-ever untouched window), GetWindowPlacement recovers valid onscreen rect!
            if let Ok(mut map) = last_onscreen_rects_map().lock() {
                map.remove(&(hwnd.0 as isize));
            }
            let resolved_wp = resolve_minimize_src_rect(hwnd, mon, mon)
                .expect("must recover pre-minimize rect from GetWindowPlacement");
            assert!(rect_is_valid_onscreen(resolved_wp));
            assert!((resolved_wp.right - resolved_wp.left) >= 500);
            assert!((resolved_wp.bottom - resolved_wp.top) >= 300);

            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn frame_content_check_rejects_black_chromium_printwindow_and_accepts_dark_ui() {
        let (w, h) = (320u32, 200u32);
        // 1. Pitch-black failed Electron/Chromium PrintWindow with only a 2px grey border -> MUST REJECT!
        let mut broken = vec![0u8; (w * h * 4) as usize];
        for x in 0..w {
            let o = (x * 4) as usize;
            broken[o] = 60;
            broken[o + 1] = 60;
            broken[o + 2] = 60;
            broken[o + 3] = 255;
        }
        assert!(
            !frame_has_real_content(&broken, w, h),
            "Failed black GPU capture with only top border pixels must be rejected"
        );

        // 2. Real dark-mode UI (like Antigravity / Task Manager: dark #18181c background + subtle text) -> MUST ACCEPT!
        let mut dark_ui = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let o = ((y * w + x) * 4) as usize;
                let bright = (x % 32 < 8) && (y % 24 < 6);
                dark_ui[o] = if bright { 190 } else { 28 };
                dark_ui[o + 1] = if bright { 185 } else { 24 };
                dark_ui[o + 2] = if bright { 180 } else { 24 };
                dark_ui[o + 3] = 255;
            }
        }
        assert!(
            frame_has_real_content(&dark_ui, w, h),
            "Authentic dark-mode app screenshot must be accepted"
        );
    }

    #[test]
    fn win_d_multi_window_burst_detector_trips_on_two_distinct_windows() {
        if let Ok(mut q) = recent_native_burst_queue().lock() {
            q.clear();
        }
        let t0 = Instant::now();
        assert!(!record_native_minimize_and_check_burst(1001, t0));
        // Same window duplicate event within 20ms is NOT a Win+D burst
        assert!(!record_native_minimize_and_check_burst(
            1001,
            t0 + Duration::from_millis(20)
        ));
        // Second distinct window within 40ms IS a Win+D / Win+M batch minimize burst!
        assert!(record_native_minimize_and_check_burst(
            2002,
            t0 + Duration::from_millis(40)
        ));
        if let Ok(mut q) = recent_native_burst_queue().lock() {
            q.clear();
        }
    }

    #[test]
    fn virtual_desktop_switch_and_off_desktop_game_guards_block_cross_desktop_genie() {
        let d1 = [1u8; 16];
        let d2 = [2u8; 16];

        // 1. Virtual Desktop GUID transition detector: first observation seeds cleanly; switch trips!
        let mut tracked = None;
        assert!(!update_tracked_virtual_desktop(&mut tracked, Some(d2)));
        assert!(!update_tracked_virtual_desktop(&mut tracked, Some(d2)));
        assert!(
            update_tracked_virtual_desktop(&mut tracked, Some(d1)),
            "Switching from Desktop 2 -> Desktop 1 must trip suppression"
        );
        assert!(!update_tracked_virtual_desktop(&mut tracked, Some(d1)));
        assert!(!update_tracked_virtual_desktop(&mut tracked, None));

        // 2. Per-window tracked desktop membership (catches elevated anti-cheat games like Genshin
        //    when IVirtualDesktopManager returns E_ACCESSDENIED -> None!)
        let genshin_key: isize = 0x55AA_1234;
        record_window_desktop_guid(genshin_key, Some(d2));
        assert!(!is_window_from_other_tracked_desktop(genshin_key, Some(d2)));
        assert!(is_window_from_other_tracked_desktop(genshin_key, Some(d1)));

        // Combined off-desktop decision table:
        // - DWM-cloaked -> always off-desktop
        assert!(classify_window_off_current_desktop(true, Some(true), false));
        // - VDM says false -> always off-desktop
        assert!(classify_window_off_current_desktop(false, Some(false), false));
        // - VDM confirms true (e.g. window moved to Desktop 1) -> allowed even if old cache differed
        assert!(!classify_window_off_current_desktop(false, Some(true), true));
        // - VDM unavailable (elevated game) -> uses tracked desktop mismatch!
        assert!(classify_window_off_current_desktop(false, None, true));
        assert!(!classify_window_off_current_desktop(false, None, false));

        // 3. Captionless fullscreen game auto-minimize guard:
        //    blocks borderless/exclusive fullscreen games (WS_POPUP, covers monitor),
        //    allows normal maximized apps (Edge/VS Code/Explorer with WS_CAPTION or WS_THICKFRAME)!
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let windowed = RECT { left: 100, top: 100, right: 1380, bottom: 820 };
        assert!(
            classify_captionless_fullscreen_game(mon, mon, WS_POPUP.0, false),
            "Borderless/exclusive fullscreen game must be excluded from native auto-minimize FX"
        );
        assert!(
            !classify_captionless_fullscreen_game(mon, mon, WS_CAPTION.0 | WS_THICKFRAME.0, true),
            "Maximized normal browser/IDE must keep native Genie minimize FX"
        );
        assert!(
            !classify_captionless_fullscreen_game(mon, mon, WS_THICKFRAME.0, false),
            "Borderless resizable app (custom titlebar) must keep native Genie minimize FX"
        );
        assert!(
            !classify_captionless_fullscreen_game(windowed, mon, WS_POPUP.0, false),
            "Non-fullscreen popup window must not be treated as fullscreen game"
        );

        if let Ok(mut map) = last_window_desktop_map().lock() {
            map.remove(&genshin_key);
        }
    }
}
