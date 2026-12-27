//! GitHub-hosted Online Community Wallpapers Catalog (`Shreyas123g/AutumnDeck-Wallpapers`, `main`)
//! + GitHub Releases Zero-Bloat Media CDN (4K Static Images & Live `.mp4`/`.webm` Loops)
//! + Local Disk Cache (`%APPDATA%\AutumnDeck\OnlineWallpapers\`)
//! + In-App GitHub Device Flow PR + Release Asset Submitter.
//!
//! Zero external crates: uses WinHTTP, WIC JPEG encoding, Windows Shell/MF thumbnails, SHA-256
//! verification, and reuses the deployed `autumndeck-ratings` Cloudflare Worker (`wp-<id>` keys).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    IWICImagingFactory, WICBitmapEncoderNoCache, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::catalog_submit::{
    base64_encode, creator_avatar_cache_path, effective_github_client_id, ensure_valid_github_token,
    json_escape, json_find_str, load_saved_creator_profile, now_epoch_secs,
    prepare_avatar_jpeg_bytes, run_github_sign_in, save_creator_profile, slugify_skin_id,
    SubmitEvent,
};
use crate::config::{app_data_dir, to_wide};
use crate::declarative_skin::is_safe_skin_id;
use crate::online_catalog::{
    effective_ratings_api_base, parse_ratings_and_installs_json, slugify_author_handle, SkinRating,
};
use crate::updater::{
    is_newer_version, sha256_bytes, sha256_file, winhttp_download_file, winhttp_get_small_bytes,
    winhttp_request_bytes, CURRENT_VERSION,
};

pub const WP_REPO_OWNER: &str = "Shreyas123g";
pub const WP_REPO_NAME: &str = "AutumnDeck-Wallpapers";
pub const WP_REPO_BRANCH: &str = "main";

pub const WP_RAW_PREFIX: &str =
    "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck-Wallpapers/main/";
pub const WP_RELEASES_PREFIX: &str =
    "https://github.com/Shreyas123g/AutumnDeck-Wallpapers/releases/download/";
pub const WP_CATALOG_JSON_URL: &str =
    "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck-Wallpapers/main/wallpapers.json";
pub const WP_REPORT_URL: &str =
    "https://github.com/Shreyas123g/AutumnDeck-Wallpapers/issues/new?title=Wallpaper+Report";

pub const WP_CATEGORIES: [&str; 6] = [
    "Nature",
    "Minimal",
    "AMOLED",
    "Anime",
    "Sci-Fi",
    "Abstract",
];

pub const MAX_IMAGE_UPLOAD_BYTES: u64 = 12 * 1024 * 1024; // 12 MB
pub const MAX_VIDEO_UPLOAD_BYTES: u64 = 40 * 1024 * 1024; // 40 MB
pub const WP_PREVIEW_W: u32 = 696;
pub const WP_PREVIEW_H: u32 = 392;

const MAX_WP_JSON_BYTES: usize = 512 * 1024;
const MAX_WP_PREVIEW_BYTES: u64 = 2 * 1024 * 1024;
const HTTP_TIMEOUT_MS: i32 = 15_000;
const MEDIA_DL_TIMEOUT_MS: i32 = 90_000;
const MEDIA_UPLOAD_TIMEOUT_MS: i32 = 120_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallpaperMediaKind {
    Image,
    Video,
}

impl WallpaperMediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Image => "STATIC",
            Self::Video => "LIVE MP4",
        }
    }
}

#[derive(Clone, Debug)]
pub struct OnlineWallpaper {
    pub id: String,
    pub name: String,
    pub author: String,
    pub author_handle: String,
    pub avatar_url: Option<String>,
    pub avatar_sha256: Option<String>,
    pub kind: WallpaperMediaKind,
    pub category: String,
    #[allow(dead_code)]
    pub description: String,
    pub resolution: String,
    pub file_ext: String,
    pub file_size: u64,
    pub preview_url: String,
    pub preview_sha256: String,
    pub media_url: String,
    pub media_sha256: String,
    pub source_url: Option<String>,
    #[allow(dead_code)]
    pub min_version: String,
}

impl OnlineWallpaper {
    /// Ratings Worker key (`wp-<id>` fits `^[a-z0-9][a-z0-9-]{1,62}[a-z0-9]$`).
    pub fn rating_key(&self) -> String {
        let raw = format!("wp-{}", self.id.to_ascii_lowercase());
        if raw.len() <= 60 {
            raw
        } else {
            raw[..60].trim_end_matches('-').to_string()
        }
    }

    pub fn local_media_path(&self) -> PathBuf {
        online_wallpapers_dir().join(format!("{}.{}", self.id, self.file_ext))
    }

    /// Cached desktop wallpaper path created by `cache_wallpaper_locally()` when applied.
    pub fn cached_media_path(&self) -> PathBuf {
        crate::config::wallpapers_cache_dir().join(format!("{}.{}", self.id, self.file_ext))
    }

    /// Returns true if `active_path` refers to this online wallpaper either directly inside
    /// `OnlineWallpapers\<id>.<ext>` or via its cached copy inside `wallpapers\<id>.<ext>`.
    pub fn matches_active_path(&self, active_path: &str) -> bool {
        let norm = |s: &str| s.trim().replace('/', "\\").to_ascii_lowercase();
        let active = norm(active_path);
        if active.is_empty() {
            return false;
        }
        active == norm(&self.local_media_path().to_string_lossy())
            || active == norm(&self.cached_media_path().to_string_lossy())
    }

    pub fn is_installed(&self) -> bool {
        let p = self.local_media_path();
        fs::metadata(&p).map(|m| m.is_file() && m.len() >= 1024).unwrap_or(false)
    }

    pub fn size_label(&self) -> String {
        format_bytes_compact(self.file_size)
    }
}

pub fn format_bytes_compact(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

pub fn online_wallpapers_dir() -> PathBuf {
    app_data_dir().join("OnlineWallpapers")
}

pub fn wp_catalog_cache_dir() -> PathBuf {
    app_data_dir().join("WallpaperCatalogCache")
}

fn url_encode_q(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("%{:02X}", b));
            }
        }
    }
    out
}

pub fn report_url_for_wallpaper(wp_id: Option<&str>, wp_name: Option<&str>) -> String {
    match (wp_id, wp_name) {
        (Some(id), Some(name)) if !id.trim().is_empty() => {
            let title = format!("Wallpaper Report: {} ({})", name.trim(), id.trim());
            let body = format!(
                "Wallpaper ID: {}\nWallpaper Name: {}\n\nReason (broken / copyright / NSFW / other):\n",
                id.trim(),
                name.trim()
            );
            format!(
                "https://github.com/{}/{}/issues/new?title={}&body={}",
                WP_REPO_OWNER,
                WP_REPO_NAME,
                url_encode_q(&title),
                url_encode_q(&body)
            )
        }
        _ => WP_REPORT_URL.to_string(),
    }
}

fn anonymous_voter_hash() -> String {
    let comp = std::env::var("COMPUTERNAME").unwrap_or_default();
    let user = std::env::var("USERNAME").unwrap_or_default();
    let seed = format!("autumndeck-rate-v1:{}:{}", comp, user);
    sha256_bytes(seed.as_bytes()).to_ascii_lowercase()
}

fn wp_my_ratings_file(cache_dir: &Path) -> PathBuf {
    cache_dir.join("my_wp_ratings.txt")
}

fn load_local_wp_ratings(cache_dir: &Path) -> HashMap<String, u8> {
    let mut out = HashMap::new();
    let Ok(txt) = fs::read_to_string(wp_my_ratings_file(cache_dir)) else {
        return out;
    };
    for line in txt.lines() {
        if let Some((id, st)) = line.split_once('=') {
            let id = id.trim().to_ascii_lowercase();
            if let Ok(stars) = st.trim().parse::<u8>() {
                if is_safe_skin_id(&id) && (1..=5).contains(&stars) {
                    out.insert(id, stars);
                }
            }
        }
    }
    out
}

fn save_local_wp_ratings(cache_dir: &Path, map: &HashMap<String, SkinRating>) {
    let _ = fs::create_dir_all(cache_dir);
    let mut lines: Vec<String> = map
        .iter()
        .filter(|(_, r)| (1..=5).contains(&r.my_stars))
        .map(|(k, r)| format!("{}={}", k, r.my_stars))
        .collect();
    lines.sort();
    let _ = fs::write(wp_my_ratings_file(cache_dir), lines.join("\n"));
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_allowed_raw_url(url: &str) -> bool {
    url.starts_with(WP_RAW_PREFIX)
        && !url.contains("..")
        && !url.contains('\\')
        && !url.contains('?')
        && !url.contains('#')
        && url.len() < 400
}

fn is_allowed_media_url(url: &str) -> bool {
    (url.starts_with(WP_RELEASES_PREFIX) || url.starts_with(WP_RAW_PREFIX))
        && !url.contains("..")
        && !url.contains('\\')
        && !url.contains('?')
        && !url.contains('#')
        && url.len() < 512
}

pub fn is_allowed_source_url(url: &str) -> bool {
    let t = url.trim();
    t.starts_with("https://")
        && t.len() >= 12
        && t.len() <= 320
        && !t.bytes().any(|b| b <= 0x20 || b == b'"' || b == b'<' || b == b'>' || b == b'\\')
}

fn is_allowed_media_ext(ext: &str) -> Option<WallpaperMediaKind> {
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "webp" => Some(WallpaperMediaKind::Image),
        "mp4" | "webm" => Some(WallpaperMediaKind::Video),
        _ => None,
    }
}

// ============================================================================
// Minimal Safe JSON Parser (Zero External Crates)
// ============================================================================

#[derive(Debug)]
enum JVal {
    Null,
    #[allow(dead_code)]
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
}

impl JVal {
    fn get(&self, key: &str) -> Option<&JVal> {
        if let JVal::Obj(pairs) = self {
            for (k, v) in pairs {
                if k == key {
                    return Some(v);
                }
            }
        }
        None
    }
    fn as_str(&self) -> Option<&str> {
        if let JVal::Str(s) = self { Some(s.as_str()) } else { None }
    }
    fn as_u64(&self) -> Option<u64> {
        if let JVal::Num(n) = self {
            if *n >= 0.0 && n.is_finite() { Some(*n as u64) } else { None }
        } else {
            None
        }
    }
    fn as_arr(&self) -> Option<&[JVal]> {
        if let JVal::Arr(a) = self { Some(a.as_slice()) } else { None }
    }
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self { b: s.as_bytes(), i: 0 }
    }
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn parse_val(&mut self, depth: u8) -> Option<JVal> {
        if depth > 16 {
            return None;
        }
        self.skip_ws();
        let &ch = self.b.get(self.i)?;
        match ch {
            b'"' => self.parse_str().map(JVal::Str),
            b'{' => self.parse_obj(depth + 1),
            b'[' => self.parse_arr(depth + 1),
            b't' => {
                if self.b.get(self.i..self.i + 4) == Some(b"true") {
                    self.i += 4;
                    Some(JVal::Bool(true))
                } else {
                    None
                }
            }
            b'f' => {
                if self.b.get(self.i..self.i + 5) == Some(b"false") {
                    self.i += 5;
                    Some(JVal::Bool(false))
                } else {
                    None
                }
            }
            b'n' => {
                if self.b.get(self.i..self.i + 4) == Some(b"null") {
                    self.i += 4;
                    Some(JVal::Null)
                } else {
                    None
                }
            }
            b'-' | b'0'..=b'9' => self.parse_num().map(JVal::Num),
            _ => None,
        }
    }
    fn parse_str(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' {
                return Some(out);
            }
            if c == b'\\' {
                let esc = *self.b.get(self.i)?;
                self.i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                        self.i += 4;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return None,
                }
            } else if c < 0x80 {
                out.push(c as char);
            } else {
                let start = self.i - 1;
                while self.i < self.b.len() && (self.b[self.i] & 0xC0) == 0x80 {
                    self.i += 1;
                }
                out.push_str(std::str::from_utf8(&self.b[start..self.i]).ok()?);
            }
        }
        None
    }
    fn parse_num(&mut self) -> Option<f64> {
        let start = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.b.len()
            && matches!(self.b[self.i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[start..self.i]).ok()?.parse::<f64>().ok()
    }
    fn parse_arr(&mut self, depth: u8) -> Option<JVal> {
        self.i += 1;
        let mut out = Vec::new();
        self.skip_ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Some(JVal::Arr(out));
        }
        loop {
            out.push(self.parse_val(depth)?);
            self.skip_ws();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(JVal::Arr(out));
                }
                _ => return None,
            }
        }
    }
    fn parse_obj(&mut self, depth: u8) -> Option<JVal> {
        self.i += 1;
        let mut out = Vec::new();
        self.skip_ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Some(JVal::Obj(out));
        }
        loop {
            self.skip_ws();
            let k = self.parse_str()?;
            self.skip_ws();
            if self.b.get(self.i) != Some(&b':') {
                return None;
            }
            self.i += 1;
            let v = self.parse_val(depth)?;
            out.push((k, v));
            self.skip_ws();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(JVal::Obj(out));
                }
                _ => return None,
            }
        }
    }
}

pub fn parse_wallpapers_catalog_json(
    json: &str,
    client_version: &str,
) -> Result<Vec<OnlineWallpaper>, String> {
    let mut p = JsonParser::new(json);
    let root = p
        .parse_val(0)
        .ok_or_else(|| "Invalid wallpapers.json format".to_string())?;
    let schema = root.get("schema").and_then(|v| v.as_u64()).unwrap_or(0);
    if schema != 1 {
        return Err(format!("Unsupported wallpaper catalog schema {}", schema));
    }
    let arr = root
        .get("wallpapers")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Missing wallpapers array".to_string())?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in arr {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else { continue };
        if !is_safe_skin_id(id) || !seen.insert(id.to_string()) {
            continue;
        }
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else { continue };
        let Some(file_ext_raw) = item.get("file_ext").and_then(|v| v.as_str()) else { continue };
        let file_ext = file_ext_raw.trim().trim_start_matches('.').to_ascii_lowercase();
        let Some(ext_kind) = is_allowed_media_ext(&file_ext) else { continue };
        let kind = match item.get("kind").and_then(|v| v.as_str()) {
            Some("video") => WallpaperMediaKind::Video,
            Some("image") => WallpaperMediaKind::Image,
            _ => ext_kind,
        };
        if kind != ext_kind {
            continue;
        }
        let Some(preview_url) = item.get("preview_url").and_then(|v| v.as_str()) else { continue };
        let Some(preview_sha256) = item.get("preview_sha256").and_then(|v| v.as_str()) else { continue };
        let Some(media_url) = item.get("media_url").and_then(|v| v.as_str()) else { continue };
        let Some(media_sha256) = item.get("media_sha256").and_then(|v| v.as_str()) else { continue };

        if !is_allowed_raw_url(preview_url)
            || !is_valid_sha256_hex(preview_sha256)
            || !is_allowed_media_url(media_url)
            || !is_valid_sha256_hex(media_sha256)
        {
            continue;
        }

        let min_version = item
            .get("min_version")
            .and_then(|v| v.as_str())
            .unwrap_or("2.2.9")
            .to_string();
        if is_newer_version(client_version, &min_version) {
            continue;
        }

        let author = item
            .get("author")
            .and_then(|v| v.as_str())
            .unwrap_or("Community")
            .trim()
            .to_string();
        let author_handle = item
            .get("author_handle")
            .and_then(|v| v.as_str())
            .map(slugify_author_handle)
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| slugify_author_handle(&author));

        let (avatar_url, avatar_sha256) = match (
            item.get("avatar_url").and_then(|v| v.as_str()),
            item.get("avatar_sha256").and_then(|v| v.as_str()),
        ) {
            (Some(u), Some(sh)) if is_allowed_raw_url(u) && is_valid_sha256_hex(sh) => {
                (Some(u.to_string()), Some(sh.to_ascii_uppercase()))
            }
            _ => (None, None),
        };

        let category = item
            .get("category")
            .and_then(|v| v.as_str())
            .unwrap_or("Nature")
            .trim()
            .to_string();
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let resolution = item
            .get("resolution")
            .and_then(|v| v.as_str())
            .unwrap_or("HD")
            .trim()
            .to_string();
        let file_size = item.get("file_size").and_then(|v| v.as_u64()).unwrap_or(0);
        let source_url = item
            .get("source_url")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| is_allowed_source_url(s));

        out.push(OnlineWallpaper {
            id: id.to_string(),
            name: name.trim().to_string(),
            author,
            author_handle,
            avatar_url,
            avatar_sha256,
            kind,
            category,
            description,
            resolution,
            file_ext,
            file_size,
            preview_url: preview_url.to_string(),
            preview_sha256: preview_sha256.to_ascii_uppercase(),
            media_url: media_url.to_string(),
            media_sha256: media_sha256.to_ascii_uppercase(),
            source_url,
            min_version,
        });
    }
    Ok(out)
}

// ============================================================================
// Background OnlineWallpaperManager (Fetch, Cache, Download, Rate)
// ============================================================================

enum WpCmd {
    FetchCatalog { force: bool, hwnd: usize, msg_id: u32 },
    DownloadMedia { wp: OnlineWallpaper, hwnd: usize, msg_id: u32 },
    SubmitRating { wp_id: String, rating_key: String, stars: u8, hwnd: usize, msg_id: u32 },
}

enum WpEvent {
    CatalogLoaded { items: Vec<OnlineWallpaper>, from_cache: bool, notice: Option<String> },
    PreviewReady { wp_id: String, path: PathBuf },
    AvatarReady { handle: String, path: PathBuf },
    DownloadProgress { wp_id: String, pct: u8 },
    DownloadDone { wp_id: String, name: String, path: PathBuf, kind: WallpaperMediaKind },
    DownloadFailed { wp_id: String, error: String },
    RatingsSynced(HashMap<String, (f32, u32, u32)>),
    CatalogError(String),
}

pub struct OnlineWallpaperManager {
    pub wallpapers: Vec<OnlineWallpaper>,
    pub preview_paths: HashMap<String, PathBuf>,
    pub avatar_paths: HashMap<String, PathBuf>,
    pub ratings: HashMap<String, SkinRating>,
    pub loading: bool,
    pub downloading_id: Option<String>,
    pub download_pct: u8,
    pub status_banner: Option<String>,
    pub status_is_error: bool,
    pub last_error: Option<String>,
    pub fetched_once: bool,
    cmd_tx: Option<Sender<WpCmd>>,
    ev_rx: Option<Receiver<WpEvent>>,
}

impl OnlineWallpaperManager {
    pub fn new() -> Self {
        let cache_dir = wp_catalog_cache_dir();
        let mut ratings = HashMap::new();
        for (id, my_stars) in load_local_wp_ratings(&cache_dir) {
            ratings.insert(
                id,
                SkinRating {
                    avg: my_stars as f32,
                    count: 0,
                    installs: 0,
                    my_stars,
                },
            );
        }
        Self {
            wallpapers: Vec::new(),
            preview_paths: HashMap::new(),
            avatar_paths: HashMap::new(),
            ratings,
            loading: false,
            downloading_id: None,
            download_pct: 0,
            status_banner: None,
            status_is_error: false,
            last_error: None,
            fetched_once: false,
            cmd_tx: None,
            ev_rx: None,
        }
    }

    pub fn rating_for(&self, wp_id: &str) -> SkinRating {
        self.ratings
            .get(&wp_id.to_ascii_lowercase())
            .copied()
            .unwrap_or_default()
    }

    pub fn preview_path_for(&self, wp_id: &str) -> Option<&PathBuf> {
        self.preview_paths.get(wp_id)
    }

    pub fn avatar_path_for(&self, handle: &str) -> Option<&PathBuf> {
        self.avatar_paths.get(&slugify_author_handle(handle))
    }

    fn ensure_worker(&mut self) {
        if self.cmd_tx.is_some() {
            return;
        }
        let (ctx, crx) = mpsc::channel::<WpCmd>();
        let (etx, erx) = mpsc::channel::<WpEvent>();
        let _ = std::thread::Builder::new()
            .name("autumn-wp-catalog".to_string())
            .spawn(move || wp_catalog_worker_loop(crx, etx));
        self.cmd_tx = Some(ctx);
        self.ev_rx = Some(erx);
    }

    pub fn refresh_if_needed(&mut self, hwnd: HWND, msg_id: u32) {
        if self.fetched_once || self.loading {
            return;
        }
        self.force_refresh(hwnd, msg_id);
    }

    pub fn force_refresh(&mut self, hwnd: HWND, msg_id: u32) {
        self.ensure_worker();
        self.loading = true;
        self.last_error = None;
        self.status_is_error = false;
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(WpCmd::FetchCatalog {
                force: true,
                hwnd: hwnd.0 as usize,
                msg_id,
            });
        }
    }

    pub fn download_wallpaper(&mut self, wp: OnlineWallpaper, hwnd: HWND, msg_id: u32) {
        if self.downloading_id.is_some() {
            return;
        }
        self.ensure_worker();
        self.downloading_id = Some(wp.id.clone());
        self.download_pct = 1;
        self.status_banner = Some(format!("Downloading {}...", wp.name));
        self.status_is_error = false;
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(WpCmd::DownloadMedia {
                wp,
                hwnd: hwnd.0 as usize,
                msg_id,
            });
        }
    }

    pub fn rate_wallpaper(&mut self, wp: &OnlineWallpaper, stars: u8, hwnd: HWND, msg_id: u32) {
        let stars = stars.clamp(1, 5);
        let key = wp.id.to_ascii_lowercase();
        let entry = self.ratings.entry(key).or_default();
        entry.my_stars = stars;
        save_local_wp_ratings(&wp_catalog_cache_dir(), &self.ratings);
        self.ensure_worker();
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(WpCmd::SubmitRating {
                wp_id: wp.id.clone(),
                rating_key: wp.rating_key(),
                stars,
                hwnd: hwnd.0 as usize,
                msg_id,
            });
        }
    }

    pub fn delete_local_wallpaper(&mut self, wp: &OnlineWallpaper) -> bool {
        let p = wp.local_media_path();
        if p.is_file() && fs::remove_file(&p).is_ok() {
            self.status_banner = Some(format!("Removed local cache for {}", wp.name));
            self.status_is_error = false;
            true
        } else {
            false
        }
    }

    /// Returns `(ui_changed, Option<(wp_id, name, local_path, kind)>, newly_ready_thumb_paths)`.
    pub fn poll(
        &mut self,
    ) -> (
        bool,
        Option<(String, String, PathBuf, WallpaperMediaKind)>,
        Vec<PathBuf>,
    ) {
        let mut changed = false;
        let mut downloaded = None;
        let mut new_thumbs = Vec::new();
        let Some(ref rx) = self.ev_rx else {
            return (false, None, new_thumbs);
        };
        while let Ok(ev) = rx.try_recv() {
            changed = true;
            match ev {
                WpEvent::CatalogLoaded { items, from_cache, notice } => {
                    self.wallpapers = items;
                    self.loading = false;
                    self.fetched_once = true;
                    self.last_error = None;
                    if let Some(n) = notice {
                        self.status_banner = Some(n);
                        self.status_is_error = false;
                    } else if from_cache && self.wallpapers.is_empty() {
                        self.status_banner = Some("Offline — connect to browse wallpapers".to_string());
                        self.status_is_error = false;
                    }
                }
                WpEvent::PreviewReady { wp_id, path } => {
                    self.preview_paths.insert(wp_id, path.clone());
                    new_thumbs.push(path);
                }
                WpEvent::AvatarReady { handle, path } => {
                    self.avatar_paths.insert(handle, path.clone());
                    new_thumbs.push(path);
                }
                WpEvent::DownloadProgress { wp_id, pct } => {
                    if self.downloading_id.as_deref() == Some(wp_id.as_str()) {
                        self.download_pct = pct;
                    }
                }
                WpEvent::DownloadDone { wp_id, name, path, kind } => {
                    self.downloading_id = None;
                    self.download_pct = 0;
                    self.status_banner = Some(format!("Applied {}", name));
                    self.status_is_error = false;
                    let ent = self.ratings.entry(wp_id.to_ascii_lowercase()).or_default();
                    if ent.installs == 0 {
                        ent.installs = 1;
                    }
                    downloaded = Some((wp_id, name, path, kind));
                }
                WpEvent::DownloadFailed { wp_id, error } => {
                    if self.downloading_id.as_deref() == Some(wp_id.as_str()) {
                        self.downloading_id = None;
                        self.download_pct = 0;
                    }
                    self.status_banner = Some(error);
                    self.status_is_error = true;
                }
                WpEvent::RatingsSynced(map) => {
                    for (raw_key, (avg, count, installs)) in map {
                        // Ratings worker stores wallpapers under `wp-<id>`
                        if let Some(wp_id) = raw_key.strip_prefix("wp-") {
                            let ent = self.ratings.entry(wp_id.to_string()).or_default();
                            ent.avg = avg;
                            ent.count = count;
                            ent.installs = installs;
                        }
                    }
                }
                WpEvent::CatalogError(err) => {
                    self.loading = false;
                    self.fetched_once = true;
                    self.last_error = Some(err.clone());
                    self.status_banner = Some(err);
                    self.status_is_error = true;
                }
            }
        }
        (changed, downloaded, new_thumbs)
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

fn wp_catalog_worker_loop(rx: Receiver<WpCmd>, tx: Sender<WpEvent>) {
    let cache_dir = wp_catalog_cache_dir();
    let previews_dir = cache_dir.join("previews");
    let avatars_dir = cache_dir.join("avatars");
    let json_cache = cache_dir.join("wallpapers.json");
    let _ = fs::create_dir_all(&previews_dir);
    let _ = fs::create_dir_all(&avatars_dir);

    while let Ok(cmd) = rx.recv() {
        match cmd {
            WpCmd::FetchCatalog { force, hwnd, msg_id } => {
                let mut notice: Option<String> = None;
                let mut from_cache = false;
                let mut raw_json: Option<String> = None;

                let cache_fresh = !force
                    && fs::metadata(&json_cache)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| SystemTime::now().duration_since(t).ok())
                        .map(|age| age < Duration::from_secs(300))
                        .unwrap_or(false);

                if cache_fresh {
                    if let Ok(s) = fs::read_to_string(&json_cache) {
                        raw_json = Some(s);
                        from_cache = true;
                    }
                }
                if raw_json.is_none() {
                    let bust = format!("{}?t={}", WP_CATALOG_JSON_URL, now_epoch_secs());
                    match winhttp_get_small_bytes(&bust, MAX_WP_JSON_BYTES, HTTP_TIMEOUT_MS) {
                        Ok((200, bytes)) => {
                            let txt = String::from_utf8_lossy(&bytes).into_owned();
                            let _ = fs::write(&json_cache, &txt);
                            raw_json = Some(txt);
                        }
                        Ok((404, _)) => {
                            // Brand-new repo not initialized yet — treat cleanly as 0 wallpapers!
                            raw_json = Some(
                                "{\"schema\":1,\"updated\":\"\",\"wallpapers\":[]}".to_string(),
                            );
                            notice = Some("Repo ready — initialize in DevConsole or submit first!".into());
                        }
                        Ok((st, _)) => {
                            if let Ok(cached) = fs::read_to_string(&json_cache) {
                                raw_json = Some(cached);
                                from_cache = true;
                            } else {
                                let _ = tx.send(WpEvent::CatalogError(format!(
                                    "Wallpapers catalog HTTP {}",
                                    st
                                )));
                                notify_hwnd(hwnd, msg_id);
                                continue;
                            }
                        }
                        Err(e) => {
                            if let Ok(cached) = fs::read_to_string(&json_cache) {
                                raw_json = Some(cached);
                                from_cache = true;
                            } else {
                                let _ = tx.send(WpEvent::CatalogError(e));
                                notify_hwnd(hwnd, msg_id);
                                continue;
                            }
                        }
                    }
                }

                let json_str = raw_json.unwrap_or_default();
                match parse_wallpapers_catalog_json(&json_str, CURRENT_VERSION) {
                    Ok(items) => {
                        let items_clone = items.clone();
                        let _ = tx.send(WpEvent::CatalogLoaded {
                            items,
                            from_cache,
                            notice,
                        });
                        notify_hwnd(hwnd, msg_id);

                        // Sync live Cloudflare ratings & download counts (`wp-*`)
                        if let Some(base) = effective_ratings_api_base() {
                            let url = format!("{}/ratings", base);
                            if let Ok((200, bytes)) = winhttp_get_small_bytes(&url, 256 * 1024, 8000) {
                                let map = parse_ratings_and_installs_json(&String::from_utf8_lossy(&bytes));
                                if !map.is_empty() {
                                    let _ = tx.send(WpEvent::RatingsSynced(map));
                                    notify_hwnd(hwnd, msg_id);
                                }
                            }
                        }

                        // Download & verify preview thumbnails + creator avatars in background
                        let mut seen_av = HashSet::new();
                        for wp in &items_clone {
                            let p_path = previews_dir.join(format!("{}.jpg", wp.id));
                            let need_dl = match fs::metadata(&p_path) {
                                Ok(m) if m.len() >= 16 && m.len() <= MAX_WP_PREVIEW_BYTES => {
                                    sha256_file(&p_path)
                                        .map(|h| !h.eq_ignore_ascii_case(&wp.preview_sha256))
                                        .unwrap_or(true)
                                }
                                _ => true,
                            };
                            if !need_dl {
                                let _ = tx.send(WpEvent::PreviewReady {
                                    wp_id: wp.id.clone(),
                                    path: p_path,
                                });
                                notify_hwnd(hwnd, msg_id);
                            } else if let Ok((200, bytes)) = winhttp_get_small_bytes(
                                &wp.preview_url,
                                MAX_WP_PREVIEW_BYTES as usize,
                                HTTP_TIMEOUT_MS,
                            ) {
                                if sha256_bytes(&bytes).eq_ignore_ascii_case(&wp.preview_sha256)
                                    && fs::write(&p_path, &bytes).is_ok()
                                {
                                    let _ = tx.send(WpEvent::PreviewReady {
                                        wp_id: wp.id.clone(),
                                        path: p_path,
                                    });
                                    notify_hwnd(hwnd, msg_id);
                                }
                            }

                            if let (Some(ref au), Some(ref asha)) = (&wp.avatar_url, &wp.avatar_sha256) {
                                if seen_av.insert(wp.author_handle.clone()) {
                                    let a_path = avatars_dir.join(format!("{}.jpg", wp.author_handle));
                                    let need_av = sha256_file(&a_path)
                                        .map(|h| !h.eq_ignore_ascii_case(asha))
                                        .unwrap_or(true);
                                    if !need_av {
                                        let _ = tx.send(WpEvent::AvatarReady {
                                            handle: wp.author_handle.clone(),
                                            path: a_path,
                                        });
                                        notify_hwnd(hwnd, msg_id);
                                    } else if let Ok((200, bytes)) =
                                        winhttp_get_small_bytes(au, 256 * 1024, HTTP_TIMEOUT_MS)
                                    {
                                        if sha256_bytes(&bytes).eq_ignore_ascii_case(asha)
                                            && fs::write(&a_path, &bytes).is_ok()
                                        {
                                            let _ = tx.send(WpEvent::AvatarReady {
                                                handle: wp.author_handle.clone(),
                                                path: a_path,
                                            });
                                            notify_hwnd(hwnd, msg_id);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(WpEvent::CatalogError(err));
                        notify_hwnd(hwnd, msg_id);
                    }
                }
            }
            WpCmd::DownloadMedia { wp, hwnd, msg_id } => {
                let dest = wp.local_media_path();
                if let Some(parent) = dest.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let already_ok = dest.is_file()
                    && sha256_file(&dest)
                        .map(|h| h.eq_ignore_ascii_case(&wp.media_sha256))
                        .unwrap_or(false);

                let dl_res = if already_ok {
                    Ok(())
                } else {
                    let tmp = dest.with_extension("dl");
                    let _ = fs::remove_file(&tmp);
                    match winhttp_download_file(&wp.media_url, &tmp, MEDIA_DL_TIMEOUT_MS, |pct| {
                        let _ = tx.send(WpEvent::DownloadProgress {
                            wp_id: wp.id.clone(),
                            pct,
                        });
                        notify_hwnd(hwnd, msg_id);
                    }) {
                        Ok(_) => match sha256_file(&tmp) {
                            Ok(got) if got.eq_ignore_ascii_case(&wp.media_sha256) => {
                                let _ = fs::remove_file(&dest);
                                fs::rename(&tmp, &dest)
                                    .map_err(|e| format!("Could not save wallpaper: {}", e))
                            }
                            Ok(_) => {
                                let _ = fs::remove_file(&tmp);
                                Err("Checksum mismatch — download rejected for safety".to_string())
                            }
                            Err(e) => {
                                let _ = fs::remove_file(&tmp);
                                Err(e)
                            }
                        },
                        Err(e) => {
                            let _ = fs::remove_file(&tmp);
                            Err(e)
                        }
                    }
                };

                match dl_res {
                    Ok(()) => {
                        // Record unique-PC install count in Cloudflare Ratings Worker
                        if let Some(base) = effective_ratings_api_base() {
                            let url = format!("{}/install", base);
                            let body = format!(
                                "{{\"skin_id\":\"{}\",\"voter\":\"{}\"}}",
                                json_escape(&wp.rating_key()),
                                anonymous_voter_hash()
                            );
                            let _ = winhttp_request_bytes(
                                "POST",
                                &url,
                                &[("Content-Type", "application/json")],
                                Some(body.as_bytes()),
                                16 * 1024,
                                8000,
                            );
                        }
                        let _ = tx.send(WpEvent::DownloadDone {
                            wp_id: wp.id,
                            name: wp.name,
                            path: dest,
                            kind: wp.kind,
                        });
                    }
                    Err(err) => {
                        let _ = tx.send(WpEvent::DownloadFailed {
                            wp_id: wp.id,
                            error: err,
                        });
                    }
                }
                notify_hwnd(hwnd, msg_id);
            }
            WpCmd::SubmitRating { wp_id, rating_key, stars, hwnd, msg_id } => {
                if let Some(base) = effective_ratings_api_base() {
                    let url = format!("{}/rate", base);
                    let body = format!(
                        "{{\"skin_id\":\"{}\",\"stars\":{},\"voter\":\"{}\"}}",
                        json_escape(&rating_key),
                        stars,
                        anonymous_voter_hash()
                    );
                    if let Ok((200, _)) = winhttp_request_bytes(
                        "POST",
                        &url,
                        &[("Content-Type", "application/json")],
                        Some(body.as_bytes()),
                        16 * 1024,
                        8000,
                    ) {
                        let sum_url = format!("{}/ratings", base);
                        if let Ok((200, bytes)) = winhttp_get_small_bytes(&sum_url, 256 * 1024, 8000) {
                            let map = parse_ratings_and_installs_json(&String::from_utf8_lossy(&bytes));
                            if !map.is_empty() {
                                let _ = tx.send(WpEvent::RatingsSynced(map));
                                notify_hwnd(hwnd, msg_id);
                            }
                        }
                    }
                }
                let _ = wp_id;
            }
        }
    }
}

// ============================================================================
// Wallpaper Submission Validator + Preview Baking + GitHub Releases PR Flow
// ============================================================================

#[derive(Clone, Debug)]
pub struct ValidatedWallpaperSubmission {
    pub source_path: PathBuf,
    pub kind: WallpaperMediaKind,
    pub file_ext: String,
    pub file_size: u64,
    pub resolution: String,
    pub media_sha256: String,
    pub suggested_id: String,
    pub suggested_name: String,
    pub preview_jpeg: Vec<u8>,
    pub preview_sha256: String,
    pub preview_temp_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct WallpaperSubmissionRequest {
    pub validated: ValidatedWallpaperSubmission,
    pub wp_id: String,
    pub name: String,
    pub author: String,
    pub display_author_name: bool,
    pub category: String,
    #[allow(dead_code)]
    pub description: String,
    pub source_url: String,
    pub custom_avatar_path: Option<PathBuf>,
    pub agreed_original: bool,
    pub agreed_safe: bool,
    pub agreed_moderation: bool,
}

fn check_media_magic(ext: &str, head: &[u8]) -> Result<WallpaperMediaKind, String> {
    match ext {
        "jpg" | "jpeg" => {
            if head.len() >= 3 && head[0] == 0xFF && head[1] == 0xD8 && head[2] == 0xFF {
                Ok(WallpaperMediaKind::Image)
            } else {
                Err("File does not have a valid JPEG header".to_string())
            }
        }
        "png" => {
            if head.len() >= 8 && &head[0..8] == b"\x89PNG\r\n\x1a\n" {
                Ok(WallpaperMediaKind::Image)
            } else {
                Err("File does not have a valid PNG header".to_string())
            }
        }
        "webp" => {
            if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
                Ok(WallpaperMediaKind::Image)
            } else {
                Err("File does not have a valid WebP header".to_string())
            }
        }
        "mp4" => {
            if head.len() >= 12 && &head[4..8] == b"ftyp" {
                Ok(WallpaperMediaKind::Video)
            } else {
                Err("File does not have a valid MP4 (ftyp) header".to_string())
            }
        }
        "webm" => {
            if head.len() >= 4 && head[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
                Ok(WallpaperMediaKind::Video)
            } else {
                Err("File does not have a valid WebM header".to_string())
            }
        }
        _ => Err("Unsupported format — pick JPG, PNG, WebP, MP4, or WebM".to_string()),
    }
}

fn probe_image_dimensions_wic(path: &Path) -> Option<(u32, u32)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> Option<(u32, u32)> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let wide = to_wide(&path.to_string_lossy());
            let dec = wic
                .CreateDecoderFromFilename(
                    windows::core::PCWSTR(wide.as_ptr()),
                    None,
                    windows::Win32::Foundation::GENERIC_READ,
                    WICDecodeMetadataCacheOnLoad,
                )
                .ok()?;
            let frame = dec.GetFrame(0).ok()?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h).ok()?;
            if w > 0 && h > 0 { Some((w, h)) } else { None }
        })();
        CoUninitialize();
        res
    }
}

fn encode_bgra_to_jpeg_bytes(w: u32, h: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    if bgra.len() < (w * h * 4) as usize {
        return Err("Invalid thumbnail pixel buffer".to_string());
    }
    // Convert top-down BGRA -> 24bpp BGR for WIC JPEG encoder
    let stride = (w as usize) * 3;
    let mut bgr = vec![0u8; stride * (h as usize)];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let si = (y * (w as usize) + x) * 4;
            let di = y * stride + x * 3;
            bgr[di] = bgra[si];
            bgr[di + 1] = bgra[si + 1];
            bgr[di + 2] = bgra[si + 2];
        }
    }

    let tmp_jpg = wp_catalog_cache_dir().join(format!("wp_preview_enc_{}.jpg", now_epoch_secs()));
    let _ = fs::create_dir_all(wp_catalog_cache_dir());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let encode_res = (|| -> Result<(), String> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| "WIC unavailable".to_string())?;
            let stream = wic.CreateStream().map_err(|_| "WIC stream failed".to_string())?;
            let wide = to_wide(&tmp_jpg.to_string_lossy());
            stream
                .InitializeFromFilename(
                    windows::core::PCWSTR(wide.as_ptr()),
                    windows::Win32::Foundation::GENERIC_WRITE.0,
                )
                .map_err(|_| "Cannot open preview JPEG stream".to_string())?;
            let enc = wic
                .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
                .map_err(|_| "WIC JPEG encoder failed".to_string())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)
                .map_err(|_| "WIC encoder init failed".to_string())?;
            let mut frame = None;
            enc.CreateNewFrame(&mut frame, std::ptr::null_mut())
                .map_err(|_| "WIC frame create failed".to_string())?;
            let frame = frame.ok_or_else(|| "Empty WIC frame".to_string())?;
            frame.Initialize(None).map_err(|_| "WIC frame init failed".to_string())?;
            frame.SetSize(w, h).map_err(|_| "WIC frame size failed".to_string())?;
            let mut fmt = GUID_WICPixelFormat24bppBGR;
            frame
                .SetPixelFormat(&mut fmt)
                .map_err(|_| "WIC pixel format failed".to_string())?;
            frame
                .WritePixels(h, stride as u32, &bgr)
                .map_err(|_| "WIC write pixels failed".to_string())?;
            frame.Commit().map_err(|_| "WIC frame commit failed".to_string())?;
            enc.Commit().map_err(|_| "WIC encode commit failed".to_string())?;
            Ok(())
        })();
        CoUninitialize();
        encode_res?;
    }
    let bytes = fs::read(&tmp_jpg).map_err(|e| format!("Read preview JPEG failed: {}", e))?;
    let _ = fs::remove_file(&tmp_jpg);
    Ok(bytes)
}

pub fn validate_wallpaper_file(path: &Path) -> Result<ValidatedWallpaperSubmission, String> {
    if !path.is_file() {
        return Err("Selected file does not exist".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let expected_kind = is_allowed_media_ext(&ext)
        .ok_or_else(|| "Unsupported file — choose JPG, PNG, WebP, MP4, or WebM".to_string())?;
    let meta = fs::metadata(path).map_err(|e| format!("Cannot read file metadata: {}", e))?;
    let file_size = meta.len();
    if file_size < 1024 {
        return Err("File is too small to be a valid wallpaper".to_string());
    }
    let cap = match expected_kind {
        WallpaperMediaKind::Image => MAX_IMAGE_UPLOAD_BYTES,
        WallpaperMediaKind::Video => MAX_VIDEO_UPLOAD_BYTES,
    };
    if file_size > cap {
        return Err(format!(
            "File is {} — max allowed is {} for {}",
            format_bytes_compact(file_size),
            format_bytes_compact(cap),
            if expected_kind == WallpaperMediaKind::Video {
                "live videos"
            } else {
                "images"
            }
        ));
    }

    // Read header magic bytes
    let mut head = [0u8; 16];
    {
        use std::io::Read;
        let mut f = fs::File::open(path).map_err(|e| format!("Cannot open file: {}", e))?;
        let n = f.read(&mut head).map_err(|e| format!("Cannot read header: {}", e))?;
        let kind = check_media_magic(&ext, &head[..n])?;
        if kind != expected_kind {
            return Err("File extension does not match file header".to_string());
        }
    }

    let resolution = if expected_kind == WallpaperMediaKind::Image {
        if let Some((w, h)) = probe_image_dimensions_wic(path) {
            if w < 1280 || h < 720 {
                return Err(format!(
                    "Image is {}×{} — minimum wallpaper resolution is 1280×720 (HD)",
                    w, h
                ));
            }
            format!("{}x{}", w, h)
        } else {
            "HD".to_string()
        }
    } else {
        "Video Loop".to_string()
    };

    // Bake crisp 696x392 16:9 preview JPEG using Windows WIC / Shell video thumbnail extractor!
    let bgra = crate::video_wallpaper::decode_wallpaper_thumbnail_bgra(
        &path.to_string_lossy(),
        WP_PREVIEW_W,
        WP_PREVIEW_H,
    )
    .ok_or_else(|| {
        "Could not generate preview thumbnail from this file (ensure valid image or H.264 MP4)"
            .to_string()
    })?;
    let preview_jpeg = encode_bgra_to_jpeg_bytes(WP_PREVIEW_W, WP_PREVIEW_H, &bgra)?;
    let preview_sha256 = sha256_bytes(&preview_jpeg);

    let cache_dir = wp_catalog_cache_dir();
    let _ = fs::create_dir_all(&cache_dir);
    let preview_temp_path = cache_dir.join(format!("submit_wp_preview_{}.jpg", now_epoch_secs()));
    let _ = fs::write(&preview_temp_path, &preview_jpeg);

    let media_sha256 = sha256_file(path)?;
    let raw_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper");
    let suggested_name: String = raw_stem
        .replace(['_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(36)
        .collect();
    let suggested_id = slugify_skin_id(if suggested_name.is_empty() {
        "wallpaper"
    } else {
        &suggested_name
    });

    Ok(ValidatedWallpaperSubmission {
        source_path: path.to_path_buf(),
        kind: expected_kind,
        file_ext: ext,
        file_size,
        resolution,
        media_sha256,
        suggested_id,
        suggested_name: if suggested_name.is_empty() {
            "My Wallpaper".to_string()
        } else {
            suggested_name
        },
        preview_jpeg,
        preview_sha256,
        preview_temp_path,
    })
}

pub fn build_wallpaper_entry_json(
    req: &WallpaperSubmissionRequest,
    author_handle: Option<&str>,
    avatar_sha256: Option<&str>,
    media_url: &str,
) -> String {
    let author = if req.display_author_name && !req.author.trim().is_empty() {
        req.author.trim()
    } else {
        "Anonymous"
    };
    let handle = author_handle
        .map(slugify_author_handle)
        .filter(|h| h != "anonymous");
    let av_lines = match (&handle, avatar_sha256) {
        (Some(h), Some(sh)) if is_valid_sha256_hex(sh) => format!(
            "      \"author_handle\": \"{}\",\n      \"avatar_url\": \"{}creators/{}.jpg\",\n      \"avatar_sha256\": \"{}\",\n",
            json_escape(h),
            WP_RAW_PREFIX,
            json_escape(h),
            sh.to_ascii_uppercase()
        ),
        (Some(h), _) => format!("      \"author_handle\": \"{}\",\n", json_escape(h)),
        _ => String::new(),
    };
    let src_line = if is_allowed_source_url(&req.source_url) {
        format!(
            "      \"source_url\": \"{}\",\n",
            json_escape(req.source_url.trim())
        )
    } else {
        String::new()
    };
    format!(
        "    {{\n\
         \x20     \"id\": \"{}\",\n\
         \x20     \"name\": \"{}\",\n\
         \x20     \"author\": \"{}\",\n\
         {}\
         \x20     \"kind\": \"{}\",\n\
         \x20     \"category\": \"{}\",\n\
         \x20     \"description\": \"{}\",\n\
         {}\
         \x20     \"resolution\": \"{}\",\n\
         \x20     \"file_ext\": \"{}\",\n\
         \x20     \"file_size\": {},\n\
         \x20     \"preview_url\": \"{}wallpapers/{}/preview.jpg\",\n\
         \x20     \"preview_sha256\": \"{}\",\n\
         \x20     \"media_url\": \"{}\",\n\
         \x20     \"media_sha256\": \"{}\",\n\
         \x20     \"min_version\": \"{}\"\n\
         \x20   }}",
        json_escape(&req.wp_id),
        json_escape(req.name.trim()),
        json_escape(author),
        av_lines,
        req.validated.kind.as_str(),
        json_escape(req.category.trim()),
        json_escape(req.description.trim()),
        src_line,
        json_escape(&req.validated.resolution),
        json_escape(&req.validated.file_ext),
        req.validated.file_size,
        WP_RAW_PREFIX,
        json_escape(&req.wp_id),
        req.validated.preview_sha256,
        json_escape(media_url),
        req.validated.media_sha256,
        CURRENT_VERSION,
    )
}

pub fn insert_entry_into_wallpapers_json(
    existing_json: &str,
    entry_json: &str,
) -> Result<String, String> {
    let arr_pos = existing_json
        .find("\"wallpapers\"")
        .ok_or_else(|| "wallpapers.json missing \"wallpapers\" array".to_string())?;
    let open_br = existing_json[arr_pos..]
        .find('[')
        .map(|p| arr_pos + p)
        .ok_or_else(|| "wallpapers.json missing '['".to_string())?;
    let close_br = existing_json
        .rfind(']')
        .ok_or_else(|| "wallpapers.json missing ']'".to_string())?;
    if close_br <= open_br {
        return Err("Malformed wallpapers.json array".to_string());
    }
    let inside = existing_json[open_br + 1..close_br].trim();
    let sep = if inside.is_empty() { "\n" } else { ",\n" };
    let mut out = String::with_capacity(existing_json.len() + entry_json.len() + 16);
    if inside.is_empty() {
        out.push_str(&existing_json[..open_br + 1]);
        out.push_str(sep);
        out.push_str(entry_json);
        out.push_str("\n  ");
        out.push_str(&existing_json[close_br..]);
    } else {
        out.push_str(existing_json[..close_br].trim_end());
        out.push_str(sep);
        out.push_str(entry_json);
        out.push_str("\n  ");
        out.push_str(&existing_json[close_br..]);
    }
    Ok(out)
}

enum WpSubmitJob {
    Submit(WallpaperSubmissionRequest),
    SignIn,
}

pub struct WallpaperSubmitWorker {
    tx: Option<Sender<(WpSubmitJob, Arc<AtomicBool>, usize, u32)>>,
    rx: Option<Receiver<SubmitEvent>>,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl WallpaperSubmitWorker {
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
        let (req_tx, req_rx) = mpsc::channel::<(WpSubmitJob, Arc<AtomicBool>, usize, u32)>();
        let (ev_tx, ev_rx) = mpsc::channel::<SubmitEvent>();
        let _ = std::thread::Builder::new()
            .name("autumn-wp-submit".to_string())
            .spawn(move || {
                while let Ok((job, cancel, hwnd_raw, msg_id)) = req_rx.recv() {
                    let emit = |ev: SubmitEvent| {
                        let _ = ev_tx.send(ev);
                        notify_hwnd(hwnd_raw, msg_id);
                    };
                    match job {
                        WpSubmitJob::Submit(req) => {
                            match run_wallpaper_github_submission(&req, &cancel, &emit) {
                                Ok(pr_url) => emit(SubmitEvent::Submitted {
                                    pr_url,
                                    skin_id: req.wp_id,
                                }),
                                Err(message) => {
                                    if !cancel.load(Ordering::SeqCst) {
                                        emit(SubmitEvent::Error { message });
                                    }
                                }
                            }
                        }
                        WpSubmitJob::SignIn => match run_github_sign_in(&cancel, &emit) {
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

    pub fn start(&mut self, req: WallpaperSubmissionRequest, hwnd: HWND, msg_id: u32) {
        self.cancel();
        self.ensure_thread();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        if let Some(ref tx) = self.tx {
            let _ = tx.send((WpSubmitJob::Submit(req), cancel, hwnd.0 as usize, msg_id));
        }
    }

    pub fn start_sign_in(&mut self, hwnd: HWND, msg_id: u32) {
        self.cancel();
        self.ensure_thread();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        if let Some(ref tx) = self.tx {
            let _ = tx.send((WpSubmitJob::SignIn, cancel, hwnd.0 as usize, msg_id));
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

fn json_find_u64(json: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{}\"", key);
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let end = after.bytes().take_while(|b| b.is_ascii_digit()).count();
    if end == 0 {
        return None;
    }
    after[..end].parse::<u64>().ok()
}

fn run_wallpaper_github_submission(
    req: &WallpaperSubmissionRequest,
    cancel: &AtomicBool,
    emit: &dyn Fn(SubmitEvent),
) -> Result<String, String> {
    if !req.agreed_original || !req.agreed_safe || !req.agreed_moderation {
        return Err("Please confirm all 3 rules & copyright checkboxes first".to_string());
    }
    if !is_safe_skin_id(&req.wp_id) {
        return Err("Invalid wallpaper ID — use letters and numbers".to_string());
    }
    let client_id = effective_github_client_id()
        .ok_or_else(|| "GitHub Device Flow Client ID is not configured".to_string())?;

    // 1. Reuse saved DPAPI GitHub session (auto-refreshing 8h tokens) or run Device Flow once
    let (access_token, user_json_txt) = ensure_valid_github_token(&client_id, cancel, emit)?;

    let auth_hdr = format!("Bearer {}", access_token);
    let gh_headers = [
        ("Authorization", auth_hdr.as_str()),
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("Content-Type", "application/json"),
    ];

    // 2. Identify GitHub profile
    emit(SubmitEvent::Progress {
        stage: "Signed in — checking wallpapers catalog...".to_string(),
    });
    let login = json_find_str(&user_json_txt, "login")
        .ok_or_else(|| "Missing GitHub login".to_string())?;
    let gh_name = json_find_str(&user_json_txt, "name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let gh_avatar_url = json_find_str(&user_json_txt, "avatar_url");
    let author_handle = if req.display_author_name {
        Some(slugify_author_handle(&login)).filter(|h| h != "anonymous")
    } else {
        None
    };

    // 3. Fetch fresh upstream wallpapers.json
    let fresh_url = format!("{}?t={}", WP_CATALOG_JSON_URL, now_epoch_secs());
    let (cst, craw) = winhttp_request_bytes(
        "GET",
        &fresh_url,
        &[("Cache-Control", "no-cache")],
        None,
        MAX_WP_JSON_BYTES,
        HTTP_TIMEOUT_MS,
    )?;
    if cst == 404 {
        return Err(
            "AutumnDeck-Wallpapers repo is empty — click 'Initialize Repo' in AutumnDevConsole first!"
                .to_string(),
        );
    }
    if cst != 200 {
        return Err(format!("Cannot fetch wallpapers.json (HTTP {})", cst));
    }
    let catalog_text = String::from_utf8_lossy(&craw).into_owned();
    if catalog_text.contains(&format!("\"id\": \"{}\"", req.wp_id)) {
        return Err(format!(
            "Wallpaper ID '{}' already exists — choose a unique title",
            req.wp_id
        ));
    }

    // 4. Prepare creator DP (custom or GitHub avatar)
    let saved_prof = load_saved_creator_profile();
    let mut avatar_upload: Option<(String, Vec<u8>, String)> = None;
    let mut entry_avatar_sha: Option<String> = None;
    let mut uploaded_custom_flag: Option<bool> = None;
    if let Some(ref handle) = author_handle {
        if let Some(ref custom_ap) = req.custom_avatar_path {
            if let Ok(bytes) = prepare_avatar_jpeg_bytes(custom_ap) {
                let sha = sha256_bytes(&bytes);
                entry_avatar_sha = Some(sha.clone());
                avatar_upload = Some((handle.clone(), bytes, sha));
                uploaded_custom_flag =
                    Some(saved_prof.has_custom_avatar || custom_ap != &creator_avatar_cache_path());
            }
        } else if let Some(ref gh_av) = gh_avatar_url {
            let sep = if gh_av.contains('?') { '&' } else { '?' };
            let av_req_url = format!("{}{}s=128", gh_av, sep);
            let tmp_dl = wp_catalog_cache_dir().join(format!("gh_av_{}.img", now_epoch_secs()));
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
    let effective_author = if req.display_author_name {
        if !req.author.trim().is_empty() {
            req.author.trim().to_string()
        } else {
            gh_name.clone().unwrap_or_else(|| login.clone())
        }
    } else {
        saved_prof.display_name.clone()
    };
    save_creator_profile(
        &effective_author,
        Some(&login),
        avatar_upload.as_ref().map(|(_, b, _)| b.as_slice()),
        uploaded_custom_flag,
    );

    // 5. Fork Shreyas123g/AutumnDeck-Wallpapers if submitter is not owner
    let fork_owner = if login.eq_ignore_ascii_case(WP_REPO_OWNER) {
        WP_REPO_OWNER.to_string()
    } else {
        emit(SubmitEvent::Progress {
            stage: "Preparing fork of AutumnDeck-Wallpapers...".to_string(),
        });
        let fork_url = format!(
            "https://api.github.com/repos/{}/{}/forks",
            WP_REPO_OWNER, WP_REPO_NAME
        );
        let (fst, _) = winhttp_request_bytes(
            "POST",
            &fork_url,
            &gh_headers,
            Some(b"{}"),
            64 * 1024,
            20_000,
        )?;
        if fst != 200 && fst != 202 {
            return Err(format!("Failed to fork wallpapers repo (HTTP {})", fst));
        }
        let check_url = format!("https://api.github.com/repos/{}/{}", login, WP_REPO_NAME);
        for _ in 0..10 {
            let (cst2, _) =
                winhttp_request_bytes("GET", &check_url, &gh_headers, None, 32 * 1024, 10_000)?;
            if cst2 == 200 {
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        login.clone()
    };

    // 6. Upload heavy media (4K Image or MP4 Video) to GitHub Release Asset on submitter's fork!
    //    Zero heavy bytes ever bloat git history — DevConsole verifies SHA-256 & copies to official media-v1 on Approve!
    emit(SubmitEvent::Progress {
        stage: format!(
            "Uploading {} ({}) to GitHub Releases...",
            req.validated.kind.badge(),
            format_bytes_compact(req.validated.file_size)
        ),
    });
    let rel_tag = format!("sub-{}-{}", req.wp_id, now_epoch_secs());
    let rel_create_url = format!(
        "https://api.github.com/repos/{}/{}/releases",
        fork_owner, WP_REPO_NAME
    );
    let rel_payload = format!(
        "{{\"tag_name\":\"{}\",\"name\":\"Submission: {}\",\"body\":\"Staging media asset for AutumnDeck wallpaper PR ({}).\",\"draft\":false,\"prerelease\":true}}",
        json_escape(&rel_tag),
        json_escape(req.name.trim()),
        json_escape(&req.wp_id)
    );
    let (rst_rel, rraw_rel) = winhttp_request_bytes(
        "POST",
        &rel_create_url,
        &gh_headers,
        Some(rel_payload.as_bytes()),
        64 * 1024,
        20_000,
    )?;
    if rst_rel != 201 {
        return Err(format!(
            "Could not create staging release on fork (HTTP {})",
            rst_rel
        ));
    }
    let rel_txt = String::from_utf8_lossy(&rraw_rel);
    let rel_id = json_find_u64(&rel_txt, "id")
        .ok_or_else(|| "Missing GitHub Release ID".to_string())?;

    let media_bytes = fs::read(&req.validated.source_path)
        .map_err(|e| format!("Cannot read wallpaper file: {}", e))?;
    let asset_name = format!("{}.{}", req.wp_id, req.validated.file_ext);
    let upload_url = format!(
        "https://uploads.github.com/repos/{}/{}/releases/{}/assets?name={}",
        fork_owner,
        WP_REPO_NAME,
        rel_id,
        url_encode_q(&asset_name)
    );
    let content_type = match req.validated.file_ext.as_str() {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };
    let upload_headers = [
        ("Authorization", auth_hdr.as_str()),
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("Content-Type", content_type),
    ];
    let (ust_up, uraw_up) = winhttp_request_bytes(
        "POST",
        &upload_url,
        &upload_headers,
        Some(&media_bytes),
        128 * 1024,
        MEDIA_UPLOAD_TIMEOUT_MS,
    )?;
    if ust_up != 201 {
        return Err(format!(
            "Failed to upload wallpaper media asset (HTTP {})",
            ust_up
        ));
    }
    let up_txt = String::from_utf8_lossy(&uraw_up);
    let media_download_url = json_find_str(&up_txt, "browser_download_url")
        .ok_or_else(|| "Missing release asset download URL".to_string())?;

    if cancel.load(Ordering::SeqCst) {
        return Err("Cancelled".to_string());
    }

    // 7. Read upstream `main` commit & tree SHA
    emit(SubmitEvent::Progress {
        stage: "Uploading preview & opening Pull Request...".to_string(),
    });
    let ref_url = format!(
        "https://api.github.com/repos/{}/{}/git/ref/heads/{}",
        WP_REPO_OWNER, WP_REPO_NAME, WP_REPO_BRANCH
    );
    let (rst, rraw) = winhttp_request_bytes("GET", &ref_url, &gh_headers, None, 64 * 1024, 15_000)?;
    if rst != 200 {
        return Err(format!("Cannot read upstream branch ref (HTTP {})", rst));
    }
    let base_sha = json_find_str(&String::from_utf8_lossy(&rraw), "sha")
        .ok_or_else(|| "Missing upstream commit SHA".to_string())?;

    let base_commit_url = format!(
        "https://api.github.com/repos/{}/{}/git/commits/{}",
        WP_REPO_OWNER, WP_REPO_NAME, base_sha
    );
    let (bcst, bcraw) =
        winhttp_request_bytes("GET", &base_commit_url, &gh_headers, None, 64 * 1024, 15_000)?;
    if bcst != 200 {
        return Err(format!("Cannot read base commit (HTTP {})", bcst));
    }
    let bc_text = String::from_utf8_lossy(&bcraw);
    let base_tree_sha = bc_text
        .find("\"tree\"")
        .and_then(|pos| json_find_str(&bc_text[pos..], "sha"))
        .unwrap_or_else(|| base_sha.clone());

    let mut eff_req = req.clone();
    if eff_req.display_author_name && eff_req.author.trim().is_empty() {
        eff_req.author = gh_name.unwrap_or_else(|| login.clone());
    }
    let entry_json = build_wallpaper_entry_json(
        &eff_req,
        author_handle.as_deref(),
        entry_avatar_sha.as_deref(),
        &media_download_url,
    );
    let updated_catalog = insert_entry_into_wallpapers_json(&catalog_text, &entry_json)?;

    // 8. Push ONLY tiny blobs: preview.jpg (~80 KB) + optional avatar (~8 KB) + wallpapers.json
    let blobs_url = format!(
        "https://api.github.com/repos/{}/{}/git/blobs",
        fork_owner, WP_REPO_NAME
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
        format!("wallpapers/{}/preview.jpg", req.wp_id),
        &req.validated.preview_jpeg,
    )?;
    if let Some((ref handle, ref av_bytes, _)) = avatar_upload {
        push_blob(format!("creators/{}.jpg", handle), av_bytes)?;
    }
    push_blob("wallpapers.json".to_string(), updated_catalog.as_bytes())?;

    // 9. Create tree, commit, branch, and Pull Request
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
        fork_owner, WP_REPO_NAME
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

    let commit_msg = format!("feat(wallpapers): submit {} ({})", req.name.trim(), req.validated.kind.badge());
    let commit_payload = format!(
        "{{\"message\":\"{}\",\"tree\":\"{}\",\"parents\":[\"{}\"]}}",
        json_escape(&commit_msg),
        tree_sha,
        base_sha
    );
    let commits_url = format!(
        "https://api.github.com/repos/{}/{}/git/commits",
        fork_owner, WP_REPO_NAME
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

    let branch_name = format!("submit-wp-{}-{}", req.wp_id, now_epoch_secs());
    let refs_url = format!(
        "https://api.github.com/repos/{}/{}/git/refs",
        fork_owner, WP_REPO_NAME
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
        return Err(format!("Failed to create submit branch (HTTP {})", brst));
    }

    let head_spec = if fork_owner.eq_ignore_ascii_case(WP_REPO_OWNER) {
        branch_name
    } else {
        format!("{}:{}", fork_owner, branch_name)
    };
    let pr_title = format!(
        "Wallpaper Submission: {} [{} · {}]",
        req.name.trim(),
        req.validated.kind.badge(),
        req.category.trim()
    );
    let src_md = if is_allowed_source_url(&req.source_url) {
        format!("- **Source / Credit URL:** {}\n", req.source_url.trim())
    } else {
        String::new()
    };
    let pr_body = format!(
        "### AutumnDeck Community Wallpaper Submission\n\
         - **ID:** `{}`\n\
         - **Name:** {}\n\
         - **Type:** {} (`.{}`, {}, {})\n\
         - **Category:** {}\n\
         - **Author:** {}\n\
         - **Description:** {}\n\
         {}\
         - **Staging Media URL:** {}\n\
         - **Media SHA-256:** `{}`\n\n\
         #### Creator Confirmations\n\
         - [x] Original artwork or CC0 / royalty-free license\n\
         - [x] Strictly SFW and safe for all users\n\
         - [x] Agrees to maintainer review & moderation\n",
        req.wp_id,
        req.name.trim(),
        req.validated.kind.badge(),
        req.validated.file_ext,
        req.validated.resolution,
        format_bytes_compact(req.validated.file_size),
        req.category.trim(),
        if eff_req.display_author_name { eff_req.author.trim() } else { "Anonymous" },
        req.description.trim(),
        src_md,
        media_download_url,
        req.validated.media_sha256
    );
    let pr_payload = format!(
        "{{\"title\":\"{}\",\"head\":\"{}\",\"base\":\"{}\",\"body\":\"{}\"}}",
        json_escape(&pr_title),
        json_escape(&head_spec),
        WP_REPO_BRANCH,
        json_escape(&pr_body)
    );
    let prs_url = format!(
        "https://api.github.com/repos/{}/{}/pulls",
        WP_REPO_OWNER, WP_REPO_NAME
    );
    let (prst, prraw) = winhttp_request_bytes(
        "POST",
        &prs_url,
        &gh_headers,
        Some(pr_payload.as_bytes()),
        64 * 1024,
        20_000,
    )?;
    if prst != 201 {
        return Err(format!("Failed to open Pull Request (HTTP {})", prst));
    }
    let pr_url = json_find_str(&String::from_utf8_lossy(&prraw), "html_url")
        .unwrap_or_else(|| format!("https://github.com/{}/{}/pulls", WP_REPO_OWNER, WP_REPO_NAME));
    Ok(pr_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_wallpapers_parser_security_validator_and_json_insert_work() {
        let sha_a = "A".repeat(64);
        let sha_b = "B".repeat(64);
        let sample = format!(
            r#"{{
  "schema": 1,
  "updated": "2026-12-26",
  "wallpapers": [
    {{
      "id": "kyoto-rain-4k",
      "name": "Kyoto Rain 4K",
      "author": "Shreyas",
      "author_handle": "shreyas123g",
      "kind": "video",
      "category": "Nature",
      "description": "Rainy shrine night loop",
      "source_url": "https://www.pexels.com/video/rainy-kyoto-12345/",
      "resolution": "3840x2160",
      "file_ext": "mp4",
      "file_size": 14800000,
      "preview_url": "{raw}wallpapers/kyoto-rain-4k/preview.jpg",
      "preview_sha256": "{sa}",
      "media_url": "{rel}media-v1/kyoto-rain-4k.mp4",
      "media_sha256": "{sb}",
      "min_version": "2.2.9"
    }},
    {{
      "id": "evil-host",
      "name": "Evil",
      "author": "Attacker",
      "kind": "video",
      "category": "Nature",
      "file_ext": "mp4",
      "preview_url": "https://evil.example.com/p.jpg",
      "preview_sha256": "{sa}",
      "media_url": "https://evil.example.com/a.mp4",
      "media_sha256": "{sb}"
    }},
    {{
      "id": "bad-ext",
      "name": "BadExe",
      "author": "Attacker",
      "kind": "video",
      "category": "Nature",
      "file_ext": "exe",
      "preview_url": "{raw}wallpapers/bad-ext/preview.jpg",
      "preview_sha256": "{sa}",
      "media_url": "{rel}media-v1/bad-ext.exe",
      "media_sha256": "{sb}"
    }}
  ]
}}"#,
            raw = WP_RAW_PREFIX,
            rel = WP_RELEASES_PREFIX,
            sa = sha_a,
            sb = sha_b
        );

        let parsed = parse_wallpapers_catalog_json(&sample, "2.2.9").expect("parse wallpapers.json");
        assert_eq!(parsed.len(), 1, "Must accept valid release entry & reject evil host + .exe");
        assert_eq!(parsed[0].id, "kyoto-rain-4k");
        assert_eq!(parsed[0].kind, WallpaperMediaKind::Video);
        assert_eq!(parsed[0].rating_key(), "wp-kyoto-rain-4k");
        assert_eq!(
            parsed[0].source_url.as_deref(),
            Some("https://www.pexels.com/video/rainy-kyoto-12345/")
        );
        assert!(is_allowed_source_url("https://pixabay.com/photos/sunset-123/"));
        assert!(!is_allowed_source_url("javascript:alert(1)"));
        assert!(!is_allowed_source_url("http://insecure.example.com/a"));

        // Empty catalog inserts cleanly
        let empty = "{\n  \"schema\": 1,\n  \"updated\": \"2026-12-26\",\n  \"wallpapers\": [\n  ]\n}\n";
        let inserted = insert_entry_into_wallpapers_json(
            empty,
            "    {\"id\": \"aurora-peaks\"}",
        )
        .expect("insert into empty");
        assert!(inserted.contains("\"id\": \"aurora-peaks\""));

        // Active wallpaper path matching (both OnlineWallpapers\ and cached wallpapers\)
        let wp = &parsed[0];
        let local_p = wp.local_media_path().to_string_lossy().into_owned();
        let cached_p = wp.cached_media_path().to_string_lossy().into_owned();
        assert!(wp.matches_active_path(&local_p));
        assert!(wp.matches_active_path(&cached_p));
        assert!(wp.matches_active_path(&cached_p.replace('\\', "/").to_ascii_uppercase()));
        assert!(!wp.matches_active_path(""));
        assert!(!wp.matches_active_path(r"C:\Users\demo\wallpapers\other-scene.mp4"));

        // Magic byte checks
        assert!(check_media_magic("mp4", b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00").is_ok());
        assert!(check_media_magic("mp4", b"MZ\x90\x00\x03\x00\x00\x00\x04\x00\x00\x00").is_err());
        assert!(check_media_magic("jpg", &[0xFF, 0xD8, 0xFF, 0xE0]).is_ok());
        assert!(check_media_magic("png", b"\x89PNG\r\n\x1a\n").is_ok());
    }
}
