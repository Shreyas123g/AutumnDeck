use crate::config::to_wide;
use std::ffi::c_void;
use std::mem::size_of;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_CLOAKED,
    DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow,
    RedrawWindow, SetWindowRgn, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    MONITOR_DEFAULTTONEAREST, RDW_ALLCHILDREN, RDW_INVALIDATE,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId,
    IsHungAppWindow, IsIconic, IsWindowVisible, IsZoomed, SendMessageTimeoutW, SendNotifyMessageW,
    SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync, SystemParametersInfoW,
    GUITHREADINFO, GUI_INMENUMODE, GUI_POPUPMENUMODE, GWL_EXSTYLE, GWL_STYLE, GW_OWNER,
    HWND_BROADCAST, HWND_TOPMOST, SMTO_ABORTIFHUNG, SPI_SETWORKAREA, SWP_ASYNCWINDOWPOS,
    SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSENDCHANGING, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_NULL,
    WM_SETTINGCHANGE, WS_CAPTION,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

const SPI_SETWORKAREA_PARAM: usize = 47;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarEdge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
pub struct TaskbarEdgeGeometry {
    pub edge: TaskbarEdge,
    pub mon_rect: RECT,
    pub bar_rect: RECT,
}

#[derive(Clone, Copy)]
pub struct MonitorWorkState {
    pub orig_work: RECT,
    pub rc_monitor: RECT,
}

pub struct TaskbarHider {
    pub is_hidden: bool,
    pub peek_visible: bool,
    pub include_secondary: bool,
    monitors: Vec<MonitorWorkState>,
    last_geom: Option<TaskbarEdgeGeometry>,
    last_geoms: Vec<TaskbarEdgeGeometry>,
}

impl TaskbarHider {
    pub fn new() -> Self {
        Self {
            is_hidden: false,
            peek_visible: false,
            include_secondary: true,
            monitors: Vec::new(),
            last_geom: None,
            last_geoms: Vec::new(),
        }
    }

    /// Enables or disables hiding/modifying secondary monitor taskbars (`Shell_SecondaryTrayWnd`).
    /// When switched OFF while hidden, immediately reveals any hidden secondary taskbars and
    /// restores secondary monitors' native work areas so the 2nd display returns to normal Windows.
    pub fn set_include_secondary(&mut self, include: bool) -> bool {
        if self.include_secondary == include {
            return false;
        }
        self.include_secondary = include;
        if !include {
            let mut wa_changed = false;
            unsafe {
                let uncloak: u32 = 0;
                for hw in Self::collect_secondary_taskbar_hwnds() {
                    if !hw.0.is_null() && !IsHungAppWindow(hw).as_bool() {
                        let _ = DwmSetWindowAttribute(
                            hw,
                            DWMWA_CLOAK,
                            (&uncloak as *const u32) as *const c_void,
                            size_of::<u32>() as u32,
                        );
                        let _ = SetWindowRgn(hw, None, true);
                        let _ = ShowWindowAsync(hw, SW_SHOWNA);
                        let _ = SetWindowPos(
                            hw,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE
                                | SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER
                                | SWP_SHOWWINDOW
                                | SWP_NOSENDCHANGING,
                        );
                    }
                }
                let bar_rects = Self::collect_bar_rects();
                for mi in Self::query_all_monitors() {
                    if (mi.dwFlags & 1) != 0 {
                        continue; // leave primary monitor untouched
                    }
                    let mut rest = self.resolve_monitor_work(&mi, &bar_rects, false);
                    if rest != mi.rcMonitor && mi.rcWork != rest {
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut rest as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        wa_changed = true;
                    }
                }
                if wa_changed {
                    Self::refit_maximized_windows();
                }
            }
            return wa_changed;
        }
        false
    }

    pub fn collect_secondary_taskbar_hwnds() -> Vec<HWND> {
        let mut result = Vec::new();
        unsafe {
            unsafe extern "system" fn enum_sec(hwnd: HWND, lparam: LPARAM) -> BOOL {
                crate::diagnostics::guard_ffi(
                    "taskbar_hide::enum_sec_secondary",
                    || BOOL(1),
                    || {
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
                    },
                )
            }
            let _ = EnumWindows(Some(enum_sec), LPARAM((&mut result as *mut Vec<HWND>) as isize));
        }
        result
    }

    fn target_taskbar_hwnds(&self) -> Vec<HWND> {
        if self.include_secondary {
            Self::collect_taskbar_hwnds()
        } else {
            let mut out = Vec::with_capacity(1);
            unsafe {
                let cls_main = to_wide("Shell_TrayWnd");
                if let Ok(main_hw) = FindWindowW(PCWSTR(cls_main.as_ptr()), PCWSTR::null()) {
                    if !main_hw.0.is_null() {
                        out.push(main_hw);
                    }
                }
            }
            out
        }
    }

    fn monitor_is_managed(&self, mi: &MONITORINFO) -> bool {
        self.include_secondary || (mi.dwFlags & 1) != 0
    }

    pub fn last_edge_geometry(&mut self) -> TaskbarEdgeGeometry {
        if !self.is_hidden || self.peek_visible || self.last_geom.is_none() {
            if let Some(g) = Self::detect_current_geometry() {
                self.last_geom = Some(g);
                return g;
            }
        }
        self.last_geom.unwrap_or_else(|| {
            let mon = Self::query_all_monitors()
                .into_iter()
                .find(|m| (m.dwFlags & 1) != 0)
                .map(|m| m.rcMonitor)
                .unwrap_or(RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1200,
                });
            TaskbarEdgeGeometry {
                edge: TaskbarEdge::Bottom,
                mon_rect: mon,
                bar_rect: RECT {
                    left: mon.left,
                    top: (mon.bottom - 48).max(mon.top),
                    right: mon.right,
                    bottom: mon.bottom,
                },
            }
        })
    }

    pub fn all_edge_geometries(&mut self) -> Vec<TaskbarEdgeGeometry> {
        if !self.is_hidden || self.peek_visible || self.last_geoms.is_empty() {
            let detected = Self::detect_all_geometries();
            if !detected.is_empty() {
                self.last_geom = detected.first().copied();
                self.last_geoms = detected.clone();
                return detected;
            }
        }
        if !self.last_geoms.is_empty() {
            return self.last_geoms.clone();
        }
        vec![self.last_edge_geometry()]
    }

    fn detect_hwnd_geometry(hw: HWND) -> Option<TaskbarEdgeGeometry> {
        unsafe {
            if hw.0.is_null() {
                return None;
            }
            let mut bar = RECT::default();
            if GetWindowRect(hw, &mut bar).is_err() {
                return None;
            }
            let bw = bar.right - bar.left;
            let bh = bar.bottom - bar.top;
            if bw <= 6 || bh <= 6 {
                return None;
            }
            let hmon = MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mon = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                mi.rcMonitor
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1200,
                }
            };
            let edge = if bh > bw * 2 {
                if (bar.left - mon.left).abs() <= (mon.right - bar.right).abs() {
                    TaskbarEdge::Left
                } else {
                    TaskbarEdge::Right
                }
            } else if (bar.top - mon.top).abs() <= (mon.bottom - bar.bottom).abs() {
                TaskbarEdge::Top
            } else {
                TaskbarEdge::Bottom
            };
            Some(TaskbarEdgeGeometry {
                edge,
                mon_rect: mon,
                bar_rect: bar,
            })
        }
    }

    fn detect_all_geometries() -> Vec<TaskbarEdgeGeometry> {
        let mut out = Vec::new();
        for hw in Self::collect_taskbar_hwnds() {
            if let Some(g) = Self::detect_hwnd_geometry(hw) {
                out.push(g);
            }
        }
        out
    }

    fn detect_current_geometry() -> Option<TaskbarEdgeGeometry> {
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            let main_hw = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()).ok()?;
            Self::detect_hwnd_geometry(main_hw)
        }
    }

    pub fn collect_taskbar_hwnds() -> Vec<HWND> {
        let mut result = Vec::new();
        unsafe {
            let cls_main = to_wide("Shell_TrayWnd");
            if let Ok(main_hw) = FindWindowW(PCWSTR(cls_main.as_ptr()), PCWSTR::null()) {
                if !main_hw.0.is_null() {
                    result.push(main_hw);
                }
            }

            unsafe extern "system" fn enum_sec(hwnd: HWND, lparam: LPARAM) -> BOOL {
                crate::diagnostics::guard_ffi(
                    "taskbar_hide::enum_sec_secondary",
                    || BOOL(1),
                    || {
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
                    },
                )
            }
            let _ = EnumWindows(Some(enum_sec), LPARAM((&mut result as *mut Vec<HWND>) as isize));
        }
        result
    }

    /// Returns `true` if any native Windows taskbar (`Shell_TrayWnd` or `Shell_SecondaryTrayWnd`)
    /// is currently visible (e.g., spontaneously re-shown by Explorer after Start, UAC,
    /// notifications, display wake, or Shell restart).
    #[allow(dead_code)]
    pub fn any_taskbar_visible() -> bool {
        unsafe {
            Self::collect_taskbar_hwnds()
                .into_iter()
                .any(|hw| IsWindowVisible(hw).as_bool())
        }
    }

    /// Returns `true` if any *managed* native Windows taskbar is currently visible,
    /// strictly honoring `self.include_secondary` so multi-monitor setups with Secondary
    /// Display disabled never trigger spurious re-hide loops on unmanaged monitors.
    pub fn any_target_taskbar_visible(&self) -> bool {
        unsafe {
            self.target_taskbar_hwnds()
                .into_iter()
                .any(|hw| IsWindowVisible(hw).as_bool())
        }
    }

    /// Hides a native taskbar HWND cleanly without triggering Explorer's AppBar work-area
    /// recalculation (`SWP_NOSENDCHANGING`) and without blocking if Explorer is hung.
    unsafe fn hide_taskbar_hwnd_stealth(hw: HWND) {
        if hw.0.is_null() || !IsWindowVisible(hw).as_bool() {
            return;
        }
        let hung = IsHungAppWindow(hw).as_bool();
        let mut flags = SWP_NOACTIVATE
            | SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_NOZORDER
            | SWP_HIDEWINDOW
            | SWP_NOSENDCHANGING;
        if hung {
            flags |= SWP_ASYNCWINDOWPOS;
        }
        let _ = SetWindowPos(hw, None, 0, 0, 0, 0, flags);
        if IsWindowVisible(hw).as_bool() {
            let _ = ShowWindowAsync(hw, SW_HIDE);
        }
    }

    pub fn query_all_monitors() -> Vec<MONITORINFO> {
        let mut list = Vec::new();
        unsafe {
            unsafe extern "system" fn cb(
                hmon: HMONITOR,
                _hdc: HDC,
                _rc: *mut RECT,
                lp: LPARAM,
            ) -> BOOL {
                crate::diagnostics::guard_ffi(
                    "taskbar_hide::query_all_monitors_cb",
                    || BOOL(1),
                    || {
                        let vec = &mut *(lp.0 as *mut Vec<MONITORINFO>);
                        let mut mi = MONITORINFO {
                            cbSize: size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                            vec.push(mi);
                        }
                        BOOL(1)
                    },
                )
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

    pub fn main_taskbar_exists(&self) -> bool {
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null())
                .map(|h| !h.0.is_null())
                .unwrap_or(false)
        }
    }

    pub fn is_main_taskbar_visible() -> bool {
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null())
                .map(|h| !h.0.is_null() && IsWindowVisible(h).as_bool())
                .unwrap_or(false)
        }
    }

    pub fn is_main_taskbar_cloaked() -> bool {
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            let Ok(h) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) else {
                return false;
            };
            if h.0.is_null() {
                return false;
            }
            let mut cloaked: u32 = 0;
            DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32) as *mut c_void,
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
        }
    }

    pub fn uncloak_taskbar_windows() {
        unsafe {
            let uncloak: u32 = 0;
            for hw in Self::collect_taskbar_hwnds() {
                if !hw.0.is_null() {
                    let _ = DwmSetWindowAttribute(
                        hw,
                        DWMWA_CLOAK,
                        (&uncloak as *const u32) as *const c_void,
                        size_of::<u32>() as u32,
                    );
                }
            }
        }
    }

    unsafe fn collect_bar_rects() -> Vec<RECT> {
        let mut bar_rects = Vec::new();
        for hw in Self::collect_taskbar_hwnds() {
            let mut r = RECT::default();
            if GetWindowRect(hw, &mut r).is_ok() {
                bar_rects.push(r);
            }
        }
        bar_rects
    }

    fn resolve_monitor_work(
        &self,
        mi: &MONITORINFO,
        bar_rects: &[RECT],
        prefer_current_work: bool,
    ) -> RECT {
        for br in bar_rects {
            let inf = Self::infer_work_from_bar(mi.rcMonitor, *br);
            if inf != mi.rcMonitor {
                return inf;
            }
        }
        if prefer_current_work && mi.rcWork != mi.rcMonitor {
            return mi.rcWork;
        }
        if let Some(saved) = self.monitors.iter().find(|m| m.rc_monitor == mi.rcMonitor) {
            if saved.orig_work != mi.rcMonitor {
                return saved.orig_work;
            }
        }
        mi.rcMonitor
    }

    pub fn hide(&mut self, expand_workarea: bool) -> bool {
        let detected = Self::detect_all_geometries();
        if !detected.is_empty() {
            self.last_geom = detected.first().copied();
            self.last_geoms = detected;
        } else if let Some(g) = Self::detect_current_geometry() {
            self.last_geom = Some(g);
        }
        self.is_hidden = true;
        self.peek_visible = false;
        let mut wa_changed = false;
        unsafe {
            let cls = to_wide("Shell_TrayWnd");
            let Ok(main_hw) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) else {
                return false;
            };
            if main_hw.0.is_null() {
                return false;
            }

            let bar_rects = Self::collect_bar_rects();

            for mi in Self::query_all_monitors() {
                let orig = self.resolve_monitor_work(&mi, &bar_rects, true);
                if let Some(existing) = self
                    .monitors
                    .iter_mut()
                    .find(|m| m.rc_monitor == mi.rcMonitor)
                {
                    if orig != mi.rcMonitor {
                        existing.orig_work = orig;
                    }
                } else {
                    self.monitors.push(MonitorWorkState {
                        orig_work: orig,
                        rc_monitor: mi.rcMonitor,
                    });
                }
            }

            // Hide target taskbar windows stealthily FIRST so Explorer never thrashes rcWork or hangs our UI thread
            for hw in self.target_taskbar_hwnds() {
                Self::hide_taskbar_hwnd_stealth(hw);
            }

            if expand_workarea {
                // Keep fWinIni = 0 and do NOT broadcast WM_SETTINGCHANGE here;
                // broadcasting causes Explorer to re-assert its AppBar workarea back to (72,0).
                for mi in Self::query_all_monitors() {
                    if !self.monitor_is_managed(&mi) {
                        continue;
                    }
                    if mi.rcWork != mi.rcMonitor {
                        let mut full = mi.rcMonitor;
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut full as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        wa_changed = true;
                    }
                }
                if wa_changed {
                    Self::refit_maximized_windows();
                }
            }
        }
        wa_changed
    }

    pub fn settle_hidden(&mut self, expand_workarea: bool) -> bool {
        if !self.is_hidden || self.peek_visible {
            return false;
        }
        let mut wa_changed = false;
        unsafe {
            for hw in self.target_taskbar_hwnds() {
                Self::hide_taskbar_hwnd_stealth(hw);
            }
            if expand_workarea {
                for mi in Self::query_all_monitors() {
                    if !self.monitor_is_managed(&mi) {
                        continue;
                    }
                    if mi.rcWork != mi.rcMonitor {
                        let mut full = mi.rcMonitor;
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut full as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        wa_changed = true;
                    }
                }
                if wa_changed {
                    Self::refit_maximized_windows();
                }
            }
        }
        wa_changed
    }

    /// Reserves (or releases, if None / thickness <= 0) WorkArea on the primary monitor for
    pub fn apply_edge_reserve(mon_rect: RECT, edge: TaskbarEdge, thick: i32) -> RECT {
        let mut target = mon_rect;
        let t = thick.max(0);
        if t > 0 {
            match edge {
                TaskbarEdge::Bottom => {
                    target.bottom = (target.bottom - t).max(target.top + 240);
                }
                TaskbarEdge::Top => {
                    target.top = (target.top + t).min(target.bottom - 240);
                }
                TaskbarEdge::Left => {
                    target.left = (target.left + t).min(target.right - 320);
                }
                TaskbarEdge::Right => {
                    target.right = (target.right - t).max(target.left + 320);
                }
            }
        }
        target
    }

    /// Snapshots each monitor's `(rcMonitor, rcWork)` so temporary native `Shell_TrayWnd` wakes
    /// (such as hidden-tray overflow or Edge Hover Peek) can immediately restore work areas if
    /// Explorer overwrites them.
    pub fn snapshot_work_areas() -> Vec<(RECT, RECT)> {
        Self::query_all_monitors()
            .into_iter()
            .map(|mi| (mi.rcMonitor, mi.rcWork))
            .collect()
    }

    /// Restores previously snapshotted monitor work areas if Explorer mutated any monitor's
    /// `rcWork`, and immediately refits maximized windows so none stay shifted or clipped.
    pub fn restore_work_areas_and_refit(saved: &[(RECT, RECT)]) -> bool {
        if saved.is_empty() {
            return false;
        }
        unsafe {
            let mut changed = false;
            for mi in Self::query_all_monitors() {
                if let Some(&(_, target)) = saved.iter().find(|&&(m, _)| m == mi.rcMonitor) {
                    if mi.rcWork != target {
                        let mut wr = target;
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut wr as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        changed = true;
                    }
                }
            }
            if changed {
                Self::refit_maximized_windows();
            }
            changed
        }
    }

    /// Always-Visible Interactive Docks so maximized windows never extend behind any managed monitor's dock.
    pub fn apply_dock_work_area(reserves: &[(RECT, TaskbarEdge, i32)]) -> bool {
        unsafe {
            let mut changed = false;
            for mi in Self::query_all_monitors() {
                let has_for_mon = reserves.iter().any(|(rc, _, _)| *rc == mi.rcMonitor);
                // When Secondary Display is OFF, `reserves` contains only primary monitor; never
                // overwrite an unmanaged secondary monitor's native Windows taskbar work area!
                if !has_for_mon && (mi.dwFlags & 1) == 0 {
                    continue;
                }
                let target = reserves
                    .iter()
                    .filter(|(rc, _, _)| *rc == mi.rcMonitor)
                    .fold(mi.rcMonitor, |acc, &(_, edge, thick)| {
                        Self::apply_edge_reserve(acc, edge, thick)
                    });
                if mi.rcWork != target {
                    let mut wr = target;
                    let _ = SystemParametersInfoW(
                        SPI_SETWORKAREA,
                        0,
                        Some((&mut wr as *mut RECT) as *mut c_void),
                        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                    );
                    changed = true;
                }
            }
            if changed {
                // Keep fWinIni = 0 and do NOT broadcast WM_SETTINGCHANGE(SPI_SETWORKAREA) to
                // HWND_BROADCAST here: Shell_TrayWnd (explorer.exe) reacts to that broadcast by
                // immediately re-asserting its hidden native AppBar work area (72px bottom / 0px top),
                // wiping out our custom dock & top-bar reserves and causing docks to overlap apps.
                Self::refit_maximized_windows();
            }
            changed
        }
    }

    /// Reveals Shell_TrayWnd while hidden.
    /// `overlay_only = true` (`Edge Hover Peek`) uses `SWP_SHOWWINDOW | SWP_NOSENDCHANGING`
    /// WITHOUT `ShowWindow(SW_SHOWNA)` or `0x05CA` so Explorer's AppBar manager never shrinks
    /// `rcWork` and maximized windows never resize or twitch!
    /// `overlay_only = false` (`Smart Auto-Hide`) docks the taskbar cleanly and slides
    /// maximized windows aside so the peeked bar never covers app sidebars or headers.
    pub fn peek_show(&mut self, overlay_only: bool) {
        if !self.is_hidden || self.peek_visible {
            return;
        }
        self.peek_visible = true;
        unsafe {
            if overlay_only {
                let hwnds = self.target_taskbar_hwnds();
                for &hw in &hwnds {
                    let _ = SetWindowPos(
                        hw,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE
                            | SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_SHOWWINDOW
                            | SWP_NOSENDCHANGING,
                    );
                    let _ = InvalidateRect(Some(hw), None, true);
                }
                // Safety net only: if Explorer still externally mutated rcWork, restore it.
                let mut wa_restored = false;
                for mi in Self::query_all_monitors() {
                    if !self.monitor_is_managed(&mi) {
                        continue;
                    }
                    if mi.rcWork != mi.rcMonitor {
                        let mut full = mi.rcMonitor;
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut full as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        wa_restored = true;
                    }
                }
                if wa_restored {
                    Self::refit_maximized_windows();
                }
            } else {
                let cls = to_wide("Shell_TrayWnd");
                if let Ok(main_hw) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
                    if !main_hw.0.is_null() {
                        let mut res = 0usize;
                        let _ = SendMessageTimeoutW(
                            main_hw,
                            0x05CA,
                            WPARAM(0),
                            LPARAM(0),
                            SMTO_ABORTIFHUNG,
                            120,
                            Some(&mut res),
                        );
                    }
                }
                let bar_rects = Self::collect_bar_rects();
                for mi in Self::query_all_monitors() {
                    let mut target = self.resolve_monitor_work(&mi, &bar_rects, false);
                    if target != mi.rcMonitor && mi.rcWork != target {
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut target as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                    }
                }
                for hw in Self::collect_taskbar_hwnds() {
                    let _ = ShowWindow(hw, SW_SHOWNA);
                    let _ = SetWindowPos(
                        hw,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE
                            | SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_SHOWWINDOW
                            | SWP_NOSENDCHANGING,
                    );
                    let _ = InvalidateRect(Some(hw), None, true);
                }
                Self::refit_maximized_windows();
            }
            let detected = Self::detect_all_geometries();
            if !detected.is_empty() {
                self.last_geom = detected.first().copied();
                self.last_geoms = detected;
            }
        }
    }

    pub fn keep_peek_topmost(&self, overlay_only: bool) {
        if !self.is_hidden || !self.peek_visible {
            return;
        }
        unsafe {
            for hw in Self::collect_taskbar_hwnds() {
                if !hw.0.is_null() {
                    let vis = IsWindowVisible(hw).as_bool();
                    let ex = GetWindowLongW(hw, GWL_EXSTYLE) as u32;
                    let is_topmost = (ex & WS_EX_TOPMOST.0) != 0;
                    if !vis || !is_topmost {
                        if !vis && !overlay_only {
                            let _ = ShowWindow(hw, SW_SHOWNA);
                        }
                        let _ = SetWindowPos(
                            hw,
                            Some(HWND_TOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE
                                | SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_SHOWWINDOW
                                | SWP_NOSENDCHANGING,
                        );
                    }
                }
            }
            if overlay_only {
                let mut wa_restored = false;
                for mi in Self::query_all_monitors() {
                    if mi.rcWork != mi.rcMonitor {
                        let mut full = mi.rcMonitor;
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut full as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        wa_restored = true;
                    }
                }
                if wa_restored {
                    Self::refit_maximized_windows();
                }
            }
        }
    }

    pub fn peek_hide(&mut self, overlay_only: bool) {
        if !self.is_hidden || !self.peek_visible {
            return;
        }
        self.peek_visible = false;
        unsafe {
            for hw in self.target_taskbar_hwnds() {
                if IsWindowVisible(hw).as_bool() {
                    if overlay_only {
                        let _ = SetWindowPos(
                            hw,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE
                                | SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER
                                | SWP_HIDEWINDOW
                                | SWP_NOSENDCHANGING,
                        );
                    } else {
                        let _ = ShowWindow(hw, SW_HIDE);
                        let _ = SendMessageTimeoutW(
                            hw,
                            windows::Win32::UI::WindowsAndMessaging::WM_NULL,
                            WPARAM(0),
                            LPARAM(0),
                            SMTO_ABORTIFHUNG,
                            50,
                            None,
                        );
                    }
                }
            }
            let mut wa_restored = false;
            for mi in Self::query_all_monitors() {
                if !self.monitor_is_managed(&mi) {
                    continue;
                }
                if mi.rcWork != mi.rcMonitor {
                    let mut full = mi.rcMonitor;
                    let _ = SystemParametersInfoW(
                        SPI_SETWORKAREA,
                        0,
                        Some((&mut full as *mut RECT) as *mut c_void),
                        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                    );
                    wa_restored = true;
                }
            }
            // In overlay_only (Edge Hover Reveal), only refit if Explorer actually mutated rcWork
            // so maximized windows never twitch on hover leave.
            if !overlay_only || wa_restored {
                Self::refit_maximized_windows();
            }
        }
    }

    unsafe fn reveal_taskbar_windows() {
        Self::uncloak_taskbar_windows();
        let hws = Self::collect_taskbar_hwnds();
        for &hw in &hws {
            if IsHungAppWindow(hw).as_bool() {
                continue;
            }
            let _ = SetWindowRgn(hw, None, true);
            let _ = ShowWindowAsync(hw, SW_SHOWNA);
            let _ = SetWindowPos(
                hw,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE
                    | SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_SHOWWINDOW
                    | SWP_ASYNCWINDOWPOS,
            );
            let _ = InvalidateRect(Some(hw), None, false);
            let _ = RedrawWindow(
                Some(hw),
                None,
                None,
                RDW_INVALIDATE | RDW_ALLCHILDREN,
            );
        }
        let cls = to_wide("Shell_TrayWnd");
        if let Ok(main_hw) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) {
            if !main_hw.0.is_null() {
                let mut res = 0usize;
                let _ = SendMessageTimeoutW(
                    main_hw,
                    0x05CA,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    120,
                    Some(&mut res),
                );
                // `ShowWindowAsync` / `SWP_ASYNCWINDOWPOS` post to Explorer's queue and return
                // BEFORE `IsWindowVisible(Shell_TrayWnd)` flips true! Wait briefly for Explorer
                // to process the show (with synchronous `ShowWindow` fallback if still hidden
                // and responsive) so `restore_on_exit` NEVER falsely restarts `explorer.exe` and
                // closes the user's open File Explorer windows.
                let wait_start = std::time::Instant::now();
                let mut tried_sync = false;
                while !IsWindowVisible(main_hw).as_bool()
                    && wait_start.elapsed() < std::time::Duration::from_millis(240)
                {
                    if !tried_sync
                        && wait_start.elapsed() >= std::time::Duration::from_millis(45)
                        && !IsHungAppWindow(main_hw).as_bool()
                    {
                        tried_sync = true;
                        for &hw in &hws {
                            if !IsHungAppWindow(hw).as_bool() {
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
                            }
                        }
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                }
            }
        }
    }

    unsafe fn finalize_restore_workarea() {
        // Broadcast async so Explorer re-docks its AppBar cleanly and slow apps never stall exit
        let _ = SendNotifyMessageW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(SPI_SETWORKAREA_PARAM),
            LPARAM(0),
        );
        Self::refit_maximized_windows();
    }

    pub fn show(&mut self, restore_workarea: bool) -> bool {
        self.is_hidden = false;
        self.peek_visible = false;
        let mut wa_changed = false;
        unsafe {
            Self::reveal_taskbar_windows();
            if restore_workarea {
                let bar_rects = Self::collect_bar_rects();
                for mi in Self::query_all_monitors() {
                    let mut rest = self.resolve_monitor_work(&mi, &bar_rects, false);
                    if rest != mi.rcMonitor && mi.rcWork != rest {
                        let _ = SystemParametersInfoW(
                            SPI_SETWORKAREA,
                            0,
                            Some((&mut rest as *mut RECT) as *mut c_void),
                            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                        );
                        wa_changed = true;
                    }
                }
                if wa_changed {
                    Self::finalize_restore_workarea();
                }
            }
        }
        wa_changed
    }

    pub fn emergency_restore_windows_taskbar() {
        unsafe {
            Self::reveal_taskbar_windows();
            if !crate::config::get_native_autohide() {
                let bar_rects = Self::collect_bar_rects();
                for mi in Self::query_all_monitors() {
                    let mut rest = mi.rcMonitor;
                    for br in &bar_rects {
                        let inf = Self::infer_work_from_bar(mi.rcMonitor, *br);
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
                Self::finalize_restore_workarea();
            }
        }
    }

    /// Re-fits already-maximized visible windows to the current monitor workarea without
    /// changing focus or Z-order, only when their visible frame differs from rcWork.
    fn refit_maximized_windows() {
        unsafe {
            let mut list: Vec<(HWND, RECT)> = Vec::new();
            unsafe extern "system" fn enum_zoomed(hwnd: HWND, lp: LPARAM) -> BOOL {
                crate::diagnostics::guard_ffi(
                    "taskbar_hide::enum_zoomed",
                    || BOOL(1),
                    || enum_zoomed_inner(hwnd, lp),
                )
            }
            unsafe fn enum_zoomed_inner(hwnd: HWND, lp: LPARAM) -> BOOL {
                let out = &mut *(lp.0 as *mut Vec<(HWND, RECT)>);
                if !IsWindowVisible(hwnd).as_bool()
                    || IsIconic(hwnd).as_bool()
                    || !IsZoomed(hwnd).as_bool()
                    || IsHungAppWindow(hwnd).as_bool()
                {
                    return BOOL(1);
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                    return BOOL(1);
                }
                let mut cloaked: u32 = 0;
                if DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED,
                    (&mut cloaked as *mut u32) as *mut _,
                    size_of::<u32>() as u32,
                )
                .is_ok()
                    && cloaked != 0
                {
                    return BOOL(1);
                }
                let mut buf = [0u16; 128];
                let len = GetClassNameW(hwnd, &mut buf);
                if len > 0 {
                    let cls = String::from_utf16_lossy(&buf[..len as usize]);
                    if matches!(
                        cls.as_str(),
                        "Progman"
                            | "WorkerW"
                            | "Shell_TrayWnd"
                            | "Shell_SecondaryTrayWnd"
                            | "RainmeterMeterWindow"
                            | "AutumnDeckHiddenWnd"
                            | "AutumnDeckGlassWnd"
                            | "AutumnDeckBlurWnd"
                            | "AutumnDeckGlassAcrylicWnd"
                            | "AutumnCleanTopBarWnd"
                            | "AutumnTopPopoverWnd"
                            | "AutumnTaskbarHiddenWnd"
                            | "AutumnTaskbarGlassWnd"
                            | "AutumnTaskbarBlurWnd"
                            | "AutumnMacDockWnd"
                            | "AutumnDockThumbWnd"
                            | "AutumnSettingsWnd"
                    ) {
                        return BOOL(1);
                    }
                }
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    return BOOL(1);
                }
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                let mut frame = RECT::default();
                let ok_frame = DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&mut frame as *mut RECT) as *mut _,
                    size_of::<RECT>() as u32,
                )
                .is_ok();
                if ok_frame {
                    // Never shrink genuine borderless fullscreen apps/games
                    if (style & WS_CAPTION.0) == 0 && frame == mi.rcMonitor {
                        return BOOL(1);
                    }
                    let w = mi.rcWork;
                    let differs = (frame.left - w.left).abs() > 2
                        || (frame.top - w.top).abs() > 2
                        || (frame.right - w.right).abs() > 2
                        || (frame.bottom - w.bottom).abs() > 2;
                    if differs {
                        out.push((hwnd, w));
                    }
                } else {
                    out.push((hwnd, mi.rcWork));
                }
                BOOL(1)
            }
            let _ = EnumWindows(Some(enum_zoomed), LPARAM((&mut list as *mut Vec<(HWND, RECT)>) as isize));

            let fg_before = GetForegroundWindow();
            for (hwnd, w) in list {
                let responsive = !IsHungAppWindow(hwnd).as_bool()
                    && SendMessageTimeoutW(
                        hwnd,
                        WM_NULL,
                        WPARAM(0),
                        LPARAM(0),
                        SMTO_ABORTIFHUNG,
                        40,
                        None,
                    )
                    .0 != 0;
                if !responsive {
                    continue;
                }
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                // Chromium/Electron/UWP windows sometimes keep their previous maximized frame
                // after SWP_FRAMECHANGED alone; snap their outer rect cleanly into `w` without
                // broadcasting WM_SETTINGCHANGE to explorer.exe.
                let mut frame = RECT::default();
                let mut win_rc = RECT::default();
                if DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&mut frame as *mut RECT) as *mut _,
                    size_of::<RECT>() as u32,
                )
                .is_ok()
                    && GetWindowRect(hwnd, &mut win_rc).is_ok()
                {
                    let still_differs = (frame.top - w.top).abs() > 3
                        || (frame.bottom - w.bottom).abs() > 3
                        || (frame.left - w.left).abs() > 3
                        || (frame.right - w.right).abs() > 3;
                    if still_differs {
                        // Clamp extended-frame invisible border margins tightly (<= 10px) so
                        // custom-titlebar Electron/Chromium maximized windows (e.g. VS Code /
                        // Antigravity) are never pushed off-edge by transient DWM frame deltas.
                        let bl = (frame.left - win_rc.left).clamp(0, 10);
                        let bt = (frame.top - win_rc.top).clamp(0, 10);
                        let br = (win_rc.right - frame.right).clamp(0, 10);
                        let bb = (win_rc.bottom - frame.bottom).clamp(0, 10);
                        let target_w = (w.right - w.left) + bl + br;
                        let target_h = (w.bottom - w.top) + bt + bb;
                        if target_w >= 320 && target_h >= 240 {
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                w.left - bl,
                                w.top - bt,
                                target_w,
                                target_h,
                                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        }
                    }
                }
            }
            if !fg_before.0.is_null() && GetForegroundWindow() != fg_before {
                let _ = SetForegroundWindow(fg_before);
            }
        }
    }

    pub fn clear_monitor_cache(&mut self) {
        self.monitors.clear();
        self.last_geom = None;
        self.last_geoms.clear();
    }

    pub fn refresh_geometry_cache(&mut self) {
        let detected = Self::detect_all_geometries();
        if !detected.is_empty() {
            self.last_geom = detected.first().copied();
            self.last_geoms = detected;
        } else if let Some(g) = Self::detect_current_geometry() {
            self.last_geom = Some(g);
        }
    }

    /// Checks whether `hwnd` is a managed native taskbar class (`Shell_TrayWnd` or, when
    /// enabled, `Shell_SecondaryTrayWnd`).
    pub fn is_managed_taskbar_hwnd(&self, hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        unsafe {
            let mut buf = [0u16; 128];
            let len = GetClassNameW(hwnd, &mut buf);
            if len <= 0 {
                return false;
            }
            let cls = String::from_utf16_lossy(&buf[..len as usize]);
            cls == "Shell_TrayWnd"
                || (self.include_secondary && cls == "Shell_SecondaryTrayWnd")
        }
    }

    /// Re-hides `hwnd` immediately if it is a managed native taskbar window and taskbar hiding
    /// is currently active. Returns `true` iff `hwnd` matched a managed taskbar window so callers
    /// can avoid flooding message queues for unrelated system windows.
    pub fn handle_show_event(&self, hwnd: HWND) -> bool {
        if !self.is_hidden || self.peek_visible || !self.is_managed_taskbar_hwnd(hwnd) {
            return false;
        }
        unsafe {
            Self::hide_taskbar_hwnd_stealth(hwnd);
        }
        true
    }
}

struct MaxCheckCtx {
    primary_mon: HMONITOR,
    mon_rect: RECT,
    strict_desktop_cover: bool,
    found_maximized: bool,
}

/// Pure classifier determining whether an opaque visible window rect covers a monitor.
/// - When `strict_desktop_cover == false` (Taskbar Smart Auto-Hide): `IsZoomed`, full-monitor
///   enclosure, or `>= 80%` intersection area triggers auto-hide.
/// - When `strict_desktop_cover == true` (Desktop Widgets & Live Wallpaper — Issue #21):
///   ONLY true maximized (`IsZoomed`) or near-total borderless coverage (`>= 95%` intersection
///   area) counts as covering the desktop, so resizing a floating window to ~75%–90% NEVER
///   freezes still-visible widgets or wallpapers!
#[inline]
pub(crate) fn window_covers_monitor_area(
    win_rect: RECT,
    mon_rect: RECT,
    is_zoomed: bool,
    strict_desktop_cover: bool,
) -> bool {
    if is_zoomed {
        return true;
    }
    if win_rect.left <= mon_rect.left
        && win_rect.top <= mon_rect.top
        && win_rect.right >= mon_rect.right
        && win_rect.bottom >= mon_rect.bottom
    {
        return true;
    }
    let il = win_rect.left.max(mon_rect.left);
    let it = win_rect.top.max(mon_rect.top);
    let ir = win_rect.right.min(mon_rect.right);
    let ib = win_rect.bottom.min(mon_rect.bottom);
    let iw = (ir - il).max(0) as i64;
    let ih = (ib - it).max(0) as i64;
    let inter_area = iw * ih;
    let mon_w = (mon_rect.right - mon_rect.left).max(1) as i64;
    let mon_h = (mon_rect.bottom - mon_rect.top).max(1) as i64;
    let mon_area = mon_w * mon_h;
    if strict_desktop_cover {
        inter_area * 100 >= mon_area * 95
    } else {
        inter_area * 10 >= mon_area * 8
    }
}

fn check_monitor_covered(target_mon_rect: RECT, strict_desktop_cover: bool) -> bool {
    unsafe {
        let cx = target_mon_rect.left + (target_mon_rect.right - target_mon_rect.left) / 2;
        let cy = target_mon_rect.top + (target_mon_rect.bottom - target_mon_rect.top) / 2;
        let target_mon = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: cx, y: cy },
            MONITOR_DEFAULTTONEAREST,
        );
        let fg = GetForegroundWindow();
        if !fg.0.is_null() && MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) == target_mon {
            let mut buf = [0u16; 128];
            let len = GetClassNameW(fg, &mut buf);
            if len > 0 {
                let cls = String::from_utf16_lossy(&buf[..len as usize]);
                if matches!(
                    cls.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "AutumnDesktopWidgetsWnd"
                        | "AutumnVideoWallpaperWnd"
                ) {
                    return false;
                }
            }
        }

        let mut ctx = MaxCheckCtx {
            primary_mon: target_mon,
            mon_rect: target_mon_rect,
            strict_desktop_cover,
            found_maximized: false,
        };
        let _ = EnumWindows(
            Some(enum_max_proc),
            LPARAM((&mut ctx as *mut MaxCheckCtx) as isize),
        );
        ctx.found_maximized
    }
}

pub fn has_maximized_or_fullscreen_on_monitor(target_mon_rect: RECT) -> bool {
    check_monitor_covered(target_mon_rect, false)
}

/// Strict per-monitor desktop coverage check for Desktop Widgets & Live Wallpapers (Issue #21):
/// uses visible DWM extended frame bounds (excluding invisible drop-shadow borders) and requires
/// `IsZoomed` or `>= 95%` monitor area coverage so normal ~75%–90% resized windows never freeze
/// visible desktop widgets or wallpapers.
pub fn is_monitor_covered_for_desktop(target_mon_rect: RECT) -> bool {
    check_monitor_covered(target_mon_rect, true)
}

pub fn has_maximized_or_fullscreen_window() -> bool {
    unsafe {
        let primary_mon = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon_rect = if GetMonitorInfoW(primary_mon, &mut mi).as_bool() {
            mi.rcMonitor
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1200 }
        };
        has_maximized_or_fullscreen_on_monitor(mon_rect)
    }
}

unsafe extern "system" fn enum_max_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    crate::diagnostics::guard_ffi(
        "taskbar_hide::enum_max_proc",
        || BOOL(1),
        || enum_max_proc_inner(hwnd, lparam),
    )
}

unsafe fn enum_max_proc_inner(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut MaxCheckCtx);

    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }

    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 {
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        // Reaching the desktop plane in Z-order means no window above the desktop is maximized
        if cls == "Progman" || cls == "WorkerW" {
            let def_w = to_wide("SHELLDLL_DefView");
            if let Ok(dv) = windows::Win32::UI::WindowsAndMessaging::FindWindowExW(
                Some(hwnd),
                None,
                PCWSTR(def_w.as_ptr()),
                PCWSTR::null(),
            ) {
                if !dv.0.is_null() {
                    return BOOL(0);
                }
            }
            if cls == "Progman" {
                return BOOL(0);
            }
            return BOOL(1);
        }
        if matches!(
            cls.as_str(),
            "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "RainmeterMeterWindow"
                | "AutumnDeckHiddenWnd"
                | "AutumnDeckGlassWnd"
                | "AutumnDeckBlurWnd"
                | "AutumnDeckGlassAcrylicWnd"
                | "AutumnCleanTopBarWnd"
                | "AutumnTopPopoverWnd"
                | "AutumnMacDockWnd"
                | "AutumnDockThumbWnd"
                | "AutumnTaskbarHiddenWnd"
                | "AutumnTaskbarGlassWnd"
                | "AutumnTaskbarBlurWnd"
                | "AutumnSettingsWnd"
                | "AutumnDesktopWidgetsWnd"
                | "AutumnVideoWallpaperWnd"
                | "AutumnDeckDynamicNotchWnd"
                | "AutumnTrayOverflowFrontWnd"
                | "AutumnEdgeLightWnd"
                | "AutumnPrivacyCloakWnd"
                | "Windows.UI.Core.CoreWindow"
                | "ForegroundStaging"
                | "ApplicationManager_DesktopShellWindow"
                | "DummyDwmListenerWindow"
                | "XamlExplorerHostIslandWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ) {
            return BOOL(1);
        }
    }

    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return BOOL(1);
    }
    if (ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0)) != 0 {
        return BOOL(1);
    }

    if (ex_style & WS_EX_APPWINDOW.0) == 0 {
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
            if !owner.0.is_null() {
                return BOOL(1);
            }
        }
    }

    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32) as *mut _,
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return BOOL(1);
    }

    if GetWindowTextLengthW(hwnd) <= 0 {
        return BOOL(1);
    }

    let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    if hmon != ctx.primary_mon {
        return BOOL(1);
    }

    let is_zoomed = IsZoomed(hwnd).as_bool();
    if is_zoomed {
        ctx.found_maximized = true;
        return BOOL(0);
    }

    let mut r = RECT::default();
    let got_rect = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&mut r as *mut RECT) as *mut _,
        size_of::<RECT>() as u32,
    )
    .is_ok()
        || GetWindowRect(hwnd, &mut r).is_ok();
    if got_rect && window_covers_monitor_area(r, ctx.mon_rect, is_zoomed, ctx.strict_desktop_cover) {
        ctx.found_maximized = true;
        return BOOL(0);
    }

    BOOL(1)
}

struct OverlapCheckCtx {
    target: RECT,
    found: bool,
}

/// Returns `true` when any visible, non-cloaked, non-minimized normal app window on the active
/// Virtual Desktop actually overlaps `target_rect` (at least 16x12 px inside its DWM extended
/// frame bounds). Maximized windows stopped cleanly above a reserved dock work area have 0px
/// overlap and return `false`.
pub fn has_app_window_overlapping_rect(target_rect: RECT) -> bool {
    if target_rect.right - target_rect.left < 8 || target_rect.bottom - target_rect.top < 8 {
        return false;
    }
    unsafe {
        let mut ctx = OverlapCheckCtx {
            target: target_rect,
            found: false,
        };
        let _ = EnumWindows(
            Some(enum_overlap_proc),
            LPARAM((&mut ctx as *mut OverlapCheckCtx) as isize),
        );
        ctx.found
    }
}

unsafe extern "system" fn enum_overlap_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    crate::diagnostics::guard_ffi(
        "taskbar_hide::enum_overlap_proc",
        || BOOL(1),
        || enum_overlap_proc_inner(hwnd, lparam),
    )
}

unsafe fn enum_overlap_proc_inner(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut OverlapCheckCtx);
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 {
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        if cls == "Progman" || cls == "WorkerW" {
            let def_w = to_wide("SHELLDLL_DefView");
            if let Ok(dv) = windows::Win32::UI::WindowsAndMessaging::FindWindowExW(
                Some(hwnd),
                None,
                PCWSTR(def_w.as_ptr()),
                PCWSTR::null(),
            ) {
                if !dv.0.is_null() {
                    return BOOL(0);
                }
            }
            if cls == "Progman" {
                return BOOL(0);
            }
            return BOOL(1);
        }
        if matches!(
            cls.as_str(),
            "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "RainmeterMeterWindow"
                | "AutumnDeckHiddenWnd"
                | "AutumnDeckGlassWnd"
                | "AutumnDeckBlurWnd"
                | "AutumnDeckGlassAcrylicWnd"
                | "AutumnCleanTopBarWnd"
                | "AutumnTopPopoverWnd"
                | "AutumnMacDockWnd"
                | "AutumnDockThumbWnd"
                | "AutumnTaskbarHiddenWnd"
                | "AutumnTaskbarGlassWnd"
                | "AutumnTaskbarBlurWnd"
                | "AutumnDesktopWidgetsWnd"
                | "AutumnVideoWallpaperWnd"
                | "AutumnDeckDynamicNotchWnd"
                | "AutumnTrayOverflowFrontWnd"
                | "AutumnEdgeLightWnd"
                | "AutumnPrivacyCloakWnd"
                | "Windows.UI.Core.CoreWindow"
                | "ForegroundStaging"
                | "ApplicationManager_DesktopShellWindow"
                | "DummyDwmListenerWindow"
                | "XamlExplorerHostIslandWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ) {
            return BOOL(1);
        }
    }

    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return BOOL(1);
    }
    if (ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0)) != 0 {
        return BOOL(1);
    }
    if (ex_style & WS_EX_APPWINDOW.0) == 0 {
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
            if !owner.0.is_null() {
                return BOOL(1);
            }
        }
    }

    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32) as *mut _,
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return BOOL(1);
    }
    if GetWindowTextLengthW(hwnd) <= 0 {
        return BOOL(1);
    }

    let mut r = RECT::default();
    let got_rect = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&mut r as *mut RECT) as *mut _,
        size_of::<RECT>() as u32,
    )
    .is_ok()
        || GetWindowRect(hwnd, &mut r).is_ok();
    if got_rect {
        let ow = r.right.min(ctx.target.right) - r.left.max(ctx.target.left);
        let oh = r.bottom.min(ctx.target.bottom) - r.top.max(ctx.target.top);
        if ow >= 16 && oh >= 12 {
            ctx.found = true;
            return BOOL(0);
        }
    }
    BOOL(1)
}

pub fn is_shell_flyout_active() -> bool {
    unsafe {
        let mut gti = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(0, &mut gti).is_ok()
            && (gti.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0)) != 0
        {
            return true;
        }
        // Keep peeked native taskbar open while hovering app thumbnail previews (WS_EX_NOACTIVATE)
        let thumb_cls = to_wide("TaskListThumbnailWnd");
        if let Ok(thumb_hw) = FindWindowW(PCWSTR(thumb_cls.as_ptr()), PCWSTR::null()) {
            if !thumb_hw.0.is_null() && IsWindowVisible(thumb_hw).as_bool() {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 128];
        let len = GetClassNameW(fg, &mut buf);
        if len <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "XamlExplorerHostIslandWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "NotifyIconOverflowWindow"
                | "#32768"
                | "Xaml_WindowedPopupClass"
                | "Microsoft.UI.Content.PopupWindowSiteBridge"
                | "ControlCenterWindow"
        )
    }
}

/// Pure classifier distinguishing true fullscreen / borderless-fullscreen games & apps from
/// ordinary maximized desktop windows (even when our virtual dock expands `rcWork == rcMonitor`).
fn classify_fullscreen_window(
    quns_d3d: bool,
    quns_busy: bool,
    covers_monitor: bool,
    has_caption: bool,
    is_zoomed: bool,
) -> bool {
    if quns_d3d {
        return true;
    }
    if !covers_monitor {
        return false;
    }
    quns_busy || (!has_caption && !is_zoomed)
}

fn is_shell_or_desktop_class(cls: &str) -> bool {
    matches!(
        cls,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "TaskListThumbnailWnd"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "XamlExplorerHostIslandWindow"
            | "Windows.UI.Core.CoreWindow"
            | "ControlCenterWindow"
            | "AutumnDesktopWidgetsWnd"
            | "AutumnVideoWallpaperWnd"
            | "AutumnMacDockWnd"
            | "AutumnCleanTopBarWnd"
            | "AutumnTopPopoverWnd"
            | "AutumnDockThumbWnd"
            | "AutumnDeckDynamicNotchWnd"
            | "AutumnTrayOverflowFrontWnd"
            | "AutumnEdgeLightWnd"
            | "AutumnPrivacyCloakWnd"
            | "AutumnDeckSettingsWnd"
            | "AutumnDeckHiddenWnd"
            | "AutumnTaskbarSettingsWnd"
            | "AutumnTaskbarHiddenWnd"
    )
}

/// Anti-cheat safe fullscreen game / app detector.
/// Uses only official Shell/User32 metadata (`SHQueryUserNotificationState`, `GetForegroundWindow`,
/// `GetWindowRect`, `GetWindowLongW`) — never calls `OpenProcess` or touches game memory.
fn detect_fullscreen_foreground(target_mon: Option<RECT>) -> bool {
    unsafe {
        let mut quns_d3d = false;
        let mut quns_busy = false;
        if let Ok(state) = SHQueryUserNotificationState() {
            quns_d3d = state == QUNS_RUNNING_D3D_FULL_SCREEN;
            quns_busy = state == QUNS_BUSY;
        }
        if quns_d3d && target_mon.is_none() {
            return true;
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return quns_d3d && target_mon.is_none();
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return false;
        }

        let mut buf = [0u16; 128];
        let len = GetClassNameW(fg, &mut buf);
        if len > 0 {
            let cls = String::from_utf16_lossy(&buf[..len as usize]);
            if is_shell_or_desktop_class(&cls) {
                return false;
            }
        }

        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            fg,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32) as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return false;
        }

        let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(fg_mon, &mut mi).as_bool() {
            return quns_d3d && target_mon.is_none();
        }
        let mon_rc = mi.rcMonitor;

        if let Some(req_rc) = target_mon {
            if mon_rc.left != req_rc.left
                || mon_rc.top != req_rc.top
                || mon_rc.right != req_rc.right
                || mon_rc.bottom != req_rc.bottom
            {
                return false;
            }
        }

        let mut rc = RECT::default();
        if GetWindowRect(fg, &mut rc).is_err() {
            return quns_d3d;
        }

        let covers_monitor = rc.left <= mon_rc.left + 2
            && rc.top <= mon_rc.top + 2
            && rc.right >= mon_rc.right - 2
            && rc.bottom >= mon_rc.bottom - 2;
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
        let is_zoomed = IsZoomed(fg).as_bool();

        classify_fullscreen_window(quns_d3d, quns_busy, covers_monitor, has_caption, is_zoomed)
    }
}

/// Returns `true` when an exclusive Direct3D/Vulkan game or borderless fullscreen app is focused.
pub fn is_fullscreen_game_or_app_active() -> bool {
    detect_fullscreen_foreground(None)
}

/// Returns `true` when a fullscreen game or borderless fullscreen app is focused on `target_mon_rect`.
pub fn is_fullscreen_game_on_monitor(target_mon_rect: RECT) -> bool {
    detect_fullscreen_foreground(Some(target_mon_rect))
}

static OS_SESSION_ENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Marks that the Windows user session is shutting down or logging off so
/// `TaskbarHider::drop` does not issue synchronous `SPI_SETWORKAREA` /
/// `HWND_BROADCAST` / `ShowWindow` calls against a shutting-down `explorer.exe`.
pub fn mark_os_session_ending() {
    OS_SESSION_ENDING.store(true, std::sync::atomic::Ordering::Release);
}

impl Drop for TaskbarHider {
    fn drop(&mut self) {
        if !OS_SESSION_ENDING.load(std::sync::atomic::Ordering::Acquire)
            && (self.is_hidden
                || (self.main_taskbar_exists() && !Self::is_main_taskbar_visible()))
        {
            Self::emergency_restore_windows_taskbar();
        }
        self.is_hidden = false;
        self.peek_visible = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_work_area_reserves_edges_across_monitors() {
        let m1 = RECT { left: 0, top: 0, right: 1920, bottom: 1200 };
        let m2 = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let r1 = TaskbarHider::apply_edge_reserve(m1, TaskbarEdge::Bottom, 76);
        let r2 = TaskbarHider::apply_edge_reserve(m2, TaskbarEdge::Bottom, 52);
        assert_eq!(r1.bottom, 1124);
        assert_eq!(r2.bottom, 1028);
        assert_eq!(
            TaskbarHider::apply_edge_reserve(m2, TaskbarEdge::Left, 64),
            RECT { left: -1856, top: 0, right: 0, bottom: 1080 }
        );
    }

    #[test]
    fn classify_fullscreen_distinguishes_games_from_maximized_apps() {
        // Exclusive Direct3D / Vulkan fullscreen game
        assert!(classify_fullscreen_window(true, false, false, true, false));
        // Borderless fullscreen popup game covering monitor (no caption, not zoomed)
        assert!(classify_fullscreen_window(false, false, true, false, false));
        // F11 fullscreen browser / video player (Windows reports QUNS_BUSY + covers monitor)
        assert!(classify_fullscreen_window(false, true, true, true, true));
        // Normal maximized browser/IDE even when work area == full monitor
        assert!(!classify_fullscreen_window(false, false, true, true, true));
        // Windowed game (does not cover monitor)
        assert!(!classify_fullscreen_window(false, false, false, false, false));
    }

    #[test]
    fn high_stability_taskbar_hider_secondary_and_show_event_isolation() {
        let mut h = TaskbarHider::new();
        // Null HWND never matches or panics
        assert!(!h.is_managed_taskbar_hwnd(HWND::default()));
        assert!(!h.handle_show_event(HWND::default()));

        // Never hides while not hidden or while intentional peek is visible
        h.is_hidden = false;
        h.peek_visible = false;
        assert!(!h.handle_show_event(HWND::default()));
        h.is_hidden = true;
        h.peek_visible = true;
        assert!(!h.handle_show_event(HWND::default()));
        // Clear hidden flag before Drop so test never touches live desktop taskbar
        h.is_hidden = false;
        h.peek_visible = false;

        // Stress-test apply_edge_reserve across all 4 edges + extreme thicknesses (never inverts)
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        for edge in [TaskbarEdge::Bottom, TaskbarEdge::Top, TaskbarEdge::Left, TaskbarEdge::Right] {
            for thick in [-100, 0, 1, 48, 96, 500, 5000] {
                let r = TaskbarHider::apply_edge_reserve(mon, edge, thick);
                assert!(r.right - r.left >= 320, "width collapsed for {:?} thick={}", edge, thick);
                assert!(r.bottom - r.top >= 240, "height collapsed for {:?} thick={}", edge, thick);
                assert!(r.left >= mon.left && r.right <= mon.right);
                assert!(r.top >= mon.top && r.bottom <= mon.bottom);
            }
        }
    }

    #[test]
    fn issue21_strict_desktop_cover_allows_75_to_90_pct_windows_and_blocks_zoomed_or_full() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        // ~75% window (1660x935 = 74.8%) and ~85% window (1770x995 = 84.9%) and ~90% window (1824x1026 = 90.3%)
        let w75 = RECT { left: 130, top: 70, right: 1790, bottom: 1005 };
        let w85 = RECT { left: 75, top: 40, right: 1845, bottom: 1035 };
        let w90 = RECT { left: 48, top: 27, right: 1872, bottom: 1053 };
        let w96 = RECT { left: 20, top: 10, right: 1900, bottom: 1070 }; // 1880*1060 / (1920*1080) = 96.1%

        // Strict desktop cover (Widgets & Live Wallpapers): NEVER freezes on 75% / 85% / 90% floating windows!
        assert!(!window_covers_monitor_area(w75, mon, false, true));
        assert!(!window_covers_monitor_area(w85, mon, false, true));
        assert!(!window_covers_monitor_area(w90, mon, false, true));
        // True maximized (IsZoomed) or >= 95% borderless fullscreen DOES cover that monitor
        assert!(window_covers_monitor_area(w75, mon, true, true));
        assert!(window_covers_monitor_area(w96, mon, false, true));
        assert!(window_covers_monitor_area(mon, mon, false, true));

        // Taskbar auto-hide (strict=false) preserves >= 80% threshold while still ignoring 75%
        assert!(!window_covers_monitor_area(w75, mon, false, false));
        assert!(window_covers_monitor_area(w85, mon, false, false));
    }
}
