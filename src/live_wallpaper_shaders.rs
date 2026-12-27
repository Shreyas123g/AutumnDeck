//! Multi-pass Direct3D 11 GPU physics & optical simulation engine for AutumnDeck Live Wallpaper Themes.
//!
//! All 6 themes run natively on D3D11 with ping-pong `R16G16B16A16_FLOAT` simulation textures
//! and native monitor-resolution optical display passes (zero Chromium bloat, ~1-3% GPU,
//! 0% GPU when paused behind maximized windows).

use std::ffi::{c_char, c_void, CString};
use std::mem::size_of;
use std::ptr::null;
use std::sync::OnceLock;

use windows::core::{s, w, Interface};
use windows::Win32::Foundation::{HMODULE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11Resource, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FILTER_ANISOTROPIC, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_TEXTURE_ADDRESS_WRAP, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE, D3D11_USAGE_STAGING,
    D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetParent, WindowFromPoint,
};

use crate::config::LiveWallpaperTheme;

#[cfg(test)]
const SIM_W: u32 = 640;
#[cfg(test)]
const SIM_H: u32 = 360;
#[cfg(not(test))]
const SIM_W: u32 = 1280;
#[cfg(not(test))]
const SIM_H: u32 = 720;
const VK_LBUTTON_CODE: i32 = 0x01;

// ============================================================================
// Dynamic d3dcompiler_47.dll Loader (ships built-in on Windows 10/11)
// ============================================================================

type D3DCompileFn = unsafe extern "system" fn(
    p_src_data: *const c_void,
    src_data_size: usize,
    p_source_name: *const c_char,
    p_defines: *const c_void,
    p_include: *const c_void,
    p_entrypoint: *const c_char,
    p_target: *const c_char,
    flags1: u32,
    flags2: u32,
    pp_code: *mut Option<ID3DBlob>,
    pp_error_msgs: *mut Option<ID3DBlob>,
) -> i32;

fn load_d3d_compile() -> Option<D3DCompileFn> {
    static FN_PTR: OnceLock<Option<usize>> = OnceLock::new();
    let addr = *FN_PTR.get_or_init(|| unsafe {
        let hmod: HMODULE = LoadLibraryW(w!("d3dcompiler_47.dll")).ok()?;
        let proc = GetProcAddress(hmod, s!("D3DCompile"))?;
        Some(proc as usize)
    });
    addr.map(|p| unsafe { std::mem::transmute::<usize, D3DCompileFn>(p) })
}

fn hash_shader_key(source: &str, entry: &str, target: &str, opt_flags: u32) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let flags_bytes = opt_flags.to_le_bytes();
    for chunk in [
        b"dxbc_v2\0".as_slice(),
        source.as_bytes(),
        b"\0",
        entry.as_bytes(),
        b"\0",
        target.as_bytes(),
        b"\0",
        &flags_bytes,
    ] {
        for &b in chunk {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

#[cfg(not(test))]
fn disk_dxbc_cache_path(key: u64) -> Option<std::path::PathBuf> {
    let dir = crate::config::app_data_dir().join("shader_cache");
    Some(dir.join(format!("{:016x}.dxbc", key)))
}

pub(crate) fn compile_hlsl(source: &str, entry: &str, target: &str) -> Result<Vec<u8>, String> {
    static DXBC_CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<u64, Vec<u8>>>> =
        OnceLock::new();
    let cache = DXBC_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    // Keep peak GPU runtime shader speed while avoiding multi-second O3 FXC unroll hangs:
    // - >12KB (Observable Universe 3D, Solar Orrery, Earth, Mars, etc.): O1 (0) -> ~1ms/frame runtime
    // - <=12KB: O3 (1<<15) -> peak runtime speed, <150ms compile
    // Persistent disk DXBC cache (`shader_cache/*.dxbc`) makes every repeat launch load in ~1ms!
    let opt_flags: u32 = if source.len() > 12_000 { 0 } else { 1 << 15 };
    let key = hash_shader_key(source, entry, target, opt_flags);
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Ok(hit.clone());
        }
    }
    #[cfg(not(test))]
    if let Some(path) = disk_dxbc_cache_path(key) {
        if let Ok(bytes) = std::fs::read(&path) {
            if bytes.len() >= 32 && &bytes[0..4] == b"DXBC" {
                if let Ok(mut guard) = cache.lock() {
                    guard.insert(key, bytes.clone());
                }
                return Ok(bytes);
            }
        }
    }
    let d3d_compile =
        load_d3d_compile().ok_or_else(|| "d3dcompiler_47.dll unavailable".to_string())?;
    let entry_c = CString::new(entry).map_err(|_| "bad entry".to_string())?;
    let target_c = CString::new(target).map_err(|_| "bad target".to_string())?;
    let mut code_blob: Option<ID3DBlob> = None;
    let mut err_blob: Option<ID3DBlob> = None;
    let hr = unsafe {
        d3d_compile(
            source.as_ptr() as *const c_void,
            source.len(),
            null(),
            null(),
            null(),
            entry_c.as_ptr(),
            target_c.as_ptr(),
            opt_flags,
            0,
            &mut code_blob,
            &mut err_blob,
        )
    };
    if hr < 0 {
        let msg = err_blob
            .as_ref()
            .map(|b| unsafe {
                let ptr = b.GetBufferPointer() as *const u8;
                let len = b.GetBufferSize();
                if !ptr.is_null() && len > 0 {
                    String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned()
                } else {
                    format!("HRESULT 0x{:08X}", hr as u32)
                }
            })
            .unwrap_or_else(|| format!("HRESULT 0x{:08X}", hr as u32));
        return Err(format!("HLSL compile {} ({}) failed: {}", entry, target, msg));
    }
    let blob = code_blob.ok_or_else(|| "D3DCompile returned null blob".to_string())?;
    let bytes = unsafe {
        let ptr = blob.GetBufferPointer() as *const u8;
        let len = blob.GetBufferSize();
        if ptr.is_null() || len == 0 {
            return Err("Empty shader bytecode".to_string());
        }
        std::slice::from_raw_parts(ptr, len).to_vec()
    };
    #[cfg(not(test))]
    if bytes.len() >= 32 && &bytes[0..4] == b"DXBC" {
        if let Some(path) = disk_dxbc_cache_path(key) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, &bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, bytes.clone());
    }
    Ok(bytes)
}

// ============================================================================
// Constant Buffer & Input State
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy)]
struct ShaderUniforms {
    res_time: [f32; 4],     // xy = display w/h, z = elapsed time, w = dt
    sim_res: [f32; 4],      // xy = sim w/h, z = speed, w = variant (0 or 1)
    mouse: [f32; 4],        // xy = current responsive pointer uv, zw = prev pointer uv
    mouse_vel: [f32; 4],    // xy = cursor vel uv/s, z = cursor_active, w = click_pulse
    audio: [f32; 4],        // x = bass, y = mid, z = treble, w = energy
    extra: [f32; 4],        // x = frame_idx, y = mouse_react, z = day_phase, w = has_custom_bg
    ripples: [[f32; 4]; 8], // xy = click uv, z = birth_time, w = intensity
    interact: [f32; 4],     // xy = focus_uv, z = selected_id/flags, w = focus_mix
    pan: [f32; 4],          // x = 360+ orbit yaw rad, y = edge-pan dir/vel hint, zw = damped cam cursor uv
    shells0: [f32; 4],      // K, L, M, N exact electron shell counts (Periodic Table)
    shells1: [f32; 4],      // O, P, Q exact electron counts + total shell count (1..=7)
    span_rect: [f32; 4],    // multi-monitor Ultrawide Span UV sub-rect (u0, v0, du, dv)
}

impl Default for ShaderUniforms {
    fn default() -> Self {
        Self {
            res_time: [1920.0, 1080.0, 0.0, 1.0 / 60.0],
            sim_res: [SIM_W as f32, SIM_H as f32, 1.0, 0.0],
            mouse: [0.5, 0.5, 0.5, 0.5],
            mouse_vel: [0.0, 0.0, 0.0, 0.0],
            audio: [0.0; 4],
            extra: [0.0, 1.0, 0.35, 0.0],
            ripples: [[0.5, 0.5, -100.0, 0.0]; 8],
            interact: [0.5, 0.5, 0.0, 0.0],
            pan: [0.0, 0.0, 0.5, 0.5],
            shells0: [0.0; 4],
            shells1: [0.0; 4],
            span_rect: [0.0, 0.0, 1.0, 1.0],
        }
    }
}

struct PingPongTarget {
    _tex: [ID3D11Texture2D; 2],
    rtv: [ID3D11RenderTargetView; 2],
    srv: [ID3D11ShaderResourceView; 2],
    read_idx: usize,
}

impl PingPongTarget {
    fn new(dev: &ID3D11Device, w: u32, h: u32) -> Result<Self, String> {
        let mk = || -> Result<(ID3D11Texture2D, ID3D11RenderTargetView, ID3D11ShaderResourceView), String> {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex_opt = None;
            unsafe {
                dev.CreateTexture2D(&desc, None, Some(&mut tex_opt))
                    .map_err(|e| format!("CreateTexture2D sim: {}", e))?;
            }
            let tex = tex_opt.ok_or_else(|| "null sim tex".to_string())?;
            let mut rtv_opt = None;
            let mut srv_opt = None;
            unsafe {
                dev.CreateRenderTargetView(&tex, None, Some(&mut rtv_opt))
                    .map_err(|e| format!("CreateRTV sim: {}", e))?;
                dev.CreateShaderResourceView(&tex, None, Some(&mut srv_opt))
                    .map_err(|e| format!("CreateSRV sim: {}", e))?;
            }
            Ok((
                tex,
                rtv_opt.ok_or_else(|| "null sim rtv".to_string())?,
                srv_opt.ok_or_else(|| "null sim srv".to_string())?,
            ))
        };
        let (t0, r0, s0) = mk()?;
        let (t1, r1, s1) = mk()?;
        Ok(Self {
            _tex: [t0, t1],
            rtv: [r0, r1],
            srv: [s0, s1],
            read_idx: 0,
        })
    }

    fn read_srv(&self) -> ID3D11ShaderResourceView {
        self.srv[self.read_idx].clone()
    }

    fn write_rtv(&self) -> ID3D11RenderTargetView {
        self.rtv[1 - self.read_idx].clone()
    }

    fn swap(&mut self) {
        self.read_idx = 1 - self.read_idx;
    }

    fn clear_zero(&self, ctx: &ID3D11DeviceContext) {
        let zero = [0.0f32; 4];
        unsafe {
            ctx.ClearRenderTargetView(&self.rtv[0], &zero);
            ctx.ClearRenderTargetView(&self.rtv[1], &zero);
        }
    }
}

struct CompiledThemeShaders {
    theme: LiveWallpaperTheme,
    sim_a: ID3D11PixelShader,
    sim_b: Option<ID3D11PixelShader>,
    display: ID3D11PixelShader,
    scene_art_srv: Option<ID3D11ShaderResourceView>,
    scene_mask_srv: Option<ID3D11ShaderResourceView>,
    needs_sim_b: bool,
    warmup_steps: u32,
    substeps_per_frame: u32,
}

static SCENE_AUTUMN_SHRINE_JPG: &[u8] = include_bytes!("../assets/live_scenes/autumn_shrine.jpg");
static SCENE_AUTUMN_SHRINE_MASK: &[u8] =
    include_bytes!("../assets/live_scenes/autumn_shrine_mask.png");
static SCENE_ANIME_SILHOUETTE_JPG: &[u8] =
    include_bytes!("../assets/live_scenes/anime_silhouette.jpg");
static SCENE_ANIME_SILHOUETTE_MASK: &[u8] =
    include_bytes!("../assets/live_scenes/anime_silhouette_mask.png");
static SCENE_MIDNIGHT_ALLEY_JPG: &[u8] = include_bytes!("../assets/live_scenes/midnight_alley.jpg");
static SCENE_MIDNIGHT_ALLEY_MASK: &[u8] =
    include_bytes!("../assets/live_scenes/midnight_alley_mask.png");
static SCENE_MIDNIGHT_KONBINI_JPG: &[u8] =
    include_bytes!("../assets/live_scenes/midnight_konbini.jpg");
static SCENE_MIDNIGHT_KONBINI_MASK: &[u8] =
    include_bytes!("../assets/live_scenes/midnight_konbini_mask.png");

pub(crate) fn decode_embedded_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    unsafe {
        let co_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = co_hr.is_ok();
        let res = (|| -> Result<(Vec<u8>, u32, u32), String> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("WIC factory: {}", e))?;
            let stream = wic.CreateStream().map_err(|e| format!("WIC stream: {}", e))?;
            stream
                .InitializeFromMemory(bytes)
                .map_err(|e| format!("WIC init mem: {}", e))?;
            let dec = wic
                .CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)
                .map_err(|e| format!("WIC decoder: {}", e))?;
            let frame = dec.GetFrame(0).map_err(|e| format!("WIC frame: {}", e))?;
            let conv = wic
                .CreateFormatConverter()
                .map_err(|e| format!("WIC conv: {}", e))?;
            conv.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| format!("WIC conv init: {}", e))?;
            let mut w = 0u32;
            let mut h = 0u32;
            conv.GetSize(&mut w, &mut h)
                .map_err(|e| format!("WIC size: {}", e))?;
            if w == 0 || h == 0 {
                return Err("WIC decoded empty image".to_string());
            }
            let stride = w * 4;
            let mut buf = vec![0u8; (stride as usize) * (h as usize)];
            conv.CopyPixels(null(), stride, &mut buf)
                .map_err(|e| format!("WIC copy: {}", e))?;
            Ok((buf, w, h))
        })();
        if did_init {
            CoUninitialize();
        }
        res
    }
}

fn create_rgba_srv(
    dev: &ID3D11Device,
    rgba: &[u8],
    w: u32,
    h: u32,
) -> Result<ID3D11ShaderResourceView, String> {
    // Hardware-accelerated full mipchain + 16x Anisotropic supersampling for 4K/8K textures
    // (skip mipgen for 320x180 pixel art & tiny 16x16 masks)
    if w >= 512 && h >= 256 {
        if let Ok(ctx) = unsafe { dev.GetImmediateContext() } {
            let mip_desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 0,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let mut tex_opt = None;
            if unsafe { dev.CreateTexture2D(&mip_desc, None, Some(&mut tex_opt)).is_ok() } {
                if let Some(tex) = tex_opt {
                    unsafe {
                        ctx.UpdateSubresource(
                            &tex,
                            0,
                            None,
                            rgba.as_ptr() as *const c_void,
                            w * 4,
                            0,
                        );
                    }
                    let mut srv_opt = None;
                    if unsafe { dev.CreateShaderResourceView(&tex, None, Some(&mut srv_opt)).is_ok() } {
                        if let Some(srv) = srv_opt {
                            unsafe {
                                ctx.GenerateMips(&srv);
                            }
                            return Ok(srv);
                        }
                    }
                }
            }
        }
    }

    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: rgba.as_ptr() as *const c_void,
        SysMemPitch: w * 4,
        SysMemSlicePitch: 0,
    };
    let mut tex_opt = None;
    unsafe {
        dev.CreateTexture2D(&desc, Some(&init), Some(&mut tex_opt))
            .map_err(|e| format!("CreateTexture2D scene: {}", e))?;
    }
    let tex = tex_opt.ok_or_else(|| "null scene tex".to_string())?;
    let mut srv_opt = None;
    unsafe {
        dev.CreateShaderResourceView(&tex, None, Some(&mut srv_opt))
            .map_err(|e| format!("CreateSRV scene: {}", e))?;
    }
    srv_opt.ok_or_else(|| "null scene srv".to_string())
}

fn load_scene_srvs(
    dev: &ID3D11Device,
    theme: LiveWallpaperTheme,
    high_res: bool,
) -> Result<(Option<ID3D11ShaderResourceView>, Option<ID3D11ShaderResourceView>), String> {
    #[cfg(feature = "store-plus")]
    if let Some(stem) = theme.plus_scene_id() {
        if let Some(dir) = crate::store_addon::resolve_plus_pack_dir("Scenes") {
            let art_path = dir.join(format!("{}.jpg", stem));
            let mask_path = dir.join(format!("{}_mask.png", stem));
            if let Ok(art_bytes) = std::fs::read(&art_path) {
                if let Ok((art_rgba, aw, ah)) = decode_embedded_rgba(&art_bytes) {
                    let art_srv = create_rgba_srv(dev, &art_rgba, aw, ah)?;
                    let mask_srv = if let Ok(mask_bytes) = std::fs::read(&mask_path) {
                        if let Ok((mask_rgba, mw, mh)) = decode_embedded_rgba(&mask_bytes) {
                            create_rgba_srv(dev, &mask_rgba, mw, mh).ok()
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let mask_srv = match mask_srv {
                        Some(m) => m,
                        None => {
                            let neutral = vec![0u8, 0, 0, 128].repeat(16 * 16);
                            create_rgba_srv(dev, &neutral, 16, 16)?
                        }
                    };
                    return Ok((Some(art_srv), Some(mask_srv)));
                }
            }
        }
        // Graceful fallback gradient texture if external Store Plus assets aren't installed locally
        let (c0, c1, c2) = theme.preview_palette(0);
        let (r0, g0, b0) = (((c0 >> 16) & 0xFF) as f32, ((c0 >> 8) & 0xFF) as f32, (c0 & 0xFF) as f32);
        let (r1, g1, b1) = (((c1 >> 16) & 0xFF) as f32, ((c1 >> 8) & 0xFF) as f32, (c1 & 0xFF) as f32);
        let (r2, g2, b2) = (((c2 >> 16) & 0xFF) as f32, ((c2 >> 8) & 0xFF) as f32, (c2 & 0xFF) as f32);
        let (fw, fh) = (128u32, 72u32);
        let mut rgba = vec![0u8; (fw * fh * 4) as usize];
        for y in 0..fh {
            let fy = y as f32 / (fh - 1) as f32;
            for x in 0..fw {
                let fx = x as f32 / (fw - 1) as f32;
                let glow = (1.0 - ((fx - 0.5).hypot(fy - 0.42) * 1.9)).clamp(0.0, 1.0).powi(2);
                let i = ((y * fw + x) * 4) as usize;
                rgba[i] = (r0 * (1.0 - fy) + r1 * fy + r2 * glow * 0.45).clamp(0.0, 255.0) as u8;
                rgba[i + 1] = (g0 * (1.0 - fy) + g1 * fy + g2 * glow * 0.45).clamp(0.0, 255.0) as u8;
                rgba[i + 2] = (b0 * (1.0 - fy) + b1 * fy + b2 * glow * 0.45).clamp(0.0, 255.0) as u8;
                rgba[i + 3] = 255;
            }
        }
        let art_srv = create_rgba_srv(dev, &rgba, fw, fh)?;
        let neutral = vec![0u8, 0, 0, 128].repeat(16 * 16);
        let mask_srv = create_rgba_srv(dev, &neutral, 16, 16)?;
        return Ok((Some(art_srv), Some(mask_srv)));
    }

    let pair = match theme {
        LiveWallpaperTheme::AutumnShrinePond => {
            Some((SCENE_AUTUMN_SHRINE_JPG, SCENE_AUTUMN_SHRINE_MASK))
        }
        LiveWallpaperTheme::AnimeMoonlitSilhouette => {
            Some((SCENE_ANIME_SILHOUETTE_JPG, SCENE_ANIME_SILHOUETTE_MASK))
        }
        LiveWallpaperTheme::MidnightRainyAlley => {
            Some((SCENE_MIDNIGHT_ALLEY_JPG, SCENE_MIDNIGHT_ALLEY_MASK))
        }
        LiveWallpaperTheme::MidnightKonbiniWindow => {
            Some((SCENE_MIDNIGHT_KONBINI_JPG, SCENE_MIDNIGHT_KONBINI_MASK))
        }
        _ => None,
    };
    if let Some((art_bytes, mask_bytes)) = pair {
        let (art_rgba, aw, ah) = decode_embedded_rgba(art_bytes)?;
        let (mask_rgba, mw, mh) = decode_embedded_rgba(mask_bytes)?;
        let art_srv = create_rgba_srv(dev, &art_rgba, aw, ah)?;
        let mask_srv = create_rgba_srv(dev, &mask_rgba, mw, mh)?;
        Ok((Some(art_srv), Some(mask_srv)))
    } else if let Some((art_rgba, aw, ah, mask_rgba, mw, mh)) =
        crate::live_wallpaper_atlases::bake_procedural_scene_pair(theme, high_res)?
    {
        let art_srv = create_rgba_srv(dev, &art_rgba, aw, ah)?;
        let mask_srv = create_rgba_srv(dev, &mask_rgba, mw, mh)?;
        Ok((Some(art_srv), Some(mask_srv)))
    } else {
        Ok((None, None))
    }
}

#[derive(Clone, Copy)]
pub struct LiveShaderStepConfig {
    pub theme: LiveWallpaperTheme,
    pub variant: u8,
    pub speed_pct: u8,
    pub mouse_react: bool,
    pub audio_react: bool,
    pub audio_bands: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct SpatialClockCacheKey {
    min_key: u32,
    use_24h: bool,
    clk_w: u32,
    clk_h: u32,
    style: u8,
    layout: u8,
    pos: u8,
    scale_pct: u8,
    x_pct: u8,
    y_pct: u8,
    used_ai: bool,
    show_date: bool,
    np_hash: u64,
}

fn hash_now_playing_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct LiveShaderRenderer {
    vs: ID3D11VertexShader,
    cbuf: ID3D11Buffer,
    samp_clamp: ID3D11SamplerState,
    samp_wrap: ID3D11SamplerState,
    sim_a: PingPongTarget,
    sim_b: PingPongTarget,
    active: Option<CompiledThemeShaders>,
    active_variant: u8,
    active_high_res: bool,
    custom_bg_path: String,
    custom_bg_srv: Option<ID3D11ShaderResourceView>,
    uniforms: ShaderUniforms,
    elapsed_sec: f32,
    frame_idx: u32,
    cursor_uv: (f32, f32),
    prev_cursor_uv: (f32, f32),
    cam_cursor_uv: (f32, f32),
    orbit_pan: (f32, f32),
    orbit_vel: (f32, f32),
    cursor_active: f32,
    cursor_initialized: bool,
    prev_lbtn_down: bool,
    ripple_cursor: usize,
    click_pulse: f32,
    warmup_pending: bool,
    interactive: crate::live_wallpaper_atlases::InteractiveThemeState,
    overlay_srv: Option<ID3D11ShaderResourceView>,
    last_aspect: f32,
    spatial_active: bool,
    spatial_renderer: Option<crate::spatial_photo_engine::SpatialGpuRenderer>,
    spatial_analysis: Option<crate::spatial_photo_engine::SpatialSceneAnalysis>,
    spatial_controls: crate::spatial_photo_engine::SpatialUserControls,
    spatial_use_24h: bool,
    spatial_now_playing: String,
    spatial_clock_key: SpatialClockCacheKey,
    spatial_last_mouse_react: bool,
    spatial_last_audio_bass: f32,
    spatial_photo_hash: u64,
    spatial_ai_notify: (HWND, u32),
    spatial_last_click_uv: (f32, f32),
    display_span_rect: [f32; 4],
    display_virtual_dims: Option<(u32, u32)>,
}

fn is_hwnd_desktop_layer(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut cur = hwnd;
    for _ in 0..4 {
        let mut buf = [0u16; 64];
        let len = unsafe { GetClassNameW(cur, &mut buf) };
        if len > 0 {
            let cls = String::from_utf16_lossy(&buf[..len as usize]);
            if cls == "SysListView32"
                || cls == "SHELLDLL_DefView"
                || cls == "Progman"
                || cls == "WorkerW"
                || cls == "AutumnDeckVideoCanvas"
                || cls == "AutumnDeckWallpaperHost"
            {
                return true;
            }
        }
        cur = unsafe { GetParent(cur).unwrap_or_default() };
        if cur.0.is_null() {
            break;
        }
    }
    false
}

fn current_day_phase() -> f32 {
    let secs = crate::config::unix_epoch_secs() % 86_400;
    (secs as f32) / 86_400.0
}

#[inline]
fn finite_clamp(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

impl LiveShaderRenderer {
    pub fn new(dev: &ID3D11Device) -> Result<Self, String> {
        let vs_bytes = compile_hlsl(COMMON_VS_HLSL, "VSMain", "vs_5_0")?;
        let mut vs_opt = None;
        unsafe {
            dev.CreateVertexShader(&vs_bytes, None, Some(&mut vs_opt))
                .map_err(|e| format!("CreateVertexShader: {}", e))?;
        }
        let vs = vs_opt.ok_or_else(|| "null vertex shader".to_string())?;

        let cb_desc = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<ShaderUniforms>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut cb_opt = None;
        unsafe {
            dev.CreateBuffer(&cb_desc, None, Some(&mut cb_opt))
                .map_err(|e| format!("CreateBuffer cbuf: {}", e))?;
        }
        let cbuf = cb_opt.ok_or_else(|| "null cbuf".to_string())?;

        let mk_samp = |addr| -> Result<ID3D11SamplerState, String> {
            let sd = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_ANISOTROPIC,
                AddressU: addr,
                AddressV: addr,
                AddressW: addr,
                MipLODBias: 0.0,
                MaxAnisotropy: 16,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                BorderColor: [0.0; 4],
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
            };
            let mut s_opt = None;
            unsafe {
                dev.CreateSamplerState(&sd, Some(&mut s_opt))
                    .map_err(|e| format!("CreateSamplerState: {}", e))?;
            }
            s_opt.ok_or_else(|| "null sampler".to_string())
        };
        let samp_clamp = mk_samp(D3D11_TEXTURE_ADDRESS_CLAMP)?;
        let samp_wrap = mk_samp(D3D11_TEXTURE_ADDRESS_WRAP)?;

        let sim_a = PingPongTarget::new(dev, SIM_W, SIM_H)?;
        let sim_b = PingPongTarget::new(dev, SIM_W, SIM_H)?;

        Ok(Self {
            vs,
            cbuf,
            samp_clamp,
            samp_wrap,
            sim_a,
            sim_b,
            active: None,
            active_variant: 0,
            active_high_res: false,
            custom_bg_path: String::new(),
            custom_bg_srv: None,
            uniforms: ShaderUniforms::default(),
            elapsed_sec: 0.0,
            frame_idx: 0,
            cursor_uv: (0.5, 0.5),
            prev_cursor_uv: (0.5, 0.5),
            cam_cursor_uv: (0.5, 0.5),
            orbit_pan: (0.0, 0.0),
            orbit_vel: (0.0, 0.0),
            cursor_active: 0.0,
            cursor_initialized: false,
            prev_lbtn_down: false,
            ripple_cursor: 0,
            click_pulse: 0.0,
            warmup_pending: true,
            interactive: crate::live_wallpaper_atlases::InteractiveThemeState::default(),
            overlay_srv: None,
            last_aspect: 16.0 / 9.0,
            spatial_active: false,
            spatial_renderer: None,
            spatial_analysis: None,
            spatial_controls: crate::spatial_photo_engine::SpatialUserControls::default(),
            spatial_use_24h: false,
            spatial_now_playing: String::new(),
            spatial_clock_key: SpatialClockCacheKey::default(),
            spatial_last_mouse_react: true,
            spatial_last_audio_bass: 0.0,
            spatial_photo_hash: 0,
            spatial_ai_notify: (HWND::default(), 0),
            spatial_last_click_uv: (0.5, 0.5),
            display_span_rect: [0.0, 0.0, 1.0, 1.0],
            display_virtual_dims: None,
        })
    }

    /// Sets the active Ultrawide Span UV sub-rect `(u0, v0, du, dv)` and virtual canvas resolution
    /// for seamless multi-monitor rendering across both Live Shaders and Spatial Photo 3D.
    pub fn set_display_span(&mut self, uv_rect: [f32; 4], virtual_dims: Option<(u32, u32)>) {
        self.display_span_rect = uv_rect;
        self.display_virtual_dims = virtual_dims;
        if let Some(ref mut sr) = self.spatial_renderer {
            sr.set_display_span(uv_rect, virtual_dims);
        }
    }

    pub fn set_spatial_ai_notify(&mut self, hwnd: HWND, msg: u32) {
        self.spatial_ai_notify = (hwnd, msg);
    }

    pub fn set_spatial_options(
        &mut self,
        ctrl: crate::spatial_photo_engine::SpatialUserControls,
        use_24h: bool,
    ) {
        self.spatial_controls = ctrl;
        self.spatial_use_24h = use_24h;
    }

    pub fn set_spatial_now_playing(&mut self, text: &str) {
        let trimmed = text.trim();
        if self.spatial_now_playing != trimmed {
            self.spatial_now_playing.clear();
            self.spatial_now_playing.push_str(trimmed);
        }
    }

    pub fn spatial_detected_label(&self) -> Option<String> {
        if !self.spatial_active {
            return None;
        }
        let an = self.spatial_analysis.as_ref()?;
        let base = if self.spatial_controls.fx_off {
            "Clean 3D".to_string()
        } else if let Some(ov) = self.spatial_controls.override_archetype {
            format!("{} (Manual)", ov.display_name())
        } else {
            format!("Auto FX: {}", an.archetype.display_name())
        };
        let art_suffix = if self.spatial_controls.clock_enabled {
            let art_name = an.effective_clock_art(&self.spatial_controls).display_name();
            if self.spatial_controls.auto_director {
                let look = an.active_auto_look(&self.spatial_controls);
                format!(" • Auto: {} • {}", look.layout_name(), art_name)
            } else {
                format!(" • {}", art_name)
            }
        } else {
            String::new()
        };
        if an.using_neural_depth {
            Some(format!("{}{} • HD 3D", base, art_suffix))
        } else {
            Some(format!("{}{}", base, art_suffix))
        }
    }

    pub fn apply_completed_neural_depth(
        &mut self,
        dev: &ID3D11Device,
        completed: &crate::ai_depth::CompletedNeuralDepth,
    ) -> bool {
        if !self.spatial_active
            || !self.spatial_controls.ai_depth_enabled
            || self.spatial_photo_hash != completed.content_hash
        {
            return false;
        }
        let (Some(ref mut an), Some(ref mut sr)) =
            (&mut self.spatial_analysis, &mut self.spatial_renderer)
        else {
            return false;
        };
        an.apply_external_depth_map(&completed.depth_luma, completed.w, completed.h);
        if sr.update_depth_and_fill(dev, an).is_err() {
            return false;
        }
        // Force immediate styled depth-clock re-render against the upgraded neural depth map
        self.spatial_clock_key = SpatialClockCacheKey::default();
        true
    }

    fn upload_spatial_photo_internal(
        &mut self,
        dev: &ID3D11Device,
        path_key: &str,
        bgra: &[u8],
        w: u32,
        h: u32,
    ) -> Result<(), String> {
        if self.spatial_renderer.is_none() {
            self.spatial_renderer = Some(crate::spatial_photo_engine::SpatialGpuRenderer::new(dev)?);
        }
        let Ok(ctx) = (unsafe { dev.GetImmediateContext() }) else {
            return Err("Spatial GetImmediateContext failed".to_string());
        };
        let content_hash = crate::ai_depth::compute_photo_content_hash(bgra, w, h);
        let mut analysis = crate::spatial_photo_engine::analyze_photo_bgra(bgra, w, h);
        if self.spatial_controls.ai_depth_enabled && crate::ai_depth::is_model_installed() {
            if let Some((luma, dw, dh)) = crate::ai_depth::load_cached_neural_depth(content_hash) {
                analysis.apply_external_depth_map(&luma, dw, dh);
            } else if !cfg!(test) {
                let _ = crate::ai_depth::request_async_neural_depth(
                    bgra,
                    w,
                    h,
                    content_hash,
                    self.spatial_ai_notify.0,
                    self.spatial_ai_notify.1,
                );
            }
        }
        let clk_w = w.clamp(640, 1920);
        let clk_h = h.clamp(360, 1080);
        let (t_str, d_str, min_key) =
            crate::spatial_photo_engine::format_local_clock_strings(self.spatial_use_24h);
        let qz = analysis.resolved_quiet_zone(&self.spatial_controls);
        let eff_style = analysis.effective_clock_style(&self.spatial_controls);
        let eff_layout = analysis.effective_clock_layout(&self.spatial_controls);
        let eff_pos = analysis.effective_clock_pos(&self.spatial_controls);
        let eff_scale_pct = analysis.effective_clock_scale_pct(&self.spatial_controls);
        let date_arg = if self.spatial_controls.clock_date_enabled {
            d_str.as_str()
        } else {
            ""
        };
        let np_str = if self.spatial_controls.show_now_playing {
            self.spatial_now_playing.as_str()
        } else {
            ""
        };
        let clk_buf = crate::spatial_photo_engine::render_spatial_depth_clock_v3_bgra(
            clk_w,
            clk_h,
            &t_str,
            date_arg,
            np_str,
            &qz,
            eff_style,
            eff_layout,
            eff_scale_pct,
        )
        .ok();
        let clk_arg = clk_buf.as_ref().map(|b| (b.as_slice(), clk_w, clk_h));
        let trans_opt = {
            let is_photo_switch = !self.custom_bg_path.is_empty()
                && self.custom_bg_path != "__spatial_fallback__"
                && path_key != "__spatial_fallback__"
                && !self.custom_bg_path.eq_ignore_ascii_case(path_key);
            if is_photo_switch && self.spatial_controls.transition_style < 8 {
                Some(self.spatial_controls.transition_style)
            } else {
                None
            }
        };
        if let Some(ref mut sr) = self.spatial_renderer {
            sr.upload_scene_with_transition(
                dev,
                &ctx,
                bgra,
                w,
                h,
                &analysis,
                clk_arg,
                trans_opt,
            )?;
        }
        let used_ai = analysis.using_neural_depth;
        self.spatial_analysis = Some(analysis);
        self.spatial_photo_hash = content_hash;
        self.spatial_clock_key = SpatialClockCacheKey {
            min_key,
            use_24h: self.spatial_use_24h,
            clk_w,
            clk_h,
            style: eff_style,
            layout: eff_layout,
            pos: eff_pos,
            scale_pct: eff_scale_pct,
            x_pct: self.spatial_controls.clock_x_pct,
            y_pct: self.spatial_controls.clock_y_pct,
            used_ai,
            show_date: self.spatial_controls.clock_date_enabled,
            np_hash: hash_now_playing_str(np_str),
        };
        self.custom_bg_path = path_key.to_string();
        Ok(())
    }

    pub fn set_custom_backdrop_bgra(
        &mut self,
        dev: &ID3D11Device,
        path_key: &str,
        bgra: &[u8],
        w: u32,
        h: u32,
    ) {
        if w == 0 || h == 0 || bgra.len() < (w as usize) * (h as usize) * 4 {
            self.clear_custom_backdrop();
            return;
        }
        if self.spatial_active {
            if self.upload_spatial_photo_internal(dev, path_key, bgra, w, h).is_ok() {
                return;
            }
        }
        let desc = D3D11_TEXTURE2D_DESC {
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
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: bgra.as_ptr() as *const c_void,
            SysMemPitch: w * 4,
            SysMemSlicePitch: 0,
        };
        let mut tex_opt = None;
        let ok = unsafe { dev.CreateTexture2D(&desc, Some(&init), Some(&mut tex_opt)).is_ok() };
        if ok {
            if let Some(tex) = tex_opt {
                let mut srv_opt = None;
                if unsafe { dev.CreateShaderResourceView(&tex, None, Some(&mut srv_opt)).is_ok() } {
                    self.custom_bg_srv = srv_opt;
                    self.custom_bg_path = path_key.to_string();
                    return;
                }
            }
        }
        self.clear_custom_backdrop();
    }

    pub fn clear_custom_backdrop(&mut self) {
        self.custom_bg_srv = None;
        self.custom_bg_path.clear();
    }

    pub fn custom_backdrop_path(&self) -> &str {
        &self.custom_bg_path
    }

    pub fn trigger_spatial_transition_preview(&mut self, dev: &ID3D11Device, style: u8) -> bool {
        if !self.spatial_active {
            return false;
        }
        let (Some(ref mut sr), Some(ref an)) = (&mut self.spatial_renderer, &self.spatial_analysis)
        else {
            return false;
        };
        sr.trigger_preview_transition(dev, an, style)
    }

    pub fn reset_simulation(&mut self, dev: &ID3D11Device) {
        if let Ok(ctx) = unsafe { dev.GetImmediateContext() } {
            self.sim_a.clear_zero(&ctx);
            self.sim_b.clear_zero(&ctx);
            if let Some(ref mut sr) = self.spatial_renderer {
                sr.reset_sim(&ctx);
            }
        }
        self.frame_idx = 0;
        self.elapsed_sec = 0.0;
        self.warmup_pending = true;
        self.click_pulse = 0.0;
        self.uniforms.ripples = [[0.5, 0.5, -100.0, 0.0]; 8];
        self.orbit_pan = (0.0, 0.0);
        self.orbit_vel = (0.0, 0.0);
        self.cam_cursor_uv = self.cursor_uv;
        self.uniforms.pan = [0.0, 0.0, self.cam_cursor_uv.0, self.cam_cursor_uv.1];
        self.interactive.reset();
        self.overlay_srv = None;
    }

    pub fn ensure_theme(
        &mut self,
        dev: &ID3D11Device,
        theme: LiveWallpaperTheme,
        variant: u8,
    ) -> Result<(), String> {
        self.ensure_theme_res(dev, theme, variant, !cfg!(test))
    }

    pub fn ensure_theme_res(
        &mut self,
        dev: &ID3D11Device,
        theme: LiveWallpaperTheme,
        variant: u8,
        high_res: bool,
    ) -> Result<(), String> {
        if theme == LiveWallpaperTheme::SpatialPhotoStudio {
            self.spatial_active = true;
            self.active = None;
            self.active_variant = variant;
            self.active_high_res = high_res;
            if self.spatial_renderer.is_none() {
                self.spatial_renderer =
                    Some(crate::spatial_photo_engine::SpatialGpuRenderer::new(dev)?);
            }
            let needs_scene = self
                .spatial_renderer
                .as_ref()
                .map(|sr| !sr.has_scene())
                .unwrap_or(true)
                || self.spatial_analysis.is_none();
            if needs_scene {
                let (fw, fh) = if high_res { (1280u32, 720u32) } else { (640u32, 360u32) };
                let fallback =
                    crate::spatial_photo_engine::synthesize_fallback_twilight_photo_bgra(fw, fh);
                self.upload_spatial_photo_internal(dev, "__spatial_fallback__", &fallback, fw, fh)?;
            }
            return Ok(());
        }
        self.spatial_active = false;
        let same_theme = self
            .active
            .as_ref()
            .map(|a| a.theme == theme)
            .unwrap_or(false);
        if same_theme {
            if high_res && !self.active_high_res {
                let (art_srv, mask_srv) = load_scene_srvs(dev, theme, true)?;
                if let Some(ref mut act) = self.active {
                    act.scene_art_srv = art_srv;
                    act.scene_mask_srv = mask_srv;
                }
                self.active_high_res = true;
                self.interactive.overlay_dirty = true;
            }
            if self.active_variant != variant {
                self.active_variant = variant;
                self.interactive.overlay_dirty = true;
                if theme == LiveWallpaperTheme::ObservableUniverse3D {
                    self.interactive.cosmos_tour = (variant & 1) == 1;
                    self.interactive.cosmos_tour_pause = 0.0;
                    self.interactive.cosmos_hud_dirty = true;
                }
            }
            return Ok(());
        }
        let compiled = compile_theme_pipeline(dev, theme, high_res)?;
        self.active = Some(compiled);
        self.active_variant = variant;
        self.active_high_res = high_res;
        self.reset_simulation(dev);
        if theme == LiveWallpaperTheme::ObservableUniverse3D {
            self.interactive.cosmos_tour = (variant & 1) == 1;
            self.interactive.cosmos_hud_dirty = true;
        }
        Ok(())
    }

    /// Zero-hook, anti-cheat safe desktop cursor & click tracker using `GetCursorPos` +
    /// `WindowFromPoint` (only activates clicks on desktop layer, never steals focus).
    pub fn poll_desktop_input(&mut self, mon_rect: RECT, dt: f32, mouse_react: bool) {
        let dt_c = finite_clamp(dt, 0.004, 0.05, 1.0 / 60.0);
        self.prev_cursor_uv = self.cursor_uv;
        self.click_pulse = (self.click_pulse - dt_c * 2.8).max(0.0);

        if !mouse_react {
            self.cursor_active = (self.cursor_active - dt_c * 3.0).max(0.0);
            self.uniforms.mouse_vel = [0.0, 0.0, self.cursor_active, self.click_pulse];
            return;
        }

        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_err() } {
            return;
        }
        let mw = (mon_rect.right - mon_rect.left).max(1) as f32;
        let mh = (mon_rect.bottom - mon_rect.top).max(1) as f32;
        self.last_aspect = (mw / mh).max(0.5);
        let raw_u = ((pt.x - mon_rect.left) as f32 / mw).clamp(0.0, 1.0);
        let raw_v = ((pt.y - mon_rect.top) as f32 / mh).clamp(0.0, 1.0);

        let over_desktop = unsafe { is_hwnd_desktop_layer(WindowFromPoint(pt)) };
        let inside_mon = pt.x >= mon_rect.left
            && pt.x < mon_rect.right
            && pt.y >= mon_rect.top
            && pt.y < mon_rect.bottom;

        self.step_cursor_kinematics(raw_u, raw_v, over_desktop, inside_mon, dt_c);

        let lbtn_down = unsafe { (GetAsyncKeyState(VK_LBUTTON_CODE) as u16 & 0x8000) != 0 };
        if let Some(ref act) = self.active {
            if act.theme == LiveWallpaperTheme::ObservableUniverse3D {
                let fg_desktop = unsafe { is_hwnd_desktop_layer(GetForegroundWindow()) };
                let (zoom_in_held, zoom_out_held) = if fg_desktop {
                    unsafe {
                        let key = |vk: i32| (GetAsyncKeyState(vk) as u16 & 0x8000) != 0;
                        // `+` (`0xBB` / numpad `0x6B`) or `PageUp` (`0x21`) zooms IN toward Earth
                        let zi = key(0xBB) || key(0x6B) || key(0x21);
                        // `-` (`0xBD` / numpad `0x6D`) or `PageDown` (`0x22`) zooms OUT toward 93B ly CMB
                        let zo = key(0xBD) || key(0x6D) || key(0x22);
                        (zi, zo)
                    }
                } else {
                    (false, false)
                };
                let cur = (
                    self.cam_cursor_uv.0,
                    self.cam_cursor_uv.1,
                    self.cursor_active * if mouse_react { 1.0 } else { 0.0 },
                    self.orbit_pan.0,
                );
                self.interactive.update_cosmos_input(
                    raw_u,
                    raw_v,
                    lbtn_down,
                    over_desktop,
                    inside_mon,
                    zoom_in_held,
                    zoom_out_held,
                    self.elapsed_sec,
                    self.last_aspect,
                    cur,
                    dt_c,
                );
            }
        }
        if lbtn_down && !self.prev_lbtn_down && inside_mon && over_desktop {
            self.push_ripple(raw_u, raw_v, 1.0);
            if let Some(ref act) = self.active {
                let cur = (
                    self.cam_cursor_uv.0,
                    self.cam_cursor_uv.1,
                    self.cursor_active * if mouse_react { 1.0 } else { 0.0 },
                    self.orbit_pan.0,
                );
                self.interactive.handle_click(
                    act.theme,
                    raw_u,
                    raw_v,
                    self.elapsed_sec,
                    self.last_aspect,
                    cur,
                );
            }
        }
        self.prev_lbtn_down = lbtn_down;
    }

    fn step_cursor_kinematics(
        &mut self,
        raw_u: f32,
        raw_v: f32,
        over_desktop: bool,
        inside_mon: bool,
        dt_c: f32,
    ) {
        let modal_open = self.interactive.selected_id.is_some();
        let is_cosmos = self
            .active
            .as_ref()
            .map(|a| a.theme == LiveWallpaperTheme::ObservableUniverse3D)
            .unwrap_or(false);
        let cosmos_ruler_on = is_cosmos && self.interactive.cosmos_show_scale_ruler;
        let cosmos_lock = cosmos_ruler_on && (self.interactive.cosmos_scrubbing || raw_u > 0.91);
        let mut target_vx = 0.0f32;
        if inside_mon {
            if !self.cursor_initialized {
                self.cursor_uv = (raw_u, raw_v);
                self.prev_cursor_uv = (raw_u, raw_v);
                self.cam_cursor_uv = (raw_u, raw_v);
                self.cursor_initialized = true;
            } else {
                let fast_s = (1.0 - (-dt_c * 24.0).exp()).clamp(0.18, 0.92);
                self.cursor_uv.0 += (raw_u - self.cursor_uv.0) * fast_s;
                self.cursor_uv.1 += (raw_v - self.cursor_uv.1) * fast_s;

                if over_desktop && !modal_open && !cosmos_lock {
                    // Silky critically-damped camera tracking so 3D spheres & star domes glide cleanly
                    let cam_s = (1.0 - (-dt_c * 8.5).exp()).clamp(0.05, 0.65);
                    self.cam_cursor_uv.0 += (raw_u - self.cam_cursor_uv.0) * cam_s;
                    self.cam_cursor_uv.1 += (raw_v - self.cam_cursor_uv.1) * cam_s;

                    // Continuous infinite 360-degree edge-glide when cursor holds near left/right desktop margin!
                    let margin = 0.065f32;
                    let max_spd = 1.65f32;
                    if raw_u < margin {
                        target_vx = -((margin - raw_u) / margin).clamp(0.0, 1.0).powf(1.5) * max_spd;
                    } else if raw_u > 1.0 - margin && !cosmos_ruler_on {
                        target_vx = ((raw_u - (1.0 - margin)) / margin).clamp(0.0, 1.0).powf(1.5) * max_spd;
                    }
                }
            }
            // Keep camera active while cursor stays on monitor so touching the dock or widgets never yanks backwards!
            self.cursor_active += (1.0 - self.cursor_active) * (1.0 - (-dt_c * 8.0).exp());
        } else {
            self.cursor_active = (self.cursor_active - dt_c * 2.5).max(0.0);
        }

        let vel_s = (1.0 - (-dt_c * 7.5).exp()).clamp(0.05, 0.65);
        self.orbit_vel.0 += (target_vx - self.orbit_vel.0) * vel_s;
        if self.orbit_vel.0.abs() < 0.001 && target_vx == 0.0 {
            self.orbit_vel.0 = 0.0;
        }
        // Signed wrap modulo 400*PI (exact integer multiple of 2*PI for 1.0x, 0.45x & 0.70x shaders)
        // preserving negative left-edge orbit values while preventing f32 drift over long uptime.
        const ORBIT_WRAP: f32 = 400.0 * std::f32::consts::PI;
        self.orbit_pan.0 += self.orbit_vel.0 * dt_c;
        if !self.orbit_pan.0.is_finite() {
            self.orbit_pan.0 = 0.0;
        } else if self.orbit_pan.0 > ORBIT_WRAP {
            self.orbit_pan.0 -= ORBIT_WRAP;
        } else if self.orbit_pan.0 < -ORBIT_WRAP {
            self.orbit_pan.0 += ORBIT_WRAP;
        }
        let edge_hint = if self.orbit_vel.0.abs() > 0.05 {
            (self.orbit_vel.0 / 1.65).clamp(-1.0, 1.0)
        } else {
            0.0
        };

        let vx = (self.cursor_uv.0 - self.prev_cursor_uv.0) / dt_c;
        let vy = (self.cursor_uv.1 - self.prev_cursor_uv.1) / dt_c;
        self.uniforms.mouse = [
            self.cursor_uv.0,
            self.cursor_uv.1,
            self.prev_cursor_uv.0,
            self.prev_cursor_uv.1,
        ];
        self.uniforms.mouse_vel = [
            vx.clamp(-4.0, 4.0),
            vy.clamp(-4.0, 4.0),
            self.cursor_active,
            self.click_pulse,
        ];
        self.uniforms.pan = [
            self.orbit_pan.0,
            edge_hint,
            self.cam_cursor_uv.0,
            self.cam_cursor_uv.1,
        ];
    }

    pub fn inject_interactive_click(
        &mut self,
        theme: LiveWallpaperTheme,
        u: f32,
        v: f32,
        aspect: f32,
    ) -> bool {
        if !u.is_finite() || !v.is_finite() {
            return false;
        }
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let aspect = finite_clamp(aspect, 0.5, 6.0, 16.0 / 9.0);
        self.push_ripple(u, v, 1.0);
        let cur = (
            self.cam_cursor_uv.0,
            self.cam_cursor_uv.1,
            self.cursor_active,
            self.orbit_pan.0,
        );
        self.interactive
            .handle_click(theme, u, v, self.elapsed_sec, aspect, cur)
    }

    pub fn push_ripple(&mut self, u: f32, v: f32, intensity: f32) {
        if !u.is_finite() || !v.is_finite() {
            return;
        }
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let intensity = finite_clamp(intensity, 0.0, 4.0, 1.0);
        let slot = self.ripple_cursor % 8;
        self.ripple_cursor = (self.ripple_cursor + 1) % 8;
        self.uniforms.ripples[slot] = [u, v, self.elapsed_sec, intensity];
        self.spatial_last_click_uv = (u, v);
        self.click_pulse = 1.0;
        self.uniforms.mouse_vel[3] = 1.0;
    }

    pub fn inject_synthetic_stroke(&mut self, u0: f32, v0: f32, u1: f32, v1: f32) {
        if !u0.is_finite() || !v0.is_finite() || !u1.is_finite() || !v1.is_finite() {
            return;
        }
        let (u0, v0) = (u0.clamp(0.0, 1.0), v0.clamp(0.0, 1.0));
        let (u1, v1) = (u1.clamp(0.0, 1.0), v1.clamp(0.0, 1.0));
        self.prev_cursor_uv = (u0, v0);
        self.cursor_uv = (u1, v1);
        self.cam_cursor_uv = (u1, v1);
        self.cursor_active = 1.0;
        self.cursor_initialized = true;
        self.uniforms.mouse = [u1, v1, u0, v0];
        self.uniforms.mouse_vel = [
            ((u1 - u0) * 14.0).clamp(-4.0, 4.0),
            ((v1 - v0) * 14.0).clamp(-4.0, 4.0),
            1.0,
            self.click_pulse,
        ];
        self.uniforms.pan = [self.orbit_pan.0, 0.0, u1, v1];
    }

    pub fn set_cosmos_options(
        &mut self,
        show_info_hud: bool,
        show_scale_ruler: bool,
        jump_epoch: Option<u8>,
    ) {
        if self.interactive.cosmos_show_info_hud != show_info_hud
            || self.interactive.cosmos_show_scale_ruler != show_scale_ruler
        {
            self.interactive.cosmos_show_info_hud = show_info_hud;
            self.interactive.cosmos_show_scale_ruler = show_scale_ruler;
            if !show_scale_ruler {
                self.interactive.cosmos_scrubbing = false;
            }
            self.interactive.cosmos_hud_dirty = true;
        }
        if let Some(ei) = jump_epoch {
            use crate::live_wallpaper_cosmos::{COSMOS_EPOCH_STOPS, COSMOS_Z_MAX};
            if let Some(&(ez, _, _)) = COSMOS_EPOCH_STOPS.get(ei as usize) {
                self.interactive.cosmos_zoom_target = ez.clamp(0.0, COSMOS_Z_MAX);
                self.interactive.cosmos_tour_pause = 0.0;
                self.interactive.selected_id = None;
                self.interactive.cosmos_hud_dirty = true;
            }
        }
    }

    #[cfg(test)]
    pub fn set_test_camera(&mut self, cam_u: f32, cam_v: f32, pan_x: f32) {
        self.cursor_uv = (cam_u, cam_v);
        self.prev_cursor_uv = (cam_u, cam_v);
        self.cam_cursor_uv = (cam_u, cam_v);
        self.orbit_pan.0 = pan_x;
        self.cursor_active = 1.0;
        self.cursor_initialized = true;
        self.uniforms.mouse = [cam_u, cam_v, cam_u, cam_v];
        self.uniforms.mouse_vel = [0.0, 0.0, 1.0, 0.0];
        let hint = if cam_u < 0.065 { -0.85 } else if cam_u > 0.935 { 0.85 } else { 0.0 };
        self.uniforms.pan = [pan_x, hint, cam_u, cam_v];
    }

    #[cfg(test)]
    pub fn set_test_cosmos_zoom(&mut self, z: f32) {
        let zc = z.clamp(0.0, crate::live_wallpaper_cosmos::COSMOS_Z_MAX);
        self.interactive.cosmos_zoom = zc;
        self.interactive.cosmos_zoom_target = zc;
        self.interactive.cosmos_zoom_vel = 0.0;
        self.interactive.cosmos_tour = false;
        self.interactive.cosmos_hud_dirty = true;
    }

    /// Steps stateful GPU ping-pong physics and renders native display resolution onto `dst_tex`.
    pub fn step_and_render(
        &mut self,
        dev: &ID3D11Device,
        dst_tex: &ID3D11Texture2D,
        dst_w: u32,
        dst_h: u32,
        dt: f32,
        cfg: LiveShaderStepConfig,
    ) -> Result<(), String> {
        if dst_w == 0 || dst_h == 0 {
            return Err(format!("Zero display target dimensions: {}x{}", dst_w, dst_h));
        }
        let want_high_res = (!cfg!(test) && (dst_w > 640 || dst_h > 400))
            || (cfg!(test) && dst_w >= 1280);
        self.ensure_theme_res(dev, cfg.theme, cfg.variant, want_high_res)?;
        let Ok(ctx) = (unsafe { dev.GetImmediateContext() }) else {
            return Err("GetImmediateContext failed".to_string());
        };
        let speed = (cfg.speed_pct.clamp(25, 200) as f32) / 100.0;
        let dt_step = finite_clamp(dt, 0.004, 0.04, 1.0 / 60.0) * speed;
        self.last_aspect = (dst_w as f32 / dst_h.max(1) as f32).clamp(0.5, 6.0);

        if cfg.theme == LiveWallpaperTheme::SpatialPhotoStudio {
            self.elapsed_sec += dt_step;
            if !self.elapsed_sec.is_finite() {
                self.elapsed_sec = 0.0;
            }
            let bass = if cfg.audio_react {
                finite_clamp(cfg.audio_bands[0], 0.0, 1.5, 0.0)
            } else {
                0.0
            };
            self.spatial_last_mouse_react = cfg.mouse_react;
            self.spatial_last_audio_bass = bass;
            // Refresh live Direct2D Depth Clock when minute, 12/24h, style, pos, scale, or neural depth changes!
            if self.spatial_controls.clock_enabled {
                let (t_str, d_str, min_key) =
                    crate::spatial_photo_engine::format_local_clock_strings(self.spatial_use_24h);
                let clk_w = dst_w.clamp(640, 1920);
                let clk_h = dst_h.clamp(360, 1080);
                let used_ai = self
                    .spatial_analysis
                    .as_ref()
                    .map(|a| a.using_neural_depth)
                    .unwrap_or(false);
                let date_arg = if self.spatial_controls.clock_date_enabled {
                    d_str.as_str()
                } else {
                    ""
                };
                let np_str = if self.spatial_controls.show_now_playing {
                    self.spatial_now_playing.as_str()
                } else {
                    ""
                };
                let (eff_style, eff_layout, eff_pos, eff_scale_pct) = self
                    .spatial_analysis
                    .as_ref()
                    .map(|an| {
                        (
                            an.effective_clock_style(&self.spatial_controls),
                            an.effective_clock_layout(&self.spatial_controls),
                            an.effective_clock_pos(&self.spatial_controls),
                            an.effective_clock_scale_pct(&self.spatial_controls),
                        )
                    })
                    .unwrap_or((
                        self.spatial_controls.clock_style,
                        self.spatial_controls.clock_layout,
                        self.spatial_controls.clock_pos,
                        self.spatial_controls.clock_scale_pct,
                    ));
                let key = SpatialClockCacheKey {
                    min_key,
                    use_24h: self.spatial_use_24h,
                    clk_w,
                    clk_h,
                    style: eff_style,
                    layout: eff_layout,
                    pos: eff_pos,
                    scale_pct: eff_scale_pct,
                    x_pct: self.spatial_controls.clock_x_pct,
                    y_pct: self.spatial_controls.clock_y_pct,
                    used_ai,
                    show_date: self.spatial_controls.clock_date_enabled,
                    np_hash: hash_now_playing_str(np_str),
                };
                if key != self.spatial_clock_key {
                    if let (Some(ref an), Some(ref mut sr)) =
                        (&self.spatial_analysis, &mut self.spatial_renderer)
                    {
                        let qz = an.resolved_quiet_zone(&self.spatial_controls);
                        if let Ok(clk_buf) =
                            crate::spatial_photo_engine::render_spatial_depth_clock_v3_bgra(
                                clk_w,
                                clk_h,
                                &t_str,
                                date_arg,
                                np_str,
                                &qz,
                                eff_style,
                                eff_layout,
                                eff_scale_pct,
                            )
                        {
                            let _ = sr.update_clock_layer(dev, Some((&clk_buf, clk_w, clk_h)));
                            self.spatial_clock_key = key;
                        }
                    }
                }
            }
            let mut rtv_opt = None;
            unsafe {
                dev.CreateRenderTargetView(dst_tex, None, Some(&mut rtv_opt))
                    .map_err(|e| format!("Spatial CreateRTV: {}", e))?;
            }
            let rtv = rtv_opt.ok_or_else(|| "null spatial rtv".to_string())?;
            if let (Some(ref mut sr), Some(ref an)) =
                (&mut self.spatial_renderer, &self.spatial_analysis)
            {
                let mouse_act = if cfg.mouse_react { self.cursor_active } else { 0.0 };
                let click_amp = if cfg.mouse_react { self.click_pulse } else { 0.0 };
                sr.set_display_span(self.display_span_rect, self.display_virtual_dims);
                sr.set_click_impulse(
                    self.spatial_last_click_uv.0,
                    self.spatial_last_click_uv.1,
                    click_amp,
                );
                sr.render_to_rtv(
                    &ctx,
                    &rtv,
                    dst_w,
                    dst_h,
                    an,
                    &self.spatial_controls,
                    self.elapsed_sec,
                    dt_step,
                    self.cam_cursor_uv,
                    self.prev_cursor_uv,
                    mouse_act,
                    bass,
                );
            }
            return Ok(());
        }

        self.interactive.step_animation(cfg.theme, dt_step);
        if self.interactive.overlay_dirty {
            self.interactive.overlay_dirty = false;
            if let Some(sel_id) = self.interactive.selected_id {
                if let Ok((rgba, ow, oh)) = crate::live_wallpaper_atlases::bake_interactive_overlay_rgba(
                    cfg.theme,
                    sel_id,
                    cfg.variant,
                    self.active_high_res,
                ) {
                    if let Ok(srv) = create_rgba_srv(dev, &rgba, ow, oh) {
                        self.overlay_srv = Some(srv);
                    }
                }
            } else {
                self.overlay_srv = None;
                self.interactive.cosmos_hud_ready = false;
            }
        }
        // Live Cosmic Telemetry Pill, Right-Edge Ruler Labels & Collision-Free Discovery Callouts (`ObservableUniverse3D`)
        if cfg.theme == LiveWallpaperTheme::ObservableUniverse3D
            && self.interactive.selected_id.is_none()
            && self.interactive.focus_mix <= 0.004
        {
            let mw = self.cursor_active * if cfg.mouse_react { 1.0 } else { 0.0 };
            let cur = (self.cam_cursor_uv.0, self.cam_cursor_uv.1, mw, self.orbit_pan.0);
            let yaw = self.elapsed_sec * 0.032 + (cur.0 - 0.5) * 1.40 * cur.2 + cur.3;
            let pitch = (0.34 + (cur.1 - 0.5) * 0.95 * cur.2).clamp(-1.15, 1.25);
            let changed = (self.interactive.cosmos_zoom - self.interactive.cosmos_hud_last_z).abs() > 0.035
                || self.interactive.cosmos_hover_id != self.interactive.cosmos_hud_last_hover
                || (yaw - self.interactive.cosmos_hud_last_yaw).abs() > 0.032
                || (pitch - self.interactive.cosmos_hud_last_pitch).abs() > 0.032
                || self.interactive.cosmos_tour != self.interactive.cosmos_hud_last_tour
                || self.interactive.cosmos_show_info_hud != self.interactive.cosmos_hud_last_info
                || self.interactive.cosmos_show_scale_ruler != self.interactive.cosmos_hud_last_ruler;
            if self.interactive.cosmos_hud_dirty
                || !self.interactive.cosmos_hud_ready
                || (self.interactive.cosmos_hud_timer >= 0.14 && changed)
            {
                if let Ok((rgba, hw, hh)) = crate::live_wallpaper_atlases::bake_cosmos_hud_rgba(
                    self.interactive.cosmos_zoom,
                    self.interactive.cosmos_tour,
                    self.interactive.cosmos_show_info_hud,
                    self.interactive.cosmos_show_scale_ruler,
                    self.interactive.cosmos_hover_id,
                    self.elapsed_sec,
                    self.last_aspect,
                    cur,
                    self.active_high_res,
                ) {
                    if let Ok(srv) = create_rgba_srv(dev, &rgba, hw, hh) {
                        self.overlay_srv = Some(srv);
                        self.interactive.cosmos_hud_ready = true;
                        self.interactive.cosmos_hud_dirty = false;
                        self.interactive.cosmos_hud_timer = 0.0;
                        self.interactive.cosmos_hud_last_z = self.interactive.cosmos_zoom;
                        self.interactive.cosmos_hud_last_hover = self.interactive.cosmos_hover_id;
                        self.interactive.cosmos_hud_last_yaw = yaw;
                        self.interactive.cosmos_hud_last_pitch = pitch;
                        self.interactive.cosmos_hud_last_tour = self.interactive.cosmos_tour;
                        self.interactive.cosmos_hud_last_info = self.interactive.cosmos_show_info_hud;
                        self.interactive.cosmos_hud_last_ruler = self.interactive.cosmos_show_scale_ruler;
                    }
                }
            }
        }
        self.uniforms.interact = self.interactive.pack_uniform(cfg.theme);
        let (sh0, sh1) = self.interactive.pack_periodic_shells(cfg.theme);
        self.uniforms.shells0 = sh0;
        self.uniforms.shells1 = sh1;

        let (warmup_n, substeps, needs_sim_b) = {
            let act = self.active.as_ref().ok_or_else(|| "no active theme".to_string())?;
            (
                if self.warmup_pending { act.warmup_steps } else { 0 },
                act.substeps_per_frame,
                act.needs_sim_b,
            )
        };
        self.warmup_pending = false;

        let total_steps = warmup_n + substeps;
        let step_dt_normal = dt_step / (substeps.max(1) as f32);

        let sim_vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: SIM_W as f32,
            Height: SIM_H as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };

        let day_phase = current_day_phase();
        let has_custom_bg = if self.custom_bg_srv.is_some() { 1.0 } else { 0.0 };
        let audio = if cfg.audio_react {
            [
                finite_clamp(cfg.audio_bands[0], 0.0, 2.0, 0.0),
                finite_clamp(cfg.audio_bands[1], 0.0, 2.0, 0.0),
                finite_clamp(cfg.audio_bands[2], 0.0, 2.0, 0.0),
                finite_clamp(cfg.audio_bands[3], 0.0, 2.0, 0.0),
            ]
        } else {
            [0.0; 4]
        };

        unsafe {
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetSamplers(
                0,
                Some(&[Some(self.samp_clamp.clone()), Some(self.samp_wrap.clone())]),
            );
            ctx.RSSetViewports(Some(&[sim_vp]));
        }

        for step_idx in 0..total_steps {
            let is_warmup = step_idx < warmup_n;
            let step_dt = if is_warmup { 1.0 / 60.0 } else { step_dt_normal };
            self.elapsed_sec += step_dt;
            if !self.elapsed_sec.is_finite() {
                self.elapsed_sec = 0.0;
            }
            self.uniforms.res_time = [dst_w as f32, dst_h as f32, self.elapsed_sec, step_dt];
            self.uniforms.sim_res = [SIM_W as f32, SIM_H as f32, speed, (cfg.variant & 1) as f32];
            self.uniforms.audio = if is_warmup { [0.0; 4] } else { audio };
            self.uniforms.extra = [
                self.frame_idx as f32,
                if !is_warmup && cfg.mouse_react { 1.0 } else { 0.0 },
                day_phase,
                has_custom_bg,
            ];
            self.uniforms.span_rect = [0.0, 0.0, 1.0, 1.0];
            let (sim_a_ps, sim_b_ps, scene_art_srv, scene_mask_srv) = {
                let act = self
                    .active
                    .as_ref()
                    .ok_or_else(|| "no active theme shader".to_string())?;
                (
                    act.sim_a.clone(),
                    act.sim_b.clone(),
                    act.scene_art_srv.clone(),
                    act.scene_mask_srv.clone(),
                )
            };

            unsafe {
                ctx.UpdateSubresource(
                    &self.cbuf,
                    0,
                    None,
                    (&self.uniforms as *const ShaderUniforms) as *const c_void,
                    0,
                    0,
                );
                ctx.VSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));

                // Pass A -> sim_a write target (unbind all 6 SRV slots to guarantee zero RTV/SRV hazard)
                ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
                ctx.OMSetRenderTargets(Some(&[Some(self.sim_a.write_rtv())]), None);
                ctx.PSSetShader(&sim_a_ps, None);
                ctx.PSSetShaderResources(
                    0,
                    Some(&[
                        Some(self.sim_a.read_srv()),
                        Some(self.sim_b.read_srv()),
                        self.custom_bg_srv.clone(),
                        scene_art_srv.clone(),
                        scene_mask_srv.clone(),
                    ]),
                );
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
            }
            self.sim_a.swap();

            if needs_sim_b {
                if let Some(ref ps_b) = sim_b_ps {
                    unsafe {
                        ctx.OMSetRenderTargets(Some(&[Some(self.sim_b.write_rtv())]), None);
                        ctx.PSSetShader(ps_b, None);
                        ctx.PSSetShaderResources(
                            0,
                            Some(&[
                                Some(self.sim_a.read_srv()),
                                Some(self.sim_b.read_srv()),
                                self.custom_bg_srv.clone(),
                                scene_art_srv.clone(),
                                scene_mask_srv.clone(),
                            ]),
                        );
                        ctx.Draw(3, 0);
                        ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
                    }
                    self.sim_b.swap();
                }
            }
            self.frame_idx = self.frame_idx.wrapping_add(1);
        }
        unsafe {
            ctx.OMSetRenderTargets(Some(&[None]), None);
        }

        // Display Pass onto native resolution swapchain/target
        self.render_display_pass(dev, &ctx, dst_tex, dst_w, dst_h)
    }

    /// Re-uses already-stepped simulation buffers to draw cleanly onto a secondary monitor.
    pub fn render_display_only(
        &mut self,
        dev: &ID3D11Device,
        dst_tex: &ID3D11Texture2D,
        dst_w: u32,
        dst_h: u32,
    ) -> Result<(), String> {
        if dst_w == 0 || dst_h == 0 {
            return Err(format!("Zero display target dimensions: {}x{}", dst_w, dst_h));
        }
        let Ok(ctx) = (unsafe { dev.GetImmediateContext() }) else {
            return Err("GetImmediateContext failed".to_string());
        };
        if self.spatial_active {
            let mut rtv_opt = None;
            unsafe {
                dev.CreateRenderTargetView(dst_tex, None, Some(&mut rtv_opt))
                    .map_err(|e| format!("Spatial display-only CreateRTV: {}", e))?;
            }
            let rtv = rtv_opt.ok_or_else(|| "null spatial display rtv".to_string())?;
            if let (Some(ref mut sr), Some(ref an)) =
                (&mut self.spatial_renderer, &self.spatial_analysis)
            {
                let mouse_act = if self.spatial_last_mouse_react {
                    self.cursor_active
                } else {
                    0.0
                };
                sr.set_display_span(self.display_span_rect, self.display_virtual_dims);
                sr.render_display_only_to_rtv(
                    &ctx,
                    &rtv,
                    dst_w,
                    dst_h,
                    an,
                    &self.spatial_controls,
                    self.elapsed_sec,
                    1.0 / 60.0,
                    self.cam_cursor_uv,
                    self.prev_cursor_uv,
                    mouse_act,
                    self.spatial_last_audio_bass,
                );
                return Ok(());
            }
            return Err("no active spatial photo scene".to_string());
        }
        self.render_display_pass(dev, &ctx, dst_tex, dst_w, dst_h)
    }

    fn render_display_pass(
        &mut self,
        dev: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        dst_tex: &ID3D11Texture2D,
        dst_w: u32,
        dst_h: u32,
    ) -> Result<(), String> {
        if dst_w == 0 || dst_h == 0 {
            return Err(format!("Zero display target dimensions: {}x{}", dst_w, dst_h));
        }
        let Some(ref act) = self.active else {
            return Err("no active display shader".to_string());
        };
        let mut rtv_opt = None;
        unsafe {
            dev.CreateRenderTargetView(dst_tex, None, Some(&mut rtv_opt))
                .map_err(|e| format!("CreateRTV display: {}", e))?;
        }
        let rtv = rtv_opt.ok_or_else(|| "null display rtv".to_string())?;
        let (eff_w, eff_h) = self.display_virtual_dims.unwrap_or((dst_w, dst_h));
        self.uniforms.res_time[0] = eff_w.max(1) as f32;
        self.uniforms.res_time[1] = eff_h.max(1) as f32;
        self.uniforms.span_rect = self.display_span_rect;
        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: dst_w as f32,
            Height: dst_h as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        unsafe {
            ctx.UpdateSubresource(
                &self.cbuf,
                0,
                None,
                (&self.uniforms as *const ShaderUniforms) as *const c_void,
                0,
                0,
            );
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
            ctx.PSSetSamplers(
                0,
                Some(&[Some(self.samp_clamp.clone()), Some(self.samp_wrap.clone())]),
            );
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
            ctx.RSSetViewports(Some(&[vp]));
            ctx.OMSetRenderTargets(Some(&[Some(rtv)]), None);
            ctx.PSSetShader(&act.display, None);
            ctx.PSSetShaderResources(
                0,
                Some(&[
                    Some(self.sim_a.read_srv()),
                    Some(self.sim_b.read_srv()),
                    self.custom_bg_srv.clone(),
                    act.scene_art_srv.clone(),
                    act.scene_mask_srv.clone(),
                    self.overlay_srv.clone(),
                ]),
            );
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
            ctx.OMSetRenderTargets(Some(&[None]), None);
        }
        Ok(())
    }
}

/// Renders an actual live GPU-simulated offscreen BGRA image (`w * h * 4`) for a theme + variant.
/// Used for Studio gallery thumbnails and visual verification captures.
pub fn render_offscreen_theme_bgra(
    theme: LiveWallpaperTheme,
    variant: u8,
    w: u32,
    h: u32,
    demo_frames: u32,
) -> Result<Vec<u8>, String> {
    if !theme.is_shader() || w == 0 || h == 0 {
        return Err("invalid preview request".to_string());
    }
    let mut dev_opt: Option<ID3D11Device> = None;
    let mut ctx_opt: Option<ID3D11DeviceContext> = None;
    let hw_ok = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev_opt),
            None,
            Some(&mut ctx_opt),
        )
        .is_ok()
    };
    if !hw_ok {
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev_opt),
                None,
                Some(&mut ctx_opt),
            )
            .map_err(|e| format!("D3D11CreateDevice preview: {}", e))?;
        }
    }
    let dev = dev_opt.ok_or_else(|| "null preview d3d device".to_string())?;
    let ctx = ctx_opt.ok_or_else(|| "null preview d3d ctx".to_string())?;

    let rt_desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut rt_tex_opt = None;
    unsafe {
        dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex_opt))
            .map_err(|e| format!("CreateTexture2D preview rt: {}", e))?;
    }
    let rt_tex = rt_tex_opt.ok_or_else(|| "null preview rt".to_string())?;

    let st_desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut st_tex_opt = None;
    unsafe {
        dev.CreateTexture2D(&st_desc, None, Some(&mut st_tex_opt))
            .map_err(|e| format!("CreateTexture2D preview staging: {}", e))?;
    }
    let st_tex = st_tex_opt.ok_or_else(|| "null preview staging".to_string())?;

    let mut renderer = LiveShaderRenderer::new(&dev)?;
    let cfg = LiveShaderStepConfig {
        theme,
        variant,
        speed_pct: 100,
        mouse_react: true,
        audio_react: true,
        audio_bands: [0.32, 0.24, 0.18, 0.28],
    };

    let frames = demo_frames.max(6);
    for f in 0..frames {
        let t = (f as f32) / (frames as f32);
        // Gentle calligraphic S-curve brush / magnet / rake preview interaction
        let u0 = 0.28 + 0.42 * (t - 1.0 / frames as f32).max(0.0);
        let v0 = 0.56 - 0.14 * ((t * 4.2).sin());
        let u1 = 0.28 + 0.42 * t;
        let v1 = 0.56 - 0.14 * (((t + 1.0 / frames as f32) * 4.2).sin());
        renderer.inject_synthetic_stroke(u0, v0, u1, v1);
        if f == frames / 3 {
            renderer.push_ripple(0.64, 0.42, 0.95);
        }
        renderer.step_and_render(&dev, &rt_tex, w, h, 1.0 / 30.0, cfg)?;
    }

    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    unsafe {
        let src_res: ID3D11Resource = rt_tex.cast().map_err(|e| e.to_string())?;
        let dst_res: ID3D11Resource = st_tex.cast().map_err(|e| e.to_string())?;
        ctx.CopyResource(&dst_res, &src_res);
        ctx.Flush();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&dst_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|e| format!("Map preview staging: {}", e))?;
        let row_bytes = (w as usize) * 4;
        let src_base = mapped.pData as *const u8;
        for y in 0..(h as usize) {
            let src_row = src_base.add(y * (mapped.RowPitch as usize));
            let dst_row = out.as_mut_ptr().add(y * row_bytes);
            std::ptr::copy_nonoverlapping(src_row, dst_row, row_bytes);
        }
        ctx.Unmap(&dst_res, 0);
    }
    Ok(out)
}

fn compile_theme_pipeline(
    dev: &ID3D11Device,
    theme: LiveWallpaperTheme,
    high_res: bool,
) -> Result<CompiledThemeShaders, String> {
    let (src, has_b, warmup, substeps) = match theme {
        LiveWallpaperTheme::AutumnShrinePond => (HLSL_AUTUMN_SHRINE, false, 10, 1),
        LiveWallpaperTheme::AnimeMoonlitSilhouette => (HLSL_ANIME_SILHOUETTE, false, 10, 1),
        LiveWallpaperTheme::MidnightRainyAlley => (HLSL_MIDNIGHT_ALLEY, false, 10, 1),
        LiveWallpaperTheme::EclipseQuietSea => (HLSL_ECLIPSE_SEA, false, 12, 1),
        LiveWallpaperTheme::AnimeSakuraMoon => (HLSL_ANIME_SAKURA_MOON, false, 10, 1),
        LiveWallpaperTheme::MidnightOceanSwell => (HLSL_MIDNIGHT_OCEAN, false, 12, 1),
        LiveWallpaperTheme::KintsugiSumi => (HLSL_KINTSUGI_SUMI, true, 16, 1),
        LiveWallpaperTheme::BasaltSandCymatics => (HLSL_BASALT_SAND, false, 12, 1),
        LiveWallpaperTheme::FerrofluidMonolith => (HLSL_FERROFLUID, false, 20, 2),
        LiveWallpaperTheme::FlutedCrystalLight => (HLSL_FLUTED_CRYSTAL, false, 10, 1),
        LiveWallpaperTheme::LivingTidepool => (HLSL_LIVING_TIDEPOOL, true, 340, 2),
        LiveWallpaperTheme::ObservatoryRainGlass => (HLSL_OBSERVATORY_RAIN, false, 8, 1),
        LiveWallpaperTheme::None => return Err("LiveWallpaperTheme::None has no shader".to_string()),
        other => {
            #[cfg(feature = "store-plus")]
            let spec = crate::live_wallpaper_shaders_ext::ext_theme_shader_spec(other)
                .or_else(|| crate::live_wallpaper_plus::plus_theme_shader_spec(other));
            #[cfg(not(feature = "store-plus"))]
            let spec = crate::live_wallpaper_shaders_ext::ext_theme_shader_spec(other);
            spec.ok_or_else(|| format!("LiveWallpaperTheme::{:?} has no shader", other))?
        }
    };
    let full_src = format!("{}\n{}", HLSL_COMMON_HEADER, src);
    let mk_ps = |entry: &str| -> Result<ID3D11PixelShader, String> {
        let bytes = compile_hlsl(&full_src, entry, "ps_5_0")?;
        let mut ps_opt = None;
        unsafe {
            dev.CreatePixelShader(&bytes, None, Some(&mut ps_opt))
                .map_err(|e| format!("CreatePixelShader {}: {}", entry, e))?;
        }
        ps_opt.ok_or_else(|| format!("null ps {}", entry))
    };
    let sim_a = mk_ps("PSSimA")?;
    let sim_b = if has_b { Some(mk_ps("PSSimB")?) } else { None };
    let display = mk_ps("PSDisplay")?;
    let (scene_art_srv, scene_mask_srv) = load_scene_srvs(dev, theme, high_res)?;
    Ok(CompiledThemeShaders {
        theme,
        sim_a,
        sim_b,
        display,
        scene_art_srv,
        scene_mask_srv,
        needs_sim_b: has_b,
        warmup_steps: warmup,
        substeps_per_frame: substeps,
    })
}

// ============================================================================
// Shared HLSL Vertex Shader & Museum-Grade Color / Noise Math Utilities
// ============================================================================

const COMMON_VS_HLSL: &str = r#"
cbuffer VSParams : register(b0) {
    float4 _vsPad0[18];
    float4 uSpanRect;
};
struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};
VSOut VSMain(uint id : SV_VertexID) {
    VSOut o;
    float2 p = float2((id == 1) ? 3.0 : -1.0, (id == 2) ? -3.0 : 1.0);
    o.pos = float4(p, 0.0, 1.0);
    float2 baseUv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    o.uv  = uSpanRect.xy + baseUv * uSpanRect.zw;
    return o;
}
"#;

const HLSL_COMMON_HEADER: &str = r#"
cbuffer SimParams : register(b0) {
    float4 uResTime;   // xy = display w/h, z = elapsed, w = dt
    float4 uSimRes;    // xy = sim w/h, z = speed, w = variant (0 or 1)
    float4 uMouse;     // xy = cur uv, zw = prev uv
    float4 uMouseVel;  // xy = vel uv/s, z = active, w = click_pulse
    float4 uAudio;     // x = bass, y = mid, z = treble, w = energy
    float4 uExtra;     // x = frame_idx, y = mouse_react, z = day_phase, w = has_custom_bg
    float4 uRipples[8];
    float4 uInteract;  // xy = focus_uv, z = selected_id/flags, w = focus_mix
    float4 uPan;       // x = 360+ orbit yaw rad, y = edge-pan hint, zw = damped cam cursor uv
    float4 uShells0;   // K, L, M, N exact electron shell counts
    float4 uShells1;   // O, P, Q exact electron counts + total active shell count (1..=7)
    float4 uSpanRect;  // multi-monitor Ultrawide Span UV sub-rect (u0, v0, du, dv)
};

Texture2D<float4> tSimA      : register(t0);
Texture2D<float4> tSimB      : register(t1);
Texture2D<float4> tBg        : register(t2);
Texture2D<float4> tSceneArt  : register(t3);
Texture2D<float4> tSceneMask : register(t4);
Texture2D<float4> tOverlay   : register(t5);
SamplerState sClamp : register(s0);
SamplerState sWrap  : register(s1);

struct PSIn {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

static const float PI = 3.14159265359;

float hash12(float2 p) {
    float3 p3 = frac(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

float2 hash22(float2 p) {
    float3 p3 = frac(float3(p.xyx) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.xx + p3.yz) * p3.zy);
}

float hash12_int(int2 p) {
    uint2 v = uint2(p) * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v ^= (v >> 16u);
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v ^= (v >> 16u);
    return (float)(v.x & 0x00FFFFFFu) / 16777216.0;
}

float vnoise(float2 p) {
    float2 fp = floor(p);
    int2 i = int2(fp);
    float2 f = saturate(p - fp);
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float a = hash12_int(i);
    float b = hash12_int(i + int2(1, 0));
    float c = hash12_int(i + int2(0, 1));
    float d = hash12_int(i + int2(1, 1));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float fbm(float2 p) {
    float v = 0.0;
    float a = 0.5;
    float2x2 rot = float2x2(0.80, -0.60, 0.60, 0.80);
    for (int i = 0; i < 5; i++) {
        v += a * vnoise(p);
        p = mul(rot, p) * 2.03 + float2(13.7, 7.1);
        a *= 0.5;
    }
    return v;
}

float distToSeg(float2 p, float2 a, float2 b, float aspect) {
    float2 pa = (p - a) * float2(aspect, 1.0);
    float2 ba = (b - a) * float2(aspect, 1.0);
    float h = saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6));
    return length(pa - ba * h);
}

// Voronoi edge distance (F2 - F1) for organic Kintsugi ceramic fractures & crystal ribs
float voronoiEdge(float2 x) {
    float2 n = floor(x);
    float2 f = frac(x);
    float2 mg, mr;
    float md = 8.0;
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            float2 g = float2((float)i, (float)j);
            float2 o = hash22(n + g);
            float2 r = g + o - f;
            float d = dot(r, r);
            if (d < md) { md = d; mr = r; mg = g; }
        }
    }
    md = 8.0;
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            float2 g = mg + float2((float)i, (float)j);
            float2 o = hash22(n + g);
            float2 r = g + o - f;
            if (dot(mr - r, mr - r) > 1e-5) {
                md = min(md, dot(0.5 * (mr + r), normalize(r - mr)));
            }
        }
    }
    return md;
}

// Filmic ACES tone mapping + 8-bit anti-banding dither for museum-grade darks
float3 acesTonemap(float3 x) {
    const float a = 2.51, b = 0.03, c = 2.43, d = 0.59, e = 0.14;
    return saturate((x * (a * x + b)) / (x * (c * x + d) + e));
}

float3 finalizeColor(float3 linearRgb, float2 fragPos) {
    float3 mapped = acesTonemap(max(linearRgb, 0.0));
    float3 srgb = pow(mapped, 1.0 / 2.2);
    float dither = (hash12(fragPos) - 0.5) / 255.0;
    return saturate(srgb + dither);
}

// Faithful artistic highlight roll-off for bespoke Living Art paintings (zero double-tonemap shadow crush!)
float3 finalizeArtColor(float3 linearRgb, float2 fragPos) {
    float3 c = max(linearRgb, 0.0);
    // Preserve 0..0.82 linearly 1:1, smoothly compress bright blooms above 0.82
    float3 over = max(c - 0.82, 0.0);
    c = min(c, 0.82) + over / (1.0 + over * 2.2) * 0.18;
    float3 srgb = pow(saturate(c), 1.0 / 2.2);
    float dither = (hash12(fragPos) - 0.5) / 255.0;
    return saturate(srgb + dither);
}

// Safe 16:9 aspect-fill UV mapping with subtle 2.5D parallax overscan so edges never stretch
float2 sceneCoverUv(float2 uv, float overscan) {
    float dispAspect = uResTime.x / max(uResTime.y, 1.0);
    float artAspect = 16.0 / 9.0;
    float2 q = uv - 0.5;
    if (dispAspect > artAspect) {
        q.y *= artAspect / dispAspect;
    } else {
        q.x *= dispAspect / artAspect;
    }
    q *= overscan;
    return q + 0.5;
}

// Smooth low-frequency mask depth sample (prevents 640x360 mask stair-step tearing on parallax)
float4 sampleSmoothMask(float2 baseUv) {
    float2 o = float2(0.008, 0.014);
    return (
        tSceneMask.SampleLevel(sClamp, baseUv, 0.0) * 0.40 +
        tSceneMask.SampleLevel(sClamp, saturate(baseUv + float2( o.x, 0.0)), 0.0) * 0.15 +
        tSceneMask.SampleLevel(sClamp, saturate(baseUv - float2( o.x, 0.0)), 0.0) * 0.15 +
        tSceneMask.SampleLevel(sClamp, saturate(baseUv + float2(0.0,  o.y)), 0.0) * 0.15 +
        tSceneMask.SampleLevel(sClamp, saturate(baseUv - float2(0.0,  o.y)), 0.0) * 0.15
    );
}
"#;

// ============================================================================
// LIVING ART 1: AUTUMN SHRINE & MIRROR POND (Bespoke Kyoto Painting + Pond PDE + Maple Leaves)
// ============================================================================

const HLSL_AUTUMN_SHRINE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float4 mask = tSceneMask.Sample(sClamp, sceneCoverUv(uv, 0.965));
    float water = mask.g;

    float h = cur.x;
    float hPrev = cur.y;
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.22 * lap) * 0.974;

    // Gentle ambient twilight pond breath
    hNext += sin(uv.x * 28.0 + t * 1.1) * cos(uv.y * 42.0 - t * 0.85) * dt * 0.018 * water;

    // Cursor ripples across mirror pond + wind memory stored in zw
    float2 windTarget = float2(0.0, 0.0);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float spd = length(uMouseVel.xy);
        hNext += exp(-d * d * 320.0) * clamp(spd, 0.04, 1.2) * dt * 1.45 * water;
        windTarget = clamp(uMouseVel.xy, -1.5, 1.5) * 0.45;
    }

    // Desktop click expanding ring across mirror pond
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.16) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            hNext += exp(-d * d * 380.0) * (1.0 - age / 0.16) * 0.92 * uRipples[i].w * water;
        }
    }

    hNext = clamp(hNext * saturate(water * 1.35 + 0.04), -1.0, 1.0);
    float2 wind = lerp(cur.zw, windTarget, saturate(dt * 3.0));
    return float4(hNext, h, wind.x, wind.y);
}

// Organic fluttering Japanese autumn maple petals/leaves drifting gently in cursor wind
float4 evalMapleLeaves(float2 uv, float aspect, float t, float2 wind, bool isMoonlit, float scale, float seed) {
    float2 p = uv * float2(aspect, 1.0) * scale;
    float2 drift = float2(-t * (0.20 + 0.06 * seed) - wind.x * 0.45, -t * (0.28 + 0.05 * seed));
    float2 q = p + drift;
    float2 cid = floor(q);
    float2 f = frac(q) - 0.5;
    float h = hash12(cid + seed * 17.3);
    // Restrained poetic leaf density so the Kyoto painting breathes cleanly
    if (h < 0.82) return float4(0.0, 0.0, 0.0, 0.0);

    float2 jit = (hash22(cid + seed * 5.1) - 0.5) * 0.50;
    float swayX = sin(t * (1.3 + h * 1.1) + h * 6.283) * 0.15;
    float2 lp = f - jit - float2(swayX, 0.0);

    float rot = t * (0.85 + h * 0.9) * ((h > 0.91) ? 1.0 : -1.0) + h * 12.0;
    float cr = cos(rot), sr = sin(rot);
    float2 rp = float2(lp.x * cr - lp.y * sr, lp.x * sr + lp.y * cr);
    float tumble = 0.48 + 0.52 * abs(cos(t * 1.2 + h * 9.0));
    rp.y /= tumble;

    // Graceful tapered natural autumn leaf silhouette (pointed tip + organic curve, NOT a 5-point star!)
    float sz = lerp(0.038, 0.068, frac(h * 13.7));
    float2 n = rp / sz;
    n.x += 0.22 * n.y * n.y;
    float width = (1.0 - abs(n.y)) * 0.52 + 0.08 * cos(n.y * 5.0);
    float d = max(abs(n.y) - 0.95, abs(n.x) - max(width, 0.02));
    float leafMask = (1.0 - smoothstep(-0.08, 0.14, d)) * (1.0 - smoothstep(0.82, 1.02, abs(n.y)));
    if (leafMask < 0.005) return float4(0.0, 0.0, 0.0, 0.0);

    // Twilight painterly shading matching the actual painted overhanging maple leaves
    float shade = 0.42 + 0.48 * saturate(n.y * 0.5 + 0.5);
    float3 cWarm = lerp(float3(0.28, 0.055, 0.032), float3(0.48, 0.15, 0.045), frac(h * 7.3));
    float3 cMoon = lerp(float3(0.14, 0.17, 0.28), float3(0.28, 0.34, 0.50), frac(h * 7.3));
    float3 col = (isMoonlit ? cMoon : cWarm) * shade;
    return float4(col, leafMask * 0.85);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isMoonlit = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.978);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depth = sampleSmoothMask(baseUv).a;

    // 1. Distortion-free 2.5D Depth-Map Parallax (preserves full native pixel sharpness)
    float2 cur = (uExtra.y > 0.5) ? clamp(uPan.zw - 0.5, -0.5, 0.5) : float2(sin(t * 0.22) * 0.12, cos(t * 0.17) * 0.06);
    float2 parUv = baseUv - cur * (0.005 + 0.012 * (depth - 0.42));

    float4 mask = tSceneMask.SampleLevel(sClamp, saturate(parUv), 0.0);
    float emMask = mask.r;
    float waterMask = mask.g;
    float swayMask = mask.b;

    // 2. Gentle overhanging maple foliage breeze displacement
    float4 sim = tSimA.Sample(sClamp, uv);
    float2 wind = sim.zw;
    float2 swayOff = float2(
        sin(t * 1.25 + parUv.y * 14.0 + parUv.x * 6.0) * 0.0030 + wind.x * 0.005,
        cos(t * 1.05 + parUv.x * 11.0) * 0.0018 + wind.y * 0.003
    ) * swayMask;

    // 3. Mirror pond real-time PDE ripples + gentle horizontal water shimmer strictly below shoreline!
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float microW = sin(parUv.y * 165.0 - t * 2.1 + sin(parUv.x * 26.0 + t * 0.7) * 1.4) * 0.0022;
    float2 waterDisp = (float2((hL - hR) * 0.032 + microW, (hU - hD) * 0.044)) * waterMask;

    float2 sampleUv = clamp(parUv + swayOff + waterDisp, float2(0.002, 0.002), float2(0.998, 0.998));
    float3 art = pow(max(tSceneArt.SampleGrad(sClamp, sampleUv, artDx, artDy).rgb, 0.0), 2.2);

    // Optional Moonlit Indigo atmospheric color grade (Variant 1)
    if (isMoonlit) {
        float lum = dot(art, float3(0.299, 0.587, 0.114));
        float3 coolTone = float3(lum * 0.56, lum * 0.78, lum * 1.24);
        art = lerp(art, coolTone, 0.62);
    }

    // 4. Audio-reactive warm lantern breathing & soft optical bloom halo (strictly on lantern mask!)
    float aBass = pow(saturate(uAudio.x), 0.72);
    float aHigh = pow(saturate(uAudio.z), 0.75);
    float aEnergy = pow(saturate(uAudio.w), 0.78);
    float flicker = 1.0 + 0.08 * sin(t * 3.7 + parUv.x * 18.0) + 0.05 * cos(t * 6.1) + aEnergy * 1.10;
    float3 glowCol = isMoonlit ? float3(0.45, 0.74, 1.0) : float3(1.0, 0.58, 0.18);
    art += glowCol * emMask * (0.14 * flicker + aBass * 0.48);

    // Crisp specular moonlight/lantern glint on interactive pond wave crests
    float waveSlope = length(float2(hL - hR, hU - hD));
    art += glowCol * pow(saturate(waveSlope * 3.2), 2.0) * waterMask * (0.45 + aBass * 0.65);

    // 5. Drifting Kyoto twilight mist gently curling above the water horizon
    float mistBand = exp(-pow((uv.y - 0.62) * 8.5, 2.0)) * (1.0 - smoothstep(0.42, 0.85, uv.x));
    float mistNoise = fbm(float2(uv.x * 4.5 - t * 0.045, uv.y * 9.0 + sin(t * 0.15) * 0.2));
    float3 mistCol = isMoonlit ? float3(0.08, 0.14, 0.24) : float3(0.10, 0.13, 0.19);
    art += mistCol * mistBand * smoothstep(0.32, 0.82, mistNoise) * 0.34;

    // 6. Subtle pinpoint golden fireflies hovering peacefully near the shrine & shoreline bank
    float2 ffGrid = uv * float2(aspect * 12.0, 12.0);
    float2 ffId = floor(ffGrid);
    float2 ffF = frac(ffGrid) - 0.5;
    float ffH = hash12(ffId + float2(3.7, 9.1));
    if (ffH > 0.84 && uv.y > 0.48 && uv.y < 0.74 && uv.x > 0.38) {
        float2 ffOff = float2(sin(t * (0.7 + ffH) + ffH * 14.0), cos(t * (0.6 + ffH) + ffH * 9.0)) * 0.34;
        float fd = length(ffF - ffOff);
        float pulse = 0.30 + 0.70 * pow(0.5 + 0.5 * sin(t * (2.0 + ffH * 2.0) + ffH * 20.0), 2.0);
        float ffGlow = exp(-fd * fd * 340.0) * pulse * (0.70 + aHigh * 1.45);
        art += (isMoonlit ? float3(0.55, 0.85, 1.0) : float3(1.0, 0.76, 0.32)) * ffGlow * 0.45;
    }

    // 7. Two depth-sorted layers of falling painterly autumn leaves!
    float4 l1 = evalMapleLeaves(uv, aspect, t, wind, isMoonlit, 4.4, 1.1);
    float4 l2 = evalMapleLeaves(uv + float2(0.37, 0.19), aspect, t * 0.76, wind * 0.7, isMoonlit, 6.8, 2.3);
    art = lerp(art, l2.rgb, l2.a * 0.68);
    art = lerp(art, l1.rgb, l1.a * 0.86);

    return float4(finalizeArtColor(art, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// LIVING ART 2: LUMINOUS ANIME SILHOUETTE (Bespoke Anime Chiaroscuro + Hair Sway + Light Petals)
// ============================================================================

const HLSL_ANIME_SILHOUETTE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float h = cur.x;
    float hPrev = cur.y;
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.22 * lap) * 0.968;

    float trail = 0.0;
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.16) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            hNext += exp(-d * d * 320.0) * (1.0 - age / 0.16) * 0.95 * uRipples[i].w;
        }
    }
    float2 wind = lerp(float2(cur.w, 0.0), float2((uExtra.y > 0.5 && uMouseVel.z > 0.10) ? clamp(uMouseVel.x, -1.5, 1.5) * 0.4 : 0.0, 0.0), saturate(dt * 3.0));
    return float4(clamp(hNext, -1.0, 1.0), h, trail, wind.x);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCrimson = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.978);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depth = sampleSmoothMask(baseUv).a;

    // 1. Distortion-free 2.5D depth parallax separating luminous silhouette from pure velvet obsidian space
    float2 parShift = (uExtra.y > 0.5)
        ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.012)
        : float2(sin(t * 0.28) * 0.003, cos(t * 0.21) * 0.002);
    float2 parUv = baseUv - parShift * (0.40 + (depth - 0.40));

    float4 mask = tSceneMask.SampleLevel(sClamp, saturate(parUv), 0.0);
    float rimMask = mask.r;
    float haloMask = mask.g;
    float hairSway = mask.b;

    // 2. Flowing anime wind-swept hair strands (strictly masked outside face core so eyes/profile stay razor-crisp!)
    float4 sim = tSimA.Sample(sClamp, uv);
    float aBass = pow(saturate(uAudio.x), 0.72);
    float aMid = pow(saturate(uAudio.y), 0.78);
    float aHigh = pow(saturate(uAudio.z), 0.75);
    float aEnergy = pow(saturate(uAudio.w), 0.78);
    float windBoost = 1.0 + abs(sim.w) * 1.4 + aMid * 1.15;
    float2 hairOff = float2(
        sin(t * 1.85 - parUv.x * 22.0 + parUv.y * 8.0) * 0.0038 * windBoost + sim.w * 0.005,
        cos(t * 1.45 - parUv.x * 16.0 + parUv.y * 10.0) * 0.0022 * windBoost
    ) * hairSway;

    float2 sampleUv = clamp(parUv + hairOff, float2(0.002, 0.002), float2(0.998, 0.998));
    float3 art = pow(max(tSceneArt.SampleGrad(sClamp, sampleUv, artDx, artDy).rgb, 0.0), 2.2);

    float3 rimTint = isCrimson ? float3(1.0, 0.19, 0.28) : float3(0.84, 0.92, 1.0);
    if (isCrimson) {
        // High-art crimson moonlight chiaroscuro grade preserving pure OLED black + white specular cores
        float l = dot(art, float3(0.33, 0.34, 0.33));
        float3 crimsonGrade = lerp(float3(l * 0.85, l * 0.14, l * 0.20), float3(1.0, 0.86, 0.88), smoothstep(0.58, 0.96, l));
        art = crimsonGrade;
    }

    // 3. Audio-reactive optical rim halation & subtle backlight breathing
    float breath = 0.85 + 0.15 * sin(t * 1.1) + aBass * 0.95 + aEnergy * 0.65;
    art += rimTint * haloMask * (0.048 * breath + aBass * 0.14 + abs(sim.x) * 0.16);
    art += rimTint * rimMask * (0.11 * (breath - 0.85) + aBass * 0.42);

    // 4. Interactive whisper-delicate luminous click aura in dark negative space (zero mouse glow trail!)
    float auraRing = abs(sim.x) * (1.0 - smoothstep(0.45, 0.85, depth) * 0.78);
    art += rimTint * (pow(saturate(auraRing * 1.5), 1.9) * 0.12);

    // 5. Two parallax depth layers of drifting glowing anime light motes & delicate backlit petals
    for (int layer = 0; layer < 2; layer++) {
        float sc = (layer == 0) ? 6.5 : 11.5;
        float spd = (layer == 0) ? 0.16 : 0.10;
        float2 pM = uv * float2(aspect * sc, sc) + float2(t * spd * 1.25 - parShift.x * (layer == 0 ? 18.0 : 9.0), -t * spd * 0.55);
        float2 mid = floor(pM);
        float2 mf = frac(pM) - 0.5;
        float mh = hash12(mid + float2((float)layer * 13.7, 5.3));
        if (mh > 0.74) {
            float2 mOff = (hash22(mid + (float)layer * 3.1) - 0.5) * 0.45
                        + float2(sin(t * 0.9 + mh * 12.0), cos(t * 1.1 + mh * 9.0)) * 0.14;
            float2 dp = mf - mOff;
            // Subtle elliptical drifting light-petal shape on layer 0, crisp bokeh motes on layer 1
            float rot = t * 0.8 + mh * 6.283;
            float cr = cos(rot), sr = sin(rot);
            float2 rp = float2(dp.x * cr - dp.y * sr, dp.x * sr + dp.y * cr);
            float d = (layer == 0) ? length(rp * float2(1.0, 2.2)) : length(dp);
            float rad = lerp(0.035, 0.085, frac(mh * 17.3));
            float glow = (1.0 - smoothstep(rad * 0.3, rad, d)) * 0.72 + exp(-d * d / max(rad * rad * 1.4, 1e-4)) * 0.32;
            float tw = 0.55 + 0.45 * sin(t * (1.8 + mh * 2.0) + mh * 22.0);
            art += rimTint * glow * tw * (layer == 0 ? 0.52 : 0.36) * (0.85 + aHigh * 1.35);
        }
    }

    return float4(finalizeArtColor(art, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// LIVING ART 3: MIDNIGHT RAINY ALLEY (35mm Kyoto Rain-Noir + Falling Rain + Cobblestone PDE)
// ============================================================================

const HLSL_MIDNIGHT_ALLEY: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float4 mask = tSceneMask.Sample(sClamp, sceneCoverUv(uv, 0.965));
    float puddle = mask.g;

    float h = cur.x;
    float hPrev = cur.y;
    // Anisotropic ground-plane Laplacian (foreshortened ~3x vertically so puddle rings lie FLAT on cobblestones!)
    float hL = tSimA.Sample(sClamp, uv - float2(px.x * 1.6, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x * 1.6, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y * 0.55)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y * 0.55)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.19 * lap) * 0.945;

    // Subtle ground-perspective raindrop impacts splashing onto wet cobblestones
    float frameBucket = floor(t * 10.0);
    float2 dropUv = hash22(float2(frameBucket * 1.37, 4.91));
    dropUv.y = 0.62 + dropUv.y * 0.36;
    float dAmb = length((uv - dropUv) * float2(aspect, 3.4));
    hNext += exp(-dAmb * dAmb * 1900.0) * 0.32 * puddle;

    // Cursor splash wake & wind tilt
    float windTarget = 0.0;
    if (uExtra.y > 0.5 && uMouseVel.z > 0.10) {
        float2 mScale = float2(aspect, 2.8);
        float d = length((uv - uMouse.xy) * mScale);
        float spd = length(uMouseVel.xy);
        hNext += exp(-d * d * 420.0) * clamp(spd, 0.04, 1.2) * dt * 1.2 * puddle;
        windTarget = clamp(uMouseVel.x, -1.6, 1.6) * 0.22;
    }

    // Desktop click flat perspective puddle splash ripple
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.14) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 3.2));
            hNext += exp(-d * d * 520.0) * (1.0 - age / 0.14) * 0.72 * uRipples[i].w * puddle;
        }
    }

    hNext = clamp(hNext * saturate(puddle * 1.35 + 0.02), -0.8, 0.8);
    float wind = lerp(cur.z, windTarget, saturate(dt * 3.5));
    return float4(hNext, h, wind, 0.0);
}

// Fine slanted atmospheric alley rain streaks
float alleyRainLayer(float2 uv, float aspect, float t, float windTilt, float scale, float speed, float seed) {
    float2 p = uv * float2(aspect, 1.0);
    p.x += p.y * (0.11 + windTilt);
    float2 st = float2(p.x * scale * 2.6, p.y * scale * 0.45 - t * speed);
    float2 id = floor(st);
    float2 f = frac(st) - 0.5;
    float h = hash12(id + seed * 19.7);
    if (h < 0.58) return 0.0;
    float xOff = (hash12(id + seed * 7.3) - 0.5) * 0.72;
    float dx = abs(f.x - xOff);
    float streakX = 1.0 - smoothstep(0.012, 0.045, dx);
    float streakY = smoothstep(-0.46, 0.12, f.y) * (1.0 - smoothstep(0.28, 0.48, f.y));
    return streakX * streakY * lerp(0.35, 1.0, frac(h * 11.3));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCyber = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.978);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depth = sampleSmoothMask(baseUv).a;

    // 1. Distortion-free 2.5D corridor depth parallax down the Kyoto alley
    float2 parShift = (uExtra.y > 0.5)
        ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.012)
        : float2(sin(t * 0.20) * 0.003, cos(t * 0.15) * 0.0018);
    float2 parUv = baseUv - parShift * (0.40 + (depth - 0.42));

    float4 mask = tSceneMask.SampleLevel(sClamp, saturate(parUv), 0.0);
    float emMask = mask.r;
    float puddleMask = mask.g;
    float swayMask = mask.b;

    // 2. Subtle breeze sway on the hanging indigo noren doorway curtain & paper lantern
    float4 sim = tSimA.Sample(sClamp, uv);
    float windTilt = sim.z;
    float2 curtainOff = float2(
        sin(t * 2.1 + parUv.y * 24.0) * 0.0022 + windTilt * 0.006,
        cos(t * 1.7 + parUv.x * 18.0) * 0.0010
    ) * swayMask;

    // 3. Real-time cobblestone puddle splash wave refraction
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float2 puddleDisp = float2((hL - hR) * 0.022, (hU - hD) * 0.030) * puddleMask;

    float2 sampleUv = clamp(parUv + curtainOff + puddleDisp, float2(0.002, 0.002), float2(0.998, 0.998));
    float3 art = pow(max(tSceneArt.SampleGrad(sClamp, sampleUv, artDx, artDy).rgb, 0.0), 2.2);

    if (isCyber) {
        // Moody Wong Kar-wai cyan-noir midnight grade preserving glowing golden lantern focal pop
        float warm = saturate(art.r - art.b * 0.8);
        float3 noirTint = float3(art.r * 0.72, art.g * 0.96, art.b * 1.38);
        art = lerp(noirTint, art * float3(1.08, 0.96, 0.88), smoothstep(0.14, 0.45, warm));
    }

    // 4. Audio-reactive warm paper lantern & shoji window glow
    float aBass = pow(saturate(uAudio.x), 0.72);
    float aHigh = pow(saturate(uAudio.z), 0.75);
    float aEnergy = pow(saturate(uAudio.w), 0.78);
    float lanternPulse = 1.0 + 0.06 * sin(t * 4.1) + aEnergy * 1.05;
    float3 warmLamp = isCyber ? float3(0.42, 0.88, 1.0) : float3(1.0, 0.66, 0.26);
    art += warmLamp * emMask * (0.11 * lanternPulse + aBass * 0.44);

    // Subtle wet specular glint along flat cobblestone puddle splash ripples (no bright white circles!)
    float slope = length(float2((hL - hR) * 0.65, (hU - hD) * 1.35));
    float3 splashCol = lerp(float3(0.45, 0.68, 0.88), float3(1.0, 0.68, 0.32), smoothstep(0.28, 0.72, uv.x));
    art += splashCol * pow(saturate(slope * 2.2), 2.2) * puddleMask * (0.18 + aBass * 0.28);

    // 5. Three depth layers of fine cinematic rain illuminated near warm lantern & distant cyan lamp!
    float rNear = alleyRainLayer(uv, aspect, t, windTilt, 18.0, 3.8, 1.3);
    float rMid  = alleyRainLayer(uv + float2(0.13, 0.27), aspect, t, windTilt * 0.75, 30.0, 2.7, 4.1);
    float rFar  = alleyRainLayer(uv + float2(0.41, 0.09), aspect, t, windTilt * 0.5, 46.0, 1.9, 8.7);
    float dLantern = length((uv - float2(0.52, 0.35)) * float2(aspect, 1.0));
    float dStreet  = length((uv - float2(0.16, 0.42)) * float2(aspect, 1.0));
    float3 rainLight = (float3(0.22, 0.30, 0.40)
        + float3(1.0, 0.68, 0.32) * exp(-dLantern * dLantern * 6.5) * 0.90
        + float3(0.42, 0.85, 1.0) * exp(-dStreet * dStreet * 9.0) * 0.70) * (1.0 + aHigh * 0.68);
    art += rainLight * (rNear * 0.24 + rMid * 0.16 + rFar * 0.09);

    // Subtle rising rain mist down the wet alley corridor
    float mist = fbm(float2(uv.x * 5.0 - t * 0.06, uv.y * 6.0 + t * 0.04));
    float alleyCorridor = exp(-pow((uv.x - 0.18) * 4.5, 2.0)) * smoothstep(0.18, 0.72, uv.y);
    art += float3(0.08, 0.13, 0.18) * alleyCorridor * smoothstep(0.36, 0.82, mist) * 0.28;

    return float4(finalizeArtColor(art, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// LIVING ART 4: SILENCE BENEATH THE ECLIPSE (Composed Cinematic 3D Moon + Mirror Ocean PDE)
// ============================================================================

const HLSL_ECLIPSE_SEA: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float seaMask = smoothstep(0.60, 0.66, uv.y);
    float h = cur.x;
    float hPrev = cur.y;
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.22 * lap) * 0.976;

    hNext += sin(uv.x * 22.0 + t * 0.95) * cos(uv.y * 36.0 - t * 0.7) * dt * 0.016 * seaMask;

    if (uExtra.y > 0.5 && uMouseVel.z > 0.10) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float spd = length(uMouseVel.xy);
        hNext += exp(-d * d * 300.0) * clamp(spd, 0.04, 1.2) * dt * 1.45 * seaMask;
    }
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.16) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            hNext += exp(-d * d * 340.0) * (1.0 - age / 0.16) * 0.95 * uRipples[i].w * seaMask;
        }
    }

    return float4(clamp(hNext * saturate(seaMask + 0.04), -1.0, 1.0), h, 0.0, 0.0);
}

// Evaluates the full atmospheric cosmos + colossal eclipsed planet + volumetric solar corona + cloud strata
float3 evalEclipseSky(float2 uv, float aspect, float t, bool isCrimson, float audioPulse, float2 par) {
    float2 p = uv * float2(aspect, 1.0);
    float2 skyP = p + par * 0.018;

    // 1. Deep cinematic atmospheric cosmos gradient (rich obsidian-indigo to luminous horizon haze)
    float3 topCol = isCrimson ? float3(0.008, 0.005, 0.010) : float3(0.005, 0.009, 0.018);
    float3 midCol = isCrimson ? float3(0.042, 0.014, 0.020) : float3(0.016, 0.026, 0.046);
    float3 horCol = isCrimson ? float3(0.24, 0.068, 0.052)  : float3(0.14, 0.115, 0.095);
    float3 sky = lerp(topCol, midCol, smoothstep(0.0, 0.50, uv.y));
    sky = lerp(sky, horCol, smoothstep(0.44, 0.67, uv.y));

    // 2. Pinpoint twinkling starfield above the horizon haze
    float2 stGrid = skyP * 85.0;
    float2 stId = floor(stGrid);
    float2 stF = frac(stGrid) - 0.5;
    float stH = hash12(stId + float2(4.2, 8.9));
    if (stH > 0.968) {
        float2 stOff = (hash22(stId) - 0.5) * 0.65;
        float sd = length(stF - stOff);
        float tw = 0.55 + 0.45 * sin(t * (1.4 + stH * 3.0) + stH * 40.0);
        float star = exp(-sd * sd * 120.0) * tw * (1.0 - smoothstep(0.45, 0.65, uv.y));
        sky += lerp(float3(0.75, 0.86, 1.0), float3(1.0, 0.88, 0.72), frac(stH * 31.0)) * star * 0.75;
    }

    // 3. Colossal Eclipsed Planet / Moon dominating upper-center sky
    float2 moonCtr = float2(0.50 * aspect, 0.375) - par * 0.024;
    float moonR = 0.255;
    float2 dp = p - moonCtr;
    float r = length(dp);
    float ang = atan2(dp.y, dp.x);

    // Volumetric radial solar corona streamers + diamond-ring chromosphere!
    float3 coronaCore = isCrimson ? float3(1.0, 0.32, 0.18) : float3(1.0, 0.82, 0.46);
    float3 coronaOuter = isCrimson ? float3(0.58, 0.09, 0.12) : float3(0.44, 0.30, 0.18);
    float ray1 = fbm(float2(ang * 3.2 + t * 0.035, r * 4.5 - t * 0.05));
    float ray2 = fbm(float2(ang * 7.5 - t * 0.025, r * 7.0));
    float streamers = 0.58 + 0.65 * ray1 + 0.35 * ray2;

    float dOut = max(r - moonR, 0.0);
    // Razor-crisp fiery/golden inner eclipse rim + asymmetric lower-crescent diamond flare!
    float lowerArc = 0.55 + 0.75 * smoothstep(-0.35, 0.85, dp.y / max(r, 1e-4));
    float innerRim = exp(-dOut * 58.0) * (1.35 + audioPulse * 0.45) * lowerArc;
    float midCorona = exp(-dOut * 11.5) * streamers * (0.58 + audioPulse * 0.26) * (0.72 + 0.45 * lowerArc);
    float wideHalo = exp(-dOut * 3.6) * (0.24 + 0.10 * ray1);
    sky += coronaCore * (innerRim * 1.45 + midCorona * 0.72) + coronaOuter * wideHalo;

    // Crisp occulted dark lunar planet body with delicate cratered earthshine
    float moonMask = 1.0 - smoothstep(moonR - 0.0035, moonR + 0.0025, r);
    if (moonMask > 0.001) {
        float2 mUv = dp / moonR;
        float mz = sqrt(saturate(1.0 - dot(mUv, mUv)));
        float maria = fbm(mUv * 4.2 + float2(1.8, 3.1));
        float craters = fbm(mUv * 12.5 + float2(5.4, 2.2));
        // Whisper-subtle atmospheric rim scattering hugging the dark lunar limb
        float limb = pow(1.0 - mz, 3.2);
        float3 darkMoon = (isCrimson ? float3(0.016, 0.008, 0.012) : float3(0.010, 0.014, 0.022)) * (0.7 + 0.6 * maria)
                        + (isCrimson ? float3(0.022, 0.009, 0.010) : float3(0.014, 0.018, 0.026)) * smoothstep(0.45, 0.78, craters) * (1.0 - mz * 0.4)
                        + coronaCore * limb * (0.28 + 0.38 * lowerArc);
        sky = lerp(sky, darkMoon, moonMask);
    }

    // 4. Sweeping atmospheric twilight clouds passing softly across the lower eclipse & horizon
    float cloudBand = exp(-pow((uv.y - 0.57) * 9.5, 2.0));
    float cTex = fbm(float2(skyP.x * 2.4 - t * 0.022, uv.y * 12.0 + 1.4));
    float cMask = smoothstep(0.36, 0.78, cTex) * cloudBand;
    float3 cloudLit = lerp(midCol * 0.65, coronaCore * 0.42, exp(-abs(p.x - moonCtr.x) * 2.2));
    sky = lerp(sky, cloudLit, cMask * 0.62);

    return sky;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCrimson = (uSimRes.w > 0.5);

    float2 par = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 1.0) : float2(sin(t * 0.18) * 0.18, cos(t * 0.14) * 0.10);
    float audioPulse = pow(saturate(uAudio.x), 0.74) * 1.25 + pow(saturate(uAudio.w), 0.78) * 0.78;
    float horizonY = 0.645;

    float3 col;
    if (uv.y < horizonY) {
        col = evalEclipseSky(uv, aspect, t, isCrimson, audioPulse, par);
    } else {
        // Real-time Mirror Ocean reflecting the colossal eclipse with perspective swell + PDE wave ripples!
        float depthY = saturate((uv.y - horizonY) / (1.0 - horizonY));
        float persp = 1.0 / (0.14 + depthY * 1.45);
        float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
        float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
        float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
        float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;

        float swell1 = sin(p.x * 18.0 + persp * 6.5 - t * 1.25) * 0.008;
        float swell2 = sin(p.x * 46.0 - persp * 11.0 + t * 1.65 + fbm(float2(p.x * 9.0, persp * 2.2)) * 4.0) * 0.005;
        float2 rip = float2((hL - hR) * 0.055 + swell1 + swell2, (hU - hD) * 0.075 + (swell1 - swell2) * 1.6);

        float2 reflUv = float2(uv.x + rip.x * (0.55 + depthY * 0.8), horizonY - (uv.y - horizonY) * 0.92 + rip.y);
        reflUv.y = clamp(reflUv.y, 0.02, horizonY - 0.002);
        float3 refl = evalEclipseSky(reflUv, aspect, t, isCrimson, audioPulse, par);

        // Dark abyssal ocean water tint + Fresnel mirror factor (mirror near horizon, deeper indigo foreground)
        float fres = lerp(0.88, 0.42, pow(depthY, 0.72));
        float3 waterDeep = isCrimson ? float3(0.012, 0.007, 0.010) : float3(0.006, 0.011, 0.020);
        col = lerp(waterDeep, refl, fres);

        // Shimmering broken eclipse-light glints on interactive wave slopes
        float glint = pow(saturate(abs(hL - hR) * 4.0 + abs(swell2) * 75.0), 2.2) * exp(-pow((uv.x - 0.50) * 3.8, 2.0));
        col += (isCrimson ? float3(1.0, 0.36, 0.22) : float3(1.0, 0.84, 0.52)) * glint * 0.36;
    }

    // Distant horizon mist veil seamlessly stitching ocean & sky
    float horMist = exp(-pow((uv.y - horizonY) * 28.0, 2.0));
    col += (isCrimson ? float3(0.16, 0.05, 0.04) : float3(0.10, 0.09, 0.08)) * horMist * 0.55;

    // 5. Foreground Sculpted Basalt Rocky Shore + Lone Silhouetted Observer gazing at the eclipse (strong 2.5D parallax!)
    float2 fgP = p + par * 0.058;
    float shoreNoise = fbm(float2(fgP.x * 5.2, 2.3)) * 0.055 + vnoise(float2(fgP.x * 22.0, 1.1)) * 0.012;
    // Sculpted basalt promontory jutting softly from lower-center & bottom edges
    float mound = exp(-pow((fgP.x - 0.50 * aspect) * 2.6, 2.0)) * 0.125;
    float sideRocks = (exp(-pow(fgP.x * 2.2, 2.0)) + exp(-pow((fgP.x - aspect) * 2.1, 2.0))) * 0.085;
    float shoreY = 0.945 - mound - sideRocks - shoreNoise;
    float shoreMask = smoothstep(shoreY - 0.004, shoreY + 0.003, uv.y);

    // Lone serene traveler standing quietly at center basalt promontory facing the eclipse (proper human cloak silhouette!)
    float2 figBase = float2(0.50 * aspect, 0.805) - par * 0.058;
    float2 fp = p - figBase;
    float head = length((fp - float2(0.0, -0.072)) * float2(1.12, 1.0)) - 0.0115;
    // Smooth rounded shoulders + gracefully widening cloak down into basalt rocks
    float tY = saturate((fp.y + 0.058) / 0.095);
    float cloakHalfW = lerp(0.014, 0.029, pow(tY, 0.72)) + 0.002 * sin(t * 1.4 + tY * 5.0) * tY;
    float cloakSwayX = fp.x - 0.003 * sin(t * 1.3 + tY * 4.0) * tY * tY;
    float shoulders = length(float2(fp.x * 0.65, (fp.y + 0.054) * 1.15)) - 0.0145;
    float cloak = max(abs(cloakSwayX) - cloakHalfW, max(-(fp.y + 0.054), fp.y - 0.045));
    float figSdf = min(head, min(shoulders, cloak));
    float figMask = 1.0 - smoothstep(-0.002, 0.0022, figSdf);
    float figRim = smoothstep(0.0045, 0.0, abs(figSdf)) * (1.0 - shoreMask) * (1.0 - smoothstep(-0.030, 0.025, fp.y));

    float fgMask = saturate(max(shoreMask, figMask));
    float3 fgCol = isCrimson ? float3(0.010, 0.006, 0.008) : float3(0.008, 0.010, 0.015);
    float rockRim = (1.0 - smoothstep(0.0, 0.007, abs(uv.y - shoreY))) * (1.0 - figMask) * exp(-pow((uv.x - 0.50) * 2.8, 2.0));
    float3 rimCol = isCrimson ? float3(1.0, 0.36, 0.22) : float3(1.0, 0.82, 0.48);
    fgCol += rimCol * (rockRim * 0.34 + figRim * 0.58);
    col = lerp(col, fgCol, fgMask);

    float2 vc = (uv - 0.5) * float2(1.06, 1.12);
    col *= saturate(1.0 - 0.24 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// LIVING ART 5: CRIMSON MOON & SAKURA (2nd Anime Masterwork — Moonlit Torii & Wind Petals)
// ============================================================================

const HLSL_ANIME_SAKURA_MOON: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float2 wind = cur.xy * pow(0.28, dt);
    float vortex = cur.z * pow(0.35, dt);

    if (uExtra.y > 0.5 && uMouseVel.z > 0.08) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float gust = exp(-d * d * 48.0) * uMouseVel.z;
        wind += clamp(uMouseVel.xy, -2.0, 2.0) * gust * dt * 2.2;
    }
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.85) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            float ring = exp(-pow((d - age * 0.32) * 18.0, 2.0)) * (1.0 - age / 0.85);
            vortex = saturate(vortex + ring * 0.85);
        }
    }
    return float4(clamp(wind, -1.2, 1.2), vortex, 0.0);
}

// Sleek fluttering Anime Sakura Petal Layer (curved elongated petals, NOT round snow dots!)
float4 evalSakuraLayer(float2 uv, float aspect, float t, float2 wind, bool isSilver, float scale, float speed, float seed) {
    float2 p = uv * float2(aspect, 1.0) * scale;
    p += float2(-t * speed * 1.25 - wind.x * 0.65, -t * speed * 0.68 - wind.y * 0.35);
    float2 id = floor(p);
    float2 f = frac(p) - 0.5;
    float h = hash12(id + seed * 23.1);
    // Restrained poetic cherry-blossom density so the moon & Torii silhouette stay iconic
    if (h < 0.80) return float4(0.0, 0.0, 0.0, 0.0);

    float2 jit = (hash22(id + seed * 7.9) - 0.5) * 0.50;
    float flutter = sin(t * (1.6 + h * 1.4) + h * 11.0) * 0.14;
    float2 dp = f - jit - float2(flutter, cos(t * 1.2 + h * 7.0) * 0.08);

    float rot = t * (0.95 + h * 1.15) * ((h > 0.90) ? 1.0 : -1.0) + h * 14.0;
    float cr = cos(rot), sr = sin(rot);
    float2 rp = float2(dp.x * cr - dp.y * sr, dp.x * sr + dp.y * cr);
    float squash = 0.48 + 0.52 * abs(sin(t * 1.5 + h * 8.0));
    rp.y /= squash;

    // Graceful slender crescent-curved sakura petal silhouette
    float sz = lerp(0.044, 0.076, frac(h * 17.1));
    float2 q = rp / sz;
    q.x += 0.28 * q.y * q.y;
    float halfW = (1.0 - q.y * q.y) * 0.44 * (0.82 + 0.25 * saturate(q.y));
    float notch = smoothstep(0.65, 1.0, q.y) * (1.0 - smoothstep(0.0, 0.22, abs(q.x))) * 0.20;
    float d = max(abs(q.x) - max(halfW, 0.01) + notch, abs(q.y) - 0.96);
    float mask = 1.0 - smoothstep(-0.08, 0.12, d);
    if (mask < 0.005) return float4(0.0, 0.0, 0.0, 0.0);

    float grad = saturate(q.y * 0.5 + 0.5);
    float3 cCrim = lerp(float3(0.88, 0.34, 0.48), float3(1.0, 0.80, 0.86), grad);
    float3 cSilv = lerp(float3(0.66, 0.76, 0.96), float3(0.96, 0.92, 0.98), grad);
    return float4(isSilver ? cSilv : cCrim, mask);
}

// Crisp architectural Japanese Torii Gate SDF silhouette
float sdBox2D(float2 p, float2 b) {
    float2 q = abs(p) - b;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0);
}

float evalToriiSdf(float2 p, float2 origin) {
    float2 q = p - origin;
    // Left & right slightly inward-slanted pillars
    float pL = sdBox2D(q - float2(-0.074 + q.y * 0.05, -0.090), float2(0.010, 0.110));
    float pR = sdBox2D(q - float2( 0.074 - q.y * 0.05, -0.090), float2(0.010, 0.110));
    // Lower tie-beam (Nuki)
    float nuki = sdBox2D(q - float2(0.0, -0.146), float2(0.106, 0.0085));
    // Graceful upturned top lintel (Kasagi)
    float curve = pow(abs(q.x) * 6.5, 2.0) * 0.014;
    float kasagi = sdBox2D(q - float2(0.0, -0.184 - curve), float2(0.132, 0.0125));
    // Center tablet strut (Gakuzuka)
    float tablet = sdBox2D(q - float2(0.0, -0.165), float2(0.011, 0.019));
    return min(min(pL, pR), min(min(nuki, kasagi), tablet));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isSilver = (uSimRes.w > 0.5);

    float4 sim = tSimA.Sample(sClamp, uv);
    float2 wind = sim.xy;
    float2 par = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 1.0) : float2(sin(t * 0.20) * 0.15, cos(t * 0.16) * 0.08);
    float audioPulse = pow(saturate(uAudio.x), 0.74) * 1.20 + pow(saturate(uAudio.w), 0.78) * 0.78;

    // 1. Deep dramatic theatrical anime night sky (rich midnight dark upper sky -> glowing twilight horizon!)
    float3 skyTop = isSilver ? float3(0.004, 0.008, 0.020) : float3(0.008, 0.003, 0.011);
    float3 skyMid = isSilver ? float3(0.014, 0.028, 0.062) : float3(0.036, 0.009, 0.024);
    float3 skyHor = isSilver ? float3(0.052, 0.088, 0.155) : float3(0.145, 0.028, 0.046);
    float3 col = lerp(skyTop, skyMid, smoothstep(0.0, 0.58, uv.y));
    col = lerp(col, skyHor, smoothstep(0.50, 0.92, uv.y));

    // Crisp subtle anime stars
    float2 sG = (p + par * 0.012) * 78.0;
    float2 sId = floor(sG);
    float sH = hash12(sId + float2(9.1, 2.7));
    if (sH > 0.972) {
        float sd = length(frac(sG) - 0.5 - (hash22(sId) - 0.5) * 0.55);
        float tw = 0.55 + 0.45 * sin(t * 2.0 + sH * 30.0);
        col += float3(0.92, 0.94, 1.0) * exp(-sd * sd * 110.0) * tw * (1.0 - smoothstep(0.48, 0.72, uv.y)) * 0.65;
    }

    // 2. Oversized Iconic Anime Full Moon positioned gracefully on the right golden third
    float2 moonCtr = float2(0.65 * aspect, 0.38) - par * 0.018;
    float moonR = 0.225;
    float2 md = p - moonCtr;
    float mr = length(md);
    float3 moonHaloCol = isSilver ? float3(0.42, 0.62, 0.98) : float3(0.92, 0.16, 0.28);
    float3 moonCoreCol = isSilver ? float3(0.95, 0.97, 1.0)  : float3(1.0, 0.36, 0.40);

    // Soft layered anime moonlight bloom halo pulsing subtly to music
    float halo1 = exp(-max(mr - moonR, 0.0) * 7.2) * (0.44 + audioPulse * 0.26);
    float halo2 = exp(-max(mr - moonR, 0.0) * 2.6) * (0.16 + audioPulse * 0.12);
    col += moonHaloCol * (halo1 + halo2);

    float moonMask = 1.0 - smoothstep(moonR - 0.0025, moonR + 0.0025, mr);
    if (moonMask > 0.001) {
        float2 mUv = md / moonR;
        float mare = smoothstep(0.36, 0.74, fbm(mUv * 3.4 + float2(2.4, 1.1)));
        float3 mSurf = lerp(moonCoreCol, moonHaloCol * 0.68, mare * 0.38);
        mSurf *= (0.88 + 0.16 * (1.0 - mr / moonR));
        col = lerp(col, mSurf, moonMask);
    }

    // 3. Layered painterly horizontal anime twilight clouds drifting gently across the moon
    float2 clP = p + par * 0.026;
    float c1 = fbm(float2(clP.x * 2.6 - t * 0.032, clP.y * 8.5 + 1.2));
    float cBand1 = exp(-pow((uv.y - 0.50) * 7.5, 2.0)) * smoothstep(0.44, 0.74, c1);
    float c2 = fbm(float2(clP.x * 3.8 - t * 0.020 + 5.1, clP.y * 10.5));
    float cBand2 = exp(-pow((uv.y - 0.66) * 8.0, 2.0)) * smoothstep(0.42, 0.76, c2);
    float moonProx = exp(-abs(p.x - moonCtr.x) * 2.4);
    float3 cloudCol = lerp(skyTop * 0.85, moonHaloCol * 0.48, moonProx * 0.65);
    col = lerp(col, cloudCol, saturate(cBand1 * 0.65 + cBand2 * 0.52));

    // Distant sakura petals behind midground Torii
    float4 pFar = evalSakuraLayer(uv + float2(0.21, 0.08), aspect, t, wind * 0.45, isSilver, 10.5, 0.22, 1.7);
    col = lerp(col, pFar.rgb * 0.74, pFar.a * 0.62);

    // 4. Midground Silhouetted Kyoto Hillside + Traditional Torii Gate + Sculpted Stone Lantern (Toro)!
    float2 midP = p + par * 0.042;
    float hillY = 0.84 - 0.13 * exp(-pow((midP.x - 0.66 * aspect) * 1.9, 2.0))
                - 0.045 * sin(midP.x * 3.4 - 0.6) - 0.025 * (fbm(float2(midP.x * 7.5, 1.4)) - 0.5);
    float hillMask = smoothstep(hillY - 0.003, hillY + 0.003, uv.y);
    float toriiSdf = evalToriiSdf(midP, float2(0.655 * aspect, 0.755));
    float toriiMask = 1.0 - smoothstep(-0.002, 0.0025, toriiSdf);
    // Mask Torii rim cleanly so ZERO white outline bleeds below the dark hillside!
    float toriiRim = smoothstep(0.0045, 0.0, abs(toriiSdf)) * (1.0 - hillMask);

    // Sculpted traditional stone lantern (Toro) silhouette perched beside the Torii gate
    float2 lanBase = float2(0.515 * aspect, 0.750);
    float2 lq = midP - lanBase;
    float lanPost = sdBox2D(lq - float2(0.0, -0.015), float2(0.0055, 0.022));
    float lanRoof = sdBox2D(lq - float2(0.0, -0.046), float2(0.015, 0.005));
    float lanCap  = sdBox2D(lq - float2(0.0, -0.052), float2(0.007, 0.004));
    float lanSdf  = min(lanPost, min(lanRoof, lanCap));
    float lanMask = 1.0 - smoothstep(-0.0018, 0.002, lanSdf);
    float2 lanCtr = float2(0.515 * aspect, 0.713) - par * 0.042;
    float lanD = length(p - lanCtr);
    float3 lanCol = isSilver ? float3(1.0, 0.84, 0.56) : float3(1.0, 0.72, 0.34);

    float midSil = saturate(max(max(hillMask, toriiMask), lanMask));
    float3 silCol = isSilver ? float3(0.008, 0.012, 0.022) : float3(0.012, 0.006, 0.012);
    float hillRim = (1.0 - smoothstep(0.0, 0.006, abs(uv.y - hillY))) * (1.0 - toriiMask) * (1.0 - lanMask) * moonProx;
    silCol += moonCoreCol * (toriiRim * 0.52 + hillRim * 0.38);
    col = lerp(col, silCol, midSil);
    col += lanCol * (exp(-lanD * lanD * 14000.0) * 1.45 + exp(-lanD * lanD * 480.0) * (0.26 + audioPulse * 0.16));

    // 5. Foreground Overhanging Gnarled Sakura Branch & Layered Silhouette Blossoms in upper-left
    float2 fgP = p + par * 0.068;
    float sway = sin(t * 1.15 + fgP.x * 4.5) * 0.007 + wind.x * 0.014;
    float bY = 0.06 + 0.16 * smoothstep(0.0, 0.62, fgP.x) + 0.038 * sin(fgP.x * 6.8 + 0.4) + sway * fgP.x;
    float bW = lerp(0.019, 0.0022, saturate(fgP.x / 0.58));
    float branch1 = (1.0 - smoothstep(bW * 0.55, bW, abs(fgP.y - bY))) * (1.0 - smoothstep(0.48, 0.60, fgP.x));
    // Secondary graceful twig forking downward from the main branch
    float bY2 = bY + (fgP.x - 0.18) * 0.48 + 0.015 * cos(fgP.x * 11.0);
    float twigW = lerp(0.009, 0.0018, saturate((fgP.x - 0.18) / 0.28));
    float branch2 = (1.0 - smoothstep(twigW * 0.5, twigW, abs(fgP.y - bY2)))
                  * smoothstep(0.16, 0.20, fgP.x) * (1.0 - smoothstep(0.38, 0.48, fgP.x));
    // Crisp dark ink blossom clusters along both branches (catching soft moonlit edge tint!)
    float blosNoise = fbm(fgP * 22.0 + float2(sway * 10.0, 1.7));
    float blosEnv = (exp(-pow((fgP.y - (bY + 0.018)) * 11.5, 2.0)) * (1.0 - smoothstep(0.36, 0.62, fgP.x))
                  + exp(-pow((fgP.y - (bY2 + 0.012)) * 14.0, 2.0)) * smoothstep(0.16, 0.22, fgP.x) * (1.0 - smoothstep(0.38, 0.50, fgP.x)));
    float blosMask = smoothstep(0.46, 0.62, blosNoise) * saturate(blosEnv);
    float fgBranch = saturate(max(max(branch1, branch2), blosMask));
    float3 fgCol = silCol + moonCoreCol * smoothstep(0.52, 0.78, blosNoise) * blosMask * 0.24;
    col = lerp(col, fgCol, fgBranch);

    // 6. Mid & Foreground Wind-Swept Falling Sakura Petals + subtle click vortex glow
    float4 pMid = evalSakuraLayer(uv + float2(0.09, 0.41), aspect, t, wind * 0.85, isSilver, 6.2, 0.30, 3.1);
    float4 pNear = evalSakuraLayer(uv + float2(0.53, 0.17), aspect, t, wind * 1.25, isSilver, 3.8, 0.42, 5.9);
    col = lerp(col, pMid.rgb, pMid.a * 0.84);
    col = lerp(col, pNear.rgb, pNear.a * 0.92);
    col += moonHaloCol * sim.z * 0.14;

    float2 vc = (uv - 0.5) * float2(1.06, 1.12);
    col *= saturate(1.0 - 0.22 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// LIVING ART 6: MIDNIGHT OCEAN SWELL (Photorealistic Overhead Aerial Ocean + Bioluminescent Wake)
// ============================================================================

const HLSL_MIDNIGHT_OCEAN: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float h = cur.x;
    float hPrev = cur.y;
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.22 * lap) * 0.976;

    // Decaying bioluminescent sapphire plankton wake disturbed by cursor & click swells!
    float wake = cur.z * pow(0.36, dt);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.10) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float spd = length(uMouseVel.xy);
        float brush = exp(-d * d * 210.0) * clamp(spd, 0.06, 1.3);
        hNext += brush * dt * 1.45;
        wake = saturate(wake + brush * dt * 5.2);
    }
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.16) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            float imp = exp(-d * d * 280.0) * (1.0 - age / 0.16) * uRipples[i].w;
            hNext += imp * 0.95;
            wake = saturate(wake + imp * 0.95);
        }
    }

    return float4(clamp(hNext, -1.0, 1.0), h, wake, 0.0);
}

// Smooth organic photorealistic midnight ocean swells (ZERO abs(sin) diamond kinks!)
float oceanWaveHeight(float2 p, float t) {
    // Domain-warped directional ocean swells along a dominant wind-driven diagonal axis
    float2 wAxis = float2(p.x * 0.82 + p.y * 0.57, -p.x * 0.57 + p.y * 0.82);
    float2 drift = float2(t * 0.18, -t * 0.09);

    // Smooth large rolling swells (C-infinity differentiable — silky liquid water!)
    float2 warp1 = float2(
        fbm(wAxis * float2(1.4, 2.8) + drift * 0.55 + float2(1.7, 3.2)),
        fbm(wAxis * float2(1.4, 2.8) - drift * 0.42 + float2(6.1, 1.4))
    ) - 0.5;
    float2 q = wAxis + warp1 * 0.72;

    float swell1 = exp(sin(q.y * 5.2 + sin(q.x * 2.1) * 0.85 - t * 0.65) - 1.0) * 0.30;
    float swell2 = exp(sin(q.y * 9.8 - q.x * 2.8 + t * 0.82) - 1.0) * 0.15;
    float swell3 = exp(sin(q.y * 17.5 + q.x * 6.4 - t * 1.05) - 1.0) * 0.068;

    // Fine organic wind-chop capillary texture via smooth multi-octave FBM (anisotropically stretched along wave crests!)
    float chop = fbm(q * float2(5.5, 16.0) + float2(t * 0.25, -t * 0.38)) * 0.135
               + fbm(q * float2(13.0, 34.0) - float2(t * 0.32, t * 0.45)) * 0.052;
    return swell1 + swell2 + swell3 + chop;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isBiolume = (uSimRes.w > 0.5);

    float2 camShift = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.032) : float2(0.0, 0.0);
    float2 wp = p * 1.35 + float2(t * 0.035, -t * 0.020) - camShift;

    float4 sim = tSimA.Sample(sClamp, uv);
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;

    // Smooth central-difference ocean surface normal
    float eps = 0.0055;
    float oC  = oceanWaveHeight(wp, t);
    float oXm = oceanWaveHeight(wp - float2(eps, 0.0), t);
    float oXp = oceanWaveHeight(wp + float2(eps, 0.0), t);
    float oYm = oceanWaveHeight(wp - float2(0.0, eps), t);
    float oYp = oceanWaveHeight(wp + float2(0.0, eps), t);

    float gx = (oXp - oXm) / (2.0 * eps) * 0.58 + (hR - hL) * 1.15;
    float gy = (oYp - oYm) / (2.0 * eps) * 0.58 + (hD - hU) * 1.15;
    float3 N = normalize(float3(-gx, -gy, 1.0));
    float3 V = normalize(float3((uv - 0.5) * float2(0.24 * aspect, 0.24), 1.0));

    // Low-angle cinematic moonlight grazing obliquely across the velvet dark ocean swells
    float3 L = normalize(float3(0.45, -0.74, 0.50));
    float3 H = normalize(L + V);
    float ndl = saturate(dot(N, L));
    float fres = pow(1.0 - saturate(dot(N, V)), 3.2);
    float specBroad = pow(saturate(dot(N, H)), 14.0);
    float specCrisp = pow(saturate(dot(N, H)), 88.0);

    // Rich photographic midnight ocean palette (deep velvet troughs + moonlit indigo-slate flanks!)
    float3 troughCol = isBiolume ? float3(0.002, 0.009, 0.017) : float3(0.004, 0.009, 0.016);
    float3 bodyCol   = isBiolume ? float3(0.010, 0.040, 0.060) : float3(0.016, 0.036, 0.058);
    float3 skyRefl   = isBiolume ? float3(0.048, 0.145, 0.205) : float3(0.082, 0.128, 0.192);
    float3 moonCol   = isBiolume ? float3(0.42, 0.88, 0.96)    : float3(0.66, 0.78, 0.94);

    float crestHeight = saturate((oC - 0.22) * 2.2);
    float aBass = pow(saturate(uAudio.x), 0.72);
    float aHigh = pow(saturate(uAudio.z), 0.75);
    float aEnergy = pow(saturate(uAudio.w), 0.78);
    float3 col = lerp(troughCol, bodyCol, saturate(ndl * 0.82 + crestHeight * 0.35));
    // Subsurface turquoise-indigo scatter strictly inside steep sunlit wave backs
    col += (isBiolume ? float3(0.016, 0.11, 0.13) : float3(0.012, 0.045, 0.068)) * pow(crestHeight, 2.4) * ndl * (0.75 + aBass * 1.45);
    col = lerp(col, skyRefl, fres * 0.48);
    col += moonCol * (specBroad * 0.22 + specCrisp * 0.92);

    // Subtle lacy organic sea-foam veins tracing ONLY the highest windward breaking crests
    float foamTex = fbm(wp * 18.0 + float2(gx, gy) * 1.4);
    float foam = smoothstep(0.62, 0.92, crestHeight + (foamTex - 0.5) * 0.32) * smoothstep(0.46, 0.76, foamTex);
    col += float3(0.32, 0.42, 0.54) * foam * 0.30;

    // Interactive bioluminescent sapphire/cyan plankton wake glowing naturally inside cursor & click wave ripples!
    float wakeGlow = saturate(sim.z * 0.85 + abs(sim.x) * 0.52);
    float bioSparkle = 0.55 + 0.45 * fbm(wp * 26.0 + t * 0.5);
    float3 bioCol = isBiolume ? float3(0.08, 0.86, 0.84) : float3(0.12, 0.46, 0.94);
    col += bioCol * wakeGlow * bioSparkle * (0.45 + 0.55 * crestHeight) * (isBiolume ? 0.52 : 0.28);
    if (isBiolume) {
        col += bioCol * pow(crestHeight, 3.2) * (0.24 + aEnergy * 0.88) * bioSparkle;
    } else {
        col += bioCol * pow(crestHeight, 3.4) * aHigh * 0.45 * bioSparkle;
    }

    float2 vc = (uv - 0.5) * float2(1.06, 1.12);
    col *= saturate(1.0 - 0.26 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 1. KINTSUGI & SUMI-E WASHI (Fluid Advection + Washi Fiber Capillary + 24K Gold)
// ============================================================================

const HLSL_KINTSUGI_SUMI: &str = r#"
// Sculptural organic ceramic fracture lines (Ma — 85% serene Washi negative space, NOT a tiled Voronoi grid!)
float2 kintsugiCrackField(float2 uv, float aspect) {
    float2 p = uv * float2(aspect, 1.0);
    // Multi-octave angular stoneware fracture warp
    float wCoarse = fbm(p * 3.1 + float2(1.7, 4.2)) - 0.5;
    float wMid    = fbm(p * 8.4 + float2(5.3, 2.1)) - 0.5;
    float wFine   = vnoise(p * 26.0 + float2(2.8, 9.4)) - 0.5;
    float jagged  = wCoarse * 0.145 + wMid * 0.042 + wFine * 0.008;

    // 1. Primary sweeping diagonal ceramic fracture from lower-left through golden center to upper-right
    float yMain = 0.84 - 0.58 * uv.x - 0.08 * sin(uv.x * 4.4 - 0.5) + jagged;
    float dMain = abs(uv.y - yMain);
    // Authentic variable hand-lacquered seam thickness (wider at stress inflection, gossamer thin at tips)
    float wMain = 0.0022 + 0.0036 * exp(-pow((uv.x - 0.44) * 3.2, 2.0)) + 0.0014 * smoothstep(0.25, 0.85, fbm(p * 9.0));
    float mainGold = 1.0 - smoothstep(wMain * 0.45, wMain * 1.45, dMain);
    float mainUrushi = (1.0 - smoothstep(wMain * 1.1, wMain * 2.9, dMain)) * (1.0 - mainGold);

    // 2. Secondary branch splitting cleanly off the primary junction (uv.x ~ 0.44) down toward bottom-right
    float jx = 0.44;
    float jy = 0.84 - 0.58 * jx - 0.08 * sin(jx * 4.4 - 0.5) + (fbm(float2(jx * aspect, 0.56) * 3.1 + float2(1.7, 4.2)) - 0.5) * 0.145;
    float bt = saturate((uv.x - jx) / 0.44);
    float yBranch = yMain + (uv.x - jx) * (0.76 + 0.22 * sin((uv.x - jx) * 6.5)) + (wMid * 0.036 + wFine * 0.006) * bt;
    float branchActive = smoothstep(jx - 0.008, jx + 0.015, uv.x) * (1.0 - smoothstep(0.84, 0.96, uv.x));
    float wBranch = lerp(0.0034, 0.0009, bt);
    float dBranch = abs(uv.y - yBranch);
    float brGold = (1.0 - smoothstep(wBranch * 0.4, wBranch * 1.45, dBranch)) * branchActive;
    float brUrushi = (1.0 - smoothstep(wBranch * 1.0, wBranch * 2.8, dBranch)) * branchActive * (1.0 - brGold);

    // 3. Delicate hairline upper stress fissure branching softly off uv.x ~ 0.27 toward upper-left
    float jx2 = 0.27;
    float bt2 = saturate((jx2 - uv.x) / 0.22);
    float yHair = yMain - (jx2 - uv.x) * (1.18 + 0.35 * cos((jx2 - uv.x) * 8.0)) + wMid * 0.028 * bt2;
    float hairActive = smoothstep(jx2 + 0.006, jx2 - 0.012, uv.x) * (1.0 - smoothstep(0.06, 0.22, jx2 - uv.x));
    float wHair = lerp(0.0020, 0.0006, bt2);
    float dHair = abs(uv.y - yHair);
    float hairGold = (1.0 - smoothstep(wHair * 0.35, wHair * 1.4, dHair)) * hairActive * 0.88;

    float _unused = jy * 0.0;
    float gold = saturate(max(max(mainGold, brGold), hairGold) + _unused);
    float urushi = saturate(max(mainUrushi, brUrushi));
    return float2(gold, urushi);
}

float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.30);
    }

    float4 prev = tSimA.Sample(sClamp, uv);
    float2 vel = prev.xy;

    // Gentle semi-Lagrangian self-advection + subtle capillary curl
    float2 backUv = uv - vel * dt * 0.14;
    float4 adv = tSimA.Sample(sClamp, backUv);
    vel = adv.xy * pow(0.30, dt);

    float n0 = fbm(uv * float2(4.0, 8.5) + float2(t * 0.025, -t * 0.012));
    float n1 = fbm(uv * float2(4.0, 8.5) + float2(t * 0.025 + 0.08, -t * 0.012));
    float n2 = fbm(uv * float2(4.0, 8.5) + float2(t * 0.025, -t * 0.012 + 0.08));
    float2 curl = float2(n2 - n0, -(n1 - n0)) * 0.78;
    vel += curl * dt * (0.22 + pow(saturate(uAudio.x), 0.75) * 0.95);

    if (uExtra.y > 0.5 && uMouseVel.z > 0.05) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float brush = exp(-d * d * 220.0) * uMouseVel.z;
        vel += clamp(uMouseVel.xy, -2.0, 2.0) * brush * dt * 1.15;
    }

    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.95) {
            float2 dvec = (uv - uRipples[i].xy) * float2(aspect, 1.0);
            float dist = length(dvec);
            float ring = exp(-pow((dist - age * 0.16) * 24.0, 2.0)) * (1.0 - age / 0.95);
            vel += normalize(dvec + 1e-4) * ring * dt * 0.72 * uRipples[i].w;
        }
    }

    vel = clamp(vel, -0.40, 0.40);
    float wet = saturate(adv.w * pow(0.84, dt) + length(vel) * 0.85 * dt);
    return float4(vel, 0.0, wet);
}

float4 PSSimB(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    // Frame 0: Compose serene Sumi-e Kyoto misty mountains + graceful dry-brush Enso sweep
    if (uExtra.x < 1.5) {
        float2 p = uv * float2(aspect, 1.0);
        // Three layered distant misty Kyoto mountain ridges (soft translucent sumi wash)
        float r1 = 0.62 + 0.08 * sin(uv.x * 3.1 - 0.4) + 0.045 * (fbm(float2(uv.x * 4.6, 1.3)) - 0.5);
        float r2 = 0.73 + 0.055 * cos(uv.x * 4.5 + 1.0) + 0.038 * (fbm(float2(uv.x * 7.0, 4.1)) - 0.5);
        float r3 = 0.84 + 0.04 * sin(uv.x * 6.2 + 2.3) + 0.025 * (fbm(float2(uv.x * 9.5, 7.2)) - 0.5);
        float mist1 = (1.0 - smoothstep(r1 - 0.04, r1 + 0.015, uv.y)) * smoothstep(r1 - 0.22, r1 - 0.01, uv.y);
        float mist2 = (1.0 - smoothstep(r2 - 0.03, r2 + 0.012, uv.y)) * smoothstep(r2 - 0.16, r2 - 0.006, uv.y);
        float mist3 = (1.0 - smoothstep(r3 - 0.025, r3 + 0.012, uv.y)) * smoothstep(r3 - 0.11, r3 - 0.005, uv.y);
        float ridgeInk = saturate(mist1 * 0.44 + mist2 * 0.68 + mist3 * 0.86);

        // Sweeping asymmetrical zen dry-brush calligraphic Enso arc (feathered horsehair bristles!)
        float2 ec = float2(0.67 * aspect, 0.44);
        float2 dp = p - ec;
        float rad = length(dp);
        float ang = atan2(dp.y, dp.x);
        float bristleArc = fbm(float2(ang * 3.5, rad * 42.0));
        float dryStreak  = vnoise(float2(ang * 14.0, rad * 110.0));
        float ensoGap = smoothstep(-2.45, -1.55, ang);
        float taper = smoothstep(-2.3, -1.2, ang) * (1.0 - 0.35 * smoothstep(2.1, 3.1, ang));
        float ensoW = max(0.009, (0.022 + 0.010 * sin(ang * 1.4 + 0.8) + 0.007 * (bristleArc - 0.5)) * (0.45 + 0.55 * taper));
        float enso = (1.0 - smoothstep(ensoW * 0.35, ensoW * 1.45, abs(rad - 0.225))) * ensoGap;
        enso *= smoothstep(0.24, 0.72, bristleArc * 0.65 + dryStreak * 0.55);

        float ink = saturate(ridgeInk * 0.60 + enso * 0.82);
        return float4(ink, 0.0, ink * 0.78, enso * 0.45);
    }

    float4 flow = tSimA.Sample(sClamp, uv);
    float fiberPerm = 0.55 + 0.9 * vnoise(uv * float2(42.0, 145.0));
    float2 advUv = uv - flow.xy * dt * 0.12 * fiberPerm;
    float4 cur = tSimB.Sample(sClamp, advUv);

    // Anisotropic capillary diffusion along horizontal mulberry paper fibers
    float4 nL = tSimB.Sample(sClamp, uv - float2(px.x * 1.25, 0.0));
    float4 nR = tSimB.Sample(sClamp, uv + float2(px.x * 1.25, 0.0));
    float4 nU = tSimB.Sample(sClamp, uv - float2(0.0, px.y * 0.75));
    float4 nD = tSimB.Sample(sClamp, uv + float2(0.0, px.y * 0.75));
    float4 avg = (nL + nR) * 0.31 + (nU + nD) * 0.19;

    float ink = lerp(cur.x, avg.x, saturate(dt * 0.42 * fiberPerm));
    float goldDust = lerp(cur.y, avg.y, saturate(dt * 0.10)) * pow(0.92, dt);
    float stain = max(cur.z * pow(0.972, dt), ink * 0.76);
    ink *= pow(0.955, dt);

    // Quiet eternal breathing of misty horizon ridge
    float r1 = 0.62 + 0.08 * sin(uv.x * 3.1 - 0.4 + sin(t * 0.06) * 0.06) + 0.045 * (fbm(float2(uv.x * 4.6, 1.3)) - 0.5);
    float baseMist = (1.0 - smoothstep(r1 - 0.035, r1 + 0.015, uv.y)) * smoothstep(r1 - 0.20, r1 - 0.01, uv.y);
    ink = max(ink, baseMist * 0.36);

    // Interactive cursor calligraphy: soft feathered sumi wash; fast flicks scatter whisper-fine gold leaf specks
    float rim = cur.w * pow(0.93, dt);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.15) {
        float spd = length(uMouseVel.xy);
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float bristle = 0.45 + 0.55 * vnoise(uv * float2(140.0, 140.0) + t * 0.18);
        float radius = lerp(0.024, 0.010, saturate(spd * 0.6));
        float stroke = exp(-pow(d / radius, 2.0)) * bristle * smoothstep(0.02, 0.20, spd);
        ink = saturate(ink + stroke * dt * 11.5);
        // Delicate scattered gold-leaf dust ONLY on brisk flicks (never a solid yellow worm!)
        float leafSpeck = smoothstep(0.74, 0.94, vnoise(uv * float2(260.0, 260.0)));
        goldDust = saturate(goldDust + stroke * smoothstep(0.85, 1.9, spd) * leafSpeck * dt * 9.0);
        rim = saturate(rim + stroke * dt * 8.0);
    }

    // Desktop click feathered watercolor sumi blossom (organic paper-warped mist + tiny whisper gold dust on rim)
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.95) {
            float2 dp = (uv - uRipples[i].xy) * float2(aspect, 1.0);
            float organicWarp = (fbm(uv * 16.0 + float2(i * 3.1, age * 0.4)) - 0.5) * 0.042;
            float r = length(dp) + organicWarp;
            float rad = 0.018 + age * 0.115;
            float ring = exp(-pow((r - rad) * 32.0, 2.0)) * (1.0 - age / 0.95);
            float core = exp(-pow(r * 16.0, 2.0)) * (1.0 - age / 0.95) * 0.45;
            ink = saturate(ink + (core + ring * 0.72) * dt * 6.5);
            // Tiny sparse gold micro-specks along outer wet boundary only (NO solid yellow medallion!)
            float dustSpeck = smoothstep(0.80, 0.96, vnoise(uv * 290.0 + float2(i * 5.7, 1.3)));
            goldDust = saturate(goldDust + ring * dustSpeck * dt * 4.5);
        }
    }

    return float4(saturate(ink), saturate(goldDust), saturate(stain), saturate(rim));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    bool isIvory = (uSimRes.w > 0.5);

    float4 sim = tSimB.Sample(sClamp, uv);
    float ink = saturate(max(sim.x, sim.z * 0.85));

    // Evaluate sculptural native-resolution Kintsugi 24K gold seams + urushi lacquer edge directly at display res!
    float2 crack = kintsugiCrackField(uv, aspect);
    float gold = saturate(max(crack.x, sim.y * 0.85));
    float urushi = crack.y;

    // High-resolution woven handmade Kozo Washi mulberry paper fiber texture
    float2 p = uv * float2(aspect, 1.0);
    float fH = vnoise(p * float2(48.0, 320.0));
    float fV = vnoise(p * float2(290.0, 56.0));
    float fineGrain = vnoise(p * 420.0);
    float deckle = fbm(p * 6.8);
    float washiFiber = (fH * 0.55 + fV * 0.30 + fineGrain * 0.15) - 0.5;
    float fleck = smoothstep(0.85, 0.96, vnoise(p * float2(180.0, 95.0) + deckle * 2.0));

    // Coffee-ring sumi pigment edge pooling
    float inkL = tSimB.Sample(sClamp, uv - float2(px.x * 1.5, 0.0)).x;
    float inkR = tSimB.Sample(sClamp, uv + float2(px.x * 1.5, 0.0)).x;
    float inkU = tSimB.Sample(sClamp, uv - float2(0.0, px.y * 1.5)).x;
    float inkD = tSimB.Sample(sClamp, uv + float2(0.0, px.y * 1.5)).x;
    float inkEdge = saturate(length(float2(inkR - inkL, inkD - inkU)) * 3.5);

    // Native-resolution beveled gold-seam micro-normal for razor-crisp metallic 24K reflection
    float2 dpx = 1.2 / uResTime.xy;
    float gL = kintsugiCrackField(uv - float2(dpx.x, 0.0), aspect).x;
    float gR = kintsugiCrackField(uv + float2(dpx.x, 0.0), aspect).x;
    float gU = kintsugiCrackField(uv - float2(0.0, dpx.y), aspect).x;
    float gD = kintsugiCrackField(uv + float2(0.0, dpx.y), aspect).x;
    float goldGrain = vnoise(p * 360.0) - 0.5;
    float3 goldN = normalize(float3((gL - gR) * 2.8 + goldGrain * 0.22, (gU - gD) * 2.8 + goldGrain * 0.22, 1.0));

    float2 lOff = (uMouse.xy - 0.5) * 0.35 * uExtra.y;
    float3 L = normalize(float3(0.45 + lOff.x, -0.52 + lOff.y, 0.72));
    float3 V = float3(0.0, 0.0, 1.0);
    float3 H = normalize(L + V);

    float3 paperCol;
    if (isIvory) {
        paperCol = float3(0.77, 0.71, 0.61) * (0.94 + 0.11 * deckle + 0.08 * washiFiber);
        paperCol = lerp(paperCol, float3(0.58, 0.51, 0.42), fleck * 0.35);
        float3 washTint = float3(0.12, 0.135, 0.155);
        float3 inkCol = float3(0.022, 0.024, 0.028);
        paperCol = lerp(paperCol, washTint, smoothstep(0.05, 0.55, ink) * 0.82);
        paperCol = lerp(paperCol, inkCol, smoothstep(0.35, 0.92, ink + inkEdge * 0.26));
        // Dark red-brown urushi lacquer undercoat hugging gold fracture rim
        paperCol = lerp(paperCol, float3(0.09, 0.045, 0.025), urushi * 0.65);
    } else {
        paperCol = float3(0.022, 0.021, 0.019) * (0.88 + 0.22 * deckle + 0.18 * washiFiber);
        paperCol += float3(0.008, 0.007, 0.006) * fleck;
        float3 mistSmoke = float3(0.105, 0.098, 0.088) * (0.85 + 0.3 * washiFiber);
        float3 lacquerBlk = float3(0.005, 0.005, 0.007);
        paperCol = lerp(paperCol, mistSmoke, smoothstep(0.06, 0.56, ink) * 0.74);
        paperCol = lerp(paperCol, lacquerBlk, smoothstep(0.55, 0.94, ink) * 0.68);
        paperCol += float3(0.042, 0.036, 0.028) * inkEdge * (0.35 + pow(saturate(uAudio.w), 0.75) * 1.15);
        paperCol = lerp(paperCol, float3(0.008, 0.005, 0.004), urushi * 0.80);
    }

    // Brushed 24K Kintsugi Gold Leaf shading with metallic anisotropy
    float ndl = saturate(dot(goldN, L));
    float spec = pow(saturate(dot(goldN, H)), 48.0);
    float specBroad = pow(saturate(dot(goldN, H)), 10.0);
    float goldShimmer = 0.86 + 0.28 * vnoise(p * 220.0);
    float3 goldBase = float3(0.66, 0.44, 0.13) * goldShimmer;
    float3 goldLit = goldBase * (0.36 + 0.86 * ndl)
        + float3(1.0, 0.88, 0.52) * (spec * 1.55 + specBroad * 0.40)
        + float3(0.38, 0.24, 0.06) * pow(saturate(uAudio.x), 0.74) * 0.95;
    float goldMask = smoothstep(0.08, 0.58, gold);
    float3 col = lerp(paperCol, goldLit, goldMask);

    float2 vc = (uv - float2(0.54, 0.46)) * float2(1.12, 1.22);
    col *= saturate(1.0 - 0.30 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 2. BASALT SAND & BRASS CYMATICS (Karesansui Zen Rake + Organic Polar Cymatics)
// ============================================================================

const HLSL_BASALT_SAND: &str = r#"
// Sculpted Karesansui Zen river stone SDFs (two asymmetrical calm basalt monoliths)
float2 zenStoneEval(float2 p) {
    float2 d1 = (p - float2(1.22, 0.56)) / float2(0.155, 0.105);
    float ang1 = atan2(d1.y, d1.x);
    float r1 = length(d1) - (1.0 + 0.06 * sin(ang1 * 3.0 + 0.6) + 0.035 * cos(ang1 * 5.0 - 1.1));
    float2 d2 = (p - float2(0.42, 0.34)) / float2(0.095, 0.070);
    float ang2 = atan2(d2.y, d2.x);
    float r2 = length(d2) - (1.0 + 0.055 * cos(ang2 * 3.0 - 0.8) + 0.03 * sin(ang2 * 4.0));
    return float2(r1, r2);
}

float baseZenSandPattern(float2 uv, float aspect) {
    float2 p = uv * float2(aspect, 1.0);
    float2 st = zenStoneEval(p);
    float ring1 = sin(max(st.x, 0.0) * 34.0) * exp(-max(st.x, 0.0) * 1.45);
    float ring2 = sin(max(st.y, 0.0) * 28.0) * exp(-max(st.y, 0.0) * 1.65);
    float sway = 0.032 * sin(p.x * 2.2) + 0.014 * cos(p.x * 4.7 + 0.9);
    float sweep = sin((p.y + sway) * 115.0);
    float nearStone = saturate(exp(-max(st.x, 0.0) * 1.6) + exp(-max(st.y, 0.0) * 1.9));
    return lerp(sweep * 0.52, (ring1 + ring2) * 0.72, nearStone);
}

// Organic radial/polar Chladni harmonic acoustics centered naturally around primary stone (ZERO boxy grid!)
float polarChladni(float2 p, float t) {
    float2 d = p - float2(1.22, 0.56);
    float r = length(d);
    float th = atan2(d.y, d.x);
    return cos(r * 22.0 - t * 0.65) * cos(th * 5.0 + r * 3.2);
}

float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    float baseH = baseZenSandPattern(uv, aspect);
    if (uExtra.x < 1.5) {
        float initGold = saturate((1.0 - smoothstep(-0.58, -0.14, baseH)) * 0.42);
        return float4(baseH, initGold, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float sandH = cur.x;
    float gold = cur.y;
    float wCur = cur.z;
    float wPrev = cur.w;

    float wL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).z;
    float wR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).z;
    float wU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).z;
    float wD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).z;
    float lap = (wL + wR + wU + wD) - 4.0 * wCur;
    float wNext = (2.0 * wCur - wPrev + 0.21 * lap) * 0.962;

    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.14) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            wNext += exp(-d * d * 420.0) * (1.0 - age / 0.14) * 0.80 * uRipples[i].w;
        }
    }
    wNext = clamp(wNext, -1.0, 1.0);

    sandH = lerp(sandH, baseH, saturate(dt * 0.022));
    sandH += (wNext - wCur) * 0.22;

    // Interactive 3-Tine Wooden Zen Rake along cursor movement vector
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float spd = length(uMouseVel.xy);
        if (spd > 0.015) {
            float2 a = uMouse.zw * float2(aspect, 1.0);
            float2 b = uMouse.xy * float2(aspect, 1.0);
            float2 dir = normalize(b - a + 1e-5);
            float2 perp = float2(-dir.y, dir.x);
            float segLen = max(length(b - a), 1e-4);
            float proj = clamp(dot(p - a, dir), 0.0, segLen);
            float2 closest = a + dir * proj;
            float dAlong = length(p - closest);
            float dPerp = dot(p - closest, perp);
            float rakeWidth = 0.056;
            if (dAlong < rakeWidth) {
                float env = exp(-pow(dPerp / (rakeWidth * 0.55), 2.0)) * (1.0 - smoothstep(rakeWidth * 0.2, rakeWidth, dAlong));
                float tines = cos(dPerp * 175.0) * 0.80;
                sandH = lerp(sandH, tines, saturate(env * 0.72));
                gold = saturate(gold + env * (1.0 - smoothstep(-0.5, 0.18, tines)) * dt * 2.8);
            }
        }
    }

    // Organic brass dust settles naturally in raked troughs; polar Chladni shimmer wakes smoothly with real audio energy!
    float audioGate = smoothstep(0.03, 0.42, max(uAudio.w, uAudio.x));
    float ch = abs(polarChladni(p, t));
    float nodalLine = (1.0 - smoothstep(0.0, 0.18, ch)) * audioGate;
    float troughDust = (1.0 - smoothstep(-0.58, -0.14, sandH)) * 0.36;
    float targetGold = troughDust + nodalLine * 0.62;
    gold = lerp(gold, saturate(targetGold), saturate(dt * (0.28 + audioGate * 1.8)));
    sandH = clamp(sandH + nodalLine * 0.16 * dt, -1.0, 1.0);

    return float4(sandH, saturate(gold), wNext, wCur);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    bool isDune = (uSimRes.w > 0.5);

    float4 sC = tSimA.Sample(sClamp, uv);
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;

    float g1 = hash12(floor(inp.pos.xy));
    float g2 = hash12(floor(inp.pos.xy) + float2(17.3, 41.9));
    float sandMicro = (vnoise(p * 340.0) - 0.5) * 0.16 + (g1 - 0.5) * 0.11;
    float3 N = normalize(float3(
        (hL - hR) * 2.15 + (g1 - 0.5) * 0.20,
        (hU - hD) * 2.15 + (g2 - 0.5) * 0.20,
        1.0
    ));

    float2 lShift = (uMouse.xy - 0.5) * 0.16 * uExtra.y;
    float3 L = normalize(float3(-0.62 + lShift.x, -0.56 + lShift.y, 0.54));
    float3 V = float3(0.0, 0.0, 1.0);
    float3 H = normalize(L + V);

    float ndl = saturate(dot(N, L));
    float troughAo = lerp(0.50, 1.08, saturate(sC.x * 0.5 + 0.5));

    float3 sandDark, sandLit, brassCol;
    if (isDune) {
        sandDark = float3(0.32, 0.26, 0.20);
        sandLit  = float3(0.75, 0.66, 0.53);
        brassCol = float3(0.48, 0.37, 0.22);
    } else {
        sandDark = float3(0.015, 0.016, 0.019);
        sandLit  = float3(0.102, 0.095, 0.088);
        brassCol = float3(0.76, 0.55, 0.22);
    }

    float3 col = lerp(sandDark, sandLit, pow(ndl, 1.15)) * troughAo;
    col *= (0.92 + sandMicro * 0.34);

    float rimFill = saturate(dot(N, normalize(float3(0.55, 0.45, 0.65))));
    col += (isDune ? float3(0.07, 0.06, 0.05) : float3(0.016, 0.018, 0.024)) * rimFill * troughAo;

    // Fine champagne-brass mineral micro-glints nestled strictly inside troughs (zero garish orange patches!)
    float sparkleMask = smoothstep(0.84, 0.996, g1) * sC.y;
    float microSpec = pow(saturate(dot(N, H)), 64.0);
    col = lerp(col, brassCol * (0.24 + 0.78 * ndl), sC.y * (isDune ? 0.16 : 0.24));
    col += float3(1.0, 0.85, 0.48) * sparkleMask * (0.40 + 2.1 * microSpec) * (isDune ? 0.40 : 0.88);

    // Sculpted basalt Zen river stones with soft-penumbra directional shadows & smooth mineral texture
    float2 st = zenStoneEval(p);
    float2 shSt = zenStoneEval(p - L.xy * 0.060);
    float shadowMask = 1.0 - smoothstep(-0.08, 0.18, min(shSt.x, shSt.y));
    col *= lerp(1.0, 0.34, shadowMask * smoothstep(-0.02, 0.06, min(st.x, st.y)));

    float dStone = min(st.x, st.y);
    if (dStone < 0.03) {
        float stoneMask = 1.0 - smoothstep(-0.016, 0.016, dStone);
        float2 stCtr = (st.x < st.y) ? float2(1.22, 0.56) : float2(0.42, 0.34);
        float2 stRad = (st.x < st.y) ? float2(0.155, 0.105) : float2(0.095, 0.070);
        float2 loc = (p - stCtr) / stRad;
        float r2 = saturate(dot(loc, loc));
        float zDome = sqrt(saturate(1.0 - r2 * 0.86));
        float rockFbm = fbm(p * 26.0);
        float rockPores = vnoise(p * 220.0);
        float3 rockN = normalize(float3(
            loc.x * 0.88 + (rockFbm - 0.5) * 0.18,
            loc.y * 0.88 + (rockPores - 0.5) * 0.14,
            max(zDome, 0.22)
        ));
        float rNdl = saturate(dot(rockN, L));
        float rSpec = pow(saturate(dot(rockN, H)), 24.0) * (0.28 + 0.55 * rockPores);
        float3 rockBase = isDune ? float3(0.072, 0.075, 0.080) : float3(0.034, 0.036, 0.041);
        // Silky natural mineral banding (soft gradual strata, zero jagged white line!)
        float strata = smoothstep(0.32, 0.72, fbm(p * float2(10.0, 22.0) + float2(1.4, 0.8)));
        rockBase = lerp(rockBase * 0.82, rockBase * 1.24, strata);
        float3 rockLit = rockBase * (0.26 + 1.18 * rNdl) + float3(0.22, 0.19, 0.15) * rSpec;
        float contact = smoothstep(0.0, 0.10, -dStone);
        rockLit *= lerp(0.50, 1.0, contact);
        col = lerp(col, rockLit, stoneMask);
    }

    float2 vc = (uv - 0.5) * float2(1.12, 1.18);
    col *= saturate(1.0 - 0.26 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 3. FERROFLUID MONOLITH (Viscous Liquid Metal + Fine Rosensweig Crowns + Seamless Leica Studio)
// ============================================================================

const HLSL_FERROFLUID: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.28, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float h = cur.x;
    float hPrev = cur.y;
    float mag = cur.z;

    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;

    // Viscous damped liquid-metal wave PDE
    float hNext = (2.0 * h - hPrev + 0.24 * lap) * 0.978;

    // Two sculpted off-center neodymium coils gently pulsing beneath the liquid-mercury monolith
    float2 p = uv * float2(aspect, 1.0);
    float2 coil1 = float2((0.58 + 0.04 * sin(t * 0.26)) * aspect, 0.48 + 0.03 * cos(t * 0.20));
    float2 coil2 = float2((0.35 + 0.03 * cos(t * 0.19)) * aspect, 0.56 + 0.04 * sin(t * 0.23));
    float dC1 = length(p - coil1);
    float dC2 = length(p - coil2);
    float aBass = pow(saturate(uAudio.x), 0.72);
    float aMid = pow(saturate(uAudio.y), 0.78);
    float baseMag = exp(-dC1 * dC1 * 5.8) * (0.78 + 0.18 * sin(t * 0.60) + aBass * 0.85)
                  + exp(-dC2 * dC2 * 9.2) * (0.52 + 0.14 * cos(t * 0.48) + aMid * 0.65);

    // Slow sweeping magnetic tidal swells radiating out from primary coil
    hNext += sin(dC1 * 14.0 - t * 1.25) * exp(-dC1 * dC1 * 4.5) * dt * (0.16 + aBass * 0.95);

    // Cursor hovering neodymium magnet attracts fluid & excites silky ripples
    float cursorMag = 0.0;
    if (uExtra.y > 0.5 && uMouseVel.z > 0.05) {
        float dM = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        cursorMag = exp(-dM * dM * 18.0) * uMouseVel.z * 0.88;
        float spd = length(uMouseVel.xy);
        hNext += exp(-dM * dM * 85.0) * clamp(spd, 0.06, 1.2) * dt * 1.25;
    }

    // Desktop click radial magnetic wave ring
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.16) {
            float dR = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            hNext += exp(-dR * dR * 290.0) * (1.0 - age / 0.16) * 0.88 * uRipples[i].w;
        }
    }

    float targetMag = saturate(baseMag + cursorMag);
    mag = lerp(mag, targetMag, saturate(dt * 4.2));
    hNext = clamp(hNext, -1.2, 1.2);
    float spikes = smoothstep(0.28, 0.88, mag);
    return float4(hNext, h, mag, spikes);
}

// Sculpted glassy-smooth liquid-metal heightfield + dense Rosensweig magnetic crowns (ZERO crumpled FBM noise!)
float ferroSurfaceHeight(float2 p, float mag, float waveH, float t) {
    // 1. Glassy surface-tension macro swells (pure low-frequency smooth harmonics — liquid mercury is SILKY!)
    float sw1 = sin(p.x * 3.2 + p.y * 1.6 - t * 0.32) * 0.055;
    float sw2 = cos(p.x * 2.1 - p.y * 3.8 + t * 0.26) * 0.048;
    float sw3 = sin((p.x + p.y) * 5.2 + sin(p.x * 1.9 - t * 0.2) * 1.1 + t * 0.22) * 0.022;
    float glassySwell = sw1 + sw2 + sw3;

    // 2. Smooth elevated magnetic dome under peak flux
    float dome = pow(saturate(mag), 1.35) * 0.34;

    // 3. Dense, sculptural Rosensweig magnetic cones on dome crowns (smooth rounded parabolic cusps)
    float spikes = 0.0;
    if (mag > 0.14) {
        float2 drift = float2(sin(p.y * 2.2 + t * 0.18), cos(p.x * 2.2 - t * 0.15)) * 0.03;
        float2 sp = (p + drift) * 54.0;
        float w1 = cos(sp.x);
        float w2 = cos(-0.5 * sp.x + 0.8660254 * sp.y);
        float w3 = cos(-0.5 * sp.x - 0.8660254 * sp.y);
        float hex = saturate((w1 + w2 + w3 + 1.5) / 4.5);
        float crownMask = smoothstep(0.18, 0.86, mag);
        // Smooth sculpted conical meniscus (1.9 power gives silky sloped sides that catch studio softboxes!)
        spikes = pow(hex, 1.9) * crownMask * 0.105;
    }
    return glassySwell + waveH * 0.16 + dome + spikes;
}

// Seamless Spherical Leica / Bang & Olufsen Industrial Studio Environment (velvety continuous lighting!)
float3 sampleStudioEnv(float3 R, bool isBronze) {
    float3 d = normalize(R);
    // Rich continuous studio cyclorama wrap (guarantees sculpted flanks NEVER drop into harsh black holes!)
    float domeWrap = saturate(d.z * 0.5 + 0.5);
    float horizGlow = exp(-pow((d.y + 0.05) * 2.2, 2.0));
    float3 env = isBronze
        ? lerp(float3(0.028, 0.018, 0.012), float3(0.16, 0.098, 0.054), horizGlow * 0.75 + domeWrap * 0.25)
        : lerp(float3(0.020, 0.024, 0.032), float3(0.115, 0.135, 0.168), horizGlow * 0.75 + domeWrap * 0.25);

    // 1. Primary sweeping curved architectural overhead Leica studio softbox ribbon
    float sb1Axis = d.y * 0.84 - d.x * 0.54;
    float sb1Soft = exp(-pow((sb1Axis + 0.28) * 3.4, 2.0));
    float sb1Core = smoothstep(0.68, 0.94, sb1Soft);

    // 2. Crisp secondary gallery rim-light strip opposite the main softbox (carves razor chrome edges!)
    float sb2Axis = d.y * 0.42 + d.x * 0.91;
    float sb2Soft = exp(-pow((sb2Axis - 0.52) * 5.2, 2.0));
    float sb2Core = smoothstep(0.72, 0.96, sb2Soft);

    // 3. Soft warm/cool architectural cyclorama bounce panel low-left for liquid depth
    float bounce = exp(-pow((d.x + 0.58) * 2.2, 2.0)) * exp(-pow((d.y - 0.34) * 2.4, 2.0));

    if (isBronze) {
        env += float3(1.42, 0.98, 0.58) * (sb1Soft * 0.58 + sb1Core * 1.10);
        env += float3(1.25, 0.82, 0.46) * (sb2Soft * 0.45 + sb2Core * 0.92);
        env += float3(0.38, 0.24, 0.16) * bounce * 0.65;
    } else {
        env += float3(1.30, 1.38, 1.52) * (sb1Soft * 0.58 + sb1Core * 1.12);
        env += float3(1.24, 1.12, 0.94) * (sb2Soft * 0.45 + sb2Core * 0.88);
        env += float3(0.22, 0.28, 0.38) * bounce * 0.68;
    }
    return env;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    float t = uResTime.z;
    bool isBronze = (uSimRes.w > 0.5);

    float4 sC = tSimA.Sample(sClamp, uv);
    float4 sL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0));
    float4 sR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0));
    float4 sU = tSimA.Sample(sClamp, uv - float2(0.0, px.y));
    float4 sD = tSimA.Sample(sClamp, uv + float2(0.0, px.y));

    // Smooth central-difference normal over glassy liquid mercury + Rosensweig crowns
    float eps = 0.0020;
    float hXm = ferroSurfaceHeight(p - float2(eps, 0.0), sL.z, sL.x, t);
    float hXp = ferroSurfaceHeight(p + float2(eps, 0.0), sR.z, sR.x, t);
    float hYm = ferroSurfaceHeight(p - float2(0.0, eps), sU.z, sU.x, t);
    float hYp = ferroSurfaceHeight(p + float2(0.0, eps), sD.z, sD.x, t);
    float hC  = ferroSurfaceHeight(p, sC.z, sC.x, t);

    float gx = (hXp - hXm) / (2.0 * eps) * 0.38 + (sR.x - sL.x) * 0.55;
    float gy = (hYp - hYm) / (2.0 * eps) * 0.38 + (sD.x - sU.x) * 0.55;
    float3 N = normalize(float3(-gx, -gy, 1.0));
    float3 V = normalize(float3((uv - 0.5) * float2(0.24 * aspect, 0.24), 1.0));
    float3 R = reflect(-V, N);

    // Metallic Schlick Fresnel + subtle obsidian velvet crevice occlusion
    float ndv = saturate(dot(N, V));
    float fres = pow(1.0 - ndv, 3.4);
    float3 f0 = isBronze ? float3(0.52, 0.34, 0.18) : float3(0.38, 0.41, 0.46);
    float3 F = f0 + (1.0 - f0) * fres;

    float3 envRefl = sampleStudioEnv(R, isBronze);
    float creviceAo = lerp(0.48, 1.0, saturate(hC * 1.6 + 0.52));
    float3 baseMetal = isBronze ? float3(0.020, 0.013, 0.009) : float3(0.012, 0.014, 0.019);

    // Crisp studio pinpoint glints on glossy Rosensweig peaks
    float3 keyL = normalize(float3(0.42, -0.58, 0.69));
    float specPin = pow(saturate(dot(N, normalize(keyL + V))), 110.0);
    float3 specCol = isBronze ? float3(1.0, 0.80, 0.50) : float3(0.90, 0.94, 1.0);

    float3 col = baseMetal * creviceAo + envRefl * F * creviceAo + specCol * specPin * (0.40 + 0.65 * sC.w);

    float2 vc = (uv - 0.5) * float2(1.08, 1.14);
    col *= saturate(1.0 - 0.24 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 4. FLUTED CRYSTAL & TRAVERTINE LIGHT (Multi-Wavelength Snell Refraction Caustics)
// ============================================================================

const HLSL_FLUTED_CRYSTAL: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float h = cur.x;
    float hPrev = cur.y;
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.22 * lap) * 0.962;

    // Gentle acoustic glass chime deflection from cursor sweep & expanding thin click ring
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float spd = length(uMouseVel.xy);
        hNext += exp(-d * d * 190.0) * clamp(spd, 0.0, 0.9) * dt * 0.42;
    }
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.22) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            float ring = exp(-pow((d - age * 0.48) * 34.0, 2.0)) * (1.0 - age / 0.22);
            hNext += ring * 0.36 * uRipples[i].w;
        }
    }

    float2 targetSun = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.52) : float2(0.0, 0.0);
    float2 sun = lerp(cur.zw, targetSun, saturate(dt * 2.8));
    return float4(clamp(hNext, -0.8, 0.8), h, sun.x, sun.y);
}

// Architectural fluted reeded-glass caustic intensity at wavelength refractive index (IOR)
float flutedCausticChannel(float2 p, float aspect, float ior, float sunShiftX, float sunShiftY, float glassWave, float t) {
    // Crisp architectural reeded glass vertical flutes + organic hand-cast glass thickness variation
    float ribFreq = 50.0;
    float handCast = 0.26 * sin(p.y * 2.8 + t * 0.16) + 0.14 * cos(p.y * 5.9 - t * 0.11);
    float phase = (p.x + p.y * 0.12 + sunShiftX * 0.30) * ribFreq + handCast + glassWave * 4.5;

    // Snell cylindrical lens focusing + caustic convergence Jacobian
    float disp = sin(phase) / ior + 0.34 * sin(phase * 2.0 + 0.55) / (ior * ior);
    float kFocal = 0.86 + 0.10 * sin(t * 0.22 + p.y * 2.4 + sunShiftY * 1.8);
    float dDispDx = (cos(phase) / ior + 0.68 * cos(phase * 2.0 + 0.55) / (ior * ior));
    float jacobian = abs(1.0 + kFocal * dDispDx);
    float caustic = 0.165 / (0.095 + jacobian * jacobian);

    // Dramatic diagonal cathedral afternoon sunlight aperture slanting from upper-right to lower-left
    float diag = (p.y - 0.08) - (0.68 - (p.x / max(aspect, 1.0)) * 0.52 + sunShiftY * 0.18 + disp * 0.04);
    float mainShaft = exp(-pow(diag * 2.55, 2.0));

    // Architectural tall slim steel window mullions dividing the glass into 3 museum panes
    float u = p.x / max(aspect, 1.0);
    float m1 = smoothstep(0.008, 0.022, abs(u - (0.34 + sunShiftX * 0.04)));
    float m2 = smoothstep(0.008, 0.022, abs(u - (0.68 + sunShiftX * 0.04)));
    float outerFrame = smoothstep(0.04, 0.14, u) * (1.0 - smoothstep(0.86, 0.96, u));
    float mullionShadow = (0.18 + 0.82 * min(m1, m2)) * (0.20 + 0.80 * outerFrame);

    return caustic * mainShaft * mullionShadow;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 p = uv * float2(aspect, 1.0);
    float t = uResTime.z;
    bool isTravertine = (uSimRes.w > 0.5);

    float4 sim = tSimA.Sample(sClamp, uv);
    float wave = sim.x;
    float sunX = sim.z + sin(t * 0.15) * 0.12;
    float sunY = sim.w + cos(t * 0.12) * 0.07;

    // Tactile Roman Travertine / Honed Dark Slate architectural ashlar stone wall
    float vein1 = fbm(float2(p.x * 3.4, p.y * 24.0));
    float vein2 = fbm(float2(p.x * 10.5 + vein1 * 1.5, p.y * 52.0));
    float pores = smoothstep(0.64, 0.88, vnoise(float2(p.x * 90.0, p.y * 260.0)));
    float micro = vnoise(p * 340.0) - 0.5;
    // Crisp architectural stone slab ashlar joints (horizontal courses + staggered verticals)
    float course = floor(p.y * 2.2 + 0.12);
    float jointH = 1.0 - smoothstep(0.0012, 0.0042, abs(frac(p.y * 2.2 + 0.12) - 0.5));
    float jointV = 1.0 - smoothstep(0.0012, 0.0038, abs(frac(p.x * 1.12 + course * 0.5) - 0.5));
    float seam = max(jointH, jointV) * 0.42;

    float3 stoneN = normalize(float3(
        (vnoise(p * 130.0) - 0.5) * 0.14,
        (vein2 - 0.5) * 0.34 - pores * 0.26,
        1.0
    ));
    float3 sunL = normalize(float3(0.50 + sunX * 0.38, -0.56 + sunY * 0.28, 0.66));
    float stoneLit = 0.58 + 0.52 * saturate(dot(stoneN, sunL));

    float3 wallBase;
    if (isTravertine) {
        wallBase = lerp(float3(0.42, 0.36, 0.29), float3(0.66, 0.58, 0.48), vein1);
        wallBase = lerp(wallBase, float3(0.28, 0.23, 0.18), pores * 0.38);
        wallBase *= (0.93 + micro * 0.09) * (1.0 - seam * 0.42) * stoneLit;
    } else {
        wallBase = lerp(float3(0.016, 0.020, 0.026), float3(0.042, 0.048, 0.058), vein1);
        wallBase = lerp(wallBase, float3(0.009, 0.011, 0.015), pores * 0.42);
        wallBase *= (0.92 + micro * 0.12) * (1.0 - seam * 0.52) * stoneLit;
    }

    // Dramatic diagonal gallery sunlight shadow (creates rich sunlit vs cool shaded contrast!)
    float sunDiag = smoothstep(-0.28, 0.44, (uv.x * 0.72 - uv.y * 0.85 + 0.32 + sunX * 0.20));
    float3 shadowTint = isTravertine ? float3(0.36, 0.37, 0.42) : float3(0.34, 0.38, 0.46);
    wallBase *= lerp(shadowTint, float3(1.0, 0.98, 0.94), sunDiag);

    // Multi-wavelength Snell Refraction Caustics (distinct dispersive RGB optical paths!)
    float aBass = pow(saturate(uAudio.x), 0.74);
    float aHigh = pow(saturate(uAudio.z), 0.76);
    float aEnergy = pow(saturate(uAudio.w), 0.78);
    float cR = flutedCausticChannel(p, aspect, 1.450 - aBass * 0.025, sunX, sunY, wave, t);
    float cG = flutedCausticChannel(p, aspect, 1.545, sunX, sunY, wave, t);
    float cB = flutedCausticChannel(p, aspect, 1.650 + aHigh * 0.025, sunX, sunY, wave, t);

    // Warm cathedral gold beam + crisp jewel-like diamond prismatic edge dispersion
    float3 prismCol = float3(cR * 1.28, cG * 1.02, cB * 0.96) * (0.95 + aEnergy * 0.85);
    float3 warmCore = float3(1.00, 0.86, 0.64) * min(cR, min(cG, cB)) * 0.40;

    float3 col = wallBase
        + (prismCol * (isTravertine ? 0.54 : 0.74) + warmCore * (isTravertine ? 0.38 : 0.45)) * (0.84 + 0.32 * vein2);

    float2 vc = (uv - 0.5) * float2(1.08, 1.14);
    col *= saturate(1.0 - 0.24 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 5. LIVING TIDEPOOL (True Gray-Scott Brain-Coral Morphogenesis + Shallow Water PDE)
// ============================================================================

const HLSL_LIVING_TIDEPOOL: &str = r#"
// Pass A: True Gray-Scott Reaction-Diffusion PDE (U = x, V = y, smooth relief = z, bio glow = w)
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z;

    // Frame 0: ZERO grid seeding! Seed strictly along domain-warped organic coastal reef filaments
    // so 340 GPU warmup steps blossom into continuous, intricate, museum-grade brain-coral labyrinths!
    if (uExtra.x < 1.5) {
        float2 p = uv * float2(aspect, 1.0);
        float2 warp1 = float2(fbm(p * 3.1 + float2(1.4, 5.2)), fbm(p * 3.1 + float2(8.3, 2.7))) - 0.5;
        float2 warp2 = float2(fbm(p * 6.8 + warp1 * 1.8), fbm(p * 6.8 + warp1 * 1.8 + float2(4.1, 3.3))) - 0.5;
        float field = fbm(p * 4.6 + warp1 * 1.65 + warp2 * 0.55);
        // Thin meandering organic contour filaments + irregular organic reef crest mask
        float filament1 = 1.0 - smoothstep(0.012, 0.042, abs(field - 0.49));
        float filament2 = 1.0 - smoothstep(0.010, 0.036, abs(fbm(p * 8.2 + warp2 * 1.4) - 0.52));
        float reefMask = smoothstep(0.32, 0.68, fbm(p * 2.2 + float2(2.6, 0.9)));
        float seed = saturate((filament1 + filament2 * 0.75) * (0.45 + 0.55 * reefMask));
        float v0 = (seed > 0.35) ? 0.52 : 0.0;
        float u0 = 1.0 - v0 * 0.85;
        return float4(u0, v0, v0 * 0.7, 0.0);
    }

    float4 cur = tSimA.Sample(sWrap, uv);
    float u = cur.x;
    float v = cur.y;

    // 9-point isotropic Laplacian for silky curved brain-coral meanders (zero square axis bias!)
    float2 lap = -cur.xy;
    lap += (tSimA.Sample(sWrap, uv + float2( px.x,  0.0)).xy
          + tSimA.Sample(sWrap, uv + float2(-px.x,  0.0)).xy
          + tSimA.Sample(sWrap, uv + float2( 0.0,  px.y)).xy
          + tSimA.Sample(sWrap, uv + float2( 0.0, -px.y)).xy) * 0.20;
    lap += (tSimA.Sample(sWrap, uv + float2( px.x,  px.y)).xy
          + tSimA.Sample(sWrap, uv + float2(-px.x,  px.y)).xy
          + tSimA.Sample(sWrap, uv + float2( px.x, -px.y)).xy
          + tSimA.Sample(sWrap, uv + float2(-px.x, -px.y)).xy) * 0.05;

    // Classic lush organic brain-coral labyrinth parameter zone
    float zone = fbm(uv * float2(3.0, 2.2) + float2(sin(t * 0.018) * 0.18, 0.0));
    float F = lerp(0.035, 0.042, zone);
    float k = lerp(0.0592, 0.0616, zone);

    // Delicate cursor bioluminescent wake & fine coral excitation (never floods a flat blob!)
    float bio = cur.w * 0.962;
    if (uExtra.y > 0.5 && uMouseVel.z > 0.15) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float wake = exp(-d * d * 480.0) * uMouseVel.z;
        F += wake * 0.004;
        bio = saturate(bio + wake * 0.45);
    }
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.55) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            float ring = exp(-pow((d - age * 0.22) * 38.0, 2.0)) * (1.0 - age / 0.55);
            bio = saturate(bio + ring * 0.65);
        }
    }

    float uvv = u * v * v;
    float dtGs = 1.0;
    float uNext = saturate(u + (0.16 * lap.x - uvv + F * (1.0 - u)) * dtGs);
    float vNext = saturate(v + (0.08 * lap.y + uvv - (F + k) * v) * dtGs);
    float smoothV = lerp(cur.z, vNext, 0.22);

    return float4(uNext, vNext, smoothV, bio);
}

// Pass B: Shallow Tidepool Water Wave PDE
float4 PSSimB(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    if (uExtra.x < 1.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimB.Sample(sClamp, uv);
    float h = cur.x;
    float hPrev = cur.y;
    float hL = tSimB.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimB.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimB.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimB.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.22 * lap) * 0.974;

    hNext += sin(uv.x * 14.0 + uv.y * 8.5 - t * 1.1) * dt * 0.035;

    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float spd = length(uMouseVel.xy);
        hNext += exp(-d * d * 260.0) * clamp(spd, 0.04, 1.1) * dt * 1.15;
    }
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.14) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            hNext += exp(-d * d * 360.0) * (1.0 - age / 0.14) * 0.85 * uRipples[i].w;
        }
    }

    return float4(clamp(hNext, -1.0, 1.0), h, 0.0, 0.0);
}

// Smooth fluid dual-layer underwater optical caustics (zero polygonal straight Voronoi edges!)
float smoothWaterCaustics(float2 p, float t) {
    float2 q = p * 4.4;
    float2 w = float2(
        sin(q.y * 1.35 + t * 0.42) + 0.55 * cos(q.x * 1.9 - t * 0.31),
        cos(q.x * 1.45 - t * 0.37) + 0.55 * sin(q.y * 1.8 + t * 0.29)
    );
    float2 q2 = q + w * 0.65;
    float c1 = abs(sin(q2.x + cos(q2.y * 1.1 + t * 0.25)));
    float c2 = abs(cos(q2.y - sin(q2.x * 1.15 - t * 0.22)));
    float web1 = pow(saturate(1.0 - c1), 4.0);
    float web2 = pow(saturate(1.0 - c2), 4.0);
    return saturate((web1 + web2) * 0.65);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 px = 1.0 / uSimRes.xy;
    float t = uResTime.z;
    bool isTerracotta = (uSimRes.w > 0.5);

    float wL = tSimB.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float wR = tSimB.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float wU = tSimB.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float wD = tSimB.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float2 p = uv * float2(aspect, 1.0);
    float microRipple = (vnoise(p * 16.0 + float2(t * 0.16, -t * 0.11)) - 0.5) * 0.055;
    float3 waterN = normalize(float3((wL - wR) * 1.85 + microRipple, (wU - wD) * 1.85 - microRipple, 1.0));

    // Snell refraction onto submerged Gray-Scott brain-coral seabed
    float2 refrUv = uv + waterN.xy * 0.013;
    float4 coral = tSimA.Sample(sWrap, refrUv);
    float vC = smoothstep(0.07, 0.34, coral.z);
    float vL = smoothstep(0.07, 0.34, tSimA.Sample(sWrap, refrUv - float2(px.x, 0.0)).z);
    float vR = smoothstep(0.07, 0.34, tSimA.Sample(sWrap, refrUv + float2(px.x, 0.0)).z);
    float vU = smoothstep(0.07, 0.34, tSimA.Sample(sWrap, refrUv - float2(0.0, px.y)).z);
    float vD = smoothstep(0.07, 0.34, tSimA.Sample(sWrap, refrUv + float2(0.0, px.y)).z);

    // Porous calcified limestone/coral micro-relief
    float coralGrain = vnoise(p * 240.0) - 0.5;
    float coralPores = smoothstep(0.58, 0.88, vnoise(p * 145.0));
    float3 coralN = normalize(float3(
        (vL - vR) * 3.4 + coralGrain * 0.16,
        (vU - vD) * 3.4 + coralGrain * 0.16,
        1.0
    ));

    float3 L = normalize(float3(-0.38, -0.52, 0.76));
    float3 V = float3(0.0, 0.0, 1.0);
    float3 H = normalize(L + V);
    float ndl = saturate(dot(coralN, L));

    // Fluid sunlight caustics refracted through shallow tidepool waves onto coral crests
    float caust = smoothWaterCaustics(p + waterN.xy * 0.25, t) * (0.42 + 0.58 * vC);

    float3 floorCol, ridgeCol, crestCol, bioCol, skyCol;
    if (isTerracotta) {
        floorCol = float3(0.032, 0.056, 0.074);
        ridgeCol = float3(0.46, 0.21, 0.14) * (0.86 + 0.24 * coralGrain - 0.14 * coralPores);
        crestCol = float3(0.76, 0.44, 0.30);
        bioCol   = float3(0.98, 0.74, 0.48);
        skyCol   = float3(0.76, 0.88, 0.96);
    } else {
        floorCol = float3(0.006, 0.020, 0.036);
        ridgeCol = float3(0.032, 0.145, 0.185) * (0.86 + 0.24 * coralGrain - 0.14 * coralPores);
        crestCol = float3(0.10, 0.34, 0.38);
        bioCol   = float3(0.28, 0.90, 0.80);
        skyCol   = float3(0.34, 0.58, 0.76);
    }

    // Beer-Lambert depth + photorealistic 3D sculpted coral relief (soft shadow valleys + sunlit porous crests!)
    float3 litCoral = lerp(ridgeCol, crestCol, smoothstep(0.32, 0.88, vC)) * (0.28 + 1.05 * pow(ndl, 1.2));
    // Subtle dark crevice ambient occlusion right around coral base edges
    float edgeAo = lerp(0.58, 1.0, smoothstep(0.0, 0.55, vC));
    float3 seabed = lerp(floorCol * (0.85 + 0.30 * coralGrain), litCoral * edgeAo, vC);
    // Whisper-subtle organic subsurface glow ONLY on sunlit coral tips & active ripples (zero neon cartoon outline!)
    float sunRim = saturate(dot(coralN, L)) * vC;
    seabed += bioCol * sunRim * (0.08 + coral.w * 0.48 + pow(saturate(uAudio.x), 0.74) * 0.72);
    seabed += lerp(skyCol, float3(1.0, 0.97, 0.88), 0.50) * caust * (isTerracotta ? 0.36 : 0.28) * (1.0 + pow(saturate(uAudio.z), 0.76) * 0.95);

    // Crisp Fresnel specular glint on shallow tidepool water ripples
    float waterSpec = pow(saturate(dot(waterN, H)), 76.0);
    float waterFres = pow(1.0 - saturate(dot(waterN, V)), 4.0);
    float3 col = seabed + skyCol * (waterFres * 0.30 + waterSpec * 0.88);

    float2 vc = (uv - 0.5) * float2(1.10, 1.15);
    col *= saturate(1.0 - 0.26 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 6. OBSERVATORY RAIN GLASS (Cohesive Drops + Seamless Round Bokeh + Custom Photo Support)
// ============================================================================

const HLSL_OBSERVATORY_RAIN: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    float t = uResTime.z;

    float edgeCool = saturate(0.38 + 0.42 * length((uv - 0.5) * float2(1.22, 1.12)));
    if (uExtra.x < 1.5) {
        return float4(edgeCool, 0.0, 0.0, 0.0);
    }

    float4 cur = tSimA.Sample(sClamp, uv);
    float fog = cur.x;
    float trail = cur.y * pow(0.88, dt);

    fog = lerp(fog, edgeCool, saturate(dt * 0.036));

    if (uExtra.y > 0.5 && uMouseVel.z > 0.08) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float wipe = exp(-d * d * 120.0) * uMouseVel.z;
        fog = saturate(fog - wipe * dt * 4.5);
        trail = saturate(trail + wipe * dt * 2.2);
    }

    float splash = cur.z * pow(0.65, dt);
    for (int i = 0; i < 8; i++) {
        float age = t - uRipples[i].z;
        if (age >= 0.0 && age < 0.25) {
            float d = length((uv - uRipples[i].xy) * float2(aspect, 1.0));
            splash = saturate(splash + exp(-d * d * 240.0) * (1.0 - age / 0.25));
            fog = saturate(fog - exp(-d * d * 190.0) * dt * 3.0);
        }
    }

    return float4(fog, trail, splash, 0.0);
}

// Architectural Observatory Backdrop with 100% round unclipped bokeh lights!
float3 evalObservatorySkyline(float2 uv, bool isGolden, float blurAmt) {
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float3 skyTop = isGolden ? float3(0.085, 0.072, 0.112) : float3(0.015, 0.030, 0.062);
    float3 skyMid = isGolden ? float3(0.31, 0.165, 0.145)  : float3(0.038, 0.076, 0.128);
    float3 skyHor = isGolden ? float3(0.80, 0.45, 0.24)    : float3(0.145, 0.172, 0.205);

    float3 col = lerp(skyTop, skyMid, smoothstep(0.0, 0.54, uv.y));
    col = lerp(col, skyHor, smoothstep(0.40, 0.79, uv.y));

    // Soft raincloud strata
    float cloud = fbm(float2(uv.x * 3.0, uv.y * 7.0 + 1.2));
    col += (isGolden ? float3(0.24, 0.14, 0.08) : float3(0.042, 0.062, 0.092)) * smoothstep(0.42, 0.78, cloud) * (1.0 - uv.y * 0.68);

    // Layered distant alpine silhouettes (misted depth perspective)
    float m1 = 0.61 + 0.075 * sin(uv.x * 4.1 + 0.4) + 0.042 * (fbm(float2(uv.x * 6.2, 2.0)) - 0.5);
    float m2 = 0.71 + 0.055 * cos(uv.x * 5.8 - 1.1) + 0.030 * (fbm(float2(uv.x * 8.6, 5.3)) - 0.5);
    float softEdge = 0.006 + blurAmt * 0.042;
    float mask1 = smoothstep(m1 - softEdge, m1 + softEdge, uv.y);
    float mask2 = smoothstep(m2 - softEdge, m2 + softEdge, uv.y);
    float3 ridge1Col = isGolden ? float3(0.135, 0.092, 0.108) : float3(0.025, 0.044, 0.070);
    float3 ridge2Col = isGolden ? float3(0.048, 0.036, 0.046) : float3(0.010, 0.018, 0.030);
    col = lerp(col, ridge1Col, mask1);
    col = lerp(col, ridge2Col, mask2);

    // Distant warm tungsten harbor / alpine town bokeh orbs (3x3 cell gather using LAMP CENTER Y -> 100% ROUND!)
    float2 gridScale = float2(14.0 * aspect, 14.0);
    float2 gPos = uv * gridScale;
    float2 baseId = floor(gPos);
    for (int dy = -1; dy <= 1; dy++) {
        for (int dx = -1; dx <= 1; dx++) {
            float2 cid = baseId + float2((float)dx, (float)dy);
            float h = hash12(cid + float2(7.1, 3.3));
            if (h > 0.70) {
                float2 jit = (hash22(cid + float2(1.9, 4.7)) - 0.5) * 0.65;
                float2 lampCenter = cid + 0.5 + jit;
                float lampUvY = lampCenter.y / gridScale.y;
                // Gate strictly on the lamp's CENTER Y so no bokeh disc is ever sliced at the horizon!
                float bandFade = smoothstep(0.73, 0.77, lampUvY) * (1.0 - smoothstep(0.86, 0.94, lampUvY));
                if (bandFade > 0.001) {
                    float d = length(gPos - lampCenter);
                    float rad = lerp(0.09, 0.42, blurAmt) * lerp(0.75, 1.25, frac(h * 19.3));
                    // Photographic aperture bokeh disc with subtle luminous rim
                    float disc = 1.0 - smoothstep(rad * 0.55, rad, d);
                    float softHalo = exp(-pow(d / max(rad * 1.15, 0.05), 2.0)) * 0.35;
                    float energy = (disc * 0.85 + softHalo) * bandFade * lerp(1.0, 0.42, blurAmt);
                    float3 lampCol = (h > 0.88) ? float3(1.25, 0.74, 0.34)
                                   : (h > 0.79) ? float3(0.95, 0.58, 0.30)
                                                : float3(0.55, 0.78, 1.00);
                    col += lampCol * energy * (isGolden ? 0.58 : 0.78);
                }
            }
        }
    }

    return col;
}

float3 sampleBackdrop(float2 uv, float blurAmt, bool isGolden) {
    if (uExtra.w > 0.5) {
        if (blurAmt < 0.02) {
            return pow(tBg.Sample(sClamp, saturate(uv)).rgb, 2.2);
        }
        float3 acc = float3(0.0, 0.0, 0.0);
        float rad = blurAmt * 0.016;
        float aspect = uResTime.x / max(uResTime.y, 1.0);
        for (int i = 0; i < 12; i++) {
            float r = sqrt(((float)i + 0.5) / 12.0) * rad;
            float theta = (float)i * 2.39996323;
            float2 off = float2(cos(theta) / aspect, sin(theta)) * r;
            acc += pow(tBg.Sample(sClamp, saturate(uv + off)).rgb, 2.2);
        }
        return acc / 12.0;
    }
    return evalObservatorySkyline(uv, isGolden, blurAmt);
}

// Single physical cohesive raindrop layer: returns (normal.x, normal.y, dropMask, trailClearMask)
float4 rainDropLayer(float2 uv, float scale, float t, float seedOffset) {
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 st = uv * float2(aspect * scale, scale * 0.40);
    float colId = floor(st.x);
    float colHash = hash12(float2(colId, seedOffset));
    float fall = t * (0.20 + 0.16 * colHash) + colHash * 17.3;
    float cellY = floor(st.y - fall);
    float2 cellId = float2(colId, cellY);
    float rnd = hash12(cellId + seedOffset);
    float2 gv = frac(float2(st.x, st.y - fall)) - 0.5;

    float wiggle = sin(st.y * 4.8 + rnd * 6.283) * 0.14 * (0.4 + 0.6 * sin(st.y * 1.8 + colHash * 9.0));
    float dropX = (rnd - 0.5) * 0.50 + wiggle;
    float slip = -0.32 + 0.64 * frac(fall * 0.24 + rnd + 0.12 * sin(t * 1.15 + rnd * 12.0));
    float2 dropPos = float2(dropX, slip);

    // Sculpted gravity-sagging teardrop silhouette (plump bottom lobe, smoothly tapered upper tail)
    float2 rawD = gv - dropPos;
    float2 dp = rawD * float2(1.0, 2.25);
    dp.x *= (1.0 + saturate(-dp.y * 0.55) * 0.32);
    float r = length(dp);
    float hasDrop = step(0.24, rnd);
    float dropSize = lerp(0.13, 0.23, hash12(cellId + 9.4)) * hasDrop;
    float dropMask = (1.0 - smoothstep(dropSize * 0.62, dropSize, r)) * hasDrop;
    float2 dropN = (dropMask > 0.001) ? (dp / max(dropSize, 1e-4)) * dropMask : float2(0.0, 0.0);

    // Clean mist-clearing trail + delicate tiny bead droplets left behind along the wet wake
    float trailWidth = dropSize * 0.68;
    float trailZone = (1.0 - smoothstep(0.0, trailWidth, abs(gv.x - dropPos.x)))
                    * smoothstep(dropPos.y - 0.48, dropPos.y - 0.02, gv.y)
                    * step(gv.y, dropPos.y) * hasDrop;
    float microY = frac(st.y * 7.2 + rnd * 3.1) - 0.5;
    float2 mp = float2((gv.x - dropPos.x) * 3.1, microY * 1.35);
    float microMask = (1.0 - smoothstep(0.11, 0.24, length(mp))) * trailZone;
    dropN += mp * microMask * 0.42;

    return float4(dropN, saturate(dropMask + microMask * 0.85), saturate(trailZone * 0.88));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isGolden = (uSimRes.w > 0.5);

    float4 sim = tSimA.Sample(sClamp, uv);
    float fog = sim.x;
    float2 par = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.014) : float2(0.0, 0.0);

    // 3 Depth-sorted physical droplet layers (Hero runners + Medium runners + Fine condensation mist beads)
    float4 d1 = rainDropLayer(uv, 5.2, t * 0.90, 1.3);
    float4 d2 = rainDropLayer(uv + float2(0.17, 0.31), 9.2, t * 0.66, 7.9);

    float2 microUv = uv * float2(aspect * 36.0, 36.0);
    float2 mId = floor(microUv);
    float2 mF = frac(microUv) - 0.5;
    float mRnd = hash12(mId + 21.7);
    float2 mOff = (hash22(mId) - 0.5) * 0.46;
    float mR = length(mF - mOff);
    float mSize = lerp(0.08, 0.21, mRnd) * step(0.42, mRnd) * (0.35 + 0.65 * fog);
    float mMask = (1.0 - smoothstep(mSize * 0.50, mSize, mR)) * (1.0 - saturate(d1.w + d2.w));
    float2 mN = (mMask > 0.001) ? ((mF - mOff) / max(mSize, 1e-4)) * mMask * 0.42 : float2(0.0, 0.0);

    float2 totalN = d1.xy * 1.12 + d2.xy * 0.72 + mN;
    float dropMask = saturate(d1.z + d2.z + mMask * 0.72);
    float clearTrail = saturate(d1.w + d2.w + sim.y * 0.80);

    // Soft condensation blur ONLY on uncleared glass (trails & crystal droplets stay tack-sharp!)
    float effFog = saturate(fog * (1.0 - clearTrail * 0.92) * (1.0 - dropMask));
    // Authentic optical lens focal inversion inside convex water beads
    float2 refrUv = uv + par - totalN * 0.072;
    float3 col = sampleBackdrop(refrUv, effFog, isGolden);

    // Delicate cool frosted glass veil ONLY on misty regions (cleared trails shine vivid!)
    float3 mistTint = isGolden ? float3(0.40, 0.32, 0.29) : float3(0.14, 0.21, 0.28);
    col = lerp(col, col * 0.86 + mistTint * 0.12, effFog * 0.58);

    // Photorealistic jewel-like water drop optics:
    // 1. Bright internal bottom caustic crescent (overhead skylight refracting & focusing at bottom of drop!)
    float bottomCaustic = smoothstep(0.12, 0.78, totalN.y) * dropMask;
    // 2. Whisper-thin outer rim meniscus + crisp top-left studio sky specular pinpoint
    float3 dropN3 = normalize(float3(totalN * 1.35, 1.0));
    float3 L = normalize(float3(-0.46, -0.64, 0.61));
    float spec = pow(saturate(dot(dropN3, normalize(L + float3(0.0, 0.0, 1.0)))), 88.0);
    float rimThin = smoothstep(0.72, 0.98, length(totalN)) * dropMask;
    float3 skyGlint = isGolden ? float3(1.0, 0.88, 0.72) : float3(0.84, 0.92, 1.0);

    col *= (1.0 - rimThin * 0.18);
    col += skyGlint * (bottomCaustic * (0.19 + pow(saturate(uAudio.x), 0.75) * 0.32) + spec * (0.78 + pow(saturate(uAudio.z), 0.75) * 0.98)) * dropMask;

    float2 vc = (uv - 0.5) * float2(1.04, 1.08);
    col *= saturate(1.0 - 0.18 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

pub const STUDIO_PREVIEW_W: u32 = 1280;
pub const STUDIO_PREVIEW_H: u32 = 720;

/// Reusable offscreen D3D11 shader preview engine dedicated exclusively to AutumnDeck Studio's
/// in-app live preview modal (never attaches to the desktop and never modifies live wallpaper).
pub struct StudioLivePreviewRenderer {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    rt_tex: ID3D11Texture2D,
    st_tex: ID3D11Texture2D,
    renderer: LiveShaderRenderer,
    width: u32,
    height: u32,
    last_theme: LiveWallpaperTheme,
    last_variant: u8,
    custom_photo_path: String,
}

#[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
impl StudioLivePreviewRenderer {
    pub fn new() -> Result<Self, String> {
        let width = STUDIO_PREVIEW_W;
        let height = STUDIO_PREVIEW_H;
        let mut dev_opt: Option<ID3D11Device> = None;
        let mut ctx_opt: Option<ID3D11DeviceContext> = None;
        unsafe {
            if D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev_opt),
                None,
                Some(&mut ctx_opt),
            )
            .is_err()
            {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut dev_opt),
                    None,
                    Some(&mut ctx_opt),
                )
                .map_err(|e| format!("D3D11CreateDevice studio preview: {}", e))?;
            }
        }
        let dev = dev_opt.ok_or_else(|| "Studio preview D3D11 device missing".to_string())?;
        let ctx = ctx_opt.ok_or_else(|| "Studio preview D3D11 context missing".to_string())?;

        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut rt_opt = None;
        unsafe {
            dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_opt))
                .map_err(|e| format!("Studio preview CreateTexture2D RT: {}", e))?;
        }
        let rt_tex = rt_opt.ok_or_else(|| "Studio preview RT texture null".to_string())?;

        let st_desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut st_opt = None;
        unsafe {
            dev.CreateTexture2D(&st_desc, None, Some(&mut st_opt))
                .map_err(|e| format!("Studio preview CreateTexture2D staging: {}", e))?;
        }
        let st_tex = st_opt.ok_or_else(|| "Studio preview staging texture null".to_string())?;

        let renderer = LiveShaderRenderer::new(&dev)?;
        Ok(Self {
            dev,
            ctx,
            rt_tex,
            st_tex,
            renderer,
            width,
            height,
            last_theme: LiveWallpaperTheme::None,
            last_variant: 0,
            custom_photo_path: String::new(),
        })
    }

    pub fn set_custom_photo(&mut self, path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            self.custom_photo_path.clear();
            self.renderer.clear_custom_backdrop();
            return;
        }
        if self.custom_photo_path.eq_ignore_ascii_case(trimmed) {
            return;
        }
        if let Some((bgra, w, h)) = crate::video_wallpaper::load_static_image_bgra(trimmed, 1920, 1080) {
            self.renderer
                .set_custom_backdrop_bgra(&self.dev, trimmed, &bgra, w, h);
            self.custom_photo_path = trimmed.to_string();
        }
    }

    pub fn update_mouse(&mut self, u: f32, v: f32, inside: bool, dt: f32) {
        self.renderer
            .step_cursor_kinematics(u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), inside, inside, dt);
    }

    pub fn click(&mut self, theme: LiveWallpaperTheme, u: f32, v: f32) -> bool {
        let aspect = (self.width as f32) / (self.height.max(1) as f32);
        self.renderer
            .inject_interactive_click(theme, u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), aspect)
    }

    pub fn set_cosmos_options(
        &mut self,
        show_info_hud: bool,
        show_scale_ruler: bool,
        jump_epoch: Option<u8>,
    ) {
        self.renderer
            .set_cosmos_options(show_info_hud, show_scale_ruler, jump_epoch);
    }

    pub fn reset(&mut self) {
        self.renderer.reset_simulation(&self.dev);
    }

    pub fn render_frame(
        &mut self,
        theme: LiveWallpaperTheme,
        variant: u8,
        dt: f32,
        audio_bands: [f32; 4],
        out_bgra: &mut Vec<u8>,
    ) -> Result<(u32, u32), String> {
        let v = variant & 1;
        if theme != self.last_theme || v != self.last_variant {
            self.renderer.reset_simulation(&self.dev);
            self.last_theme = theme;
            self.last_variant = v;
        }
        let has_audio = audio_bands.iter().any(|&a| a > 0.01);
        let cfg = LiveShaderStepConfig {
            theme,
            variant: v,
            speed_pct: 100,
            mouse_react: true,
            audio_react: has_audio,
            audio_bands,
        };
        self.renderer
            .step_and_render(&self.dev, &self.rt_tex, self.width, self.height, dt, cfg)?;

        let byte_len = (self.width as usize) * (self.height as usize) * 4;
        if out_bgra.len() != byte_len {
            out_bgra.resize(byte_len, 255);
        }
        unsafe {
            let s_res: ID3D11Resource = self
                .rt_tex
                .cast()
                .map_err(|e| format!("rt cast: {}", e))?;
            let d_res: ID3D11Resource = self
                .st_tex
                .cast()
                .map_err(|e| format!("st cast: {}", e))?;
            self.ctx.CopyResource(&d_res, &s_res);
            self.ctx.Flush();
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| format!("Map staging: {}", e))?;
            let row_bytes = (self.width as usize) * 4;
            for y in 0..(self.height as usize) {
                std::ptr::copy_nonoverlapping(
                    (mapped.pData as *const u8).add(y * mapped.RowPitch as usize),
                    out_bgra.as_mut_ptr().add(y * row_bytes),
                    row_bytes,
                );
            }
            self.ctx.Unmap(&d_res, 0);
        }
        Ok((self.width, self.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_live_wallpaper_shaders_compile_and_render_distinct_frames() {
        for &theme in &LiveWallpaperTheme::ALL_THEMES {
            #[cfg(not(feature = "store-plus"))]
            if theme.is_plus_only() {
                assert!(
                    render_offscreen_theme_bgra(theme, 0, 320, 180, 1).is_err(),
                    "Free build must exclude Plus shader {:?}",
                    theme
                );
                continue;
            }
            let bgra = render_offscreen_theme_bgra(theme, 0, 320, 180, 12)
                .unwrap_or_else(|e| panic!("Theme {:?} failed GPU compile/render: {}", theme, e));
            assert_eq!(bgra.len(), 320 * 180 * 4);
            // Verify frame is non-blank and has real spatial luminance variation (not flat solid color)
            let mut min_l = 255u8;
            let mut max_l = 0u8;
            for px in bgra.chunks_exact(4).step_by(7) {
                let l = ((px[2] as u32 * 54 + px[1] as u32 * 183 + px[0] as u32 * 19) >> 8) as u8;
                min_l = min_l.min(l);
                max_l = max_l.max(l);
            }
            assert!(
                max_l.saturating_sub(min_l) >= 18,
                "Theme {:?} rendered near-flat image (min_l={}, max_l={})",
                theme,
                min_l,
                max_l
            );
        }

        // Optional full-HD (1280x720) visual verification dump of ALL 6 themes (both variants)
        if let Ok(dir_str) = std::env::var("AUTUMN_SHADER_VERIFY_DIR") {
            let dir = std::path::PathBuf::from(dir_str);
            let _ = std::fs::create_dir_all(&dir);
            for &theme in &LiveWallpaperTheme::ALL_THEMES {
                for variant in [0u8, 1u8] {
                    let bgra = render_offscreen_theme_bgra(theme, variant, 1280, 720, 20)
                        .unwrap_or_else(|e| panic!("HD dump {:?} v{}: {}", theme, variant, e));
                    let path = dir.join(format!("wp_{}_v{}.bmp", theme.as_str(), variant));
                    write_bgra_bmp(&path, &bgra, 1280, 720);
                }
            }
        }
    }

    #[test]
    fn interactive_atlas_clicks_and_hero_captures() {
        use crate::live_wallpaper_atlases::{pt_cell_rect_uv, InteractiveThemeState, ELEMENTS_118};

        // 1. Periodic Table: verify clicking 76 Os (col=7, row=5) selects Z=76 & category legend toggles,
        //    plus verify exact IUPAC shell counts for ALL 118 elements (`sum == Z`, exact GPU packing)!
        for el in &ELEMENTS_118 {
            let sum_e: u32 = el.shells.iter().map(|&n| n as u32).sum();
            assert_eq!(sum_e, el.z as u32, "Element {} ({}) shell sum {} != Z={}", el.sym, el.name, sum_e, el.z);
            let mut st_chk = InteractiveThemeState::default();
            st_chk.selected_id = Some(el.z as u32);
            let (s0, s1) = st_chk.pack_periodic_shells(LiveWallpaperTheme::InteractivePeriodicTable);
            let gpu_shells = [s0[0], s0[1], s0[2], s0[3], s1[0], s1[1], s1[2]];
            assert_eq!(s1[3] as usize, el.shells.len());
            for (si, &cnt) in el.shells.iter().enumerate() {
                assert_eq!(gpu_shells[si] as u8, cnt, "{} shell {} mismatch", el.sym, si);
            }
        }
        let mut st = InteractiveThemeState::default();
        let os = ELEMENTS_118.iter().find(|e| e.z == 76).expect("Osmium present");
        let (x0, y0, x1, y1) = pt_cell_rect_uv(os.col, os.row);
        let os_u = (x0 + x1) * 0.5;
        let os_v = (y0 + y1) * 0.5;
        let cur0 = (0.5f32, 0.5f32, 0.0f32, 0.0f32);
        assert!(st.handle_click(LiveWallpaperTheme::InteractivePeriodicTable, os_u, os_v, 1.0, 16.0 / 9.0, cur0));
        assert_eq!(st.selected_id, Some(76));
        assert!(st.overlay_dirty);
        // Clicking legend category filters cleanly
        assert!(st.handle_click(LiveWallpaperTheme::InteractivePeriodicTable, 0.45, 0.10, 1.0, 16.0 / 9.0, cur0));
        assert!(st.category_filter.is_some());
        assert_eq!(st.selected_id, None);

        // 2. 3D Solar System: clicking live 3D projected position of Saturn selects index 5
        let mut st_sol = InteractiveThemeState::default();
        let t_sol = 2.0f32;
        let aspect = 16.0 / 9.0;
        let (su, sv, _) = crate::live_wallpaper_atlases::solar_planet_screen_uv(5, t_sol, aspect, cur0);
        assert!(st_sol.handle_click(LiveWallpaperTheme::InteractiveSolarOrrery, su, sv, t_sol, aspect, cur0));
        assert_eq!(st_sol.selected_id, Some(5));

        // 3. 3D Stellarium Dome: clicking Orion (default), East-left sky orientation, Dock-safe framing, & 360-deg orbit to Cygnus!
        let mut st_con = InteractiveThemeState::default();
        let (ou, ov, _) = crate::live_wallpaper_stellarium::stellarium_constellation_screen_uv(0, 1.0, aspect, cur0)
            .expect("Orion visible in default 3D Stellarium camera");
        assert!(st_con.handle_click(LiveWallpaperTheme::ConstellationStarAtlas, ou, ov, 1.0, aspect, cur0));
        assert_eq!(st_con.selected_id, Some(0));
        // Verify true inside-looking-out East-left sky orientation (Betelgeuse on LEFT, Rigel on RIGHT, Saiph clear above bottom Dock)
        let (bet_u, bet_v, _) = crate::live_wallpaper_stellarium::stellarium_project_ra_dec(5.92, 7.41, 0.0, aspect, cur0)
            .expect("Betelgeuse visible");
        let (rig_u, rig_v, _) = crate::live_wallpaper_stellarium::stellarium_project_ra_dec(5.24, -8.20, 0.0, aspect, cur0)
            .expect("Rigel visible");
        let (_, saiph_v, _) = crate::live_wallpaper_stellarium::stellarium_project_ra_dec(5.80, -9.67, 0.0, aspect, cur0)
            .expect("Saiph visible");
        assert!(bet_u < rig_u, "Betelgeuse (East, RA 5.92h) must project LEFT of Rigel (West, RA 5.24h)");
        assert!(bet_v < rig_v, "Betelgeuse (+7.4°) must project ABOVE Rigel (-8.2°)");
        assert!(saiph_v < 0.82, "Orion feet (Saiph v={:.3}) must clear bottom Taskbar/Dock zone", saiph_v);
        // Verify `dirToEqUv(ra_dec_to_unit_vec)` matches baked East-left `u = (1 - ra/24).rem_euclid(1)` for all 24 constellations
        for c in &crate::live_wallpaper_stellarium::STELLARIUM_24 {
            let d = crate::live_wallpaper_stellarium::ra_dec_to_unit_vec(c.center_ra_h, c.center_dec_deg);
            let hlsl_u = (d[0].atan2(d[2]) / std::f32::consts::TAU).rem_euclid(1.0);
            let map_u = (1.0 - c.center_ra_h / 24.0).rem_euclid(1.0);
            let du = (hlsl_u - map_u).abs().min(1.0 - (hlsl_u - map_u).abs());
            assert!(du < 1e-4, "Dome UV mismatch for {}: hlsl_u={} map_u={}", c.name, hlsl_u, map_u);
        }
        // Pan around opposite hemisphere (+2.40 rad + northern tilt) and confirm Cygnus (idx=8) becomes clickable!
        let cur_cygnus = (0.5f32, 0.30f32, 1.0f32, 2.40f32);
        let (cu_cyg, cv_cyg, _) = crate::live_wallpaper_stellarium::stellarium_constellation_screen_uv(8, 1.0, aspect, cur_cygnus)
            .expect("Cygnus (idx=8) must be reachable via 360-degree camera orbit");
        let mut st_cyg = InteractiveThemeState::default();
        assert!(st_cyg.handle_click(LiveWallpaperTheme::ConstellationStarAtlas, cu_cyg, cv_cyg, 1.0, aspect, cur_cygnus));
        assert_eq!(st_cyg.selected_id, Some(8));

        // 4. 3D Geo-Earth Globe: click visible city + full 360-deg spin to Tokyo (idx=22) on opposite hemisphere!
        let mut st_earth = InteractiveThemeState::default();
        let mut clicked_city = None;
        for i in 0..crate::live_wallpaper_geo_earth::GEO_CITIES_24.len() {
            if let Some((cu, cv, z)) = crate::live_wallpaper_geo_earth::geo_earth_city_screen_uv(i, 0.0, aspect, cur0) {
                if z > 0.35 {
                    assert!(st_earth.handle_click(LiveWallpaperTheme::LiveNightEarthGlobe, cu, cv, 0.0, aspect, cur0));
                    clicked_city = Some(i as u32);
                    break;
                }
            }
        }
        assert!(clicked_city.is_some());
        assert_eq!(st_earth.selected_id, clicked_city);
        let cur_asia = (0.5f32, 0.55f32, 1.0f32, -2.44f32);
        let (tok_u, tok_v, tok_z) = crate::live_wallpaper_geo_earth::geo_earth_city_screen_uv(22, 0.0, aspect, cur_asia)
            .expect("Tokyo must rotate to front hemisphere under 360-deg orbit");
        assert!(tok_z > 0.35);
        let mut st_tok = InteractiveThemeState::default();
        assert!(st_tok.handle_click(LiveWallpaperTheme::LiveNightEarthGlobe, tok_u, tok_v, 0.0, aspect, cur_asia));
        assert_eq!(st_tok.selected_id, Some(22));

        // 4a. 3D Mars Explorer (Store Plus): click Valles Marineris & Olympus Mons + 360-deg orbit
        #[cfg(feature = "store-plus")]
        {
            let (vm_u, vm_v, vm_z) = crate::live_wallpaper_plus::mars_landmark_screen_uv(0, 0.0, aspect, cur0)
                .expect("Valles Marineris visible in default Mars hero hemisphere");
            assert!(vm_z > 0.65);
            let mut st_mars = InteractiveThemeState::default();
            assert!(st_mars.handle_click(LiveWallpaperTheme::MarsExplorer3D, vm_u, vm_v, 0.0, aspect, cur0));
            assert_eq!(st_mars.selected_id, Some(0));
            let (om_u, om_v, om_z) = crate::live_wallpaper_plus::mars_landmark_screen_uv(1, 0.0, aspect, cur0)
                .expect("Olympus Mons visible in default Mars hero hemisphere");
            assert!(om_z > 0.40);
            let mut st_om = InteractiveThemeState::default();
            assert!(st_om.handle_click(LiveWallpaperTheme::MarsExplorer3D, om_u, om_v, 0.0, aspect, cur0));
            assert_eq!(st_om.selected_id, Some(1));
            let cur_mars_east = (0.5f32, 0.50f32, 1.0f32, -2.74f32);
            let (jez_u, jez_v, jez_z) = crate::live_wallpaper_plus::mars_landmark_screen_uv(8, 0.0, aspect, cur_mars_east)
                .expect("Jezero Crater must rotate to front hemisphere under 360-deg orbit");
            assert!(jez_z > 0.70);
            let mut st_jez = InteractiveThemeState::default();
            assert!(st_jez.handle_click(LiveWallpaperTheme::MarsExplorer3D, jez_u, jez_v, 0.0, aspect, cur_mars_east));
            assert_eq!(st_jez.selected_id, Some(8));
        }

        // 4b. Verify infinite edge-orbit accumulation (> 2*PI rad) & zero snap-back when over dock
        {
            let mut dev_opt: Option<ID3D11Device> = None;
            let ok = unsafe {
                D3D11CreateDevice(
                    None, D3D_DRIVER_TYPE_WARP, HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                    Some(&mut dev_opt), None, None,
                ).is_ok()
            };
            if ok {
                let mut r_kin = LiveShaderRenderer::new(&dev_opt.unwrap()).unwrap();
                r_kin.step_cursor_kinematics(0.5, 0.5, true, true, 0.016);
                // Hold at left edge (`u = 0.0`) for 4.5s -> orbits monotonically past a full 2*PI revolution!
                for _ in 0..280 {
                    r_kin.prev_cursor_uv = r_kin.cursor_uv;
                    r_kin.step_cursor_kinematics(0.0, 0.5, true, true, 1.0 / 60.0);
                }
                assert!(
                    r_kin.orbit_pan.0 < -std::f32::consts::TAU,
                    "Holding at left edge must smoothly orbit past -2*PI (got {})",
                    r_kin.orbit_pan.0
                );
                assert!(r_kin.uniforms.pan[1] < -0.5, "Edge pan directional hint must be active");
                let saved_cam = r_kin.cam_cursor_uv;
                // Sweep briefly onto dock/widget (`over_desktop = false`) -> camera must hold steady, zero yank!
                for _ in 0..10 {
                    r_kin.prev_cursor_uv = r_kin.cursor_uv;
                    r_kin.step_cursor_kinematics(0.5, 0.96, false, true, 1.0 / 60.0);
                }
                assert!((r_kin.cam_cursor_uv.0 - saved_cam.0).abs() < 1e-4);
                assert!(r_kin.cursor_active > 0.95);
            }
        }

        // 5. Isometric Desk: click lamp toggles daylight, click vinyl toggles turntable
        let mut st_desk = InteractiveThemeState::default();
        assert!(!st_desk.desk_lamp_day);
        assert!(st_desk.handle_click(LiveWallpaperTheme::IsometricCozyDesk, 0.38, 0.45, 1.0, aspect, cur0));
        assert!(st_desk.desk_lamp_day);
        assert!(st_desk.handle_click(LiveWallpaperTheme::IsometricCozyDesk, 0.64, 0.55, 1.0, aspect, cur0));
        assert!(!st_desk.desk_vinyl_on);

        // 5b. Observable Universe 3D: scale ruler scrub, [+]/[-]/[▶] buttons & 48 discovery clicks across 20 orders of magnitude!
        {
            use crate::live_wallpaper_cosmos::{
                cosmos_discovery_screen_uv, COSMOS_DISCOVERIES_48, COSMOS_Z_MAX,
            };
            let mut st_cos = InteractiveThemeState::default();
            assert_eq!(st_cos.cosmos_zoom, 0.0);
            // Click [-] zoom-out button (`u=0.966, v=0.836`)
            assert!(st_cos.handle_click(LiveWallpaperTheme::ObservableUniverse3D, 0.966, 0.836, 0.5, aspect, cur0));
            assert!(st_cos.cosmos_zoom_target > 1.2);
            // Click [+] zoom-in button (`u=0.966, v=0.800`) returns back toward Earth
            assert!(st_cos.handle_click(LiveWallpaperTheme::ObservableUniverse3D, 0.966, 0.800, 0.5, aspect, cur0));
            assert!(st_cos.cosmos_zoom_target < 0.1);
            // Click [▶] Auto-Odyssey Tour button (`u=0.966, v=0.872`)
            assert!(st_cos.handle_click(LiveWallpaperTheme::ObservableUniverse3D, 0.966, 0.872, 0.5, aspect, cur0));
            assert!(st_cos.cosmos_tour);
            // Click bottom of right-edge Scale Ruler -> snaps to CMB (`COSMOS_Z_MAX`) and stops tour
            assert!(st_cos.handle_click(LiveWallpaperTheme::ObservableUniverse3D, 0.966, 0.758, 0.5, aspect, cur0));
            assert!(!st_cos.cosmos_tour);
            assert!(st_cos.cosmos_zoom_target > 19.4 && st_cos.cosmos_zoom_target <= COSMOS_Z_MAX);
            // Jump to Pillars of Creation (idx 31) ideal zoom and click its exact screen beacon
            let pillars_idx = COSMOS_DISCOVERIES_48
                .iter()
                .position(|d| d.name.contains("Pillars of Creation"))
                .expect("Pillars of Creation discovery");
            st_cos.cosmos_zoom = COSMOS_DISCOVERIES_48[pillars_idx].z_ideal;
            st_cos.cosmos_zoom_target = st_cos.cosmos_zoom;
            let (pu, pv, _) = cosmos_discovery_screen_uv(pillars_idx, st_cos.cosmos_zoom, 1.0, aspect, cur0)
                .expect("Pillars of Creation must be visible at z_ideal");
            assert!(st_cos.handle_click(LiveWallpaperTheme::ObservableUniverse3D, pu, pv, 1.0, aspect, cur0));
            assert_eq!(st_cos.selected_id, Some(pillars_idx as u32));
            // Clicking anywhere closes Dossier modal
            assert!(st_cos.handle_click(LiveWallpaperTheme::ObservableUniverse3D, 0.15, 0.20, 1.0, aspect, cur0));
            assert_eq!(st_cos.selected_id, None);
        }

        // 6. Verify GPU Periodic Table click popup renders cleanly and differs strongly at center!
        let render_clicked = |theme: LiveWallpaperTheme, click_uv: Option<(f32, f32)>, w: u32, h: u32| -> Vec<u8> {
            let mut dev_opt: Option<ID3D11Device> = None;
            let mut ctx_opt: Option<ID3D11DeviceContext> = None;
            let ok = unsafe {
                D3D11CreateDevice(
                    None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                    Some(&mut dev_opt), None, Some(&mut ctx_opt),
                ).is_ok()
            };
            if !ok {
                unsafe {
                    D3D11CreateDevice(
                        None, D3D_DRIVER_TYPE_WARP, HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                        Some(&mut dev_opt), None, Some(&mut ctx_opt),
                    ).expect("WARP device");
                }
            }
            let dev = dev_opt.unwrap();
            let ctx = ctx_opt.unwrap();
            let rt_desc = D3D11_TEXTURE2D_DESC {
                Width: w, Height: h, MipLevels: 1, ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0, MiscFlags: 0,
            };
            let mut rt_opt = None;
            unsafe { dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_opt)).unwrap(); }
            let rt = rt_opt.unwrap();
            let st_desc = D3D11_TEXTURE2D_DESC {
                Width: w, Height: h, MipLevels: 1, ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING, BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
            };
            let mut st_opt = None;
            unsafe { dev.CreateTexture2D(&st_desc, None, Some(&mut st_opt)).unwrap(); }
            let st_tex = st_opt.unwrap();
            let mut ren = LiveShaderRenderer::new(&dev).unwrap();
            let cfg = LiveShaderStepConfig {
                theme, variant: 0, speed_pct: 100, mouse_react: true,
                audio_react: true, audio_bands: [0.35, 0.25, 0.22, 0.30],
            };
            ren.ensure_theme(&dev, theme, 0).unwrap();
            for f in 0..26 {
                if f == 4 {
                    if let Some((cu, cv)) = click_uv {
                        let _ = ren.inject_interactive_click(theme, cu, cv, (w as f32) / (h as f32));
                    }
                }
                ren.inject_synthetic_stroke(0.32, 0.48, 0.56, 0.44);
                ren.step_and_render(&dev, &rt, w, h, 1.0 / 24.0, cfg).unwrap();
            }
            let mut out = vec![0u8; (w * h * 4) as usize];
            unsafe {
                let s_res: ID3D11Resource = rt.cast().unwrap();
                let d_res: ID3D11Resource = st_tex.cast().unwrap();
                ctx.CopyResource(&d_res, &s_res);
                ctx.Flush();
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                for y in 0..(h as usize) {
                    std::ptr::copy_nonoverlapping(
                        (m.pData as *const u8).add(y * m.RowPitch as usize),
                        out.as_mut_ptr().add(y * (w as usize) * 4),
                        (w as usize) * 4,
                    );
                }
                ctx.Unmap(&d_res, 0);
            }
            out
        };

        let pt_plain = render_clicked(LiveWallpaperTheme::InteractivePeriodicTable, None, 320, 180);
        let pt_os = render_clicked(LiveWallpaperTheme::InteractivePeriodicTable, Some((os_u, os_v)), 320, 180);
        let diff_sum: u64 = pt_plain.iter().zip(pt_os.iter()).map(|(&a, &b)| (a as i32 - b as i32).unsigned_abs() as u64).sum();
        assert!(diff_sum > 200_000, "Clicked Osmium Bohr popup should visibly transform Periodic Table (diff={})", diff_sum);

        if let Ok(dir_str) = std::env::var("AUTUMN_VERIFY_4K_DIR") {
            let dir = std::path::PathBuf::from(dir_str);
            let _ = std::fs::create_dir_all(&dir);
            let (vw, vh) = (1920u32, 1080u32);
            let v_aspect = (vw as f32) / (vh as f32);

            let render_4k_case = |theme: LiveWallpaperTheme, select_id: Option<u32>, focus_uv: (f32, f32), cam: Option<(f32, f32, f32)>| -> Vec<u8> {
                let mut dev_opt: Option<ID3D11Device> = None;
                let mut ctx_opt: Option<ID3D11DeviceContext> = None;
                unsafe {
                    if D3D11CreateDevice(
                        None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                        Some(&mut dev_opt), None, Some(&mut ctx_opt),
                    ).is_err() {
                        D3D11CreateDevice(
                            None, D3D_DRIVER_TYPE_WARP, HMODULE::default(),
                            D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                            Some(&mut dev_opt), None, Some(&mut ctx_opt),
                        ).expect("WARP");
                    }
                }
                let dev = dev_opt.unwrap();
                let ctx = ctx_opt.unwrap();
                let rt_desc = D3D11_TEXTURE2D_DESC {
                    Width: vw, Height: vh, MipLevels: 1, ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    CPUAccessFlags: 0, MiscFlags: 0,
                };
                let mut rt_opt = None;
                unsafe { dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_opt)).unwrap(); }
                let rt = rt_opt.unwrap();
                let st_desc = D3D11_TEXTURE2D_DESC {
                    Width: vw, Height: vh, MipLevels: 1, ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_STAGING, BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
                };
                let mut st_opt = None;
                unsafe { dev.CreateTexture2D(&st_desc, None, Some(&mut st_opt)).unwrap(); }
                let st_tex = st_opt.unwrap();

                let mut ren = LiveShaderRenderer::new(&dev).unwrap();
                ren.ensure_theme_res(&dev, theme, 0, true).unwrap();
                let cfg = LiveShaderStepConfig {
                    theme, variant: 0, speed_pct: 100, mouse_react: cam.is_some(),
                    audio_react: true, audio_bands: [0.30, 0.22, 0.18, 0.25],
                };
                if let Some((cu, cv, px)) = cam {
                    ren.set_test_camera(cu, cv, px);
                }
                for f in 0..24 {
                    if let Some((cu, cv, px)) = cam {
                        ren.set_test_camera(cu, cv, px);
                    }
                    if f == 4 {
                        if let Some(sid) = select_id {
                            ren.interactive.selected_id = Some(sid);
                            ren.interactive.focus_uv = focus_uv;
                            ren.interactive.overlay_dirty = true;
                        }
                    }
                    ren.step_and_render(&dev, &rt, vw, vh, 1.0 / 24.0, cfg).unwrap();
                }
                let mut out = vec![0u8; (vw * vh * 4) as usize];
                unsafe {
                    let s_res: ID3D11Resource = rt.cast().unwrap();
                    let d_res: ID3D11Resource = st_tex.cast().unwrap();
                    ctx.CopyResource(&d_res, &s_res);
                    ctx.Flush();
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                    for y in 0..(vh as usize) {
                        std::ptr::copy_nonoverlapping(
                            (m.pData as *const u8).add(y * m.RowPitch as usize),
                            out.as_mut_ptr().add(y * (vw as usize) * 4),
                            (vw as usize) * 4,
                        );
                    }
                    ctx.Unmap(&d_res, 0);
                }
                let _ = v_aspect;
                out
            };

            let cosmos_only = std::env::var("AUTUMN_VERIFY_COSMOS_ONLY").is_ok();
            if !cosmos_only {
                let cases: &[(&str, LiveWallpaperTheme, Option<u32>, (f32, f32), Option<(f32, f32, f32)>)] = &[
                    ("01_geo_earth_4k", LiveWallpaperTheme::LiveNightEarthGlobe, None, (0.5, 0.5), None),
                    ("01b_geo_earth_rotated_asia", LiveWallpaperTheme::LiveNightEarthGlobe, None, (0.5, 0.5), Some((0.5, 0.55, -2.44))),
                    ("02_geo_earth_city", LiveWallpaperTheme::LiveNightEarthGlobe, Some(6), (0.50, 0.50), None),
                    ("03_aurora_cliffside_beacon", LiveWallpaperTheme::PaperTheaterLighthouse, None, (0.5, 0.5), None),
                    ("04_periodic_bento_lab", LiveWallpaperTheme::InteractivePeriodicTable, None, (0.5, 0.5), None),
                    ("05_periodic_technetium_43", LiveWallpaperTheme::InteractivePeriodicTable, Some(43), (0.50, 0.50), None),
                    ("05b_periodic_carbon_6", LiveWallpaperTheme::InteractivePeriodicTable, Some(6), (0.50, 0.50), None),
                    ("05c_periodic_hydrogen_1", LiveWallpaperTheme::InteractivePeriodicTable, Some(1), (0.50, 0.50), None),
                    ("06_solar_3d_system", LiveWallpaperTheme::InteractiveSolarOrrery, None, (0.5, 0.5), None),
                    ("07_solar_3d_saturn", LiveWallpaperTheme::InteractiveSolarOrrery, Some(5), (0.50, 0.50), None),
                    ("08_stellarium_3d_dome", LiveWallpaperTheme::ConstellationStarAtlas, None, (0.5, 0.5), None),
                    ("08b_stellarium_edge_cygnus", LiveWallpaperTheme::ConstellationStarAtlas, None, (0.5, 0.5), Some((0.965, 0.30, 0.35))),
                    ("09_stellarium_3d_orion", LiveWallpaperTheme::ConstellationStarAtlas, Some(0), (0.50, 0.50), None),
                    ("10_sunset_sea_viaduct_4k", LiveWallpaperTheme::SunsetSeaTrain, None, (0.5, 0.5), None),
                    ("11_mars_3d_globe", LiveWallpaperTheme::MarsExplorer3D, None, (0.5, 0.5), None),
                    ("11b_mars_3d_syrtis_jezero", LiveWallpaperTheme::MarsExplorer3D, None, (0.5, 0.5), Some((0.5, 0.50, -2.74))),
                    ("12_mars_3d_olympus_card", LiveWallpaperTheme::MarsExplorer3D, Some(1), (0.50, 0.50), None),
                ];
                for &(name, th, sid, fuv, cam) in cases {
                    let bgra = render_4k_case(th, sid, fuv, cam);
                    write_bgra_bmp(&dir.join(format!("{}.bmp", name)), &bgra, vw, vh);
                }
            }

            // Full 1080p visual verification across ALL 20 orders of magnitude of Observable Universe 3D!
            {
                use crate::live_wallpaper_cosmos::COSMOS_DISCOVERIES_48;
                let pillars_id = COSMOS_DISCOVERIES_48
                    .iter()
                    .position(|d| d.name.contains("Pillars of Creation"))
                    .unwrap_or(31) as u32;
                let cmb_id = (COSMOS_DISCOVERIES_48.len() - 1) as u32;

                let mut dev_opt: Option<ID3D11Device> = None;
                let mut ctx_opt: Option<ID3D11DeviceContext> = None;
                unsafe {
                    if D3D11CreateDevice(
                        None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                        Some(&mut dev_opt), None, Some(&mut ctx_opt),
                    ).is_err() {
                        D3D11CreateDevice(
                            None, D3D_DRIVER_TYPE_WARP, HMODULE::default(),
                            D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                            Some(&mut dev_opt), None, Some(&mut ctx_opt),
                        ).expect("WARP");
                    }
                }
                let dev = dev_opt.unwrap();
                let ctx = ctx_opt.unwrap();
                let rt_desc = D3D11_TEXTURE2D_DESC {
                    Width: vw, Height: vh, MipLevels: 1, ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    CPUAccessFlags: 0, MiscFlags: 0,
                };
                let mut rt_opt = None;
                unsafe { dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_opt)).unwrap(); }
                let rt = rt_opt.unwrap();
                let st_desc = D3D11_TEXTURE2D_DESC {
                    Width: vw, Height: vh, MipLevels: 1, ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_STAGING, BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
                };
                let mut st_opt = None;
                unsafe { dev.CreateTexture2D(&st_desc, None, Some(&mut st_opt)).unwrap(); }
                let st_tex = st_opt.unwrap();

                let mut ren = LiveShaderRenderer::new(&dev).unwrap();
                ren.ensure_theme_res(&dev, LiveWallpaperTheme::ObservableUniverse3D, 0, true).unwrap();
                let cfg = LiveShaderStepConfig {
                    theme: LiveWallpaperTheme::ObservableUniverse3D,
                    variant: 0,
                    speed_pct: 100,
                    mouse_react: false,
                    audio_react: false,
                    audio_bands: [0.0; 4],
                };
                let cosmos_shots: &[(&str, f32, Option<u32>, f32, bool, bool)] = &[
                    ("13_cosmos_01_earth_leo", 0.00, None, 0.0, true, true),
                    ("13_cosmos_01b_earth_pacific_seam_check", 0.00, None, -2.95, true, true),
                    ("13_cosmos_01c_earth_pure_cinema", 0.00, None, -1.35, false, false),
                    ("13_cosmos_02_moon_scale", 1.68, None, 0.0, true, true),
                    ("13_cosmos_03_solar_system", 5.35, None, 0.0, true, true),
                    ("13_cosmos_04_voyager_oort", 6.60, None, 0.0, true, true),
                    ("13_cosmos_05_orion_nebulae", 12.25, None, 0.0, true, true),
                    ("13_cosmos_06_milky_way", 13.65, None, 0.0, true, true),
                    ("13_cosmos_07_local_group_m87", 16.65, None, 0.0, true, true),
                    ("13_cosmos_07b_cosmic_web", 18.25, None, 0.0, true, true),
                    ("13_cosmos_08_cmb_universe", 19.82, None, 0.0, true, true),
                    ("14_cosmos_dossier_pillars", 12.68, Some(pillars_id), 0.0, true, true),
                    ("14b_cosmos_dossier_cmb", 19.82, Some(cmb_id), 0.0, true, true),
                ];
                for &(name, z_val, sid, pan_x, show_info, show_ruler) in cosmos_shots {
                    ren.interactive.selected_id = None;
                    ren.interactive.focus_mix = 0.0;
                    ren.interactive.cosmos_hud_ready = false;
                    ren.set_test_camera(0.5, 0.5, pan_x);
                    ren.set_cosmos_options(show_info, show_ruler, None);
                    ren.set_test_cosmos_zoom(z_val);
                    if let Some(id) = sid {
                        ren.interactive.selected_id = Some(id);
                        ren.interactive.focus_uv = (0.50, 0.50);
                        ren.interactive.focus_mix = 1.0;
                        ren.interactive.overlay_dirty = true;
                    } else {
                        ren.interactive.overlay_dirty = false;
                        ren.interactive.cosmos_hud_dirty = true;
                    }
                    for _ in 0..8 {
                        ren.step_and_render(&dev, &rt, vw, vh, 1.0 / 24.0, cfg).unwrap();
                    }
                    let mut out = vec![0u8; (vw * vh * 4) as usize];
                    unsafe {
                        let s_res: ID3D11Resource = rt.cast().unwrap();
                        let d_res: ID3D11Resource = st_tex.cast().unwrap();
                        ctx.CopyResource(&d_res, &s_res);
                        ctx.Flush();
                        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                        ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                        for y in 0..(vh as usize) {
                            std::ptr::copy_nonoverlapping(
                                (m.pData as *const u8).add(y * m.RowPitch as usize),
                                out.as_mut_ptr().add(y * (vw as usize) * 4),
                                (vw as usize) * 4,
                            );
                        }
                        ctx.Unmap(&d_res, 0);
                    }
                    write_bgra_bmp(&dir.join(format!("{}.bmp", name)), &out, vw, vh);
                }
            }
        }

        if let Ok(dir_str) = std::env::var("AUTUMN_NEW_THEMES_CAPTURE_DIR") {
            let dir = std::path::PathBuf::from(dir_str);
            let _ = std::fs::create_dir_all(&dir);
            let captures: &[(&str, LiveWallpaperTheme, Option<(f32, f32)>)] = &[
                ("01_paper_lighthouse", LiveWallpaperTheme::PaperTheaterLighthouse, None),
                ("02_periodic_osmium", LiveWallpaperTheme::InteractivePeriodicTable, Some((os_u, os_v))),
                ("03_velvet_fluid", LiveWallpaperTheme::VelvetFluidInk, None),
                ("04_origami_facets", LiveWallpaperTheme::OrigamiFacetMesh, None),
                ("05_topographic_map", LiveWallpaperTheme::TopographicElevation, None),
                ("06_chiseled_relief", LiveWallpaperTheme::ChiseledBasRelief, None),
                ("07_kyoto_shadowbox", LiveWallpaperTheme::KyotoLanternShadowbox, None),
                ("08_abyssal_jellyfish", LiveWallpaperTheme::AbyssalJellyfishRays, None),
                ("09_cosmic_nebula", LiveWallpaperTheme::CosmicNebulaStarfield, None),
                ("10_bokeh_overlook", LiveWallpaperTheme::BokehCityOverlook, None),
                ("11_constellation_atlas", LiveWallpaperTheme::ConstellationStarAtlas, None),
                ("12_skeleton_horology", LiveWallpaperTheme::SkeletonHorologyCalibre, None),
                ("13_sunset_sea_train", LiveWallpaperTheme::SunsetSeaTrain, None),
                ("14_storybook_treehouse", LiveWallpaperTheme::StorybookTreehouse, None),
                ("15_pixel_neon_alley", LiveWallpaperTheme::PixelNeonAlley, None),
                ("16_forged_carbon", LiveWallpaperTheme::ForgedCarbonTitanium, None),
                ("17_noir_searchlight", LiveWallpaperTheme::NoirRooftopSearchlight, None),
                ("18_cathedral_rose", LiveWallpaperTheme::CathedralRoseWindow, None),
                ("19_floating_islands", LiveWallpaperTheme::FloatingSkyIslands, None),
                ("20_matte_clay_lava", LiveWallpaperTheme::MatteClayLavaLamp, None),
                ("21_campfire_woods", LiveWallpaperTheme::CampfireWoodsMist, None),
                ("22_midnight_konbini", LiveWallpaperTheme::MidnightKonbiniWindow, None),
                ("23_submarine_porthole", LiveWallpaperTheme::SubmarinePortholeTrench, None),
                ("24_cyber_visor", LiveWallpaperTheme::CyberHelmetVisor, None),
                ("25_solar_orrery", LiveWallpaperTheme::InteractiveSolarOrrery, None),
                ("26_isometric_desk", LiveWallpaperTheme::IsometricCozyDesk, None),
                ("27_night_earth", LiveWallpaperTheme::LiveNightEarthGlobe, None),
            ];
            for &(name, th, clk) in captures {
                let bgra = render_clicked(th, clk, 960, 540);
                write_bgra_bmp(&dir.join(format!("{}.bmp", name)), &bgra, 960, 540);
            }
        }
    }

    #[test]
    fn bake_wp_thumbs_atlas_when_requested() {
        let Ok(out_dir_str) = std::env::var("AUTUMN_BAKE_WP_THUMBS_DIR") else {
            return;
        };
        let out_dir = std::path::PathBuf::from(out_dir_str);
        let _ = std::fs::create_dir_all(&out_dir);

        let mut dev_opt: Option<ID3D11Device> = None;
        let mut ctx_opt: Option<ID3D11DeviceContext> = None;
        let hw_ok = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev_opt),
                None,
                Some(&mut ctx_opt),
            )
            .is_ok()
        };
        if !hw_ok {
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut dev_opt),
                    None,
                    Some(&mut ctx_opt),
                )
                .expect("WARP D3D11 device");
            }
        }
        let dev = dev_opt.unwrap();
        let ctx = ctx_opt.unwrap();

        let (tw, th) = (256u32, 160u32);
        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: tw,
            Height: th,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut rt_opt = None;
        unsafe { dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_opt)).unwrap(); }
        let rt = rt_opt.unwrap();
        let st_desc = D3D11_TEXTURE2D_DESC {
            Width: tw,
            Height: th,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut st_opt = None;
        unsafe { dev.CreateTexture2D(&st_desc, None, Some(&mut st_opt)).unwrap(); }
        let st_tex = st_opt.unwrap();

        let mut ren = LiveShaderRenderer::new(&dev).unwrap();
        for &theme in LiveWallpaperTheme::ALL_THEMES.iter() {
            let (is_plus, slot) = theme.thumb_atlas_slot().expect("shader slot");
            ren.ensure_theme_res(&dev, theme, 0, false).unwrap();
            let cfg = LiveShaderStepConfig {
                theme,
                variant: 0,
                speed_pct: 100,
                mouse_react: false,
                audio_react: false,
                audio_bands: [0.22, 0.30, 0.25, 0.18],
            };
            if theme == LiveWallpaperTheme::ObservableUniverse3D {
                // Clean pure cinematic Earth globe without tiny HUD text in small gallery thumbnail!
                ren.set_cosmos_options(false, false, None);
                ren.set_test_camera(0.5, 0.5, -1.25);
                ren.set_test_cosmos_zoom(0.0);
            }
            for _ in 0..12 {
                ren.step_and_render(&dev, &rt, tw, th, 1.0 / 30.0, cfg).unwrap();
            }
            let mut out = vec![0u8; (tw * th * 4) as usize];
            unsafe {
                let s_res: ID3D11Resource = rt.cast().unwrap();
                let d_res: ID3D11Resource = st_tex.cast().unwrap();
                ctx.CopyResource(&d_res, &s_res);
                ctx.Flush();
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                for y in 0..(th as usize) {
                    std::ptr::copy_nonoverlapping(
                        (m.pData as *const u8).add(y * m.RowPitch as usize),
                        out.as_mut_ptr().add(y * (tw as usize) * 4),
                        (tw as usize) * 4,
                    );
                }
                ctx.Unmap(&d_res, 0);
            }
            let prefix = if is_plus { "plus" } else { "free" };
            write_bgra_bmp(&out_dir.join(format!("{}_{:02}_{}.bmp", prefix, slot, theme.as_str())), &out, tw, th);
        }

        // Also render 1280x720 Dossier Modal checks for The Moon (Luna) & Saturn to confirm real NASA imagery!
        let (vw, vh) = (1280u32, 720u32);
        let rt2_desc = D3D11_TEXTURE2D_DESC {
            Width: vw, Height: vh, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0, MiscFlags: 0,
        };
        let mut rt2_opt = None;
        unsafe { dev.CreateTexture2D(&rt2_desc, None, Some(&mut rt2_opt)).unwrap(); }
        let rt2 = rt2_opt.unwrap();
        let st2_desc = D3D11_TEXTURE2D_DESC {
            Width: vw, Height: vh, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        let mut st2_opt = None;
        unsafe { dev.CreateTexture2D(&st2_desc, None, Some(&mut st2_opt)).unwrap(); }
        let st2 = st2_opt.unwrap();

        ren.ensure_theme_res(&dev, LiveWallpaperTheme::ObservableUniverse3D, 0, true).unwrap();
        let ccfg = LiveShaderStepConfig {
            theme: LiveWallpaperTheme::ObservableUniverse3D,
            variant: 0,
            speed_pct: 100,
            mouse_react: false,
            audio_react: false,
            audio_bands: [0.0; 4],
        };
        for &(name, z_val, sid) in &[
            ("verify_dossier_moon", 1.68f32, 4u32),
            ("verify_dossier_saturn", 5.42f32, 13u32),
        ] {
            ren.interactive.selected_id = Some(sid);
            ren.interactive.focus_uv = (0.50, 0.50);
            ren.interactive.focus_mix = 1.0;
            ren.interactive.overlay_dirty = true;
            ren.interactive.cosmos_hud_ready = false;
            ren.set_cosmos_options(true, true, None);
            ren.set_test_camera(0.5, 0.5, 0.0);
            ren.set_test_cosmos_zoom(z_val);
            for _ in 0..4 {
                ren.step_and_render(&dev, &rt2, vw, vh, 1.0 / 24.0, ccfg).unwrap();
            }
            let mut out = vec![0u8; (vw * vh * 4) as usize];
            unsafe {
                let s_res: ID3D11Resource = rt2.cast().unwrap();
                let d_res: ID3D11Resource = st2.cast().unwrap();
                ctx.CopyResource(&d_res, &s_res);
                ctx.Flush();
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                for y in 0..(vh as usize) {
                    std::ptr::copy_nonoverlapping(
                        (m.pData as *const u8).add(y * m.RowPitch as usize),
                        out.as_mut_ptr().add(y * (vw as usize) * 4),
                        (vw as usize) * 4,
                    );
                }
                ctx.Unmap(&d_res, 0);
            }
            write_bgra_bmp(&out_dir.join(format!("{}.bmp", name)), &out, vw, vh);
        }

        // Also render 1280x720 checks for upgraded NASA Blue/Black Marble 3D Geo-Earth Globe!
        for &(name, var, pan_x) in &[
            ("verify_geo_earth_nasa", 0u8, -0.35f32),
            ("verify_geo_earth_pacific", 0u8, 3.10f32),
            ("verify_geo_earth_aurora", 1u8, -0.35f32),
        ] {
            ren.ensure_theme_res(&dev, LiveWallpaperTheme::LiveNightEarthGlobe, var, true).unwrap();
            ren.interactive.selected_id = None;
            ren.interactive.focus_mix = 0.0;
            ren.set_test_camera(0.5, 0.5, pan_x);
            let gcfg = LiveShaderStepConfig {
                theme: LiveWallpaperTheme::LiveNightEarthGlobe,
                variant: var,
                speed_pct: 100,
                mouse_react: false,
                audio_react: false,
                audio_bands: [0.0; 4],
            };
            for _ in 0..4 {
                ren.step_and_render(&dev, &rt2, vw, vh, 1.0 / 24.0, gcfg).unwrap();
            }
            let mut out = vec![0u8; (vw * vh * 4) as usize];
            unsafe {
                let s_res: ID3D11Resource = rt2.cast().unwrap();
                let d_res: ID3D11Resource = st2.cast().unwrap();
                ctx.CopyResource(&d_res, &s_res);
                ctx.Flush();
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                for y in 0..(vh as usize) {
                    std::ptr::copy_nonoverlapping(
                        (m.pData as *const u8).add(y * m.RowPitch as usize),
                        out.as_mut_ptr().add(y * (vw as usize) * 4),
                        (vw as usize) * 4,
                    );
                }
                ctx.Unmap(&d_res, 0);
            }
            write_bgra_bmp(&out_dir.join(format!("{}.bmp", name)), &out, vw, vh);
        }
    }

    fn write_bgra_bmp(path: &std::path::Path, bgra: &[u8], w: u32, h: u32) {
        let img_size = w * h * 4;
        let file_size = 54 + img_size;
        let mut out = Vec::with_capacity(file_size as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&file_size.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(-(h as i32)).to_le_bytes()); // top-down
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&img_size.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(bgra);
        let _ = std::fs::write(path, out);
    }

    #[test]
    fn mouse_react_preserves_sharpness_and_zero_cursor_glow() {
        let mut dev_opt: Option<ID3D11Device> = None;
        let mut ctx_opt: Option<ID3D11DeviceContext> = None;
        let ok = unsafe {
            D3D11CreateDevice(
                None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                Some(&mut dev_opt), None, Some(&mut ctx_opt),
            ).is_ok()
        };
        if !ok {
            unsafe {
                D3D11CreateDevice(
                    None, D3D_DRIVER_TYPE_WARP, HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                    Some(&mut dev_opt), None, Some(&mut ctx_opt),
                ).expect("WARP device");
            }
        }
        let dev = dev_opt.unwrap();
        let ctx = ctx_opt.unwrap();
        let (w, h) = (960u32, 540u32);
        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: w, Height: h, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0, MiscFlags: 0,
        };
        let mut rt_opt = None;
        unsafe { dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_opt)).unwrap(); }
        let rt = rt_opt.unwrap();
        let st_desc = D3D11_TEXTURE2D_DESC {
            Width: w, Height: h, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        let mut st_opt = None;
        unsafe { dev.CreateTexture2D(&st_desc, None, Some(&mut st_opt)).unwrap(); }
        let st_tex = st_opt.unwrap();

        let render = |theme: LiveWallpaperTheme, mouse_react: bool, cursor: (f32, f32)| -> Vec<u8> {
            let mut ren = LiveShaderRenderer::new(&dev).unwrap();
            ren.ensure_theme_res(&dev, theme, 0, true).unwrap();
            let cfg = LiveShaderStepConfig {
                theme, variant: 0, speed_pct: 100, mouse_react,
                audio_react: false, audio_bands: [0.0; 4],
            };
            for _ in 0..8 {
                if mouse_react {
                    ren.inject_synthetic_stroke(
                        (cursor.0 - 0.06).clamp(0.05, 0.95),
                        (cursor.1 - 0.04).clamp(0.05, 0.95),
                        cursor.0,
                        cursor.1,
                    );
                }
                ren.step_and_render(&dev, &rt, w, h, 1.0 / 30.0, cfg).unwrap();
            }
            let mut out = vec![0u8; (w * h * 4) as usize];
            unsafe {
                let s_res: ID3D11Resource = rt.cast().unwrap();
                let d_res: ID3D11Resource = st_tex.cast().unwrap();
                ctx.CopyResource(&d_res, &s_res);
                ctx.Flush();
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&d_res, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                for y in 0..(h as usize) {
                    std::ptr::copy_nonoverlapping(
                        (m.pData as *const u8).add(y * m.RowPitch as usize),
                        out.as_mut_ptr().add(y * (w as usize) * 4),
                        (w as usize) * 4,
                    );
                }
                ctx.Unmap(&d_res, 0);
            }
            out
        };

        let edge_sharpness = |buf: &[u8]| -> f64 {
            let mut acc = 0.0f64;
            let stride = (w as usize) * 4;
            for y in 16..(h as usize - 16) {
                for x in 16..(w as usize - 16) {
                    let i = y * stride + x * 4;
                    let c = buf[i] as f64 * 0.114 + buf[i + 1] as f64 * 0.587 + buf[i + 2] as f64 * 0.299;
                    let r = buf[i + 4] as f64 * 0.114 + buf[i + 5] as f64 * 0.587 + buf[i + 6] as f64 * 0.299;
                    let d = buf[i + stride] as f64 * 0.114 + buf[i + stride + 1] as f64 * 0.587 + buf[i + stride + 2] as f64 * 0.299;
                    acc += (c - r).abs() + (c - d).abs();
                }
            }
            acc / (((w - 32) * (h - 32)) as f64)
        };

        let patch_luma = |buf: &[u8], cu: f32, cv: f32| -> f64 {
            let cx = (cu * w as f32) as isize;
            let cy = (cv * h as f32) as isize;
            let mut sum = 0.0f64;
            let mut n = 0.0f64;
            let stride = (w as usize) * 4;
            for dy in -18..=18 {
                for dx in -18..=18 {
                    let x = (cx + dx).clamp(0, w as isize - 1) as usize;
                    let y = (cy + dy).clamp(0, h as isize - 1) as usize;
                    let i = y * stride + x * 4;
                    sum += buf[i] as f64 * 0.114 + buf[i + 1] as f64 * 0.587 + buf[i + 2] as f64 * 0.299;
                    n += 1.0;
                }
            }
            sum / n.max(1.0)
        };

        let themes: &[(LiveWallpaperTheme, (f32, f32))] = &[
            (LiveWallpaperTheme::GhibliWindmillCoast, (0.82, 0.26)),
            (LiveWallpaperTheme::AnimeGirlLofiRainRoom, (0.82, 0.26)),
            (LiveWallpaperTheme::AnimeGirlStarlitRooftop, (0.82, 0.26)),
            (LiveWallpaperTheme::AnimeGirlShrineLanterns, (0.82, 0.26)),
            (LiveWallpaperTheme::AnimeBoyCrimsonRonin, (0.82, 0.26)),
            (LiveWallpaperTheme::DeepSkyMilkyWay3D, (0.82, 0.26)),
            (LiveWallpaperTheme::LivingPhotoFxStudio, (0.82, 0.26)),
            (LiveWallpaperTheme::AutumnShrinePond, (0.82, 0.26)),
            (LiveWallpaperTheme::AnimeMoonlitSilhouette, (0.82, 0.26)),
            (LiveWallpaperTheme::MidnightRainyAlley, (0.82, 0.26)),
            (LiveWallpaperTheme::MidnightKonbiniWindow, (0.82, 0.26)),
            (LiveWallpaperTheme::InteractivePeriodicTable, (0.50, 0.04)),
            (LiveWallpaperTheme::TopographicElevation, (0.82, 0.26)),
            (LiveWallpaperTheme::SubmarinePortholeTrench, (0.50, 0.50)),
            (LiveWallpaperTheme::NoirRooftopSearchlight, (0.82, 0.26)),
        ];
        for &(theme, probe) in themes {
            #[cfg(not(feature = "store-plus"))]
            if theme.is_plus_only() {
                continue;
            }
            let off = render(theme, false, (0.5, 0.5));
            let on_a = render(theme, true, probe);
            let on_b = render(theme, true, (0.18, 0.78));
            let s_off = edge_sharpness(&off);
            let s_on = edge_sharpness(&on_a);
            let lum_under_mouse = patch_luma(&on_a, probe.0, probe.1);
            let lum_away = patch_luma(&on_b, probe.0, probe.1);
            assert!(
                s_on >= s_off * 0.94,
                "{:?} sharpness dropped when mouse_react ON: off={:.3}, on={:.3}",
                theme, s_off, s_on
            );
            assert!(
                (lum_under_mouse - lum_away) < 10.0,
                "{:?} showed cursor glow spike at {:?}: under_mouse={:.2} vs away={:.2}",
                theme, probe, lum_under_mouse, lum_away
            );
        }
    }

    #[cfg(feature = "store-plus")]
    #[test]
    fn studio_live_preview_renderer_steps_variants_mouse_and_clicks() {
        let mut preview = StudioLivePreviewRenderer::new().expect("StudioLivePreviewRenderer::new");
        let mut frame_a = Vec::new();
        let mut frame_b = Vec::new();

        preview.update_mouse(0.30, 0.45, true, 1.0 / 30.0);
        let (w, h) = preview
            .render_frame(
                LiveWallpaperTheme::GargantuaBlackHole3D,
                0,
                1.0 / 30.0,
                [0.25, 0.18, 0.14, 0.20],
                &mut frame_a,
            )
            .expect("render Plus GargantuaBlackHole3D v0");
        assert_eq!((w, h), (STUDIO_PREVIEW_W, STUDIO_PREVIEW_H));
        assert_eq!(frame_a.len(), (w * h * 4) as usize);

        let _ = preview.click(LiveWallpaperTheme::GargantuaBlackHole3D, 0.52, 0.50);
        preview.update_mouse(0.68, 0.35, true, 1.0 / 30.0);
        let _ = preview
            .render_frame(
                LiveWallpaperTheme::GargantuaBlackHole3D,
                1,
                1.0 / 30.0,
                [0.45, 0.30, 0.25, 0.35],
                &mut frame_b,
            )
            .expect("render Plus GargantuaBlackHole3D v1");
        assert_ne!(frame_a, frame_b, "Variant + interactive input must visibly update preview frames");

        // Switch into LivingPhotoFxStudio safely with empty photo fallback
        preview.set_custom_photo("");
        let (pw, ph) = preview
            .render_frame(
                LiveWallpaperTheme::LivingPhotoFxStudio,
                0,
                1.0 / 30.0,
                [0.10, 0.08, 0.05, 0.08],
                &mut frame_a,
            )
            .expect("render LivingPhotoFxStudio fallback");
        assert_eq!((pw, ph), (STUDIO_PREVIEW_W, STUDIO_PREVIEW_H));
    }

    #[test]
    fn heavy_stability_stress_test_all_live_interactive_themes() {
        use std::time::Instant;
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_USAGE_STAGING,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

        let mut dev_opt = None;
        let hr = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev_opt),
                None,
                None,
            )
        };
        let dev = hr.ok().and(dev_opt).expect("Hardware D3D11 device required for stability stress test");
        let ctx = unsafe { dev.GetImmediateContext().expect("GetImmediateContext") };

        let mk_rt_and_stage = |w: u32, h: u32| -> (ID3D11Texture2D, ID3D11Texture2D) {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut rt = None;
            unsafe { dev.CreateTexture2D(&desc, None, Some(&mut rt)).expect("Create RT tex") };
            let st_desc = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..desc
            };
            let mut st = None;
            unsafe { dev.CreateTexture2D(&st_desc, None, Some(&mut st)).expect("Create staging tex") };
            (rt.unwrap(), st.unwrap())
        };

        let readback_bgra = |rt: &ID3D11Texture2D, st: &ID3D11Texture2D, w: u32, h: u32| -> Vec<u8> {
            let mut out = vec![0u8; (w * h * 4) as usize];
            unsafe {
                let rt_res: ID3D11Resource = rt.cast().unwrap();
                let st_res: ID3D11Resource = st.cast().unwrap();
                ctx.CopyResource(&st_res, &rt_res);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&st_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).expect("Map staging");
                let row = (w * 4) as usize;
                let pitch = mapped.RowPitch as usize;
                for y in 0..h as usize {
                    let src = std::slice::from_raw_parts(
                        (mapped.pData as *const u8).add(y * pitch),
                        row,
                    );
                    out[y * row..(y + 1) * row].copy_from_slice(src);
                }
                ctx.Unmap(&st_res, 0);
            }
            out
        };

        let validate_frame = |label: &str, bgra: &[u8]| {
            assert!(!bgra.is_empty(), "{}: empty buffer", label);
            let mut max_rgb = 0u8;
            let mut min_rgb = 255u8;
            let mut bad_alpha = 0usize;
            for px in bgra.chunks_exact(4) {
                max_rgb = max_rgb.max(px[0]).max(px[1]).max(px[2]);
                min_rgb = min_rgb.min(px[0]).min(px[1]).min(px[2]);
                if px[3] != 255 {
                    bad_alpha += 1;
                }
            }
            assert!(
                max_rgb >= 8,
                "{}: rendered frame is solid black (max_rgb={})",
                label, max_rgb
            );
            assert!(
                max_rgb > min_rgb,
                "{}: rendered frame collapsed to a single flat color ({})",
                label, max_rgb
            );
            assert_eq!(
                bad_alpha, 0,
                "{}: {} pixels had non-opaque alpha != 255",
                label, bad_alpha
            );
        };

        let mut sr = LiveShaderRenderer::new(&dev).expect("LiveShaderRenderer::new");
        let (w, h) = (320u32, 180u32);
        let (rt, st) = mk_rt_and_stage(w, h);
        let mut timings: Vec<(LiveWallpaperTheme, f64, f64)> = Vec::new();

        // PHASE A: Exhaustive ALL themes — compile, variant 0 + 1, NaN/Inf torture, synthetic strokes, clicks, pixel check
        for &theme in &LiveWallpaperTheme::ALL_THEMES {
            #[cfg(not(feature = "store-plus"))]
            if theme.is_plus_only() {
                continue;
            }
            let t_init = Instant::now();
            sr.ensure_theme_res(&dev, theme, 0, false)
                .unwrap_or_else(|e| panic!("ensure_theme_res {:?} failed: {}", theme, e));
            let init_ms = t_init.elapsed().as_secs_f64() * 1000.0;

            // Inject hostile NaN / Inf / out-of-bounds inputs to verify zero poisoning
            sr.push_ripple(f32::NAN, f32::INFINITY, f32::NAN);
            sr.inject_synthetic_stroke(f32::NAN, -5.0, 2.0, f32::INFINITY);
            let _ = sr.inject_interactive_click(theme, f32::NAN, 0.5, f32::NAN);
            let _ = sr.inject_interactive_click(theme, -0.5, 1.5, 0.0);

            // Clean interactive strokes + clicks across corners & center
            sr.inject_synthetic_stroke(0.18, 0.25, 0.72, 0.64);
            let _ = sr.inject_interactive_click(theme, 0.50, 0.50, 16.0 / 9.0);
            let _ = sr.inject_interactive_click(theme, 0.02, 0.98, 16.0 / 9.0);

            // Step variant 0 with hostile dt & audio, then normal frames + timing
            let hostile_cfg = LiveShaderStepConfig {
                theme,
                variant: 0,
                speed_pct: 200,
                mouse_react: true,
                audio_react: true,
                audio_bands: [f32::NAN, f32::INFINITY, -3.0, 1.0],
            };
            sr.step_and_render(&dev, &rt, w, h, f32::NAN, hostile_cfg)
                .unwrap_or_else(|e| panic!("hostile step {:?} failed: {}", theme, e));

            let normal_cfg_v0 = LiveShaderStepConfig {
                theme,
                variant: 0,
                speed_pct: 100,
                mouse_react: true,
                audio_react: true,
                audio_bands: [0.65, 0.48, 0.35, 0.55],
            };
            let t_draw = Instant::now();
            for f in 0..4 {
                sr.inject_synthetic_stroke(0.2 + 0.12 * f as f32, 0.35, 0.32 + 0.12 * f as f32, 0.55);
                sr.step_and_render(&dev, &rt, w, h, 1.0 / 60.0, normal_cfg_v0)
                    .unwrap_or_else(|e| panic!("v0 step {:?} f={} failed: {}", theme, f, e));
            }
            let bgra_v0 = readback_bgra(&rt, &st, w, h);
            let draw_ms = t_draw.elapsed().as_secs_f64() * 1000.0 / 4.0;
            validate_frame(&format!("{:?} v0", theme), &bgra_v0);

            // Step variant 1 + verify frame health
            let normal_cfg_v1 = LiveShaderStepConfig {
                theme,
                variant: 1,
                speed_pct: 125,
                mouse_react: true,
                audio_react: true,
                audio_bands: [0.35, 0.72, 0.60, 0.45],
            };
            for _ in 0..2 {
                sr.step_and_render(&dev, &rt, w, h, 1.0 / 30.0, normal_cfg_v1)
                    .unwrap_or_else(|e| panic!("v1 step {:?} failed: {}", theme, e));
            }
            let bgra_v1 = readback_bgra(&rt, &st, w, h);
            validate_frame(&format!("{:?} v1", theme), &bgra_v1);

            timings.push((theme, init_ms, draw_ms));
        }

        // PHASE B: Deep Interactive Torture across all interactive overlay / 3D data worlds
        // 1. Observable Universe 3D: sweep all 20 orders of magnitude, HUD toggles, ruler & dossier clicks
        sr.ensure_theme_res(&dev, LiveWallpaperTheme::ObservableUniverse3D, 0, false).unwrap();
        let cosmos_cfg = LiveShaderStepConfig {
            theme: LiveWallpaperTheme::ObservableUniverse3D,
            variant: 0,
            speed_pct: 100,
            mouse_react: true,
            audio_react: false,
            audio_bands: [0.0; 4],
        };
        for zi in 0..=20 {
            let z = zi as f32;
            sr.set_test_cosmos_zoom(z);
            sr.set_cosmos_options(zi % 2 == 0, zi % 3 != 0, None);
            sr.step_and_render(&dev, &rt, w, h, 1.0 / 60.0, cosmos_cfg).unwrap();
            let _ = sr.inject_interactive_click(LiveWallpaperTheme::ObservableUniverse3D, 0.50, 0.50, 16.0 / 9.0);
            sr.step_and_render(&dev, &rt, w, h, 1.0 / 60.0, cosmos_cfg).unwrap();
            // Dismiss dossier if opened
            let _ = sr.inject_interactive_click(LiveWallpaperTheme::ObservableUniverse3D, 0.10, 0.10, 16.0 / 9.0);
        }
        // Test right-edge ruler click + [+], [-], [▶/⏸] buttons
        sr.set_cosmos_options(true, true, None);
        for &(cu, cv) in &[(0.96, 0.35), (0.966, 0.800), (0.966, 0.836), (0.966, 0.872)] {
            let _ = sr.inject_interactive_click(LiveWallpaperTheme::ObservableUniverse3D, cu, cv, 16.0 / 9.0);
            sr.step_and_render(&dev, &rt, w, h, 1.0 / 60.0, cosmos_cfg).unwrap();
        }
        validate_frame("ObservableUniverse3D post-torture", &readback_bgra(&rt, &st, w, h));

        // 2. LiveNightEarthGlobe, InteractivePeriodicTable, InteractiveSolarOrrery, ConstellationStarAtlas, MarsExplorer3D, IsometricCozyDesk
        for &itheme in &[
            LiveWallpaperTheme::LiveNightEarthGlobe,
            LiveWallpaperTheme::InteractivePeriodicTable,
            LiveWallpaperTheme::InteractiveSolarOrrery,
            LiveWallpaperTheme::ConstellationStarAtlas,
            LiveWallpaperTheme::MarsExplorer3D,
            LiveWallpaperTheme::IsometricCozyDesk,
        ] {
            #[cfg(not(feature = "store-plus"))]
            if itheme.is_plus_only() {
                continue;
            }
            sr.ensure_theme_res(&dev, itheme, 0, false).unwrap();
            let icfg = LiveShaderStepConfig {
                theme: itheme,
                variant: 0,
                speed_pct: 100,
                mouse_react: true,
                audio_react: true,
                audio_bands: [0.4; 4],
            };
            // Sweep orbit camera + grid of interactive clicks to trigger overlays & dismiss cleanly
            for step in 0..8 {
                let u = 0.15 + (step as f32) * 0.10;
                let v = 0.25 + ((step % 3) as f32) * 0.22;
                sr.set_test_camera(u, v, (step as f32) * 0.8);
                let _ = sr.inject_interactive_click(itheme, u, v, 16.0 / 9.0);
                sr.step_and_render(&dev, &rt, w, h, 1.0 / 60.0, icfg).unwrap();
            }
            validate_frame(&format!("{:?} post-interactive", itheme), &readback_bgra(&rt, &st, w, h));
        }

        // PHASE C: Rapid theme-switching torture + extreme aspect ratios + zero-dim error safety
        let rapid_seq = [
            LiveWallpaperTheme::AnimeMoonlitSilhouette,
            LiveWallpaperTheme::VelvetFluidInk,
            LiveWallpaperTheme::ObservableUniverse3D,
            LiveWallpaperTheme::PaperTheaterLighthouse,
            LiveWallpaperTheme::LivingTidepool,
            LiveWallpaperTheme::MidnightKonbiniWindow,
            LiveWallpaperTheme::LiveNightEarthGlobe,
            LiveWallpaperTheme::GargantuaBlackHole3D,
            LiveWallpaperTheme::SunsetSeaTrain,
            LiveWallpaperTheme::MatteClayLavaLamp,
            LiveWallpaperTheme::FerrofluidMonolith,
            LiveWallpaperTheme::InteractivePeriodicTable,
        ];
        for (i, &th) in rapid_seq.iter().enumerate() {
            #[cfg(not(feature = "store-plus"))]
            if th.is_plus_only() {
                continue;
            }
            let rcfg = LiveShaderStepConfig {
                theme: th,
                variant: (i & 1) as u8,
                speed_pct: 100,
                mouse_react: true,
                audio_react: true,
                audio_bands: [0.3, 0.2, 0.1, 0.2],
            };
            sr.step_and_render(&dev, &rt, w, h, 1.0 / 60.0, rcfg).unwrap();
        }

        // Zero-dimension guards must return Err safely (never crash or poison state)
        let ok_cfg = LiveShaderStepConfig {
            theme: LiveWallpaperTheme::AnimeMoonlitSilhouette,
            variant: 0,
            speed_pct: 100,
            mouse_react: true,
            audio_react: false,
            audio_bands: [0.0; 4],
        };
        assert!(sr.step_and_render(&dev, &rt, 0, 180, 1.0 / 60.0, ok_cfg).is_err());
        assert!(sr.step_and_render(&dev, &rt, 320, 0, 1.0 / 60.0, ok_cfg).is_err());
        assert!(sr.render_display_only(&dev, &rt, 0, 0).is_err());

        // Extreme aspect ratios: Ultrawide 1024x320, Portrait 360x640, Tiny 64x64
        for &(ew, eh, tag) in &[(1024u32, 320u32, "ultrawide"), (360, 640, "portrait"), (64, 64, "tiny")] {
            let (ert, est) = mk_rt_and_stage(ew, eh);
            for &th in &[
                LiveWallpaperTheme::AnimeMoonlitSilhouette,
                LiveWallpaperTheme::LiveNightEarthGlobe,
                LiveWallpaperTheme::ObservableUniverse3D,
                LiveWallpaperTheme::PaperTheaterLighthouse,
            ] {
                let ecfg = LiveShaderStepConfig { theme: th, ..ok_cfg };
                sr.step_and_render(&dev, &ert, ew, eh, 1.0 / 60.0, ecfg)
                    .unwrap_or_else(|e| panic!("{} {:?} failed: {}", tag, th, e));
                validate_frame(&format!("{} {:?}", tag, th), &readback_bgra(&ert, &est, ew, eh));
            }
        }

        // Verify D3D11 device stayed 100% healthy throughout the entire heavy torture suite
        assert!(
            unsafe { dev.GetDeviceRemovedReason().is_ok() },
            "D3D11 device must never TDR / disconnect during heavy live theme stress test"
        );

        // Print sorted GPU timing profile (visible with --nocapture)
        timings.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        eprintln!(
            "STRESS_OK: {} themes verified (top 10 GPU frame times at {}x{}):",
            timings.len(),
            w,
            h
        );
        for (th, init_ms, draw_ms) in timings.iter().take(10) {
            eprintln!(
                "  {:<28} tier={:<8} init={:6.1}ms  draw={:5.2}ms",
                format!("{:?}", th),
                th.weight_tier().card_badge(),
                init_ms,
                draw_ms
            );
        }
    }

    #[cfg(feature = "store-plus")]
    #[test]
    fn flagship_v230_plus_3d_worlds_compile_render_and_verify() {
        let worlds = [
            LiveWallpaperTheme::CyberpunkRainPenthouse3D,
            LiveWallpaperTheme::DeepOceanCoralReef3D,
            LiveWallpaperTheme::ChronoAstrolabeVault3D,
        ];
        let dump_dir = std::env::var("AUTUMN_V230_WORLD_DUMP_DIR").ok().map(std::path::PathBuf::from);
        if let Some(ref d) = dump_dir {
            let _ = std::fs::create_dir_all(d);
        }

        for &theme in &worlds {
            assert!(theme.is_plus_only(), "{:?} must be Plus-exclusive", theme);
            for variant in [0u8, 1u8] {
                let (rw, rh) = if dump_dir.is_some() { (1280u32, 720u32) } else { (320u32, 180u32) };
                let bgra = render_offscreen_theme_bgra(theme, variant, rw, rh, 18)
                    .unwrap_or_else(|e| panic!("Flagship {:?} v{} failed GPU compile/render: {}", theme, variant, e));
                assert_eq!(bgra.len(), (rw * rh * 4) as usize);

                let mut min_l = 255u8;
                let mut max_l = 0u8;
                let mut max_chroma = 0u8;
                for px in bgra.chunks_exact(4).step_by(5) {
                    let b = px[0];
                    let g = px[1];
                    let r = px[2];
                    let l = ((r as u32 * 54 + g as u32 * 183 + b as u32 * 19) >> 8) as u8;
                    min_l = min_l.min(l);
                    max_l = max_l.max(l);
                    let chroma = r.max(g).max(b).saturating_sub(r.min(g).min(b));
                    max_chroma = max_chroma.max(chroma);
                }
                assert!(
                    max_l.saturating_sub(min_l) >= 40,
                    "Flagship {:?} v{} lacks lighting contrast (min_l={}, max_l={})",
                    theme,
                    variant,
                    min_l,
                    max_l
                );
                assert!(
                    max_chroma >= 35,
                    "Flagship {:?} v{} lacks color richness (max_chroma={})",
                    theme,
                    variant,
                    max_chroma
                );

                if let Some(ref d) = dump_dir {
                    let path = d.join(format!("{}_v{}.bmp", theme.as_str(), variant));
                    write_bgra_bmp(&path, &bgra, rw, rh);
                    if variant == 0 {
                        let thumb = render_offscreen_theme_bgra(theme, 0, 256, 160, 18)
                            .unwrap_or_else(|e| panic!("Thumb {:?}: {}", theme, e));
                        let tpath = d.join(format!("thumb_{}.bmp", theme.as_str()));
                        write_bgra_bmp(&tpath, &thumb, 256, 160);
                    }
                }
            }
        }
    }
}
