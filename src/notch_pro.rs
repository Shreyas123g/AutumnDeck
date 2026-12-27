//! Lean, rock-solid native engines powering Dynamic Notch:
//! - Live Synced Lyrics (pure-Rust LRC parser + async WinHTTP LRCLIB fetcher & cache)
//! - Local Windows OCR (`Windows.Media.Ocr` for Snip -> QR text extraction)
//! - Natural-Language Quick Reminders (`"20m tea"`, `"19:30 call mom"`, `"in 2 hours deploy"`)
//! - Live Frametime Ring Buffer (48-sample sparkline for Fullscreen Slim HUD)
//! - Multi-Monitor Enumeration (for zero-cost All-Displays mirroring)

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetClassNameW, GetSystemMetrics, GetWindowRect, IsWindowVisible,
    ShowWindow, MB_ICONASTERISK, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE,
};

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

// ============================================================================
// 1. LIVE SYNCED LYRICS ENGINE (Pure-Rust LRC Parser + Async WinHTTP LRCLIB)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricLine {
    pub time_ms: u32,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct LyricsTrackData {
    pub synced: Vec<LyricLine>,
    pub plain: Vec<String>,
    pub found: bool,
}

impl LyricsTrackData {
    /// Returns `(current_line, next_line)` for the given playback position in seconds.
    pub fn lines_at(&self, pos_secs: f32) -> (Option<&str>, Option<&str>) {
        if !self.synced.is_empty() {
            let ms = (pos_secs.max(0.0) * 1000.0) as u32;
            let mut active_idx: Option<usize> = None;
            for (i, line) in self.synced.iter().enumerate() {
                if line.time_ms <= ms + 180 {
                    active_idx = Some(i);
                } else {
                    break;
                }
            }
            let cur = active_idx.map(|i| self.synced[i].text.as_str());
            let next = match active_idx {
                Some(i) => self.synced.get(i + 1).map(|l| l.text.as_str()),
                None => self.synced.first().map(|l| l.text.as_str()),
            };
            return (cur, next);
        }
        if !self.plain.is_empty() {
            return (
                self.plain.first().map(|s| s.as_str()),
                self.plain.get(1).map(|s| s.as_str()),
            );
        }
        (None, None)
    }

    /// Returns `(prev_line, current_line, next_line)` for Apple Music-style 3-line centered Live Lyrics.
    pub fn lines_triple_at(&self, pos_secs: f32) -> (Option<&str>, Option<&str>, Option<&str>) {
        if !self.synced.is_empty() {
            let ms = (pos_secs.max(0.0) * 1000.0) as u32;
            let mut active_idx: Option<usize> = None;
            for (i, line) in self.synced.iter().enumerate() {
                if line.time_ms <= ms + 180 {
                    active_idx = Some(i);
                } else {
                    break;
                }
            }
            let prev = active_idx.and_then(|i| i.checked_sub(1)).map(|i| self.synced[i].text.as_str());
            let cur = active_idx.map(|i| self.synced[i].text.as_str());
            let next = match active_idx {
                Some(i) => self.synced.get(i + 1).map(|l| l.text.as_str()),
                None => self.synced.first().map(|l| l.text.as_str()),
            };
            return (prev, cur, next);
        }
        if !self.plain.is_empty() {
            return (
                None,
                self.plain.first().map(|s| s.as_str()),
                self.plain.get(1).map(|s| s.as_str()),
            );
        }
        (None, None, None)
    }
}

/// Parses standard LRC (`[mm:ss.xx]`, `[mm:ss.xxx]`, multi-tag lines, `[offset:ms]`)
/// and strips enhanced per-word `<mm:ss.xx>` markers cleanly.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    let mut out = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("[offset:")
            .or_else(|| trimmed.strip_prefix("[OFFSET:"))
        {
            if let Some(end) = rest.find(']') {
                if let Ok(v) = rest[..end].trim().parse::<i64>() {
                    offset_ms = v;
                }
            }
            continue;
        }

        let mut stamps = Vec::new();
        let mut cursor = trimmed;
        while cursor.starts_with('[') {
            if let Some(close) = cursor.find(']') {
                let tag = &cursor[1..close];
                if let Some(ms) = parse_lrc_timestamp(tag) {
                    stamps.push(ms);
                }
                cursor = &cursor[close + 1..];
            } else {
                break;
            }
        }
        if stamps.is_empty() {
            continue;
        }
        let cleaned = strip_enhanced_word_tags(cursor).trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        for ms in stamps {
            let shifted = (ms as i64 + offset_ms).max(0) as u32;
            out.push(LyricLine {
                time_ms: shifted,
                text: cleaned.clone(),
            });
        }
    }

    out.sort_by_key(|l| l.time_ms);
    out.dedup_by(|a, b| a.time_ms == b.time_ms && a.text == b.text);
    out
}

fn parse_lrc_timestamp(tag: &str) -> Option<u32> {
    let (mm_s, rest) = tag.split_once(':')?;
    let mins: u32 = mm_s.trim().parse().ok()?;
    let (ss_s, frac_s) = match rest.split_once('.').or_else(|| rest.split_once(':')) {
        Some((s, f)) => (s, Some(f)),
        None => (rest, None),
    };
    let secs: u32 = ss_s.trim().parse().ok()?;
    if secs >= 60 {
        return None;
    }
    let frac_ms = match frac_s {
        Some(f) => {
            let digits: String = f.chars().take_while(|c| c.is_ascii_digit()).take(3).collect();
            match digits.len() {
                0 => 0,
                1 => digits.parse::<u32>().unwrap_or(0) * 100,
                2 => digits.parse::<u32>().unwrap_or(0) * 10,
                _ => digits.parse::<u32>().unwrap_or(0),
            }
        }
        None => 0,
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

fn strip_enhanced_word_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut look = String::new();
            let mut closed = false;
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '>' {
                    closed = true;
                    break;
                }
                look.push(nc);
                if look.len() > 14 {
                    break;
                }
            }
            if !(closed && parse_lrc_timestamp(&look).is_some()) {
                out.push('<');
                out.push_str(&look);
                if closed {
                    out.push('>');
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn clean_media_title(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for marker in [
        "(Official",
        "[Official",
        "(Lyric",
        "[Lyric",
        "(Music Video",
        "[Music Video",
        "(Full Video",
        "[Full Video",
        "(Audio",
        "[Audio",
        "(Remastered",
        "[Remastered",
        "(Explicit",
        "[Explicit",
        "(feat.",
        "[feat.",
        "(ft.",
        "[ft.",
        "(HD",
        "[HD",
        "(4K",
        "[4K",
        " - YouTube",
        " | YouTube",
        " - Topic",
    ] {
        if let Some(idx) = s.to_ascii_lowercase().find(&marker.to_ascii_lowercase()) {
            s.truncate(idx);
            s = s.trim().to_string();
        }
    }
    if let Some(pipe_idx) = s.find(" | ") {
        let head = s[..pipe_idx].trim();
        if !head.is_empty() {
            s = head.to_string();
        }
    }
    s
}

fn clean_media_artist(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [
        " - Topic",
        " – Topic",
        " — Topic",
        " Official",
        "VEVO",
        "Vevo",
    ] {
        if s.len() > suffix.len() && s.ends_with(suffix) {
            let cut = s.len() - suffix.len();
            if s.is_char_boundary(cut) {
                s.truncate(cut);
                s = s.trim().to_string();
            }
        }
    }
    s
}

fn split_artist_title_from_dash(title: &str) -> Option<(String, String)> {
    for sep in [" - ", " – ", " — "] {
        if let Some((lhs, rhs)) = title.split_once(sep) {
            let a = clean_media_artist(lhs);
            let t = clean_media_title(rhs);
            if !a.is_empty() && !t.is_empty() {
                return Some((a, t));
            }
        }
    }
    None
}

fn extract_json_string_field(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let mut idx = 0usize;
    while let Some(rel) = json[idx..].find(&pat) {
        let after_key = idx + rel + pat.len();
        let rest = json[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val = after_colon.trim_start();
            if val.starts_with("null") {
                // Keep scanning subsequent objects in `/api/search` arrays instead of giving up
                // on the first `"syncedLyrics": null` entry!
                idx = after_key;
                continue;
            }
            if let Some(after_q) = val.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = after_q.chars();
                while let Some(c) = chars.next() {
                    if c == '"' {
                        return Some(out);
                    }
                    if c == '\\' {
                        match chars.next() {
                            Some('n') => out.push('\n'),
                            Some('r') => {}
                            Some('t') => out.push('\t'),
                            Some('"') => out.push('"'),
                            Some('\\') => out.push('\\'),
                            Some('/') => out.push('/'),
                            Some('u') => {
                                let hex: String = chars.by_ref().take(4).collect();
                                if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            }
                            Some(other) => out.push(other),
                            None => break,
                        }
                    } else {
                        out.push(c);
                    }
                }
            }
        }
        idx = after_key;
    }
    None
}

fn extract_json_number_field(json: &str, key: &str) -> Option<f32> {
    let pat = format!("\"{}\"", key);
    let mut idx = 0usize;
    while let Some(rel) = json[idx..].find(&pat) {
        let after_key = idx + rel + pat.len();
        let rest = json[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val = after_colon.trim_start();
            let num_str: String = val
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            if let Ok(n) = num_str.parse::<f32>() {
                return Some(n);
            }
        }
        idx = after_key;
    }
    None
}

fn split_json_array_objects(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut in_str = false;
    let mut esc = false;
    let mut depth = 0i32;
    let mut obj_start: Option<usize> = None;
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    obj_start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(st) = obj_start.take() {
                        out.push(&body[st..=i]);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_single_lrclib_object(obj: &str) -> LyricsTrackData {
    let synced = extract_json_string_field(obj, "syncedLyrics")
        .map(|s| parse_lrc(&s))
        .unwrap_or_default();
    let plain: Vec<String> = extract_json_string_field(obj, "plainLyrics")
        .map(|s| {
            s.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let found = !synced.is_empty() || !plain.is_empty();
    LyricsTrackData {
        synced,
        plain,
        found,
    }
}

pub fn parse_lrclib_json_for_duration(body: &str, expected_dur_secs: f32) -> LyricsTrackData {
    let trimmed = body.trim_start();
    if trimmed.starts_with('[') {
        let objs = split_json_array_objects(trimmed);
        let mut best_synced: Option<(f32, LyricsTrackData)> = None;
        let mut best_plain: Option<(f32, LyricsTrackData)> = None;
        for obj in objs {
            let parsed = parse_single_lrclib_object(obj);
            if !parsed.found {
                continue;
            }
            let dur_diff = if expected_dur_secs > 1.0 {
                extract_json_number_field(obj, "duration")
                    .map(|d| (d - expected_dur_secs).abs())
                    .unwrap_or(45.0)
            } else {
                0.0
            };
            if !parsed.synced.is_empty() {
                if best_synced
                    .as_ref()
                    .map(|(bd, _)| dur_diff < *bd)
                    .unwrap_or(true)
                {
                    best_synced = Some((dur_diff, parsed));
                }
            } else if best_plain
                .as_ref()
                .map(|(bd, _)| dur_diff < *bd)
                .unwrap_or(true)
            {
                best_plain = Some((dur_diff, parsed));
            }
        }
        if let Some((_, data)) = best_synced {
            return data;
        }
        if let Some((_, data)) = best_plain {
            return data;
        }
        return LyricsTrackData::default();
    }
    parse_single_lrclib_object(body)
}

pub fn parse_lrclib_json(body: &str) -> LyricsTrackData {
    parse_lrclib_json_for_duration(body, 0.0)
}

#[derive(Clone, Debug, Default)]
struct LyricsFetchOutcome {
    data: LyricsTrackData,
    transient_error: bool,
}

fn fetch_lrclib_sync(artist: &str, title: &str, expected_dur_secs: f32) -> LyricsFetchOutcome {
    let mut any_http_ok = false;
    let mut best_plain: Option<LyricsTrackData> = None;

    let mut try_endpoint = |url: &str| -> Option<LyricsTrackData> {
        match crate::updater::winhttp_get_small_text(url, 4500) {
            Ok((200, body)) => {
                any_http_ok = true;
                let parsed = parse_lrclib_json_for_duration(&body, expected_dur_secs);
                if !parsed.synced.is_empty() {
                    return Some(parsed);
                }
                if parsed.found && best_plain.is_none() {
                    best_plain = Some(parsed);
                }
                None
            }
            Ok((404, _)) => {
                any_http_ok = true;
                None
            }
            _ => None,
        }
    };

    // 1. Exact get (`track_name` + optional `artist_name`)
    let mut get_url = format!(
        "https://lrclib.net/api/get?track_name={}",
        url_encode_query(title)
    );
    if !artist.is_empty() {
        get_url.push_str("&artist_name=");
        get_url.push_str(&url_encode_query(artist));
    }
    if let Some(synced) = try_endpoint(&get_url) {
        return LyricsFetchOutcome {
            data: synced,
            transient_error: false,
        };
    }

    // 2. Fuzzy search (`artist title`)
    let q = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{} {}", artist, title)
    };
    let search_url = format!("https://lrclib.net/api/search?q={}", url_encode_query(&q));
    if let Some(synced) = try_endpoint(&search_url) {
        return LyricsFetchOutcome {
            data: synced,
            transient_error: false,
        };
    }

    // 3. YouTube-style `"Artist - Song"` inside title (when artist is a channel/uploader name)
    if let Some((split_a, split_t)) = split_artist_title_from_dash(title) {
        let split_get = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}",
            url_encode_query(&split_t),
            url_encode_query(&split_a)
        );
        if let Some(synced) = try_endpoint(&split_get) {
            return LyricsFetchOutcome {
                data: synced,
                transient_error: false,
            };
        }
        let split_search = format!(
            "https://lrclib.net/api/search?q={}",
            url_encode_query(&format!("{} {}", split_a, split_t))
        );
        if let Some(synced) = try_endpoint(&split_search) {
            return LyricsFetchOutcome {
                data: synced,
                transient_error: false,
            };
        }
    }

    // 4. Title-only fallback when `artist` was a channel/label (e.g. T-Series, SonyMusicIndiaVEVO)
    if !artist.is_empty() {
        let title_only_url = format!(
            "https://lrclib.net/api/search?q={}",
            url_encode_query(title)
        );
        if let Some(synced) = try_endpoint(&title_only_url) {
            return LyricsFetchOutcome {
                data: synced,
                transient_error: false,
            };
        }
    }

    if let Some(plain) = best_plain {
        return LyricsFetchOutcome {
            data: plain,
            transient_error: false,
        };
    }

    LyricsFetchOutcome {
        data: LyricsTrackData::default(),
        transient_error: !any_http_ok,
    }
}

pub struct LyricsEngine {
    cache: HashMap<(String, String), LyricsTrackData>,
    in_flight: HashSet<(String, String)>,
    retry_after: HashMap<(String, String), (Instant, u8)>,
    tx: mpsc::Sender<((String, String), LyricsFetchOutcome)>,
    rx: mpsc::Receiver<((String, String), LyricsFetchOutcome)>,
    pub active_key: Option<(String, String)>,
}

impl Default for LyricsEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LyricsEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache: HashMap::new(),
            in_flight: HashSet::new(),
            retry_after: HashMap::new(),
            tx,
            rx,
            active_key: None,
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut updated = false;
        while let Ok((key, outcome)) = self.rx.try_recv() {
            self.in_flight.remove(&key);
            if outcome.transient_error && !outcome.data.found {
                let prev_tries = self
                    .retry_after
                    .get(&key)
                    .map(|&(_, tries)| tries)
                    .unwrap_or(0);
                if prev_tries < 3 {
                    self.retry_after.insert(
                        key.clone(),
                        (Instant::now() + Duration::from_secs(8), prev_tries + 1),
                    );
                } else {
                    self.retry_after.remove(&key);
                    self.cache.insert(key.clone(), outcome.data);
                }
            } else {
                self.retry_after.remove(&key);
                if self.cache.len() >= 48 {
                    let keep = self.active_key.clone();
                    self.cache.retain(|k, _| Some(k) == keep.as_ref());
                }
                self.cache.insert(key.clone(), outcome.data);
            }
            if self.active_key.as_ref() == Some(&key) {
                updated = true;
            }
        }
        updated
    }

    #[cfg(test)]
    pub fn seed_for_test(&mut self, artist: &str, title: &str, lrc: &str) {
        let key = (
            clean_media_artist(artist).to_ascii_lowercase(),
            clean_media_title(title).to_ascii_lowercase(),
        );
        let synced = parse_lrc(lrc);
        let data = LyricsTrackData {
            found: !synced.is_empty(),
            synced,
            plain: Vec::new(),
        };
        self.cache.insert(key.clone(), data);
        self.active_key = Some(key);
    }

    #[allow(dead_code)]
    pub fn request_for_track(&mut self, artist: &str, title: &str, enabled: bool) {
        self.request_for_track_with_duration(artist, title, 0.0, enabled);
    }

    pub fn request_for_track_with_duration(
        &mut self,
        artist: &str,
        title: &str,
        duration_secs: f32,
        enabled: bool,
    ) {
        if !enabled {
            return;
        }
        let clean_t = clean_media_title(title);
        let clean_a = clean_media_artist(artist);
        if clean_t.is_empty() || clean_t.eq_ignore_ascii_case("Autumn Sanctuary") {
            return;
        }
        let key = (clean_a.to_ascii_lowercase(), clean_t.to_ascii_lowercase());
        self.active_key = Some(key.clone());
        if self.cache.contains_key(&key) || self.in_flight.contains(&key) {
            return;
        }
        if let Some(&(until, _)) = self.retry_after.get(&key) {
            if Instant::now() < until {
                return;
            }
        }
        self.in_flight.insert(key.clone());
        let tx = self.tx.clone();
        let spawn_res = thread::Builder::new()
            .name("autumn-lyrics".to_string())
            .spawn(move || {
                let outcome = fetch_lrclib_sync(&clean_a, &clean_t, duration_secs);
                let _ = tx.send((key, outcome));
            });
        if spawn_res.is_err() {
            self.in_flight.remove(self.active_key.as_ref().unwrap());
        }
    }

    pub fn active_data(&self) -> Option<&LyricsTrackData> {
        let k = self.active_key.as_ref()?;
        self.cache.get(k)
    }

    pub fn is_loading(&self) -> bool {
        self.active_key
            .as_ref()
            .is_some_and(|k| self.in_flight.contains(k))
    }
}

// ============================================================================
// 2. BUILT-IN LOCAL WINDOWS OCR ENGINE (WinRT Windows.Media.Ocr)
// ============================================================================

/// Extracts text from an in-memory top-down BGRA image using Windows' built-in OCR engine.
/// Designed to run on the Snip -> QR worker thread so the UI thread never blocks.
pub fn recognize_text_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Option<String> {
    if w < 8 || h < 8 || bgra.len() < (w as usize) * (h as usize) * 4 {
        return None;
    }
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let result = (|| -> windows::core::Result<Option<String>> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let writer = DataWriter::new()?;
        writer.WriteBytes(&bgra[..(w as usize) * (h as usize) * 4])?;
        let ibuf = writer.DetachBuffer()?;
        let sb = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            w as i32,
            h as i32,
        )?;
        let res = engine.RecognizeAsync(&sb)?.join()?;
        let txt = res.Text()?.to_string();
        let trimmed = txt.trim().to_string();
        if trimmed.is_empty() {
            Ok(None)
        } else {
            Ok(Some(trimmed))
        }
    })();
    unsafe {
        RoUninitialize();
    }
    result.ok().flatten()
}

// ============================================================================
// 3. NATURAL-LANGUAGE QUICK REMINDERS
// ============================================================================

#[derive(Clone, Debug)]
pub struct NotchReminder {
    #[allow(dead_code)]
    pub id: u64,
    pub label: String,
    pub due_unix: u64,
    pub ringing: bool,
    pub done: bool,
}

impl NotchReminder {
    pub fn remaining_text(&self, now_unix: u64) -> String {
        if self.ringing || self.due_unix <= now_unix {
            return "Due now".to_string();
        }
        let rem = self.due_unix - now_unix;
        if rem < 60 {
            format!("{}s", rem)
        } else if rem < 3600 {
            format!("{}m", rem.div_ceil(60))
        } else {
            format!("{}h {}m", rem / 3600, (rem % 3600) / 60)
        }
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Parses natural quick reminders like `"20m tea"`, `"in 2 hours deploy"`, `"19:30 call mom"`,
/// `"remind me in 5m stretch"`.
pub fn parse_natural_reminder(input: &str, now_unix: u64) -> Option<(String, u64)> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let mut lower = s.to_ascii_lowercase();
    for pfx in ["remind me ", "remind ", "timer ", "alarm ", "in "] {
        if let Some(rest) = lower.strip_prefix(pfx) {
            lower = rest.trim().to_string();
        }
    }
    let parts: Vec<&str> = lower.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }

    // Form 1: compact duration token e.g. `20m tea`, `1h30m meeting`, `45s stretch`
    if let Some(secs) = parse_compact_duration_token(parts[0]) {
        let label = if parts.len() > 1 {
            s.split_whitespace()
                .skip_while(|t| {
                    matches!(
                        t.to_ascii_lowercase().as_str(),
                        "remind" | "me" | "timer" | "alarm" | "in"
                    )
                })
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            "Reminder".to_string()
        };
        let label = if label.is_empty() {
            "Reminder".to_string()
        } else {
            label
        };
        return Some((label, now_unix.saturating_add(secs.max(5))));
    }

    // Form 2: `<num> <unit> <label>` e.g. `2 hours deploy`, `15 min tea`
    if parts.len() >= 2 {
        if let Ok(num) = parts[0].parse::<u64>() {
            let mult = match parts[1] {
                "s" | "sec" | "secs" | "second" | "seconds" => Some(1u64),
                "m" | "min" | "mins" | "minute" | "minutes" => Some(60u64),
                "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600u64),
                _ => None,
            };
            if let Some(m) = mult {
                let secs = num.saturating_mul(m).clamp(5, 86_400 * 7);
                let label = s
                    .split_whitespace()
                    .skip_while(|t| {
                        matches!(
                            t.to_ascii_lowercase().as_str(),
                            "remind" | "me" | "timer" | "alarm" | "in"
                        )
                    })
                    .skip(2)
                    .collect::<Vec<_>>()
                    .join(" ");
                let label = if label.is_empty() {
                    "Reminder".to_string()
                } else {
                    label
                };
                return Some((label, now_unix.saturating_add(secs)));
            }
        }
    }

    // Form 3: 24-hour clock `HH:MM label` e.g. `19:30 call mom`
    if let Some((hh_s, mm_s)) = parts[0].split_once(':') {
        if let (Ok(hh), Ok(mm)) = (hh_s.parse::<u32>(), mm_s.parse::<u32>()) {
            if hh < 24 && mm < 60 {
                let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
                let cur_mins = st.wHour as i64 * 60 + st.wMinute as i64;
                let tgt_mins = hh as i64 * 60 + mm as i64;
                let mut diff_mins = tgt_mins - cur_mins;
                if diff_mins <= 0 {
                    diff_mins += 24 * 60;
                }
                let secs = (diff_mins as u64) * 60;
                let label = s
                    .split_whitespace()
                    .skip_while(|t| {
                        matches!(
                            t.to_ascii_lowercase().as_str(),
                            "remind" | "me" | "timer" | "alarm" | "at"
                        )
                    })
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join(" ");
                let label = if label.is_empty() {
                    format!("Alarm {:02}:{:02}", hh, mm)
                } else {
                    label
                };
                return Some((label, now_unix.saturating_add(secs)));
            }
        }
    }
    None
}

fn parse_compact_duration_token(tok: &str) -> Option<u64> {
    let mut total = 0u64;
    let mut num = 0u64;
    let mut has_digit = false;
    let mut matched = false;
    for ch in tok.chars() {
        if let Some(d) = ch.to_digit(10) {
            num = num.saturating_mul(10).saturating_add(d as u64);
            has_digit = true;
        } else {
            if !has_digit {
                return None;
            }
            let mult = match ch {
                's' => 1,
                'm' => 60,
                'h' => 3600,
                _ => return None,
            };
            total = total.saturating_add(num.saturating_mul(mult));
            num = 0;
            has_digit = false;
            matched = true;
        }
    }
    if matched && !has_digit && total > 0 {
        Some(total.min(86_400 * 7))
    } else {
        None
    }
}

pub struct ReminderEngine {
    pub items: Vec<NotchReminder>,
    next_id: u64,
}

impl Default for ReminderEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ReminderEngine {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
        }
    }

    pub fn add_natural(&mut self, text: &str) -> Option<NotchReminder> {
        let now = now_unix_secs();
        let (label, due_unix) = parse_natural_reminder(text, now)?;
        let item = NotchReminder {
            id: self.next_id,
            label,
            due_unix,
            ringing: false,
            done: false,
        };
        self.next_id += 1;
        self.items.push(item.clone());
        self.items.sort_by_key(|r| r.due_unix);
        if self.items.len() > 16 {
            self.items.truncate(16);
        }
        Some(item)
    }

    pub fn add_quick_minutes(&mut self, mins: u64, label: &str) -> NotchReminder {
        let item = NotchReminder {
            id: self.next_id,
            label: label.to_string(),
            due_unix: now_unix_secs().saturating_add(mins.max(1) * 60),
            ringing: false,
            done: false,
        };
        self.next_id += 1;
        self.items.push(item.clone());
        self.items.sort_by_key(|r| r.due_unix);
        item
    }

    pub fn tick(&mut self) -> Option<String> {
        let now = now_unix_secs();
        let mut newly_due = None;
        for r in &mut self.items {
            if !r.done && !r.ringing && r.due_unix <= now {
                r.ringing = true;
                newly_due = Some(r.label.clone());
            }
        }
        if newly_due.is_some() {
            unsafe {
                let _ = MessageBeep(MB_ICONASTERISK.0);
            }
        }
        newly_due
    }

    pub fn snooze_ringing(&mut self, mins: u64) {
        let next_due = now_unix_secs().saturating_add(mins.max(1) * 60);
        for r in &mut self.items {
            if r.ringing {
                r.ringing = false;
                r.due_unix = next_due;
            }
        }
        self.items.sort_by_key(|r| r.due_unix);
    }

    pub fn dismiss_ringing(&mut self) {
        for r in &mut self.items {
            if r.ringing {
                r.ringing = false;
                r.done = true;
            }
        }
        self.items.retain(|r| !r.done);
    }

    pub fn next_active(&self) -> Option<&NotchReminder> {
        self.items.iter().find(|r| !r.done)
    }
}

// ============================================================================
// 4. FRAMETIME RING TRACKER (Fullscreen Game Mode Slim HUD Sparkline)
// ============================================================================

#[allow(dead_code)]
pub struct FrametimeTracker {
    samples_ms: VecDeque<f32>,
    last_tick: Instant,
}

impl Default for FrametimeTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
impl FrametimeTracker {
    pub fn new() -> Self {
        Self {
            samples_ms: VecDeque::with_capacity(64),
            last_tick: Instant::now(),
        }
    }

    pub fn record_frame(&mut self) {
        let dt_ms = (self.last_tick.elapsed().as_secs_f32() * 1000.0).clamp(1.0, 100.0);
        self.last_tick = Instant::now();
        self.push_ms(dt_ms);
    }

    pub fn push_ms(&mut self, ms: f32) {
        if self.samples_ms.len() >= 48 {
            self.samples_ms.pop_front();
        }
        self.samples_ms.push_back(ms.clamp(1.0, 100.0));
    }

    pub fn samples(&self) -> &VecDeque<f32> {
        &self.samples_ms
    }

    pub fn avg_fps(&self) -> u32 {
        if self.samples_ms.is_empty() {
            return 60;
        }
        let sum: f32 = self.samples_ms.iter().sum();
        let avg_ms = (sum / self.samples_ms.len() as f32).max(1.0);
        (1000.0 / avg_ms).round().clamp(1.0, 999.0) as u32
    }

    pub fn latest_ms(&self) -> f32 {
        self.samples_ms.back().copied().unwrap_or(16.6)
    }
}

// ============================================================================
// 5. MULTI-MONITOR FULL RECT ENUMERATION (All-Displays Mirroring)
// ============================================================================

pub fn enumerate_monitor_full_rects() -> Vec<(RECT, f32)> {
    struct Ctx {
        out: Vec<(RECT, f32)>,
    }
    unsafe extern "system" fn cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let mut dx = 96u32;
            let mut dy = 96u32;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let dpi_u = (dx.max(96) as f32 / 96.0).clamp(1.0, 3.0);
            ctx.out.push((mi.rcMonitor, dpi_u));
        }
        true.into()
    }
    let mut ctx = Ctx { out: Vec::new() };
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.out
}

// ============================================================================
// 6. NATIVE WINDOWS VOLUME / BRIGHTNESS OSD SUPPRESSOR (Zero-Injection Safe)
// ============================================================================

/// Pure geometry check identifying the narrow bottom-center Windows 11 hardware volume/brightness
/// flyout (`XamlExplorerHostIslandWindow`) while strictly excluding Start Menu, Action Center,
/// Taskbar, and regular application windows.
pub fn is_win11_volume_flyout_rect(rc: RECT, screen_w: i32, screen_h: i32) -> bool {
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if !(140..=390).contains(&w) || !(36..=112).contains(&h) {
        return false;
    }
    let cx = (rc.left + rc.right) / 2;
    let mon_cx = screen_w / 2;
    (cx - mon_cx).abs() <= 200 && rc.bottom >= screen_h - 240 && rc.top >= screen_h / 2
}

/// Safely hides Windows' native hardware Volume/Brightness OSD popup when AutumnDeck's own
/// Dynamic Notch HUD alert is actively displayed and `cfg.notch_hide_win_osd` is enabled.
pub fn suppress_native_win_osd_if_visible() -> bool {
    struct Ctx {
        screen_w: i32,
        screen_h: i32,
        hid_any: bool,
    }
    unsafe extern "system" fn enum_cb(hw: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if !IsWindowVisible(hw).as_bool() {
            return true.into();
        }
        let mut cls_buf = [0u16; 64];
        let len = GetClassNameW(hw, &mut cls_buf) as usize;
        if len == 0 {
            return true.into();
        }
        let cls = String::from_utf16_lossy(&cls_buf[..len]);
        let mut rc = RECT::default();
        if GetWindowRect(hw, &mut rc).is_err() {
            return true.into();
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;

        let is_legacy_osd = cls == "NativeHWNDHost"
            && (40..=440).contains(&w)
            && (40..=260).contains(&h)
            && FindWindowExW(Some(hw), None, windows::core::w!("DirectUIHWND"), None)
                .map(|c| !c.0.is_null())
                .unwrap_or(false);

        let is_win11_osd = cls == "XamlExplorerHostIslandWindow"
            && is_win11_volume_flyout_rect(rc, ctx.screen_w, ctx.screen_h);

        if is_legacy_osd || is_win11_osd {
            let _ = ShowWindow(hw, SW_HIDE);
            ctx.hid_any = true;
        }
        true.into()
    }
    let mut ctx = Ctx {
        screen_w: unsafe { GetSystemMetrics(SM_CXSCREEN).max(800) },
        screen_h: unsafe { GetSystemMetrics(SM_CYSCREEN).max(600) },
        hid_any: false,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.hid_any
}

// ============================================================================
// 7. REFRACTIVE LIQUID GLASS BACKDROP ENGINE (Zero-Flicker Wallpaper Refraction)
// ============================================================================

/// Applies authentic curved-lens optical refraction + subtle RGB chromatic dispersion along the
/// outer bezel of a blurred BGRA backdrop patch (`w × h`), producing premultiplied BGRA ready for
/// Direct2D bitmap upload. Zero DWM flicker and 100% visible in user screenshots!
pub fn apply_optical_glass_refraction_bgra(w: u32, h: u32, src_bgra: &[u8]) -> Vec<u8> {
    let wi = w as usize;
    let hi = h as usize;
    if wi < 4 || hi < 4 || src_bgra.len() < wi * hi * 4 {
        return Vec::new();
    }
    let mut out = vec![0u8; wi * hi * 4];
    let cx = (wi as f32 - 1.0) * 0.5;
    let cy = (hi as f32 - 1.0) * 0.5;
    let inv_rx = 1.0 / cx.max(1.0);
    let inv_ry = 1.0 / cy.max(1.0);

    let sample_ch = |fx: f32, fy: f32, ch: usize| -> f32 {
        let x0 = (fx.floor() as isize).clamp(0, wi as isize - 1) as usize;
        let y0 = (fy.floor() as isize).clamp(0, hi as isize - 1) as usize;
        let x1 = (x0 + 1).min(wi - 1);
        let y1 = (y0 + 1).min(hi - 1);
        let tx = (fx - fx.floor()).clamp(0.0, 1.0);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);
        let v00 = src_bgra[(y0 * wi + x0) * 4 + ch] as f32;
        let v10 = src_bgra[(y0 * wi + x1) * 4 + ch] as f32;
        let v01 = src_bgra[(y1 * wi + x0) * 4 + ch] as f32;
        let v11 = src_bgra[(y1 * wi + x1) * 4 + ch] as f32;
        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;
        top + (bot - top) * ty
    };

    for y in 0..hi {
        let ny = (y as f32 - cy) * inv_ry;
        let dy_edge = (1.0 - ny.abs()).max(0.0);
        for x in 0..wi {
            let nx = (x as f32 - cx) * inv_rx;
            let dx_edge = (1.0 - nx.abs()).max(0.0);
            // Sculpted rounded-capsule meniscus lens profile: stays crystal-clear across the core
            // and ramps sharply near the outer 30% curved glass collar to bend wallpaper ribbons!
            let min_edge = dx_edge.min(dy_edge);
            let corner_r = (nx * nx * 0.78 + ny * ny).sqrt();
            let rim_band = ((0.34 - min_edge) / 0.34).clamp(0.0, 1.0);
            let rim_curve = rim_band * rim_band * (3.0 - 2.0 * rim_band);
            let radial_bend = (corner_r * corner_r * corner_r * 0.10).min(0.28);
            let total_bend = (radial_bend + rim_curve * 0.24).min(0.36);

            let disp_x = -nx * total_bend * (wi as f32 * 0.115);
            let disp_y = -ny * total_bend * (hi as f32 * 0.165);

            // Real chromatic RGB prism dispersion strictly along the thick curved glass wall
            let prism = (rim_curve * 3.8 + (corner_r - 0.62).max(0.0) * 1.9).min(4.6);
            let bx = x as f32 + disp_x - nx * prism;
            let by = y as f32 + disp_y - ny * prism * 0.72;
            let gx = x as f32 + disp_x;
            let gy = y as f32 + disp_y;
            let rx = x as f32 + disp_x + nx * prism;
            let ry = y as f32 + disp_y + ny * prism * 0.72;

            let mut b = sample_ch(bx, by, 0);
            let mut g = sample_ch(gx, gy, 1);
            let mut r = sample_ch(rx, ry, 2);

            // Preserve rich real wallpaper colors (avoid washing amber/crimson into muddy blue-gray!)
            // with slight optical vibrancy boost along the curved glass rim.
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let sat_boost = 1.12 + rim_curve * 0.24;
            r = lum + (r - lum) * sat_boost;
            g = lum + (g - lum) * sat_boost;
            b = lum + (b - lum) * sat_boost;

            // Gentle crystal exposure balance + crisp wet outer Fresnel highlight lip
            let darken = if lum > 175.0 {
                0.70
            } else if lum > 110.0 {
                0.82
            } else {
                0.96
            };
            let fresnel = (rim_band * rim_band * rim_band) * 44.0;
            let b_out = (b * darken + 8.0 + fresnel * 1.05).clamp(0.0, 255.0) as u8;
            let g_out = (g * darken + 8.0 + fresnel * 1.02).clamp(0.0, 255.0) as u8;
            let r_out = (r * darken + 8.0 + fresnel * 1.00).clamp(0.0, 255.0) as u8;

            let off = (y * wi + x) * 4;
            out[off] = b_out;
            out[off + 1] = g_out;
            out[off + 2] = r_out;
            out[off + 3] = 255;
        }
    }
    out
}

/// Spawns a background worker that decodes & Gaussian-blurs the active desktop wallpaper behind
/// the Notch's exact top-center monitor rect, then applies optical glass refraction.
pub fn spawn_notch_refracted_backdrop(
    wp_path: String,
    mon_w: u32,
    mon_h: u32,
    canvas_w: u32,
    canvas_h: u32,
) -> mpsc::Receiver<Option<(u32, u32, Vec<u8>)>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("autumn-notch-refract".to_string())
        .spawn(move || {
            let mw = mon_w.max(640) as f32;
            let mh = mon_h.max(480) as f32;
            // Decode wallpaper at lightweight 512px width with gentle blur (radius 3) so vivid
            // wallpaper color ribbons survive to visibly bend along the curved Liquid Glass collar!
            let full_w = 512u32;
            let full_h = ((512.0 * mh / mw).round() as u32).clamp(180, 512);
            let Some(full_bgra) = crate::theme::decode_blurred_wallpaper_bgra(&wp_path, full_w, full_h, 3) else {
                let _ = tx.send(None);
                return;
            };
            // Crop the exact top-center patch matching the Notch canvas position on this monitor
            let frac_w = (canvas_w as f32 / mw).clamp(0.14, 0.85);
            let frac_h = (canvas_h as f32 / mh).clamp(0.12, 0.70);
            let cw = ((full_w as f32 * frac_w).round() as u32).clamp(64, full_w);
            let ch = ((full_h as f32 * frac_h).round() as u32).clamp(36, full_h);
            let x0 = (full_w - cw) / 2;
            let mut crop = vec![0u8; (cw * ch * 4) as usize];
            for y in 0..ch {
                let src_off = ((y * full_w + x0) * 4) as usize;
                let dst_off = (y * cw * 4) as usize;
                let row_len = (cw * 4) as usize;
                crop[dst_off..dst_off + row_len].copy_from_slice(&full_bgra[src_off..src_off + row_len]);
            }
            let refracted = apply_optical_glass_refraction_bgra(cw, ch, &crop);
            if refracted.is_empty() {
                let _ = tx.send(None);
            } else {
                let _ = tx.send(Some((cw, ch, refracted)));
            }
        })
        .ok();
    rx
}

// ============================================================================
// UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_pro_lrc_parser_and_lrclib_json_work() {
        let raw = "[offset:100]\n[00:10.50]First <00:10.80>line\n[00:15.00][00:30.00]Chorus line\n";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, 10_600);
        assert_eq!(lines[0].text, "First line");
        assert_eq!(lines[1].time_ms, 15_100);
        assert_eq!(lines[2].time_ms, 30_100);

        let track = LyricsTrackData {
            synced: lines,
            plain: Vec::new(),
            found: true,
        };
        assert_eq!(track.lines_at(12.0), (Some("First line"), Some("Chorus line")));
        assert_eq!(track.lines_at(16.0), (Some("Chorus line"), Some("Chorus line")));

        let json = r#"{"id":1,"syncedLyrics":"[00:05.00]Hello world\n[00:10.00]Next line","plainLyrics":"Hello world"}"#;
        let parsed = parse_lrclib_json(json);
        assert!(parsed.found);
        assert_eq!(parsed.synced.len(), 2);
        assert_eq!(parsed.synced[0].text, "Hello world");

        // Issue #35: `/api/search` returns an array where item 0 frequently has `"syncedLyrics": null`
        // while item 1 or 2 has real synced LRC — must skip null items and pick the synced duration match!
        let search_array = r#"[
            {"id":1,"duration":180,"syncedLyrics":null,"plainLyrics":"Plain only line"},
            {"id":2,"duration":310,"syncedLyrics":"[00:04.00]Long remix line","plainLyrics":"Long remix"},
            {"id":3,"duration":214,"syncedLyrics":"[00:08.00]Exact track lyric","plainLyrics":"Exact"}
        ]"#;
        let best = parse_lrclib_json_for_duration(search_array, 215.0);
        assert!(best.found);
        assert_eq!(best.synced.len(), 1);
        assert_eq!(best.synced[0].text, "Exact track lyric");

        // Rapid track switches (Song 1 -> Song 2 -> Song 3) over the persistent channel must never
        // drop Song 2/3 or wedge `in_flight`, and transient errors must NOT permanently poison cache.
        let mut eng = LyricsEngine::new();
        let k1 = ("artist1".to_string(), "song1".to_string());
        let k2 = ("artist2".to_string(), "song2".to_string());
        eng.active_key = Some(k2.clone());
        eng.in_flight.insert(k1.clone());
        eng.in_flight.insert(k2.clone());
        let _ = eng.tx.send((
            k1.clone(),
            LyricsFetchOutcome {
                data: LyricsTrackData {
                    synced: parse_lrc("[00:01.00]Old song line"),
                    plain: Vec::new(),
                    found: true,
                },
                transient_error: false,
            },
        ));
        let _ = eng.tx.send((
            k2.clone(),
            LyricsFetchOutcome {
                data: LyricsTrackData {
                    synced: parse_lrc("[00:02.00]Next song synced line"),
                    plain: Vec::new(),
                    found: true,
                },
                transient_error: false,
            },
        ));
        assert!(eng.poll(), "active track arrival must notify UI repaint");
        assert!(!eng.is_loading());
        assert_eq!(
            eng.active_data().and_then(|d| d.lines_at(3.0).0),
            Some("Next song synced line")
        );

        let k3 = ("artist3".to_string(), "song3".to_string());
        eng.active_key = Some(k3.clone());
        eng.in_flight.insert(k3.clone());
        let _ = eng.tx.send((
            k3.clone(),
            LyricsFetchOutcome {
                data: LyricsTrackData::default(),
                transient_error: true,
            },
        ));
        let _ = eng.poll();
        assert!(
            !eng.cache.contains_key(&k3),
            "transient network error must not permanently poison lyrics cache"
        );
    }

    #[test]
    fn notch_pro_natural_reminders_work() {
        let base = 1_700_000_000u64;
        let (lbl, due) = parse_natural_reminder("20m brew tea", base).expect("20m");
        assert_eq!(lbl, "brew tea");
        assert_eq!(due, base + 20 * 60);

        let (lbl2, due2) = parse_natural_reminder("in 2 hours ship build", base).expect("2h");
        assert_eq!(lbl2, "ship build");
        assert_eq!(due2, base + 7200);

        let (lbl3, due3) = parse_natural_reminder("1h30m standup", base).expect("1h30m");
        assert_eq!(lbl3, "standup");
        assert_eq!(due3, base + 5400);

        let mut eng = ReminderEngine::new();
        let added = eng.add_quick_minutes(10, "Stretch").id;
        assert_eq!(eng.next_active().map(|r| r.id), Some(added));
    }

    #[test]
    fn notch_pro_frametime_tracker_works() {
        let mut ft = FrametimeTracker::new();
        for _ in 0..48 {
            ft.push_ms(16.66);
        }
        assert_eq!(ft.samples().len(), 48);
        assert!((ft.avg_fps() as i32 - 60).abs() <= 1);
        assert!((ft.latest_ms() - 16.66).abs() < 0.05);
    }

    #[test]
    fn notch_pro_win11_volume_flyout_classifier_is_safe() {
        // Real Win11 bottom-center volume flyout on 1920x1080 (~220x64 centered at bottom)
        assert!(is_win11_volume_flyout_rect(
            RECT { left: 850, top: 960, right: 1070, bottom: 1024 },
            1920,
            1080
        ));
        // Must NEVER match Start Menu (~640x720)
        assert!(!is_win11_volume_flyout_rect(
            RECT { left: 640, top: 300, right: 1280, bottom: 1020 },
            1920,
            1080
        ));
        // Must NEVER match Action Center / Quick Settings (bottom-right corner)
        assert!(!is_win11_volume_flyout_rect(
            RECT { left: 1540, top: 620, right: 1900, bottom: 1020 },
            1920,
            1080
        ));
        // Must NEVER match Taskbar (full width 1920x48)
        assert!(!is_win11_volume_flyout_rect(
            RECT { left: 0, top: 1032, right: 1920, bottom: 1080 },
            1920,
            1080
        ));
    }

    #[test]
    fn notch_pro_optical_glass_refraction_produces_valid_pbgra() {
        let (w, h) = (96u32, 48u32);
        let mut src = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                src[off] = ((x * 255) / w) as u8;
                src[off + 1] = ((y * 255) / h) as u8;
                src[off + 2] = 200;
                src[off + 3] = 255;
            }
        }
        let out = apply_optical_glass_refraction_bgra(w, h, &src);
        assert_eq!(out.len(), src.len());
        // Edge pixels should differ from unrefracted center due to curved lens bend + dispersion
        assert!(out.chunks_exact(4).all(|p| p[3] == 255));
        assert_ne!(out[0..3], src[0..3]);
    }
}
