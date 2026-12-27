//! Optional 1-Click Local Neural 3D Depth (`Depth Anything V2 Small` quantized ONNX).
//!
//! Zero bloat to the base installer and zero external Rust crates:
//! - Uses Windows 11's built-in `C:\Windows\System32\onnxruntime.dll` (ONNX Runtime C API v17/v14)
//!   via dynamic FFI (`LoadLibraryW` + `OrtGetApiBase`).
//! - Downloads `model_quantized.onnx` (26.0 MB) on demand into `%APPDATA%\AutumnDeck\ai_depth\`
//!   using AutumnDeck's existing WinHTTP HTTPS client.
//! - Caches per-photo depth maps on disk (`< 1 ms` instant load on reboot or repeat selection)
//!   and runs uncached inference on a dedicated background worker so the Studio UI never freezes.

use std::ffi::{c_char, c_void, CStr};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::core::{s, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config::{app_data_dir, to_wide};

pub const AI_DEPTH_MODEL_URL: &str =
    "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/main/onnx/model_quantized.onnx";
pub const AI_DEPTH_MODEL_FILENAME: &str = "depth_anything_v2_small_q8.onnx";
pub const AI_DEPTH_MIN_MODEL_BYTES: u64 = 18_000_000;

/// Exact 16:9 multiple of Depth Anything V2 ViT patch size (14): 28*14 x 16*14 = 392x224.
/// Runs in ~175 ms on CPU via Windows 11's built-in onnxruntime.dll!
pub const AI_DEPTH_INFER_W: u32 = 392;
pub const AI_DEPTH_INFER_H: u32 = 224;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiDepthStatus {
    /// OS lacks `onnxruntime.dll` (e.g., Windows 10 without manual DLL).
    Unavailable,
    /// Runtime available; model not yet downloaded (26 MB on demand).
    NotInstalled,
    /// Currently downloading model (0..=100%).
    Downloading(u8),
    /// Model downloaded & ready for instant local neural depth inference.
    Ready,
    /// Download or verification failed (user can click again to retry).
    Failed(String),
}

#[derive(Clone)]
pub struct CompletedNeuralDepth {
    pub content_hash: u64,
    pub depth_luma: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

static RUNTIME_AVAILABLE: OnceLock<bool> = OnceLock::new();
static MODEL_INSTALLED: AtomicBool = AtomicBool::new(false);
static MODEL_INSTALLED_INIT: AtomicBool = AtomicBool::new(false);
static DOWNLOAD_ACTIVE: AtomicBool = AtomicBool::new(false);
static INFER_GENERATION: AtomicU64 = AtomicU64::new(0);
static ACTIVE_INFER_HASH: AtomicU64 = AtomicU64::new(0);
static LAST_ENGINE_USE_SECS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Releases the cached ONNX Runtime inference session after `max_idle_secs` of inactivity
/// so low-RAM PCs reclaim ~150 MB automatically without affecting disk-cached depth maps.
/// Non-blocking (`try_lock`): if background inference is currently active, safely skips.
pub fn maybe_unload_idle_session(max_idle_secs: u64) -> bool {
    if ACTIVE_INFER_HASH.load(Ordering::Acquire) != 0 {
        return false;
    }
    let last = LAST_ENGINE_USE_SECS.load(Ordering::Acquire);
    if last == 0 {
        return false;
    }
    let now = now_epoch_secs();
    if now.saturating_sub(last) < max_idle_secs {
        return false;
    }
    if let Ok(mut guard) = engine_lock().try_lock() {
        if guard.is_some() && ACTIVE_INFER_HASH.load(Ordering::Acquire) == 0 {
            *guard = None;
            LAST_ENGINE_USE_SECS.store(0, Ordering::Release);
            crate::diagnostics::record_event("AI_DEPTH", "unloaded_idle_ort_session_reclaimed_ram");
            return true;
        }
    }
    false
}

static STATUS_STATE: OnceLock<Mutex<AiDepthStatus>> = OnceLock::new();
static COMPLETED_DEPTH: OnceLock<Mutex<Option<CompletedNeuralDepth>>> = OnceLock::new();
static ORT_ENGINE: OnceLock<Mutex<Option<OrtDepthEngine>>> = OnceLock::new();

fn status_lock() -> &'static Mutex<AiDepthStatus> {
    STATUS_STATE.get_or_init(|| {
        let initial = if !is_runtime_available() {
            AiDepthStatus::Unavailable
        } else if is_model_installed() {
            AiDepthStatus::Ready
        } else {
            AiDepthStatus::NotInstalled
        };
        Mutex::new(initial)
    })
}

fn completed_lock() -> &'static Mutex<Option<CompletedNeuralDepth>> {
    COMPLETED_DEPTH.get_or_init(|| Mutex::new(None))
}

fn engine_lock() -> &'static Mutex<Option<OrtDepthEngine>> {
    ORT_ENGINE.get_or_init(|| Mutex::new(None))
}

pub fn ai_depth_dir() -> PathBuf {
    app_data_dir().join("ai_depth")
}

/// Writable user-data destination for on-demand model downloads (`%APPDATA%\AutumnDeck\ai_depth\...`
/// or `.\Data\ai_depth\...` in Portable Mode).
pub fn ai_depth_model_path() -> PathBuf {
    ai_depth_dir().join(AI_DEPTH_MODEL_FILENAME)
}

/// Resolves an installed Depth Anything V2 ONNX model in priority order:
/// 1. Bundled offline model beside `AutumnDeck.exe` (`<exe_dir>\Models\depth_anything_v2_small_q8.onnx`),
/// 2. User-downloaded model in `ai_depth_model_path()`,
/// 3. Repo-root `Models\` fallback in local debug/test builds.
pub fn resolve_ai_depth_model_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("Models").join(AI_DEPTH_MODEL_FILENAME);
            if model_file_is_valid(&bundled) {
                return Some(bundled);
            }
        }
    }
    let user_path = ai_depth_model_path();
    if model_file_is_valid(&user_path) {
        return Some(user_path);
    }
    #[cfg(any(debug_assertions, test))]
    {
        let repo_bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("Models")
            .join(AI_DEPTH_MODEL_FILENAME);
        if model_file_is_valid(&repo_bundled) {
            return Some(repo_bundled);
        }
    }
    None
}

fn ai_depth_cache_dir() -> PathBuf {
    ai_depth_dir().join("cache")
}

fn find_onnxruntime_dll_candidates() -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(4);
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("Models").join("onnxruntime.dll"));
        }
    }
    out.push(ai_depth_dir().join("onnxruntime.dll"));
    if let Ok(sys_root) = std::env::var("SystemRoot") {
        out.push(PathBuf::from(sys_root).join("System32").join("onnxruntime.dll"));
    } else {
        out.push(PathBuf::from(r"C:\Windows\System32\onnxruntime.dll"));
    }
    out
}

fn model_file_is_valid(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && m.len() >= AI_DEPTH_MIN_MODEL_BYTES)
        .unwrap_or(false)
}

pub fn is_model_installed() -> bool {
    if !MODEL_INSTALLED_INIT.swap(true, Ordering::AcqRel) {
        let ok = resolve_ai_depth_model_path().is_some();
        MODEL_INSTALLED.store(ok, Ordering::Release);
        return ok;
    }
    MODEL_INSTALLED.load(Ordering::Acquire)
}

fn refresh_model_installed() -> bool {
    let ok = resolve_ai_depth_model_path().is_some();
    MODEL_INSTALLED.store(ok, Ordering::Release);
    MODEL_INSTALLED_INIT.store(true, Ordering::Release);
    ok
}

pub fn is_runtime_available() -> bool {
    *RUNTIME_AVAILABLE.get_or_init(|| probe_ort_runtime().is_ok())
}

pub fn current_status() -> AiDepthStatus {
    if let Ok(st) = status_lock().lock() {
        return st.clone();
    }
    if is_model_installed() {
        AiDepthStatus::Ready
    } else if is_runtime_available() {
        AiDepthStatus::NotInstalled
    } else {
        AiDepthStatus::Unavailable
    }
}

fn set_status(next: AiDepthStatus) {
    if let Ok(mut st) = status_lock().lock() {
        *st = next;
    }
}

fn post_notify(hwnd_raw: usize, msg: u32, wparam: usize) {
    if hwnd_raw != 0 && msg != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut c_void)),
                msg,
                WPARAM(wparam),
                LPARAM(0),
            );
        }
    }
}

/// Starts a background download of `depth_anything_v2_small_q8.onnx` (26 MB) if not already
/// installed or downloading. Posts `notify_msg` on progress (`wparam=0`) and on ready (`wparam=1`).
pub fn start_background_model_download(notify_hwnd: HWND, notify_msg: u32) -> bool {
    let hwnd_raw = notify_hwnd.0 as usize;
    if !is_runtime_available() {
        set_status(AiDepthStatus::Unavailable);
        post_notify(hwnd_raw, notify_msg, 0);
        return false;
    }
    if refresh_model_installed() {
        set_status(AiDepthStatus::Ready);
        post_notify(hwnd_raw, notify_msg, 1);
        return false;
    }
    if DOWNLOAD_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    set_status(AiDepthStatus::Downloading(0));
    post_notify(hwnd_raw, notify_msg, 0);

    std::thread::spawn(move || {
        let dest = ai_depth_model_path();
        let dl_res = crate::updater::winhttp_download_file(AI_DEPTH_MODEL_URL, &dest, 60_000, |pct| {
            set_status(AiDepthStatus::Downloading(pct.min(98)));
            post_notify(hwnd_raw, notify_msg, 0);
        });

        match dl_res {
            Ok(bytes) if bytes >= AI_DEPTH_MIN_MODEL_BYTES && model_file_is_valid(&dest) => {
                set_status(AiDepthStatus::Downloading(99));
                post_notify(hwnd_raw, notify_msg, 0);
                // Pre-warm and validate the ONNX session right here on the background thread
                // so the UI thread never stutters when switching to Neural Depth!
                match warm_engine_with_model(&dest) {
                    Ok(()) => {
                        refresh_model_installed();
                        set_status(AiDepthStatus::Ready);
                        DOWNLOAD_ACTIVE.store(false, Ordering::Release);
                        post_notify(hwnd_raw, notify_msg, 1);
                    }
                    Err(err) => {
                        let _ = fs::remove_file(&dest);
                        refresh_model_installed();
                        set_status(AiDepthStatus::Failed(err));
                        DOWNLOAD_ACTIVE.store(false, Ordering::Release);
                        post_notify(hwnd_raw, notify_msg, 0);
                    }
                }
            }
            Ok(_) => {
                let _ = fs::remove_file(&dest);
                refresh_model_installed();
                set_status(AiDepthStatus::Failed("Incomplete model file".to_string()));
                DOWNLOAD_ACTIVE.store(false, Ordering::Release);
                post_notify(hwnd_raw, notify_msg, 0);
            }
            Err(err) => {
                let _ = fs::remove_file(&dest);
                refresh_model_installed();
                set_status(AiDepthStatus::Failed(err));
                DOWNLOAD_ACTIVE.store(false, Ordering::Release);
                post_notify(hwnd_raw, notify_msg, 0);
            }
        }
    });
    true
}

// ============================================================================
// Content Hashing & Per-Photo Disk Depth Cache (< 1 ms on repeat loads)
// ============================================================================

/// Fast content-based FNV-64 hash over image dimensions + evenly strided BGRA samples.
pub fn compute_photo_content_hash(bgra: &[u8], w: u32, h: u32) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mix = |h_acc: &mut u64, byte: u8| {
        *h_acc ^= byte as u64;
        *h_acc = h_acc.wrapping_mul(0x100000001b3);
    };
    for b in w.to_le_bytes() {
        mix(&mut hash, b);
    }
    for b in h.to_le_bytes() {
        mix(&mut hash, b);
    }
    let total_px = (w as usize).saturating_mul(h as usize);
    if total_px > 0 && bgra.len() >= total_px * 4 {
        let step = (total_px / 2048).max(1);
        let mut p = 0usize;
        while p < total_px {
            let off = p * 4;
            mix(&mut hash, bgra[off]);
            mix(&mut hash, bgra[off + 1]);
            mix(&mut hash, bgra[off + 2]);
            p += step;
        }
    }
    hash
}

fn cache_file_path(content_hash: u64) -> PathBuf {
    ai_depth_cache_dir().join(format!("{:016x}.adep", content_hash))
}

const CACHE_MAGIC: &[u8; 4] = b"ADEP";

/// Loads a previously computed neural depth map from disk in `< 1 ms`.
pub fn load_cached_neural_depth(content_hash: u64) -> Option<(Vec<u8>, u32, u32)> {
    let bytes = fs::read(cache_file_path(content_hash)).ok()?;
    if bytes.len() < 12 || &bytes[0..4] != CACHE_MAGIC {
        return None;
    }
    let w = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let h = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let expected = (w as usize).checked_mul(h as usize)?;
    if w < 16 || h < 16 || w > 1024 || h > 1024 || bytes.len() != 12 + expected {
        return None;
    }
    Some((bytes[12..].to_vec(), w, h))
}

fn save_cached_neural_depth(content_hash: u64, depth: &[u8], w: u32, h: u32) {
    let dir = ai_depth_cache_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut out = Vec::with_capacity(12 + depth.len());
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(depth);
    let target = cache_file_path(content_hash);
    let tmp = target.with_extension("tmp");
    if fs::write(&tmp, &out).is_ok() {
        let _ = fs::remove_file(&target);
        let _ = fs::rename(&tmp, &target);
    }
    prune_depth_cache(&dir, 40);
}

fn prune_depth_cache(dir: &Path, max_files: usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("adep") {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    if entries.len() <= max_files {
        return;
    }
    entries.sort_by_key(|(t, _)| *t);
    let remove_cnt = entries.len() - max_files;
    for (_, p) in entries.into_iter().take(remove_cnt) {
        let _ = fs::remove_file(p);
    }
}

/// Takes any completed background neural depth map ready for live GPU swap.
pub fn take_completed_neural_depth() -> Option<CompletedNeuralDepth> {
    completed_lock().lock().ok()?.take()
}

/// Dispatches non-blocking background neural depth inference for an uncached photo.
/// Uses a generation counter so rapid photo browsing cancels stale jobs cleanly.
/// Downsamples the BGRA image to `392x224` immediately (~1 ms) before spawning so we never
/// clone a full 4K 33 MB buffer onto the worker thread.
pub fn request_async_neural_depth(
    bgra: &[u8],
    w: u32,
    h: u32,
    content_hash: u64,
    notify_hwnd: HWND,
    notify_msg: u32,
) -> bool {
    if !is_runtime_available() || !is_model_installed() || w == 0 || h == 0 {
        return false;
    }
    if ACTIVE_INFER_HASH.load(Ordering::Acquire) == content_hash && content_hash != 0 {
        return true;
    }
    ACTIVE_INFER_HASH.store(content_hash, Ordering::Release);
    let nchw = preprocess_bgra_to_nchw(bgra, w, h, AI_DEPTH_INFER_W, AI_DEPTH_INFER_H);
    let gen = INFER_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let hwnd_raw = notify_hwnd.0 as usize;

    std::thread::spawn(move || {
        if INFER_GENERATION.load(Ordering::Acquire) != gen {
            return;
        }
        let Some(model_path) = resolve_ai_depth_model_path() else {
            let _ = ACTIVE_INFER_HASH.compare_exchange(
                content_hash,
                0,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            return;
        };
        if let Ok((luma, dw, dh)) = infer_nchw_with_shared_engine(&model_path, &nchw, AI_DEPTH_INFER_W, AI_DEPTH_INFER_H) {
            save_cached_neural_depth(content_hash, &luma, dw, dh);
            if INFER_GENERATION.load(Ordering::Acquire) == gen {
                if let Ok(mut slot) = completed_lock().lock() {
                    *slot = Some(CompletedNeuralDepth {
                        content_hash,
                        depth_luma: luma,
                        w: dw,
                        h: dh,
                    });
                }
                post_notify(hwnd_raw, notify_msg, 2);
            }
        }
        let _ = ACTIVE_INFER_HASH.compare_exchange(
            content_hash,
            0,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    });
    true
}

/// Single-flight background pre-warmer for the next upcoming Living Playlist photo so its
/// neural Depth Anything V2 map is already cached on disk BEFORE the transition fires.
#[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
pub fn prewarm_cached_neural_depth_for_file(path: String, decode_w: u32, decode_h: u32) -> bool {
    if cfg!(test)
        || path.trim().is_empty()
        || !is_runtime_available()
        || !is_model_installed()
        || decode_w < 64
        || decode_h < 64
    {
        return false;
    }
    static PREWARM_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    if PREWARM_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    std::thread::spawn(move || {
        struct PrewarmReset;
        impl Drop for PrewarmReset {
            fn drop(&mut self) {
                PREWARM_IN_FLIGHT.store(false, Ordering::Release);
            }
        }
        let _guard = PrewarmReset;
        let Some(model_path) = resolve_ai_depth_model_path() else {
            return;
        };
        let Some((bgra, w, h)) =
            crate::video_wallpaper::load_static_image_bgra(&path, decode_w, decode_h)
        else {
            return;
        };
        let hash = compute_photo_content_hash(&bgra, w, h);
        if hash == 0 || load_cached_neural_depth(hash).is_some() {
            return;
        }
        let nchw = preprocess_bgra_to_nchw(&bgra, w, h, AI_DEPTH_INFER_W, AI_DEPTH_INFER_H);
        if let Ok((luma, dw, dh)) =
            infer_nchw_with_shared_engine(&model_path, &nchw, AI_DEPTH_INFER_W, AI_DEPTH_INFER_H)
        {
            save_cached_neural_depth(hash, &luma, dw, dh);
        }
    });
    true
}

/// Synchronous inference entrypoint (used by unit tests and visual benchmarks).
#[cfg(test)]
pub fn infer_neural_depth_sync(
    model_path: &Path,
    bgra: &[u8],
    w: u32,
    h: u32,
) -> Result<(Vec<u8>, u32, u32), String> {
    if w == 0 || h == 0 || bgra.len() < (w as usize) * (h as usize) * 4 {
        return Err("Invalid BGRA input buffer".to_string());
    }
    let nchw = preprocess_bgra_to_nchw(bgra, w, h, AI_DEPTH_INFER_W, AI_DEPTH_INFER_H);
    infer_nchw_with_shared_engine(model_path, &nchw, AI_DEPTH_INFER_W, AI_DEPTH_INFER_H)
}

// ============================================================================
// ImageNet NCHW Preprocessing & Disparity Post-Processing
// ============================================================================

/// Resizes BGRA8 to `dst_w x dst_h` (bilinear) and packs into ImageNet-normalized NCHW `f32`:
/// `mean = [0.485, 0.456, 0.406]`, `std = [0.229, 0.224, 0.225]`.
fn preprocess_bgra_to_nchw(bgra: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<f32> {
    let plane = (dst_w as usize) * (dst_h as usize);
    let mut nchw = vec![0.0f32; 3 * plane];
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;

    let inv_std_r = 1.0f32 / (255.0 * 0.229);
    let inv_std_g = 1.0f32 / (255.0 * 0.224);
    let inv_std_b = 1.0f32 / (255.0 * 0.225);
    let mean_r = 0.485 / 0.229;
    let mean_g = 0.456 / 0.224;
    let mean_b = 0.406 / 0.225;

    for y in 0..dh {
        let fy = ((y as f32 + 0.5) * (sh as f32 / dh as f32) - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;
        let wy0 = 1.0 - wy;

        for x in 0..dw {
            let fx = ((x as f32 + 0.5) * (sw as f32 / dw as f32) - 0.5).clamp(0.0, (sw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - x0 as f32;
            let wx0 = 1.0 - wx;

            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;

            let w00 = wx0 * wy0;
            let w10 = wx * wy0;
            let w01 = wx0 * wy;
            let w11 = wx * wy;

            let b = bgra[i00] as f32 * w00
                + bgra[i10] as f32 * w10
                + bgra[i01] as f32 * w01
                + bgra[i11] as f32 * w11;
            let g = bgra[i00 + 1] as f32 * w00
                + bgra[i10 + 1] as f32 * w10
                + bgra[i01 + 1] as f32 * w01
                + bgra[i11 + 1] as f32 * w11;
            let r = bgra[i00 + 2] as f32 * w00
                + bgra[i10 + 2] as f32 * w10
                + bgra[i01 + 2] as f32 * w01
                + bgra[i11 + 2] as f32 * w11;

            let idx = y * dw + x;
            nchw[idx] = r * inv_std_r - mean_r;
            nchw[plane + idx] = g * inv_std_g - mean_g;
            nchw[2 * plane + idx] = b * inv_std_b - mean_b;
        }
    }
    nchw
}

/// Normalizes Depth Anything V2 disparity (`higher = closer`) using robust `[p2..p98]` bounds
/// and a mild `0.72` gamma curve so mid-ground silhouettes keep vivid separation even when
/// ultra-close foreground edges exist.
fn normalize_disparity_to_u8(raw: &[f32]) -> Vec<u8> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut vals: Vec<f32> = raw
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .collect();
    if vals.is_empty() {
        return vec![128u8; raw.len()];
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    let p2 = vals[(n * 2) / 100];
    let p98 = vals[((n * 98) / 100).min(n - 1)];
    let span = (p98 - p2).max(1e-5);

    raw.iter()
        .map(|&v| {
            let t = if v.is_finite() {
                ((v - p2) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (t.powf(0.72) * 255.0).round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

// ============================================================================
// ONNX Runtime C API Dynamic FFI (Windows 11 System32\onnxruntime.dll v17/v14)
// ============================================================================

type OrtApiPtr = *const *const c_void;

#[repr(C)]
struct OrtApiBase {
    get_api: unsafe extern "system" fn(u32) -> OrtApiPtr,
    get_version_string: unsafe extern "system" fn() -> *const c_char,
}

type FnOrtGetApiBase = unsafe extern "system" fn() -> *const OrtApiBase;

// Exact OrtApi vtable indices verified against Microsoft ONNX Runtime v1.14..v1.17 `onnxruntime_c_api.h`:
const ORT_IDX_GET_ERROR_MESSAGE: usize = 2;
const ORT_IDX_CREATE_ENV: usize = 3;
const ORT_IDX_CREATE_SESSION: usize = 7;
const ORT_IDX_RUN: usize = 9;
const ORT_IDX_CREATE_SESSION_OPTIONS: usize = 10;
const ORT_IDX_SET_GRAPH_OPT_LEVEL: usize = 23;
const ORT_IDX_SET_INTRA_OP_THREADS: usize = 24;
const ORT_IDX_CREATE_TENSOR_WITH_DATA: usize = 49;
const ORT_IDX_GET_TENSOR_MUTABLE_DATA: usize = 51;
const ORT_IDX_GET_DIMS_COUNT: usize = 61;
const ORT_IDX_GET_DIMS: usize = 62;
const ORT_IDX_GET_TENSOR_TYPE_AND_SHAPE: usize = 65;
const ORT_IDX_CREATE_CPU_MEMORY_INFO: usize = 69;
const ORT_IDX_RELEASE_ENV: usize = 92;
const ORT_IDX_RELEASE_STATUS: usize = 93;
const ORT_IDX_RELEASE_MEMORY_INFO: usize = 94;
const ORT_IDX_RELEASE_SESSION: usize = 95;
const ORT_IDX_RELEASE_VALUE: usize = 96;
const ORT_IDX_RELEASE_TENSOR_SHAPE_INFO: usize = 99;
const ORT_IDX_RELEASE_SESSION_OPTIONS: usize = 100;

const ORT_LOGGING_LEVEL_ERROR: i32 = 3;
const ORT_ENABLE_ALL: i32 = 99;
const ORT_ARENA_ALLOCATOR: i32 = 1;
const ORT_MEM_TYPE_DEFAULT: i32 = 0;
const ONNX_TENSOR_FLOAT: i32 = 1;

#[inline]
unsafe fn ort_fn<T: Copy>(api: OrtApiPtr, idx: usize) -> T {
    std::mem::transmute_copy(&*api.add(idx))
}

unsafe fn check_ort_status(api: OrtApiPtr, status: *mut c_void, label: &str) -> Result<(), String> {
    if status.is_null() {
        return Ok(());
    }
    let get_msg: unsafe extern "system" fn(*const c_void) -> *const c_char =
        ort_fn(api, ORT_IDX_GET_ERROR_MESSAGE);
    let rel_st: unsafe extern "system" fn(*mut c_void) = ort_fn(api, ORT_IDX_RELEASE_STATUS);
    let msg_ptr = get_msg(status);
    let msg = if !msg_ptr.is_null() {
        CStr::from_ptr(msg_ptr).to_string_lossy().into_owned()
    } else {
        "unknown ORT error".to_string()
    };
    rel_st(status);
    Err(format!("{}: {}", label, msg))
}

fn load_ort_dll_and_api() -> Result<(HMODULE, OrtApiPtr), String> {
    for cand in find_onnxruntime_dll_candidates() {
        if !cand.is_file() {
            continue;
        }
        let wide = to_wide(&cand.to_string_lossy());
        let Ok(hmod) = (unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }) else {
            continue;
        };
        if hmod.0.is_null() {
            continue;
        }
        let proc = unsafe { GetProcAddress(hmod, s!("OrtGetApiBase")) };
        let Some(p) = proc else {
            unsafe {
                let _ = FreeLibrary(hmod);
            }
            continue;
        };
        let get_base: FnOrtGetApiBase = unsafe { std::mem::transmute(p) };
        let base_ptr = unsafe { get_base() };
        if base_ptr.is_null() {
            unsafe {
                let _ = FreeLibrary(hmod);
            }
            continue;
        }
        let api_ptr = unsafe {
            let mut api = ((*base_ptr).get_api)(17);
            if api.is_null() {
                api = ((*base_ptr).get_api)(14);
            }
            api
        };
        if !api_ptr.is_null() {
            return Ok((hmod, api_ptr));
        }
        unsafe {
            let _ = FreeLibrary(hmod);
        }
    }
    Err("Windows ONNX Runtime DLL not found".to_string())
}

fn probe_ort_runtime() -> Result<(), String> {
    let (hmod, _api) = load_ort_dll_and_api()?;
    unsafe {
        let _ = FreeLibrary(hmod);
    }
    Ok(())
}

struct OrtDepthEngine {
    model_path: PathBuf,
    _dll: HMODULE,
    api: OrtApiPtr,
    env: *mut c_void,
    session: *mut c_void,
    mem_info: *mut c_void,
}

// SAFETY: Protected by a `Mutex`; ORT handles are safe to move across threads under lock.
unsafe impl Send for OrtDepthEngine {}

impl Drop for OrtDepthEngine {
    fn drop(&mut self) {
        unsafe {
            if !self.api.is_null() {
                if !self.session.is_null() {
                    let rel: unsafe extern "system" fn(*mut c_void) =
                        ort_fn(self.api, ORT_IDX_RELEASE_SESSION);
                    rel(self.session);
                    self.session = null_mut();
                }
                if !self.mem_info.is_null() {
                    let rel: unsafe extern "system" fn(*mut c_void) =
                        ort_fn(self.api, ORT_IDX_RELEASE_MEMORY_INFO);
                    rel(self.mem_info);
                    self.mem_info = null_mut();
                }
                if !self.env.is_null() {
                    let rel: unsafe extern "system" fn(*mut c_void) =
                        ort_fn(self.api, ORT_IDX_RELEASE_ENV);
                    rel(self.env);
                    self.env = null_mut();
                }
            }
            if !self._dll.0.is_null() {
                let _ = FreeLibrary(self._dll);
                self._dll = HMODULE::default();
            }
        }
    }
}

impl OrtDepthEngine {
    fn load(model_path: &Path) -> Result<Self, String> {
        if !model_path.is_file() {
            return Err("3D depth model file missing".to_string());
        }
        let (dll, api) = load_ort_dll_and_api()?;
        unsafe {
            let create_env: unsafe extern "system" fn(i32, *const c_char, *mut *mut c_void) -> *mut c_void =
                ort_fn(api, ORT_IDX_CREATE_ENV);
            let create_opts: unsafe extern "system" fn(*mut *mut c_void) -> *mut c_void =
                ort_fn(api, ORT_IDX_CREATE_SESSION_OPTIONS);
            let set_opt_lvl: unsafe extern "system" fn(*mut c_void, i32) -> *mut c_void =
                ort_fn(api, ORT_IDX_SET_GRAPH_OPT_LEVEL);
            let set_threads: unsafe extern "system" fn(*mut c_void, i32) -> *mut c_void =
                ort_fn(api, ORT_IDX_SET_INTRA_OP_THREADS);
            let create_sess: unsafe extern "system" fn(*const c_void, *const u16, *const c_void, *mut *mut c_void) -> *mut c_void =
                ort_fn(api, ORT_IDX_CREATE_SESSION);
            let create_mem: unsafe extern "system" fn(i32, i32, *mut *mut c_void) -> *mut c_void =
                ort_fn(api, ORT_IDX_CREATE_CPU_MEMORY_INFO);
            let rel_opts: unsafe extern "system" fn(*mut c_void) =
                ort_fn(api, ORT_IDX_RELEASE_SESSION_OPTIONS);
            let rel_env: unsafe extern "system" fn(*mut c_void) =
                ort_fn(api, ORT_IDX_RELEASE_ENV);
            let rel_sess: unsafe extern "system" fn(*mut c_void) =
                ort_fn(api, ORT_IDX_RELEASE_SESSION);

            let mut env: *mut c_void = null_mut();
            let log_id = b"AutumnDeckDepth\0";
            if let Err(e) = check_ort_status(
                api,
                create_env(ORT_LOGGING_LEVEL_ERROR, log_id.as_ptr() as *const c_char, &mut env),
                "CreateEnv",
            ) {
                let _ = FreeLibrary(dll);
                return Err(e);
            }

            let mut opts: *mut c_void = null_mut();
            if let Err(e) = check_ort_status(api, create_opts(&mut opts), "CreateSessionOptions") {
                rel_env(env);
                let _ = FreeLibrary(dll);
                return Err(e);
            }
            let _ = check_ort_status(api, set_opt_lvl(opts, ORT_ENABLE_ALL), "SetGraphOptLevel");
            let threads = std::thread::available_parallelism()
                .map(|n| (n.get() / 2).clamp(2, 4) as i32)
                .unwrap_or(4);
            let _ = check_ort_status(api, set_threads(opts, threads), "SetIntraOpThreads");

            let model_w = to_wide(&model_path.to_string_lossy());
            let mut session: *mut c_void = null_mut();
            let sess_res = check_ort_status(
                api,
                create_sess(env, model_w.as_ptr(), opts, &mut session),
                "CreateSession",
            );
            rel_opts(opts);
            if let Err(e) = sess_res {
                rel_env(env);
                let _ = FreeLibrary(dll);
                return Err(e);
            }

            let mut mem_info: *mut c_void = null_mut();
            if let Err(e) = check_ort_status(
                api,
                create_mem(ORT_ARENA_ALLOCATOR, ORT_MEM_TYPE_DEFAULT, &mut mem_info),
                "CreateCpuMemoryInfo",
            ) {
                rel_sess(session);
                rel_env(env);
                let _ = FreeLibrary(dll);
                return Err(e);
            }

            Ok(Self {
                model_path: model_path.to_path_buf(),
                _dll: dll,
                api,
                env,
                session,
                mem_info,
            })
        }
    }

    fn run_depth(&mut self, nchw: &[f32], w: u32, h: u32) -> Result<(Vec<u8>, u32, u32), String> {
        let expected_len = 3 * (w as usize) * (h as usize);
        if nchw.len() != expected_len {
            return Err("Invalid NCHW tensor length".to_string());
        }
        unsafe {
            let create_tensor: unsafe extern "system" fn(
                *const c_void,
                *mut c_void,
                usize,
                *const i64,
                usize,
                i32,
                *mut *mut c_void,
            ) -> *mut c_void = ort_fn(self.api, ORT_IDX_CREATE_TENSOR_WITH_DATA);
            let run_fn: unsafe extern "system" fn(
                *mut c_void,
                *const c_void,
                *const *const c_char,
                *const *const c_void,
                usize,
                *const *const c_char,
                usize,
                *mut *mut c_void,
            ) -> *mut c_void = ort_fn(self.api, ORT_IDX_RUN);
            let get_shape_info: unsafe extern "system" fn(*const c_void, *mut *mut c_void) -> *mut c_void =
                ort_fn(self.api, ORT_IDX_GET_TENSOR_TYPE_AND_SHAPE);
            let get_dims_cnt: unsafe extern "system" fn(*const c_void, *mut usize) -> *mut c_void =
                ort_fn(self.api, ORT_IDX_GET_DIMS_COUNT);
            let get_dims: unsafe extern "system" fn(*const c_void, *mut i64, usize) -> *mut c_void =
                ort_fn(self.api, ORT_IDX_GET_DIMS);
            let get_mut_data: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> *mut c_void =
                ort_fn(self.api, ORT_IDX_GET_TENSOR_MUTABLE_DATA);
            let rel_val: unsafe extern "system" fn(*mut c_void) =
                ort_fn(self.api, ORT_IDX_RELEASE_VALUE);
            let rel_shape: unsafe extern "system" fn(*mut c_void) =
                ort_fn(self.api, ORT_IDX_RELEASE_TENSOR_SHAPE_INFO);

            let shape: [i64; 4] = [1, 3, h as i64, w as i64];
            let mut in_val: *mut c_void = null_mut();
            check_ort_status(
                self.api,
                create_tensor(
                    self.mem_info,
                    nchw.as_ptr() as *mut c_void,
                    nchw.len() * std::mem::size_of::<f32>(),
                    shape.as_ptr(),
                    shape.len(),
                    ONNX_TENSOR_FLOAT,
                    &mut in_val,
                ),
                "CreateInputTensor",
            )?;

            let in_name = b"pixel_values\0";
            let out_name = b"predicted_depth\0";
            let in_names: [*const c_char; 1] = [in_name.as_ptr() as *const c_char];
            let out_names: [*const c_char; 1] = [out_name.as_ptr() as *const c_char];
            let inputs: [*const c_void; 1] = [in_val as *const c_void];
            let mut outputs: [*mut c_void; 1] = [null_mut()];

            let run_res = check_ort_status(
                self.api,
                run_fn(
                    self.session,
                    null(),
                    in_names.as_ptr(),
                    inputs.as_ptr(),
                    1,
                    out_names.as_ptr(),
                    1,
                    outputs.as_mut_ptr(),
                ),
                "OrtSession::Run",
            );
            rel_val(in_val);
            if let Err(e) = run_res {
                if !outputs[0].is_null() {
                    rel_val(outputs[0]);
                }
                return Err(e);
            }

            let out_val = outputs[0];
            if out_val.is_null() {
                return Err("Null output tensor from Depth Anything V2".to_string());
            }

            let mut shape_info: *mut c_void = null_mut();
            if let Err(e) = check_ort_status(
                self.api,
                get_shape_info(out_val, &mut shape_info),
                "GetTensorTypeAndShape",
            ) {
                rel_val(out_val);
                return Err(e);
            }
            let mut rank: usize = 0;
            let _ = check_ort_status(self.api, get_dims_cnt(shape_info, &mut rank), "GetDimsCount");
            let mut dims = vec![0i64; rank.min(8)];
            if !dims.is_empty() {
                let _ = check_ort_status(
                    self.api,
                    get_dims(shape_info, dims.as_mut_ptr(), dims.len()),
                    "GetDims",
                );
            }
            rel_shape(shape_info);

            let (out_h, out_w) = if dims.len() == 3 {
                (dims[1].max(1) as u32, dims[2].max(1) as u32)
            } else if dims.len() == 4 {
                (dims[2].max(1) as u32, dims[3].max(1) as u32)
            } else {
                (h, w)
            };

            let mut out_ptr: *mut c_void = null_mut();
            if let Err(e) = check_ort_status(
                self.api,
                get_mut_data(out_val, &mut out_ptr),
                "GetTensorMutableData",
            ) {
                rel_val(out_val);
                return Err(e);
            }
            if out_ptr.is_null() {
                rel_val(out_val);
                return Err("Null depth output data pointer".to_string());
            }

            let count = (out_w as usize).saturating_mul(out_h as usize);
            if count == 0 || count > 16_777_216 {
                rel_val(out_val);
                return Err("Invalid depth output dimensions".to_string());
            }
            let luma = if (out_ptr as usize) % std::mem::align_of::<f32>() == 0 {
                let slice = std::slice::from_raw_parts(out_ptr as *const f32, count);
                normalize_disparity_to_u8(slice)
            } else {
                let mut tmp = Vec::with_capacity(count);
                let p = out_ptr as *const f32;
                for i in 0..count {
                    tmp.push(std::ptr::read_unaligned(p.add(i)));
                }
                normalize_disparity_to_u8(&tmp)
            };
            rel_val(out_val);
            Ok((luma, out_w, out_h))
        }
    }
}

fn warm_engine_with_model(model_path: &Path) -> Result<(), String> {
    let mut guard = engine_lock()
        .lock()
        .map_err(|_| "3D depth engine lock poisoned".to_string())?;
    let need_reload = guard
        .as_ref()
        .map(|e| e.model_path != model_path)
        .unwrap_or(true);
    if need_reload {
        *guard = Some(OrtDepthEngine::load(model_path)?);
    }
    LAST_ENGINE_USE_SECS.store(now_epoch_secs(), Ordering::Release);
    Ok(())
}

fn infer_nchw_with_shared_engine(
    model_path: &Path,
    nchw: &[f32],
    w: u32,
    h: u32,
) -> Result<(Vec<u8>, u32, u32), String> {
    let mut guard = engine_lock()
        .lock()
        .map_err(|_| "3D depth engine lock poisoned".to_string())?;
    let need_reload = guard
        .as_ref()
        .map(|e| e.model_path != model_path)
        .unwrap_or(true);
    if need_reload {
        *guard = Some(OrtDepthEngine::load(model_path)?);
    }
    LAST_ENGINE_USE_SECS.store(now_epoch_secs(), Ordering::Release);
    let eng = guard
        .as_mut()
        .ok_or_else(|| "3D depth engine unavailable".to_string())?;
    let res = eng.run_depth(nchw, w, h);
    LAST_ENGINE_USE_SECS.store(now_epoch_secs(), Ordering::Release);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_hash_and_normalization_work_deterministically() {
        let mut a = vec![120u8; 64 * 36 * 4];
        let mut b = a.clone();
        assert_eq!(
            compute_photo_content_hash(&a, 64, 36),
            compute_photo_content_hash(&b, 64, 36)
        );
        b[400] = 240;
        assert_ne!(
            compute_photo_content_hash(&a, 64, 36),
            compute_photo_content_hash(&b, 64, 36)
        );
        a[0] = 0;

        let raw: Vec<f32> = (0..100).map(|i| i as f32 * 0.5).collect();
        let norm = normalize_disparity_to_u8(&raw);
        assert_eq!(norm.len(), 100);
        assert_eq!(norm[0], 0);
        assert_eq!(norm[99], 255);
        assert!(norm[50] > 120 && norm[50] < 210);
    }

    #[test]
    fn windows11_onnx_runtime_live_depth_inference_smoke() {
        if !is_runtime_available() {
            eprintln!("Skipping ORT live test: onnxruntime.dll not available on this OS");
            return;
        }
        // Check either installed model path or optional env-provided model path for local verification
        let model = std::env::var("AUTUMN_TEST_DAV2_MODEL")
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .unwrap_or_else(ai_depth_model_path);
        if !model.is_file() {
            eprintln!("Skipping ORT inference check: model not installed at {:?}", model);
            return;
        }
        // Synthesize a clean twilight landscape and verify Depth Anything V2 runs cleanly
        let (w, h) = (640u32, 360u32);
        let bgra = crate::spatial_photo_engine::synthesize_fallback_twilight_photo_bgra(w, h);
        let t0 = std::time::Instant::now();
        let (luma, dw, dh) = infer_neural_depth_sync(&model, &bgra, w, h)
            .expect("Depth Anything V2 Small inference must succeed via System32 onnxruntime.dll");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!((dw, dh), (AI_DEPTH_INFER_W, AI_DEPTH_INFER_H));
        assert_eq!(luma.len(), (dw * dh) as usize);
        let min_v = *luma.iter().min().unwrap();
        let max_v = *luma.iter().max().unwrap();
        assert!(max_v > min_v + 120, "Neural depth map must span vivid foreground-to-background contrast");
        eprintln!(
            "ORT_DAV2_OK: {}x{} inferred in {:.1}ms (min={}, max={})",
            dw, dh, ms, min_v, max_v
        );
    }
}
