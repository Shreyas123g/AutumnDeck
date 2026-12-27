//! Channel-isolated in-app Auto-Updater for AutumnDeck.
//!
//! Strict channel separation:
//! - **Microsoft Store (`MSIX`)**: Uses Windows `StoreContext` (`Windows.Services.Store`) ONLY;
//!   never contacts GitHub Releases or downloads external binaries.
//! - **Setup Installer (`.exe`)**: Downloads and runs `AutumnDeck-Setup-<ver>.exe` ONLY.
//! - **Portable Edition (`.zip`)**: Downloads `AutumnDeck-<ver>-Portable.zip` ONLY, extracts into
//!   `<exe_dir>\Data\update_stage\`, and hands off file swap + relaunch to `AutumnWatchdog.exe`
//!   without ever touching `.\Data\` or deleting `portable.txt`.
//! - **Dev Build**: Allows checking latest release version safely without overwriting workspace files.

use std::ffi::c_void;
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
#[cfg(feature = "store-plus")]
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
#[cfg(not(feature = "store-plus"))]
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
#[cfg(feature = "store-plus")]
use std::sync::{Arc, Condvar, Mutex};
#[cfg(not(feature = "store-plus"))]
use std::sync::{Arc, Mutex};
#[cfg(feature = "store-plus")]
use std::time::Duration;

#[cfg(feature = "store-plus")]
use windows::core::{w, AgileReference, Interface, PCWSTR};
#[cfg(not(feature = "store-plus"))]
use windows::core::{w, PCWSTR};
#[cfg(feature = "store-plus")]
use windows::Services::Store::{
    StoreContext, StorePackageUpdate, StorePackageUpdateResult, StorePackageUpdateState,
    StorePackageUpdateStatus,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
#[cfg(feature = "store-plus")]
use windows::Win32::UI::Shell::{ShellExecuteW, IInitializeWithWindow};
#[cfg(not(feature = "store-plus"))]
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
#[cfg(feature = "store-plus")]
use windows_collections::IVectorView;
#[cfg(feature = "store-plus")]
use windows_future::{
    AsyncOperationCompletedHandler, AsyncOperationProgressHandler,
    AsyncOperationWithProgressCompletedHandler, AsyncStatus, IAsyncOperation,
    IAsyncOperationWithProgress,
};

use crate::config::{
    self, is_msix_packaged, open_microsoft_store_page, open_url_in_browser, to_wide,
    GITHUB_RELEASES_URL,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Fixed GitHub release manifest URL (served via GitHub CDN — avoids 60/hr `api.github.com` limit).
pub const LATEST_MANIFEST_URL: &str =
    "https://github.com/Shreyas123g/AutumnDeck/releases/latest/download/latest.json";
/// Fallback release redirect URL when `latest.json` is not attached to a release (also zero API limit).
pub const LATEST_RELEASE_REDIRECT_URL: &str =
    "https://github.com/Shreyas123g/AutumnDeck/releases/latest";

const INNO_UNINSTALL_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{C3A9E27D-6B41-48F5-9E12-7D3A5B1F804A}_is1";
/// Minimum interval (24 hours) between automatic periodic background update checks.
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
/// Short debounce (2 minutes) when the user opens Studio repeatedly in the same session so
/// every app open checks promptly without hammering Store or GitHub on rapid tray clicks.
pub const OPEN_CHECK_DEBOUNCE_SECS: u64 = 120;

pub const STORE_PHASE_NONE: u8 = 0;
pub const STORE_PHASE_DOWNLOAD_TRY_SILENT: u8 = 1;
pub const STORE_PHASE_DOWNLOAD_INTERACTIVE: u8 = 2;
pub const STORE_PHASE_PREPARE_AND_DEPLOY: u8 = 3;
pub const STORE_PHASE_REARM_WATCHDOG: u8 = 4;

#[cfg(not(test))]
const RESTART_NO_CRASH: u32 = 0x1;
#[cfg(not(test))]
const RESTART_NO_HANG: u32 = 0x2;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateChannel {
    Store,
    SetupExe,
    PortableZip,
    DevBuild,
}

impl UpdateChannel {
    pub fn badge_label(self) -> &'static str {
        match self {
            UpdateChannel::Store => "Store Only",
            UpdateChannel::SetupExe => "Setup (.exe)",
            UpdateChannel::PortableZip => "Portable (.zip)",
            UpdateChannel::DevBuild => "Dev Build",
        }
    }

    pub fn channel_id(self) -> &'static str {
        match self {
            UpdateChannel::Store => "store",
            UpdateChannel::SetupExe => "setup_exe",
            UpdateChannel::PortableZip => "portable_zip",
            UpdateChannel::DevBuild => "dev_build",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStage {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Applying,
    StoreFallback,
    Error,
}

#[derive(Clone, Debug)]
pub struct ReleaseManifest {
    pub version: String,
    pub setup_url: Option<String>,
    pub setup_sha256: Option<String>,
    pub portable_url: Option<String>,
    pub portable_sha256: Option<String>,
    pub notes: String,
    pub release_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelAsset {
    pub version: String,
    pub download_url: String,
    pub sha256: Option<String>,
    pub release_url: String,
    pub notes: String,
}

#[derive(Clone, Debug)]
pub struct UpdateSnapshot {
    pub channel: UpdateChannel,
    pub stage: UpdateStage,
    pub progress_pct: u8,
    pub available_version: Option<String>,
    pub release_notes: String,
    pub release_url: String,
    pub status_text: String,
    pub download_url: Option<String>,
    pub expected_sha256: Option<String>,
    pub checked_at_epoch: Option<u64>,
}

impl UpdateSnapshot {
    pub fn initial(channel: UpdateChannel) -> Self {
        let status_text = match channel {
            UpdateChannel::Store => format!("v{} • Microsoft Store channel", CURRENT_VERSION),
            UpdateChannel::SetupExe => format!("v{} • Setup installer channel", CURRENT_VERSION),
            UpdateChannel::PortableZip => format!("v{} • Portable ZIP channel", CURRENT_VERSION),
            UpdateChannel::DevBuild => format!("v{} • Dev workspace", CURRENT_VERSION),
        };
        Self {
            channel,
            stage: UpdateStage::Idle,
            progress_pct: 0,
            available_version: None,
            release_notes: String::new(),
            release_url: GITHUB_RELEASES_URL.to_string(),
            status_text,
            download_url: None,
            expected_sha256: None,
            checked_at_epoch: None,
        }
    }

    pub fn has_available_update(&self) -> bool {
        self.stage == UpdateStage::Available
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.stage,
            UpdateStage::Checking | UpdateStage::Downloading | UpdateStage::Applying
        )
    }

    pub fn action_button_label(&self) -> &'static str {
        match self.stage {
            UpdateStage::Idle | UpdateStage::UpToDate | UpdateStage::Error => "Check Updates",
            UpdateStage::Checking => "Checking...",
            UpdateStage::Available => match self.channel {
                UpdateChannel::DevBuild => "Open Release",
                UpdateChannel::Store => "Update in Store",
                UpdateChannel::SetupExe | UpdateChannel::PortableZip => "Update Now",
            },
            UpdateStage::Downloading => "Downloading...",
            UpdateStage::Applying => "Updating...",
            UpdateStage::StoreFallback => "Open Store",
        }
    }
}

/// Pure testable channel detector guaranteeing strict separation across Store, Setup `.exe`,
/// Portable `.zip`, and local Cargo dev workspaces.
pub fn detect_channel_with(
    is_msix: bool,
    exe_path: &Path,
    has_unins_exe: bool,
    inno_install_dir: Option<&Path>,
    has_portable_marker: bool,
    has_portable_ini: bool,
    has_cargo_toml: bool,
) -> UpdateChannel {
    let exe_low = exe_path.to_string_lossy().to_ascii_lowercase();
    if is_msix || exe_low.contains(r"\windowsapps\") {
        return UpdateChannel::Store;
    }

    let exe_dir = exe_path.parent();
    let inno_matches = match (exe_dir, inno_install_dir) {
        (Some(ed), Some(id)) => paths_equal_norm(ed, id),
        _ => false,
    };
    if has_unins_exe || inno_matches {
        return UpdateChannel::SetupExe;
    }

    if has_portable_marker || has_portable_ini {
        return UpdateChannel::PortableZip;
    }

    let in_cargo_target = exe_low.contains(r"\target\release\")
        || exe_low.contains(r"\target\debug\")
        || exe_low.contains(r"\target\release\deps\")
        || exe_low.contains(r"\target\debug\deps\");
    if in_cargo_target || has_cargo_toml {
        return UpdateChannel::DevBuild;
    }

    UpdateChannel::PortableZip
}

fn paths_equal_norm(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim()
            .trim_matches('"')
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase()
    };
    let na = norm(a);
    let nb = norm(b);
    !na.is_empty() && na == nb
}

fn read_inno_install_location() -> Option<PathBuf> {
    let sub_w = to_wide(INNO_UNINSTALL_SUBKEY);
    let val_w = to_wide("InstallLocation");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() {
                continue;
            }
            let mut ty = REG_VALUE_TYPE::default();
            let mut bytes = 0u32;
            let ok_len = RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut ty),
                None,
                Some(&mut bytes),
            )
            .is_ok();
            let mut found = None;
            if ok_len && bytes > 2 && bytes < 4096 && (ty == REG_SZ || ty == REG_EXPAND_SZ) {
                let mut buf = vec![0u16; (bytes as usize / 2) + 1];
                let mut out_bytes = (buf.len() * 2) as u32;
                if RegQueryValueExW(
                    hkey,
                    PCWSTR(val_w.as_ptr()),
                    None,
                    Some(&mut ty),
                    Some(buf.as_mut_ptr() as *mut u8),
                    Some(&mut out_bytes),
                )
                .is_ok()
                {
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
                    if !s.is_empty() {
                        found = Some(PathBuf::from(s));
                    }
                }
            }
            let _ = RegCloseKey(hkey);
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

pub fn detect_current_channel() -> UpdateChannel {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("AutumnDeck.exe"));
    let exe_dir = exe.parent();
    let has_unins = exe_dir.map(|d| d.join("unins000.exe").is_file()).unwrap_or(false);
    let has_portable = exe_dir.map(|d| d.join("portable.txt").is_file()).unwrap_or(false);
    let has_portable_ini = exe_dir
        .map(|d| d.join("Data").join("config.ini").is_file())
        .unwrap_or(false);
    let has_cargo = exe_dir.map(|d| d.join("Cargo.toml").is_file()).unwrap_or(false);
    let inno_dir = read_inno_install_location();
    detect_channel_with(
        is_msix_packaged(),
        &exe,
        has_unins,
        inno_dir.as_deref(),
        has_portable,
        has_portable_ini,
        has_cargo,
    )
}

/// Parses `"v2.1.8"`, `"2.1.8"`, `"2.1.8.0"`, or `"2.1.8-rc1"` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let pat = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((maj, min, pat))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn should_run_auto_check(auto_enabled: bool, last_epoch: u64, now_epoch: u64) -> bool {
    if !auto_enabled {
        return false;
    }
    if last_epoch == 0 || now_epoch < last_epoch {
        return true;
    }
    now_epoch.saturating_sub(last_epoch) >= AUTO_CHECK_INTERVAL_SECS
}

/// Returns `true` when opening the app / Studio window should automatically check for updates.
/// Debounced lightly (`OPEN_CHECK_DEBOUNCE_SECS` = 2 min) so opening the app always checks fresh
/// without spamming requests if the user toggles the tray icon repeatedly.
pub fn should_run_open_update_check(
    auto_enabled: bool,
    last_open_check_epoch: u64,
    now_epoch: u64,
) -> bool {
    if !auto_enabled {
        return false;
    }
    if last_open_check_epoch == 0 || now_epoch < last_open_check_epoch {
        return true;
    }
    now_epoch.saturating_sub(last_open_check_epoch) >= OPEN_CHECK_DEBOUNCE_SECS
}

/// Registers AutumnDeck with Windows Restart Manager (`RegisterApplicationRestart`) so when
/// Microsoft Store closes the running MSIX process to apply an update, Windows automatically
/// relaunches the updated version (matching WhatsApp Desktop's Store self-update behavior).
pub fn register_store_app_restart(cmdline: &str) -> bool {
    #[cfg(test)]
    {
        let _ = cmdline;
        return true;
    }
    #[cfg(not(test))]
    unsafe {
        use windows::core::{s, HRESULT};
        use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

        type RegisterApplicationRestartFn = unsafe extern "system" fn(PCWSTR, u32) -> HRESULT;
        let Ok(k32) = GetModuleHandleW(w!("kernel32.dll")) else {
            return false;
        };
        let Some(proc_addr) = GetProcAddress(k32, s!("RegisterApplicationRestart")) else {
            return false;
        };
        let reg_fn: RegisterApplicationRestartFn = std::mem::transmute(proc_addr);
        let wcmd = to_wide(cmdline);
        reg_fn(PCWSTR(wcmd.as_ptr()), RESTART_NO_CRASH | RESTART_NO_HANG).is_ok()
    }
}

fn store_update_progress_pct(total_progress: f64, package_progress: f64) -> u8 {
    let best = if total_progress.is_finite() && total_progress > 0.0 {
        total_progress
    } else if package_progress.is_finite() && package_progress > 0.0 {
        package_progress
    } else {
        0.0
    };
    (best.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn is_allowed_download_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("https://github.com/shreyas123g/autumndeck/releases/")
        || low.starts_with("https://objects.githubusercontent.com/")
        || low.starts_with("https://release-assets.githubusercontent.com/")
}

/// Strictly validates and picks ONLY the channel-appropriate asset from a release manifest.
/// - `Store` ALWAYS returns `None` (Store never uses GitHub downloads).
/// - `SetupExe` ONLY accepts `AutumnDeck-Setup-*.exe`.
/// - `PortableZip` ONLY accepts `AutumnDeck-*-Portable.zip`.
pub fn resolve_channel_asset(
    channel: UpdateChannel,
    manifest: &ReleaseManifest,
) -> Option<ChannelAsset> {
    let ver = manifest.version.trim().trim_start_matches(['v', 'V']).to_string();
    parse_semver(&ver)?;
    match channel {
        UpdateChannel::Store => None,
        UpdateChannel::SetupExe => {
            let url = manifest.setup_url.as_deref()?.trim();
            if !is_allowed_download_url(url) {
                return None;
            }
            let file_part = url.split('?').next().unwrap_or(url).rsplit('/').next()?;
            let low = file_part.to_ascii_lowercase();
            if !low.ends_with(".exe") || !low.contains("setup") {
                return None;
            }
            Some(ChannelAsset {
                version: ver,
                download_url: url.to_string(),
                sha256: normalize_sha256(manifest.setup_sha256.as_deref()),
                release_url: sanitize_release_url(&manifest.release_url),
                notes: manifest.notes.clone(),
            })
        }
        UpdateChannel::PortableZip => {
            let url = manifest.portable_url.as_deref()?.trim();
            if !is_allowed_download_url(url) {
                return None;
            }
            let file_part = url.split('?').next().unwrap_or(url).rsplit('/').next()?;
            let low = file_part.to_ascii_lowercase();
            if !low.ends_with(".zip") || !low.contains("portable") {
                return None;
            }
            Some(ChannelAsset {
                version: ver,
                download_url: url.to_string(),
                sha256: normalize_sha256(manifest.portable_sha256.as_deref()),
                release_url: sanitize_release_url(&manifest.release_url),
                notes: manifest.notes.clone(),
            })
        }
        UpdateChannel::DevBuild => Some(ChannelAsset {
            version: ver,
            download_url: String::new(),
            sha256: None,
            release_url: sanitize_release_url(&manifest.release_url),
            notes: manifest.notes.clone(),
        }),
    }
}

fn sanitize_release_url(url: &str) -> String {
    let t = url.trim();
    if t.to_ascii_lowercase()
        .starts_with("https://github.com/shreyas123g/autumndeck/")
    {
        t.to_string()
    } else {
        GITHUB_RELEASES_URL.to_string()
    }
}

fn normalize_sha256(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim().to_ascii_lowercase();
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(s)
    } else {
        None
    }
}

/// Extracts a JSON string value for `"key": "value"` from a flat JSON object (`latest.json`).
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let mut search_from = 0usize;
    while let Some(rel) = json[search_from..].find(&needle) {
        let pos = search_from + rel + needle.len();
        let rest = json[pos..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_part = after_colon.trim_start();
            if let Some(after_quote) = val_part.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = after_quote.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => return Some(out),
                        '\\' => match chars.next() {
                            Some('"') => out.push('"'),
                            Some('\\') => out.push('\\'),
                            Some('/') => out.push('/'),
                            Some('n') => out.push(' '),
                            Some('r') => {}
                            Some('t') => out.push(' '),
                            Some(other) => out.push(other),
                            None => break,
                        },
                        _ => out.push(c),
                    }
                }
            }
            return None;
        }
        search_from = pos;
    }
    None
}

pub fn parse_latest_manifest_json(json: &str) -> Option<ReleaseManifest> {
    let version = extract_json_string(json, "version")?;
    let clean_ver = version.trim().trim_start_matches(['v', 'V']).to_string();
    parse_semver(&clean_ver)?;
    let tag = extract_json_string(json, "tag").unwrap_or_else(|| format!("v{}", clean_ver));
    let setup_url = extract_json_string(json, "setup_url").or_else(|| {
        Some(format!(
            "https://github.com/Shreyas123g/AutumnDeck/releases/download/{}/AutumnDeck-Setup-{}.exe",
            tag, clean_ver
        ))
    });
    let portable_url = extract_json_string(json, "portable_url").or_else(|| {
        Some(format!(
            "https://github.com/Shreyas123g/AutumnDeck/releases/download/{}/AutumnDeck-{}-Portable.zip",
            tag, clean_ver
        ))
    });
    let release_url = extract_json_string(json, "release_url")
        .unwrap_or_else(|| format!("https://github.com/Shreyas123g/AutumnDeck/releases/tag/{}", tag));
    Some(ReleaseManifest {
        version: clean_ver,
        setup_url,
        setup_sha256: extract_json_string(json, "setup_sha256"),
        portable_url,
        portable_sha256: extract_json_string(json, "portable_sha256"),
        notes: extract_json_string(json, "notes").unwrap_or_default(),
        release_url,
    })
}

/// Builds a `ReleaseManifest` from the GitHub `/releases/latest` HTTP redirect `Location` URL
/// (e.g. `https://github.com/Shreyas123g/AutumnDeck/releases/tag/v2.2.0`), zero API rate limit.
pub fn manifest_from_release_redirect(location: &str) -> Option<ReleaseManifest> {
    let trimmed = location.trim();
    let idx = trimmed.to_ascii_lowercase().find("/releases/tag/")?;
    let tag = trimmed[idx + "/releases/tag/".len()..]
        .split(['?', '#', '/'])
        .next()?
        .trim();
    let clean_ver = tag.trim_start_matches(['v', 'V']);
    parse_semver(clean_ver)?;
    Some(ReleaseManifest {
        version: clean_ver.to_string(),
        setup_url: Some(format!(
            "https://github.com/Shreyas123g/AutumnDeck/releases/download/{}/AutumnDeck-Setup-{}.exe",
            tag, clean_ver
        )),
        setup_sha256: None,
        portable_url: Some(format!(
            "https://github.com/Shreyas123g/AutumnDeck/releases/download/{}/AutumnDeck-{}-Portable.zip",
            tag, clean_ver
        )),
        portable_sha256: None,
        notes: String::new(),
        release_url: format!("https://github.com/Shreyas123g/AutumnDeck/releases/tag/{}", tag),
    })
}

// ============================================================================
// Pure-Rust FIPS 180-4 SHA-256 (zero external crates, verifies unsigned assets)
// ============================================================================

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            let take = need.min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                self.compress(&blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut blk = [0u8; 64];
            blk.copy_from_slice(&data[..64]);
            self.compress(&blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let total_bits = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let blk = self.buf;
            self.compress(&blk);
            self.buf = [0u8; 64];
        } else {
            for b in &mut self.buf[self.buf_len..56] {
                *b = 0;
            }
        }
        self.buf[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let blk = self.buf;
        self.compress(&blk);
        let mut out = String::with_capacity(64);
        for word in self.h {
            out.push_str(&format!("{:08x}", word));
        }
        out
    }
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finish_hex()
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("open for sha256: {}", e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("read for sha256: {}", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish_hex())
}

// ============================================================================
// Native WinHTTP HTTPS Client (zero crates, supports redirects + progress)
// ============================================================================

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy_name: *const u16,
        proxy_bypass: *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSetTimeouts(
        handle: *mut c_void,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpSetOption(
        handle: *mut c_void,
        option: u32,
        buffer: *const c_void,
        buffer_len: u32,
    ) -> i32;
    fn WinHttpConnect(
        session: *mut c_void,
        server: *const u16,
        port: u16,
        reserved: u32,
    ) -> *mut c_void;
    fn WinHttpOpenRequest(
        connect: *mut c_void,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        request: *mut c_void,
        headers: *const u16,
        headers_len: u32,
        optional: *mut c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: *mut c_void,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        buffer_len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(request: *mut c_void, avail: *mut u32) -> i32;
    fn WinHttpReadData(
        request: *mut c_void,
        buffer: *mut c_void,
        to_read: u32,
        read: *mut u32,
    ) -> i32;
    fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
}

struct WinHttpHandle(*mut c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_OPTION_DISABLE_FEATURE: u32 = 63;
const WINHTTP_DISABLE_REDIRECTS: u32 = 0x0000_0002;
const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_LOCATION: u32 = 33;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

fn parse_https_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.trim().strip_prefix("https://")?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()?),
        None => (host_port, 443),
    };
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), port, path.to_string()))
}

unsafe fn winhttp_open_session(timeout_ms: i32) -> Result<WinHttpHandle, String> {
    let ua = to_wide(&format!("AutumnDeck/{}", CURRENT_VERSION));
    let mut sess = WinHttpOpen(
        ua.as_ptr(),
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        null(),
        null(),
        0,
    );
    if sess.is_null() {
        sess = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        );
    }
    if sess.is_null() {
        return Err("WinHTTP session init failed".to_string());
    }
    let _ = WinHttpSetTimeouts(sess, timeout_ms, timeout_ms, timeout_ms, timeout_ms);
    Ok(WinHttpHandle(sess))
}

unsafe fn winhttp_query_status(req: *mut c_void) -> u32 {
    let mut status = 0u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    let ok = WinHttpQueryHeaders(
        req,
        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        null(),
        (&mut status as *mut u32) as *mut c_void,
        &mut len,
        null_mut(),
    );
    if ok != 0 {
        status
    } else {
        0
    }
}

unsafe fn winhttp_query_string_header(req: *mut c_void, info_level: u32) -> Option<String> {
    let mut bytes = 0u32;
    let _ = WinHttpQueryHeaders(req, info_level, null(), null_mut(), &mut bytes, null_mut());
    if bytes < 2 || bytes > 16384 {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize / 2) + 1];
    let mut out_bytes = (buf.len() * 2) as u32;
    if WinHttpQueryHeaders(
        req,
        info_level,
        null(),
        buf.as_mut_ptr() as *mut c_void,
        &mut out_bytes,
        null_mut(),
    ) == 0
    {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub(crate) fn winhttp_get_small_bytes(
    url: &str,
    max_bytes: usize,
    timeout_ms: i32,
) -> Result<(u32, Vec<u8>), String> {
    let (host, port, path) = parse_https_url(url).ok_or_else(|| "Invalid HTTPS URL".to_string())?;
    unsafe {
        let sess = winhttp_open_session(timeout_ms)?;
        let host_w = to_wide(&host);
        let conn = WinHttpHandle(WinHttpConnect(sess.0, host_w.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err("Network connect failed".to_string());
        }
        let verb_w = to_wide("GET");
        let path_w = to_wide(&path);
        let req = WinHttpHandle(WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err("HTTP request open failed".to_string());
        }
        if WinHttpSendRequest(req.0, null(), 0, null_mut(), 0, 0, 0) == 0 {
            return Err("Offline or connection timed out".to_string());
        }
        if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("No response from server".to_string());
        }
        let status = winhttp_query_status(req.0);
        let cap = max_bytes.clamp(1024, 4 * 1024 * 1024);
        let mut out = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk_len = (avail as usize).min(16 * 1024);
            let mut chunk = vec![0u8; chunk_len];
            let mut got = 0u32;
            if WinHttpReadData(req.0, chunk.as_mut_ptr() as *mut c_void, chunk_len as u32, &mut got)
                == 0
                || got == 0
            {
                break;
            }
            out.extend_from_slice(&chunk[..got as usize]);
            if out.len() > cap {
                out.truncate(cap);
                break;
            }
        }
        Ok((status, out))
    }
}

pub(crate) fn winhttp_request_bytes(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    max_bytes: usize,
    timeout_ms: i32,
) -> Result<(u32, Vec<u8>), String> {
    let (host, port, path) = parse_https_url(url).ok_or_else(|| "Invalid HTTPS URL".to_string())?;
    unsafe {
        let sess = winhttp_open_session(timeout_ms)?;
        let host_w = to_wide(&host);
        let conn = WinHttpHandle(WinHttpConnect(sess.0, host_w.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err("Network connect failed".to_string());
        }
        let verb_w = to_wide(method);
        let path_w = to_wide(&path);
        let req = WinHttpHandle(WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err("HTTP request open failed".to_string());
        }
        let mut hdr_block = String::new();
        for (k, v) in headers {
            hdr_block.push_str(k);
            hdr_block.push_str(": ");
            hdr_block.push_str(v);
            hdr_block.push_str("\r\n");
        }
        let hdr_w = if hdr_block.is_empty() {
            None
        } else {
            Some(to_wide(&hdr_block))
        };
        let (hdr_ptr, hdr_len) = match &hdr_w {
            Some(w) => (w.as_ptr(), (w.len().saturating_sub(1)) as u32),
            None => (null(), 0),
        };
        let (body_ptr, body_len) = match body {
            Some(b) if !b.is_empty() => (b.as_ptr() as *mut c_void, b.len() as u32),
            _ => (null_mut(), 0),
        };
        if WinHttpSendRequest(
            req.0,
            hdr_ptr,
            hdr_len,
            body_ptr,
            body_len,
            body_len,
            0,
        ) == 0
        {
            return Err("Offline or connection timed out".to_string());
        }
        if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("No response from server".to_string());
        }
        let status = winhttp_query_status(req.0);
        let cap = max_bytes.clamp(1024, 4 * 1024 * 1024);
        let mut out = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk_len = (avail as usize).min(16 * 1024);
            let mut chunk = vec![0u8; chunk_len];
            let mut got = 0u32;
            if WinHttpReadData(
                req.0,
                chunk.as_mut_ptr() as *mut c_void,
                chunk_len as u32,
                &mut got,
            ) == 0
                || got == 0
            {
                break;
            }
            out.extend_from_slice(&chunk[..got as usize]);
            if out.len() > cap {
                out.truncate(cap);
                break;
            }
        }
        Ok((status, out))
    }
}

pub(crate) fn winhttp_get_small_text(url: &str, timeout_ms: i32) -> Result<(u32, String), String> {
    let (status, bytes) = winhttp_get_small_bytes(url, 256 * 1024, timeout_ms)?;
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

fn winhttp_get_redirect_location(url: &str, timeout_ms: i32) -> Result<String, String> {
    let (host, port, path) = parse_https_url(url).ok_or_else(|| "Invalid HTTPS URL".to_string())?;
    unsafe {
        let sess = winhttp_open_session(timeout_ms)?;
        let host_w = to_wide(&host);
        let conn = WinHttpHandle(WinHttpConnect(sess.0, host_w.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err("Network connect failed".to_string());
        }
        let verb_w = to_wide("HEAD");
        let path_w = to_wide(&path);
        let req = WinHttpHandle(WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err("HTTP request open failed".to_string());
        }
        let disable = WINHTTP_DISABLE_REDIRECTS;
        let _ = WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable as *const u32) as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if WinHttpSendRequest(req.0, null(), 0, null_mut(), 0, 0, 0) == 0 {
            return Err("Offline or connection timed out".to_string());
        }
        if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("No response from GitHub".to_string());
        }
        let status = winhttp_query_status(req.0);
        if (300..400).contains(&status) {
            winhttp_query_string_header(req.0, WINHTTP_QUERY_LOCATION)
                .ok_or_else(|| "Missing release redirect header".to_string())
        } else {
            Err(format!("Unexpected GitHub status {}", status))
        }
    }
}

pub(crate) fn winhttp_download_file<F: FnMut(u8)>(
    url: &str,
    dest_path: &Path,
    timeout_ms: i32,
    mut on_progress: F,
) -> Result<u64, String> {
    let (host, port, path) = parse_https_url(url).ok_or_else(|| "Invalid download URL".to_string())?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create update folder: {}", e))?;
    }
    let part_path = dest_path.with_extension("part");
    let _ = fs::remove_file(&part_path);

    let total_written = unsafe {
        let sess = winhttp_open_session(timeout_ms)?;
        let host_w = to_wide(&host);
        let conn = WinHttpHandle(WinHttpConnect(sess.0, host_w.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err("Download connection failed".to_string());
        }
        let verb_w = to_wide("GET");
        let path_w = to_wide(&path);
        let req = WinHttpHandle(WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err("Download request open failed".to_string());
        }
        if WinHttpSendRequest(req.0, null(), 0, null_mut(), 0, 0, 0) == 0 {
            return Err("Download request failed".to_string());
        }
        if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("No download response".to_string());
        }
        let status = winhttp_query_status(req.0);
        if status != 200 {
            return Err(format!("Asset not found (HTTP {})", status));
        }
        let content_len = winhttp_query_string_header(req.0, WINHTTP_QUERY_CONTENT_LENGTH)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let mut file =
            fs::File::create(&part_path).map_err(|e| format!("Cannot write update file: {}", e))?;
        let mut buf = vec![0u8; 32 * 1024];
        let mut written: u64 = 0;
        let mut last_pct: u8 = 0;
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail) == 0 || avail == 0 {
                break;
            }
            let want = (avail as usize).min(buf.len());
            let mut got = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as *mut c_void, want as u32, &mut got) == 0
                || got == 0
            {
                break;
            }
            file.write_all(&buf[..got as usize])
                .map_err(|e| format!("Disk write error: {}", e))?;
            written += got as u64;
            if content_len > 0 {
                let pct = ((written.saturating_mul(100)) / content_len).min(99) as u8;
                if pct >= last_pct.saturating_add(2) {
                    last_pct = pct;
                    on_progress(pct);
                }
            }
        }
        let _ = file.flush();
        written
    };

    if total_written < 1024 {
        let _ = fs::remove_file(&part_path);
        return Err("Downloaded file was incomplete".to_string());
    }
    let _ = fs::remove_file(dest_path);
    fs::rename(&part_path, dest_path).map_err(|e| format!("Finalize download failed: {}", e))?;
    on_progress(100);
    Ok(total_written)
}

fn fetch_github_manifest() -> Result<ReleaseManifest, String> {
    if let Ok((200, body)) = winhttp_get_small_text(LATEST_MANIFEST_URL, 8000) {
        if let Some(m) = parse_latest_manifest_json(&body) {
            return Ok(m);
        }
    }
    let location = winhttp_get_redirect_location(LATEST_RELEASE_REDIRECT_URL, 8000)?;
    manifest_from_release_redirect(&location)
        .ok_or_else(|| "Could not parse latest release tag".to_string())
}

// ============================================================================
// Microsoft Store WinRT Update Client (Store Channel ONLY)
// ============================================================================

enum StoreCheckResult {
    #[cfg(feature = "store-plus")]
    UpToDate,
    #[cfg(feature = "store-plus")]
    UpdateAvailable { version_label: String },
    Fallback(String),
}

#[cfg(feature = "store-plus")]
fn await_store_update_op<T>(
    op: IAsyncOperation<T>,
    timeout: Duration,
) -> windows::core::Result<T>
where
    T: windows_core::RuntimeType + Clone + 'static,
{
    let signal = Arc::new((Mutex::new(false), Condvar::new()));
    let sig_cb = Arc::clone(&signal);
    let handler = AsyncOperationCompletedHandler::<T>::new(move |_op, _status| {
        crate::diagnostics::guard_ffi(
            "updater::await_store_update_op",
            || Ok(()),
            || {
                if let Ok(mut done) = sig_cb.0.lock() {
                    *done = true;
                    sig_cb.1.notify_all();
                }
                Ok(())
            },
        )
    });
    op.SetCompleted(&handler)?;
    if let Ok(guard) = signal.0.lock() {
        let _ = signal.1.wait_timeout_while(guard, timeout, |done| !*done);
    }
    if op.Status().ok() != Some(AsyncStatus::Completed) {
        let _ = op.Cancel();
        return Err(windows::core::Error::from_hresult(
            windows::Win32::Foundation::ERROR_TIMEOUT.to_hresult(),
        ));
    }
    op.GetResults()
}

#[cfg(feature = "store-plus")]
fn check_store_updates_blocking(owner_hwnd_raw: isize) -> StoreCheckResult {
    use windows::Services::Store::StoreContext;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    // Background Store checks have no message loop — initialize MTA so WinRT async completion
    // callbacks never deadlock waiting for STA marshaling.
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let res = (|| -> windows::core::Result<StoreCheckResult> {
        let ctx = StoreContext::GetDefault()?;
        if owner_hwnd_raw != 0 {
            if let Ok(init_win) = ctx.cast::<IInitializeWithWindow>() {
                unsafe {
                    let _ = init_win.Initialize(HWND(owner_hwnd_raw as *mut c_void));
                }
            }
        }
        let op = ctx.GetAppAndOptionalStorePackageUpdatesAsync()?;
        let updates = await_store_update_op(op, Duration::from_secs(12))?;
        let count = updates.Size()?;
        if count == 0 {
            return Ok(StoreCheckResult::UpToDate);
        }
        let ver_label = updates
            .GetAt(0)
            .ok()
            .and_then(|u| u.Package().ok())
            .and_then(|p| p.Id().ok())
            .and_then(|id| id.Version().ok())
            .map(|v| format!("{}.{}.{}", v.Major, v.Minor, v.Build))
            .filter(|s| !s.is_empty() && s != "0.0.0")
            .unwrap_or_else(|| "Store".to_string());
        Ok(StoreCheckResult::UpdateAvailable {
            version_label: ver_label,
        })
    })();
    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
    match res {
        Ok(outcome) => outcome,
        Err(_) => StoreCheckResult::Fallback("Updates managed via Microsoft Store".to_string()),
    }
}

#[cfg(not(feature = "store-plus"))]
fn check_store_updates_blocking(_owner_hwnd_raw: isize) -> StoreCheckResult {
    StoreCheckResult::Fallback("Updates managed via Microsoft Store".to_string())
}

#[cfg(feature = "store-plus")]
fn bind_store_context_hwnd(ctx: &StoreContext, owner_hwnd: HWND) {
    if !owner_hwnd.0.is_null() {
        if let Ok(init_win) = ctx.cast::<IInitializeWithWindow>() {
            unsafe {
                let _ = init_win.Initialize(owner_hwnd);
            }
        }
    }
}

#[cfg(feature = "store-plus")]
#[allow(dead_code)]
fn fetch_store_updates_blocking(
    owner_hwnd_raw: isize,
) -> Option<(u32, AgileReference<IVectorView<StorePackageUpdate>>)> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let res = (|| -> windows::core::Result<(u32, AgileReference<IVectorView<StorePackageUpdate>>)> {
        let ctx = StoreContext::GetDefault()?;
        bind_store_context_hwnd(&ctx, HWND(owner_hwnd_raw as *mut c_void));
        let op = ctx.GetAppAndOptionalStorePackageUpdatesAsync()?;
        let updates = await_store_update_op(op, Duration::from_secs(12))?;
        let count = updates.Size()?;
        let agile = AgileReference::new(&updates)?;
        Ok((count, agile))
    })();
    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
    res.ok()
}

// ============================================================================
// Thread-Safe Update Manager (Owned by AppState, Non-Blocking for Studio UI)
// ============================================================================

pub struct UpdateManager {
    state: Arc<Mutex<UpdateSnapshot>>,
    notify_hwnd_raw: isize,
    notify_msg: u32,
    quit_requested: Arc<AtomicBool>,
    epoch_dirty: Arc<AtomicBool>,
    store_ui_phase: Arc<AtomicU8>,
    #[cfg(feature = "store-plus")]
    store_pending_owner: Arc<AtomicIsize>,
    #[cfg(feature = "store-plus")]
    store_pending_updates: Arc<Mutex<Option<AgileReference<IVectorView<StorePackageUpdate>>>>>,
}

impl UpdateManager {
    pub fn new(notify_hwnd: HWND, notify_msg: u32) -> Self {
        let channel = detect_current_channel();
        Self {
            state: Arc::new(Mutex::new(UpdateSnapshot::initial(channel))),
            notify_hwnd_raw: notify_hwnd.0 as isize,
            notify_msg,
            quit_requested: Arc::new(AtomicBool::new(false)),
            epoch_dirty: Arc::new(AtomicBool::new(false)),
            store_ui_phase: Arc::new(AtomicU8::new(STORE_PHASE_NONE)),
            #[cfg(feature = "store-plus")]
            store_pending_owner: Arc::new(AtomicIsize::new(0)),
            #[cfg(feature = "store-plus")]
            store_pending_updates: Arc::new(Mutex::new(None)),
        }
    }

    pub fn snapshot(&self) -> UpdateSnapshot {
        self.state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| UpdateSnapshot::initial(detect_current_channel()))
    }

    pub fn take_quit_requested(&self) -> bool {
        self.quit_requested.swap(false, Ordering::AcqRel)
    }

    pub fn take_store_ui_phase(&self) -> u8 {
        self.store_ui_phase.swap(STORE_PHASE_NONE, Ordering::AcqRel)
    }

    pub fn take_checked_epoch_update(&self) -> Option<u64> {
        if self.epoch_dirty.swap(false, Ordering::AcqRel) {
            self.state.lock().ok().and_then(|g| g.checked_at_epoch)
        } else {
            None
        }
    }

    fn post_notify(hwnd_raw: isize, msg: u32) {
        if hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_raw as *mut c_void)), msg, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Starts an asynchronous channel-isolated update check.
    /// When `silent_if_error` is `true` (background startup auto-check), offline errors revert to
    /// clean `Idle` instead of alarming the user with red error text.
    pub fn start_check(&self, owner_hwnd: HWND, silent_if_error: bool) {
        let channel = {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if st.is_busy() {
                return;
            }
            st.stage = UpdateStage::Checking;
            st.progress_pct = 0;
            st.status_text = match st.channel {
                UpdateChannel::Store => "Checking Microsoft Store...".to_string(),
                _ => "Checking for updates...".to_string(),
            };
            st.channel
        };

        let notify_hwnd = self.notify_hwnd_raw;
        let notify_msg = self.notify_msg;
        let state_arc = Arc::clone(&self.state);
        let epoch_dirty = Arc::clone(&self.epoch_dirty);
        let owner_raw = if owner_hwnd.0.is_null() {
            notify_hwnd
        } else {
            owner_hwnd.0 as isize
        };
        Self::post_notify(notify_hwnd, notify_msg);

        std::thread::spawn(move || {
            let now = config::unix_epoch_secs();
            match channel {
                UpdateChannel::Store => {
                    // STRICT STORE ISOLATION: Only Microsoft Store WinRT API, NEVER GitHub!
                    let outcome = check_store_updates_blocking(owner_raw);
                    if let Ok(mut st) = state_arc.lock() {
                        st.checked_at_epoch = Some(now);
                        match outcome {
                            #[cfg(feature = "store-plus")]
                            StoreCheckResult::UpToDate => {
                                st.stage = UpdateStage::UpToDate;
                                st.available_version = None;
                                st.status_text = format!("Up to date (v{} • Store)", CURRENT_VERSION);
                            }
                            #[cfg(feature = "store-plus")]
                            StoreCheckResult::UpdateAvailable { version_label } => {
                                st.stage = UpdateStage::Available;
                                st.available_version = Some(version_label.clone());
                                st.status_text = if version_label == "Store" {
                                    "Microsoft Store update available".to_string()
                                } else {
                                    format!("Store update v{} available", version_label)
                                };
                            }
                            StoreCheckResult::Fallback(msg) => {
                                if silent_if_error {
                                    *st = UpdateSnapshot::initial(UpdateChannel::Store);
                                    st.checked_at_epoch = Some(now);
                                } else {
                                    st.stage = UpdateStage::StoreFallback;
                                    st.status_text = msg;
                                }
                            }
                        }
                    }
                    epoch_dirty.store(true, Ordering::Release);
                }
                UpdateChannel::SetupExe | UpdateChannel::PortableZip | UpdateChannel::DevBuild => {
                    match fetch_github_manifest() {
                        Ok(manifest) => {
                            if let Ok(mut st) = state_arc.lock() {
                                st.checked_at_epoch = Some(now);
                                if is_newer_version(CURRENT_VERSION, &manifest.version) {
                                    if let Some(asset) = resolve_channel_asset(channel, &manifest) {
                                        st.stage = UpdateStage::Available;
                                        st.available_version = Some(asset.version.clone());
                                        st.release_notes = asset.notes;
                                        st.release_url = asset.release_url;
                                        st.download_url = if asset.download_url.is_empty() {
                                            None
                                        } else {
                                            Some(asset.download_url)
                                        };
                                        st.expected_sha256 = asset.sha256;
                                        st.status_text = match channel {
                                            UpdateChannel::DevBuild => {
                                                format!("v{} available (Dev preview)", asset.version)
                                            }
                                            _ => format!("v{} available", asset.version),
                                        };
                                    } else {
                                        st.stage = UpdateStage::Error;
                                        st.status_text = format!(
                                            "No {} package in v{}",
                                            channel.badge_label(),
                                            manifest.version
                                        );
                                    }
                                } else {
                                    st.stage = UpdateStage::UpToDate;
                                    st.available_version = None;
                                    st.download_url = None;
                                    st.expected_sha256 = None;
                                    st.status_text = format!("Up to date (v{})", CURRENT_VERSION);
                                }
                            }
                            epoch_dirty.store(true, Ordering::Release);
                        }
                        Err(err) => {
                            if let Ok(mut st) = state_arc.lock() {
                                if silent_if_error {
                                    *st = UpdateSnapshot::initial(channel);
                                } else {
                                    st.stage = UpdateStage::Error;
                                    st.status_text = err;
                                }
                            }
                        }
                    }
                }
            }
            Self::post_notify(notify_hwnd, notify_msg);
        });
    }

    /// Executes the primary action button on the Updates bar:
    /// - Idle / UpToDate / Error → triggers `start_check`
    /// - StoreFallback → opens Microsoft Store product page
    /// - Available → installs using ONLY the active channel's update mechanism!
    pub fn trigger_primary_action(&self, owner_hwnd: HWND) {
        let snap = self.snapshot();
        if snap.is_busy() {
            return;
        }
        match snap.stage {
            UpdateStage::Idle | UpdateStage::UpToDate | UpdateStage::Error => {
                self.start_check(owner_hwnd, false);
            }
            UpdateStage::StoreFallback => {
                open_microsoft_store_page();
            }
            UpdateStage::Available => match snap.channel {
                UpdateChannel::DevBuild => {
                    open_url_in_browser(&snap.release_url);
                }
                UpdateChannel::Store => {
                    // Check runs in-app as usual via StoreContext; clicking Update opens AutumnDeck
                    // directly in the Microsoft Store app so the user can click Update cleanly.
                    open_microsoft_store_page();
                    if let Ok(mut st) = self.state.lock() {
                        st.status_text =
                            "Opened Microsoft Store — click Update to install".to_string();
                    }
                    Self::post_notify(self.notify_hwnd_raw, self.notify_msg);
                }
                UpdateChannel::SetupExe => {
                    self.start_setup_exe_install(snap);
                }
                UpdateChannel::PortableZip => {
                    self.start_portable_zip_install(snap);
                }
            },
            UpdateStage::Checking | UpdateStage::Downloading | UpdateStage::Applying => {}
        }
    }

    /// Starts a WhatsApp-style two-phase Microsoft Store self-update:
    /// 1. Queries pending Store packages asynchronously without blocking Studio.
    /// 2. Bounces back onto the Win32 STA UI thread to download first (`TrySilentDownload` /
    ///    `RequestDownload` with live `%` progress — never blocked by running MSIX files).
    /// 3. Once downloaded, cleanly signals `AutumnWatchdog.exe` to exit, registers Windows
    ///    `RegisterApplicationRestart("--settings")`, and triggers UI-thread Store deployment.
    #[cfg(feature = "store-plus")]
    #[allow(dead_code)]
    fn start_store_install(&self, owner_hwnd: HWND) {
        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            st.stage = UpdateStage::Downloading;
            st.progress_pct = 0;
            st.status_text = "Preparing Microsoft Store update...".to_string();
        }
        register_store_app_restart("--settings");
        let notify_hwnd = self.notify_hwnd_raw;
        let notify_msg = self.notify_msg;
        let state_arc = Arc::clone(&self.state);
        let phase_arc = Arc::clone(&self.store_ui_phase);
        let updates_arc = Arc::clone(&self.store_pending_updates);
        let owner_raw = if owner_hwnd.0.is_null() {
            notify_hwnd
        } else {
            owner_hwnd.0 as isize
        };
        self.store_pending_owner.store(owner_raw, Ordering::Release);
        Self::post_notify(notify_hwnd, notify_msg);

        std::thread::spawn(move || {
            let Some((count, updates_agile)) = fetch_store_updates_blocking(owner_raw) else {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::StoreFallback;
                    st.status_text = "Open Microsoft Store to resume update".to_string();
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            };
            if count == 0 {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::UpToDate;
                    st.available_version = None;
                    st.progress_pct = 100;
                    st.status_text = format!("Up to date (v{} • Store)", CURRENT_VERSION);
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }
            if let Ok(mut guard) = updates_arc.lock() {
                *guard = Some(updates_agile);
            }
            phase_arc.store(STORE_PHASE_DOWNLOAD_TRY_SILENT, Ordering::Release);
            Self::post_notify(notify_hwnd, notify_msg);
        });
    }

    #[cfg(feature = "store-plus")]
    fn effective_store_owner_hwnd(&self, fallback_hwnd: HWND) -> HWND {
        let saved = self.store_pending_owner.load(Ordering::Acquire);
        if saved != 0 {
            HWND(saved as *mut c_void)
        } else if !fallback_hwnd.0.is_null() {
            fallback_hwnd
        } else {
            HWND(self.notify_hwnd_raw as *mut c_void)
        }
    }

    /// **Must be called on the Win32 STA UI thread** (from `WM_APP_UPDATE_STATE`).
    /// Downloads Store update packages first without deploying, streaming live `%` progress.
    #[cfg(feature = "store-plus")]
    pub fn run_store_download_on_ui_thread(&self, fallback_hwnd: HWND, force_interactive: bool) {
        let updates = self
            .store_pending_updates
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|a| a.resolve().ok()));
        let Some(updates) = updates else {
            if let Ok(mut st) = self.state.lock() {
                st.stage = UpdateStage::StoreFallback;
                st.status_text = "Open Microsoft Store to resume update".to_string();
            }
            Self::post_notify(self.notify_hwnd_raw, self.notify_msg);
            return;
        };

        let owner_hwnd = self.effective_store_owner_hwnd(fallback_hwnd);
        let notify_hwnd = self.notify_hwnd_raw;
        let notify_msg = self.notify_msg;
        let state_arc = Arc::clone(&self.state);
        let phase_arc = Arc::clone(&self.store_ui_phase);

        let started = (|| -> windows::core::Result<bool> {
            let ctx = StoreContext::GetDefault()?;
            bind_store_context_hwnd(&ctx, owner_hwnd);
            let can_silent = !force_interactive
                && ctx
                    .CanSilentlyDownloadStorePackageUpdates()
                    .unwrap_or(false);
            let op: IAsyncOperationWithProgress<StorePackageUpdateResult, StorePackageUpdateStatus> =
                if can_silent {
                    ctx.TrySilentDownloadStorePackageUpdatesAsync(&updates)?
                } else {
                    ctx.RequestDownloadStorePackageUpdatesAsync(&updates)?
                };

            let state_prog = Arc::clone(&state_arc);
            let prog_handler = AsyncOperationProgressHandler::<
                StorePackageUpdateResult,
                StorePackageUpdateStatus,
            >::new(move |_op, status_ref| {
                crate::diagnostics::guard_ffi(
                    "updater::dl_progress",
                    || Ok(()),
                    || {
                        if let Some(s) = status_ref.as_ref() {
                            let pct = store_update_progress_pct(
                                s.TotalDownloadProgress,
                                s.PackageDownloadProgress,
                            );
                            let mut changed = false;
                            if let Ok(mut st) = state_prog.lock() {
                                let new_txt = match s.PackageUpdateState {
                                    StorePackageUpdateState::Deploying => {
                                        "Installing Microsoft Store update...".to_string()
                                    }
                                    _ if pct > 0 => format!("Downloading Store update... {}%", pct),
                                    _ => "Downloading Store update...".to_string(),
                                };
                                if st.progress_pct != pct || st.status_text != new_txt {
                                    st.stage = if s.PackageUpdateState == StorePackageUpdateState::Deploying
                                    {
                                        UpdateStage::Applying
                                    } else {
                                        UpdateStage::Downloading
                                    };
                                    st.progress_pct = pct;
                                    st.status_text = new_txt;
                                    changed = true;
                                }
                            }
                            if changed {
                                Self::post_notify(notify_hwnd, notify_msg);
                            }
                        }
                        Ok(())
                    },
                )
            });
            let _ = op.SetProgress(&prog_handler);

            let state_done = Arc::clone(&state_arc);
            let phase_done = Arc::clone(&phase_arc);
            let done_handler = AsyncOperationWithProgressCompletedHandler::<
                StorePackageUpdateResult,
                StorePackageUpdateStatus,
            >::new(move |op_ref, async_status| {
                crate::diagnostics::guard_ffi(
                    "updater::dl_completed",
                    || Ok(()),
                    || {
                        let overall = if async_status == AsyncStatus::Completed {
                            op_ref
                                .as_ref()
                                .and_then(|o| o.GetResults().ok())
                                .and_then(|r| r.OverallState().ok())
                        } else {
                            None
                        };
                        match overall {
                            Some(StorePackageUpdateState::Completed) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::Applying;
                                    st.progress_pct = 100;
                                    st.status_text = "Installing Microsoft Store update...".to_string();
                                }
                                phase_done.store(STORE_PHASE_PREPARE_AND_DEPLOY, Ordering::Release);
                            }
                            _ if can_silent => {
                                // Silent download unavailable/paused (e.g. metered network or Store consent needed) —
                                // automatically fall back once to interactive UI-thread Store download prompt.
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::Downloading;
                                    st.status_text = "Requesting Microsoft Store download...".to_string();
                                }
                                phase_done.store(STORE_PHASE_DOWNLOAD_INTERACTIVE, Ordering::Release);
                            }
                            Some(StorePackageUpdateState::Canceled) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::Available;
                                    st.progress_pct = 0;
                                    st.status_text = "Store update canceled".to_string();
                                }
                            }
                            Some(StorePackageUpdateState::ErrorLowBattery) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::Error;
                                    st.status_text = "Low battery — plug in to update".to_string();
                                }
                            }
                            Some(StorePackageUpdateState::ErrorWiFiRecommended)
                            | Some(StorePackageUpdateState::ErrorWiFiRequired) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::StoreFallback;
                                    st.status_text =
                                        "Wi-Fi required — open Microsoft Store to resume".to_string();
                                }
                            }
                            _ => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::StoreFallback;
                                    st.status_text =
                                        "Store paused — open Microsoft Store to resume".to_string();
                                }
                            }
                        }
                        Self::post_notify(notify_hwnd, notify_msg);
                        Ok(())
                    },
                )
            });
            op.SetCompleted(&done_handler)?;
            Ok(can_silent)
        })();

        if started.is_err() {
            if !force_interactive {
                self.store_ui_phase
                    .store(STORE_PHASE_DOWNLOAD_INTERACTIVE, Ordering::Release);
            } else if let Ok(mut st) = self.state.lock() {
                st.stage = UpdateStage::StoreFallback;
                st.status_text = "Open Microsoft Store to install update".to_string();
            }
            Self::post_notify(notify_hwnd, notify_msg);
        }
    }

    /// **Must be called on the Win32 STA UI thread** AFTER `AutumnWatchdog.exe` has cleanly exited
    /// and `RegisterApplicationRestart("--settings")` has been registered.
    #[cfg(feature = "store-plus")]
    pub fn run_store_deploy_on_ui_thread(&self, fallback_hwnd: HWND) {
        let updates = self
            .store_pending_updates
            .lock()
            .ok()
            .and_then(|mut g| g.take().and_then(|a| a.resolve().ok()));
        let Some(updates) = updates else {
            self.store_ui_phase
                .store(STORE_PHASE_REARM_WATCHDOG, Ordering::Release);
            if let Ok(mut st) = self.state.lock() {
                st.stage = UpdateStage::StoreFallback;
                st.status_text = "Open Microsoft Store to finish install".to_string();
            }
            Self::post_notify(self.notify_hwnd_raw, self.notify_msg);
            return;
        };

        let owner_hwnd = self.effective_store_owner_hwnd(fallback_hwnd);
        let notify_hwnd = self.notify_hwnd_raw;
        let notify_msg = self.notify_msg;
        let state_arc = Arc::clone(&self.state);
        let phase_arc = Arc::clone(&self.store_ui_phase);
        let quit_arc = Arc::clone(&self.quit_requested);

        let started = (|| -> windows::core::Result<()> {
            let ctx = StoreContext::GetDefault()?;
            bind_store_context_hwnd(&ctx, owner_hwnd);
            let can_silent = ctx
                .CanSilentlyDownloadStorePackageUpdates()
                .unwrap_or(false);
            let op: IAsyncOperationWithProgress<StorePackageUpdateResult, StorePackageUpdateStatus> =
                if can_silent {
                    ctx.TrySilentDownloadAndInstallStorePackageUpdatesAsync(&updates)?
                } else {
                    ctx.RequestDownloadAndInstallStorePackageUpdatesAsync(&updates)?
                };

            let state_prog = Arc::clone(&state_arc);
            let prog_handler = AsyncOperationProgressHandler::<
                StorePackageUpdateResult,
                StorePackageUpdateStatus,
            >::new(move |_op, status_ref| {
                crate::diagnostics::guard_ffi(
                    "updater::deploy_progress",
                    || Ok(()),
                    || {
                        if let Some(s) = status_ref.as_ref() {
                            let pct = store_update_progress_pct(
                                s.TotalDownloadProgress,
                                s.PackageDownloadProgress,
                            );
                            if let Ok(mut st) = state_prog.lock() {
                                st.stage = UpdateStage::Applying;
                                st.progress_pct = pct.max(st.progress_pct);
                                st.status_text = "Installing update — restarting shortly...".to_string();
                            }
                            Self::post_notify(notify_hwnd, notify_msg);
                        }
                        Ok(())
                    },
                )
            });
            let _ = op.SetProgress(&prog_handler);

            let state_done = Arc::clone(&state_arc);
            let phase_done = Arc::clone(&phase_arc);
            let quit_done = Arc::clone(&quit_arc);
            let done_handler = AsyncOperationWithProgressCompletedHandler::<
                StorePackageUpdateResult,
                StorePackageUpdateStatus,
            >::new(move |op_ref, async_status| {
                crate::diagnostics::guard_ffi(
                    "updater::deploy_completed",
                    || Ok(()),
                    || {
                        let overall = if async_status == AsyncStatus::Completed {
                            op_ref
                                .as_ref()
                                .and_then(|o| o.GetResults().ok())
                                .and_then(|r| r.OverallState().ok())
                        } else {
                            None
                        };
                        match overall {
                            Some(StorePackageUpdateState::Completed) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::UpToDate;
                                    st.available_version = None;
                                    st.progress_pct = 100;
                                    st.status_text = "Store update installed — restarting...".to_string();
                                }
                                quit_done.store(true, Ordering::Release);
                            }
                            Some(StorePackageUpdateState::Canceled) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::Available;
                                    st.progress_pct = 0;
                                    st.status_text = "Store update canceled".to_string();
                                }
                                phase_done.store(STORE_PHASE_REARM_WATCHDOG, Ordering::Release);
                            }
                            Some(StorePackageUpdateState::ErrorLowBattery) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::Error;
                                    st.status_text = "Low battery — plug in to update".to_string();
                                }
                                phase_done.store(STORE_PHASE_REARM_WATCHDOG, Ordering::Release);
                            }
                            Some(StorePackageUpdateState::ErrorWiFiRecommended)
                            | Some(StorePackageUpdateState::ErrorWiFiRequired) => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::StoreFallback;
                                    st.status_text =
                                        "Wi-Fi required — open Microsoft Store to finish".to_string();
                                }
                                phase_done.store(STORE_PHASE_REARM_WATCHDOG, Ordering::Release);
                            }
                            _ => {
                                if let Ok(mut st) = state_done.lock() {
                                    st.stage = UpdateStage::StoreFallback;
                                    st.status_text =
                                        "Open Microsoft Store to finish install".to_string();
                                }
                                phase_done.store(STORE_PHASE_REARM_WATCHDOG, Ordering::Release);
                            }
                        }
                        Self::post_notify(notify_hwnd, notify_msg);
                        Ok(())
                    },
                )
            });
            op.SetCompleted(&done_handler)?;
            Ok(())
        })();

        if started.is_err() {
            self.store_ui_phase
                .store(STORE_PHASE_REARM_WATCHDOG, Ordering::Release);
            if let Ok(mut st) = self.state.lock() {
                st.stage = UpdateStage::StoreFallback;
                st.status_text = "Open Microsoft Store to install update".to_string();
            }
            Self::post_notify(notify_hwnd, notify_msg);
        }
    }

    #[cfg(not(feature = "store-plus"))]
    pub fn run_store_download_on_ui_thread(&self, _fallback_hwnd: HWND, _force_interactive: bool) {}

    #[cfg(not(feature = "store-plus"))]
    pub fn run_store_deploy_on_ui_thread(&self, _fallback_hwnd: HWND) {}

    fn start_setup_exe_install(&self, snap: UpdateSnapshot) {
        let Some(url) = snap.download_url.clone() else {
            return;
        };
        let ver = snap
            .available_version
            .clone()
            .unwrap_or_else(|| "latest".to_string());
        let expected_sha = snap.expected_sha256.clone();

        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            st.stage = UpdateStage::Downloading;
            st.progress_pct = 0;
            st.status_text = format!("Downloading Setup v{}...", ver);
        }
        let notify_hwnd = self.notify_hwnd_raw;
        let notify_msg = self.notify_msg;
        let state_arc = Arc::clone(&self.state);
        Self::post_notify(notify_hwnd, notify_msg);

        std::thread::spawn(move || {
            let dest_dir = std::env::temp_dir().join("AutumnDeckUpdate");
            let dest_exe = dest_dir.join(format!("AutumnDeck-Setup-{}.exe", ver));
            let state_prog = Arc::clone(&state_arc);
            let ver_prog = ver.clone();
            let dl = winhttp_download_file(&url, &dest_exe, 30_000, |pct| {
                if let Ok(mut st) = state_prog.lock() {
                    st.progress_pct = pct;
                    st.status_text = format!("Downloading Setup v{}... {}%", ver_prog, pct);
                }
                Self::post_notify(notify_hwnd, notify_msg);
            });
            if let Err(err) = dl {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = err;
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            if let Err(err) = verify_downloaded_binary(&dest_exe, b"MZ", expected_sha.as_deref()) {
                let _ = fs::remove_file(&dest_exe);
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = err;
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            if let Ok(mut st) = state_arc.lock() {
                st.stage = UpdateStage::Applying;
                st.progress_pct = 100;
                st.status_text = format!("Launching Setup v{}...", ver);
            }
            Self::post_notify(notify_hwnd, notify_msg);

            let exe_w = to_wide(&dest_exe.to_string_lossy());
            let args_w = to_wide("/SILENT /SUPPRESSMSGBOXES /NORESTART /AUTOUPDATE");
            let dir_w = to_wide(&dest_dir.to_string_lossy());
            let res = unsafe {
                ShellExecuteW(
                    None,
                    w!("open"),
                    PCWSTR(exe_w.as_ptr()),
                    PCWSTR(args_w.as_ptr()),
                    PCWSTR(dir_w.as_ptr()),
                    SW_SHOWNORMAL,
                )
            };
            if (res.0 as isize) <= 32 {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Available;
                    st.status_text = "Installer launch canceled".to_string();
                }
                Self::post_notify(notify_hwnd, notify_msg);
            }
        });
    }

    fn start_portable_zip_install(&self, snap: UpdateSnapshot) {
        let Some(url) = snap.download_url.clone() else {
            return;
        };
        let ver = snap
            .available_version
            .clone()
            .unwrap_or_else(|| "latest".to_string());
        let expected_sha = snap.expected_sha256.clone();

        let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("AutumnDeck.exe"));
        let Some(exe_dir) = exe_path.parent().map(Path::to_path_buf) else {
            return;
        };

        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            st.stage = UpdateStage::Downloading;
            st.progress_pct = 0;
            st.status_text = format!("Downloading Portable v{}...", ver);
        }
        let notify_hwnd = self.notify_hwnd_raw;
        let notify_msg = self.notify_msg;
        let state_arc = Arc::clone(&self.state);
        let quit_req = Arc::clone(&self.quit_requested);
        Self::post_notify(notify_hwnd, notify_msg);

        std::thread::spawn(move || {
            let data_dir = exe_dir.join("Data");
            let tmp_dir = data_dir.join("update_tmp");
            let stage_dir = data_dir.join("update_stage");
            if let Err(e) = fs::create_dir_all(&tmp_dir) {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = format!("Folder is read-only ({})", e);
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }
            let zip_path = tmp_dir.join(format!("AutumnDeck-{}-Portable.zip", ver));
            let state_prog = Arc::clone(&state_arc);
            let ver_prog = ver.clone();
            let dl = winhttp_download_file(&url, &zip_path, 30_000, |pct| {
                if let Ok(mut st) = state_prog.lock() {
                    st.progress_pct = pct;
                    st.status_text = format!("Downloading Portable v{}... {}%", ver_prog, pct);
                }
                Self::post_notify(notify_hwnd, notify_msg);
            });
            if let Err(err) = dl {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = err;
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            if let Err(err) =
                verify_downloaded_binary(&zip_path, b"PK\x03\x04", expected_sha.as_deref())
            {
                let _ = fs::remove_file(&zip_path);
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = err;
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            if let Ok(mut st) = state_arc.lock() {
                st.stage = UpdateStage::Applying;
                st.progress_pct = 100;
                st.status_text = format!("Extracting Portable v{}...", ver);
            }
            Self::post_notify(notify_hwnd, notify_msg);

            let _ = fs::remove_dir_all(&stage_dir);
            if let Err(e) = fs::create_dir_all(&stage_dir) {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = format!("Stage folder error: {}", e);
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            let tar_ok = std::process::Command::new("tar.exe")
                .args(["-xf"])
                .arg(&zip_path)
                .arg("-C")
                .arg(&stage_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);

            let staged_exe = stage_dir.join("AutumnDeck.exe");
            if !tar_ok || verify_downloaded_binary(&staged_exe, b"MZ", None).is_err() {
                let _ = fs::remove_dir_all(&stage_dir);
                let _ = fs::remove_file(&zip_path);
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = "Portable ZIP extract failed".to_string();
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            // Use the newly extracted AutumnWatchdog.exe (unlocked, outside exe_dir) to swap files
            // once current AutumnDeck.exe cleanly shuts down.
            let staged_wd = stage_dir.join("AutumnWatchdog.exe");
            let helper_wd = if staged_wd.is_file() {
                let copy_path = tmp_dir.join("AutumnWatchdog_updater.exe");
                if fs::copy(&staged_wd, &copy_path).is_ok() {
                    copy_path
                } else {
                    staged_wd
                }
            } else {
                let cur_wd = exe_dir.join("AutumnWatchdog.exe");
                let copy_path = tmp_dir.join("AutumnWatchdog_updater.exe");
                if cur_wd.is_file() && fs::copy(&cur_wd, &copy_path).is_ok() {
                    copy_path
                } else {
                    if let Ok(mut st) = state_arc.lock() {
                        st.stage = UpdateStage::Error;
                        st.status_text = "Missing AutumnWatchdog helper".to_string();
                    }
                    Self::post_notify(notify_hwnd, notify_msg);
                    return;
                }
            };

            let spawn_ok = std::process::Command::new(&helper_wd)
                .arg("--apply-portable-update")
                .arg(std::process::id().to_string())
                .arg(&exe_dir)
                .arg(&stage_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .is_ok();

            if !spawn_ok {
                if let Ok(mut st) = state_arc.lock() {
                    st.stage = UpdateStage::Error;
                    st.status_text = "Failed launching update helper".to_string();
                }
                Self::post_notify(notify_hwnd, notify_msg);
                return;
            }

            if let Ok(mut st) = state_arc.lock() {
                st.status_text = format!("Restarting into v{}...", ver);
            }
            quit_req.store(true, Ordering::Release);
            Self::post_notify(notify_hwnd, notify_msg);
        });
    }
}

fn verify_downloaded_binary(
    path: &Path,
    expected_magic: &[u8],
    expected_sha256: Option<&str>,
) -> Result<(), String> {
    let mut f = fs::File::open(path).map_err(|_| "Update file unreadable".to_string())?;
    let mut head = vec![0u8; expected_magic.len()];
    f.read_exact(&mut head)
        .map_err(|_| "Downloaded file is corrupted".to_string())?;
    if head.as_slice() != expected_magic {
        return Err("Downloaded file failed format check".to_string());
    }
    if let Some(exp) = normalize_sha256(expected_sha256) {
        let actual = sha256_file(path)?;
        if actual != exp {
            return Err("SHA-256 verification failed".to_string());
        }
    }
    Ok(())
}

/// Best-effort startup cleanup of old binaries and temporary updater staging directories.
pub fn cleanup_post_update_artifacts() {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("AutumnDeck.exe"));
    if let Some(dir) = exe_path.parent() {
        for old_name in [
            "AutumnDeck.old.exe",
            "AutumnWatchdog.old.exe",
            "AutumnXamlTap.old.dll",
        ] {
            let p = dir.join(old_name);
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
        let data = dir.join("Data");
        for sub in ["update_tmp", "update_stage"] {
            let p = data.join(sub);
            if p.is_dir() {
                let _ = fs::remove_dir_all(p);
            }
        }
    }
    let temp_up = std::env::temp_dir().join("AutumnDeckUpdate");
    if temp_up.is_dir() {
        let _ = fs::remove_dir_all(temp_up);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_detection_strictly_separates_store_setup_portable_and_dev() {
        // 1. Microsoft Store / MSIX always resolves to Store regardless of flags
        assert_eq!(
            detect_channel_with(
                true,
                Path::new(r"C:\Program Files\WindowsApps\AutumnDeck.AutumnDeck_2.1.8.0_x64__gd1qqzaw1wjw0\AutumnDeck.exe"),
                true,
                Some(Path::new(r"C:\Users\u\AppData\Local\Programs\AutumnDeck")),
                true,
                true,
                false,
            ),
            UpdateChannel::Store
        );
        // Even if GetCurrentPackageFullName fallback triggers via WindowsApps path
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"C:\Program Files\WindowsApps\AutumnDeck.AutumnDeck_2.1.8.0_x64__abc\AutumnDeck.exe"),
                false,
                None,
                false,
                false,
                false,
            ),
            UpdateChannel::Store
        );

        // 2. Inno Setup installed EXE (unins000.exe or Uninstall registry match)
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"C:\Users\u\AppData\Local\Programs\AutumnDeck\AutumnDeck.exe"),
                true,
                None,
                false,
                false,
                false,
            ),
            UpdateChannel::SetupExe
        );
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"C:\Program Files\AutumnDeck\AutumnDeck.exe"),
                false,
                Some(Path::new(r"C:\Program Files\AutumnDeck\")),
                true, // even if user toggled portable mode on in an installed dir
                false,
                false,
            ),
            UpdateChannel::SetupExe
        );

        // 3. Portable ZIP folder
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"D:\Tools\AutumnDeck-Portable\AutumnDeck.exe"),
                false,
                None,
                true,
                false,
                false,
            ),
            UpdateChannel::PortableZip
        );
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"D:\Tools\AutumnDeck-Portable\AutumnDeck.exe"),
                false,
                None,
                false,
                true,
                false,
            ),
            UpdateChannel::PortableZip
        );

        // 4. Local Cargo dev workspace
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"C:\dev\TaskbarHider\target\release\AutumnDeck.exe"),
                false,
                None,
                false,
                false,
                false,
            ),
            UpdateChannel::DevBuild
        );
        assert_eq!(
            detect_channel_with(
                false,
                Path::new(r"C:\dev\TaskbarHider\AutumnDeck.exe"),
                false,
                None,
                false,
                false,
                true,
            ),
            UpdateChannel::DevBuild
        );
    }

    #[test]
    fn manifest_parsing_redirect_fallback_and_channel_asset_isolation() {
        let json = r#"{
            "version": "2.2.0",
            "tag": "v2.2.0",
            "setup_url": "https://github.com/Shreyas123g/AutumnDeck/releases/download/v2.2.0/AutumnDeck-Setup-2.2.0.exe",
            "setup_sha256": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "portable_url": "https://github.com/Shreyas123g/AutumnDeck/releases/download/v2.2.0/AutumnDeck-2.2.0-Portable.zip",
            "portable_sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "notes": "Auto-update & Quick Settings"
        }"#;
        let m = parse_latest_manifest_json(json).expect("valid manifest");
        assert_eq!(m.version, "2.2.0");
        assert!(is_newer_version("2.1.8", &m.version));
        assert!(!is_newer_version("2.2.0", &m.version));
        assert!(!is_newer_version("2.2.1", &m.version));
        assert!(!is_newer_version("2.2.2", &m.version));
        assert!(!is_newer_version("2.2.3", &m.version));
        assert!(!is_newer_version("2.2.4", &m.version));
        assert!(!is_newer_version("2.2.5", &m.version));

        // Store MUST NEVER resolve any GitHub asset
        assert!(resolve_channel_asset(UpdateChannel::Store, &m).is_none());

        // SetupExe resolves ONLY Setup .exe
        let setup = resolve_channel_asset(UpdateChannel::SetupExe, &m).expect("setup asset");
        assert!(setup.download_url.ends_with("AutumnDeck-Setup-2.2.0.exe"));
        assert_eq!(
            setup.sha256.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );

        // PortableZip resolves ONLY Portable .zip
        let port = resolve_channel_asset(UpdateChannel::PortableZip, &m).expect("portable asset");
        assert!(port.download_url.ends_with("AutumnDeck-2.2.0-Portable.zip"));
        assert_eq!(
            port.sha256.as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );

        // Cross-channel tampering or untrusted host MUST be rejected
        let mut tampered = m.clone();
        tampered.setup_url = Some(
            "https://github.com/Shreyas123g/AutumnDeck/releases/download/v2.2.0/AutumnDeck-2.2.0-Portable.zip"
                .to_string(),
        );
        assert!(resolve_channel_asset(UpdateChannel::SetupExe, &tampered).is_none());

        let mut evil = m.clone();
        evil.portable_url = Some("https://evil.example.com/AutumnDeck-2.2.0-Portable.zip".to_string());
        assert!(resolve_channel_asset(UpdateChannel::PortableZip, &evil).is_none());

        // Fallback redirect parser (zero GitHub API rate limit)
        let redir = manifest_from_release_redirect(
            "https://github.com/Shreyas123g/AutumnDeck/releases/tag/v2.3.1",
        )
        .expect("redirect manifest");
        assert_eq!(redir.version, "2.3.1");
        let rs = resolve_channel_asset(UpdateChannel::SetupExe, &redir).unwrap();
        assert!(rs.download_url.ends_with("/v2.3.1/AutumnDeck-Setup-2.3.1.exe"));
        let rp = resolve_channel_asset(UpdateChannel::PortableZip, &redir).unwrap();
        assert!(rp.download_url.ends_with("/v2.3.1/AutumnDeck-2.3.1-Portable.zip"));
    }

    #[test]
    fn sha256_matches_nist_test_vectors_and_auto_check_throttle() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        assert!(!should_run_auto_check(false, 0, 1_000_000));
        assert!(should_run_auto_check(true, 0, 1_000_000));
        assert!(!should_run_auto_check(true, 1_000_000, 1_000_000 + 3600));
        assert!(should_run_auto_check(
            true,
            1_000_000,
            1_000_000 + AUTO_CHECK_INTERVAL_SECS
        ));

        // On-open auto-check: always runs on first open, lightly debounced at OPEN_CHECK_DEBOUNCE_SECS
        assert!(!should_run_open_update_check(false, 0, 1_000_000));
        assert!(should_run_open_update_check(true, 0, 1_000_000));
        assert!(!should_run_open_update_check(true, 1_000_000, 1_000_030));
        assert!(should_run_open_update_check(
            true,
            1_000_000,
            1_000_000 + OPEN_CHECK_DEBOUNCE_SECS
        ));
        assert_eq!(store_update_progress_pct(0.0, 0.0), 0);
        assert_eq!(store_update_progress_pct(0.42, 0.10), 42);
        assert_eq!(store_update_progress_pct(0.0, 0.78), 78);
        assert_eq!(store_update_progress_pct(1.5, 1.0), 100);
        assert_eq!(store_update_progress_pct(f64::NAN, 0.33), 33);
        assert!(register_store_app_restart("--settings"));
        assert!(config::MS_STORE_PDP_URI.starts_with("ms-windows-store://pdp/?productid="));
        assert!(config::MS_STORE_UPDATES_URI.starts_with("ms-windows-store://"));

        // Store update check runs normally, and clicking Update redirects straight to Microsoft Store
        let mgr = UpdateManager::new(HWND::default(), 0);
        {
            let mut st = mgr.state.lock().unwrap();
            st.channel = UpdateChannel::Store;
            st.stage = UpdateStage::Available;
            st.available_version = Some("2.2.4".to_string());
            st.status_text = "Store update v2.2.4 available".to_string();
        }
        assert_eq!(mgr.snapshot().action_button_label(), "Update in Store");
        mgr.trigger_primary_action(HWND::default());
        let after = mgr.snapshot();
        assert_eq!(after.stage, UpdateStage::Available);
        assert_eq!(mgr.take_store_ui_phase(), STORE_PHASE_NONE);
        assert!(after.status_text.contains("Opened Microsoft Store"));
    }
}
