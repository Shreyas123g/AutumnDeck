//! In-App Skin Submission Pipeline (3-Step Studio Modal + GitHub Device Flow Auto-PR).
//!
//! Zero external crates: uses native WinHTTP (`updater::winhttp_request_bytes`), WIC JPEG
//! encoding, Direct2D live card baking (`696x246`), and GitHub OAuth Device Flow (public
//! `Client ID` only — zero secret tokens embedded in `AutumnDeck.exe`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config::{app_data_dir, to_wide, UserSkinConfig};
use crate::declarative_skin::{
    draw_declarative_skin, evict_user_skin_rt, is_safe_skin_id, parse_skin_file, ParsedSkin,
};
use crate::online_catalog::{CATALOG_JSON_URL, CATALOG_RAW_PREFIX};
use crate::rainmeter_skins::RainmeterLiveData;
use crate::system_media::MediaSnapshot;
use crate::updater::{sha256_bytes, winhttp_request_bytes, CURRENT_VERSION};

/// Public GitHub OAuth App Client ID with **Device Flow** enabled (NO Client Secret required).
/// Override at runtime via `AUTUMNDECK_GITHUB_CLIENT_ID` for testing or paste your `Ov23...` ID here.
pub const GITHUB_OAUTH_CLIENT_ID: &str = "Ov23liEo2CcuWOMVMwsW";

pub const UPSTREAM_OWNER: &str = "Shreyas123g";
pub const UPSTREAM_REPO: &str = "AutumnDeck";
pub const UPSTREAM_BRANCH: &str = "catalog";
pub const PREVIEW_W: u32 = 696;
pub const PREVIEW_H: u32 = 246;
pub const AVATAR_SIZE: u32 = 128;
const MAX_SUBMISSION_FILE_BYTES: usize = 2 * 1024 * 1024;
const MAX_SUBMISSION_ASSETS: usize = 24;

pub const SUBMIT_CATEGORIES: [&str; 6] = [
    "Clock",
    "Music",
    "Weather",
    "System",
    "Visualizer",
    "Utility",
];

pub fn effective_github_client_id() -> Option<String> {
    if let Ok(v) = std::env::var("AUTUMNDECK_GITHUB_CLIENT_ID") {
        let t = v.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    let c = GITHUB_OAUTH_CLIENT_ID.trim();
    if !c.is_empty() {
        Some(c.to_string())
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct ValidatedAsset {
    pub rel_path: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct ValidatedSubmissionBundle {
    #[allow(dead_code)]
    pub folder: PathBuf,
    pub parsed: ParsedSkin,
    pub suggested_id: String,
    pub suggested_name: String,
    pub suggested_author: String,
    pub ini_bytes_lf: Vec<u8>,
    pub ini_sha256: String,
    pub assets: Vec<ValidatedAsset>,
}

#[derive(Clone, Debug)]
pub struct SubmissionRequest {
    pub bundle: ValidatedSubmissionBundle,
    pub skin_id: String,
    pub name: String,
    pub author: String,
    pub display_author_name: bool,
    pub category: String,
    pub description: String,
    pub custom_preview_path: Option<PathBuf>,
    pub custom_avatar_path: Option<PathBuf>,
    pub agreed_original: bool,
    pub agreed_safe: bool,
    pub agreed_moderation: bool,
}

#[derive(Clone, Debug)]
pub enum SubmitEvent {
    DeviceCode {
        user_code: String,
        verification_uri: String,
    },
    Progress {
        stage: String,
    },
    SignedIn {
        login: String,
        display_name: String,
        avatar_path: Option<PathBuf>,
        avatar_is_custom: bool,
    },
    SignedOut,
    Submitted {
        pr_url: String,
        skin_id: String,
    },
    Error {
        message: String,
    },
}

enum WorkerJob {
    Submit(SubmissionRequest),
    SignIn,
}

pub struct SubmitWorker {
    tx: Option<Sender<(WorkerJob, Arc<AtomicBool>, usize, u32)>>,
    rx: Option<Receiver<SubmitEvent>>,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl SubmitWorker {
    pub fn new() -> Self {
        Self {
            tx: None,
            rx: None,
            cancel_flag: None,
        }
    }

    pub fn cancel(&mut self) {
        if let Some(ref f) = self.cancel_flag {
            f.store(true, Ordering::SeqCst);
        }
        self.cancel_flag = None;
    }

    fn ensure_thread(&mut self) {
        if self.tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<(WorkerJob, Arc<AtomicBool>, usize, u32)>();
        let (ev_tx, ev_rx) = mpsc::channel::<SubmitEvent>();
        let _ = std::thread::Builder::new()
            .name("autumn-catalog-submit".to_string())
            .spawn(move || {
                while let Ok((job, cancel, hwnd_raw, msg_id)) = req_rx.recv() {
                    let emit = |ev: SubmitEvent| {
                        let _ = ev_tx.send(ev);
                        notify_hwnd(hwnd_raw, msg_id);
                    };
                    match job {
                        WorkerJob::Submit(req) => {
                            match run_github_device_pr_submission(&req, &cancel, &emit) {
                                Ok(pr_url) => emit(SubmitEvent::Submitted {
                                    pr_url,
                                    skin_id: req.skin_id,
                                }),
                                Err(message) => {
                                    if !cancel.load(Ordering::SeqCst) {
                                        emit(SubmitEvent::Error { message });
                                    }
                                }
                            }
                        }
                        WorkerJob::SignIn => match run_github_sign_in(&cancel, &emit) {
                            Ok((login, display_name, avatar_path, avatar_is_custom)) => {
                                emit(SubmitEvent::SignedIn {
                                    login,
                                    display_name,
                                    avatar_path,
                                    avatar_is_custom,
                                });
                            }
                            Err(message) => {
                                if !cancel.load(Ordering::SeqCst) {
                                    emit(SubmitEvent::Error { message });
                                }
                            }
                        },
                    }
                }
            });
        self.tx = Some(req_tx);
        self.rx = Some(ev_rx);
    }

    pub fn start(&mut self, req: SubmissionRequest, hwnd: HWND, msg_id: u32) {
        self.cancel();
        self.ensure_thread();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        if let Some(ref tx) = self.tx {
            let _ = tx.send((WorkerJob::Submit(req), cancel, hwnd.0 as usize, msg_id));
        }
    }

    pub fn start_sign_in(&mut self, hwnd: HWND, msg_id: u32) {
        self.cancel();
        self.ensure_thread();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        if let Some(ref tx) = self.tx {
            let _ = tx.send((WorkerJob::SignIn, cancel, hwnd.0 as usize, msg_id));
        }
    }

    pub fn drain(&mut self) -> Vec<SubmitEvent> {
        let mut out = Vec::new();
        if let Some(ref rx) = self.rx {
            while let Ok(ev) = rx.try_recv() {
                out.push(ev);
            }
        }
        out
    }
}

fn notify_hwnd(hwnd_raw: usize, msg_id: u32) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut std::ffi::c_void)),
                msg_id,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn slugify_skin_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw.chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_alphanumeric() {
            out.push(low);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.len() >= 3 && is_safe_skin_id(&trimmed) {
        trimmed
    } else {
        "custom-skin".to_string()
    }
}

fn is_allowed_submission_asset(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    if rel.is_empty()
        || rel.len() > 128
        || rel.starts_with('/')
        || rel.contains("..")
        || rel.contains(':')
        || rel.contains('@')
        || rel.contains('?')
        || rel.contains('#')
        || rel.contains(' ')
    {
        return false;
    }
    low.ends_with(".png")
        || low.ends_with(".jpg")
        || low.ends_with(".jpeg")
        || low.ends_with(".ttf")
        || low.ends_with(".otf")
        || low.ends_with(".inc")
}

fn is_blocked_extension(low: &str) -> bool {
    const BLOCKED: &[&str] = &[
        ".dll", ".exe", ".bat", ".ps1", ".vbs", ".js", ".lua", ".cmd", ".scr", ".msi", ".py",
        ".sh", ".com", ".jar",
    ];
    BLOCKED.iter().any(|e| low.ends_with(e))
}

fn contains_forbidden_ini_directive(text: &str) -> Option<&'static str> {
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') {
            continue;
        }
        let low = t.to_ascii_lowercase();
        if low.starts_with("measure") && low.contains("=script") {
            return Some("Lua scripts (Measure=Script) are not allowed");
        }
        if low.starts_with("plugin") && low.contains("runcommand") {
            return Some("RunCommand plugin is not allowed");
        }
        if low.contains("shellexecute") {
            return Some("ShellExecute actions are not allowed");
        }
        if (low.contains("http://") || low.contains("https://"))
            && !t.contains(CATALOG_RAW_PREFIX)
        {
            return Some("External URLs inside skin.ini are not allowed");
        }
    }
    None
}

/// Validates a local folder containing `skin.ini` + optional `assets/` against all AutumnDeck
/// safety, size, URL, and parser rules.
pub fn validate_skin_submission_dir(folder: &Path) -> Result<ValidatedSubmissionBundle, String> {
    if !folder.is_dir() {
        return Err("Select a valid skin folder containing skin.ini".to_string());
    }
    let ini_path = folder.join("skin.ini");
    if !ini_path.is_file() {
        return Err("Folder must contain a top-level skin.ini file".to_string());
    }
    let raw_ini = fs::read(&ini_path).map_err(|e| format!("Cannot read skin.ini: {}", e))?;
    if raw_ini.is_empty() {
        return Err("skin.ini is empty".to_string());
    }
    if raw_ini.len() > MAX_SUBMISSION_FILE_BYTES {
        return Err("skin.ini exceeds the 2 MB file limit".to_string());
    }
    let ini_text = String::from_utf8(raw_ini)
        .map_err(|_| "skin.ini must be valid UTF-8 text".to_string())?;
    let ini_lf = ini_text.replace("\r\n", "\n").replace('\r', "\n");
    if let Some(reason) = contains_forbidden_ini_directive(&ini_lf) {
        return Err(reason.to_string());
    }
    let ini_bytes_lf = ini_lf.into_bytes();
    let ini_sha256 = sha256_bytes(&ini_bytes_lf);

    let folder_name = folder
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-skin");
    let temp_id = slugify_skin_id(folder_name);
    let parsed = parse_skin_file(&temp_id, folder, &ini_path)?;
    if parsed.compat.has_unsafe_skip() {
        return Err(
            "Skin contains unsupported/blocked plugins or scripts — remove them before submitting"
                .to_string(),
        );
    }

    // Walk folder and collect optional assets under `assets/` (block any unsafe files anywhere)
    let mut assets = Vec::new();
    fn walk_dir(
        root: &Path,
        dir: &Path,
        depth: usize,
        assets: &mut Vec<ValidatedAsset>,
    ) -> Result<(), String> {
        if depth > 4 {
            return Err("Folder nesting is too deep (max 4 levels)".to_string());
        }
        let rd = fs::read_dir(dir).map_err(|e| format!("Cannot scan folder: {}", e))?;
        for ent in rd.flatten() {
            let p = ent.path();
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let name_low = name.to_ascii_lowercase();
            if p.is_dir() {
                if name_low.starts_with('.') {
                    continue;
                }
                if name.contains('@') || name.contains(' ') {
                    return Err(format!(
                        "Folder '{}' cannot contain '@' or spaces (use assets/)",
                        name
                    ));
                }
                walk_dir(root, &p, depth + 1, assets)?;
                continue;
            }
            if is_blocked_extension(&name_low) {
                return Err(format!("Blocked file type found: {}", name));
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let rel_low = rel.to_ascii_lowercase();
            if rel_low == "skin.ini" || rel_low == "preview.jpg" || rel_low == "preview.png" {
                continue;
            }
            if !is_allowed_submission_asset(&rel) {
                return Err(format!(
                    "Unsupported asset '{}' (allowed: .png, .jpg, .ttf, .otf, .inc; no spaces or '@')",
                    rel
                ));
            }
            if assets.len() >= MAX_SUBMISSION_ASSETS {
                return Err(format!("Too many asset files (max {})", MAX_SUBMISSION_ASSETS));
            }
            let bytes = fs::read(&p).map_err(|e| format!("Cannot read {}: {}", rel, e))?;
            if bytes.len() > MAX_SUBMISSION_FILE_BYTES {
                return Err(format!("Asset '{}' exceeds 2 MB limit", rel));
            }
            let sha256 = sha256_bytes(&bytes);
            assets.push(ValidatedAsset {
                rel_path: rel,
                bytes,
                sha256,
            });
        }
        Ok(())
    }
    walk_dir(folder, folder, 0, &mut assets)?;
    assets.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let suggested_name = if parsed.name.trim().is_empty() {
        folder_name.to_string()
    } else {
        parsed.name.trim().to_string()
    };
    let suggested_id = slugify_skin_id(&suggested_name);
    let suggested_author = if parsed.author.trim().is_empty()
        || parsed.author.eq_ignore_ascii_case("community")
    {
        String::new()
    } else {
        parsed.author.trim().to_string()
    };

    Ok(ValidatedSubmissionBundle {
        folder: folder.to_path_buf(),
        parsed,
        suggested_id,
        suggested_name,
        suggested_author,
        ini_bytes_lf,
        ini_sha256,
        assets,
    })
}

/// Renders a crisp `696x246` JPEG preview straight from the declarative Direct2D engine (zero external crates).
pub fn render_skin_preview_jpeg_bytes(skin: &ParsedSkin) -> Result<Vec<u8>, String> {
    let w = PREVIEW_W as i32;
    let h = PREVIEW_H as i32;
    let tmp_jpg = app_data_dir()
        .join("CatalogCache")
        .join(format!("submit_preview_{}.jpg", now_epoch_secs()));
    if let Some(parent) = tmp_jpg.parent() {
        let _ = fs::create_dir_all(parent);
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> Result<Vec<u8>, String> {
            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|_| "D2D factory init failed".to_string())?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|_| "DirectWrite factory init failed".to_string())?;
            let app_fonts = crate::desktop_widgets::build_custom_font_collection(&dw);

            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;

            let hdc = CreateCompatibleDC(None);
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|_| "DIB section failed".to_string())?;
            let old = SelectObject(hdc, hbmp.into());

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d
                .CreateDCRenderTarget(&props)
                .map_err(|_| "D2D render target failed".to_string())?;
            let bind_rc = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            rt.BindDC(hdc, &bind_rc)
                .map_err(|_| "BindDC failed".to_string())?;
            let rt_base: &ID2D1RenderTarget = &rt;

            let media = MediaSnapshot {
                title: "Midnight Reverie".to_string(),
                artist: "Autumn Sessions".to_string(),
                is_playing: true,
                ..Default::default()
            };
            let bands = [
                0.28f32, 0.45, 0.64, 0.80, 0.92, 0.78, 0.62, 0.86, 0.96, 0.74, 0.56, 0.70,
            ];
            let live = RainmeterLiveData {
                media: &media,
                bands: &bands,
                cover_bmp: None,
                cpu_pct: 34.0,
                ram_pct: 62.0,
                bat_pct: 88.0,
                weather_city: "Kyoto",
                weather_temp_c: 21.0,
                weather_cond: "Clear Mist",
                use_24h: true,
                anim_phase: 1.8,
                hover_btn: None,
                is_hovered: true,
                is_preview: true,
            };
            let uc = UserSkinConfig::default_for(&skin.id, &skin.name);

            rt.BeginDraw();
            crate::rainmeter_skins::draw_scenic_preview_backdrop(
                rt_base, 0.0, 0.0, w as f32, h as f32, 0.0, 1,
            );
            let fit = (((w as f32 - 44.0) / skin.width.max(40.0))
                .min((h as f32 - 32.0) / skin.height.max(30.0)))
            .clamp(0.20, 1.9);
            let sx = (w as f32 - skin.width * fit) * 0.5;
            let sy = (h as f32 - skin.height * fit) * 0.5;
            draw_declarative_skin(
                rt_base,
                &dw,
                app_fonts.as_ref(),
                skin,
                &uc,
                sx,
                sy,
                fit,
                &live,
            );
            let draw_ok = rt.EndDraw(None, None).is_ok();

            let stride = (w * 4) as usize;
            let bgra = std::slice::from_raw_parts(bits as *const u8, stride * (h as usize)).to_vec();

            evict_user_skin_rt(rt_base);
            drop(rt);
            drop(app_fonts);
            drop(dw);
            drop(d2d);
            SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);

            if !draw_ok {
                return Err("Preview render failed".to_string());
            }

            // Convert BGRA -> 24bpp BGR and encode to JPEG via Windows WIC
            let mut bgr = Vec::with_capacity((w * h * 3) as usize);
            for px in bgra.chunks_exact(4) {
                bgr.push(px[0]);
                bgr.push(px[1]);
                bgr.push(px[2]);
            }
            encode_bgr24_to_jpeg(&bgr, w as u32, h as u32, &tmp_jpg)?;
            let jpg_bytes = fs::read(&tmp_jpg).map_err(|e| format!("Preview read failed: {}", e))?;
            let _ = fs::remove_file(&tmp_jpg);
            Ok(jpg_bytes)
        })();
        CoUninitialize();
        res
    }
}

/// Center-crops any user-selected DP image to a square `128x128` JPEG (≤ 200 KB) for `creators/<handle>.jpg`.
pub fn prepare_avatar_jpeg_bytes(img_path: &Path) -> Result<Vec<u8>, String> {
    let tmp_jpg = app_data_dir()
        .join("CatalogCache")
        .join(format!("submit_avatar_{}.jpg", now_epoch_secs()));
    if let Some(parent) = tmp_jpg.parent() {
        let _ = fs::create_dir_all(parent);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> Result<Vec<u8>, String> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| "WIC init failed".to_string())?;
            let wp = to_wide(&img_path.to_string_lossy());
            let dec = wic
                .CreateDecoderFromFilename(
                    PCWSTR(wp.as_ptr()),
                    None,
                    windows::Win32::Foundation::GENERIC_READ,
                    WICDecodeMetadataCacheOnLoad,
                )
                .map_err(|_| "Cannot decode selected avatar image".to_string())?;
            let frame = dec
                .GetFrame(0)
                .map_err(|_| "Invalid avatar image frame".to_string())?;
            let mut sw = 0u32;
            let mut sh = 0u32;
            frame
                .GetSize(&mut sw, &mut sh)
                .map_err(|_| "Cannot read avatar size".to_string())?;
            let sw = sw.max(1);
            let sh = sh.max(1);
            let side = sw.min(sh);
            let cx = (sw - side) / 2;
            let cy = (sh - side) / 2;

            let conv = wic
                .CreateFormatConverter()
                .map_err(|_| "WIC avatar converter failed".to_string())?;
            conv.Initialize(
                &frame,
                &windows::Win32::Graphics::Imaging::GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|_| "WIC avatar format convert failed".to_string())?;
            let clipper = wic
                .CreateBitmapClipper()
                .map_err(|_| "WIC avatar clipper failed".to_string())?;
            let crop_rc = windows::Win32::Graphics::Imaging::WICRect {
                X: cx as i32,
                Y: cy as i32,
                Width: side as i32,
                Height: side as i32,
            };
            clipper
                .Initialize(&conv, &crop_rc)
                .map_err(|_| "WIC avatar crop failed".to_string())?;
            let scaler = wic
                .CreateBitmapScaler()
                .map_err(|_| "WIC avatar scaler failed".to_string())?;
            scaler
                .Initialize(&clipper, AVATAR_SIZE, AVATAR_SIZE, WICBitmapInterpolationModeFant)
                .map_err(|_| "WIC avatar scale failed".to_string())?;

            let stride = AVATAR_SIZE * 4;
            let mut bgra = vec![0u8; (stride * AVATAR_SIZE) as usize];
            scaler
                .CopyPixels(std::ptr::null(), stride, &mut bgra)
                .map_err(|_| "WIC avatar read failed".to_string())?;
            // Composite over warm espresso background so transparent PNG logos look crisp
            let mut bgr = Vec::with_capacity((AVATAR_SIZE * AVATAR_SIZE * 3) as usize);
            for px in bgra.chunks_exact(4) {
                let a = px[3] as u32;
                let inv = 255 - a;
                let b = ((px[0] as u32 * a + 18 * inv) / 255).min(255) as u8;
                let g = ((px[1] as u32 * a + 22 * inv) / 255).min(255) as u8;
                let r = ((px[2] as u32 * a + 28 * inv) / 255).min(255) as u8;
                bgr.push(b);
                bgr.push(g);
                bgr.push(r);
            }
            encode_bgr24_to_jpeg(&bgr, AVATAR_SIZE, AVATAR_SIZE, &tmp_jpg)?;
            let jpg_bytes = fs::read(&tmp_jpg).map_err(|e| format!("Avatar read failed: {}", e))?;
            let _ = fs::remove_file(&tmp_jpg);
            if jpg_bytes.len() > 200 * 1024 {
                return Err("Avatar JPEG exceeds 200 KB limit".to_string());
            }
            Ok(jpg_bytes)
        })();
        CoUninitialize();
        res
    }
}
pub fn prepare_custom_preview_jpeg_bytes(img_path: &Path) -> Result<Vec<u8>, String> {
    let tmp_jpg = app_data_dir()
        .join("CatalogCache")
        .join(format!("submit_custom_prev_{}.jpg", now_epoch_secs()));
    if let Some(parent) = tmp_jpg.parent() {
        let _ = fs::create_dir_all(parent);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> Result<Vec<u8>, String> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| "WIC init failed".to_string())?;
            let wp = to_wide(&img_path.to_string_lossy());
            let dec = wic
                .CreateDecoderFromFilename(
                    PCWSTR(wp.as_ptr()),
                    None,
                    windows::Win32::Foundation::GENERIC_READ,
                    WICDecodeMetadataCacheOnLoad,
                )
                .map_err(|_| "Cannot decode selected preview image".to_string())?;
            let frame = dec
                .GetFrame(0)
                .map_err(|_| "Invalid preview image frame".to_string())?;
            let mut sw = 0u32;
            let mut sh = 0u32;
            frame
                .GetSize(&mut sw, &mut sh)
                .map_err(|_| "Cannot read preview image size".to_string())?;
            let sw = sw.max(1);
            let sh = sh.max(1);
            let sc = (PREVIEW_W as f32 / sw as f32).min(PREVIEW_H as f32 / sh as f32);
            let dw = ((sw as f32 * sc).round() as u32).clamp(1, PREVIEW_W);
            let dh = ((sh as f32 * sc).round() as u32).clamp(1, PREVIEW_H);

            let scaler = wic
                .CreateBitmapScaler()
                .map_err(|_| "WIC scaler failed".to_string())?;
            scaler
                .Initialize(&frame, dw, dh, WICBitmapInterpolationModeFant)
                .map_err(|_| "WIC scale failed".to_string())?;
            let conv = wic
                .CreateFormatConverter()
                .map_err(|_| "WIC converter failed".to_string())?;
            conv.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|_| "WIC pixel format conversion failed".to_string())?;

            let mut src_bgra = vec![0u8; (dw * dh * 4) as usize];
            conv.CopyPixels(std::ptr::null(), dw * 4, &mut src_bgra)
                .map_err(|_| "WIC copy failed".to_string())?;

            // Composite centered onto dark studio canvas (20, 22, 29)
            let mut bgr = vec![0u8; (PREVIEW_W * PREVIEW_H * 3) as usize];
            for px in bgr.chunks_exact_mut(3) {
                px[0] = 29;
                px[1] = 22;
                px[2] = 20;
            }
            let ox = (PREVIEW_W - dw) / 2;
            let oy = (PREVIEW_H - dh) / 2;
            for y in 0..dh {
                for x in 0..dw {
                    let si = ((y * dw + x) * 4) as usize;
                    let di = (((oy + y) * PREVIEW_W + (ox + x)) * 3) as usize;
                    let a = src_bgra[si + 3] as u32;
                    let inv = 255 - a;
                    bgr[di] = ((src_bgra[si] as u32) + (bgr[di] as u32 * inv) / 255).min(255) as u8;
                    bgr[di + 1] =
                        ((src_bgra[si + 1] as u32) + (bgr[di + 1] as u32 * inv) / 255).min(255) as u8;
                    bgr[di + 2] =
                        ((src_bgra[si + 2] as u32) + (bgr[di + 2] as u32 * inv) / 255).min(255) as u8;
                }
            }
            encode_bgr24_to_jpeg(&bgr, PREVIEW_W, PREVIEW_H, &tmp_jpg)?;
            let jpg_bytes = fs::read(&tmp_jpg).map_err(|e| format!("Preview read failed: {}", e))?;
            let _ = fs::remove_file(&tmp_jpg);
            if jpg_bytes.len() > MAX_SUBMISSION_FILE_BYTES {
                return Err("Preview JPEG exceeds 2 MB limit".to_string());
            }
            Ok(jpg_bytes)
        })();
        CoUninitialize();
        res
    }
}

unsafe fn encode_bgr24_to_jpeg(bgr: &[u8], w: u32, h: u32, dst: &Path) -> Result<(), String> {
    let wic: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| "WIC factory failed".to_string())?;
    let stream = wic
        .CreateStream()
        .map_err(|_| "WIC stream failed".to_string())?;
    let wp = to_wide(&dst.to_string_lossy());
    stream
        .InitializeFromFilename(PCWSTR(wp.as_ptr()), windows::Win32::Foundation::GENERIC_WRITE.0)
        .map_err(|_| "Cannot open preview output file".to_string())?;
    let enc = wic
        .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
        .map_err(|_| "WIC JPEG encoder failed".to_string())?;
    enc.Initialize(&stream, windows::Win32::Graphics::Imaging::WICBitmapEncoderNoCache)
        .map_err(|_| "WIC encoder init failed".to_string())?;
    let mut frame = None;
    let mut props = None;
    enc.CreateNewFrame(&mut frame, &mut props)
        .map_err(|_| "WIC frame creation failed".to_string())?;
    let frame = frame.ok_or_else(|| "WIC frame missing".to_string())?;
    frame
        .Initialize(props.as_ref())
        .map_err(|_| "WIC frame init failed".to_string())?;
    frame
        .SetSize(w, h)
        .map_err(|_| "WIC frame size failed".to_string())?;
    let mut pf = GUID_WICPixelFormat24bppBGR;
    frame
        .SetPixelFormat(&mut pf)
        .map_err(|_| "WIC pixel format failed".to_string())?;
    frame
        .WritePixels(h, w * 3, bgr)
        .map_err(|_| "WIC write pixels failed".to_string())?;
    frame
        .Commit()
        .map_err(|_| "WIC frame commit failed".to_string())?;
    enc.Commit()
        .map_err(|_| "WIC JPEG commit failed".to_string())?;
    Ok(())
}

/// Exports a ready-to-upload submission `.zip` (stored ZIP, zero crates) containing `skin.ini`,
/// `preview.jpg`, `assets/*`, optional creator avatar `creators/<handle>.jpg`, and `catalog_entry.json`.
pub fn export_ready_submission_zip(req: &SubmissionRequest, dst_zip: &Path) -> Result<PathBuf, String> {
    let preview_bytes = match &req.custom_preview_path {
        Some(p) => prepare_custom_preview_jpeg_bytes(p)?,
        None => render_skin_preview_jpeg_bytes(&req.bundle.parsed)?,
    };
    let handle = if req.display_author_name && !req.author.trim().is_empty() {
        Some(crate::online_catalog::slugify_author_handle(req.author.trim()))
            .filter(|h| h != "anonymous")
    } else {
        None
    };
    let avatar_pair = if let (Some(ref h), Some(ref ap)) = (&handle, &req.custom_avatar_path) {
        let bytes = prepare_avatar_jpeg_bytes(ap)?;
        let sha = sha256_bytes(&bytes);
        Some((h.clone(), bytes, sha))
    } else {
        None
    };
    let entry_json = build_catalog_entry_json_with_creator(
        req,
        handle.as_deref(),
        avatar_pair.as_ref().map(|(_, _, sha)| sha.as_str()),
    );
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    files.push((format!("{}/skin.ini", req.skin_id), req.bundle.ini_bytes_lf.clone()));
    files.push((format!("{}/preview.jpg", req.skin_id), preview_bytes));
    if let Some((ref h, ref bytes, _)) = avatar_pair {
        files.push((format!("creators/{}.jpg", h), bytes.clone()));
    }
    files.push((
        format!("{}/catalog_entry.json", req.skin_id),
        entry_json.into_bytes(),
    ));
    for a in &req.bundle.assets {
        files.push((format!("{}/{}", req.skin_id, a.rel_path), a.bytes.clone()));
    }
    let zip_bytes = build_stored_zip(&files);
    if let Some(parent) = dst_zip.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(dst_zip, &zip_bytes).map_err(|e| format!("Cannot save submission zip: {}", e))?;
    Ok(dst_zip.to_path_buf())
}

pub fn build_catalog_entry_json(req: &SubmissionRequest) -> String {
    let handle = if req.display_author_name && !req.author.trim().is_empty() {
        Some(crate::online_catalog::slugify_author_handle(req.author.trim()))
            .filter(|h| h != "anonymous")
    } else {
        None
    };
    build_catalog_entry_json_with_creator(req, handle.as_deref(), None)
}

pub fn build_catalog_entry_json_with_creator(
    req: &SubmissionRequest,
    author_handle: Option<&str>,
    avatar_sha256: Option<&str>,
) -> String {
    let author = if req.display_author_name && !req.author.trim().is_empty() {
        req.author.trim()
    } else {
        "Anonymous"
    };
    let mut creator_json = String::new();
    if let Some(h) = author_handle.filter(|h| !h.is_empty() && *h != "anonymous") {
        creator_json.push_str(&format!(
            ",\n      \"author_handle\": \"{}\"",
            json_escape(h)
        ));
        if let Some(sha) = avatar_sha256.filter(|s| s.len() == 64) {
            creator_json.push_str(&format!(
                ",\n      \"avatar_url\": \"{}creators/{}.jpg\",\n      \"avatar_sha256\": \"{}\"",
                CATALOG_RAW_PREFIX,
                json_escape(h),
                sha.to_ascii_uppercase()
            ));
        }
    }
    let mut assets_json = String::new();
    if !req.bundle.assets.is_empty() {
        assets_json.push_str(",\n      \"assets\": [\n");
        for (i, a) in req.bundle.assets.iter().enumerate() {
            let comma = if i + 1 < req.bundle.assets.len() { "," } else { "" };
            assets_json.push_str(&format!(
                "        {{\n          \"path\": \"{}\",\n          \"url\": \"{}skins/{}/{}\",\n          \"sha256\": \"{}\"\n        }}{}\n",
                json_escape(&a.rel_path),
                CATALOG_RAW_PREFIX,
                json_escape(&req.skin_id),
                json_escape(&a.rel_path),
                a.sha256,
                comma
            ));
        }
        assets_json.push_str("      ]");
    }
    format!(
        "    {{\n      \"id\": \"{}\",\n      \"name\": \"{}\",\n      \"author\": \"{}\"{},\n      \"category\": \"{}\",\n      \"description\": \"{}\",\n      \"min_version\": \"{}\",\n      \"tags\": [\"{}\"],\n      \"preview_url\": \"{}skins/{}/preview.jpg\",\n      \"ini_url\": \"{}skins/{}/skin.ini\",\n      \"sha256\": \"{}\",\n      \"plus_only\": false{}\n    }}",
        json_escape(&req.skin_id),
        json_escape(req.name.trim()),
        json_escape(author),
        creator_json,
        json_escape(req.category.trim()),
        json_escape(req.description.trim()),
        CURRENT_VERSION,
        json_escape(&req.category.to_ascii_lowercase()),
        CATALOG_RAW_PREFIX,
        json_escape(&req.skin_id),
        CATALOG_RAW_PREFIX,
        json_escape(&req.skin_id),
        req.bundle.ini_sha256,
        assets_json
    )
}

/// Remembered local creator profile so repeat submissions automatically pre-fill Name & DP.
#[derive(Clone, Debug, Default)]
pub struct SavedCreatorProfile {
    pub display_name: String,
    pub github_login: String,
    pub avatar_path: Option<PathBuf>,
    pub has_custom_avatar: bool,
}

fn creator_profile_path() -> PathBuf {
    app_data_dir().join("CatalogCache").join("creator_profile.ini")
}

pub fn creator_avatar_cache_path() -> PathBuf {
    app_data_dir().join("CatalogCache").join("creator_avatar.jpg")
}

pub fn load_saved_creator_profile() -> SavedCreatorProfile {
    let mut prof = SavedCreatorProfile::default();
    let p = creator_profile_path();
    if let Ok(txt) = fs::read_to_string(&p) {
        for line in txt.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "display_name" => prof.display_name = v.trim().to_string(),
                "github_login" => prof.github_login = v.trim().to_string(),
                "has_custom_avatar" => prof.has_custom_avatar = v.trim() == "1",
                _ => {}
            }
        }
    }
    let av = creator_avatar_cache_path();
    if av.is_file() {
        prof.avatar_path = Some(av);
    }
    prof
}

pub fn save_creator_profile(
    display_name: &str,
    github_login: Option<&str>,
    avatar_bytes: Option<&[u8]>,
    has_custom_avatar: Option<bool>,
) {
    let existing = load_saved_creator_profile();
    let name = if !display_name.trim().is_empty() {
        display_name.trim().to_string()
    } else {
        existing.display_name
    };
    let login = github_login
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.github_login);
    let custom_flag = has_custom_avatar.unwrap_or(existing.has_custom_avatar);
    let cache_dir = app_data_dir().join("CatalogCache");
    let _ = fs::create_dir_all(&cache_dir);
    if let Some(bytes) = avatar_bytes {
        let _ = fs::write(creator_avatar_cache_path(), bytes);
    }
    let body = format!(
        "display_name={}\ngithub_login={}\nhas_custom_avatar={}\n",
        name.replace(['\r', '\n'], " "),
        login.replace(['\r', '\n'], ""),
        if custom_flag { "1" } else { "0" }
    );
    let _ = fs::write(creator_profile_path(), body);
}

pub fn clear_saved_creator_custom_avatar() {
    let existing = load_saved_creator_profile();
    let _ = fs::remove_file(creator_avatar_cache_path());
    save_creator_profile(&existing.display_name, Some(&existing.github_login), None, Some(false));
}

// ---------------------------------------------------------------------------
// Windows DPAPI Per-User Encrypted GitHub OAuth Token Vault (zero plaintext)
// ---------------------------------------------------------------------------

#[repr(C)]
struct DpapiBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DpapiBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DpapiBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DpapiBlob,
    ) -> i32;
    fn CryptUnprotectData(
        p_data_in: *const DpapiBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DpapiBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DpapiBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

fn dpapi_protect(plain: &[u8]) -> Option<Vec<u8>> {
    if plain.is_empty() {
        return None;
    }
    let desc = to_wide("AutumnDeckGitHubSession");
    let in_blob = DpapiBlob {
        cb_data: plain.len() as u32,
        pb_data: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = DpapiBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    unsafe {
        if CryptProtectData(
            &in_blob,
            desc.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        ) == 0
            || out_blob.pb_data.is_null()
        {
            return None;
        }
        let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        Some(vec)
    }
}

fn dpapi_unprotect(enc: &[u8]) -> Option<Vec<u8>> {
    if enc.is_empty() {
        return None;
    }
    let in_blob = DpapiBlob {
        cb_data: enc.len() as u32,
        pb_data: enc.as_ptr() as *mut u8,
    };
    let mut out_blob = DpapiBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    unsafe {
        if CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        ) == 0
            || out_blob.pb_data.is_null()
        {
            return None;
        }
        let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        Some(vec)
    }
}

fn github_session_path() -> PathBuf {
    app_data_dir().join("CatalogCache").join("gh_session.bin")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedGithubSession {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

fn format_github_session_payload(access_token: &str, refresh_token: Option<&str>) -> String {
    let mut out = format!("access_token={}\n", access_token.trim());
    if let Some(rt) = refresh_token.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("refresh_token={}\n", rt));
    }
    out
}

fn parse_github_session_payload(raw: &str) -> Option<SavedGithubSession> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains('=') && !trimmed.contains('\n') {
        return Some(SavedGithubSession {
            access_token: trimmed.to_string(),
            refresh_token: None,
        });
    }
    let mut access_token = String::new();
    let mut refresh_token: Option<String> = None;
    for line in trimmed.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "access_token" => access_token = v.trim().to_string(),
                "refresh_token" => {
                    let rt = v.trim();
                    if !rt.is_empty() {
                        refresh_token = Some(rt.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    if access_token.is_empty() {
        None
    } else {
        Some(SavedGithubSession {
            access_token,
            refresh_token,
        })
    }
}

pub(crate) fn save_github_session_tokens(access_token: &str, refresh_token: Option<&str>) {
    let trimmed = access_token.trim();
    if trimmed.is_empty() {
        return;
    }
    let payload = format_github_session_payload(trimmed, refresh_token);
    if let Some(enc) = dpapi_protect(payload.as_bytes()) {
        let path = github_session_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, enc);
    }
}

#[allow(dead_code)]
pub fn save_github_token(token: &str) {
    save_github_session_tokens(token, None);
}

pub(crate) fn load_saved_github_session() -> Option<SavedGithubSession> {
    let enc = fs::read(github_session_path()).ok()?;
    let dec = dpapi_unprotect(&enc)?;
    let txt = String::from_utf8(dec).ok()?;
    parse_github_session_payload(&txt)
}

pub fn load_saved_github_token() -> Option<String> {
    load_saved_github_session().map(|s| s.access_token)
}

pub fn clear_saved_github_token() {
    let _ = fs::remove_file(github_session_path());
}

fn clear_saved_github_login_only() {
    let prof = load_saved_creator_profile();
    let cache_dir = app_data_dir().join("CatalogCache");
    let _ = fs::create_dir_all(&cache_dir);
    let body = format!(
        "display_name={}\ngithub_login=\nhas_custom_avatar={}\n",
        prof.display_name.replace(['\r', '\n'], " "),
        if prof.has_custom_avatar { "1" } else { "0" }
    );
    let _ = fs::write(creator_profile_path(), body);
}

/// Clears the encrypted GitHub session and auto-fetched GitHub avatar while preserving a
/// custom studio logo only if explicitly requested — here clearing login + non-custom avatar so
/// signing in with another GitHub account starts completely clean.
pub fn sign_out_github_session() {
    clear_saved_github_token();
    let prof = load_saved_creator_profile();
    if !prof.has_custom_avatar {
        let _ = fs::remove_file(creator_avatar_cache_path());
    }
    let cache_dir = app_data_dir().join("CatalogCache");
    let _ = fs::create_dir_all(&cache_dir);
    let body = format!(
        "display_name={}\ngithub_login=\nhas_custom_avatar={}\n",
        if prof.has_custom_avatar {
            prof.display_name.replace(['\r', '\n'], " ")
        } else {
            String::new()
        },
        if prof.has_custom_avatar { "1" } else { "0" }
    );
    let _ = fs::write(creator_profile_path(), body);
}

/// Finds an existing live `avatar_sha256` for `author_handle` in `catalog.json` so leaving DP
/// unchanged on subsequent uploads keeps the creator's custom DP intact.
pub fn find_existing_creator_avatar_sha(catalog_json: &str, author_handle: &str) -> Option<String> {
    let parsed = crate::online_catalog::parse_skin_catalog_json(catalog_json).ok()?;
    let target = crate::online_catalog::slugify_author_handle(author_handle);
    parsed
        .skins
        .into_iter()
        .find(|s| {
            s.author_handle == target
                && !s.avatar_url.is_empty()
                && !s.avatar_sha256.is_empty()
        })
        .map(|s| s.avatar_sha256)
}

/// Updates `avatar_url` and `avatar_sha256` on every existing entry sharing `author_handle` so
/// replacing `creators/<handle>.jpg` never breaks `validate_catalog.py` SHA checks on older skins.
pub fn sync_creator_avatar_sha_in_catalog(
    catalog_json: &str,
    author_handle: &str,
    new_sha: &str,
) -> String {
    let target_handle = crate::online_catalog::slugify_author_handle(author_handle);
    let handle_needle = format!("\"author_handle\": \"{}\"", target_handle);
    let avatar_url = format!("{}creators/{}.jpg", CATALOG_RAW_PREFIX, target_handle);
    let sha_upper = new_sha.to_ascii_uppercase();

    let Some(skins_key) = catalog_json.find("\"skins\"") else {
        return catalog_json.to_string();
    };
    let Some(arr_rel) = catalog_json[skins_key..].find('[') else {
        return catalog_json.to_string();
    };
    let arr_start = skins_key + arr_rel + 1;
    let bytes = catalog_json.as_bytes();
    let mut out = String::with_capacity(catalog_json.len() + 128);
    out.push_str(&catalog_json[..arr_start]);

    let mut i = arr_start;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    let mut obj_start: Option<usize> = None;
    let mut cursor = arr_start;

    while i < bytes.len() {
        let ch = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if ch == b'\\' {
                esc = true;
            } else if ch == b'"' {
                in_str = false;
            }
        } else {
            match ch {
                b'"' => in_str = true,
                b'{' => {
                    if depth == 0 {
                        obj_start = Some(i);
                    }
                    depth += 1;
                }
                b'}' => {
                    if depth > 0 {
                        depth -= 1;
                        if depth == 0 {
                            if let Some(os) = obj_start.take() {
                                out.push_str(&catalog_json[cursor..os]);
                                let obj_txt = &catalog_json[os..=i];
                                if obj_txt.contains(&handle_needle) {
                                    out.push_str(&patch_entry_avatar_fields(
                                        obj_txt,
                                        &avatar_url,
                                        &sha_upper,
                                    ));
                                } else {
                                    out.push_str(obj_txt);
                                }
                                cursor = i + 1;
                            }
                        }
                    }
                }
                b']' if depth == 0 => break,
                _ => {}
            }
        }
        i += 1;
    }
    out.push_str(&catalog_json[cursor..]);
    out
}

fn patch_entry_avatar_fields(obj_txt: &str, avatar_url: &str, sha_upper: &str) -> String {
    let mut updated = replace_json_str_field(obj_txt, "avatar_sha256", sha_upper);
    updated = replace_json_str_field(&updated, "avatar_url", avatar_url);
    updated
}

fn replace_json_str_field(obj_txt: &str, field: &str, new_val: &str) -> String {
    let key = format!("\"{}\"", field);
    let Some(pos) = obj_txt.find(&key) else {
        return obj_txt.to_string();
    };
    let after_key = pos + key.len();
    let Some(colon_rel) = obj_txt[after_key..].find(':') else {
        return obj_txt.to_string();
    };
    let after_colon = after_key + colon_rel + 1;
    let Some(q1_rel) = obj_txt[after_colon..].find('"') else {
        return obj_txt.to_string();
    };
    let val_start = after_colon + q1_rel + 1;
    let mut j = val_start;
    let b = obj_txt.as_bytes();
    while j < b.len() {
        if b[j] == b'\\' {
            j += 2;
            continue;
        }
        if b[j] == b'"' {
            let mut res = String::with_capacity(obj_txt.len() + 16);
            res.push_str(&obj_txt[..val_start]);
            res.push_str(&json_escape(new_val));
            res.push_str(&obj_txt[j..]);
            return res;
        }
        j += 1;
    }
    obj_txt.to_string()
}

pub fn insert_entry_into_catalog_json(existing_catalog_json: &str, entry_json: &str) -> Result<String, String> {
    let idx = existing_catalog_json
        .rfind(']')
        .ok_or_else(|| "Invalid upstream catalog.json structure".to_string())?;
    let before = existing_catalog_json[..idx].trim_end();
    let after = &existing_catalog_json[idx..];
    let needs_comma = before.ends_with('}');
    let mut out = String::with_capacity(existing_catalog_json.len() + entry_json.len() + 16);
    out.push_str(before);
    if needs_comma {
        out.push_str(",\n");
    } else {
        out.push('\n');
    }
    out.push_str(entry_json);
    out.push('\n');
    out.push_str("  ");
    out.push_str(after.trim_start());
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

pub(crate) fn run_github_device_flow(
    client_id: &str,
    cancel: &AtomicBool,
    emit: &dyn Fn(SubmitEvent),
) -> Result<String, String> {
    emit(SubmitEvent::Progress {
        stage: "Starting GitHub Device Login...".to_string(),
    });
    let form = format!("client_id={}&scope=public_repo", url_encode(client_id));
    let (st, raw) = winhttp_request_bytes(
        "POST",
        "https://github.com/login/device/code",
        &[
            ("Accept", "application/json"),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        Some(form.as_bytes()),
        64 * 1024,
        15_000,
    )?;
    if st != 200 {
        return Err(format!("GitHub Device Login failed (HTTP {})", st));
    }
    let body = String::from_utf8_lossy(&raw).into_owned();
    let device_code = json_find_str(&body, "device_code")
        .ok_or_else(|| "GitHub did not return a device_code".to_string())?;
    let user_code = json_find_str(&body, "user_code")
        .ok_or_else(|| "GitHub did not return a user_code".to_string())?;
    let verification_uri = json_find_str(&body, "verification_uri")
        .unwrap_or_else(|| "https://github.com/login/device".to_string());
    let mut interval_secs = json_find_u64(&body, "interval").unwrap_or(5).max(5);
    let expires_in = json_find_u64(&body, "expires_in").unwrap_or(600).min(900);

    emit(SubmitEvent::DeviceCode {
        user_code,
        verification_uri,
    });

    let deadline = SystemTime::now() + Duration::from_secs(expires_in);
    let poll_form = format!(
        "client_id={}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        url_encode(client_id),
        url_encode(&device_code)
    );
    let (access_token, refresh_token) = loop {
        for _ in 0..(interval_secs * 5) {
            if cancel.load(Ordering::SeqCst) {
                return Err("Cancelled".to_string());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if SystemTime::now() >= deadline {
            return Err("GitHub sign-in timed out — please try again".to_string());
        }
        let (pst, praw) = winhttp_request_bytes(
            "POST",
            "https://github.com/login/oauth/access_token",
            &[
                ("Accept", "application/json"),
                ("Content-Type", "application/x-www-form-urlencoded"),
            ],
            Some(poll_form.as_bytes()),
            64 * 1024,
            15_000,
        )?;
        if pst != 200 {
            continue;
        }
        let pbody = String::from_utf8_lossy(&praw).into_owned();
        if let Some(tok) = json_find_str(&pbody, "access_token") {
            let rt = json_find_str(&pbody, "refresh_token")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            break (tok, rt);
        }
        match json_find_str(&pbody, "error").as_deref() {
            Some("authorization_pending") => continue,
            Some("slow_down") => {
                interval_secs += 5;
                continue;
            }
            Some("access_denied") => {
                return Err("GitHub sign-in was cancelled".to_string());
            }
            Some("expired_token") => {
                return Err("GitHub sign-in code expired — please retry".to_string());
            }
            Some(other) => {
                return Err(format!("GitHub auth error: {}", other));
            }
            None => continue,
        }
    };
    save_github_session_tokens(&access_token, refresh_token.as_deref());
    Ok(access_token)
}

/// Refreshes an expired 8-hour GitHub Device Flow access token silently using only `client_id`
/// and the DPAPI-stored `refresh_token` (no `client_secret` needed for Device Flow tokens).
fn refresh_github_access_token(
    client_id: &str,
    refresh_token: &str,
) -> Result<Option<String>, String> {
    let form = format!(
        "client_id={}&grant_type=refresh_token&refresh_token={}",
        url_encode(client_id),
        url_encode(refresh_token)
    );
    let (st, raw) = winhttp_request_bytes(
        "POST",
        "https://github.com/login/oauth/access_token",
        &[
            ("Accept", "application/json"),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        Some(form.as_bytes()),
        64 * 1024,
        15_000,
    )?;
    if st == 400 || st == 401 {
        return Ok(None);
    }
    if st != 200 {
        return Err(format!(
            "GitHub session refresh failed (HTTP {}) — please retry",
            st
        ));
    }
    let body = String::from_utf8_lossy(&raw).into_owned();
    if let Some(new_tok) = json_find_str(&body, "access_token") {
        let new_rt = json_find_str(&body, "refresh_token")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        save_github_session_tokens(&new_tok, new_rt.as_deref().or(Some(refresh_token)));
        return Ok(Some(new_tok));
    }
    if json_find_str(&body, "error").is_some() {
        return Ok(None);
    }
    Err("Unexpected GitHub refresh response — please retry".to_string())
}

/// Ensures we have a working `(access_token, user_json)` without prompting for Device Flow
/// again: reuses saved DPAPI token, silently refreshes expired 8-hour Device Flow tokens via
/// `refresh_token`, keeps the session intact on transient network/5xx errors, and clears stale
/// UI state if a session is genuinely expired/revoked.
pub(crate) fn ensure_valid_github_token(
    client_id: &str,
    cancel: &AtomicBool,
    emit: &dyn Fn(SubmitEvent),
) -> Result<(String, String), String> {
    if let Some(saved) = load_saved_github_session() {
        emit(SubmitEvent::Progress {
            stage: "Verifying saved GitHub session...".to_string(),
        });
        match fetch_github_user_profile(&saved.access_token) {
            Ok((200, txt)) => return Ok((saved.access_token, txt)),
            Ok((401, _)) => {
                if let Some(ref rt) = saved.refresh_token {
                    emit(SubmitEvent::Progress {
                        stage: "Refreshing GitHub session...".to_string(),
                    });
                    if let Some(new_tok) = refresh_github_access_token(client_id, rt)? {
                        let (rst, rtxt) = fetch_github_user_profile(&new_tok)?;
                        if rst == 200 {
                            return Ok((new_tok, rtxt));
                        }
                        if rst != 401 {
                            return Err(format!(
                                "Cannot verify refreshed GitHub session (HTTP {}) — please retry",
                                rst
                            ));
                        }
                    }
                }
                clear_saved_github_token();
                clear_saved_github_login_only();
                emit(SubmitEvent::SignedOut);
                emit(SubmitEvent::Progress {
                    stage: "GitHub session expired — starting sign-in...".to_string(),
                });
            }
            Ok((st, _)) => {
                return Err(format!(
                    "GitHub is temporarily unavailable (HTTP {}) — your sign-in was kept, please retry",
                    st
                ));
            }
            Err(e) => {
                return Err(format!("{} — your sign-in was kept, please retry", e));
            }
        }
    }

    let access_token = run_github_device_flow(client_id, cancel, emit)?;
    if cancel.load(Ordering::SeqCst) {
        return Err("Cancelled".to_string());
    }
    let (ust, txt) = fetch_github_user_profile(&access_token)?;
    if ust != 200 {
        if ust == 401 {
            clear_saved_github_token();
            clear_saved_github_login_only();
            emit(SubmitEvent::SignedOut);
        }
        return Err(format!("Cannot read GitHub profile (HTTP {})", ust));
    }
    Ok((access_token, txt))
}

pub(crate) fn fetch_github_user_profile(access_token: &str) -> Result<(u32, String), String> {
    let auth_hdr = format!("Bearer {}", access_token);
    let gh_headers = [
        ("Authorization", auth_hdr.as_str()),
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("Content-Type", "application/json"),
    ];
    let (ust, uraw) = winhttp_request_bytes(
        "GET",
        "https://api.github.com/user",
        &gh_headers,
        None,
        64 * 1024,
        15_000,
    )?;
    Ok((ust, String::from_utf8_lossy(&uraw).into_owned()))
}

pub(crate) fn run_github_sign_in(
    cancel: &AtomicBool,
    emit: &dyn Fn(SubmitEvent),
) -> Result<(String, String, Option<PathBuf>, bool), String> {
    let client_id = effective_github_client_id().ok_or_else(|| {
        "GitHub Sign-In is not configured yet.".to_string()
    })?;
    let access_token = run_github_device_flow(&client_id, cancel, emit)?;
    emit(SubmitEvent::Progress {
        stage: "Loading your GitHub profile & avatar...".to_string(),
    });
    let (ust, user_json_txt) = fetch_github_user_profile(&access_token)?;
    if ust != 200 {
        clear_saved_github_token();
        return Err(format!("Cannot read GitHub profile (HTTP {})", ust));
    }
    let login = json_find_str(&user_json_txt, "login")
        .ok_or_else(|| "Missing GitHub login".to_string())?;
    let gh_name = json_find_str(&user_json_txt, "name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let gh_avatar_url = json_find_str(&user_json_txt, "avatar_url");
    let handle = crate::online_catalog::slugify_author_handle(&login);

    let saved = load_saved_creator_profile();
    let mut avatar_bytes: Option<Vec<u8>> = None;
    let mut is_custom = saved.has_custom_avatar;

    // Prefer an existing live custom DP on origin/catalog when user hasn't picked a fresh local file
    if !(saved.has_custom_avatar && saved.avatar_path.is_some()) {
        let mut fetched_live_dp = false;
        let fresh_cat_url = format!("{}?t={}", CATALOG_JSON_URL, now_epoch_secs());
        if let Ok((200, craw)) = winhttp_request_bytes(
            "GET",
            &fresh_cat_url,
            &[("Cache-Control", "no-cache")],
            None,
            512 * 1024,
            10_000,
        ) {
            let cat_txt = String::from_utf8_lossy(&craw);
            if find_existing_creator_avatar_sha(&cat_txt, &handle).is_some() {
                let live_av_url = format!("{}creators/{}.jpg?t={}", CATALOG_RAW_PREFIX, handle, now_epoch_secs());
                if let Ok((200, raw_av)) =
                    winhttp_request_bytes("GET", &live_av_url, &[], None, 512 * 1024, 10_000)
                {
                    let tmp_dl = app_data_dir()
                        .join("CatalogCache")
                        .join(format!("live_av_dl_{}.img", now_epoch_secs()));
                    if fs::write(&tmp_dl, &raw_av).is_ok() {
                        if let Ok(converted) = prepare_avatar_jpeg_bytes(&tmp_dl) {
                            avatar_bytes = Some(converted);
                            is_custom = true;
                            fetched_live_dp = true;
                        }
                        let _ = fs::remove_file(&tmp_dl);
                    }
                }
            }
        }
        if !fetched_live_dp {
            if let Some(ref gh_av) = gh_avatar_url {
                let sep = if gh_av.contains('?') { '&' } else { '?' };
                let av_req_url = format!("{}{}s=128", gh_av, sep);
                if let Ok((200, raw_av)) =
                    winhttp_request_bytes("GET", &av_req_url, &[], None, 512 * 1024, 10_000)
                {
                    let tmp_dl = app_data_dir()
                        .join("CatalogCache")
                        .join(format!("gh_av_dl_{}.img", now_epoch_secs()));
                    if fs::write(&tmp_dl, &raw_av).is_ok() {
                        if let Ok(converted) = prepare_avatar_jpeg_bytes(&tmp_dl) {
                            avatar_bytes = Some(converted);
                            is_custom = false;
                        }
                        let _ = fs::remove_file(&tmp_dl);
                    }
                }
            }
        }
    }

    let display_name = gh_name.unwrap_or_else(|| login.clone());
    save_creator_profile(
        &display_name,
        Some(&login),
        avatar_bytes.as_deref(),
        Some(is_custom),
    );
    let av_path = creator_avatar_cache_path();
    Ok((
        login,
        display_name,
        if av_path.is_file() { Some(av_path) } else { None },
        is_custom,
    ))
}

fn run_github_device_pr_submission(
    req: &SubmissionRequest,
    cancel: &AtomicBool,
    emit: &dyn Fn(SubmitEvent),
) -> Result<String, String> {
    if !req.agreed_original || !req.agreed_safe || !req.agreed_moderation {
        return Err("Please confirm all 3 rules & copyright checkboxes first".to_string());
    }
    let client_id = effective_github_client_id().ok_or_else(|| {
        "GitHub Device Flow is not configured yet — use Export & Submit on GitHub below"
            .to_string()
    })?;

    // 1. Render preview bytes BEFORE network round-trips so failures show immediately
    emit(SubmitEvent::Progress {
        stage: "Rendering 696×246 card preview...".to_string(),
    });
    let preview_bytes = match &req.custom_preview_path {
        Some(p) => prepare_custom_preview_jpeg_bytes(p)?,
        None => render_skin_preview_jpeg_bytes(&req.bundle.parsed)?,
    };
    if cancel.load(Ordering::SeqCst) {
        return Err("Cancelled".to_string());
    }

    // 2. Reuse saved DPAPI GitHub session (auto-refreshing 8h tokens) or run Device Flow once
    let (access_token, user_json_txt) = ensure_valid_github_token(&client_id, cancel, emit)?;

    let auth_hdr = format!("Bearer {}", access_token);
    let gh_headers = [
        ("Authorization", auth_hdr.as_str()),
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("Content-Type", "application/json"),
    ];

    // 3. Identify submitter login
    emit(SubmitEvent::Progress {
        stage: "Signed in — preparing fork...".to_string(),
    });
    let login = json_find_str(&user_json_txt, "login")
        .ok_or_else(|| "Missing GitHub login".to_string())?;
    let gh_name = json_find_str(&user_json_txt, "name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let gh_avatar_url = json_find_str(&user_json_txt, "avatar_url");
    let author_handle = if req.display_author_name {
        Some(crate::online_catalog::slugify_author_handle(&login)).filter(|h| h != "anonymous")
    } else {
        None
    };

    // Fetch fresh upstream catalog.json early so we can preserve an existing live custom DP when unchanged
    let fresh_cat_url = format!("{}?t={}", CATALOG_JSON_URL, now_epoch_secs());
    let (cst, craw) = winhttp_request_bytes(
        "GET",
        &fresh_cat_url,
        &[("Cache-Control", "no-cache")],
        None,
        512 * 1024,
        15_000,
    )?;
    if cst != 200 {
        return Err(format!("Cannot fetch catalog.json (HTTP {})", cst));
    }
    let catalog_text = String::from_utf8_lossy(&craw).into_owned();
    if catalog_text.contains(&format!("\"id\": \"{}\"", req.skin_id)) {
        return Err(format!(
            "Skin ID '{}' already exists in catalog — choose a unique name",
            req.skin_id
        ));
    }

    let existing_live_avatar_sha = author_handle
        .as_deref()
        .and_then(|h| find_existing_creator_avatar_sha(&catalog_text, h));

    // Prepare optional creator DP:
    // 1. User selected/has a local custom DP -> upload it & sync avatar_sha256 across all their skins.
    // 2. Otherwise if they already have a live DP on origin/catalog -> preserve it (never clobber with GitHub DP).
    // 3. Otherwise (first upload) -> auto-fetch their GitHub profile avatar cleanly into creators/<handle>.jpg.
    let saved_prof = load_saved_creator_profile();
    let mut avatar_upload: Option<(String, Vec<u8>, String)> = None;
    let mut entry_avatar_sha: Option<String> = existing_live_avatar_sha.clone();
    let mut uploaded_custom_flag: Option<bool> = None;
    if let Some(ref handle) = author_handle {
        if let Some(ref custom_ap) = req.custom_avatar_path {
            let bytes = prepare_avatar_jpeg_bytes(custom_ap)?;
            let sha = sha256_bytes(&bytes);
            if existing_live_avatar_sha
                .as_deref()
                .map(|s| s.eq_ignore_ascii_case(&sha))
                .unwrap_or(false)
            {
                entry_avatar_sha = Some(sha);
            } else {
                entry_avatar_sha = Some(sha.clone());
                avatar_upload = Some((handle.clone(), bytes, sha));
            }
            uploaded_custom_flag = Some(saved_prof.has_custom_avatar || custom_ap != &creator_avatar_cache_path());
        } else if existing_live_avatar_sha.is_none() {
            if let Some(ref gh_av) = gh_avatar_url {
                let sep = if gh_av.contains('?') { '&' } else { '?' };
                let av_req_url = format!("{}{}s=128", gh_av, sep);
                let tmp_dl = app_data_dir()
                    .join("CatalogCache")
                    .join(format!("gh_av_dl_{}.img", now_epoch_secs()));
                if let Ok((200, raw_av)) =
                    winhttp_request_bytes("GET", &av_req_url, &[], None, 512 * 1024, 10_000)
                {
                    if fs::write(&tmp_dl, &raw_av).is_ok() {
                        let converted = prepare_avatar_jpeg_bytes(&tmp_dl).ok();
                        let _ = fs::remove_file(&tmp_dl);
                        if let Some(bytes) = converted {
                            let sha = sha256_bytes(&bytes);
                            entry_avatar_sha = Some(sha.clone());
                            avatar_upload = Some((handle.clone(), bytes, sha));
                            uploaded_custom_flag = Some(false);
                        }
                    }
                }
            }
        }
    }

    // Remember creator profile locally so the next submission auto-detects Name + DP
    let effective_author_for_save = if req.display_author_name {
        if !req.author.trim().is_empty() {
            req.author.trim().to_string()
        } else {
            gh_name.clone().unwrap_or_else(|| login.clone())
        }
    } else {
        saved_prof.display_name.clone()
    };
    save_creator_profile(
        &effective_author_for_save,
        Some(&login),
        avatar_upload.as_ref().map(|(_, b, _)| b.as_slice()),
        uploaded_custom_flag,
    );

    // 5. Fork upstream repository if submitter is not upstream owner
    let fork_owner = if login.eq_ignore_ascii_case(UPSTREAM_OWNER) {
        UPSTREAM_OWNER.to_string()
    } else {
        let fork_url = format!(
            "https://api.github.com/repos/{}/{}/forks",
            UPSTREAM_OWNER, UPSTREAM_REPO
        );
        let (fst, _) = winhttp_request_bytes(
            "POST",
            &fork_url,
            &gh_headers,
            Some(b"{\"default_branch_only\":false}"),
            64 * 1024,
            20_000,
        )?;
        if fst != 200 && fst != 202 {
            return Err(format!("Failed to fork catalog repo (HTTP {})", fst));
        }
        // Wait briefly for fork to finish initializing
        let check_url = format!("https://api.github.com/repos/{}/{}", login, UPSTREAM_REPO);
        for _ in 0..10 {
            let (cst, _) =
                winhttp_request_bytes("GET", &check_url, &gh_headers, None, 32 * 1024, 10_000)?;
            if cst == 200 {
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        login.clone()
    };

    // 6. Read upstream `catalog` HEAD commit SHA and current `catalog.json`
    emit(SubmitEvent::Progress {
        stage: "Fetching catalog metadata...".to_string(),
    });
    let ref_url = format!(
        "https://api.github.com/repos/{}/{}/git/ref/heads/{}",
        UPSTREAM_OWNER, UPSTREAM_REPO, UPSTREAM_BRANCH
    );
    let (rst, rraw) = winhttp_request_bytes("GET", &ref_url, &gh_headers, None, 64 * 1024, 15_000)?;
    if rst != 200 {
        return Err(format!("Cannot read catalog branch ref (HTTP {})", rst));
    }
    let base_sha = json_find_str(&String::from_utf8_lossy(&rraw), "sha")
        .ok_or_else(|| "Missing upstream catalog commit SHA".to_string())?;

    // Resolve the exact tree SHA from the commit (GitHub's git/trees requires a tree SHA, not commit SHA)
    let base_commit_url = format!(
        "https://api.github.com/repos/{}/{}/git/commits/{}",
        UPSTREAM_OWNER, UPSTREAM_REPO, base_sha
    );
    let (bcst, bcraw) =
        winhttp_request_bytes("GET", &base_commit_url, &gh_headers, None, 64 * 1024, 15_000)?;
    if bcst != 200 {
        return Err(format!("Cannot read catalog base commit (HTTP {})", bcst));
    }
    let bc_text = String::from_utf8_lossy(&bcraw);
    let base_tree_sha = bc_text
        .find("\"tree\"")
        .and_then(|pos| json_find_str(&bc_text[pos..], "sha"))
        .unwrap_or_else(|| base_sha.clone());

    let mut effective_req = req.clone();
    if effective_req.display_author_name && effective_req.author.trim().is_empty() {
        effective_req.author = gh_name.unwrap_or_else(|| login.clone());
    }
    let entry_json = build_catalog_entry_json_with_creator(
        &effective_req,
        author_handle.as_deref(),
        entry_avatar_sha.as_deref(),
    );
    let mut updated_catalog = insert_entry_into_catalog_json(&catalog_text, &entry_json)?;
    if let (Some(ref handle), Some((_, _, ref new_sha))) = (&author_handle, &avatar_upload) {
        updated_catalog = sync_creator_avatar_sha_in_catalog(&updated_catalog, handle, new_sha);
    }

    // 7. Create blobs on fork
    emit(SubmitEvent::Progress {
        stage: "Uploading skin files & preview...".to_string(),
    });
    let blobs_url = format!(
        "https://api.github.com/repos/{}/{}/git/blobs",
        fork_owner, UPSTREAM_REPO
    );
    let mut tree_entries: Vec<(String, String)> = Vec::new();

    let mut push_blob = |repo_path: String, data: &[u8]| -> Result<(), String> {
        let payload = format!(
            "{{\"content\":\"{}\",\"encoding\":\"base64\"}}",
            base64_encode(data)
        );
        let (bst, braw) = winhttp_request_bytes(
            "POST",
            &blobs_url,
            &gh_headers,
            Some(payload.as_bytes()),
            64 * 1024,
            25_000,
        )?;
        if bst != 201 {
            return Err(format!("Upload failed for {} (HTTP {})", repo_path, bst));
        }
        let bsha = json_find_str(&String::from_utf8_lossy(&braw), "sha")
            .ok_or_else(|| format!("Missing blob SHA for {}", repo_path))?;
        tree_entries.push((repo_path, bsha));
        Ok(())
    };

    push_blob(
        format!("skins/{}/skin.ini", req.skin_id),
        &req.bundle.ini_bytes_lf,
    )?;
    push_blob(
        format!("skins/{}/preview.jpg", req.skin_id),
        &preview_bytes,
    )?;
    for a in &req.bundle.assets {
        push_blob(format!("skins/{}/{}", req.skin_id, a.rel_path), &a.bytes)?;
    }
    if let Some((ref handle, ref av_bytes, _)) = avatar_upload {
        push_blob(format!("creators/{}.jpg", handle), av_bytes)?;
    }
    push_blob("catalog.json".to_string(), updated_catalog.as_bytes())?;

    // 8. Create tree + commit + branch on fork
    emit(SubmitEvent::Progress {
        stage: "Creating Pull Request for approval...".to_string(),
    });
    let mut tree_items = String::new();
    for (i, (p, sha)) in tree_entries.iter().enumerate() {
        if i > 0 {
            tree_items.push(',');
        }
        tree_items.push_str(&format!(
            "{{\"path\":\"{}\",\"mode\":\"100644\",\"type\":\"blob\",\"sha\":\"{}\"}}",
            json_escape(p),
            sha
        ));
    }
    let tree_payload = format!(
        "{{\"base_tree\":\"{}\",\"tree\":[{}]}}",
        base_tree_sha, tree_items
    );
    let trees_url = format!(
        "https://api.github.com/repos/{}/{}/git/trees",
        fork_owner, UPSTREAM_REPO
    );
    let (tst, traw) = winhttp_request_bytes(
        "POST",
        &trees_url,
        &gh_headers,
        Some(tree_payload.as_bytes()),
        64 * 1024,
        20_000,
    )?;
    if tst != 201 {
        return Err(format!("Failed to create git tree (HTTP {})", tst));
    }
    let tree_sha = json_find_str(&String::from_utf8_lossy(&traw), "sha")
        .ok_or_else(|| "Missing git tree SHA".to_string())?;

    let commit_msg = format!("feat(catalog): submit skin {}", req.name.trim());
    let commit_payload = format!(
        "{{\"message\":\"{}\",\"tree\":\"{}\",\"parents\":[\"{}\"]}}",
        json_escape(&commit_msg),
        tree_sha,
        base_sha
    );
    let commits_url = format!(
        "https://api.github.com/repos/{}/{}/git/commits",
        fork_owner, UPSTREAM_REPO
    );
    let (cmst, cmraw) = winhttp_request_bytes(
        "POST",
        &commits_url,
        &gh_headers,
        Some(commit_payload.as_bytes()),
        64 * 1024,
        20_000,
    )?;
    if cmst != 201 {
        return Err(format!("Failed to create commit (HTTP {})", cmst));
    }
    let commit_sha = json_find_str(&String::from_utf8_lossy(&cmraw), "sha")
        .ok_or_else(|| "Missing commit SHA".to_string())?;

    let branch_name = format!("submit-{}-{}", req.skin_id, now_epoch_secs());
    let refs_url = format!(
        "https://api.github.com/repos/{}/{}/git/refs",
        fork_owner, UPSTREAM_REPO
    );
    let ref_payload = format!(
        "{{\"ref\":\"refs/heads/{}\",\"sha\":\"{}\"}}",
        branch_name, commit_sha
    );
    let (brst, _) = winhttp_request_bytes(
        "POST",
        &refs_url,
        &gh_headers,
        Some(ref_payload.as_bytes()),
        64 * 1024,
        15_000,
    )?;
    if brst != 201 {
        return Err(format!("Failed to create branch (HTTP {})", brst));
    }

    // 9. Open Pull Request against upstream `catalog`
    let display_author = if req.display_author_name && !req.author.trim().is_empty() {
        req.author.trim().to_string()
    } else {
        "Anonymous".to_string()
    };
    let pr_title = format!("Skin Submission: {} ({})", req.name.trim(), req.category);
    let pr_body = format!(
        "## In-App Skin Submission\n\n- **Skin ID:** `{}`\n- **Name:** {}\n- **Displayed Author:** {} (Display name: `{}`)\n- **Category:** {}\n- **Description:** {}\n- **Submitted via:** AutumnDeck v{} by @{}\n\n### Creator Rules & Copyright Agreement\n- [x] Original work or licensed/permitted assets and fonts\n- [x] Safe & clean (no NSFW, executables, scripts, or broken placeholders)\n- [x] Subject to maintainer review and community report/takedown policy\n",
        req.skin_id,
        req.name.trim(),
        display_author,
        if req.display_author_name { "Yes" } else { "Anonymous" },
        req.category,
        req.description.trim(),
        CURRENT_VERSION,
        login
    );
    let head_ref = if fork_owner.eq_ignore_ascii_case(UPSTREAM_OWNER) {
        branch_name
    } else {
        format!("{}:{}", fork_owner, branch_name)
    };
    let pr_payload = format!(
        "{{\"title\":\"{}\",\"head\":\"{}\",\"base\":\"{}\",\"body\":\"{}\"}}",
        json_escape(&pr_title),
        json_escape(&head_ref),
        UPSTREAM_BRANCH,
        json_escape(&pr_body)
    );
    let pulls_url = format!(
        "https://api.github.com/repos/{}/{}/pulls",
        UPSTREAM_OWNER, UPSTREAM_REPO
    );
    let (prst, prraw) = winhttp_request_bytes(
        "POST",
        &pulls_url,
        &gh_headers,
        Some(pr_payload.as_bytes()),
        128 * 1024,
        20_000,
    )?;
    if prst != 201 {
        return Err(format!("Pull Request creation failed (HTTP {})", prst));
    }
    let pr_url = json_find_str(&String::from_utf8_lossy(&prraw), "html_url").unwrap_or_else(|| {
        format!(
            "https://github.com/{}/{}/pulls",
            UPSTREAM_OWNER, UPSTREAM_REPO
        )
    });
    Ok(pr_url)
}

pub(crate) fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("%{:02X}", b));
            }
        }
    }
    out
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn json_find_str(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let mut start = 0usize;
    while let Some(pos) = json[start..].find(&pat) {
        let after = start + pos + pat.len();
        let rest = json[after..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let v = after_colon.trim_start();
            if let Some(inner) = v.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = inner.chars();
                while let Some(c) = chars.next() {
                    if c == '"' {
                        return Some(out);
                    }
                    if c == '\\' {
                        if let Some(esc) = chars.next() {
                            match esc {
                                '"' => out.push('"'),
                                '\\' => out.push('\\'),
                                '/' => out.push('/'),
                                'n' => out.push('\n'),
                                'r' => out.push('\r'),
                                't' => out.push('\t'),
                                _ => out.push(esc),
                            }
                        }
                    } else {
                        out.push(c);
                    }
                }
            }
        }
        start = after;
    }
    None
}

fn json_find_u64(json: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{}\"", key);
    let pos = json.find(&pat)?;
    let rest = json[pos + pat.len()..].trim_start().strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((data.len() + 2) / 3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub fn build_stored_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name_b = name.as_bytes();
        let crc = crc32_ieee(data);
        let sz = data.len() as u32;
        let lfh_off = out.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // stored
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&sz.to_le_bytes());
        central.extend_from_slice(&sz.to_le_bytes());
        central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&lfh_off.to_le_bytes());
        central.extend_from_slice(name_b);
    }
    let cd_off = out.len() as u32;
    let cd_sz = central.len() as u32;
    let cnt = entries.len() as u16;
    out.extend_from_slice(&central);

    // End of central directory
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&cnt.to_le_bytes());
    out.extend_from_slice(&cnt.to_le_bytes());
    out.extend_from_slice(&cd_sz.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Generates a ready-to-edit, fully compliant starter skin folder (`skin.ini` + `assets/`)
/// in `Documents\AutumnDeck-Starter-Skin` (or `dest_override` for tests) so new creators
/// immediately see the exact file structure, Rainmeter syntax, and `[AutumnDeckOptions]` schema.
pub fn create_starter_skin_kit(dest_override: Option<&Path>) -> Result<PathBuf, String> {
    let dir = if let Some(d) = dest_override {
        d.to_path_buf()
    } else {
        let home = std::env::var("USERPROFILE").map_err(|_| "Could not locate user profile folder".to_string())?;
        let docs = PathBuf::from(&home).join("Documents");
        let base = if docs.exists() { docs } else { PathBuf::from(home) };
        base.join("AutumnDeck-Starter-Skin")
    };
    fs::create_dir_all(dir.join("assets"))
        .map_err(|e| format!("Failed to create starter kit folder: {}", e))?;

    let starter_ini = "\
; =============================================================================
; AutumnDeck Community Skin Starter Kit
; =============================================================================
; HOW TO SUBMIT:
;  1. Edit this skin.ini (and put optional .png / .jpg / .ttf / .otf / .inc
;     files inside the assets/ subfolder — max 24 files, <= 2 MB each).
;  2. Do NOT include .exe, .dll, .lua, .bat, .ps1, Measure=Script, RunCommand,
;     ShellExecute, or external http(s) URLs.
;  3. In AutumnDeck -> Custom Skins -> Submit Skin -> Select THIS folder,
;     click 'Test on Desktop' to preview live, and submit!
; =============================================================================

[Rainmeter]
Update=1000
SkinWidth=320
SkinHeight=116

[Metadata]
Name=Starter Glass Clock
Author=Your Name
Information=Clean starter clock template with customizable accent & 24h option.
Version=1.0

[Variables]
AccentColor=124,232,255,255
TextColor=246,250,255,255
MutedColor=196,210,228,220
BgColor=14,20,30,190
BorderColor=255,255,255,60

[AutumnDeckOptions]
; Optional interactive settings users can tweak after installing your skin!
AccentColor=color|Accent Color|7CE8FF
BgColor=color|Card Tint|0E141E

[MeasureTime]
Measure=Time
Format=%H:%M

[MeasureSec]
Measure=Time
Format=:%S

[MeasureDate]
Measure=Time
Format=%A, %d %B

[MeterCard]
Meter=Shape
Shape=Rectangle 4,4,312,108,18 | Fill Color #BgColor# | StrokeWidth 1.2 | Stroke Color #BorderColor#

[MeterAccentBar]
Meter=Shape
Shape=Rectangle 20,22,4,72,2 | Fill Color #AccentColor# | StrokeWidth 0

[MeterTime]
Meter=String
MeasureName=MeasureTime
X=38
Y=16
FontFace=Segoe UI
FontSize=38
FontWeight=600
FontColor=#TextColor#
AntiAlias=1

[MeterSec]
Meter=String
MeasureName=MeasureSec
X=178
Y=30
FontFace=Segoe UI
FontSize=20
FontWeight=400
FontColor=#AccentColor#
AntiAlias=1

[MeterDate]
Meter=String
MeasureName=MeasureDate
X=40
Y=74
FontFace=Segoe UI
FontSize=13
FontWeight=500
FontColor=#MutedColor#
AntiAlias=1
";
    fs::write(dir.join("skin.ini"), starter_ini)
        .map_err(|e| format!("Failed to write starter skin.ini: {}", e))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submission_validation_blocks_unsafe_and_generates_catalog_json() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(slugify_skin_id("Walnut Vinyl Deck!"), "walnut-vinyl-deck");

        let tmp = std::env::temp_dir().join("autumndeck_test_submit_bundle");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("assets")).unwrap();
        fs::write(
            tmp.join("skin.ini"),
            "[Rainmeter]\r\nSkinWidth=280\r\nSkinHeight=100\r\n[Metadata]\r\nName=Test Clock\r\nAuthor=CreatorOne\r\n[mT]\r\nMeasure=Time\r\nFormat=%H:%M\r\n[MeterT]\r\nMeter=String\r\nMeasureName=mT\r\nX=10\r\nY=10\r\nFontSize=28\r\n",
        )
        .unwrap();
        fs::write(tmp.join("assets/bg.png"), b"\x89PNG\r\n\x1a\n12345678").unwrap();

        let bundle = validate_skin_submission_dir(&tmp).expect("clean bundle must validate");
        assert_eq!(bundle.suggested_id, "test-clock");
        assert_eq!(bundle.suggested_author, "CreatorOne");
        assert_eq!(bundle.assets.len(), 1);
        assert!(!bundle.ini_bytes_lf.contains(&b'\r'));

        // Verify anonymous vs display name JSON generation & insertion
        let req_anon = SubmissionRequest {
            bundle: bundle.clone(),
            skin_id: "test-clock".to_string(),
            name: "Test Clock".to_string(),
            author: "CreatorOne".to_string(),
            display_author_name: false,
            category: "Clock".to_string(),
            description: "Minimal test clock".to_string(),
            custom_preview_path: None,
            custom_avatar_path: None,
            agreed_original: true,
            agreed_safe: true,
            agreed_moderation: true,
        };
        let entry = build_catalog_entry_json(&req_anon);
        assert!(entry.contains("\"author\": \"Anonymous\""));
        let cat = "{\n  \"schema\": 2,\n  \"updated\": \"2026-12-25\",\n  \"skins\": [\n  ]\n}\n";
        let merged = insert_entry_into_catalog_json(cat, &entry).unwrap();
        let parsed = crate::online_catalog::parse_skin_catalog_json(&merged).unwrap();
        assert_eq!(parsed.skins.len(), 1);
        assert_eq!(parsed.skins[0].author, "Anonymous");

        // Verify blocked executable rejected
        fs::write(tmp.join("assets/bad.dll"), b"MZ").unwrap();
        assert!(validate_skin_submission_dir(&tmp).is_err());

        // Verify existing creator avatar SHA lookup & cross-entry SHA sync when DP updates
        let two_skin_cat = "{\n  \"schema\": 2,\n  \"updated\": \"2026-12-26\",\n  \"skins\": [\n    {\n      \"id\": \"first-skin\",\n      \"name\": \"First\",\n      \"author\": \"Shreyas\",\n      \"author_handle\": \"shreyas-gh\",\n      \"avatar_url\": \"https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/creators/shreyas-gh.jpg\",\n      \"avatar_sha256\": \"1111111111111111111111111111111111111111111111111111111111111111\",\n      \"preview_url\": \"https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/first-skin/preview.jpg\",\n      \"ini_url\": \"https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/first-skin/skin.ini\",\n      \"sha256\": \"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\"\n    },\n    {\n      \"id\": \"other-skin\",\n      \"name\": \"Other\",\n      \"author\": \"Studio\",\n      \"author_handle\": \"other-gh\",\n      \"avatar_url\": \"https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/creators/other-gh.jpg\",\n      \"avatar_sha256\": \"2222222222222222222222222222222222222222222222222222222222222222\",\n      \"preview_url\": \"https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/other-skin/preview.jpg\",\n      \"ini_url\": \"https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/other-skin/skin.ini\",\n      \"sha256\": \"BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB\"\n    }\n  ]\n}\n";
        assert_eq!(
            find_existing_creator_avatar_sha(two_skin_cat, "shreyas-gh").as_deref(),
            Some("1111111111111111111111111111111111111111111111111111111111111111")
        );
        let synced = sync_creator_avatar_sha_in_catalog(
            two_skin_cat,
            "shreyas-gh",
            "9999999999999999999999999999999999999999999999999999999999999999",
        );
        assert!(synced.contains("9999999999999999999999999999999999999999999999999999999999999999"));
        assert!(synced.contains("2222222222222222222222222222222222222222222222222222222222222222"));

        // Verify DPAPI per-user encryption round-trip for GitHub OAuth session tokens
        let sample_tok = b"gho_sample_token_roundtrip_123456";
        let enc = dpapi_protect(sample_tok).expect("DPAPI protect must succeed on Windows");
        assert_ne!(enc.as_slice(), sample_tok);
        let dec = dpapi_unprotect(&enc).expect("DPAPI unprotect must succeed on Windows");
        assert_eq!(dec.as_slice(), sample_tok);

        // Verify legacy raw token & new access_token + refresh_token session format round-trip
        let leg = parse_github_session_payload("gho_legacy_token").expect("parse legacy token");
        assert_eq!(leg.access_token, "gho_legacy_token");
        assert_eq!(leg.refresh_token, None);
        let packed = format_github_session_payload("ghu_new_access", Some("ghr_new_refresh"));
        let parsed_sess = parse_github_session_payload(&packed).expect("parse refresh session");
        assert_eq!(parsed_sess.access_token, "ghu_new_access");
        assert_eq!(parsed_sess.refresh_token.as_deref(), Some("ghr_new_refresh"));
        assert!(parse_github_session_payload("   \n  ").is_none());

        // Verify stored zip header
        let z = build_stored_zip(&[("a.txt".to_string(), b"ok".to_vec())]);
        assert!(z.starts_with(b"PK\x03\x04"));

        // Verify Starter Skin Kit creates a valid bundle immediately accepted by the validator
        let kit_dir = std::env::temp_dir().join("autumndeck_test_starter_kit");
        let _ = fs::remove_dir_all(&kit_dir);
        let created = create_starter_skin_kit(Some(&kit_dir)).expect("starter kit must create");
        assert!(created.join("skin.ini").exists());
        assert!(created.join("assets").is_dir());
        let kit_bundle =
            validate_skin_submission_dir(&created).expect("starter kit must validate cleanly");
        assert_eq!(kit_bundle.suggested_id, "starter-glass-clock");
        let _ = fs::remove_dir_all(&kit_dir);

        let _ = fs::remove_dir_all(&tmp);
    }
}
