//! GitHub-hosted Online Custom Skins Catalog (`catalog` orphan branch, `schema: 2`)
//! + Local Disk Cache (`%APPDATA%\AutumnDeck\CatalogCache\`)
//! + Verified Install into `%APPDATA%\AutumnDeck\UserSkins\<id>\`.
//!
//! Serves REAL downloadable declarative skins (`skin.ini` + optional PNG/TTF assets), NOT whole
//! desktop suite tweaks. Every download is allowlisted strictly to
//! `https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/` and verified by SHA-256.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config::app_data_dir;
use crate::declarative_skin::{
    invalidate_loaded_skin, is_safe_skin_id, parse_skin_file, user_skin_dir, SkinCompatReport,
};
use crate::updater::{
    is_newer_version, sha256_bytes, winhttp_download_file, winhttp_get_small_bytes,
    winhttp_request_bytes, CURRENT_VERSION,
};

pub const CATALOG_RAW_PREFIX: &str =
    "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/";
pub const CATALOG_JSON_URL: &str =
    "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/catalog.json";
pub const CATALOG_CONTRIBUTING_URL: &str =
    "https://github.com/Shreyas123g/AutumnDeck/blob/catalog/CONTRIBUTING.md";
pub const CATALOG_REPORT_URL: &str =
    "https://github.com/Shreyas123g/AutumnDeck/issues/new?title=Catalog+Report";

/// Optional deployed Cloudflare Ratings Worker base URL (`https://autumndeck-ratings.<subdom>.workers.dev`).
/// Can also be overridden at runtime via `AUTUMNDECK_RATINGS_URL`. When empty, ratings still work
/// locally and persist on disk; once deployed, live community averages sync automatically.
pub const RATINGS_API_BASE: &str = "https://autumndeck-ratings.autumndeck92.workers.dev";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnlineSortMode {
    Featured,
    TopRated,
    Installed,
}

/// Normalizes a creator name / GitHub handle into a safe lowercase slug for folder grouping and
/// `creators/<handle>.jpg` avatar paths.
pub fn slugify_author_handle(raw: &str) -> String {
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
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.len() >= 2 && trimmed != "anonymous" && trimmed != "community" {
        trimmed
    } else {
        "anonymous".to_string()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkinRating {
    pub avg: f32,
    pub count: u32,
    pub installs: u32,
    pub my_stars: u8,
}

pub fn fmt_compact_count(n: u32) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f32 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f32 / 1_000.0)
    } else {
        n.to_string()
    }
}

impl SkinRating {
    pub fn display_avg(&self) -> f32 {
        if self.count > 0 && self.avg > 0.0 {
            self.avg
        } else if self.my_stars > 0 {
            self.my_stars as f32
        } else {
            0.0
        }
    }

    pub fn display_count(&self) -> u32 {
        if self.count > 0 {
            self.count
        } else if self.my_stars > 0 {
            1
        } else {
            0
        }
    }

    pub fn installs_label(&self) -> Option<String> {
        if self.installs == 0 {
            None
        } else {
            Some(format!("↓ {}", fmt_compact_count(self.installs)))
        }
    }

    pub fn badge_label(&self) -> Option<String> {
        let a = self.display_avg();
        let c = self.display_count();
        if a <= 0.0 || c == 0 {
            return None;
        }
        if self.count > 0 {
            Some(format!("★ {:.1} ({})", a, c))
        } else {
            Some(format!("★ {:.1}", a))
        }
    }

    /// Bayesian average score for `★ Top` sorting (weights verified ratings smoothly).
    pub fn sort_score(&self) -> f32 {
        let a = self.display_avg();
        let c = self.display_count() as f32;
        if a <= 0.0 || c <= 0.0 {
            return 0.0;
        }
        (a * c + 3.5 * 2.0) / (c + 2.0)
    }
}

pub fn effective_ratings_api_base() -> Option<String> {
    if let Ok(v) = std::env::var("AUTUMNDECK_RATINGS_URL") {
        let t = v.trim().trim_end_matches('/');
        if t.starts_with("https://") {
            return Some(t.to_string());
        }
    }
    let b = RATINGS_API_BASE.trim().trim_end_matches('/');
    if b.starts_with("https://") {
        Some(b.to_string())
    } else {
        None
    }
}

fn anonymous_voter_hash() -> String {
    let comp = std::env::var("COMPUTERNAME").unwrap_or_default();
    let user = std::env::var("USERNAME").unwrap_or_default();
    let seed = format!("autumndeck-rate-v1:{}:{}", comp, user);
    sha256_bytes(seed.as_bytes()).to_ascii_lowercase()
}

fn my_ratings_file(cache_dir: &Path) -> PathBuf {
    cache_dir.join("my_ratings.txt")
}

fn load_local_my_ratings(cache_dir: &Path) -> HashMap<String, u8> {
    let mut out = HashMap::new();
    let Ok(txt) = fs::read_to_string(my_ratings_file(cache_dir)) else {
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

fn save_local_my_ratings(cache_dir: &Path, map: &HashMap<String, SkinRating>) {
    let _ = fs::create_dir_all(cache_dir);
    let mut lines: Vec<String> = map
        .iter()
        .filter(|(_, r)| (1..=5).contains(&r.my_stars))
        .map(|(k, r)| format!("{}={}", k, r.my_stars))
        .collect();
    lines.sort();
    let _ = fs::write(my_ratings_file(cache_dir), lines.join("\n"));
}

pub fn parse_ratings_summary_json(json: &str) -> HashMap<String, (f32, u32)> {
    parse_ratings_and_installs_json(json)
        .into_iter()
        .filter_map(|(id, (avg, count, _))| if count > 0 { Some((id, (avg, count))) } else { None })
        .collect()
}

pub fn parse_ratings_and_installs_json(json: &str) -> HashMap<String, (f32, u32, u32)> {
    let mut out = HashMap::new();
    let mut p = JsonParser::new(json);
    let Some(root) = p.parse_val(0) else {
        return out;
    };
    let Some(JVal::Obj(entries)) = root.get("ratings") else {
        return out;
    };
    for (skin_id, val) in entries {
        if !is_safe_skin_id(skin_id) {
            continue;
        }
        let avg = match val.get("avg") {
            Some(JVal::Num(n)) if n.is_finite() => (*n as f32).clamp(0.0, 5.0),
            _ => 0.0,
        };
        let count = val.get("count").and_then(|v| v.as_u32()).unwrap_or(0);
        let installs = val.get("installs").and_then(|v| v.as_u32()).unwrap_or(0);
        if count > 0 || installs > 0 {
            out.insert(skin_id.to_ascii_lowercase(), (avg, count, installs));
        }
    }
    out
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("%{:02X}", b));
            }
        }
    }
    out
}

pub fn report_url_for_skin(skin_id: Option<&str>, skin_name: Option<&str>) -> String {
    match (skin_id, skin_name) {
        (Some(id), Some(name)) if !id.trim().is_empty() => {
            let title = format!("Catalog Report: {} ({})", name.trim(), id.trim());
            let body = format!(
                "Skin ID: {}\nSkin Name: {}\n\nReason (broken / copyright / inappropriate / other):\n",
                id.trim(),
                name.trim()
            );
            format!(
                "https://github.com/Shreyas123g/AutumnDeck/issues/new?title={}&body={}",
                url_encode_query(&title),
                url_encode_query(&body)
            )
        }
        _ => CATALOG_REPORT_URL.to_string(),
    }
}

/// Returns `true` if `skin` is already installed locally and its `skin.ini` or any asset differs
/// from the SHA-256 checksums declared in `catalog.json`.
pub fn skin_update_available_at(dest_dir: &Path, skin: &OnlineSkin) -> bool {
    let ini_path = dest_dir.join("skin.ini");
    let Ok(ini_bytes) = fs::read(&ini_path) else {
        return false;
    };
    if !sha256_bytes(&ini_bytes).eq_ignore_ascii_case(&skin.sha256) {
        return true;
    }
    for asset in &skin.assets {
        if !is_safe_asset_rel_path(&asset.path) {
            continue;
        }
        let mut out_path = dest_dir.to_path_buf();
        for seg in asset.path.replace('\\', "/").split('/') {
            out_path.push(seg);
        }
        let ok = fs::read(&out_path)
            .map(|b| sha256_bytes(&b).eq_ignore_ascii_case(&asset.sha256))
            .unwrap_or(false);
        if !ok {
            return true;
        }
    }
    false
}

const CATALOG_CACHE_TTL_SECS: u64 = 6 * 3600;
const MAX_CATALOG_JSON_BYTES: usize = 512 * 1024;
const MAX_SKIN_FILE_BYTES: usize = 2 * 1024 * 1024;
const MAX_PREVIEW_BYTES: u64 = 2 * 1024 * 1024;
const HTTP_TIMEOUT_MS: i32 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineSkinAsset {
    pub path: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineSkin {
    pub id: String,
    pub name: String,
    pub author: String,
    pub author_handle: String,
    pub avatar_url: String,
    pub avatar_sha256: String,
    pub category: String,
    pub description: String,
    pub min_version: String,
    pub tags: Vec<String>,
    pub preview_url: String,
    pub ini_url: String,
    pub sha256: String,
    pub assets: Vec<OnlineSkinAsset>,
    pub plus_only: bool,
    pub source_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSkinCatalog {
    pub schema: u32,
    pub updated: String,
    pub skins: Vec<OnlineSkin>,
}

/// Strictly enforces that catalog fetches ONLY come from our official `catalog` orphan branch.
pub fn is_allowed_catalog_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(CATALOG_RAW_PREFIX) else {
        return false;
    };
    if rest.is_empty()
        || rest.contains("..")
        || rest.contains('\\')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
        || rest.bytes().any(|b| b.is_ascii_control() || b == b' ')
    {
        return false;
    }
    true
}

fn is_safe_asset_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.len() > 128 || rel.starts_with('/') || rel.contains(':') {
        return false;
    }
    let clean = rel.replace('\\', "/");
    if clean.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    low.ends_with(".png")
        || low.ends_with(".jpg")
        || low.ends_with(".jpeg")
        || low.ends_with(".ttf")
        || low.ends_with(".otf")
        || low.ends_with(".inc")
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn catalog_cache_dir() -> PathBuf {
    app_data_dir().join("CatalogCache")
}

pub fn cached_catalog_json_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("skins_catalog.json")
}

pub fn cached_preview_path(cache_dir: &Path, skin_id: &str) -> Option<PathBuf> {
    if !is_safe_skin_id(skin_id) {
        return None;
    }
    Some(cache_dir.join(format!("skin_{}.jpg", skin_id)))
}

pub fn cached_avatar_path(cache_dir: &Path, handle: &str) -> Option<PathBuf> {
    let clean = slugify_author_handle(handle);
    if clean == "anonymous" || !is_safe_skin_id(&clean) {
        return None;
    }
    Some(cache_dir.join(format!("avatar_{}.jpg", clean)))
}

pub fn cached_avatar_sha_path(cache_dir: &Path, handle: &str) -> Option<PathBuf> {
    let clean = slugify_author_handle(handle);
    if clean == "anonymous" || !is_safe_skin_id(&clean) {
        return None;
    }
    Some(cache_dir.join(format!("avatar_{}.sha256", clean)))
}

fn is_file_fresh(path: &Path, ttl_secs: u64) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|d| d < Duration::from_secs(ttl_secs))
        .unwrap_or(false)
}

fn has_valid_image_magic(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() < 16 || meta.len() > MAX_PREVIEW_BYTES {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let is_jpg = bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF;
    let is_png = bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    is_jpg || is_png
}

// =================================================================================================
// Minimal Zero-Dependency Strict JSON Parser for `catalog.json` (schema 2)
// =================================================================================================

#[derive(Debug, Clone)]
enum JVal {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
}

impl JVal {
    fn as_str(&self) -> Option<&str> {
        match self {
            JVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_u32(&self) -> Option<u32> {
        match self {
            JVal::Num(n) if *n >= 0.0 && n.is_finite() => Some(*n as u32),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            JVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JVal]> {
        match self {
            JVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<&JVal> {
        match self {
            JVal::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        let s = src.strip_prefix('\u{feff}').unwrap_or(src);
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn consume_lit(&mut self, lit: &[u8]) -> bool {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }
    fn parse_val(&mut self, depth: u8) -> Option<JVal> {
        if depth > 16 {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            b'"' => self.parse_str().map(JVal::Str),
            b'{' => self.parse_obj(depth + 1),
            b'[' => self.parse_arr(depth + 1),
            b't' => self.consume_lit(b"true").then_some(JVal::Bool(true)),
            b'f' => self.consume_lit(b"false").then_some(JVal::Bool(false)),
            b'n' => self.consume_lit(b"null").then_some(JVal::Null),
            b'-' | b'0'..=b'9' => self.parse_num().map(JVal::Num),
            _ => None,
        }
    }
    fn parse_str(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex =
                            std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
                        self.pos += 4;
                        let code = u16::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        }
                    }
                    _ => return None,
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                let start = self.pos - 1;
                let rest = &self.bytes[start..];
                let s = std::str::from_utf8(rest).ok().or_else(|| {
                    (2..=4)
                        .find_map(|len| rest.get(..len).and_then(|sl| std::str::from_utf8(sl).ok()))
                })?;
                let ch = s.chars().next()?;
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        None
    }
    fn parse_num(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f64>()
            .ok()
    }
    fn parse_arr(&mut self, depth: u8) -> Option<JVal> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Some(JVal::Arr(items));
            }
            items.push(self.parse_val(depth)?);
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JVal::Arr(items));
                }
                _ => return None,
            }
        }
    }
    fn parse_obj(&mut self, depth: u8) -> Option<JVal> {
        self.pos += 1;
        let mut entries = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Some(JVal::Obj(entries));
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let val = self.parse_val(depth)?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JVal::Obj(entries));
                }
                _ => return None,
            }
        }
    }
}

pub fn parse_skin_catalog_json(json: &str) -> Result<ParsedSkinCatalog, String> {
    parse_skin_catalog_json_for_version(json, CURRENT_VERSION, cfg!(feature = "store-plus"))
}

pub fn parse_skin_catalog_json_for_version(
    json: &str,
    client_version: &str,
    allow_plus: bool,
) -> Result<ParsedSkinCatalog, String> {
    let mut p = JsonParser::new(json);
    let root = p
        .parse_val(0)
        .ok_or_else(|| "Invalid skin catalog JSON syntax".to_string())?;
    let schema = root
        .get("schema")
        .and_then(|v| v.as_u32())
        .ok_or_else(|| "Missing catalog schema".to_string())?;
    if schema != 2 {
        return Err(format!("Unsupported skin catalog schema v{}", schema));
    }
    let updated = root
        .get("updated")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let raw_skins = root
        .get("skins")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Missing skins array".to_string())?;

    let mut seen = HashSet::new();
    let mut skins = Vec::new();
    for item in raw_skins {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_safe_skin_id(id) || !seen.insert(id.to_ascii_lowercase()) {
            continue;
        }
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(preview_url) = item.get("preview_url").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(ini_url) = item.get("ini_url").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(sha256) = item.get("sha256").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_allowed_catalog_url(preview_url)
            || !is_allowed_catalog_url(ini_url)
            || !is_valid_sha256_hex(sha256)
        {
            continue;
        }
        let plus_only = item
            .get("plus_only")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if plus_only && !allow_plus {
            continue;
        }
        let min_version = item
            .get("min_version")
            .and_then(|v| v.as_str())
            .unwrap_or("2.2.8")
            .to_string();
        if is_newer_version(client_version, &min_version) {
            continue;
        }

        let mut assets = Vec::new();
        let mut bad_asset = false;
        if let Some(arr) = item.get("assets").and_then(|v| v.as_arr()) {
            for a in arr {
                let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
                    bad_asset = true;
                    break;
                };
                let Some(url) = a.get("url").and_then(|v| v.as_str()) else {
                    bad_asset = true;
                    break;
                };
                let Some(hash) = a.get("sha256").and_then(|v| v.as_str()) else {
                    bad_asset = true;
                    break;
                };
                if !is_safe_asset_rel_path(path)
                    || !is_allowed_catalog_url(url)
                    || !is_valid_sha256_hex(hash)
                {
                    bad_asset = true;
                    break;
                }
                assets.push(OnlineSkinAsset {
                    path: path.to_string(),
                    url: url.to_string(),
                    sha256: hash.to_ascii_uppercase(),
                });
            }
        }
        if bad_asset {
            continue;
        }

        let author = item
            .get("author")
            .and_then(|v| v.as_str())
            .unwrap_or("Community")
            .to_string();
        let author_handle = item
            .get("author_handle")
            .and_then(|v| v.as_str())
            .map(slugify_author_handle)
            .filter(|h| h != "anonymous")
            .unwrap_or_else(|| slugify_author_handle(&author));
        let avatar_url = item
            .get("avatar_url")
            .and_then(|v| v.as_str())
            .filter(|u| is_allowed_catalog_url(u))
            .unwrap_or("")
            .to_string();
        let avatar_sha256 = item
            .get("avatar_sha256")
            .and_then(|v| v.as_str())
            .filter(|h| is_valid_sha256_hex(h))
            .map(|h| h.to_ascii_uppercase())
            .unwrap_or_default();

        skins.push(OnlineSkin {
            id: id.to_string(),
            name: name.to_string(),
            author,
            author_handle,
            avatar_url,
            avatar_sha256,
            category: item
                .get("category")
                .and_then(|v| v.as_str())
                .unwrap_or("Skin")
                .to_string(),
            description: item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            min_version,
            tags: item
                .get("tags")
                .and_then(|v| v.as_arr())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| t.as_str().map(|s| s.to_string()))
                        .take(8)
                        .collect()
                })
                .unwrap_or_default(),
            preview_url: preview_url.to_string(),
            ini_url: ini_url.to_string(),
            sha256: sha256.to_ascii_uppercase(),
            assets,
            plus_only,
            source_url: item
                .get("source_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }

    Ok(ParsedSkinCatalog {
        schema,
        updated,
        skins,
    })
}

// =================================================================================================
// Non-Blocking Online Skins Sync & Verified Installer (`OnlineCatalogManager`)
// =================================================================================================

enum CatalogReq {
    FetchCatalog {
        force: bool,
        notify_hwnd: usize,
        msg_id: u32,
    },
    InstallSkin {
        skin: OnlineSkin,
        notify_hwnd: usize,
        msg_id: u32,
    },
    FetchRatings {
        notify_hwnd: usize,
        msg_id: u32,
    },
    SubmitRating {
        skin_id: String,
        stars: u8,
        notify_hwnd: usize,
        msg_id: u32,
    },
}

enum PreviewReq {
    FetchPreview {
        skin_id: String,
        url: String,
        force: bool,
        notify_hwnd: usize,
        msg_id: u32,
    },
    FetchAvatar {
        handle: String,
        url: String,
        expected_sha: String,
        force: bool,
        notify_hwnd: usize,
        msg_id: u32,
    },
}

#[derive(Debug)]
pub enum CatalogEvent {
    CatalogLoaded {
        skins: Vec<OnlineSkin>,
        updated: String,
        from_cache: bool,
        error: Option<String>,
    },
    PreviewReady {
        skin_id: String,
        local_path: PathBuf,
        refreshed: bool,
    },
    PreviewFailed {
        skin_id: String,
    },
    AvatarReady {
        handle: String,
        local_path: PathBuf,
        refreshed: bool,
    },
    AvatarFailed {
        handle: String,
    },
    SkinInstalled {
        skin_id: String,
        name: String,
        report: SkinCompatReport,
    },
    SkinInstallError {
        skin_id: String,
        message: String,
    },
    RatingsLoaded {
        scores: HashMap<String, (f32, u32, u32)>,
    },
    InstallCounted {
        skin_id: String,
        installs: u32,
    },
    RatingSubmitted {
        skin_id: String,
        avg: f32,
        count: u32,
    },
}

pub struct OnlineCatalogManager {
    tx: Option<Sender<CatalogReq>>,
    preview_tx: Option<Sender<PreviewReq>>,
    rx: Option<Receiver<CatalogEvent>>,
    pub skins: Vec<OnlineSkin>,
    pub updated: String,
    pub loading_catalog: bool,
    pub from_cache: bool,
    pub last_error: Option<String>,
    pub installing_skin_id: Option<String>,
    pub status_banner: Option<String>,
    pub status_is_error: bool,
    preview_in_flight: HashSet<String>,
    pub(crate) preview_paths: HashMap<String, PathBuf>,
    avatar_in_flight: HashSet<String>,
    pub(crate) avatar_paths: HashMap<String, PathBuf>,
    update_available: HashSet<String>,
    ratings: HashMap<String, SkinRating>,
    force_preview_refresh: bool,
    initialized: bool,
}

impl OnlineCatalogManager {
    pub fn new() -> Self {
        let mut ratings = HashMap::new();
        for (id, stars) in load_local_my_ratings(&catalog_cache_dir()) {
            ratings.insert(
                id,
                SkinRating {
                    avg: 0.0,
                    count: 0,
                    installs: 0,
                    my_stars: stars,
                },
            );
        }
        Self {
            tx: None,
            preview_tx: None,
            rx: None,
            skins: Vec::new(),
            updated: String::new(),
            loading_catalog: false,
            from_cache: false,
            last_error: None,
            installing_skin_id: None,
            status_banner: None,
            status_is_error: false,
            preview_in_flight: HashSet::new(),
            preview_paths: HashMap::new(),
            avatar_in_flight: HashSet::new(),
            avatar_paths: HashMap::new(),
            update_available: HashSet::new(),
            ratings,
            force_preview_refresh: false,
            initialized: false,
        }
    }

    fn ensure_worker(&mut self) {
        if self.tx.is_some() && self.preview_tx.is_some() && self.rx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<CatalogReq>();
        let (prev_tx, prev_rx) = mpsc::channel::<PreviewReq>();
        let (ev_tx, ev_rx) = mpsc::channel::<CatalogEvent>();
        let prev_ev_tx = ev_tx.clone();

        // Fast lane: catalog metadata & skin installs never wait behind thumbnail downloads
        let _ = std::thread::Builder::new()
            .name("autumn-online-catalog".to_string())
            .spawn(move || {
                while let Ok(req) = req_rx.recv() {
                    match req {
                        CatalogReq::FetchCatalog {
                            force,
                            notify_hwnd,
                            msg_id,
                        } => {
                            let ev = fetch_catalog_blocking(force);
                            let _ = ev_tx.send(ev);
                            notify_window(notify_hwnd, msg_id);
                        }
                        CatalogReq::InstallSkin {
                            skin,
                            notify_hwnd,
                            msg_id,
                        } => {
                            let ev = match install_online_skin_blocking(&skin) {
                                Ok((name, report)) => {
                                    if let Some(cnt) = record_remote_install_blocking(&skin.id) {
                                        let _ = ev_tx.send(CatalogEvent::InstallCounted {
                                            skin_id: skin.id.clone(),
                                            installs: cnt,
                                        });
                                    }
                                    CatalogEvent::SkinInstalled {
                                        skin_id: skin.id,
                                        name,
                                        report,
                                    }
                                }
                                Err(message) => CatalogEvent::SkinInstallError {
                                    skin_id: skin.id,
                                    message,
                                },
                            };
                            let _ = ev_tx.send(ev);
                            notify_window(notify_hwnd, msg_id);
                        }
                        CatalogReq::FetchRatings {
                            notify_hwnd,
                            msg_id,
                        } => {
                            if let Some(scores) = fetch_remote_ratings_blocking() {
                                let _ = ev_tx.send(CatalogEvent::RatingsLoaded { scores });
                                notify_window(notify_hwnd, msg_id);
                            }
                        }
                        CatalogReq::SubmitRating {
                            skin_id,
                            stars,
                            notify_hwnd,
                            msg_id,
                        } => {
                            if let Some((avg, count)) = submit_remote_rating_blocking(&skin_id, stars)
                            {
                                let _ = ev_tx.send(CatalogEvent::RatingSubmitted {
                                    skin_id,
                                    avg,
                                    count,
                                });
                                notify_window(notify_hwnd, msg_id);
                            }
                        }
                    }
                }
            });

        // Background lane: preview thumbnails & creator DPs fetch independently
        let _ = std::thread::Builder::new()
            .name("autumn-online-previews".to_string())
            .spawn(move || {
                while let Ok(req) = prev_rx.recv() {
                    match req {
                        PreviewReq::FetchPreview {
                            skin_id,
                            url,
                            force,
                            notify_hwnd,
                            msg_id,
                        } => {
                            match fetch_preview_blocking(&skin_id, &url, force) {
                                Some(local_path) => {
                                    let _ = prev_ev_tx.send(CatalogEvent::PreviewReady {
                                        skin_id,
                                        local_path,
                                        refreshed: force,
                                    });
                                }
                                None => {
                                    let _ = prev_ev_tx.send(CatalogEvent::PreviewFailed { skin_id });
                                }
                            }
                            notify_window(notify_hwnd, msg_id);
                        }
                        PreviewReq::FetchAvatar {
                            handle,
                            url,
                            expected_sha,
                            force,
                            notify_hwnd,
                            msg_id,
                        } => {
                            match fetch_avatar_blocking(&handle, &url, &expected_sha, force) {
                                Some(local_path) => {
                                    let _ = prev_ev_tx.send(CatalogEvent::AvatarReady {
                                        handle,
                                        local_path,
                                        refreshed: force,
                                    });
                                }
                                None => {
                                    let _ = prev_ev_tx.send(CatalogEvent::AvatarFailed { handle });
                                }
                            }
                            notify_window(notify_hwnd, msg_id);
                        }
                    }
                }
            });

        self.tx = Some(req_tx);
        self.preview_tx = Some(prev_tx);
        self.rx = Some(ev_rx);
    }

    pub fn refresh_update_flags(&mut self) {
        self.update_available.clear();
        for skin in &self.skins {
            if let Some(dir) = user_skin_dir(&skin.id) {
                if skin_update_available_at(&dir, skin) {
                    self.update_available.insert(skin.id.to_ascii_lowercase());
                }
            }
        }
    }

    pub fn has_update(&self, skin_id: &str) -> bool {
        self.update_available
            .contains(&skin_id.to_ascii_lowercase())
    }

    pub fn mark_skin_removed(&mut self, skin_id: &str) {
        self.update_available
            .remove(&skin_id.to_ascii_lowercase());
    }

    pub fn rating_for(&self, skin_id: &str) -> SkinRating {
        self.ratings
            .get(&skin_id.to_ascii_lowercase())
            .copied()
            .unwrap_or_default()
    }

    pub fn rate_skin(&mut self, skin_id: &str, stars: u8, notify_hwnd: HWND, msg_id: u32) {
        if !is_safe_skin_id(skin_id) {
            return;
        }
        let s = stars.clamp(1, 5);
        let key = skin_id.to_ascii_lowercase();
        let entry = self.ratings.entry(key.clone()).or_default();
        entry.my_stars = s;
        save_local_my_ratings(&catalog_cache_dir(), &self.ratings);
        if effective_ratings_api_base().is_some() {
            self.ensure_worker();
            if let Some(ref tx) = self.tx {
                let _ = tx.send(CatalogReq::SubmitRating {
                    skin_id: key,
                    stars: s,
                    notify_hwnd: notify_hwnd.0 as usize,
                    msg_id,
                });
            }
        }
    }

    pub fn request_fetch_ratings(&mut self, notify_hwnd: HWND, msg_id: u32) {
        if effective_ratings_api_base().is_none() {
            return;
        }
        self.ensure_worker();
        if let Some(ref tx) = self.tx {
            let _ = tx.send(CatalogReq::FetchRatings {
                notify_hwnd: notify_hwnd.0 as usize,
                msg_id,
            });
        }
    }

    pub fn ensure_loaded(&mut self, force: bool, notify_hwnd: HWND, msg_id: u32) {
        let cache_dir = catalog_cache_dir();
        if !self.initialized {
            self.initialized = true;
            let cat_path = cached_catalog_json_path(&cache_dir);
            if let Ok(raw) = fs::read_to_string(&cat_path) {
                if let Ok(parsed) = parse_skin_catalog_json(&raw) {
                    self.skins = parsed.skins;
                    self.updated = parsed.updated;
                    self.from_cache = true;
                    for s in &self.skins {
                        if let Some(p) = cached_preview_path(&cache_dir, &s.id) {
                            if has_valid_image_magic(&p) {
                                self.preview_paths.insert(s.id.clone(), p);
                            }
                        }
                        if !s.avatar_url.is_empty() {
                            if let Some(ap) = cached_avatar_path(&cache_dir, &s.author_handle) {
                                if has_valid_image_magic(&ap) {
                                    self.avatar_paths.insert(s.author_handle.clone(), ap);
                                }
                            }
                        }
                    }
                    self.refresh_update_flags();
                }
            }
        }
        if self.loading_catalog && !force {
            return;
        }
        if !force
            && !self.skins.is_empty()
            && is_file_fresh(&cached_catalog_json_path(&cache_dir), CATALOG_CACHE_TTL_SECS)
        {
            self.queue_missing_previews(false, notify_hwnd, msg_id);
            return;
        }
        if force {
            self.force_preview_refresh = true;
        }
        self.ensure_worker();
        if let Some(ref tx) = self.tx {
            self.loading_catalog = true;
            self.last_error = None;
            let _ = tx.send(CatalogReq::FetchCatalog {
                force,
                notify_hwnd: notify_hwnd.0 as usize,
                msg_id,
            });
        }
        self.request_fetch_ratings(notify_hwnd, msg_id);
    }

    pub fn queue_missing_previews(&mut self, force: bool, notify_hwnd: HWND, msg_id: u32) {
        let cache_dir = catalog_cache_dir();
        let mut to_fetch = Vec::new();
        for s in &self.skins {
            if self.preview_in_flight.contains(&s.id) {
                continue;
            }
            if !force {
                if self.preview_paths.contains_key(&s.id) {
                    continue;
                }
                if let Some(local) = cached_preview_path(&cache_dir, &s.id) {
                    if has_valid_image_magic(&local) {
                        self.preview_paths.insert(s.id.clone(), local);
                        continue;
                    }
                }
            }
            to_fetch.push((s.id.clone(), s.preview_url.clone()));
        }
        let mut to_fetch_avatars: Vec<(String, String, String, bool)> = Vec::new();
        let mut seen_handles: HashSet<String> = HashSet::new();
        for s in &self.skins {
            if !s.avatar_url.is_empty()
                && s.author_handle != "anonymous"
                && seen_handles.insert(s.author_handle.clone())
                && !self.avatar_in_flight.contains(&s.author_handle)
            {
                let sha_mismatch = !s.avatar_sha256.is_empty()
                    && cached_avatar_sha_path(&cache_dir, &s.author_handle)
                        .and_then(|p| fs::read_to_string(p).ok())
                        .map(|cached| !cached.trim().eq_ignore_ascii_case(&s.avatar_sha256))
                        .unwrap_or(true);
                let mut cached_ok = false;
                if !force && !sha_mismatch {
                    if self.avatar_paths.contains_key(&s.author_handle) {
                        cached_ok = true;
                    } else if let Some(local) = cached_avatar_path(&cache_dir, &s.author_handle) {
                        if has_valid_image_magic(&local) {
                            self.avatar_paths.insert(s.author_handle.clone(), local);
                            cached_ok = true;
                        }
                    }
                }
                if !cached_ok {
                    to_fetch_avatars.push((
                        s.author_handle.clone(),
                        s.avatar_url.clone(),
                        s.avatar_sha256.clone(),
                        force || sha_mismatch,
                    ));
                }
            }
        }
        if to_fetch.is_empty() && to_fetch_avatars.is_empty() {
            return;
        }
        self.ensure_worker();
        if let Some(ref ptx) = self.preview_tx {
            for (skin_id, url) in to_fetch {
                if ptx
                    .send(PreviewReq::FetchPreview {
                        skin_id: skin_id.clone(),
                        url,
                        force,
                        notify_hwnd: notify_hwnd.0 as usize,
                        msg_id,
                    })
                    .is_ok()
                {
                    self.preview_in_flight.insert(skin_id);
                }
            }
            for (handle, url, expected_sha, should_force) in to_fetch_avatars {
                if ptx
                    .send(PreviewReq::FetchAvatar {
                        handle: handle.clone(),
                        url,
                        expected_sha,
                        force: should_force,
                        notify_hwnd: notify_hwnd.0 as usize,
                        msg_id,
                    })
                    .is_ok()
                {
                    self.avatar_in_flight.insert(handle);
                }
            }
        }
    }

    pub fn request_install_skin(&mut self, skin: OnlineSkin, notify_hwnd: HWND, msg_id: u32) {
        self.installing_skin_id = Some(skin.id.clone());
        self.status_banner = Some(format!("Downloading & verifying {}...", skin.name));
        self.status_is_error = false;
        self.ensure_worker();
        if let Some(ref tx) = self.tx {
            let _ = tx.send(CatalogReq::InstallSkin {
                skin,
                notify_hwnd: notify_hwnd.0 as usize,
                msg_id,
            });
        }
    }

    pub fn preview_path_for(&self, skin_id: &str) -> Option<&Path> {
        self.preview_paths.get(skin_id).map(|p| p.as_path())
    }

    pub fn avatar_path_for(&self, author_handle: &str) -> Option<&Path> {
        let key = slugify_author_handle(author_handle);
        self.avatar_paths.get(&key).map(|p| p.as_path())
    }

    pub fn drain_events(
        &mut self,
        notify_hwnd: HWND,
        msg_id: u32,
    ) -> (bool, Option<(String, String, SkinCompatReport)>, Vec<PathBuf>) {
        let mut changed = false;
        let mut installed = None;
        let mut need_previews = false;
        let mut need_refresh_updates = false;
        let mut force_previews = false;
        let mut refreshed_previews = Vec::new();

        if let Some(ref rx) = self.rx {
            while let Ok(ev) = rx.try_recv() {
                changed = true;
                match ev {
                    CatalogEvent::CatalogLoaded {
                        skins,
                        updated,
                        from_cache,
                        error,
                    } => {
                        self.loading_catalog = false;
                        if !skins.is_empty() {
                            self.skins = skins;
                            self.updated = updated;
                            self.from_cache = from_cache;
                            self.last_error = error;
                            need_refresh_updates = true;
                            need_previews = true;
                            force_previews = self.force_preview_refresh;
                            self.force_preview_refresh = false;
                        } else {
                            self.force_preview_refresh = false;
                            self.last_error = error.or_else(|| {
                                Some("Offline — connect to browse GitHub skins".to_string())
                            });
                        }
                    }
                    CatalogEvent::PreviewReady {
                        skin_id,
                        local_path,
                        refreshed,
                    } => {
                        self.preview_in_flight.remove(&skin_id);
                        if refreshed {
                            refreshed_previews.push(local_path.clone());
                        }
                        self.preview_paths.insert(skin_id, local_path);
                    }
                    CatalogEvent::PreviewFailed { skin_id } => {
                        // Clear in-flight state so a later Refresh or open retries cleanly
                        self.preview_in_flight.remove(&skin_id);
                    }
                    CatalogEvent::AvatarReady {
                        handle,
                        local_path,
                        refreshed,
                    } => {
                        self.avatar_in_flight.remove(&handle);
                        if refreshed {
                            refreshed_previews.push(local_path.clone());
                        }
                        self.avatar_paths.insert(handle, local_path);
                    }
                    CatalogEvent::AvatarFailed { handle } => {
                        self.avatar_in_flight.remove(&handle);
                    }
                    CatalogEvent::SkinInstalled {
                        skin_id,
                        name,
                        report,
                    } => {
                        self.installing_skin_id = None;
                        self.update_available
                            .remove(&skin_id.to_ascii_lowercase());
                        self.status_banner = Some(report.summary(&name));
                        self.status_is_error = false;
                        installed = Some((skin_id, name, report));
                    }
                    CatalogEvent::SkinInstallError { skin_id, message } => {
                        if self.installing_skin_id.as_deref() == Some(skin_id.as_str()) {
                            self.installing_skin_id = None;
                        }
                        self.status_banner = Some(message);
                        self.status_is_error = true;
                    }
                    CatalogEvent::RatingsLoaded { scores } => {
                        for (id, (avg, count, installs)) in scores {
                            let e = self.ratings.entry(id).or_default();
                            e.avg = avg;
                            e.count = count;
                            e.installs = installs;
                        }
                    }
                    CatalogEvent::InstallCounted { skin_id, installs } => {
                        let e = self.ratings.entry(skin_id.to_ascii_lowercase()).or_default();
                        e.installs = installs;
                    }
                    CatalogEvent::RatingSubmitted {
                        skin_id,
                        avg,
                        count,
                    } => {
                        let e = self.ratings.entry(skin_id.to_ascii_lowercase()).or_default();
                        e.avg = avg;
                        e.count = count;
                    }
                }
            }
        }
        if need_refresh_updates {
            self.refresh_update_flags();
        }
        if need_previews {
            self.queue_missing_previews(force_previews, notify_hwnd, msg_id);
        }
        (changed, installed, refreshed_previews)
    }
}

fn fetch_remote_ratings_blocking() -> Option<HashMap<String, (f32, u32, u32)>> {
    let base = effective_ratings_api_base()?;
    let url = format!("{}/ratings", base);
    let (status, bytes) = winhttp_get_small_bytes(&url, 128 * 1024, HTTP_TIMEOUT_MS).ok()?;
    if status != 200 {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    Some(parse_ratings_and_installs_json(&text))
}

fn record_remote_install_blocking(skin_id: &str) -> Option<u32> {
    let base = effective_ratings_api_base()?;
    let url = format!("{}/install", base);
    let voter = anonymous_voter_hash();
    let body = format!(
        "{{\"skin_id\":\"{}\",\"voter\":\"{}\"}}",
        skin_id.to_ascii_lowercase(),
        voter
    );
    let (status, bytes) = winhttp_request_bytes(
        "POST",
        &url,
        &[("Content-Type", "application/json")],
        Some(body.as_bytes()),
        16 * 1024,
        HTTP_TIMEOUT_MS,
    )
    .ok()?;
    if status != 200 {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut p = JsonParser::new(&text);
    let root = p.parse_val(0)?;
    root.get("installs").and_then(|v| v.as_u32())
}

fn submit_remote_rating_blocking(skin_id: &str, stars: u8) -> Option<(f32, u32)> {
    let base = effective_ratings_api_base()?;
    let url = format!("{}/rate", base);
    let voter = anonymous_voter_hash();
    let body = format!(
        "{{\"skin_id\":\"{}\",\"stars\":{},\"voter\":\"{}\"}}",
        skin_id.to_ascii_lowercase(),
        stars.clamp(1, 5),
        voter
    );
    let (status, bytes) = winhttp_request_bytes(
        "POST",
        &url,
        &[("Content-Type", "application/json")],
        Some(body.as_bytes()),
        16 * 1024,
        HTTP_TIMEOUT_MS,
    )
    .ok()?;
    if status != 200 {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut p = JsonParser::new(&text);
    let root = p.parse_val(0)?;
    let avg = match root.get("avg") {
        Some(JVal::Num(n)) if n.is_finite() => (*n as f32).clamp(0.0, 5.0),
        _ => return None,
    };
    let count = root.get("count").and_then(|v| v.as_u32()).unwrap_or(1);
    Some((avg, count))
}

fn notify_window(hwnd_raw: usize, msg_id: u32) {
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

fn fetch_catalog_blocking(force: bool) -> CatalogEvent {
    let cache_dir = catalog_cache_dir();
    let _ = fs::create_dir_all(&cache_dir);
    let cache_path = cached_catalog_json_path(&cache_dir);

    if !force && is_file_fresh(&cache_path, CATALOG_CACHE_TTL_SECS) {
        if let Ok(raw) = fs::read_to_string(&cache_path) {
            if let Ok(parsed) = parse_skin_catalog_json(&raw) {
                return CatalogEvent::CatalogLoaded {
                    skins: parsed.skins,
                    updated: parsed.updated,
                    from_cache: true,
                    error: None,
                };
            }
        }
    }

    match winhttp_get_small_bytes(CATALOG_JSON_URL, MAX_CATALOG_JSON_BYTES, HTTP_TIMEOUT_MS) {
        Ok((200, bytes)) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            match parse_skin_catalog_json(&text) {
                Ok(parsed) => {
                    let _ = fs::write(&cache_path, &bytes);
                    CatalogEvent::CatalogLoaded {
                        skins: parsed.skins,
                        updated: parsed.updated,
                        from_cache: false,
                        error: None,
                    }
                }
                Err(err) => fallback_cached_catalog(&cache_path, err),
            }
        }
        Ok((status, _)) => {
            fallback_cached_catalog(&cache_path, format!("Catalog server returned HTTP {}", status))
        }
        Err(err) => fallback_cached_catalog(&cache_path, err),
    }
}

fn fallback_cached_catalog(cache_path: &Path, err: String) -> CatalogEvent {
    if let Ok(raw) = fs::read_to_string(cache_path) {
        if let Ok(parsed) = parse_skin_catalog_json(&raw) {
            return CatalogEvent::CatalogLoaded {
                skins: parsed.skins,
                updated: parsed.updated,
                from_cache: true,
                error: Some(err),
            };
        }
    }
    CatalogEvent::CatalogLoaded {
        skins: Vec::new(),
        updated: String::new(),
        from_cache: false,
        error: Some(err),
    }
}

fn fetch_preview_blocking(skin_id: &str, url: &str, force: bool) -> Option<PathBuf> {
    if !is_safe_skin_id(skin_id) || !is_allowed_catalog_url(url) {
        return None;
    }
    let cache_dir = catalog_cache_dir();
    let _ = fs::create_dir_all(&cache_dir);
    let dst = cached_preview_path(&cache_dir, skin_id)?;
    if !force && has_valid_image_magic(&dst) {
        return Some(dst);
    }
    let tmp = cache_dir.join(format!("skin_{}.jpg.tmp", skin_id));
    if winhttp_download_file(url, &tmp, HTTP_TIMEOUT_MS, |_| {}).is_ok()
        && has_valid_image_magic(&tmp)
    {
        if fs::rename(&tmp, &dst).is_ok() {
            return Some(dst);
        }
        let ok = fs::copy(&tmp, &dst).is_ok();
        let _ = fs::remove_file(&tmp);
        if ok {
            return Some(dst);
        }
    }
    let _ = fs::remove_file(&tmp);
    None
}

fn fetch_avatar_blocking(
    handle: &str,
    url: &str,
    expected_sha: &str,
    force: bool,
) -> Option<PathBuf> {
    if !is_allowed_catalog_url(url) {
        return None;
    }
    let cache_dir = catalog_cache_dir();
    let _ = fs::create_dir_all(&cache_dir);
    let dst = cached_avatar_path(&cache_dir, handle)?;
    let sha_path = cached_avatar_sha_path(&cache_dir, handle);
    let sha_matches = expected_sha.is_empty()
        || sha_path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|cached| cached.trim().eq_ignore_ascii_case(expected_sha))
            .unwrap_or(false);
    if !force && sha_matches && has_valid_image_magic(&dst) {
        return Some(dst);
    }
    let tmp = cache_dir.join(format!("avatar_{}.jpg.tmp", slugify_author_handle(handle)));
    if winhttp_download_file(url, &tmp, HTTP_TIMEOUT_MS, |_| {}).is_ok()
        && has_valid_image_magic(&tmp)
    {
        let downloaded_sha = fs::read(&tmp).ok().map(|b| sha256_bytes(&b));
        let replaced = if fs::rename(&tmp, &dst).is_ok() {
            true
        } else {
            let ok = fs::copy(&tmp, &dst).is_ok();
            let _ = fs::remove_file(&tmp);
            ok
        };
        if replaced {
            if let Some(sp) = sha_path {
                let to_store = if !expected_sha.is_empty() {
                    expected_sha.to_ascii_uppercase()
                } else {
                    downloaded_sha.unwrap_or_default()
                };
                if !to_store.is_empty() {
                    let _ = fs::write(sp, to_store);
                }
            }
            return Some(dst);
        }
    }
    let _ = fs::remove_file(&tmp);
    None
}

fn install_online_skin_blocking(skin: &OnlineSkin) -> Result<(String, SkinCompatReport), String> {
    if !is_safe_skin_id(&skin.id) || !is_allowed_catalog_url(&skin.ini_url) {
        return Err("Blocked untrusted skin URL".to_string());
    }
    if !is_valid_sha256_hex(&skin.sha256) {
        return Err("Missing SHA-256 checksum".to_string());
    }
    let dest_dir = user_skin_dir(&skin.id).ok_or_else(|| "Invalid skin ID".to_string())?;
    fs::create_dir_all(&dest_dir).map_err(|e| format!("Cannot create skin folder: {}", e))?;

    let ini_path = dest_dir.join("skin.ini");
    let need_download = fs::read(&ini_path)
        .map(|b| !sha256_bytes(&b).eq_ignore_ascii_case(&skin.sha256))
        .unwrap_or(true);

    if need_download {
        let (status, bytes) =
            winhttp_get_small_bytes(&skin.ini_url, MAX_SKIN_FILE_BYTES, HTTP_TIMEOUT_MS)?;
        if status != 200 {
            return Err(format!("Skin download failed (HTTP {})", status));
        }
        if !sha256_bytes(&bytes).eq_ignore_ascii_case(&skin.sha256) {
            return Err("Skin SHA-256 integrity check failed".to_string());
        }
        fs::write(&ini_path, &bytes).map_err(|e| format!("Failed to save skin.ini: {}", e))?;
    }

    for asset in &skin.assets {
        if !is_safe_asset_rel_path(&asset.path) || !is_allowed_catalog_url(&asset.url) {
            return Err("Blocked untrusted skin asset".to_string());
        }
        let mut out_path = dest_dir.clone();
        for seg in asset.path.replace('\\', "/").split('/') {
            out_path.push(seg);
        }
        let asset_ok = fs::read(&out_path)
            .map(|b| sha256_bytes(&b).eq_ignore_ascii_case(&asset.sha256))
            .unwrap_or(false);
        if !asset_ok {
            let (status, bytes) =
                winhttp_get_small_bytes(&asset.url, MAX_SKIN_FILE_BYTES, HTTP_TIMEOUT_MS)?;
            if status != 200 {
                return Err(format!("Asset download failed (HTTP {})", status));
            }
            if !sha256_bytes(&bytes).eq_ignore_ascii_case(&asset.sha256) {
                return Err(format!("SHA-256 mismatch on {}", asset.path));
            }
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::write(&out_path, &bytes).map_err(|e| format!("Asset write failed: {}", e))?;
        }
    }

    let parsed = parse_skin_file(&skin.id, &dest_dir, &ini_path)?;
    invalidate_loaded_skin(&skin.id);
    let display_name = if skin.name.trim().is_empty() {
        parsed.name.clone()
    } else {
        skin.name.clone()
    };
    Ok((display_name, parsed.compat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_catalog_url_allowlist_and_asset_path_guards() {
        assert!(is_allowed_catalog_url(
            "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/cyber-grid-chrono/skin.ini"
        ));
        assert!(!is_allowed_catalog_url(
            "http://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/catalog.json"
        ));
        assert!(!is_allowed_catalog_url(
            "https://evil.example.com/Shreyas123g/AutumnDeck/catalog/skin.ini"
        ));
        assert!(!is_allowed_catalog_url(
            "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/../main/src/main.rs"
        ));
        assert!(is_safe_asset_rel_path("@Resources/Fonts/JetBrains.ttf"));
        assert!(!is_safe_asset_rel_path("../evil.png"));
        assert!(!is_safe_asset_rel_path("Plugins/AudioLevel.dll"));
    }

    #[test]
    fn parse_skin_catalog_v2_filters_untrusted_future_and_plus() {
        let sample = r#"{
            "schema": 2,
            "updated": "2026-12-25",
            "skins": [
                {
                    "id": "cyber-grid-chrono",
                    "name": "Cyber Grid Chrono",
                    "author": "AutumnDeck Studio",
                    "category": "Clock",
                    "description": "Split-tone digital chrono with live seconds bar",
                    "min_version": "2.2.8",
                    "tags": ["clock", "cyber"],
                    "preview_url": "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/cyber-grid-chrono/preview.jpg",
                    "ini_url": "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/cyber-grid-chrono/skin.ini",
                    "sha256": "AC28D0294EEDC1735AB17A7E4EB3B7FE31578C0692816B255083A35681669234",
                    "plus_only": false
                },
                {
                    "id": "evil-skin",
                    "name": "Bad Host",
                    "preview_url": "https://evil.test/p.jpg",
                    "ini_url": "https://evil.test/s.ini",
                    "sha256": "AC28D0294EEDC1735AB17A7E4EB3B7FE31578C0692816B255083A35681669234"
                },
                {
                    "id": "plus-only-skin",
                    "name": "Plus Skin",
                    "min_version": "2.2.8",
                    "preview_url": "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/plus/preview.jpg",
                    "ini_url": "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/skins/plus/skin.ini",
                    "sha256": "AC28D0294EEDC1735AB17A7E4EB3B7FE31578C0692816B255083A35681669234",
                    "plus_only": true
                }
            ]
        }"#;

        let free = parse_skin_catalog_json_for_version(sample, "2.2.8", false).unwrap();
        assert_eq!(free.schema, 2);
        assert_eq!(free.skins.len(), 1);
        assert_eq!(free.skins[0].id, "cyber-grid-chrono");

        let plus = parse_skin_catalog_json_for_version(sample, "2.2.8", true).unwrap();
        assert_eq!(plus.skins.len(), 2);
    }

    #[test]
    fn report_url_update_detection_and_preview_retry_work() {
        let stats_json = r#"{"schema":1,"ratings":{"walnut-vinyl-deck":{"avg":4.8,"count":12,"installs":1420},"minimal-clock":{"avg":0,"count":0,"installs":7}}}"#;
        let parsed_stats = parse_ratings_and_installs_json(stats_json);
        assert_eq!(parsed_stats.get("walnut-vinyl-deck"), Some(&(4.8, 12, 1420)));
        assert_eq!(parsed_stats.get("minimal-clock"), Some(&(0.0, 0, 7)));
        let sr = SkinRating {
            avg: 4.8,
            count: 12,
            installs: 1420,
            my_stars: 0,
        };
        assert_eq!(sr.installs_label().as_deref(), Some("↓ 1.4k"));
        assert_eq!(SkinRating::default().installs_label(), None);

        let u = report_url_for_skin(Some("walnut-vinyl-deck"), Some("Walnut Vinyl Deck"));
        assert!(u.starts_with("https://github.com/Shreyas123g/AutumnDeck/issues/new?title="));
        assert!(u.contains("walnut-vinyl-deck"));

        let tmp = std::env::temp_dir().join("autumndeck_test_catalog_update");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("assets")).unwrap();
        let ini_v1 = b"[Rainmeter]\nSkinWidth=100\nSkinHeight=100\n";
        let ini_v2 = b"[Rainmeter]\nSkinWidth=120\nSkinHeight=100\n";
        let asset_v1 = b"png-v1";
        fs::write(tmp.join("skin.ini"), ini_v1).unwrap();
        fs::write(tmp.join("assets/a.png"), asset_v1).unwrap();

        let mut skin = OnlineSkin {
            id: "demo".to_string(),
            name: "Demo".to_string(),
            author: "A".to_string(),
            author_handle: "a".to_string(),
            avatar_url: String::new(),
            avatar_sha256: String::new(),
            category: "Clock".to_string(),
            description: String::new(),
            min_version: "2.2.8".to_string(),
            tags: Vec::new(),
            preview_url: format!("{}skins/demo/preview.jpg", CATALOG_RAW_PREFIX),
            ini_url: format!("{}skins/demo/skin.ini", CATALOG_RAW_PREFIX),
            sha256: sha256_bytes(ini_v1),
            assets: vec![OnlineSkinAsset {
                path: "assets/a.png".to_string(),
                url: format!("{}skins/demo/assets/a.png", CATALOG_RAW_PREFIX),
                sha256: sha256_bytes(asset_v1),
            }],
            plus_only: false,
            source_url: String::new(),
        };
        assert!(!skin_update_available_at(&tmp, &skin));
        skin.sha256 = sha256_bytes(ini_v2);
        assert!(skin_update_available_at(&tmp, &skin));
        let _ = fs::remove_dir_all(&tmp);

        // PreviewFailed must release preview_in_flight so retries are never permanently stuck
        let (ev_tx, ev_rx) = mpsc::channel();
        let mut mgr = OnlineCatalogManager::new();
        mgr.rx = Some(ev_rx);
        mgr.preview_in_flight.insert("demo".to_string());
        let _ = ev_tx.send(CatalogEvent::PreviewFailed {
            skin_id: "demo".to_string(),
        });
        let (changed, installed, refreshed) = mgr.drain_events(HWND::default(), 0);
        assert!(changed && installed.is_none() && refreshed.is_empty());
        assert!(!mgr.preview_in_flight.contains("demo"));

        let rmap = parse_ratings_summary_json(
            r#"{"schema":1,"ratings":{"walnut-vinyl-deck":{"avg":4.9,"count":42}}}"#,
        );
        assert_eq!(rmap.get("walnut-vinyl-deck"), Some(&(4.9, 42)));
    }
}
