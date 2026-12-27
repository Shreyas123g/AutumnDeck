#![windows_subsystem = "windows"]

use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{s, w, BOOL, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CLOAK};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, InvalidateRect, RedrawWindow, SetWindowRgn, HDC,
    HMONITOR, MONITORINFO, RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE,
};
use windows::Win32::Storage::FileSystem::DeleteFileW;
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::{MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_WRITE};
use windows::Win32::System::Threading::{
    OpenEventW, OpenProcess, TerminateProcess, WaitForSingleObject, EVENT_ALL_ACCESS, INFINITE,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, SendMessageTimeoutW, SendNotifyMessageW,
    SetWindowPos, ShowWindow, HWND_BROADCAST, HWND_MESSAGE, HWND_TOPMOST, SMTO_ABORTIFHUNG,
    SPI_SETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_SHOWNA, SystemParametersInfoW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_SETTINGCHANGE,
};

const WM_APP_TAP_DETACH: u32 = 0x0400 + 78;
const DWMWA_COLOR_DEFAULT_U32: u32 = 0xFFFF_FFFF;
const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct TapSharedConfig {
    version: u32,
    active: u32,
    tint_argb: u32,
    border_argb: u32,
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn exe_dir() -> PathBuf {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    if len > 0 {
        let p = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        if let Some(dir) = p.parent() {
            return dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn is_portable_mode(force_cli: bool) -> bool {
    if force_cli {
        return true;
    }
    let dir = exe_dir();
    dir.join("portable.txt").is_file() || dir.join("Data").join("config.ini").is_file()
}

fn status_snapshot_path(portable: bool) -> PathBuf {
    if portable {
        let dir = exe_dir().join("Data");
        let _ = fs::create_dir_all(&dir);
        dir.join("autumn_deck_status.txt")
    } else {
        std::env::temp_dir().join("autumn_deck_status.txt")
    }
}

fn is_native_autohide() -> bool {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let st = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        (st & (ABS_AUTOHIDE as usize)) != 0
    }
}

fn collect_taskbar_hwnds() -> Vec<HWND> {
    let mut result = Vec::new();
    unsafe {
        if let Ok(main_hw) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !main_hw.0.is_null() {
                result.push(main_hw);
            }
        }
        unsafe extern "system" fn enum_sec(hwnd: HWND, lparam: LPARAM) -> BOOL {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let vec = &mut *(lparam.0 as *mut Vec<HWND>);
                let mut buf = [0u16; 128];
                let len = GetClassNameW(hwnd, &mut buf);
                if len > 0 {
                    let safe_len = (len as usize).min(buf.len());
                    let cls = String::from_utf16_lossy(&buf[..safe_len]);
                    if cls == "Shell_SecondaryTrayWnd" && !vec.contains(&hwnd) {
                        vec.push(hwnd);
                    }
                }
                BOOL(1)
            }))
            .unwrap_or(BOOL(1))
        }
        let _ = EnumWindows(Some(enum_sec), LPARAM((&mut result as *mut Vec<HWND>) as isize));
    }
    result
}

fn query_all_monitors() -> Vec<MONITORINFO> {
    let mut list = Vec::new();
    unsafe {
        unsafe extern "system" fn cb(
            hmon: HMONITOR,
            _hdc: HDC,
            _rc: *mut RECT,
            lp: LPARAM,
        ) -> BOOL {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let vec = &mut *(lp.0 as *mut Vec<MONITORINFO>);
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    vec.push(mi);
                }
                BOOL(1)
            }))
            .unwrap_or(BOOL(1))
        }
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(cb),
            LPARAM((&mut list as *mut Vec<MONITORINFO>) as isize),
        );
    }
    list
}

fn infer_work_from_bar(mon: RECT, bar: RECT) -> RECT {
    if bar.right <= mon.left
        || bar.left >= mon.right
        || bar.bottom <= mon.top
        || bar.top >= mon.bottom
    {
        return mon;
    }
    let bw = bar.right - bar.left;
    let bh = bar.bottom - bar.top;
    let mw = mon.right - mon.left;
    let mh = mon.bottom - mon.top;
    let mut out = mon;
    if bh >= mh * 3 / 4 && bw > 10 && bw < mw / 2 {
        if (bar.left - mon.left).abs() <= bw {
            out.left = bar.right;
        } else {
            out.right = bar.left;
        }
    } else if bw >= mw * 3 / 4 && bh > 10 && bh < mh / 2 {
        if (bar.top - mon.top).abs() <= bh {
            out.top = bar.bottom;
        } else {
            out.bottom = bar.top;
        }
    }
    out
}

unsafe fn find_all_tap_msg_wnds(exp_pid: u32) -> Vec<HWND> {
    let mut out = Vec::new();
    for cls in [
        w!("AutumnTapMsgWndV8"),
        w!("AutumnTapMsgWndV7"),
        w!("AutumnTapMsgWndV6"),
        w!("AutumnTapMsgWndV5"),
        w!("AutumnTapMsgWndV4"),
        w!("AutumnTapMsgWndV3"),
        w!("AutumnTapMsgWnd"),
    ] {
        let mut cur = HWND::default();
        loop {
            cur = FindWindowExW(
                Some(HWND_MESSAGE),
                Some(cur),
                cls,
                PCWSTR::null(),
            )
            .unwrap_or_default();
            if cur.0.is_null() {
                break;
            }
            let mut wpid = 0u32;
            GetWindowThreadProcessId(cur, Some(&mut wpid));
            if wpid == exp_pid && !out.contains(&cur) {
                out.push(cur);
            }
        }
    }
    out
}

unsafe fn reset_tray_hwnd_surface(hw: HWND, swca_fn: Option<SetWindowCompositionAttributeFn>) {
    if hw.0.is_null() {
        return;
    }
    let _ = SetWindowRgn(hw, None, true);
    let _ = DwmSetWindowAttribute(
        hw,
        DWMWA_BORDER_COLOR,
        (&DWMWA_COLOR_DEFAULT_U32 as *const u32) as *const _,
        4,
    );
    if let Some(swca) = swca_fn {
        let mut p = AccentPolicy {
            accent_state: ACCENT_DISABLED,
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: (&mut p as *mut AccentPolicy) as *mut c_void,
            cb_data: size_of::<AccentPolicy>(),
        };
        let _ = swca(hw, &mut data);
    }
    let mut res = 0usize;
    let _ = SendMessageTimeoutW(hw, 0x031A, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 150, Some(&mut res));
    let _ = SendMessageTimeoutW(
        hw,
        0x001A,
        WPARAM(0),
        LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
        SMTO_ABORTIFHUNG,
        150,
        Some(&mut res),
    );
    let _ = SetWindowPos(
        hw,
        None,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
    let _ = InvalidateRect(Some(hw), None, true);
}

unsafe fn emergency_restore_surface() -> bool {
    let old_dll = exe_dir().join("AutumnXamlTap.old.dll");
    let mut need_explorer = old_dll.exists();
    let mut was_tap_active = false;

    if let Ok(h_map) = OpenFileMappingW(FILE_MAP_WRITE.0, false, w!("Local\\AutumnTaskbarTapCfg")) {
        if !h_map.0.is_null() {
            let view = MapViewOfFile(h_map, FILE_MAP_WRITE, 0, 0, size_of::<TapSharedConfig>());
            if !view.Value.is_null() {
                let prev = *(view.Value as *const TapSharedConfig);
                was_tap_active = prev.active != 0;
                *(view.Value as *mut TapSharedConfig) = TapSharedConfig {
                    version: 8,
                    active: 0,
                    tint_argb: 0,
                    border_argb: 0,
                };
                let _ = UnmapViewOfFile(view);
            }
            let _ = CloseHandle(h_map);
        }
    }
    if let Ok(h_map) = OpenFileMappingW(FILE_MAP_WRITE.0, false, w!("Local\\AutumnOverflowTapCfg")) {
        if !h_map.0.is_null() {
            let view = MapViewOfFile(h_map, FILE_MAP_WRITE, 0, 0, 24);
            if !view.Value.is_null() {
                std::ptr::write_bytes(view.Value as *mut u8, 0, 24);
                let _ = UnmapViewOfFile(view);
            }
            let _ = CloseHandle(h_map);
        }
    }

    let swca_fn: Option<SetWindowCompositionAttributeFn> = GetModuleHandleW(w!("user32.dll"))
        .ok()
        .or_else(|| LoadLibraryW(w!("user32.dll")).ok())
        .and_then(|m| GetProcAddress(m, s!("SetWindowCompositionAttribute")))
        .map(|p| std::mem::transmute(p));

    let mut hws = collect_taskbar_hwnds();
    if hws.is_empty() {
        if let Ok(main_hw) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !main_hw.0.is_null() {
                hws.push(main_hw);
            }
        }
    }
    let mut seen_pids: Vec<u32> = Vec::new();
    let mut detached_ok = 0usize;
    for hw in hws {
        let mut exp_pid = 0u32;
        GetWindowThreadProcessId(hw, Some(&mut exp_pid));
        if exp_pid != 0 && !seen_pids.contains(&exp_pid) {
            seen_pids.push(exp_pid);
            for msg_wnd in find_all_tap_msg_wnds(exp_pid) {
                let mut res = 0usize;
                let ok = SendMessageTimeoutW(
                    msg_wnd,
                    WM_APP_TAP_DETACH,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    250,
                    Some(&mut res),
                );
                if ok.0 == 0 || res == 2 {
                    need_explorer = true;
                } else {
                    detached_ok += 1;
                }
            }
        }
        reset_tray_hwnd_surface(hw, swca_fn);
    }
    if was_tap_active && detached_ok == 0 {
        need_explorer = true;
    }
    need_explorer
}

unsafe fn emergency_restore_taskbar_and_workarea() {
    let uncloak: u32 = 0;
    let hws = collect_taskbar_hwnds();
    for &hw in &hws {
        let _ = DwmSetWindowAttribute(
            hw,
            DWMWA_CLOAK,
            (&uncloak as *const u32) as *const c_void,
            size_of::<u32>() as u32,
        );
        let _ = SetWindowRgn(hw, None, true);
        let _ = ShowWindow(hw, SW_SHOWNA);
        let _ = SetWindowPos(
            hw,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(Some(hw), None, true);
        let _ = RedrawWindow(Some(hw), None, None, RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
    }

    if let Ok(main_hw) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
        if !main_hw.0.is_null() {
            let mut res = 0usize;
            let _ = SendMessageTimeoutW(main_hw, 0x05CA, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 120, Some(&mut res));
        }
    }

    if !is_native_autohide() {
        let mut bar_rects = Vec::new();
        for &hw in &hws {
            let mut r = RECT::default();
            if GetWindowRect(hw, &mut r).is_ok() {
                bar_rects.push(r);
            }
        }
        for mi in query_all_monitors() {
            let mut rest = mi.rcMonitor;
            for br in &bar_rects {
                let inf = infer_work_from_bar(mi.rcMonitor, *br);
                if inf != mi.rcMonitor {
                    rest = inf;
                    break;
                }
            }
            if rest != mi.rcMonitor && mi.rcWork != rest {
                let _ = SystemParametersInfoW(
                    SPI_SETWORKAREA,
                    0,
                    Some((&mut rest as *mut RECT) as *mut c_void),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                );
            }
        }
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(47), LPARAM(0));
    }
}

unsafe fn restart_explorer_cleanly() {
    let mut exp_pid = 0u32;
    if let Ok(main_hw) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
        if !main_hw.0.is_null() {
            GetWindowThreadProcessId(main_hw, Some(&mut exp_pid));
        }
    }
    if exp_pid != 0 {
        if let Ok(hp) = OpenProcess(PROCESS_TERMINATE, false, exp_pid) {
            if !hp.0.is_null() {
                let _ = TerminateProcess(hp, 1);
                let _ = CloseHandle(hp);
            }
        }
        std::thread::sleep(Duration::from_millis(600));
        let old_dll = exe_dir().join("AutumnXamlTap.old.dll");
        if old_dll.exists() {
            let _ = fs::remove_file(&old_dll);
        }
        let _ = std::process::Command::new("explorer.exe").spawn();
        std::thread::sleep(Duration::from_millis(1200));
        emergency_restore_taskbar_and_workarea();
    }
}

fn strip_zone_identifier(path: &Path) {
    let raw = path.to_string_lossy();
    if raw.is_empty() {
        return;
    }
    let ads = format!("{}:Zone.Identifier", raw);
    let w = to_wide(&ads);
    unsafe {
        let _ = DeleteFileW(PCWSTR(w.as_ptr()));
    }
}

fn replace_file_with_old_fallback(src: &Path, dst: &Path, old_name: Option<&str>) -> Result<(), String> {
    if !src.is_file() {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {}", parent.display(), e))?;
    }
    for attempt in 0..8 {
        if fs::copy(src, dst).is_ok() {
            strip_zone_identifier(dst);
            return Ok(());
        }
        if let Some(old_fn) = old_name {
            if let Some(parent) = dst.parent() {
                let old_path = parent.join(old_fn);
                let _ = fs::remove_file(&old_path);
                if fs::rename(dst, &old_path).is_ok() && fs::copy(src, dst).is_ok() {
                    strip_zone_identifier(dst);
                    return Ok(());
                }
            }
        }
        if attempt < 7 {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    Err(format!("Failed replacing {}", dst.display()))
}

fn copy_staged_dir_recursive(src_dir: &Path, dst_dir: &Path) {
    if !src_dir.is_dir() {
        return;
    }
    let _ = fs::create_dir_all(dst_dir);
    if let Ok(entries) = fs::read_dir(src_dir) {
        for entry in entries.flatten() {
            let src = entry.path();
            let dst = dst_dir.join(entry.file_name());
            if src.is_dir() {
                copy_staged_dir_recursive(&src, &dst);
            } else if src.is_file() {
                let _ = replace_file_with_old_fallback(&src, &dst, None);
            }
        }
    }
}

/// Applies staged Portable ZIP binaries/assets into `target_dir` while strictly preserving
/// `<target_dir>\Data\`, existing `portable.txt`, and any custom user wallpapers.
fn apply_staged_portable_files(target_dir: &Path, stage_dir: &Path) -> Result<(), String> {
    let required_exe = stage_dir.join("AutumnDeck.exe");
    if !required_exe.is_file() {
        return Err("Staged AutumnDeck.exe missing".to_string());
    }

    replace_file_with_old_fallback(
        &required_exe,
        &target_dir.join("AutumnDeck.exe"),
        Some("AutumnDeck.old.exe"),
    )?;
    replace_file_with_old_fallback(
        &stage_dir.join("AutumnWatchdog.exe"),
        &target_dir.join("AutumnWatchdog.exe"),
        Some("AutumnWatchdog.old.exe"),
    )?;
    replace_file_with_old_fallback(
        &stage_dir.join("AutumnXamlTap.dll"),
        &target_dir.join("AutumnXamlTap.dll"),
        Some("AutumnXamlTap.old.dll"),
    )?;
    replace_file_with_old_fallback(&stage_dir.join("AutumnDeck.ico"), &target_dir.join("AutumnDeck.ico"), None)?;
    replace_file_with_old_fallback(&stage_dir.join("README.txt"), &target_dir.join("README.txt"), None)?;

    let staged_starter = stage_dir.join("Wallpapers").join("Autumn_Sanctuary_Starter.mp4");
    if staged_starter.is_file() {
        let _ = replace_file_with_old_fallback(
            &staged_starter,
            &target_dir.join("Wallpapers").join("Autumn_Sanctuary_Starter.mp4"),
            None,
        );
    }

    // Sync bundled studio audio & NASA/ESA Cosmos imagery folders cleanly without touching Data/
    copy_staged_dir_recursive(&stage_dir.join("Audio"), &target_dir.join("Audio"));
    copy_staged_dir_recursive(&stage_dir.join("Cosmos"), &target_dir.join("Cosmos"));

    let target_marker = target_dir.join("portable.txt");
    let staged_marker = stage_dir.join("portable.txt");
    if !target_marker.exists() && staged_marker.is_file() {
        let _ = fs::copy(&staged_marker, &target_marker);
    }

    Ok(())
}

fn run_apply_portable_update(parent_pid: u32, target_dir: &Path, stage_dir: &Path) {
    if parent_pid != 0 {
        unsafe {
            if let Ok(h_proc) = OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) {
                if !h_proc.0.is_null() {
                    let _ = WaitForSingleObject(h_proc, 20_000);
                    let _ = CloseHandle(h_proc);
                }
            }
        }
    }
    std::thread::sleep(Duration::from_millis(300));

    let applied = apply_staged_portable_files(target_dir, stage_dir);
    let _ = fs::remove_dir_all(stage_dir);

    let main_exe = target_dir.join("AutumnDeck.exe");
    if main_exe.is_file() {
        if applied.is_ok() {
            let _ = std::process::Command::new(&main_exe)
                .arg("--repair-acl")
                .current_dir(target_dir)
                .status();
        }
        let _ = std::process::Command::new(&main_exe)
            .arg("--settings")
            .current_dir(target_dir)
            .spawn();
    }
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.len() >= 4 && raw_args[0].eq_ignore_ascii_case("--apply-portable-update") {
        let ppid = raw_args[1].parse::<u32>().unwrap_or(0);
        let target_dir = PathBuf::from(&raw_args[2]);
        let stage_dir = PathBuf::from(&raw_args[3]);
        run_apply_portable_update(ppid, &target_dir, &stage_dir);
        return;
    }

    let mut watch_pid: Option<u32> = None;
    let mut cli_portable = false;
    let mut args = raw_args.into_iter();
    while let Some(a) = args.next() {
        if a.eq_ignore_ascii_case("--portable") {
            cli_portable = true;
        } else if a.eq_ignore_ascii_case("--watch") || a.eq_ignore_ascii_case("--watchdog") {
            if let Some(pid_s) = args.next() {
                if let Ok(pid) = pid_s.parse::<u32>() {
                    watch_pid = Some(pid);
                }
            }
        }
    }

    let Some(ppid) = watch_pid.filter(|&p| p != 0) else {
        return;
    };

    let ev_name = format!("Local\\AutumnDeckCleanExit_{}", ppid);
    let ev_w = to_wide(&ev_name);
    unsafe {
        let h_clean = OpenEventW(EVENT_ALL_ACCESS, false, PCWSTR(ev_w.as_ptr())).unwrap_or_default();
        if let Ok(h_proc) = OpenProcess(PROCESS_SYNCHRONIZE, false, ppid) {
            if !h_proc.0.is_null() {
                let _ = WaitForSingleObject(h_proc, INFINITE);
                let _ = CloseHandle(h_proc);
            } else {
                if !h_clean.0.is_null() {
                    let _ = CloseHandle(h_clean);
                }
                return;
            }
        } else {
            if !h_clean.0.is_null() {
                let _ = CloseHandle(h_clean);
            }
            return;
        }

        std::thread::sleep(Duration::from_millis(45));
        let clean = !h_clean.0.is_null() && WaitForSingleObject(h_clean, 0) == WAIT_OBJECT_0;
        if !h_clean.0.is_null() {
            let _ = CloseHandle(h_clean);
        }
        if !clean {
            let mut need_explorer = emergency_restore_surface();
            emergency_restore_taskbar_and_workarea();
            if let Ok(hw) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
                if !hw.0.is_null() {
                    let wait_start = std::time::Instant::now();
                    while !IsWindowVisible(hw).as_bool()
                        && wait_start.elapsed() < Duration::from_millis(240)
                    {
                        let _ = ShowWindow(hw, SW_SHOWNA);
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    if !IsWindowVisible(hw).as_bool() {
                        need_explorer = true;
                    }
                }
            }
            let mut restarted = false;
            if need_explorer {
                // Delegate first to `AutumnDeck.exe --restore` if present so full refit/repair runs,
                // otherwise restart Explorer directly in-process.
                let main_exe = exe_dir().join("AutumnDeck.exe");
                if Path::new(&main_exe).is_file() {
                    let ok = std::process::Command::new(&main_exe)
                        .arg("--restore")
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    restarted = ok;
                    if !ok {
                        restart_explorer_cleanly();
                        restarted = true;
                    }
                } else {
                    restart_explorer_cleanly();
                    restarted = true;
                }
            }
            let path = status_snapshot_path(is_portable_mode(cli_portable));
            let _ = fs::write(
                path,
                format!(
                    "tag=WATCHDOG_RESTORE ppid={} watchdog_pid={} explorer_restarted={}\r\n",
                    ppid,
                    std::process::id(),
                    restarted
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_update_applier_replaces_binaries_and_preserves_user_data() {
        let base = std::env::temp_dir().join(format!(
            "autumndeck_wd_update_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let target = base.join("portable_app");
        let stage = target.join("Data").join("update_stage");
        fs::create_dir_all(target.join("Data").join("Themes")).unwrap();
        fs::create_dir_all(target.join("Wallpapers")).unwrap();
        fs::create_dir_all(stage.join("Wallpapers")).unwrap();
        fs::create_dir_all(stage.join("Audio")).unwrap();
        fs::create_dir_all(stage.join("Cosmos")).unwrap();

        fs::write(target.join("AutumnDeck.exe"), b"MZ_OLD_APP").unwrap();
        fs::write(target.join("AutumnWatchdog.exe"), b"MZ_OLD_WD").unwrap();
        fs::write(target.join("AutumnXamlTap.dll"), b"MZ_OLD_DLL").unwrap();
        fs::write(target.join("portable.txt"), "CUSTOM_PORTABLE_MARKER").unwrap();
        fs::write(target.join("Data").join("config.ini"), "user_theme=CustomGold\n").unwrap();
        fs::write(target.join("Wallpapers").join("my_custom.mp4"), b"USER_VIDEO").unwrap();

        fs::write(stage.join("AutumnDeck.exe"), b"MZ_NEW_APP_218").unwrap();
        fs::write(stage.join("AutumnWatchdog.exe"), b"MZ_NEW_WD_218").unwrap();
        fs::write(stage.join("AutumnXamlTap.dll"), b"MZ_NEW_DLL_218").unwrap();
        fs::write(stage.join("README.txt"), "AutumnDeck v2.2.3").unwrap();
        fs::write(stage.join("portable.txt"), "DEFAULT_MARKER").unwrap();
        fs::write(
            stage.join("Wallpapers").join("Autumn_Sanctuary_Starter.mp4"),
            b"STARTER_223",
        )
        .unwrap();
        fs::write(
            stage.join("Audio").join("ghibli_felt_piano.wav"),
            b"RIFF_STUDIO_WAV",
        )
        .unwrap();
        fs::write(
            stage.join("Cosmos").join("earth_day_2k.jpg"),
            b"NASA_BLUE_MARBLE",
        )
        .unwrap();
        fs::write(
            stage.join("Cosmos").join("earth_night_2k.jpg"),
            b"NASA_BLACK_MARBLE",
        )
        .unwrap();

        apply_staged_portable_files(&target, &stage).expect("portable update apply");

        assert_eq!(fs::read(target.join("AutumnDeck.exe")).unwrap(), b"MZ_NEW_APP_218");
        assert_eq!(fs::read(target.join("AutumnWatchdog.exe")).unwrap(), b"MZ_NEW_WD_218");
        assert_eq!(fs::read(target.join("AutumnXamlTap.dll")).unwrap(), b"MZ_NEW_DLL_218");
        assert_eq!(
            fs::read_to_string(target.join("README.txt")).unwrap(),
            "AutumnDeck v2.2.3"
        );
        // Strictly preserves user data, portable.txt, and user wallpapers
        assert_eq!(
            fs::read_to_string(target.join("portable.txt")).unwrap(),
            "CUSTOM_PORTABLE_MARKER"
        );
        assert_eq!(
            fs::read_to_string(target.join("Data").join("config.ini")).unwrap(),
            "user_theme=CustomGold\n"
        );
        assert_eq!(
            fs::read(target.join("Wallpapers").join("my_custom.mp4")).unwrap(),
            b"USER_VIDEO"
        );
        assert_eq!(
            fs::read(target.join("Wallpapers").join("Autumn_Sanctuary_Starter.mp4")).unwrap(),
            b"STARTER_223"
        );
        assert_eq!(
            fs::read(target.join("Audio").join("ghibli_felt_piano.wav")).unwrap(),
            b"RIFF_STUDIO_WAV"
        );
        assert_eq!(
            fs::read(target.join("Cosmos").join("earth_day_2k.jpg")).unwrap(),
            b"NASA_BLUE_MARBLE"
        );
        assert_eq!(
            fs::read(target.join("Cosmos").join("earth_night_2k.jpg")).unwrap(),
            b"NASA_BLACK_MARBLE"
        );

        let _ = fs::remove_dir_all(&base);
    }
}
