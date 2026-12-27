//! Batch 4 Live Feeds & Smart Rules engines for Dynamic Notch (100% Free, zero external crates):
//! 1. Windows Notifications Mirror (`Windows.UI.Notifications.Management.UserNotificationListener`)
//!    running asynchronously off the UI thread with instant Dismiss + Settings link fallback.
//! 2. AI Coding Agent Live Status Hook Server (`127.0.0.1:47831` loopback-only HTTP POST `/event`)
//!    for Claude Code, Codex CLI, Gemini CLI, Cursor, Windsurf, or any local script, with one-click
//!    `Focus Window` to jump straight back to the waiting IDE/terminal.
//! 3. Per-App Visibility Rules (`vlc.exe:hide;code.exe:slim;photoshop.exe:keep`) evaluated cleanly
//!    from the active foreground process basename.
//! 4. Night Light Guard for Creative Apps (Photoshop, Lightroom, Premiere, DaVinci Resolve, Figma,
//!    Blender, Affinity, After Effects, etc.) warning when Windows Night Light is skewing colors.
//! 5. Render / Export Folder Watcher polling growing video/design export files off-thread and
//!    surfacing live export progress + completion alerts in the Dynamic Notch.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

pub const AGENT_HOOK_PORT: u16 = 47831;

// ============================================================================
// 1. WINDOWS NOTIFICATIONS MIRROR (WinRT UserNotificationListener)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NoticeAccessStatus {
    #[default]
    Unknown,
    Allowed,
    Denied,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirroredNotice {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub time_label: String,
}

#[derive(Debug)]
struct NoticePollResult {
    status: NoticeAccessStatus,
    items: Vec<MirroredNotice>,
}

fn format_now_short_time() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}

fn poll_winrt_notifications_already_ro_init() -> NoticePollResult {
    let outcome = (|| -> windows::core::Result<NoticePollResult> {
        let listener = UserNotificationListener::Current()?;
        let access = listener.GetAccessStatus()?;
        if access != UserNotificationListenerAccessStatus::Allowed {
            let status = if access == UserNotificationListenerAccessStatus::Denied {
                NoticeAccessStatus::Denied
            } else {
                NoticeAccessStatus::Unknown
            };
            return Ok(NoticePollResult { status, items: Vec::new() });
        }
        let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let count = list.Size().unwrap_or(0).min(16);
        let generic_key = KnownNotificationBindings::ToastGeneric().unwrap_or_else(|_| HSTRING::from("ToastGeneric"));
        let mut items = Vec::with_capacity(count as usize);

        for i in 0..count {
            let Ok(un) = list.GetAt(i) else { continue };
            let id = un.Id().unwrap_or(0);
            let app_name = un
                .AppInfo()
                .ok()
                .and_then(|ai| ai.DisplayInfo().ok())
                .and_then(|di| di.DisplayName().ok())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Windows".to_string());

            let mut texts = Vec::new();
            if let Ok(notif) = un.Notification() {
                if let Ok(vis) = notif.Visual() {
                    if let Ok(binding) = vis.GetBinding(&generic_key) {
                        if let Ok(elems) = binding.GetTextElements() {
                            let tc = elems.Size().unwrap_or(0).min(4);
                            for t_idx in 0..tc {
                                if let Ok(el) = elems.GetAt(t_idx) {
                                    if let Ok(s) = el.Text() {
                                        let trimmed = s.to_string().trim().to_string();
                                        if !trimmed.is_empty() {
                                            texts.push(trimmed);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let title = texts.first().cloned().unwrap_or_else(|| app_name.clone());
            let body = if texts.len() > 1 {
                texts[1..].join(" · ")
            } else {
                String::new()
            };

            // Convert WinRT DateTime (100ns ticks since 1601-01-01 UTC) to clean local HH:MM
            let time_label = un
                .CreationTime()
                .ok()
                .and_then(|dt| format_winrt_datetime_hhmm(dt.UniversalTime))
                .unwrap_or_else(format_now_short_time);

            items.push(MirroredNotice { id, app_name, title, body, time_label });
        }
        items.reverse(); // Newest first
        Ok(NoticePollResult { status: NoticeAccessStatus::Allowed, items })
    })();
    outcome.unwrap_or(NoticePollResult {
        status: NoticeAccessStatus::Unavailable,
        items: Vec::new(),
    })
}

fn format_winrt_datetime_hhmm(filetime_100ns: i64) -> Option<String> {
    const EPOCH_DIFF_SECS: i64 = 11_644_473_600;
    let utc_secs = (filetime_100ns / 10_000_000) - EPOCH_DIFF_SECS;
    if utc_secs <= 0 {
        return None;
    }
    // Derive local timezone offset cleanly from current Win32 local clock vs UTC epoch
    let now_utc = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let st = unsafe { GetLocalTime() };
    let loc_tod = st.wHour as i64 * 3600 + st.wMinute as i64 * 60 + st.wSecond as i64;
    let utc_tod = now_utc.rem_euclid(86_400);
    let mut tz_off = loc_tod - utc_tod;
    if tz_off > 43_200 {
        tz_off -= 86_400;
    } else if tz_off < -43_200 {
        tz_off += 86_400;
    }
    let tod = (utc_secs + tz_off).rem_euclid(86_400);
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    Some(format!("{:02}:{:02}", hh, mm))
}

pub fn open_win_notification_settings() {
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:privacy-notifications"),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );
    }
}

pub fn request_notification_access_async() {
    let _ = thread::Builder::new()
        .name("autumn-notif-access".to_string())
        .spawn(|| {
            unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
            let ok = (|| -> windows::core::Result<bool> {
                let listener = UserNotificationListener::Current()?;
                let status = listener.RequestAccessAsync()?.join()?;
                Ok(status == UserNotificationListenerAccessStatus::Allowed)
            })()
            .unwrap_or(false);
            unsafe { RoUninitialize(); }
            if !ok {
                open_win_notification_settings();
            }
        });
}

pub struct NotificationMirrorEngine {
    pub status: NoticeAccessStatus,
    pub items: Vec<MirroredNotice>,
    seen_ids: HashSet<u32>,
    baseline_loaded: bool,
    worker_req_tx: Option<mpsc::Sender<()>>,
    worker_res_rx: Option<mpsc::Receiver<NoticePollResult>>,
    poll_in_flight: bool,
    last_poll: Instant,
}

impl Default for NotificationMirrorEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationMirrorEngine {
    pub fn new() -> Self {
        Self {
            status: NoticeAccessStatus::Unknown,
            items: Vec::new(),
            seen_ids: HashSet::new(),
            baseline_loaded: false,
            worker_req_tx: None,
            worker_res_rx: None,
            poll_in_flight: false,
            last_poll: Instant::now() - Duration::from_secs(10),
        }
    }

    /// Gracefully stops the single persistent WinRT notification worker when Notch is disabled.
    pub fn stop(&mut self) {
        self.worker_req_tx = None;
        self.worker_res_rx = None;
        self.poll_in_flight = false;
    }

    fn ensure_worker(&mut self) {
        if self.worker_req_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<()>();
        let (res_tx, res_rx) = mpsc::channel::<NoticePollResult>();
        let spawned = thread::Builder::new()
            .name("autumn-notif-worker".to_string())
            .spawn(move || {
                let ro_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };
                while req_rx.recv().is_ok() {
                    let res = poll_winrt_notifications_already_ro_init();
                    if res_tx.send(res).is_err() {
                        break;
                    }
                }
                if ro_ok {
                    unsafe {
                        RoUninitialize();
                    }
                }
            });
        if spawned.is_ok() {
            self.worker_req_tx = Some(req_tx);
            self.worker_res_rx = Some(res_rx);
        }
    }

    /// Non-blocking poll on ONE persistent WinRT MTA worker (zero per-poll thread churn!).
    /// Automatically backs off to 60s when Notification Access is Unavailable/Denied.
    pub fn tick(&mut self, enabled: bool) -> Option<MirroredNotice> {
        if !enabled {
            if self.worker_req_tx.is_some() {
                self.stop();
            }
            return None;
        }
        let mut newest_arrival = None;
        if let Some(ref rx) = self.worker_res_rx {
            while let Ok(res) = rx.try_recv() {
                self.poll_in_flight = false;
                self.status = res.status;
                if res.status == NoticeAccessStatus::Allowed {
                    if !self.baseline_loaded {
                        for it in &res.items {
                            self.seen_ids.insert(it.id);
                        }
                        self.baseline_loaded = true;
                    } else {
                        for it in &res.items {
                            if self.seen_ids.insert(it.id) && newest_arrival.is_none() {
                                newest_arrival = Some(it.clone());
                            }
                        }
                    }
                    self.items = res.items;
                    if self.seen_ids.len() > 256 {
                        self.seen_ids.clear();
                        for it in &self.items {
                            self.seen_ids.insert(it.id);
                        }
                    }
                }
            }
        }
        let poll_interval = match self.status {
            NoticeAccessStatus::Unavailable | NoticeAccessStatus::Denied => Duration::from_secs(60),
            _ => Duration::from_millis(4000),
        };
        if !self.poll_in_flight && self.last_poll.elapsed() >= poll_interval {
            self.last_poll = Instant::now();
            self.ensure_worker();
            if let Some(ref tx) = self.worker_req_tx {
                if tx.send(()).is_ok() {
                    self.poll_in_flight = true;
                } else {
                    self.stop();
                }
            }
        }
        newest_arrival
    }

    pub fn dismiss(&mut self, id: u32) {
        self.items.retain(|n| n.id != id);
        if id != 0 {
            let _ = thread::Builder::new()
                .name("autumn-notif-dismiss".to_string())
                .spawn(move || {
                    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
                    if let Ok(listener) = UserNotificationListener::Current() {
                        let _ = listener.RemoveNotification(id);
                    }
                    unsafe { RoUninitialize(); }
                });
        }
    }

    pub fn clear_all(&mut self) {
        let ids: Vec<u32> = self.items.iter().map(|n| n.id).filter(|&i| i != 0).collect();
        self.items.clear();
        if !ids.is_empty() {
            let _ = thread::Builder::new()
                .name("autumn-notif-clear".to_string())
                .spawn(move || {
                    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
                    if let Ok(listener) = UserNotificationListener::Current() {
                        for id in ids {
                            let _ = listener.RemoveNotification(id);
                        }
                    }
                    unsafe { RoUninitialize(); }
                });
        }
    }

    pub fn push_synthetic(&mut self, app_name: &str, title: &str, body: &str) -> MirroredNotice {
        let n = MirroredNotice {
            id: 0,
            app_name: app_name.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            time_label: format_now_short_time(),
        };
        self.status = NoticeAccessStatus::Allowed;
        self.items.insert(0, n.clone());
        if self.items.len() > 16 {
            self.items.truncate(16);
        }
        n
    }
}

// ============================================================================
// 2. AI CODING AGENT LIVE STATUS HOOK SERVER (127.0.0.1:47831)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgentStatusKind {
    Running,
    Approval,
    Done,
    Error,
}

impl AgentStatusKind {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "approval" | "waiting" | "waiting_approval" | "permission" | "input" | "ask" => Self::Approval,
            "done" | "complete" | "completed" | "finished" | "success" | "ok" => Self::Done,
            "error" | "failed" | "fail" | "blocked" => Self::Error,
            _ => Self::Running,
        }
    }

    pub fn accent_rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Running => (138, 152, 255),  // Luminous indigo-violet sparkle
            Self::Approval => (248, 166, 66),  // Warm amber attention glow (Sheet D #02!)
            Self::Done => (66, 214, 138),      // Crisp emerald completion
            Self::Error => (255, 86, 82),      // Crimson alert
        }
    }
}

#[derive(Clone, Debug)]
pub struct AgentFeedEvent {
    pub agent: String,
    pub status: AgentStatusKind,
    pub message: String,
    pub window_hint: String,
    pub time_label: String,
    #[allow(dead_code)]
    pub received_at: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgentGateDecision {
    Allow,
    Deny,
}

#[derive(Debug)]
pub struct PendingAgentGate {
    #[allow(dead_code)]
    pub id: u64,
    pub agent: String,
    pub project: String,
    #[allow(dead_code)]
    pub tool: String,
    pub command: String,
    pub window_hint: String,
    pub created_at: Instant,
    pub expires_at: Instant,
    reply_tx: Option<mpsc::Sender<AgentGateDecision>>,
}

impl PendingAgentGate {
    pub fn synthetic(agent: &str, project: &str, tool: &str, command: &str, window_hint: &str) -> Self {
        let now = Instant::now();
        Self {
            id: NEXT_AGENT_GATE_ID.fetch_add(1, Ordering::Relaxed),
            agent: agent.to_string(),
            project: project.to_string(),
            tool: tool.to_string(),
            command: command.to_string(),
            window_hint: window_hint.to_string(),
            created_at: now,
            expires_at: now + Duration::from_secs(55),
            reply_tx: None,
        }
    }

    pub fn resolve(&mut self, decision: AgentGateDecision) {
        if let Some(tx) = self.reply_tx.take() {
            let _ = tx.send(decision);
        }
    }
}

#[derive(Clone, Debug)]
pub struct AgentLiveSession {
    pub agent: String,
    pub project: String,
    pub activity: String,
    pub window_hint: String,
    pub started_at: Instant,
    pub last_update: Instant,
}

#[derive(Debug)]
pub enum AgentHookMessage {
    Event(AgentFeedEvent),
    SessionStart {
        agent: String,
        project: String,
        activity: String,
        window_hint: String,
    },
    SessionUpdate {
        agent: String,
        project: String,
        activity: String,
        window_hint: String,
    },
    SessionEnd {
        agent: String,
        project: String,
        summary: String,
        window_hint: String,
    },
    GateRequest(PendingAgentGate),
}

static NEXT_AGENT_GATE_ID: AtomicU64 = AtomicU64::new(1);

pub fn sample_agent_hook_curl() -> &'static str {
    "curl.exe -s --fail --connect-timeout 1 -m 58 -X POST \"http://127.0.0.1:47831/hook?agent=claude&event=PreToolUse\" -H \"Content-Type: application/json\" --data-binary @- || echo {}"
}

fn extract_json_str(body: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let idx = body.find(&pat)?;
    let rest = body[idx + pat.len()..].trim_start();
    let after_colon = rest.strip_prefix(':')?.trim_start();
    let after_q = after_colon.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = after_q.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            return Some(out);
        }
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push(' '),
                Some('t') => out.push(' '),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(o) => out.push(o),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    None
}

pub fn parse_agent_event_json(body: &str) -> Option<AgentFeedEvent> {
    let agent = extract_json_str(body, "agent")
        .or_else(|| extract_json_str(body, "tool"))
        .or_else(|| extract_json_str(body, "source"))
        .unwrap_or_else(|| "AI Agent".to_string());
    let status_raw = extract_json_str(body, "status")
        .or_else(|| extract_json_str(body, "state"))
        .or_else(|| extract_json_str(body, "event"))
        .unwrap_or_else(|| "running".to_string());
    let message = extract_json_str(body, "message")
        .or_else(|| extract_json_str(body, "summary"))
        .or_else(|| extract_json_str(body, "text"))
        .unwrap_or_else(|| {
            match AgentStatusKind::from_str_loose(&status_raw) {
                AgentStatusKind::Approval => "Waiting for Approval".to_string(),
                AgentStatusKind::Done => "Task completed".to_string(),
                AgentStatusKind::Error => "Needs attention".to_string(),
                AgentStatusKind::Running => "Working…".to_string(),
            }
        });
    let window_hint = extract_json_str(body, "hwnd_title")
        .or_else(|| extract_json_str(body, "window"))
        .unwrap_or_default();

    Some(AgentFeedEvent {
        agent: agent.chars().take(28).collect(),
        status: AgentStatusKind::from_str_loose(&status_raw),
        message: message.chars().take(80).collect(),
        window_hint: window_hint.chars().take(64).collect(),
        time_label: format_now_short_time(),
        received_at: Instant::now(),
    })
}

fn find_http_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((pos, 4));
    }
    buf.windows(2).position(|w| w == b"\n\n").map(|pos| (pos, 2))
}

fn read_full_http_request(stream: &mut TcpStream) -> Option<(String, String, String)> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_meta = None;
    while buf.len() < 32_768 {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_http_header_end(&buf) {
                    header_meta = Some(pos);
                    break;
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    let (hend, sep_len) = header_meta?;
    let head = String::from_utf8_lossy(&buf[..hend]).into_owned();
    let mut lines = head.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut content_len: usize = 0;
    let mut expect_continue = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kt = k.trim();
            if kt.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0).min(262_144);
            } else if kt.eq_ignore_ascii_case("expect")
                && v.trim().to_ascii_lowercase().contains("100-continue")
            {
                expect_continue = true;
            }
        }
    }
    if expect_continue {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let body_start = hend + sep_len;
    let mut body = Vec::with_capacity(content_len.min(65_536));
    if body_start < buf.len() {
        let slice = &buf[body_start..];
        let take = if content_len > 0 {
            slice.len().min(content_len)
        } else {
            slice.len()
        };
        body.extend_from_slice(&slice[..take]);
    }
    while content_len > 0 && body.len() < content_len {
        let want = (content_len - body.len()).min(tmp.len());
        match stream.read(&mut tmp[..want]) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&tmp[..n]),
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let body_str = String::from_utf8_lossy(&body).trim().to_string();
    Some((method, target, body_str))
}

fn parse_query_param(target: &str, key: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case(key) {
                return Some(v.replace("%20", " ").replace('+', " "));
            }
        }
    }
    None
}

fn clean_one_line(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut prev_ws = false;
    for ch in raw.trim().chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !prev_ws && !out.is_empty() {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
        if out.chars().count() >= max_chars {
            break;
        }
    }
    out.trim().to_string()
}

fn basename_of_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .chars()
        .take(28)
        .collect()
}

fn json_str_at<'a>(val: &'a JsonVal, path: &[&str]) -> Option<&'a str> {
    let mut cur = val;
    for &key in path {
        cur = cur.obj_get(key)?;
    }
    match cur {
        JsonVal::Str(s) if !s.trim().is_empty() => Some(s.as_str()),
        _ => None,
    }
}

fn json_first_arr_str<'a>(val: &'a JsonVal, key: &str) -> Option<&'a str> {
    match val.obj_get(key)? {
        JsonVal::Arr(items) => items.iter().find_map(|v| match v {
            JsonVal::Str(s) if !s.trim().is_empty() => Some(s.as_str()),
            _ => None,
        }),
        _ => None,
    }
}

fn agent_kind_from_slug(slug: &str) -> (Option<AgentIntegrationKind>, String, String) {
    match slug.trim().to_ascii_lowercase().as_str() {
        "antigravity" | "agy" => (
            Some(AgentIntegrationKind::Antigravity),
            "Antigravity".to_string(),
            "Antigravity".to_string(),
        ),
        "claude" | "claude-code" | "claudecode" => (
            Some(AgentIntegrationKind::ClaudeCode),
            "Claude Code".to_string(),
            "Claude".to_string(),
        ),
        "gemini" | "gemini-cli" | "geminicli" => (
            Some(AgentIntegrationKind::GeminiCli),
            "Gemini CLI".to_string(),
            "Gemini".to_string(),
        ),
        "cursor" => (
            Some(AgentIntegrationKind::Cursor),
            "Cursor".to_string(),
            "Cursor".to_string(),
        ),
        other if !other.is_empty() => (None, clean_one_line(slug, 24), clean_one_line(slug, 24)),
        _ => (None, "AI Agent".to_string(), String::new()),
    }
}

/// Policy controlling when the Dynamic Notch pauses AI Coding Agent tool execution with an Allow/Deny prompt.
/// Defaults to `FollowApp` so the Notch never double-prompts over Antigravity / Claude / Cursor's own
/// `Request Review` / `Auto` / `Turbo` permission settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AgentGateMode {
    /// Respect the IDE's own permission mode (`Request Review` / `Auto` / `Turbo`): never block `PreToolUse`,
    /// show live compact timer/status, and for Claude Code honor native `PermissionRequest` when Claude asks.
    #[default]
    FollowApp = 0,
    /// Auto-allow normal commands silently; only prompt in the Notch for destructive shell commands.
    RiskyOnly = 1,
    /// Strict opt-in mode: prompt Allow / Deny before every shell command.
    AskAll = 2,
}

impl AgentGateMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::RiskyOnly,
            2 => Self::AskAll,
            _ => Self::FollowApp,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::FollowApp => Self::RiskyOnly,
            Self::RiskyOnly => Self::AskAll,
            Self::AskAll => Self::FollowApp,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FollowApp => "Follow App",
            Self::RiskyOnly => "Risky Only",
            Self::AskAll => "Ask All",
        }
    }
}

/// Deterministic classifier for genuinely destructive shell commands used by `AgentGateMode::RiskyOnly`.
pub fn is_risky_shell_command(cmd: &str) -> bool {
    let low = cmd.to_ascii_lowercase();
    let patterns = [
        "rm -rf",
        "rm -fr",
        "rm -r ",
        "sudo rm",
        "del /s",
        "del /f",
        "rmdir /s",
        "rd /s",
        "git push --force",
        "git push -f",
        "git reset --hard",
        "git clean -f",
        "git clean -df",
        "git clean -xf",
        "drop table",
        "drop database",
        "truncate table",
        "format ",
        "diskpart",
        "bcdedit",
        "reg delete",
        "shutdown ",
        "stop-computer",
        "restart-computer",
        "cipher /w",
        "mkfs",
        "dd if=",
        "chmod -r 777",
    ];
    if patterns.iter().any(|p| low.contains(p)) {
        return true;
    }
    if low.contains("remove-item") && (low.contains("-recurse") || low.contains("-force")) {
        return true;
    }
    false
}

fn format_hook_protocol_response(
    kind: Option<AgentIntegrationKind>,
    is_gate: bool,
    is_permission_request: bool,
    decision: AgentGateDecision,
) -> String {
    match kind {
        Some(AgentIntegrationKind::Antigravity) => {
            if !is_gate {
                "{}".to_string()
            } else if decision == AgentGateDecision::Allow {
                r#"{"decision":"allow"}"#.to_string()
            } else {
                r#"{"decision":"deny","reason":"Denied from AutumnDeck Notch"}"#.to_string()
            }
        }
        Some(AgentIntegrationKind::ClaudeCode) => {
            if is_permission_request {
                if decision == AgentGateDecision::Allow {
                    r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#.to_string()
                } else {
                    r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"Denied from AutumnDeck Notch"}}}"#.to_string()
                }
            } else if !is_gate {
                "{}".to_string()
            } else if decision == AgentGateDecision::Allow {
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"}}"#.to_string()
            } else {
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"Denied from AutumnDeck Notch"}}"#.to_string()
            }
        }
        Some(AgentIntegrationKind::GeminiCli) => {
            if decision == AgentGateDecision::Allow {
                r#"{"decision":"allow"}"#.to_string()
            } else {
                r#"{"decision":"deny","reason":"Denied from AutumnDeck Notch"}"#.to_string()
            }
        }
        Some(AgentIntegrationKind::Cursor) => {
            if !is_gate {
                "{}".to_string()
            } else if decision == AgentGateDecision::Allow {
                r#"{"permission":"allow"}"#.to_string()
            } else {
                r#"{"permission":"deny","user_message":"Denied from AutumnDeck Notch","agent_message":"User denied this command from AutumnDeck Notch."}"#.to_string()
            }
        }
        None => {
            if decision == AgentGateDecision::Allow {
                r#"{"ok":true,"decision":"allow"}"#.to_string()
            } else {
                r#"{"ok":true,"decision":"deny"}"#.to_string()
            }
        }
    }
}

fn write_json_http_200(stream: &mut TcpStream, json_body: &str) {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        json_body.len(),
        json_body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn handle_agent_http_connection(
    mut stream: TcpStream,
    tx: mpsc::Sender<AgentHookMessage>,
    gate_mode: Arc<std::sync::atomic::AtomicU8>,
    stop_flag: Arc<AtomicBool>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

    let Some((method, target, body)) = read_full_http_request(&mut stream) else {
        return;
    };
    if method == "GET" && target.starts_with("/health") {
        write_json_http_200(&mut stream, r#"{"ok":true,"app":"AutumnDeck"}"#);
        return;
    }
    if method == "OPTIONS" {
        let _ = stream.write_all(
            b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n",
        );
        return;
    }

    // 1. Rich Interactive Code Island Hook Endpoint (`POST /hook?agent=...&event=...`)
    if method == "POST" && target.starts_with("/hook") {
        let agent_slug = parse_query_param(&target, "agent").unwrap_or_default();
        let event_q = parse_query_param(&target, "event").unwrap_or_default();
        let (kind, agent_name, default_win) = agent_kind_from_slug(&agent_slug);

        let parsed = if !body.is_empty() {
            JsonParser::new(&body).parse_value()
        } else {
            None
        };

        let event_name = if !event_q.is_empty() {
            event_q
        } else {
            parsed
                .as_ref()
                .and_then(|v| {
                    json_str_at(v, &["hook_event_name"])
                        .or_else(|| json_str_at(v, &["hookEventName"]))
                        .or_else(|| json_str_at(v, &["event"]))
                })
                .unwrap_or("PreInvocation")
                .to_string()
        };

        let project = parsed
            .as_ref()
            .and_then(|v| {
                json_str_at(v, &["cwd"])
                    .or_else(|| json_str_at(v, &["workspace_dir"]))
                    .or_else(|| json_first_arr_str(v, "workspacePaths"))
                    .or_else(|| json_first_arr_str(v, "workspace_roots"))
            })
            .map(basename_of_path)
            .unwrap_or_default();

        let tool_name = parsed
            .as_ref()
            .and_then(|v| {
                json_str_at(v, &["toolCall", "name"])
                    .or_else(|| json_str_at(v, &["tool_name"]))
                    .or_else(|| json_str_at(v, &["tool"]))
            })
            .map(|s| clean_one_line(s, 28))
            .unwrap_or_else(|| {
                if event_name.eq_ignore_ascii_case("beforeShellExecution") {
                    "Shell".to_string()
                } else {
                    "Command".to_string()
                }
            });

        let command_or_detail = parsed
            .as_ref()
            .and_then(|v| {
                json_str_at(v, &["toolCall", "args", "CommandLine"])
                    .or_else(|| json_str_at(v, &["toolCall", "args", "command"]))
                    .or_else(|| json_str_at(v, &["toolCall", "args", "Path"]))
                    .or_else(|| json_str_at(v, &["toolCall", "args", "TargetFile"]))
                    .or_else(|| json_str_at(v, &["tool_input", "command"]))
                    .or_else(|| json_str_at(v, &["tool_input", "CommandLine"]))
                    .or_else(|| json_str_at(v, &["tool_input", "file_path"]))
                    .or_else(|| json_str_at(v, &["tool_input", "path"]))
                    .or_else(|| json_str_at(v, &["command"]))
                    .or_else(|| json_str_at(v, &["message"]))
            })
            .map(|s| clean_one_line(s, 76))
            .unwrap_or_default();

        let window_hint = if !default_win.is_empty() {
            default_win
        } else {
            agent_name.clone()
        };

        let ev_low = event_name.to_ascii_lowercase();
        match ev_low.as_str() {
            "preinvocation" | "beforeagent" => {
                let _ = tx.send(AgentHookMessage::SessionStart {
                    agent: agent_name,
                    project,
                    activity: "Thinking…".to_string(),
                    window_hint,
                });
                let resp = format_hook_protocol_response(kind, false, false, AgentGateDecision::Allow);
                write_json_http_200(&mut stream, &resp);
                return;
            }
            "posttooluse" | "aftertool" => {
                let _ = tx.send(AgentHookMessage::SessionUpdate {
                    agent: agent_name,
                    project,
                    activity: "Thinking…".to_string(),
                    window_hint,
                });
                let resp = format_hook_protocol_response(kind, false, false, AgentGateDecision::Allow);
                write_json_http_200(&mut stream, &resp);
                return;
            }
            "stop" | "afteragent" => {
                let _ = tx.send(AgentHookMessage::SessionEnd {
                    agent: agent_name,
                    project,
                    summary: "Finished — ready for review".to_string(),
                    window_hint,
                });
                let resp = format_hook_protocol_response(kind, false, false, AgentGateDecision::Allow);
                write_json_http_200(&mut stream, &resp);
                return;
            }
            "notification" => {
                let msg = if !command_or_detail.is_empty() {
                    command_or_detail
                } else {
                    "Needs your attention".to_string()
                };
                let full_msg = if project.is_empty() {
                    msg
                } else {
                    format!("{} · {}", project, msg)
                };
                let _ = tx.send(AgentHookMessage::Event(AgentFeedEvent {
                    agent: agent_name,
                    status: AgentStatusKind::Approval,
                    message: full_msg.chars().take(80).collect(),
                    window_hint,
                    time_label: format_now_short_time(),
                    received_at: Instant::now(),
                }));
                let resp = format_hook_protocol_response(kind, false, false, AgentGateDecision::Allow);
                write_json_http_200(&mut stream, &resp);
                return;
            }
            "permissionrequest" => {
                // Dedicated native permission hook (Claude Code): fires ONLY when the IDE itself asks!
                let cmd_display = if !command_or_detail.is_empty() {
                    command_or_detail
                } else {
                    format!("Run {}", tool_name)
                };
                let _ = tx.send(AgentHookMessage::SessionUpdate {
                    agent: agent_name.clone(),
                    project: project.clone(),
                    activity: cmd_display.clone(),
                    window_hint: window_hint.clone(),
                });
                let decision = if !stop_flag.load(Ordering::Relaxed) {
                    let (reply_tx, reply_rx) = mpsc::channel();
                    let now = Instant::now();
                    let gate = PendingAgentGate {
                        id: NEXT_AGENT_GATE_ID.fetch_add(1, Ordering::Relaxed),
                        agent: agent_name,
                        project,
                        tool: tool_name,
                        command: cmd_display,
                        window_hint,
                        created_at: now,
                        expires_at: now + Duration::from_secs(55),
                        reply_tx: Some(reply_tx),
                    };
                    let _ = tx.send(AgentHookMessage::GateRequest(gate));
                    let deadline = Instant::now() + Duration::from_secs(55);
                    let mut dec = AgentGateDecision::Allow;
                    while Instant::now() < deadline && !stop_flag.load(Ordering::Relaxed) {
                        match reply_rx.recv_timeout(Duration::from_millis(50)) {
                            Ok(d) => {
                                dec = d;
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    dec
                } else {
                    AgentGateDecision::Allow
                };
                let resp = format_hook_protocol_response(kind, true, true, decision);
                write_json_http_200(&mut stream, &resp);
                return;
            }
            "pretooluse" | "beforetool" | "beforeshellexecution" => {
                let cmd_display = if !command_or_detail.is_empty() {
                    command_or_detail
                } else {
                    format!("Run {}", tool_name)
                };
                let _ = tx.send(AgentHookMessage::SessionUpdate {
                    agent: agent_name.clone(),
                    project: project.clone(),
                    activity: cmd_display.clone(),
                    window_hint: window_hint.clone(),
                });

                let mode = AgentGateMode::from_u8(gate_mode.load(Ordering::Relaxed));
                let should_gate = match mode {
                    AgentGateMode::FollowApp => false,
                    AgentGateMode::RiskyOnly => is_risky_shell_command(&cmd_display),
                    AgentGateMode::AskAll => true,
                };

                if should_gate && !stop_flag.load(Ordering::Relaxed) {
                    let (reply_tx, reply_rx) = mpsc::channel();
                    let now = Instant::now();
                    let gate = PendingAgentGate {
                        id: NEXT_AGENT_GATE_ID.fetch_add(1, Ordering::Relaxed),
                        agent: agent_name.clone(),
                        project: project.clone(),
                        tool: tool_name,
                        command: cmd_display.clone(),
                        window_hint: window_hint.clone(),
                        created_at: now,
                        expires_at: now + Duration::from_secs(55),
                        reply_tx: Some(reply_tx),
                    };
                    let _ = tx.send(AgentHookMessage::GateRequest(gate));

                    // Wait up to 55s for Allow / Deny click in Notch; always fail-open on timeout or app exit.
                    let deadline = Instant::now() + Duration::from_secs(55);
                    let mut decision = AgentGateDecision::Allow;
                    while Instant::now() < deadline && !stop_flag.load(Ordering::Relaxed) {
                        match reply_rx.recv_timeout(Duration::from_millis(50)) {
                            Ok(d) => {
                                decision = d;
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                decision = AgentGateDecision::Allow;
                                break;
                            }
                        }
                    }
                    let resp = format_hook_protocol_response(kind, true, false, decision);
                    write_json_http_200(&mut stream, &resp);
                    return;
                } else {
                    let msg = if project.is_empty() {
                        cmd_display
                    } else {
                        format!("{} · {}", project, cmd_display)
                    };
                    let _ = tx.send(AgentHookMessage::Event(AgentFeedEvent {
                        agent: agent_name,
                        status: AgentStatusKind::Running,
                        message: msg.chars().take(80).collect(),
                        window_hint,
                        time_label: format_now_short_time(),
                        received_at: Instant::now(),
                    }));
                    // In FollowApp mode, return `{}` (passthrough) so the IDE's own Request Review / Auto / Turbo decides!
                    let resp = format_hook_protocol_response(
                        kind,
                        mode != AgentGateMode::FollowApp,
                        false,
                        AgentGateDecision::Allow,
                    );
                    write_json_http_200(&mut stream, &resp);
                    return;
                }
            }
            _ => {
                let resp = format_hook_protocol_response(kind, false, false, AgentGateDecision::Allow);
                write_json_http_200(&mut stream, &resp);
                return;
            }
        }
    }

    // 2. Legacy Simple JSON Event Endpoint (`POST /event`)
    if !body.is_empty() {
        if let Some(ev) = parse_agent_event_json(&body) {
            let _ = tx.send(AgentHookMessage::Event(ev));
            write_json_http_200(&mut stream, r#"{"ok":true}"#);
            return;
        }
    }
    let _ = stream.write_all(
        b"HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{\"ok\":false}",
    );
}

pub struct AgentHookServer {
    pub port: u16,
    stop_flag: Arc<AtomicBool>,
    gate_mode: Arc<std::sync::atomic::AtomicU8>,
    rx: mpsc::Receiver<AgentHookMessage>,
}

impl AgentHookServer {
    pub fn start(port: u16) -> Option<Self> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = TcpListener::bind(addr).ok()?;
        let bound_port = listener.local_addr().ok()?.port();
        let _ = listener.set_nonblocking(true);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let gate_mode = Arc::new(std::sync::atomic::AtomicU8::new(AgentGateMode::FollowApp as u8));
        let gate_clone = Arc::clone(&gate_mode);
        let (tx, rx) = mpsc::channel();

        thread::Builder::new()
            .name("autumn-agent-hook".to_string())
            .spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if stop_clone.load(Ordering::Relaxed) {
                                break;
                            }
                            let tx_c = tx.clone();
                            let gate_c = Arc::clone(&gate_clone);
                            let stop_c = Arc::clone(&stop_clone);
                            let _ = thread::Builder::new()
                                .name("autumn-agent-conn".to_string())
                                .spawn(move || {
                                    handle_agent_http_connection(stream, tx_c, gate_c, stop_c);
                                });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .ok()?;

        Some(Self {
            port: bound_port,
            stop_flag,
            gate_mode,
            rx,
        })
    }

    pub fn set_gate_mode(&self, mode: AgentGateMode) {
        self.gate_mode.store(mode as u8, Ordering::Relaxed);
    }

    pub fn try_drain_messages(&self) -> Vec<AgentHookMessage> {
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            out.push(msg);
        }
        out
    }

    #[allow(dead_code)]
    pub fn try_drain(&self) -> Vec<AgentFeedEvent> {
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            if let AgentHookMessage::Event(ev) = msg {
                out.push(ev);
            }
        }
        out
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], self.port)),
            Duration::from_millis(60),
        );
    }
}

impl Drop for AgentHookServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Brings the matching IDE or terminal window (from `window_hint` or common coding IDEs) to front.
/// Matches BOTH window title AND process executable basename (e.g. `antigravity.exe`, `code.exe`, `cursor.exe`)
/// so apps whose window titles only show the open project/conversation still focus reliably.
pub fn focus_agent_ide_window(window_hint: &str) -> bool {
    struct SearchCtx {
        hint_lower: String,
        exact_found: Option<HWND>,
        fallback_found: Option<HWND>,
    }
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        crate::diagnostics::guard_ffi(
            "notch_feeds::focus_agent_enum_cb",
            || BOOL(1),
            || enum_cb_inner(hwnd, lparam),
        )
    }
    unsafe fn enum_cb_inner(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let ctx = &mut *(lparam.0 as *mut SearchCtx);
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return BOOL(1);
        }
        let safe_len = (len as usize).min(buf.len());
        let title = String::from_utf16_lossy(&buf[..safe_len]).to_ascii_lowercase();
        let exe = hwnd_exe_lower(hwnd).unwrap_or_default();
        if exe == "autumndeck.exe" {
            return BOOL(1);
        }
        let exe_stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        if !ctx.hint_lower.is_empty()
            && (title.contains(&ctx.hint_lower)
                || (!exe_stem.is_empty() && (exe_stem.contains(&ctx.hint_lower) || ctx.hint_lower.contains(exe_stem))))
        {
            ctx.exact_found = Some(hwnd);
            return BOOL(0);
        }
        if ctx.fallback_found.is_none() {
            let title_hit = [
                "antigravity",
                "visual studio code",
                "cursor",
                "windsurf",
                "windows terminal",
                "powershell",
                "claude",
                "codex",
                "gemini",
            ]
            .iter()
            .any(|kw| title.contains(kw));
            let exe_hit = matches!(
                exe.as_str(),
                "antigravity.exe"
                    | "code.exe"
                    | "cursor.exe"
                    | "windsurf.exe"
                    | "windowsterminal.exe"
                    | "wt.exe"
                    | "pwsh.exe"
                    | "powershell.exe"
            );
            if title_hit || exe_hit {
                ctx.fallback_found = Some(hwnd);
            }
        }
        BOOL(1)
    }

    let mut ctx = SearchCtx {
        hint_lower: window_hint.trim().to_ascii_lowercase(),
        exact_found: None,
        fallback_found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut SearchCtx as isize));
        if let Some(hw) = ctx.exact_found.or(ctx.fallback_found) {
            if IsIconic(hw).as_bool() {
                let _ = ShowWindow(hw, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hw);
            return true;
        }
    }
    false
}

// ============================================================================
// 3. PER-APP VISIBILITY RULES & FOREGROUND EXE INSPECTOR
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerAppNotchRule {
    Hide,
    Slim,
    Keep,
}

impl PerAppNotchRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hide => "hide",
            Self::Slim => "slim",
            Self::Keep => "keep",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "hide" | "off" => Some(Self::Hide),
            "slim" | "lip" | "minimal" => Some(Self::Slim),
            "keep" | "show" | "always" => Some(Self::Keep),
            _ => None,
        }
    }
}

/// Parses `"vlc.exe:hide;code.exe:slim;photoshop.exe:keep"` cleanly into normalized pairs.
pub fn parse_per_app_rules(raw: &str) -> Vec<(String, PerAppNotchRule)> {
    let mut out = Vec::new();
    for entry in raw.split([';', ',', '\n']) {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((exe, action)) = trimmed.split_once(':').or_else(|| trimmed.split_once('=')) else {
            continue;
        };
        let mut exe_l = exe.trim().to_ascii_lowercase();
        if exe_l.is_empty() {
            continue;
        }
        if !exe_l.ends_with(".exe") {
            exe_l.push_str(".exe");
        }
        if let Some(rule) = PerAppNotchRule::from_str_loose(action) {
            if let Some(pos) = out.iter().position(|(k, _): &(String, PerAppNotchRule)| k == &exe_l) {
                out[pos].1 = rule;
            } else {
                out.push((exe_l, rule));
            }
        }
    }
    out
}

pub fn serialize_per_app_rules(rules: &[(String, PerAppNotchRule)]) -> String {
    rules
        .iter()
        .map(|(exe, r)| format!("{}:{}", exe.trim().to_ascii_lowercase(), r.as_str()))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn toggle_per_app_rule(raw: &str, exe: &str, target: PerAppNotchRule) -> String {
    let mut rules = parse_per_app_rules(raw);
    let mut key = exe.trim().to_ascii_lowercase();
    if !key.ends_with(".exe") {
        key.push_str(".exe");
    }
    if let Some(pos) = rules.iter().position(|(k, _)| k == &key) {
        if rules[pos].1 == target {
            rules.remove(pos);
        } else {
            rules[pos].1 = target;
        }
    } else {
        rules.push((key, target));
    }
    serialize_per_app_rules(&rules)
}

pub fn match_per_app_rule(raw: &str, fg_exe_lower: &str) -> Option<PerAppNotchRule> {
    if raw.trim().is_empty() || fg_exe_lower.is_empty() {
        return None;
    }
    parse_per_app_rules(raw)
        .into_iter()
        .find(|(exe, _)| exe == fg_exe_lower)
        .map(|(_, rule)| rule)
}

fn hwnd_exe_lower(hwnd: HWND) -> Option<String> {
    if hwnd.0.is_null() {
        return None;
    }
    unsafe {
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return None;
        };
        let mut buf = [0u16; 512];
        let mut sz = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_h, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut sz).is_ok();
        let _ = CloseHandle(proc_h);
        if !ok || sz == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..sz as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
    }
}

/// Returns lowercase executable basename (e.g. `"photoshop.exe"`) of the current foreground window.
pub fn active_foreground_exe_lower() -> Option<String> {
    unsafe { hwnd_exe_lower(GetForegroundWindow()) }
}

// ============================================================================
// 4. NIGHT LIGHT GUARD FOR CREATIVE APPS (Nano Banana Sheet D #03 Top)
// ============================================================================

/// Returns clean display name when the active foreground app is a color-critical creative tool.
pub fn creative_app_display_name(exe_lower: &str) -> Option<&'static str> {
    match exe_lower {
        "photoshop.exe" => Some("Photoshop"),
        "lightroom.exe" | "lightroomclassic.exe" => Some("Lightroom"),
        "illustrator.exe" => Some("Illustrator"),
        "adobe premiere pro.exe" | "premiere.exe" => Some("Premiere Pro"),
        "afterfx.exe" => Some("After Effects"),
        "resolve.exe" | "davinciresolve.exe" => Some("DaVinci Resolve"),
        "blender.exe" => Some("Blender"),
        "figma.exe" => Some("Figma"),
        "affinityphoto2.exe" | "photo.exe" => Some("Affinity Photo"),
        "affinitydesigner2.exe" | "designer.exe" => Some("Affinity Designer"),
        "captureone.exe" => Some("Capture One"),
        "krita.exe" => Some("Krita"),
        "gimp-2.10.exe" | "gimp-3.0.exe" | "gimp.exe" => Some("GIMP"),
        "clipstudiopaint.exe" => Some("Clip Studio"),
        "substance 3d painter.exe" => Some("Substance Painter"),
        _ => None,
    }
}

#[derive(Default)]
pub struct NightLightGuardState {
    warned_apps: HashSet<String>,
    prev_night_on: bool,
}

impl NightLightGuardState {
    /// Returns `Some(app_display_name)` once per creative app whenever Night Light is ON
    /// and the user focuses a color-critical app (resets cleanly when Night Light turns OFF).
    pub fn evaluate(&mut self, enabled: bool, night_light_on: bool, fg_exe_lower: &str) -> Option<&'static str> {
        if !night_light_on {
            if self.prev_night_on {
                self.warned_apps.clear();
            }
            self.prev_night_on = false;
            return None;
        }
        self.prev_night_on = true;
        if !enabled {
            return None;
        }
        let app_name = creative_app_display_name(fg_exe_lower)?;
        if self.warned_apps.insert(fg_exe_lower.to_string()) {
            Some(app_name)
        } else {
            None
        }
    }
}

// ============================================================================
// 5. RENDER / EXPORT FOLDER WATCHER (Nano Banana Sheet D #03 Bottom)
// ============================================================================

#[derive(Clone, Debug)]
pub struct ActiveRenderExport {
    pub path: PathBuf,
    pub file_name: String,
    pub bytes: u64,
    pub rate_mb_s: f32,
    pub progress_est: f32,
    pub completed: bool,
}

#[derive(Clone, Debug)]
struct TrackedFile {
    bytes: u64,
    first_bytes: u64,
    seen_growth: bool,
    stable_ticks: u8,
    last_sample_ms: u64,
    rate_mb_s: f32,
}

fn is_render_export_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "wav" | "flac" | "mp3" | "exr" | "psd" | "blend" | "zip" | "png"
    )
}

pub fn default_render_watch_dirs(custom_dir: &str) -> Vec<PathBuf> {
    let trimmed = custom_dir.trim();
    if !trimmed.is_empty() {
        return vec![PathBuf::from(trimmed)];
    }
    let mut dirs = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        dirs.push(profile.join("Videos"));
        dirs.push(profile.join("Desktop"));
    }
    dirs
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn snapshot_recent_render_files(dirs: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let now = SystemTime::now();
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten().take(96) {
            let path = entry.path();
            if !is_render_export_ext(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let Ok(mtime) = meta.modified() else { continue };
            let age = now.duration_since(mtime).unwrap_or(Duration::from_secs(999));
            if age <= Duration::from_secs(16) && meta.len() > 0 {
                out.push((path, meta.len()));
            }
        }
    }
    out
}

pub struct RenderExportWatcher {
    tracked: HashMap<PathBuf, TrackedFile>,
    pub active: Option<ActiveRenderExport>,
    rx: Option<mpsc::Receiver<Vec<(PathBuf, u64)>>>,
    last_poll: Instant,
}

impl Default for RenderExportWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderExportWatcher {
    pub fn new() -> Self {
        Self {
            tracked: HashMap::new(),
            active: None,
            rx: None,
            last_poll: Instant::now() - Duration::from_secs(10),
        }
    }

    /// Processes a fresh file-size snapshot deterministically (also used directly in unit tests!).
    /// Returns `Some(ActiveRenderExport)` with `completed == true` the instant an export finishes!
    pub fn apply_snapshot(&mut self, files: Vec<(PathBuf, u64)>, now_ms: u64) -> Option<ActiveRenderExport> {
        let mut seen_now = HashSet::new();
        let mut completed_now = None;
        let mut growing_best: Option<ActiveRenderExport> = None;

        for (path, bytes) in files {
            seen_now.insert(path.clone());
            let entry = self.tracked.entry(path.clone()).or_insert(TrackedFile {
                bytes,
                first_bytes: bytes,
                seen_growth: false,
                stable_ticks: 0,
                last_sample_ms: now_ms,
                rate_mb_s: 0.0,
            });
            if bytes > entry.bytes {
                let dt_s = ((now_ms.saturating_sub(entry.last_sample_ms)) as f32 / 1000.0).max(0.25);
                let delta = (bytes - entry.bytes) as f32;
                entry.rate_mb_s = (delta / (1024.0 * 1024.0)) / dt_s;
                entry.bytes = bytes;
                entry.seen_growth = true;
                entry.stable_ticks = 0;
                entry.last_sample_ms = now_ms;
                let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("Export").to_string();
                let grown = bytes.saturating_sub(entry.first_bytes) as f32;
                // Smooth asymptotic progress fill based on bytes written when target size is unknown
                let prog = (0.18 + 0.74 * (grown / (grown + 40.0 * 1024.0 * 1024.0))).clamp(0.18, 0.94);
                let exp = ActiveRenderExport {
                    path: path.clone(),
                    file_name: fname,
                    bytes,
                    rate_mb_s: entry.rate_mb_s,
                    progress_est: prog,
                    completed: false,
                };
                if growing_best.as_ref().map(|g| bytes > g.bytes).unwrap_or(true) {
                    growing_best = Some(exp);
                }
            } else if entry.seen_growth {
                entry.stable_ticks = entry.stable_ticks.saturating_add(1);
                if entry.stable_ticks == 2 {
                    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("Export").to_string();
                    completed_now = Some(ActiveRenderExport {
                        path: path.clone(),
                        file_name: fname,
                        bytes,
                        rate_mb_s: 0.0,
                        progress_est: 1.0,
                        completed: true,
                    });
                    entry.seen_growth = false;
                }
            }
        }
        self.tracked.retain(|p, _| seen_now.contains(p));
        self.active = growing_best;
        completed_now
    }

    /// Non-blocking tick polling the watch folder every 2.2s on a worker thread (0ms UI I/O!).
    pub fn tick(&mut self, custom_dir: &str, paused_by_own_rec: bool) -> (bool, Option<ActiveRenderExport>) {
        if paused_by_own_rec {
            self.active = None;
            return (false, None);
        }
        let mut changed = false;
        let mut finished = None;
        if let Some(ref rx) = self.rx {
            if let Ok(files) = rx.try_recv() {
                self.rx = None;
                let prev_name = self.active.as_ref().map(|a| (a.file_name.clone(), a.bytes));
                finished = self.apply_snapshot(files, now_epoch_ms());
                let cur_name = self.active.as_ref().map(|a| (a.file_name.clone(), a.bytes));
                if prev_name != cur_name || finished.is_some() {
                    changed = true;
                }
            }
        } else if self.last_poll.elapsed() >= Duration::from_millis(2200) {
            self.last_poll = Instant::now();
            let dirs = default_render_watch_dirs(custom_dir);
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            let _ = thread::Builder::new()
                .name("autumn-render-watch".to_string())
                .spawn(move || {
                    let _ = tx.send(snapshot_recent_render_files(&dirs));
                });
        }
        (changed, finished)
    }
}

// ============================================================================
// 6. ONE-CLICK AI CODING AGENT HOOK AUTO-INSTALLER (Zero Manual JSON Editing!)
// ============================================================================

const AUTUMN_HOOK_MARKER: &str = "127.0.0.1:47831/";
const AUTUMN_LEGACY_HOOK_MARKER: &str = "127.0.0.1:47831/event";
const AUTUMN_V2_HOOK_MARKER: &str = "127.0.0.1:47831/hook";
const AUTUMN_ANTIGRAVITY_HOOK_KEY: &str = "autumndeck-notch";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgentIntegrationKind {
    Antigravity = 0,
    ClaudeCode = 1,
    GeminiCli = 2,
    Cursor = 3,
}

impl AgentIntegrationKind {
    pub const ALL: [Self; 4] = [
        Self::Antigravity,
        Self::ClaudeCode,
        Self::GeminiCli,
        Self::Cursor,
    ];

    pub fn from_index(idx: u8) -> Self {
        match idx {
            0 => Self::Antigravity,
            1 => Self::ClaudeCode,
            2 => Self::GeminiCli,
            _ => Self::Cursor,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::ClaudeCode => "Claude Code",
            Self::GeminiCli => "Gemini CLI",
            Self::Cursor => "Cursor",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::ClaudeCode => "Claude",
            Self::GeminiCli => "Gemini",
            Self::Cursor => "Cursor",
        }
    }

    pub fn config_path_in_home(self, home: &Path) -> PathBuf {
        match self {
            Self::Antigravity => home.join(".gemini").join("config").join("hooks.json"),
            Self::ClaudeCode => home.join(".claude").join("settings.json"),
            Self::GeminiCli => home.join(".gemini").join("settings.json"),
            Self::Cursor => home.join(".cursor").join("hooks.json"),
        }
    }

    pub fn config_path(self) -> Option<PathBuf> {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
        Some(self.config_path_in_home(&home))
    }

    pub fn is_detected_in_home(self, home: &Path) -> bool {
        match self {
            Self::Antigravity => {
                home.join(".gemini").join("config").exists()
                    || home.join(".gemini").join("antigravity").exists()
            }
            Self::ClaudeCode => home.join(".claude").exists(),
            Self::GeminiCli => home.join(".gemini").join("settings.json").exists(),
            Self::Cursor => home.join(".cursor").exists(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct AgentIntegrationSnapshot {
    pub connected: [bool; 4],
    pub detected: [bool; 4],
}

pub fn snapshot_agent_integrations() -> AgentIntegrationSnapshot {
    let mut snap = AgentIntegrationSnapshot::default();
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return snap;
    };
    for (i, kind) in AgentIntegrationKind::ALL.iter().enumerate() {
        snap.detected[i] = kind.is_detected_in_home(&home);
        let p = kind.config_path_in_home(&home);
        snap.connected[i] = is_agent_hook_installed_at(*kind, &p);
    }
    snap
}

pub fn is_agent_hook_installed_at(kind: AgentIntegrationKind, path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    match kind {
        AgentIntegrationKind::Antigravity => {
            raw.contains(AUTUMN_ANTIGRAVITY_HOOK_KEY) && raw.contains(AUTUMN_HOOK_MARKER)
        }
        _ => raw.contains(AUTUMN_HOOK_MARKER),
    }
}

fn build_interactive_hook_cmd(
    agent_slug: &str,
    event: &str,
    timeout_secs: u16,
    fallback_json: &str,
) -> String {
    format!(
        r#"curl.exe -s --fail --connect-timeout 1 -m {} -X POST "http://127.0.0.1:{}/hook?agent={}&event={}" -H "Content-Type: application/json" --data-binary @- || echo {}"#,
        timeout_secs, AGENT_HOOK_PORT, agent_slug, event, fallback_json
    )
}

/// Automatically upgrades any already-connected v1 static `/event` hooks to v2 interactive
/// Code Island `/hook` hooks (zero user friction; preserves all non-AutumnDeck hooks).
pub fn upgrade_legacy_installed_hooks() {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return;
    };
    for kind in AgentIntegrationKind::ALL {
        let p = kind.config_path_in_home(&home);
        let Ok(raw) = std::fs::read_to_string(&p) else {
            continue;
        };
        if (raw.contains(AUTUMN_LEGACY_HOOK_MARKER) && !raw.contains(AUTUMN_V2_HOOK_MARKER))
            || (kind == AgentIntegrationKind::ClaudeCode
                && raw.contains(AUTUMN_V2_HOOK_MARKER)
                && !raw.contains("PermissionRequest"))
        {
            let _ = set_agent_hook_installed_at(kind, &p, true);
        }
    }
}

/// Toggle one-click hook installation for the given AI Coding Agent.
/// Returns `Ok(true)` if now connected, `Ok(false)` if cleanly disconnected.
pub fn toggle_agent_integration(kind: AgentIntegrationKind) -> Result<bool, String> {
    let path = kind
        .config_path()
        .ok_or_else(|| "USERPROFILE not set".to_string())?;
    let currently_on = is_agent_hook_installed_at(kind, &path);
    set_agent_hook_installed_at(kind, &path, !currently_on)?;
    Ok(!currently_on)
}

/// Losslessly installs or removes AutumnDeck's interactive Code Island hook entries inside
/// the target JSON config file, preserving every existing key, setting, and user hook untouched.
pub fn set_agent_hook_installed_at(
    kind: AgentIntegrationKind,
    path: &Path,
    install: bool,
) -> Result<(), String> {
    let mut root = if path.exists() {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("read failed: {}", e))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            JsonVal::Obj(Vec::new())
        } else {
            let parsed = JsonParser::new(trimmed)
                .parse_value()
                .ok_or_else(|| "Existing config is not valid JSON — refusing to overwrite".to_string())?;
            match parsed {
                JsonVal::Obj(_) => parsed,
                _ => return Err("Existing config root is not a JSON object".to_string()),
            }
        }
    } else {
        if !install {
            return Ok(());
        }
        JsonVal::Obj(Vec::new())
    };

    match kind {
        AgentIntegrationKind::Antigravity => {
            if install {
                let hook_obj = JsonVal::Obj(vec![
                    (
                        "PreInvocation".to_string(),
                        JsonVal::Arr(vec![JsonVal::Obj(vec![
                            ("type".to_string(), JsonVal::Str("command".to_string())),
                            (
                                "command".to_string(),
                                JsonVal::Str(build_interactive_hook_cmd(
                                    "antigravity",
                                    "PreInvocation",
                                    3,
                                    "{}",
                                )),
                            ),
                            ("timeout".to_string(), JsonVal::Num("5".to_string())),
                        ])]),
                    ),
                    (
                        "PreToolUse".to_string(),
                        JsonVal::Arr(vec![JsonVal::Obj(vec![
                            ("matcher".to_string(), JsonVal::Str("run_command".to_string())),
                            (
                                "hooks".to_string(),
                                JsonVal::Arr(vec![JsonVal::Obj(vec![
                                    ("type".to_string(), JsonVal::Str("command".to_string())),
                                    (
                                        "command".to_string(),
                                        JsonVal::Str(build_interactive_hook_cmd(
                                            "antigravity",
                                            "PreToolUse",
                                            58,
                                            "{}",
                                        )),
                                    ),
                                    ("timeout".to_string(), JsonVal::Num("65".to_string())),
                                ])]),
                            ),
                        ])]),
                    ),
                    (
                        "PostToolUse".to_string(),
                        JsonVal::Arr(vec![JsonVal::Obj(vec![
                            ("matcher".to_string(), JsonVal::Str("run_command".to_string())),
                            (
                                "hooks".to_string(),
                                JsonVal::Arr(vec![JsonVal::Obj(vec![
                                    ("type".to_string(), JsonVal::Str("command".to_string())),
                                    (
                                        "command".to_string(),
                                        JsonVal::Str(build_interactive_hook_cmd(
                                            "antigravity",
                                            "PostToolUse",
                                            3,
                                            "{}",
                                        )),
                                    ),
                                    ("timeout".to_string(), JsonVal::Num("5".to_string())),
                                ])]),
                            ),
                        ])]),
                    ),
                    (
                        "Stop".to_string(),
                        JsonVal::Arr(vec![JsonVal::Obj(vec![
                            ("type".to_string(), JsonVal::Str("command".to_string())),
                            (
                                "command".to_string(),
                                JsonVal::Str(build_interactive_hook_cmd(
                                    "antigravity",
                                    "Stop",
                                    3,
                                    "{}",
                                )),
                            ),
                            ("timeout".to_string(), JsonVal::Num("5".to_string())),
                        ])]),
                    ),
                ]);
                root.obj_set(AUTUMN_ANTIGRAVITY_HOOK_KEY, hook_obj);
            } else {
                root.obj_remove(AUTUMN_ANTIGRAVITY_HOOK_KEY);
            }
        }
        AgentIntegrationKind::ClaudeCode => {
            let hooks = root.obj_get_or_insert_obj("hooks");
            strip_autumn_entries_from_event_arr(hooks, "PermissionRequest");
            strip_autumn_entries_from_event_arr(hooks, "PreToolUse");
            strip_autumn_entries_from_event_arr(hooks, "PostToolUse");
            strip_autumn_entries_from_event_arr(hooks, "Notification");
            strip_autumn_entries_from_event_arr(hooks, "Stop");
            if install {
                let make_group = |matcher: Option<&str>, event: &str, timeout_s: u16| {
                    let mut fields = Vec::new();
                    if let Some(m) = matcher {
                        fields.push(("matcher".to_string(), JsonVal::Str(m.to_string())));
                    }
                    fields.push((
                        "hooks".to_string(),
                        JsonVal::Arr(vec![JsonVal::Obj(vec![
                            ("type".to_string(), JsonVal::Str("command".to_string())),
                            (
                                "command".to_string(),
                                JsonVal::Str(build_interactive_hook_cmd(
                                    "claude",
                                    event,
                                    timeout_s,
                                    "{}",
                                )),
                            ),
                            (
                                "timeout".to_string(),
                                JsonVal::Num((timeout_s + 5).to_string()),
                            ),
                        ])]),
                    ));
                    JsonVal::Obj(fields)
                };
                hooks
                    .obj_get_or_insert_arr("PermissionRequest")
                    .push(make_group(None, "PermissionRequest", 58));
                hooks
                    .obj_get_or_insert_arr("PreToolUse")
                    .push(make_group(Some("Bash"), "PreToolUse", 58));
                hooks
                    .obj_get_or_insert_arr("PostToolUse")
                    .push(make_group(Some("Bash"), "PostToolUse", 3));
                hooks
                    .obj_get_or_insert_arr("Notification")
                    .push(make_group(None, "Notification", 3));
                hooks
                    .obj_get_or_insert_arr("Stop")
                    .push(make_group(None, "Stop", 3));
            }
            prune_empty_hooks_obj(&mut root);
        }
        AgentIntegrationKind::GeminiCli => {
            let hooks = root.obj_get_or_insert_obj("hooks");
            strip_autumn_entries_from_event_arr(hooks, "BeforeAgent");
            strip_autumn_entries_from_event_arr(hooks, "BeforeTool");
            strip_autumn_entries_from_event_arr(hooks, "Notification");
            strip_autumn_entries_from_event_arr(hooks, "AfterAgent");
            if install {
                let make_group = |matcher: &str, event: &str, timeout_s: u16| {
                    JsonVal::Obj(vec![
                        ("matcher".to_string(), JsonVal::Str(matcher.to_string())),
                        (
                            "hooks".to_string(),
                            JsonVal::Arr(vec![JsonVal::Obj(vec![
                                (
                                    "name".to_string(),
                                    JsonVal::Str(AUTUMN_ANTIGRAVITY_HOOK_KEY.to_string()),
                                ),
                                ("type".to_string(), JsonVal::Str("command".to_string())),
                                (
                                    "command".to_string(),
                                    JsonVal::Str(build_interactive_hook_cmd(
                                        "gemini",
                                        event,
                                        timeout_s,
                                        r#"{"decision":"allow"}"#,
                                    )),
                                ),
                                (
                                    "timeout".to_string(),
                                    JsonVal::Num(((timeout_s as u32 + 5) * 1000).to_string()),
                                ),
                            ])]),
                        ),
                    ])
                };
                hooks
                    .obj_get_or_insert_arr("BeforeAgent")
                    .push(make_group("*", "BeforeAgent", 3));
                hooks
                    .obj_get_or_insert_arr("BeforeTool")
                    .push(make_group("run_shell_command", "BeforeTool", 58));
                hooks
                    .obj_get_or_insert_arr("Notification")
                    .push(make_group("*", "Notification", 3));
                hooks
                    .obj_get_or_insert_arr("AfterAgent")
                    .push(make_group("*", "AfterAgent", 3));
            }
            prune_empty_hooks_obj(&mut root);
        }
        AgentIntegrationKind::Cursor => {
            if install && root.obj_get("version").is_none() {
                root.obj_set("version", JsonVal::Num("1".to_string()));
            }
            let hooks = root.obj_get_or_insert_obj("hooks");
            strip_autumn_entries_from_event_arr(hooks, "beforeShellExecution");
            strip_autumn_entries_from_event_arr(hooks, "stop");
            if install {
                hooks
                    .obj_get_or_insert_arr("beforeShellExecution")
                    .push(JsonVal::Obj(vec![
                        (
                            "command".to_string(),
                            JsonVal::Str(build_interactive_hook_cmd(
                                "cursor",
                                "beforeShellExecution",
                                58,
                                r#"{"permission":"allow"}"#,
                            )),
                        ),
                        ("timeout".to_string(), JsonVal::Num("65".to_string())),
                    ]));
                hooks.obj_get_or_insert_arr("stop").push(JsonVal::Obj(vec![
                    (
                        "command".to_string(),
                        JsonVal::Str(build_interactive_hook_cmd("cursor", "stop", 3, "{}")),
                    ),
                    ("timeout".to_string(), JsonVal::Num("5".to_string())),
                ]));
            }
            prune_empty_hooks_obj(&mut root);
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {}", e))?;
    }
    let mut out = String::with_capacity(512);
    root.write_pretty(&mut out, 0);
    out.push('\n');
    std::fs::write(path, out).map_err(|e| format!("write failed: {}", e))
}

fn json_val_mentions_autumn(v: &JsonVal) -> bool {
    match v {
        JsonVal::Str(s) => s.contains(AUTUMN_HOOK_MARKER) || s == AUTUMN_ANTIGRAVITY_HOOK_KEY,
        JsonVal::Arr(items) => items.iter().any(json_val_mentions_autumn),
        JsonVal::Obj(pairs) => pairs.iter().any(|(_, val)| json_val_mentions_autumn(val)),
        _ => false,
    }
}

fn strip_autumn_entries_from_event_arr(hooks_obj: &mut JsonVal, event_key: &str) {
    let remove_key = if let Some(JsonVal::Arr(arr)) = hooks_obj.obj_get_mut(event_key) {
        arr.retain(|item| !json_val_mentions_autumn(item));
        arr.is_empty()
    } else {
        false
    };
    if remove_key {
        hooks_obj.obj_remove(event_key);
    }
}

fn prune_empty_hooks_obj(root: &mut JsonVal) {
    let empty = matches!(root.obj_get("hooks"), Some(JsonVal::Obj(pairs)) if pairs.is_empty());
    if empty {
        root.obj_remove("hooks");
    }
}

/// Minimal zero-dependency lossless JSON DOM (preserves key order & exact number formatting).
#[derive(Clone, Debug, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn obj_get(&self, key: &str) -> Option<&JsonVal> {
        if let JsonVal::Obj(pairs) = self {
            pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
        } else {
            None
        }
    }

    fn obj_get_mut(&mut self, key: &str) -> Option<&mut JsonVal> {
        if let JsonVal::Obj(pairs) = self {
            pairs.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
        } else {
            None
        }
    }

    fn obj_set(&mut self, key: &str, val: JsonVal) {
        if let JsonVal::Obj(pairs) = self {
            if let Some((_, existing)) = pairs.iter_mut().find(|(k, _)| k == key) {
                *existing = val;
            } else {
                pairs.push((key.to_string(), val));
            }
        }
    }

    fn obj_remove(&mut self, key: &str) {
        if let JsonVal::Obj(pairs) = self {
            pairs.retain(|(k, _)| k != key);
        }
    }

    fn obj_get_or_insert_obj(&mut self, key: &str) -> &mut JsonVal {
        if !matches!(self, JsonVal::Obj(_)) {
            *self = JsonVal::Obj(Vec::new());
        }
        let JsonVal::Obj(pairs) = self else {
            return self;
        };
        if let Some(pos) = pairs.iter().position(|(k, _)| k == key) {
            if !matches!(pairs[pos].1, JsonVal::Obj(_)) {
                pairs[pos].1 = JsonVal::Obj(Vec::new());
            }
            &mut pairs[pos].1
        } else {
            pairs.push((key.to_string(), JsonVal::Obj(Vec::new())));
            let last = pairs.len() - 1;
            &mut pairs[last].1
        }
    }

    fn obj_get_or_insert_arr(&mut self, key: &str) -> &mut Vec<JsonVal> {
        if !matches!(self, JsonVal::Obj(_)) {
            *self = JsonVal::Obj(Vec::new());
        }
        let pairs = match self {
            JsonVal::Obj(p) => p,
            _ => unreachable!(),
        };
        let idx = if let Some(pos) = pairs.iter().position(|(k, _)| k == key) {
            if !matches!(pairs[pos].1, JsonVal::Arr(_)) {
                pairs[pos].1 = JsonVal::Arr(Vec::new());
            }
            pos
        } else {
            pairs.push((key.to_string(), JsonVal::Arr(Vec::new())));
            pairs.len() - 1
        };
        match &mut pairs[idx].1 {
            JsonVal::Arr(a) => a,
            _ => unreachable!(),
        }
    }

    fn write_pretty(&self, out: &mut String, indent: usize) {
        match self {
            JsonVal::Null => out.push_str("null"),
            JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JsonVal::Num(n) => out.push_str(n),
            JsonVal::Str(s) => write_json_escaped_str(out, s),
            JsonVal::Arr(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    for _ in 0..(indent + 2) {
                        out.push(' ');
                    }
                    item.write_pretty(out, indent + 2);
                    if i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push(']');
            }
            JsonVal::Obj(pairs) => {
                if pairs.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (i, (k, v)) in pairs.iter().enumerate() {
                    for _ in 0..(indent + 2) {
                        out.push(' ');
                    }
                    write_json_escaped_str(out, k);
                    out.push_str(": ");
                    v.write_pretty(out, indent + 2);
                    if i + 1 < pairs.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push('}');
            }
        }
    }
}

fn write_json_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct JsonParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self { src: s.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && matches!(self.src[self.pos], b' ' | b'\t' | b'\r' | b'\n') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonVal> {
        self.skip_ws();
        let val = match self.peek()? {
            b'{' => self.parse_obj()?,
            b'[' => self.parse_arr()?,
            b'"' => JsonVal::Str(self.parse_str()?),
            b't' => {
                if self.src[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    JsonVal::Bool(true)
                } else {
                    return None;
                }
            }
            b'f' => {
                if self.src[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    JsonVal::Bool(false)
                } else {
                    return None;
                }
            }
            b'n' => {
                if self.src[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    JsonVal::Null
                } else {
                    return None;
                }
            }
            b'-' | b'0'..=b'9' => self.parse_num()?,
            _ => return None,
        };
        Some(val)
    }

    fn parse_obj(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '{'
        let mut pairs = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonVal::Obj(pairs));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return None;
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            pairs.push((key, val));
            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Obj(pairs));
                }
                _ => return None,
            }
        }
    }

    fn parse_arr(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonVal::Arr(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_str(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.src.len() {
            let b = self.src[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.src.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.src.get(self.pos..self.pos + 4)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return None,
                }
            } else {
                let rest = std::str::from_utf8(&self.src[self.pos..]).ok()?;
                let ch = rest.chars().next()?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        None
    }

    fn parse_num(&mut self) -> Option<JsonVal> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let mut has_digit = false;
        while let Some(b'0'..=b'9') = self.peek() {
            has_digit = true;
            self.pos += 1;
        }
        if !has_digit {
            return None;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.src[start..self.pos]).ok()?.to_string();
        Some(JsonVal::Num(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_feeds_agent_hook_auto_installer_merges_and_removes_losslessly() {
        let dir = std::env::temp_dir().join(format!("autumndeck_hook_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 1. Antigravity: preserves existing custom hook, adds & removes only `autumndeck-notch`
        let ag_path = dir.join("ag_hooks.json");
        std::fs::write(&ag_path, r#"{"user-linter":{"Stop":[{"type":"command","command":"echo {}"}]}}"#).unwrap();
        assert!(!is_agent_hook_installed_at(AgentIntegrationKind::Antigravity, &ag_path));
        set_agent_hook_installed_at(AgentIntegrationKind::Antigravity, &ag_path, true).unwrap();
        assert!(is_agent_hook_installed_at(AgentIntegrationKind::Antigravity, &ag_path));
        let ag_raw = std::fs::read_to_string(&ag_path).unwrap();
        let ag_parsed = JsonParser::new(&ag_raw).parse_value().expect("valid JSON");
        assert!(ag_parsed.obj_get("user-linter").is_some(), "Must keep existing user hooks");
        assert!(ag_parsed.obj_get(AUTUMN_ANTIGRAVITY_HOOK_KEY).is_some());
        set_agent_hook_installed_at(AgentIntegrationKind::Antigravity, &ag_path, false).unwrap();
        assert!(!is_agent_hook_installed_at(AgentIntegrationKind::Antigravity, &ag_path));
        let ag_after = std::fs::read_to_string(&ag_path).unwrap();
        assert!(ag_after.contains("user-linter") && !ag_after.contains(AUTUMN_HOOK_MARKER));

        // 2. Claude Code: preserves theme/model & user Stop hook, idempotent install, clean remove
        let cl_path = dir.join("claude_settings.json");
        std::fs::write(&cl_path, r#"{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo custom"}]}]}}"#).unwrap();
        set_agent_hook_installed_at(AgentIntegrationKind::ClaudeCode, &cl_path, true).unwrap();
        set_agent_hook_installed_at(AgentIntegrationKind::ClaudeCode, &cl_path, true).unwrap(); // idempotent!
        let cl_raw = std::fs::read_to_string(&cl_path).unwrap();
        assert_eq!(cl_raw.matches(AUTUMN_HOOK_MARKER).count(), 5, "Must install 5 Claude hooks (incl. PermissionRequest) without duplicating on re-install");
        assert!(cl_raw.contains("PermissionRequest"), "Claude Code install must hook native PermissionRequest");
        assert!(cl_raw.contains("echo custom") && cl_raw.contains("\"opus\""));
        set_agent_hook_installed_at(AgentIntegrationKind::ClaudeCode, &cl_path, false).unwrap();
        let cl_after = std::fs::read_to_string(&cl_path).unwrap();
        assert!(cl_after.contains("echo custom") && !cl_after.contains(AUTUMN_HOOK_MARKER));

        // 3. Gemini CLI & Cursor: fresh creation, valid JSON, clean removal
        for (kind, fname) in [
            (AgentIntegrationKind::GeminiCli, "gemini_settings.json"),
            (AgentIntegrationKind::Cursor, "cursor_hooks.json"),
        ] {
            let p = dir.join(fname);
            set_agent_hook_installed_at(kind, &p, true).unwrap();
            assert!(is_agent_hook_installed_at(kind, &p));
            let txt = std::fs::read_to_string(&p).unwrap();
            assert!(JsonParser::new(&txt).parse_value().is_some(), "Generated JSON must parse cleanly");
            set_agent_hook_installed_at(kind, &p, false).unwrap();
            assert!(!is_agent_hook_installed_at(kind, &p));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notch_feeds_per_app_rules_and_night_light_guard_work() {
        let raw = "vlc.exe:hide; code:slim ; Photoshop.exe=keep";
        let rules = parse_per_app_rules(raw);
        assert_eq!(rules.len(), 3);
        assert_eq!(match_per_app_rule(raw, "vlc.exe"), Some(PerAppNotchRule::Hide));
        assert_eq!(match_per_app_rule(raw, "code.exe"), Some(PerAppNotchRule::Slim));
        assert_eq!(match_per_app_rule(raw, "photoshop.exe"), Some(PerAppNotchRule::Keep));
        assert_eq!(match_per_app_rule(raw, "notepad.exe"), None);

        let toggled = toggle_per_app_rule(raw, "vlc.exe", PerAppNotchRule::Hide);
        assert_eq!(match_per_app_rule(&toggled, "vlc.exe"), None);
        let added = toggle_per_app_rule(&toggled, "figma.exe", PerAppNotchRule::Keep);
        assert_eq!(match_per_app_rule(&added, "figma.exe"), Some(PerAppNotchRule::Keep));

        // Night Light Guard warns ONCE per creative app while Night Light is ON, resets when OFF!
        let mut guard = NightLightGuardState::default();
        assert_eq!(guard.evaluate(true, false, "photoshop.exe"), None);
        assert_eq!(guard.evaluate(true, true, "notepad.exe"), None);
        assert_eq!(guard.evaluate(true, true, "photoshop.exe"), Some("Photoshop"));
        assert_eq!(guard.evaluate(true, true, "photoshop.exe"), None, "Must not nag repeatedly for same app");
        assert_eq!(guard.evaluate(true, true, "resolve.exe"), Some("DaVinci Resolve"));
        assert_eq!(guard.evaluate(true, false, "photoshop.exe"), None);
        assert_eq!(guard.evaluate(true, true, "photoshop.exe"), Some("Photoshop"), "Must re-arm after Night Light turns off & back on");
    }

    #[test]
    fn notch_feeds_agent_hook_http_server_receives_post_and_health() {
        let mut srv = AgentHookServer::start(0).expect("ephemeral loopback agent hook server");
        let port = srv.port;

        // 1. GET /health
        let mut s1 = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).expect("connect health");
        s1.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let _ = s1.shutdown(std::net::Shutdown::Write);
        let mut resp1 = String::new();
        let _ = s1.read_to_string(&mut resp1);
        assert!(resp1.contains("200 OK") && resp1.contains("AutumnDeck"), "Health response: {}", resp1);

        // 2. POST /event (Claude Code Waiting for Approval!)
        let payload = r#"{"agent":"Claude Code","status":"approval","message":"Waiting for Approval","window":"Visual Studio Code"}"#;
        let req = format!(
            "POST /event HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let mut s2 = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).expect("connect post");
        s2.write_all(req.as_bytes()).unwrap();
        let _ = s2.shutdown(std::net::Shutdown::Write);
        let mut resp2 = String::new();
        let _ = s2.read_to_string(&mut resp2);
        assert!(resp2.contains("200 OK"), "POST response: {}", resp2);

        let mut events = Vec::new();
        for _ in 0..20 {
            events.extend(srv.try_drain());
            if !events.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].agent, "Claude Code");
        assert_eq!(events[0].status, AgentStatusKind::Approval);
        assert_eq!(events[0].message, "Waiting for Approval");
        assert_eq!(events[0].window_hint, "Visual Studio Code");

        srv.stop();
    }

    #[test]
    fn notch_feeds_render_watcher_detects_growth_and_completion() {
        let mut w = RenderExportWatcher::new();
        let f = PathBuf::from(r"C:\Renders\FinalCut.mp4");

        // Initial seed
        assert!(w.apply_snapshot(vec![(f.clone(), 10_000_000)], 1000).is_none());
        assert!(w.active.is_none());

        // Actively exporting (file grows by 20 MB in 1s -> 20 MB/s!)
        assert!(w.apply_snapshot(vec![(f.clone(), 30_000_000)], 2000).is_none());
        let act = w.active.as_ref().expect("Must surface active render export");
        assert_eq!(act.file_name, "FinalCut.mp4");
        assert!(act.rate_mb_s > 15.0 && act.progress_est > 0.2);

        // Stabilizes for 2 ticks -> emits Export Complete!
        assert!(w.apply_snapshot(vec![(f.clone(), 30_000_000)], 4200).is_none());
        let done = w.apply_snapshot(vec![(f.clone(), 30_000_000)], 6400).expect("Must emit completed export");
        assert!(done.completed);
        assert_eq!(done.file_name, "FinalCut.mp4");
    }

    #[test]
    fn notch_feeds_interactive_code_island_gate_allow_and_deny_all_agents() {
        let mut srv = AgentHookServer::start(0).expect("ephemeral hook server");
        let port = srv.port;

        // 0. Default `FollowApp` mode: NEVER blocks Antigravity PreToolUse (obeys Request Review / Auto / Turbo!),
        //    but DOES gate Claude Code's native `PermissionRequest` when Claude itself asks!
        let ag_auto_body = r#"{"cwd":"C:\\Dev\\TaskbarHider","toolCall":{"name":"run_command","args":{"CommandLine":"cargo test"}}}"#;
        let mut s0 = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
        let req0 = format!(
            "POST /hook?agent=antigravity&event=PreToolUse HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            ag_auto_body.len(),
            ag_auto_body
        );
        s0.write_all(req0.as_bytes()).unwrap();
        let mut r0 = String::new();
        let _ = s0.read_to_string(&mut r0);
        assert!(r0.contains("200 OK") && r0.ends_with("{}"), "FollowApp must pass through immediately: {}", r0);

        let cl_pr_body = r#"{"cwd":"C:\\Proj\\WebApp","tool_name":"Bash","tool_input":{"command":"npm publish"}}"#;
        let tpr = thread::spawn(move || {
            let mut s = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
            let req = format!(
                "POST /hook?agent=claude&event=PermissionRequest HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                cl_pr_body.len(),
                cl_pr_body
            );
            s.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            resp
        });
        let mut gpr = None;
        for _ in 0..40 {
            for m in srv.try_drain_messages() {
                if let AgentHookMessage::GateRequest(g) = m {
                    gpr = Some(g);
                }
            }
            if gpr.is_some() { break; }
            thread::sleep(Duration::from_millis(15));
        }
        let mut gpr = gpr.expect("Claude PermissionRequest must prompt even in FollowApp");
        gpr.resolve(AgentGateDecision::Allow);
        let rpr = tpr.join().unwrap();
        assert!(rpr.contains(r#""hookEventName":"PermissionRequest""#) && rpr.contains(r#""behavior":"allow""#), "Claude PR allow: {}", rpr);

        // 1. `RiskyOnly` mode: safe `cargo test` passes through immediately, destructive `rm -rf build` prompts!
        srv.set_gate_mode(AgentGateMode::RiskyOnly);
        assert!(!is_risky_shell_command("cargo test --offline"));
        assert!(is_risky_shell_command("rm -rf build"));
        assert!(is_risky_shell_command("git push --force origin main"));
        let ag_body = r#"{"cwd":"C:\\Dev\\TaskbarHider","toolCall":{"name":"run_command","args":{"CommandLine":"rm -rf build"}}}"#;
        let t1 = thread::spawn(move || {
            let mut s = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
            let req = format!(
                "POST /hook?agent=antigravity&event=PreToolUse HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                ag_body.len(),
                ag_body
            );
            s.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            resp
        });

        let mut gate_got = None;
        for _ in 0..40 {
            for m in srv.try_drain_messages() {
                if let AgentHookMessage::GateRequest(g) = m {
                    gate_got = Some(g);
                }
            }
            if gate_got.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        let mut g1 = gate_got.expect("must receive PendingAgentGate for risky Antigravity command");
        assert_eq!(g1.agent, "Antigravity");
        assert_eq!(g1.project, "TaskbarHider");
        assert_eq!(g1.command, "rm -rf build");
        g1.resolve(AgentGateDecision::Deny);
        let r1 = t1.join().unwrap();
        assert!(r1.contains(r#""decision":"deny""#), "Antigravity deny response: {}", r1);

        // 2. `AskAll` mode: Claude Code PreToolUse -> Allow interactively!
        srv.set_gate_mode(AgentGateMode::AskAll);
        let cl_body = r#"{"cwd":"C:\\Proj\\WebApp","tool_name":"Bash","tool_input":{"command":"npm test"}}"#;
        let t2 = thread::spawn(move || {
            let mut s = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
            let req = format!(
                "POST /hook?agent=claude&event=PreToolUse HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                cl_body.len(),
                cl_body
            );
            s.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            resp
        });
        let mut g2 = None;
        for _ in 0..40 {
            for m in srv.try_drain_messages() {
                if let AgentHookMessage::GateRequest(g) = m {
                    g2 = Some(g);
                }
            }
            if g2.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        let mut g2 = g2.expect("Claude gate");
        assert_eq!(g2.project, "WebApp");
        assert_eq!(g2.command, "npm test");
        g2.resolve(AgentGateDecision::Allow);
        let r2 = t2.join().unwrap();
        assert!(r2.contains(r#""permissionDecision":"allow""#), "Claude allow response: {}", r2);

        // 3. Cursor beforeShellExecution -> Deny interactively!
        let cu_body = r#"{"workspace_roots":["C:\\Work\\Api"],"command":"git push --force"}"#;
        let t3 = thread::spawn(move || {
            let mut s = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
            let req = format!(
                "POST /hook?agent=cursor&event=beforeShellExecution HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                cu_body.len(),
                cu_body
            );
            s.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            resp
        });
        let mut g3 = None;
        for _ in 0..40 {
            for m in srv.try_drain_messages() {
                if let AgentHookMessage::GateRequest(g) = m {
                    g3 = Some(g);
                }
            }
            if g3.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        let mut g3 = g3.expect("Cursor gate");
        assert_eq!(g3.project, "Api");
        assert_eq!(g3.command, "git push --force");
        g3.resolve(AgentGateDecision::Deny);
        let r3 = t3.join().unwrap();
        assert!(r3.contains(r#""permission":"deny""#), "Cursor deny response: {}", r3);

        // 4. Back to FollowApp -> Gemini CLI BeforeTool returns allow immediately without blocking!
        srv.set_gate_mode(AgentGateMode::FollowApp);
        let gm_body = r#"{"cwd":"C:\\Work\\Cli","tool_name":"run_shell_command","tool_input":{"command":"ls -la"}}"#;
        let mut s4 = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
        let req4 = format!(
            "POST /hook?agent=gemini&event=BeforeTool HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            gm_body.len(),
            gm_body
        );
        s4.write_all(req4.as_bytes()).unwrap();
        let mut r4 = String::new();
        let _ = s4.read_to_string(&mut r4);
        assert!(r4.contains(r#""decision":"allow""#), "Gemini non-gated allow response: {}", r4);

        srv.stop();
    }

    #[test]
    fn corrupt_json_hook_root_never_panics() {
        for mut bad in [
            JsonVal::Null,
            JsonVal::Bool(false),
            JsonVal::Num("42".to_string()),
            JsonVal::Str("not-an-object".to_string()),
            JsonVal::Arr(vec![JsonVal::Null]),
        ] {
            let sub = bad.obj_get_or_insert_obj("hooks");
            let arr = sub.obj_get_or_insert_arr("PreToolUse");
            arr.push(JsonVal::Str("hook-entry".to_string()));
            assert_eq!(arr.len(), 1);
        }
    }
}
