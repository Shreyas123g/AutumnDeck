//! Lightweight Smart Automation Rules Engine for AutumnDeck (`v2.2.1`, Free Core).
//!
//! Provides two zero-bloat, non-destructive desktop automations:
//! 1. **Sunrise / Sunset Theme Switching:** Automatically transitions the live desktop world
//!    between a configured Day scene and Night scene based on local wall-clock hour, without
//!    overwriting the user's saved manual theme in `config.ini`.
//! 2. **Focus-App Eco Throttle:** Automatically caps the live shader wallpaper to Eco 15 FPS
//!    whenever a creative, IDE, 3D, or recording app (VS Code, Visual Studio, Blender, OBS,
//!    DaVinci Resolve, Premiere, Unity, Unreal, etc.) is focused so GPU headroom stays crisp.

use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::config::{AppConfig, LiveWallpaperTheme, WallpaperFpsCap};

/// Computed runtime effect of Smart Rules for the current clock hour & focused window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SmartRuleDecision {
    /// Non-destructive runtime override for `AppConfig.wallpaper_theme`.
    pub theme_override: Option<LiveWallpaperTheme>,
    /// `true` when local time is inside the configured Night window.
    pub is_night_phase: bool,
    /// `true` when Focus-App Eco throttle should cap live wallpaper FPS to 15 FPS.
    pub focus_eco_throttle: bool,
}

/// Returns `true` when `hour` (`0..=23`) falls inside the configured Night window.
///
/// Handles both standard (`day_start < night_start`, e.g., `7..19` daytime) and
/// inverted/wraparound schedules (`day_start > night_start`).
pub fn is_night_hour(hour: u8, day_start: u8, night_start: u8) -> bool {
    let h = hour % 24;
    let d = day_start % 24;
    let n = night_start % 24;
    if d == n {
        return false;
    }
    if d < n {
        h < d || h >= n
    } else {
        h >= n && h < d
    }
}

/// Returns `true` when `exe_name_or_path` matches a known IDE, 3D/CAD tool, video editor,
/// DAW, or broadcast/recording studio where Eco 15 FPS wallpaper throttling preserves GPU headroom.
pub fn is_focus_work_or_creative_exe(exe_name_or_path: &str) -> bool {
    let base = exe_name_or_path
        .rsplit(|c| c == '\\' || c == '/')
        .next()
        .unwrap_or(exe_name_or_path)
        .trim()
        .to_ascii_lowercase();
    if base.is_empty() {
        return false;
    }

    const EXACT: &[&str] = &[
        // IDEs & Editors
        "code.exe",
        "code - insiders.exe",
        "devenv.exe",
        "cursor.exe",
        "windsurf.exe",
        "zed.exe",
        "rider64.exe",
        "idea64.exe",
        "clion64.exe",
        "pycharm64.exe",
        "webstorm64.exe",
        "goland64.exe",
        "rustrover64.exe",
        "studio64.exe",
        // 3D, Game Engines, Broadcast, Video & Photo
        "blender.exe",
        "obs64.exe",
        "obs32.exe",
        "resolve.exe",
        "adobe premiere pro.exe",
        "afterfx.exe",
        "photoshop.exe",
        "illustrator.exe",
        "lightroom.exe",
        "lightroomcc.exe",
        "cinema 4d.exe",
        "houdini.exe",
        "houdinifx.exe",
        "maya.exe",
        "3dsmax.exe",
        "unity.exe",
        "unrealeditor.exe",
        "ue4editor.exe",
        "figma.exe",
        "capcut.exe",
        "krita.exe",
        // Audio DAWs
        "fl64.exe",
        "fl.exe",
        "reaper.exe",
        "studio one.exe",
    ];
    if EXACT.contains(&base.as_str()) {
        return true;
    }

    const PREFIXES: &[&str] = &[
        "ableton live",
        "cubase",
        "adobe premiere",
        "godot",
        "vegas",
        "davinci",
    ];
    PREFIXES.iter().any(|p| base.starts_with(p))
}

/// Pure, side-effect-free evaluation of Smart Rules against `local_hour` and `foreground_exe`.
pub fn evaluate_smart_rules(
    local_hour: u8,
    foreground_exe: Option<&str>,
    cfg: &AppConfig,
) -> SmartRuleDecision {
    if !cfg.smart_rules_enabled {
        return SmartRuleDecision::default();
    }
    let is_night = is_night_hour(local_hour, cfg.smart_day_start_hour, cfg.smart_night_start_hour);
    let slot_theme = if is_night {
        cfg.smart_night_theme
    } else {
        cfg.smart_day_theme
    };
    let theme_override = if slot_theme.is_shader() {
        Some(slot_theme)
    } else {
        None
    };
    let focus_eco_throttle = cfg.smart_focus_eco_apps
        && foreground_exe
            .map(is_focus_work_or_creative_exe)
            .unwrap_or(false);
    SmartRuleDecision {
        theme_override,
        is_night_phase: is_night,
        focus_eco_throttle,
    }
}

/// Applies a [`SmartRuleDecision`] onto a cloned runtime [`AppConfig`] without mutating the
/// user's saved base preferences in `config.ini`.
pub fn apply_runtime_smart_rules(base_cfg: &AppConfig, decision: SmartRuleDecision) -> AppConfig {
    let mut eff = base_cfg.clone();
    if eff.wallpaper_enabled {
        if let Some(theme) = decision.theme_override {
            eff.wallpaper_theme = theme;
        }
        if decision.focus_eco_throttle {
            eff.wallpaper_fps_cap = WallpaperFpsCap::Fps30;
        }
    }
    eff
}

/// Returns the current local wall-clock hour (`0..=23`).
pub fn current_local_hour() -> u8 {
    let st = unsafe { GetLocalTime() };
    (st.wHour as u8).min(23)
}

/// Queries the executable filename (e.g., `"Code.exe"`) of the current foreground window.
pub fn foreground_process_exe_name() -> Option<String> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return None;
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let name = full
            .rsplit(|c| c == '\\' || c == '/')
            .next()
            .unwrap_or(&full)
            .trim()
            .to_string();
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }
}

/// Formats a compact human-readable status pill for Settings UI (e.g. `"Night • Focus Eco"`).
#[allow(dead_code)]
pub fn format_rule_status(cfg: &AppConfig, decision: SmartRuleDecision) -> String {
    if !cfg.smart_rules_enabled {
        return "Off".to_string();
    }
    let phase = if decision.is_night_phase { "Night" } else { "Day" };
    if decision.focus_eco_throttle {
        format!("{} • Focus Eco 30 FPS", phase)
    } else {
        format!("{} Scene Active", phase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_night_hour_boundaries_and_wraparound() {
        // Standard 07:00..19:00 daytime
        assert!(is_night_hour(0, 7, 19));
        assert!(is_night_hour(6, 7, 19));
        assert!(!is_night_hour(7, 7, 19));
        assert!(!is_night_hour(12, 7, 19));
        assert!(!is_night_hour(18, 7, 19));
        assert!(is_night_hour(19, 7, 19));
        assert!(is_night_hour(23, 7, 19));

        // Wraparound night shift (day starts 20:00, night starts 06:00)
        assert!(!is_night_hour(22, 20, 6));
        assert!(!is_night_hour(3, 20, 6));
        assert!(is_night_hour(6, 20, 6));
        assert!(is_night_hour(14, 20, 6));
        assert!(!is_night_hour(20, 20, 6));

        // Equal hours -> disabled split
        assert!(!is_night_hour(12, 8, 8));
    }

    #[test]
    fn focus_app_classifier_recognizes_ides_and_creative_suites() {
        assert!(is_focus_work_or_creative_exe("Code.exe"));
        assert!(is_focus_work_or_creative_exe(r"C:\Program Files\Blender Foundation\blender.exe"));
        assert!(is_focus_work_or_creative_exe("OBS64.EXE"));
        assert!(is_focus_work_or_creative_exe("Ableton Live 12 Suite.exe"));
        assert!(is_focus_work_or_creative_exe("Godot_v4.3-stable_win64.exe"));
        assert!(!is_focus_work_or_creative_exe("explorer.exe"));
        assert!(!is_focus_work_or_creative_exe("chrome.exe"));
        assert!(!is_focus_work_or_creative_exe(""));
    }

    #[test]
    fn evaluate_and_apply_runtime_rules_preserves_base_config() {
        let mut base = AppConfig::default();
        base.wallpaper_enabled = true;
        base.wallpaper_theme = LiveWallpaperTheme::KintsugiSumi;
        base.wallpaper_fps_cap = WallpaperFpsCap::Fps60;
        base.smart_rules_enabled = false;

        // Disabled -> no override
        let off = evaluate_smart_rules(22, Some("Code.exe"), &base);
        assert_eq!(off.theme_override, None);
        assert!(!off.focus_eco_throttle);

        // Enabled -> Night + Focus Eco
        base.smart_rules_enabled = true;
        base.smart_day_theme = LiveWallpaperTheme::FloatingSkyIslands;
        base.smart_night_theme = LiveWallpaperTheme::MidnightKonbiniWindow;
        base.smart_day_start_hour = 7;
        base.smart_night_start_hour = 19;
        base.smart_focus_eco_apps = true;

        let night_focus = evaluate_smart_rules(22, Some("Code.exe"), &base);
        assert!(night_focus.is_night_phase);
        assert_eq!(
            night_focus.theme_override,
            Some(LiveWallpaperTheme::MidnightKonbiniWindow)
        );
        assert!(night_focus.focus_eco_throttle);

        let eff = apply_runtime_smart_rules(&base, night_focus);
        assert_eq!(eff.wallpaper_theme, LiveWallpaperTheme::MidnightKonbiniWindow);
        assert_eq!(eff.wallpaper_fps_cap, WallpaperFpsCap::Fps30);
        // Base config untouched!
        assert_eq!(base.wallpaper_theme, LiveWallpaperTheme::KintsugiSumi);
        assert_eq!(base.wallpaper_fps_cap, WallpaperFpsCap::Fps60);

        // Daytime with non-creative app -> Day theme + original FPS cap
        let day_browse = evaluate_smart_rules(14, Some("msedge.exe"), &base);
        assert!(!day_browse.is_night_phase);
        assert_eq!(
            day_browse.theme_override,
            Some(LiveWallpaperTheme::FloatingSkyIslands)
        );
        assert!(!day_browse.focus_eco_throttle);
        let eff_day = apply_runtime_smart_rules(&base, day_browse);
        assert_eq!(eff_day.wallpaper_theme, LiveWallpaperTheme::FloatingSkyIslands);
        assert_eq!(eff_day.wallpaper_fps_cap, WallpaperFpsCap::Fps60);
    }
}
