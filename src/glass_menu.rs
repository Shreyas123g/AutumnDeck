//! Modern Direct2D Frosted Liquid Glass Context Menu for AutumnDeck Dock & Top Bar.
//!
//! Replaces plain white Win32 `TrackPopupMenu` sheets with a theme-matched, DPI-aware,
//! rounded-corner glass menu featuring crisp vector glyphs, accent hover pills, red destructive
//! highlights, cascading submenus, keyboard navigation, and zero retained GPU/GDI memory when closed.

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Once;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1LinearGradientBrush,
    ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_LBUTTON, VK_LEFT, VK_MBUTTON, VK_RBUTTON, VK_RETURN,
    VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetForegroundWindow, GetMenuItemCount, GetMenuItemInfoW,
    GetWindowThreadProcessId, IsHungAppWindow, LoadCursorW, MsgWaitForMultipleObjects, PeekMessageW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowPos, TranslateMessage,
    UpdateLayeredWindow, HMENU, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MENUITEMINFOW, MFS_CHECKED,
    MFS_DISABLED, MFS_GRAYED, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING,
    MIIM_SUBMENU, MSG, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_SHOWWINDOW, ULW_ALPHA,
    WM_ACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows_numerics::Vector2;

use crate::config::{to_wide, MacDockEdge};
use crate::liquid_backdrop::{
    pack_abgr, AcrylicPillRect, BackdropBlurStyle, LiquidBackdropContext, LiquidBackdropWindow,
};

const GLASS_MENU_CLASS: PCWSTR = w!("AutumnGlassMenuWnd");
static REGISTER_CLASS_ONCE: Once = Once::new();

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuGlyph {
    None,
    Check,
    Focus,
    Maximize,
    Restore,
    Minimize,
    Close,
    EndTask,
    NewWindow,
    Shield,
    Folder,
    Pin,
    Unpin,
    Image,
    Reset,
    StartGrid,
    Properties,
    MoreDots,
    TopBar,
    IconSize,
    Sliders,
    TaskMgr,
    Palette,
    Monitor,
    Terminal,
    Settings,
    Lock,
    Volume,
    VolumeMute,
    Network,
    Battery,
    Clock,
    Trash,
    Search,
    Desktop,
    Sync,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GlassMenuOutcome {
    Selected(usize),
    SwitchBarSlot(usize),
    Cancelled,
}

#[derive(Clone, Debug)]
pub enum GlassMenuItem {
    Header(String),
    Separator,
    Action {
        id: usize,
        label: String,
        glyph: MenuGlyph,
        checked: bool,
        enabled: bool,
        destructive: bool,
    },
    Submenu {
        label: String,
        glyph: MenuGlyph,
        children: Vec<GlassMenuItem>,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct GlassMenuTheme {
    pub is_light: bool,
    pub accent_rgb: (u8, u8, u8),
    /// Optional dock-matched background RGB (e.g. dark green dock -> dark green menu,
    /// transparent dock -> crisp white background with black ink).
    pub bg_rgb: Option<(u8, u8, u8)>,
    /// Optional dock-matched rim/border RGB.
    pub rim_rgb: Option<(u8, u8, u8)>,
    /// Optional explicit font/glyph RGB matching dock label font color (Issue #5).
    pub font_rgb: Option<(u8, u8, u8)>,
    /// Item font size in DIPs matching the active dock label/tooltip size (Issue #5).
    pub font_size_px: f32,
}

impl Default for GlassMenuTheme {
    fn default() -> Self {
        Self {
            is_light: false,
            accent_rgb: (116, 178, 255),
            bg_rgb: None,
            rim_rgb: None,
            font_rgb: None,
            font_size_px: 12.5,
        }
    }
}

/// Automatically infers a crisp vector glyph and destructive styling flag from an item label.
pub fn infer_glyph_and_destructive(label: &str) -> (MenuGlyph, bool) {
    let low = label.trim().to_ascii_lowercase();
    if low == "end task" || low.starts_with("end task ") {
        return (MenuGlyph::EndTask, true);
    }
    if low.starts_with("close ") || low == "close" || low == "exit" || low == "quit" {
        return (MenuGlyph::Close, true);
    }
    if low.contains("empty recycle bin") {
        return (MenuGlyph::Trash, true);
    }
    if low.contains("recycle bin") || low.contains("trash") {
        return (MenuGlyph::Trash, false);
    }
    if low.starts_with("focus ") {
        return (MenuGlyph::Focus, false);
    }
    if low.contains("maximize") {
        return (MenuGlyph::Maximize, false);
    }
    if low.contains("restore") {
        return (MenuGlyph::Restore, false);
    }
    if low.contains("minimize") {
        return (MenuGlyph::Minimize, false);
    }
    if low.contains("administrator") || low.contains("(admin)") {
        return (MenuGlyph::Shield, false);
    }
    if low.contains("file location") || low.contains("file explorer") || low.contains("explorer") {
        return (MenuGlyph::Folder, false);
    }
    if low.starts_with("open new") || low.starts_with("open ") {
        return (MenuGlyph::NewWindow, false);
    }
    if low.contains("unpin from start") || low.contains("pin to start") {
        return (MenuGlyph::StartGrid, false);
    }
    if low.contains("unpin") {
        return (MenuGlyph::Unpin, false);
    }
    if low.contains("pin to") {
        return (MenuGlyph::Pin, false);
    }
    if low.contains("change icon") {
        return (MenuGlyph::Image, false);
    }
    if low.contains("reset") {
        return (MenuGlyph::Reset, false);
    }
    if low == "properties" {
        return (MenuGlyph::Properties, false);
    }
    if low.contains("more windows") {
        return (MenuGlyph::MoreDots, false);
    }
    if low.contains("top bar") || low.contains("menu bar") {
        return (MenuGlyph::TopBar, false);
    }
    if low.contains("icon size") {
        return (MenuGlyph::IconSize, false);
    }
    if low.contains("customize dock") || low.contains("theme") {
        return (MenuGlyph::Palette, false);
    }
    if low.contains("customize") || low.contains("auto-hide") || low.contains("position") {
        return (MenuGlyph::Sliders, false);
    }
    if low.contains("task manager") {
        return (MenuGlyph::TaskMgr, false);
    }
    if low.contains("standard taskbar") || low.contains("installed apps") || low.contains("system") {
        return (MenuGlyph::Monitor, false);
    }
    if low.contains("terminal") || low.contains("run...") {
        return (MenuGlyph::Terminal, false);
    }
    if low.contains("settings") || low.contains("device manager") || low.contains("management") || low.contains("event viewer") {
        return (MenuGlyph::Settings, false);
    }
    if low.contains("lock") {
        return (MenuGlyph::Lock, false);
    }
    if low.contains("unmute") || low.contains("mute") {
        return (MenuGlyph::VolumeMute, false);
    }
    if low.contains("volume") || low.contains("sound") {
        return (MenuGlyph::Volume, false);
    }
    if low.contains("network") {
        return (MenuGlyph::Network, false);
    }
    if low.contains("power") || low.contains("battery") {
        return (MenuGlyph::Battery, false);
    }
    if low.contains("date and time") || low.contains("clock") {
        return (MenuGlyph::Clock, false);
    }
    if low.contains("search") {
        return (MenuGlyph::Search, false);
    }
    if low.contains("desktop") {
        return (MenuGlyph::Desktop, false);
    }
    if low.contains("sync") || low.contains("retry") {
        return (MenuGlyph::Sync, false);
    }
    (MenuGlyph::None, false)
}

/// Converts any Win32 `HMENU` (including nested `MF_POPUP` submenus, checkmarks, grayed items,
/// and separators) into a styled `Vec<GlassMenuItem>`.
pub unsafe fn items_from_hmenu(hmenu: HMENU) -> Vec<GlassMenuItem> {
    let count = GetMenuItemCount(Some(hmenu)).max(0) as u32;
    let mut out = Vec::with_capacity(count as usize);
    for pos in 0..count {
        let mut tbuf = [0u16; 256];
        let mut mii = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING,
            dwTypeData: windows::core::PWSTR(tbuf.as_mut_ptr()),
            cch: tbuf.len() as u32,
            ..Default::default()
        };
        if GetMenuItemInfoW(hmenu, pos, true, &mut mii).is_err() {
            continue;
        }
        if (mii.fType.0 & MFT_SEPARATOR.0) != 0 {
            if !matches!(out.last(), None | Some(GlassMenuItem::Separator)) {
                out.push(GlassMenuItem::Separator);
            }
            continue;
        }
        let end = tbuf.iter().position(|&c| c == 0).unwrap_or(0);
        let label = String::from_utf16_lossy(&tbuf[..end]).trim().to_string();
        if label.is_empty() {
            continue;
        }
        let checked = (mii.fState.0 & MFS_CHECKED.0) != 0;
        let disabled = (mii.fState.0 & (MFS_GRAYED.0 | MFS_DISABLED.0)) != 0;
        let (glyph, destructive) = infer_glyph_and_destructive(&label);
        if !mii.hSubMenu.0.is_null() {
            let children = items_from_hmenu(mii.hSubMenu);
            out.push(GlassMenuItem::Submenu {
                label,
                glyph,
                children,
            });
        } else if disabled && mii.wID == 0 {
            out.push(GlassMenuItem::Header(label));
        } else {
            out.push(GlassMenuItem::Action {
                id: mii.wID as usize,
                label,
                glyph: if checked { MenuGlyph::Check } else { glyph },
                checked,
                enabled: !disabled,
                destructive: destructive && !disabled,
            });
        }
    }
    while matches!(out.last(), Some(GlassMenuItem::Separator)) {
        out.pop();
    }
    out
}

struct MenuDib {
    mem_dc: HDC,
    hbmp: HBITMAP,
    old: HGDIOBJ,
}

impl MenuDib {
    fn create(w: i32, h: i32) -> Option<Self> {
        let cw = w.max(2);
        let ch = h.max(2);
        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.0.is_null() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: cw,
                    biHeight: -ch,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(mem_dc);
                return None;
            };
            let old = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
            Some(Self { mem_dc, hbmp, old })
        }
    }
}

impl Drop for MenuDib {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() {
                if !self.old.0.is_null() {
                    let _ = SelectObject(self.mem_dc, self.old);
                }
                let _ = DeleteDC(self.mem_dc);
            }
            if !self.hbmp.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
            }
        }
    }
}

#[derive(Clone, Copy)]
struct RowMetrics {
    y_top: f32,
    y_bot: f32,
}

struct PanelLayout {
    pad: f32,
    card_w: f32,
    card_h: f32,
    win_w: i32,
    win_h: i32,
    rows: Vec<RowMetrics>,
}

fn measure_panel(items: &[GlassMenuItem], u: f32, font_size_px: f32) -> PanelLayout {
    let fs = if font_size_px.is_finite() && font_size_px >= 9.0 {
        font_size_px.clamp(10.0, 20.0)
    } else {
        12.5
    };
    let fscale = (fs / 12.5).clamp(0.84, 1.55);
    let compact = items.len() > 20;
    let pad = (12.0 * u).round();
    let pad_y = (if compact { 5.0 } else { 7.0 } * u).round();
    let base_row = if compact { 25.5 } else { 31.0 };
    let row_h = ((base_row * fscale).clamp(22.0, 44.0) * u).round();
    let hdr_h = ((25.0 * fscale).clamp(21.0, 36.0) * u).round();
    let sep_h = (if compact { 8.0 } else { 11.0 } * u).round();

    let mut max_chars = 16usize;
    let mut has_sub = false;
    let mut has_shortcut = false;
    for it in items {
        match it {
            GlassMenuItem::Header(t) => {
                let tr_t = crate::i18n::tr(t);
                max_chars = max_chars.max(tr_t.chars().count());
            }
            GlassMenuItem::Action { label, .. } => {
                if let Some((main, sc)) = label.split_once('\t') {
                    has_shortcut = true;
                    let tr_m = crate::i18n::tr(main);
                    max_chars = max_chars.max(tr_m.chars().count() + sc.chars().count() + 4);
                } else {
                    let tr_l = crate::i18n::tr(label);
                    max_chars = max_chars.max(tr_l.chars().count());
                }
            }
            GlassMenuItem::Submenu { label, .. } => {
                let tr_l = crate::i18n::tr(label);
                max_chars = max_chars.max(tr_l.chars().count() + 2);
                has_sub = true;
            }
            GlassMenuItem::Separator => {}
        }
    }
    let est_text_w = (max_chars as f32) * (6.75 * fscale * u);
    let extra_w = (68.0 + if has_sub { 18.0 } else { 0.0 } + if has_shortcut { 12.0 } else { 0.0 }) * u;
    let max_cap = if has_shortcut { 410.0 } else { 336.0 };
    let card_w = (est_text_w + extra_w)
        .clamp(206.0 * u, (max_cap * fscale.max(1.0)).min(520.0) * u)
        .round();

    let mut cur_y = pad + pad_y;
    let mut rows = Vec::with_capacity(items.len());
    for it in items {
        let h = match it {
            GlassMenuItem::Header(_) => hdr_h,
            GlassMenuItem::Separator => sep_h,
            GlassMenuItem::Action { .. } | GlassMenuItem::Submenu { .. } => row_h,
        };
        rows.push(RowMetrics {
            y_top: cur_y,
            y_bot: cur_y + h,
        });
        cur_y += h;
    }
    let card_h = (cur_y - pad + pad_y).round();
    PanelLayout {
        pad,
        card_w,
        card_h,
        win_w: (card_w + pad * 2.0).round() as i32,
        win_h: (card_h + pad * 2.0).round() as i32,
        rows,
    }
}

/// Computes clamped screen-space origin `(win_x, win_y)` for a glass menu window anchored at `pt`.
pub fn compute_glass_menu_origin(
    pt: POINT,
    edge: MacDockEdge,
    mon: RECT,
    card_w: i32,
    card_h: i32,
    pad: i32,
) -> (i32, i32) {
    let margin = 6;
    let mut card_x = match edge {
        MacDockEdge::Right => pt.x - card_w,
        MacDockEdge::Left => pt.x,
        MacDockEdge::Bottom | MacDockEdge::Top => {
            if pt.x + card_w > mon.right - margin {
                pt.x - card_w
            } else {
                pt.x
            }
        }
    };
    let mut card_y = match edge {
        MacDockEdge::Bottom => {
            if pt.y - card_h >= mon.top + margin {
                pt.y - card_h
            } else {
                pt.y
            }
        }
        MacDockEdge::Top => {
            if pt.y + card_h <= mon.bottom - margin {
                pt.y
            } else {
                pt.y - card_h
            }
        }
        MacDockEdge::Left | MacDockEdge::Right => pt.y - card_h / 2,
    };

    let min_x = mon.left + margin;
    let max_x = (mon.right - margin - card_w).max(min_x);
    let min_y = mon.top + margin;
    let max_y = (mon.bottom - margin - card_h).max(min_y);
    card_x = card_x.clamp(min_x, max_x);
    card_y = card_y.clamp(min_y, max_y);
    (card_x - pad, card_y - pad)
}

fn compute_submenu_origin(
    parent_win: RECT,
    parent_layout: &PanelLayout,
    row_idx: usize,
    sub_layout: &PanelLayout,
    mon: RECT,
) -> (i32, i32) {
    let p_pad = parent_layout.pad.round() as i32;
    let s_pad = sub_layout.pad.round() as i32;
    let p_card_left = parent_win.left + p_pad;
    let p_card_right = parent_win.right - p_pad;
    let row_top = parent_win.top + parent_layout.rows[row_idx].y_top.round() as i32;
    let s_w = sub_layout.card_w.round() as i32;
    let s_h = sub_layout.card_h.round() as i32;
    let margin = 6;
    let overlap = 4;

    let mut card_x = if p_card_right - overlap + s_w <= mon.right - margin {
        p_card_right - overlap
    } else {
        p_card_left + overlap - s_w
    };
    let min_x = mon.left + margin;
    let max_x = (mon.right - margin - s_w).max(min_x);
    card_x = card_x.clamp(min_x, max_x);

    let min_y = mon.top + margin;
    let max_y = (mon.bottom - margin - s_h).max(min_y);
    let card_y = (row_top - 6).clamp(min_y, max_y);
    (card_x - s_pad, card_y - s_pad)
}

#[inline]
fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

#[inline]
fn is_selectable(item: &GlassMenuItem) -> bool {
    match item {
        GlassMenuItem::Action { enabled, .. } => *enabled,
        GlassMenuItem::Submenu { children, .. } => !children.is_empty(),
        GlassMenuItem::Header(_) | GlassMenuItem::Separator => false,
    }
}

unsafe fn draw_glyph(
    rt: &ID2D1RenderTarget,
    br: &ID2D1SolidColorBrush,
    glyph: MenuGlyph,
    cx: f32,
    cy: f32,
    sz: f32,
    sw: f32,
) {
    let r = sz * 0.44;
    match glyph {
        MenuGlyph::None => {}
        MenuGlyph::Check => {
            let p0 = Vector2 { X: cx - r * 0.72, Y: cy + r * 0.04 };
            let p1 = Vector2 { X: cx - r * 0.16, Y: cy + r * 0.62 };
            let p2 = Vector2 { X: cx + r * 0.82, Y: cy - r * 0.56 };
            rt.DrawLine(p0, p1, br, sw * 1.25, None);
            rt.DrawLine(p1, p2, br, sw * 1.25, None);
        }
        MenuGlyph::Focus => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.85,
                    top: cy - r * 0.72,
                    right: cx + r * 0.85,
                    bottom: cy + r * 0.72,
                },
                radiusX: r * 0.25,
                radiusY: r * 0.25,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.DrawLine(
                Vector2 { X: cx - r * 0.85, Y: cy - r * 0.26 },
                Vector2 { X: cx + r * 0.85, Y: cy - r * 0.26 },
                br,
                sw * 0.9,
                None,
            );
        }
        MenuGlyph::Maximize => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.72,
                    top: cy - r * 0.72,
                    right: cx + r * 0.72,
                    bottom: cy + r * 0.72,
                },
                radiusX: r * 0.2,
                radiusY: r * 0.2,
            };
            rt.DrawRoundedRectangle(&rr, br, sw * 1.05, None);
        }
        MenuGlyph::Restore => {
            let front = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.75,
                    top: cy - r * 0.35,
                    right: cx + r * 0.35,
                    bottom: cy + r * 0.75,
                },
                radiusX: r * 0.18,
                radiusY: r * 0.18,
            };
            rt.DrawRoundedRectangle(&front, br, sw, None);
            rt.DrawLine(
                Vector2 { X: cx - r * 0.30, Y: cy - r * 0.75 },
                Vector2 { X: cx + r * 0.75, Y: cy - r * 0.75 },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.75, Y: cy - r * 0.75 },
                Vector2 { X: cx + r * 0.75, Y: cy + r * 0.30 },
                br,
                sw,
                None,
            );
        }
        MenuGlyph::Minimize => {
            rt.DrawLine(
                Vector2 { X: cx - r * 0.72, Y: cy + r * 0.32 },
                Vector2 { X: cx + r * 0.72, Y: cy + r * 0.32 },
                br,
                sw * 1.2,
                None,
            );
        }
        MenuGlyph::Close => {
            let d = r * 0.66;
            rt.DrawLine(
                Vector2 { X: cx - d, Y: cy - d },
                Vector2 { X: cx + d, Y: cy + d },
                br,
                sw * 1.15,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + d, Y: cy - d },
                Vector2 { X: cx - d, Y: cy + d },
                br,
                sw * 1.15,
                None,
            );
        }
        MenuGlyph::EndTask => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.86,
                    radiusY: r * 0.86,
                },
                br,
                sw * 1.05,
                None,
            );
            let d = r * 0.36;
            rt.DrawLine(
                Vector2 { X: cx - d, Y: cy - d },
                Vector2 { X: cx + d, Y: cy + d },
                br,
                sw * 1.15,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + d, Y: cy - d },
                Vector2 { X: cx - d, Y: cy + d },
                br,
                sw * 1.15,
                None,
            );
        }
        MenuGlyph::NewWindow => {
            let d = r * 0.72;
            rt.DrawLine(
                Vector2 { X: cx - d, Y: cy },
                Vector2 { X: cx + d, Y: cy },
                br,
                sw * 1.15,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx, Y: cy - d },
                Vector2 { X: cx, Y: cy + d },
                br,
                sw * 1.15,
                None,
            );
        }
        MenuGlyph::Shield => {
            let top = Vector2 { X: cx, Y: cy - r * 0.85 };
            let lt = Vector2 { X: cx - r * 0.72, Y: cy - r * 0.45 };
            let rt_p = Vector2 { X: cx + r * 0.72, Y: cy - r * 0.45 };
            let lb = Vector2 { X: cx - r * 0.56, Y: cy + r * 0.30 };
            let rb = Vector2 { X: cx + r * 0.56, Y: cy + r * 0.30 };
            let bot = Vector2 { X: cx, Y: cy + r * 0.88 };
            rt.DrawLine(top, lt, br, sw, None);
            rt.DrawLine(top, rt_p, br, sw, None);
            rt.DrawLine(lt, lb, br, sw, None);
            rt.DrawLine(rt_p, rb, br, sw, None);
            rt.DrawLine(lb, bot, br, sw, None);
            rt.DrawLine(rb, bot, br, sw, None);
        }
        MenuGlyph::Folder => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.85,
                    top: cy - r * 0.42,
                    right: cx + r * 0.85,
                    bottom: cy + r * 0.72,
                },
                radiusX: r * 0.2,
                radiusY: r * 0.2,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.DrawLine(
                Vector2 { X: cx - r * 0.82, Y: cy - r * 0.66 },
                Vector2 { X: cx - r * 0.12, Y: cy - r * 0.66 },
                br,
                sw * 1.1,
                None,
            );
        }
        MenuGlyph::Pin | MenuGlyph::Unpin => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.46,
                    top: cy - r * 0.78,
                    right: cx + r * 0.46,
                    bottom: cy + r * 0.08,
                },
                radiusX: r * 0.2,
                radiusY: r * 0.2,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.DrawLine(
                Vector2 { X: cx - r * 0.68, Y: cy + r * 0.10 },
                Vector2 { X: cx + r * 0.68, Y: cy + r * 0.10 },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx, Y: cy + r * 0.10 },
                Vector2 { X: cx, Y: cy + r * 0.86 },
                br,
                sw * 1.1,
                None,
            );
            if glyph == MenuGlyph::Unpin {
                rt.DrawLine(
                    Vector2 { X: cx - r * 0.78, Y: cy - r * 0.72 },
                    Vector2 { X: cx + r * 0.78, Y: cy + r * 0.72 },
                    br,
                    sw * 1.1,
                    None,
                );
            }
        }
        MenuGlyph::Image => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.84,
                    top: cy - r * 0.72,
                    right: cx + r * 0.84,
                    bottom: cy + r * 0.72,
                },
                radiusX: r * 0.22,
                radiusY: r * 0.22,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx - r * 0.34, Y: cy - r * 0.24 },
                    radiusX: r * 0.16,
                    radiusY: r * 0.16,
                },
                br,
            );
            rt.DrawLine(
                Vector2 { X: cx - r * 0.64, Y: cy + r * 0.56 },
                Vector2 { X: cx + r * 0.08, Y: cy - r * 0.08 },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.08, Y: cy - r * 0.08 },
                Vector2 { X: cx + r * 0.66, Y: cy + r * 0.56 },
                br,
                sw,
                None,
            );
        }
        MenuGlyph::Reset | MenuGlyph::Sync => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.66,
                    radiusY: r * 0.66,
                },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.35, Y: cy - r * 0.66 },
                Vector2 { X: cx + r * 0.78, Y: cy - r * 0.42 },
                br,
                sw * 1.1,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.78, Y: cy - r * 0.42 },
                Vector2 { X: cx + r * 0.42, Y: cy - r * 0.14 },
                br,
                sw * 1.1,
                None,
            );
        }
        MenuGlyph::StartGrid => {
            let g = r * 0.14;
            let s = r * 0.62;
            for (dx, dy) in [(-s - g, -s - g), (g, -s - g), (-s - g, g), (g, g)] {
                let rc = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx + dx,
                        top: cy + dy,
                        right: cx + dx + s,
                        bottom: cy + dy + s,
                    },
                    radiusX: r * 0.12,
                    radiusY: r * 0.12,
                };
                rt.DrawRoundedRectangle(&rc, br, sw * 0.9, None);
            }
        }
        MenuGlyph::Properties => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.78,
                    radiusY: r * 0.78,
                },
                br,
                sw,
                None,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy - r * 0.32 },
                    radiusX: r * 0.11,
                    radiusY: r * 0.11,
                },
                br,
            );
            rt.DrawLine(
                Vector2 { X: cx, Y: cy - r * 0.04 },
                Vector2 { X: cx, Y: cy + r * 0.44 },
                br,
                sw * 1.15,
                None,
            );
        }
        MenuGlyph::MoreDots => {
            for dx in [-r * 0.56, 0.0, r * 0.56] {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx + dx, Y: cy },
                        radiusX: r * 0.15,
                        radiusY: r * 0.15,
                    },
                    br,
                );
            }
        }
        MenuGlyph::TopBar | MenuGlyph::Monitor | MenuGlyph::Desktop => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.86,
                    top: cy - r * 0.68,
                    right: cx + r * 0.86,
                    bottom: cy + r * 0.68,
                },
                radiusX: r * 0.22,
                radiusY: r * 0.22,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            let bar_y = if glyph == MenuGlyph::TopBar {
                cy - r * 0.30
            } else {
                cy + r * 0.34
            };
            rt.DrawLine(
                Vector2 { X: cx - r * 0.84, Y: bar_y },
                Vector2 { X: cx + r * 0.84, Y: bar_y },
                br,
                sw,
                None,
            );
        }
        MenuGlyph::IconSize => {
            let big = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.82,
                    top: cy - r * 0.82,
                    right: cx + r * 0.82,
                    bottom: cy + r * 0.82,
                },
                radiusX: r * 0.26,
                radiusY: r * 0.26,
            };
            rt.DrawRoundedRectangle(&big, br, sw * 0.85, None);
            let inner = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.36,
                    top: cy - r * 0.36,
                    right: cx + r * 0.36,
                    bottom: cy + r * 0.36,
                },
                radiusX: r * 0.14,
                radiusY: r * 0.14,
            };
            rt.FillRoundedRectangle(&inner, br);
        }
        MenuGlyph::Sliders => {
            for (dy, kx) in [(-r * 0.48, -r * 0.24), (0.0, r * 0.32), (r * 0.48, -r * 0.08)] {
                rt.DrawLine(
                    Vector2 { X: cx - r * 0.80, Y: cy + dy },
                    Vector2 { X: cx + r * 0.80, Y: cy + dy },
                    br,
                    sw * 0.9,
                    None,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx + kx, Y: cy + dy },
                        radiusX: r * 0.18,
                        radiusY: r * 0.18,
                    },
                    br,
                );
            }
        }
        MenuGlyph::TaskMgr => {
            let pts = [
                Vector2 { X: cx - r * 0.84, Y: cy + r * 0.18 },
                Vector2 { X: cx - r * 0.36, Y: cy + r * 0.18 },
                Vector2 { X: cx - r * 0.10, Y: cy - r * 0.62 },
                Vector2 { X: cx + r * 0.20, Y: cy + r * 0.56 },
                Vector2 { X: cx + r * 0.44, Y: cy + r * 0.06 },
                Vector2 { X: cx + r * 0.84, Y: cy + r * 0.06 },
            ];
            for w in pts.windows(2) {
                rt.DrawLine(w[0], w[1], br, sw * 1.1, None);
            }
        }
        MenuGlyph::Palette => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.78,
                    radiusY: r * 0.74,
                },
                br,
                sw,
                None,
            );
            for (dx, dy) in [(-r * 0.28, -r * 0.22), (r * 0.22, -r * 0.28), (-r * 0.24, r * 0.26)] {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx + dx, Y: cy + dy },
                        radiusX: r * 0.13,
                        radiusY: r * 0.13,
                    },
                    br,
                );
            }
        }
        MenuGlyph::Terminal => {
            rt.DrawLine(
                Vector2 { X: cx - r * 0.72, Y: cy - r * 0.46 },
                Vector2 { X: cx - r * 0.14, Y: cy },
                br,
                sw * 1.15,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx - r * 0.72, Y: cy + r * 0.46 },
                Vector2 { X: cx - r * 0.14, Y: cy },
                br,
                sw * 1.15,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.04, Y: cy + r * 0.46 },
                Vector2 { X: cx + r * 0.76, Y: cy + r * 0.46 },
                br,
                sw * 1.15,
                None,
            );
        }
        MenuGlyph::Settings => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.68,
                    radiusY: r * 0.68,
                },
                br,
                sw,
                None,
            );
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.26,
                    radiusY: r * 0.26,
                },
                br,
                sw,
                None,
            );
        }
        MenuGlyph::Lock => {
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.64,
                    top: cy - r * 0.08,
                    right: cx + r * 0.64,
                    bottom: cy + r * 0.78,
                },
                radiusX: r * 0.2,
                radiusY: r * 0.2,
            };
            rt.DrawRoundedRectangle(&body, br, sw, None);
            let shackle = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.36,
                    top: cy - r * 0.78,
                    right: cx + r * 0.36,
                    bottom: cy - r * 0.04,
                },
                radiusX: r * 0.34,
                radiusY: r * 0.34,
            };
            rt.DrawRoundedRectangle(&shackle, br, sw, None);
        }
        MenuGlyph::Volume | MenuGlyph::VolumeMute => {
            let box_r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.78,
                    top: cy - r * 0.30,
                    right: cx - r * 0.24,
                    bottom: cy + r * 0.30,
                },
                radiusX: r * 0.1,
                radiusY: r * 0.1,
            };
            rt.FillRoundedRectangle(&box_r, br);
            rt.DrawLine(
                Vector2 { X: cx - r * 0.24, Y: cy - r * 0.30 },
                Vector2 { X: cx + r * 0.18, Y: cy - r * 0.68 },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx - r * 0.24, Y: cy + r * 0.30 },
                Vector2 { X: cx + r * 0.18, Y: cy + r * 0.68 },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.18, Y: cy - r * 0.68 },
                Vector2 { X: cx + r * 0.18, Y: cy + r * 0.68 },
                br,
                sw,
                None,
            );
            if glyph == MenuGlyph::VolumeMute {
                rt.DrawLine(
                    Vector2 { X: cx + r * 0.38, Y: cy - r * 0.30 },
                    Vector2 { X: cx + r * 0.84, Y: cy + r * 0.30 },
                    br,
                    sw * 1.1,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: cx + r * 0.84, Y: cy - r * 0.30 },
                    Vector2 { X: cx + r * 0.38, Y: cy + r * 0.30 },
                    br,
                    sw * 1.1,
                    None,
                );
            } else {
                rt.DrawLine(
                    Vector2 { X: cx + r * 0.50, Y: cy - r * 0.34 },
                    Vector2 { X: cx + r * 0.50, Y: cy + r * 0.34 },
                    br,
                    sw,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: cx + r * 0.78, Y: cy - r * 0.54 },
                    Vector2 { X: cx + r * 0.78, Y: cy + r * 0.54 },
                    br,
                    sw,
                    None,
                );
            }
        }
        MenuGlyph::Network => {
            for (i, w_k) in [0.84f32, 0.54, 0.24].iter().enumerate() {
                let y = cy - r * 0.44 + (i as f32) * (r * 0.42);
                rt.DrawLine(
                    Vector2 { X: cx - r * w_k, Y: y },
                    Vector2 { X: cx + r * w_k, Y: y },
                    br,
                    sw * 1.1,
                    None,
                );
            }
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy + r * 0.68 },
                    radiusX: r * 0.13,
                    radiusY: r * 0.13,
                },
                br,
            );
        }
        MenuGlyph::Battery => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.84,
                    top: cy - r * 0.46,
                    right: cx + r * 0.66,
                    bottom: cy + r * 0.46,
                },
                radiusX: r * 0.2,
                radiusY: r * 0.2,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.DrawLine(
                Vector2 { X: cx + r * 0.84, Y: cy - r * 0.20 },
                Vector2 { X: cx + r * 0.84, Y: cy + r * 0.20 },
                br,
                sw * 1.4,
                None,
            );
        }
        MenuGlyph::Clock => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r * 0.78,
                    radiusY: r * 0.78,
                },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx, Y: cy },
                Vector2 { X: cx, Y: cy - r * 0.46 },
                br,
                sw * 1.05,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx, Y: cy },
                Vector2 { X: cx + r * 0.36, Y: cy + r * 0.14 },
                br,
                sw * 1.05,
                None,
            );
        }
        MenuGlyph::Trash => {
            rt.DrawLine(
                Vector2 { X: cx - r * 0.72, Y: cy - r * 0.56 },
                Vector2 { X: cx + r * 0.72, Y: cy - r * 0.56 },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx - r * 0.28, Y: cy - r * 0.78 },
                Vector2 { X: cx + r * 0.28, Y: cy - r * 0.78 },
                br,
                sw,
                None,
            );
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.54,
                    top: cy - r * 0.42,
                    right: cx + r * 0.54,
                    bottom: cy + r * 0.78,
                },
                radiusX: r * 0.16,
                radiusY: r * 0.16,
            };
            rt.DrawRoundedRectangle(&body, br, sw, None);
        }
        MenuGlyph::Search => {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx - r * 0.14, Y: cy - r * 0.14 },
                    radiusX: r * 0.54,
                    radiusY: r * 0.54,
                },
                br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.26, Y: cy + r * 0.26 },
                Vector2 { X: cx + r * 0.78, Y: cy + r * 0.78 },
                br,
                sw * 1.25,
                None,
            );
        }
    }
}

unsafe fn create_linear_grad(
    rt: &ID2D1RenderTarget,
    p0: Vector2,
    p1: Vector2,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1LinearGradientBrush> {
    let sc = rt
        .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    rt.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: p0,
            endPoint: p1,
        },
        None,
        &sc,
    )
    .ok()
}

struct MenuPanel {
    hwnd: HWND,
    win_rect: RECT,
    items: Vec<GlassMenuItem>,
    layout: PanelLayout,
    dib: MenuDib,
    backdrop: LiquidBackdropWindow,
    live_blur: bool,
    hovered: Option<usize>,
    active_sub_row: Option<usize>,
}

fn glass_menu_backdrop_abgr(theme: GlassMenuTheme) -> u32 {
    if let Some((r, g, b)) = theme.bg_rgb {
        pack_abgr(r, g, b, if theme.is_light { 72 } else { 88 })
    } else if theme.is_light {
        pack_abgr(244, 248, 255, 68)
    } else {
        pack_abgr(20, 24, 34, 96)
    }
}

fn sync_panel_live_blur(
    panel: &mut MenuPanel,
    hinst: HINSTANCE,
    backdrop_ctx: &mut LiquidBackdropContext,
    theme: GlassMenuTheme,
    u: f32,
) {
    let pad_i = panel.layout.pad.round() as i32;
    let card_screen = RECT {
        left: panel.win_rect.left + pad_i + 1,
        top: panel.win_rect.top + pad_i + 1,
        right: (panel.win_rect.left + pad_i + panel.layout.card_w.round() as i32 - 1)
            .max(panel.win_rect.left + pad_i + 8),
        bottom: (panel.win_rect.top + pad_i + panel.layout.card_h.round() as i32 - 1)
            .max(panel.win_rect.top + pad_i + 8),
    };
    let rad = (13.0 * u).round();
    let abgr = glass_menu_backdrop_abgr(theme);
    panel.live_blur = panel.backdrop.sync_pills_styled(
        hinst,
        backdrop_ctx,
        panel.hwnd,
        &[AcrylicPillRect::with_radius(card_screen, true, rad)],
        abgr,
        BackdropBlurStyle::FrostedAcrylic,
        true,
        false,
    );
    if panel.live_blur {
        panel.backdrop.ensure_behind(panel.hwnd);
    }
}

impl MenuPanel {
    fn hit_test_client(&self, lx: f32, ly: f32) -> Option<usize> {
        let left = self.layout.pad + 4.0;
        let right = self.layout.pad + self.layout.card_w - 4.0;
        if lx < left || lx > right {
            return None;
        }
        for (idx, rm) in self.layout.rows.iter().enumerate() {
            if ly >= rm.y_top && ly < rm.y_bot {
                return if is_selectable(&self.items[idx]) {
                    Some(idx)
                } else {
                    None
                };
            }
        }
        None
    }

    fn paint(
        &self,
        rt: &ID2D1DCRenderTarget,
        tf_item: &IDWriteTextFormat,
        tf_hdr: &IDWriteTextFormat,
        tf_shortcut: &IDWriteTextFormat,
        theme: GlassMenuTheme,
        u: f32,
    ) {
        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: self.layout.win_w,
            bottom: self.layout.win_h,
        };
        unsafe {
            if rt.BindDC(self.dib.mem_dc, &bind_rc).is_err() {
                return;
            }
            let Ok(br) = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None) else {
                return;
            };
            let base_rt: &ID2D1RenderTarget = rt;
            base_rt.BeginDraw();
            base_rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            base_rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            base_rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let pad = self.layout.pad;
            let card_r = D2D_RECT_F {
                left: pad,
                top: pad,
                right: pad + self.layout.card_w,
                bottom: pad + self.layout.card_h,
            };
            let rad = (13.0 * u).round();
            let card_rr = D2D1_ROUNDED_RECT {
                rect: card_r,
                radiusX: rad,
                radiusY: rad,
            };

            // 1. Multi-pass soft ambient glass drop shadow
            for (exp, dy, alpha) in [
                (8.0 * u, 5.0 * u, if theme.is_light { 0.08 } else { 0.16 }),
                (5.0 * u, 3.0 * u, if theme.is_light { 0.10 } else { 0.22 }),
                (2.2 * u, 1.5 * u, if theme.is_light { 0.12 } else { 0.28 }),
            ] {
                let sr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: card_r.left - exp,
                        top: card_r.top - exp * 0.45 + dy,
                        right: card_r.right + exp,
                        bottom: card_r.bottom + exp * 0.85 + dy,
                    },
                    radiusX: rad + exp * 0.55,
                    radiusY: rad + exp * 0.55,
                };
                br.SetColor(&rgba(0, 0, 0, alpha));
                base_rt.FillRoundedRectangle(&sr, &br);
            }

            // 2. Frosted liquid glass body gradient (matches active dock color when `bg_rgb` is set!)
            let shade = |c: (u8, u8, u8), d: i16| -> (u8, u8, u8) {
                (
                    (c.0 as i16 + d).clamp(0, 255) as u8,
                    (c.1 as i16 + d).clamp(0, 255) as u8,
                    (c.2 as i16 + d).clamp(0, 255) as u8,
                )
            };
            let (top_c, mid_c, bot_c) = if let Some(bg) = theme.bg_rgb {
                (shade(bg, 10), bg, shade(bg, -12))
            } else if theme.is_light {
                ((250, 252, 255), (242, 246, 252), (235, 240, 248))
            } else {
                ((26, 30, 40), (19, 22, 31), (15, 17, 25))
            };
            let body_a = if self.live_blur {
                if theme.is_light { 0.64 } else { 0.62 }
            } else {
                0.96
            };
            let body_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(top_c.0, top_c.1, top_c.2, body_a) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(mid_c.0, mid_c.1, mid_c.2, body_a) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(bot_c.0, bot_c.1, bot_c.2, (body_a + 0.04).min(0.97)) },
            ];
            if let Some(bg_grad) = create_linear_grad(
                base_rt,
                Vector2 { X: card_r.left, Y: card_r.top },
                Vector2 { X: card_r.left, Y: card_r.bottom },
                &body_stops,
            ) {
                base_rt.FillRoundedRectangle(&card_rr, &bg_grad);
            } else {
                br.SetColor(&rgba(mid_c.0, mid_c.1, mid_c.2, body_a));
                base_rt.FillRoundedRectangle(&card_rr, &br);
            }

            // 3. Subtle upper specular glass sheen
            let sheen_h = (card_r.bottom - card_r.top).min(96.0 * u);
            let sheen_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgba(255, 255, 255, if theme.is_light { 0.38 } else { 0.09 }),
                },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(sh) = create_linear_grad(
                base_rt,
                Vector2 { X: card_r.left, Y: card_r.top },
                Vector2 { X: card_r.left, Y: card_r.top + sheen_h },
                &sheen_stops,
            ) {
                base_rt.FillRoundedRectangle(&card_rr, &sh);
            }

            // 4. Crisp Fresnel inner glass rim + subtle outer hairline
            let rim_stops = if let Some((rr, rg, rb)) = theme.rim_rgb {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(rr, rg, rb, if theme.is_light { 0.72 } else { 0.64 }) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(rr, rg, rb, if theme.is_light { 0.42 } else { 0.34 }) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(rr, rg, rb, if theme.is_light { 0.54 } else { 0.48 }) },
                ]
            } else if theme.is_light {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.92) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(180, 192, 212, 0.52) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(145, 160, 184, 0.65) },
                ]
            } else {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.22) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgba(255, 255, 255, 0.09) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.14) },
                ]
            };
            if let Some(rim_grad) = create_linear_grad(
                base_rt,
                Vector2 { X: card_r.left, Y: card_r.top },
                Vector2 { X: card_r.left, Y: card_r.bottom },
                &rim_stops,
            ) {
                let inner_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: card_r.left + 0.75,
                        top: card_r.top + 0.75,
                        right: card_r.right - 0.75,
                        bottom: card_r.bottom - 0.75,
                    },
                    radiusX: (rad - 0.75).max(1.0),
                    radiusY: (rad - 0.75).max(1.0),
                };
                base_rt.DrawRoundedRectangle(&inner_rr, &rim_grad, (1.1 * u).max(1.0), None);
            }

            // 5. Rows (headers, separators, actions, submenus)
            let row_inset = (6.0 * u).round();
            let row_rad = (7.5 * u).round();
            let icon_cx = card_r.left + (23.0 * u).round();
            let text_x = card_r.left + (40.0 * u).round();
            let (ar, ag, ab) = theme.accent_rgb;

            for (idx, item) in self.items.iter().enumerate() {
                let rm = self.layout.rows[idx];
                let cy = (rm.y_top + rm.y_bot) * 0.5;
                match item {
                    GlassMenuItem::Separator => {
                        let sep_stops = [
                            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                            D2D1_GRADIENT_STOP {
                                position: 0.14,
                                color: if theme.is_light {
                                    rgba(30, 42, 64, 0.12)
                                } else {
                                    rgba(255, 255, 255, 0.11)
                                },
                            },
                            D2D1_GRADIENT_STOP {
                                position: 0.86,
                                color: if theme.is_light {
                                    rgba(30, 42, 64, 0.12)
                                } else {
                                    rgba(255, 255, 255, 0.11)
                                },
                            },
                            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
                        ];
                        if let Some(sg) = create_linear_grad(
                            base_rt,
                            Vector2 { X: card_r.left + row_inset, Y: cy },
                            Vector2 { X: card_r.right - row_inset, Y: cy },
                            &sep_stops,
                        ) {
                            base_rt.DrawLine(
                                Vector2 { X: card_r.left + row_inset, Y: cy },
                                Vector2 { X: card_r.right - row_inset, Y: cy },
                                &sg,
                                (1.0 * u).max(1.0),
                                None,
                            );
                        }
                    }
                    GlassMenuItem::Header(title) => {
                        br.SetColor(&if let Some((fr, fg, fb)) = theme.font_rgb {
                            rgba(fr, fg, fb, 0.78)
                        } else if theme.is_light {
                            rgba(32, 40, 56, 0.80)
                        } else {
                            rgba(220, 228, 240, 0.82)
                        });
                        let tr_title = crate::i18n::tr(title);
                        let wtxt = to_wide(&tr_title);
                        let tr = D2D_RECT_F {
                            left: card_r.left + (14.0 * u).round(),
                            top: rm.y_top,
                            right: card_r.right - (12.0 * u).round(),
                            bottom: rm.y_bot,
                        };
                        base_rt.DrawText(
                            &wtxt[..wtxt.len().saturating_sub(1)],
                            tf_hdr,
                            &tr,
                            &br,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                    GlassMenuItem::Action {
                        label,
                        glyph,
                        checked,
                        enabled,
                        destructive,
                        ..
                    } => {
                        let is_hov = self.hovered == Some(idx) && *enabled;
                        if is_hov {
                            let pill_r = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: card_r.left + row_inset,
                                    top: rm.y_top + 1.0,
                                    right: card_r.right - row_inset,
                                    bottom: rm.y_bot - 1.0,
                                },
                                radiusX: row_rad,
                                radiusY: row_rad,
                            };
                            if *destructive {
                                br.SetColor(&rgba(235, 68, 84, if theme.is_light { 0.16 } else { 0.24 }));
                                base_rt.FillRoundedRectangle(&pill_r, &br);
                                br.SetColor(&rgba(255, 112, 126, if theme.is_light { 0.36 } else { 0.40 }));
                                base_rt.DrawRoundedRectangle(&pill_r, &br, (0.9 * u).max(0.8), None);
                            } else {
                                br.SetColor(&if theme.bg_rgb.is_some() {
                                    if theme.is_light {
                                        rgba(0, 0, 0, 0.10)
                                    } else {
                                        rgba(255, 255, 255, 0.16)
                                    }
                                } else if theme.is_light {
                                    rgba(ar, ag, ab, 0.16)
                                } else {
                                    rgba(
                                        ((ar as u16 + 255) / 2) as u8,
                                        ((ag as u16 + 255) / 2) as u8,
                                        ((ab as u16 + 255) / 2) as u8,
                                        0.16,
                                    )
                                });
                                base_rt.FillRoundedRectangle(&pill_r, &br);
                                br.SetColor(&if theme.bg_rgb.is_some() {
                                    if theme.is_light {
                                        rgba(0, 0, 0, 0.18)
                                    } else {
                                        rgba(255, 255, 255, 0.24)
                                    }
                                } else if theme.is_light {
                                    rgba(ar, ag, ab, 0.30)
                                } else {
                                    rgba(255, 255, 255, 0.18)
                                });
                                base_rt.DrawRoundedRectangle(&pill_r, &br, (0.9 * u).max(0.8), None);
                            }
                        }

                        // Glyph color
                        let glyph_col = if !*enabled {
                            if theme.is_light {
                                rgba(130, 140, 158, 0.65)
                            } else {
                                rgba(128, 136, 154, 0.55)
                            }
                        } else if *destructive {
                            if is_hov {
                                rgba(255, 118, 130, 1.0)
                            } else if theme.is_light {
                                rgba(208, 48, 66, 0.90)
                            } else {
                                rgba(244, 108, 120, 0.92)
                            }
                        } else if let Some((fr, fg, fb)) = theme.font_rgb {
                            rgba(fr, fg, fb, if is_hov || *checked { 1.0 } else { 0.92 })
                        } else if *checked {
                            if theme.bg_rgb.is_some() {
                                if theme.is_light {
                                    rgba(16, 22, 34, 1.0)
                                } else {
                                    rgba(255, 255, 255, 1.0)
                                }
                            } else {
                                rgba(ar, ag, ab, 1.0)
                            }
                        } else if is_hov {
                            if theme.bg_rgb.is_some() {
                                if theme.is_light {
                                    rgba(12, 16, 24, 1.0)
                                } else {
                                    rgba(255, 255, 255, 1.0)
                                }
                            } else if theme.is_light {
                                rgba(ar.min(180), ag.min(180), ab.min(220), 1.0)
                            } else {
                                rgba(
                                    ((ar as u16 + 255) / 2) as u8,
                                    ((ag as u16 + 255) / 2) as u8,
                                    ((ab as u16 + 255) / 2) as u8,
                                    1.0,
                                )
                            }
                        } else if theme.is_light {
                            rgba(24, 30, 42, 0.90)
                        } else {
                            rgba(234, 240, 250, 0.90)
                        };
                        br.SetColor(&glyph_col);
                        draw_glyph(
                            base_rt,
                            &br,
                            *glyph,
                            icon_cx,
                            cy,
                            13.5 * u,
                            (1.35 * u).max(1.1),
                        );

                        // Label color
                        let text_col = if !*enabled {
                            if theme.is_light {
                                rgba(130, 140, 158, 0.70)
                            } else {
                                rgba(132, 140, 158, 0.56)
                            }
                        } else if *destructive && is_hov {
                            if theme.is_light {
                                rgba(196, 36, 54, 1.0)
                            } else {
                                rgba(255, 142, 152, 1.0)
                            }
                        } else if let Some((fr, fg, fb)) = theme.font_rgb {
                            rgba(fr, fg, fb, if is_hov { 1.0 } else { 0.95 })
                        } else if theme.is_light {
                            rgba(22, 27, 38, 0.96)
                        } else if is_hov {
                            rgba(255, 255, 255, 1.0)
                        } else {
                            rgba(236, 240, 248, 0.94)
                        };
                        br.SetColor(&text_col);
                        if let Some((main_lbl, shortcut_lbl)) = label.split_once('\t') {
                            let sc_trim = shortcut_lbl.trim();
                            let sc_w = ((sc_trim.chars().count() as f32) * 6.8 * u + 12.0 * u)
                                .clamp(42.0 * u, (card_r.right - text_x) * 0.44);
                            let main_tr = D2D_RECT_F {
                                left: text_x,
                                top: rm.y_top,
                                right: (card_r.right - (14.0 * u).round() - sc_w).max(text_x + 40.0 * u),
                                bottom: rm.y_bot,
                            };
                            let tr_main = crate::i18n::tr(main_lbl);
                            let wmain = to_wide(&tr_main);
                            base_rt.DrawText(
                                &wmain[..wmain.len().saturating_sub(1)],
                                tf_item,
                                &main_tr,
                                &br,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                            if !sc_trim.is_empty() {
                                let sc_col = D2D1_COLOR_F {
                                    r: text_col.r,
                                    g: text_col.g,
                                    b: text_col.b,
                                    a: (text_col.a * if is_hov { 0.78 } else { 0.56 }).clamp(0.25, 0.85),
                                };
                                br.SetColor(&sc_col);
                                let sc_tr = D2D_RECT_F {
                                    left: main_tr.right + 4.0 * u,
                                    top: rm.y_top,
                                    right: card_r.right - (14.0 * u).round(),
                                    bottom: rm.y_bot,
                                };
                                let wsc = to_wide(sc_trim);
                                base_rt.DrawText(
                                    &wsc[..wsc.len().saturating_sub(1)],
                                    tf_shortcut,
                                    &sc_tr,
                                    &br,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                    DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }
                        } else {
                            let tr_lbl = crate::i18n::tr(label);
                            let wtxt = to_wide(&tr_lbl);
                            let tr = D2D_RECT_F {
                                left: text_x,
                                top: rm.y_top,
                                right: card_r.right - (14.0 * u).round(),
                                bottom: rm.y_bot,
                            };
                            base_rt.DrawText(
                                &wtxt[..wtxt.len().saturating_sub(1)],
                                tf_item,
                                &tr,
                                &br,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                    GlassMenuItem::Submenu { label, glyph, .. } => {
                        let is_hov = self.hovered == Some(idx) || self.active_sub_row == Some(idx);
                        if is_hov {
                            let pill_r = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: card_r.left + row_inset,
                                    top: rm.y_top + 1.0,
                                    right: card_r.right - row_inset,
                                    bottom: rm.y_bot - 1.0,
                                },
                                radiusX: row_rad,
                                radiusY: row_rad,
                            };
                            br.SetColor(&if theme.bg_rgb.is_some() {
                                if theme.is_light {
                                    rgba(0, 0, 0, 0.10)
                                } else {
                                    rgba(255, 255, 255, 0.16)
                                }
                            } else if theme.is_light {
                                rgba(ar, ag, ab, 0.16)
                            } else {
                                rgba(255, 255, 255, 0.14)
                            });
                            base_rt.FillRoundedRectangle(&pill_r, &br);
                            br.SetColor(&if theme.bg_rgb.is_some() {
                                if theme.is_light {
                                    rgba(0, 0, 0, 0.18)
                                } else {
                                    rgba(255, 255, 255, 0.24)
                                }
                            } else if theme.is_light {
                                rgba(ar, ag, ab, 0.28)
                            } else {
                                rgba(255, 255, 255, 0.16)
                            });
                            base_rt.DrawRoundedRectangle(&pill_r, &br, (0.9 * u).max(0.8), None);
                        }
                        br.SetColor(&if let Some((fr, fg, fb)) = theme.font_rgb {
                            rgba(fr, fg, fb, if is_hov { 1.0 } else { 0.92 })
                        } else if is_hov {
                            if theme.bg_rgb.is_some() {
                                if theme.is_light {
                                    rgba(12, 16, 24, 1.0)
                                } else {
                                    rgba(255, 255, 255, 1.0)
                                }
                            } else if theme.is_light {
                                rgba(ar.min(180), ag.min(180), ab.min(220), 1.0)
                            } else {
                                rgba(
                                    ((ar as u16 + 255) / 2) as u8,
                                    ((ag as u16 + 255) / 2) as u8,
                                    ((ab as u16 + 255) / 2) as u8,
                                    1.0,
                                )
                            }
                        } else if theme.is_light {
                            rgba(24, 30, 42, 0.90)
                        } else {
                            rgba(234, 240, 250, 0.90)
                        });
                        draw_glyph(
                            base_rt,
                            &br,
                            *glyph,
                            icon_cx,
                            cy,
                            13.5 * u,
                            (1.35 * u).max(1.1),
                        );

                        br.SetColor(&if let Some((fr, fg, fb)) = theme.font_rgb {
                            rgba(fr, fg, fb, if is_hov { 1.0 } else { 0.95 })
                        } else if theme.is_light {
                            rgba(22, 27, 38, 0.96)
                        } else if is_hov {
                            rgba(255, 255, 255, 1.0)
                        } else {
                            rgba(236, 240, 248, 0.94)
                        });
                        let tr_sub = crate::i18n::tr(label);
                        let wtxt = to_wide(&tr_sub);
                        let tr = D2D_RECT_F {
                            left: text_x,
                            top: rm.y_top,
                            right: card_r.right - (26.0 * u).round(),
                            bottom: rm.y_bot,
                        };
                        base_rt.DrawText(
                            &wtxt[..wtxt.len().saturating_sub(1)],
                            tf_item,
                            &tr,
                            &br,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );

                        // Right-facing submenu chevron `>`
                        let chev_x = card_r.right - (17.0 * u).round();
                        let ch_sz = 3.6 * u;
                        br.SetColor(&if theme.is_light {
                            rgba(76, 88, 112, 0.78)
                        } else {
                            rgba(188, 198, 220, 0.78)
                        });
                        base_rt.DrawLine(
                            Vector2 { X: chev_x - ch_sz * 0.5, Y: cy - ch_sz },
                            Vector2 { X: chev_x + ch_sz * 0.55, Y: cy },
                            &br,
                            (1.35 * u).max(1.1),
                            None,
                        );
                        base_rt.DrawLine(
                            Vector2 { X: chev_x + ch_sz * 0.55, Y: cy },
                            Vector2 { X: chev_x - ch_sz * 0.5, Y: cy + ch_sz },
                            &br,
                            (1.35 * u).max(1.1),
                            None,
                        );
                    }
                }
            }

            if base_rt.EndDraw(None, None).is_ok() {
                let dst_pt = POINT {
                    x: self.win_rect.left,
                    y: self.win_rect.top,
                };
                let size = SIZE {
                    cx: self.layout.win_w,
                    cy: self.layout.win_h,
                };
                let src_pt = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    None,
                    Some(&dst_pt),
                    Some(&size),
                    Some(self.dib.mem_dc),
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
        }
    }
}

struct ActiveGlassMenu {
    hinst: HINSTANCE,
    mon_rect: RECT,
    theme: GlassMenuTheme,
    u: f32,
    dc_rt: ID2D1DCRenderTarget,
    tf_item: IDWriteTextFormat,
    tf_hdr: IDWriteTextFormat,
    tf_shortcut: IDWriteTextFormat,
    backdrop_ctx: LiquidBackdropContext,
    /// Panel stack: `panels[0]` is the root menu; `panels[1..]` are nested submenus (arbitrary depth).
    panels: Vec<MenuPanel>,
    /// Deferred submenu open: `(parent_panel_depth, row_idx, hover_started_at)`.
    pending_sub: Option<(usize, usize, Instant)>,
    /// Optional sibling Top Bar menu buttons `(slot_id, screen_rect)` for seamless hover/arrow switching.
    bar_siblings: Vec<(usize, RECT)>,
    active_bar_slot: Option<usize>,
    open_cursor_pt: POINT,
    switched_bar_slot: Option<usize>,
    done: bool,
    chosen_id: usize,
    opened_at: Instant,
}

impl ActiveGlassMenu {
    fn open_submenu_at(&mut self, parent_depth: usize, row_idx: usize) {
        if parent_depth >= self.panels.len() {
            return;
        }
        if self.panels[parent_depth].active_sub_row == Some(row_idx)
            && self.panels.len() > parent_depth + 1
        {
            return;
        }
        self.close_submenus_after(parent_depth);
        let sub_items = match self.panels[parent_depth].items.get(row_idx) {
            Some(GlassMenuItem::Submenu { children, .. }) if !children.is_empty() => {
                children.clone()
            }
            _ => return,
        };
        let sub_layout = measure_panel(&sub_items, self.u, self.theme.font_size_px);
        let Some(sub_dib) = MenuDib::create(sub_layout.win_w, sub_layout.win_h) else {
            return;
        };
        let parent_rect = self.panels[parent_depth].win_rect;
        let (sx, sy) = compute_submenu_origin(
            parent_rect,
            &self.panels[parent_depth].layout,
            row_idx,
            &sub_layout,
            self.mon_rect,
        );
        let owner_hw = self.panels[parent_depth].hwnd;
        let hw = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                GLASS_MENU_CLASS,
                w!("AutumnGlassSubmenu"),
                WS_POPUP,
                sx,
                sy,
                sub_layout.win_w,
                sub_layout.win_h,
                Some(owner_hw),
                None,
                Some(self.hinst),
                None,
            )
            .unwrap_or_default()
        };
        if hw.0.is_null() {
            return;
        }
        let mut panel = MenuPanel {
            hwnd: hw,
            win_rect: RECT {
                left: sx,
                top: sy,
                right: sx + sub_layout.win_w,
                bottom: sy + sub_layout.win_h,
            },
            items: sub_items,
            layout: sub_layout,
            dib: sub_dib,
            backdrop: LiquidBackdropWindow::new(),
            live_blur: false,
            hovered: None,
            active_sub_row: None,
        };
        sync_panel_live_blur(&mut panel, self.hinst, &mut self.backdrop_ctx, self.theme, self.u);
        panel.paint(&self.dc_rt, &self.tf_item, &self.tf_hdr, &self.tf_shortcut, self.theme, self.u);
        unsafe {
            let _ = SetWindowPos(
                hw,
                Some(HWND_TOPMOST),
                sx,
                sy,
                panel.layout.win_w,
                panel.layout.win_h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        if panel.live_blur {
            panel.backdrop.ensure_behind(hw);
        }
        self.panels[parent_depth].active_sub_row = Some(row_idx);
        self.panels[parent_depth].paint(
            &self.dc_rt,
            &self.tf_item,
            &self.tf_hdr,
            &self.tf_shortcut,
            self.theme,
            self.u,
        );
        self.panels.push(panel);
    }

    fn close_submenus_after(&mut self, keep_depth: usize) {
        while self.panels.len() > keep_depth + 1 {
            if let Some(mut sub) = self.panels.pop() {
                sub.backdrop.destroy();
                unsafe {
                    let _ = DestroyWindow(sub.hwnd);
                }
            }
        }
        if let Some((pd, _, _)) = self.pending_sub {
            if pd >= keep_depth {
                self.pending_sub = None;
            }
        }
        if let Some(p) = self.panels.get_mut(keep_depth) {
            if p.active_sub_row.take().is_some() {
                p.paint(&self.dc_rt, &self.tf_item, &self.tf_hdr, &self.tf_shortcut, self.theme, self.u);
            }
        }
    }

    fn panel_depth_for_hwnd(&self, hw: HWND) -> Option<usize> {
        if hw.0.is_null() {
            return None;
        }
        self.panels.iter().position(|p| p.hwnd == hw)
    }

    fn owns_hwnd(&self, hw: HWND) -> bool {
        self.panel_depth_for_hwnd(hw).is_some()
    }

    fn point_in_any_panel(&self, pt: POINT) -> bool {
        let in_card = |p: &MenuPanel| -> bool {
            let pad = p.layout.pad.round() as i32;
            pt.x >= p.win_rect.left + pad
                && pt.x <= p.win_rect.right - pad
                && pt.y >= p.win_rect.top + pad
                && pt.y <= p.win_rect.bottom - pad
        };
        self.panels.iter().any(in_card)
    }

    fn handle_mouse_move(&mut self, hwnd: HWND, lx: f32, ly: f32) {
        let Some(depth) = self.panel_depth_for_hwnd(hwnd) else {
            return;
        };
        let hit = self.panels[depth].hit_test_client(lx, ly);
        let mut need_repaint = false;
        if hit != self.panels[depth].hovered {
            self.panels[depth].hovered = hit;
            need_repaint = true;
        }
        // Clear hover highlight on deeper open submenus while cursor moves back onto an ancestor
        for d in (depth + 1)..self.panels.len() {
            if self.panels[d].hovered.take().is_some() {
                self.panels[d].paint(
                    &self.dc_rt,
                    &self.tf_item,
                    &self.tf_hdr,
                    &self.tf_shortcut,
                    self.theme,
                    self.u,
                );
            }
        }
        let hit_is_sub = hit
            .and_then(|i| self.panels[depth].items.get(i))
            .is_some_and(|it| matches!(it, GlassMenuItem::Submenu { .. }));
        if hit_is_sub {
            if let Some(row) = hit {
                if self.panels[depth].active_sub_row != Some(row) {
                    if self.pending_sub.map(|(pd, r, _)| (pd, r)) != Some((depth, row)) {
                        self.pending_sub = Some((depth, row, Instant::now()));
                    }
                }
            }
        } else {
            if self.pending_sub.map(|(pd, _, _)| pd) == Some(depth) {
                self.pending_sub = None;
            }
            if self.panels.len() > depth + 1 && hit.is_some() {
                self.close_submenus_after(depth);
                need_repaint = false;
            }
        }
        if need_repaint {
            self.panels[depth].paint(
                &self.dc_rt,
                &self.tf_item,
                &self.tf_hdr,
                &self.tf_shortcut,
                self.theme,
                self.u,
            );
        }
    }

    fn handle_click(&mut self, hwnd: HWND, lx: f32, ly: f32) {
        let Some(depth) = self.panel_depth_for_hwnd(hwnd) else {
            return;
        };
        if let Some(hit) = self.panels[depth].hit_test_client(lx, ly) {
            match self.panels[depth].items.get(hit) {
                Some(GlassMenuItem::Action { id, enabled: true, .. }) => {
                    self.chosen_id = *id;
                    self.done = true;
                }
                Some(GlassMenuItem::Submenu { .. }) => {
                    self.pending_sub = None;
                    self.open_submenu_at(depth, hit);
                }
                _ => {}
            }
        }
    }

    fn move_selection(&mut self, delta: i32) {
        let step = |items: &[GlassMenuItem], cur: Option<usize>, d: i32| -> Option<usize> {
            let n = items.len();
            if n == 0 {
                return None;
            }
            let mut idx = match cur {
                Some(c) => c as i32,
                None => if d > 0 { -1 } else { n as i32 },
            };
            for _ in 0..n {
                idx = (idx + d).rem_euclid(n as i32);
                if is_selectable(&items[idx as usize]) {
                    return Some(idx as usize);
                }
            }
            cur
        };

        if let Some(top) = self.panels.last_mut() {
            let next = step(&top.items, top.hovered, delta);
            if next != top.hovered {
                top.hovered = next;
                top.paint(&self.dc_rt, &self.tf_item, &self.tf_hdr, &self.tf_shortcut, self.theme, self.u);
            }
        }
    }

    fn switch_bar_by_delta(&mut self, delta: isize) -> bool {
        let Some(active) = self.active_bar_slot else {
            return false;
        };
        if self.bar_siblings.len() <= 1 {
            return false;
        }
        let Some(pos) = self.bar_siblings.iter().position(|(id, _)| *id == active) else {
            return false;
        };
        let n = self.bar_siblings.len() as isize;
        let next_pos = (pos as isize + delta).rem_euclid(n) as usize;
        let next_id = self.bar_siblings[next_pos].0;
        if next_id != active {
            self.switched_bar_slot = Some(next_id);
            self.done = true;
            return true;
        }
        false
    }

    fn handle_key(&mut self, vk: u16) {
        if vk == VK_ESCAPE.0 {
            if self.panels.len() > 1 {
                let keep = self.panels.len() - 2;
                self.close_submenus_after(keep);
            } else {
                self.done = true;
            }
        } else if vk == VK_UP.0 {
            self.move_selection(-1);
        } else if vk == VK_DOWN.0 {
            self.move_selection(1);
        } else if vk == VK_RIGHT.0 {
            let top_depth = self.panels.len().saturating_sub(1);
            let mut opened_sub = false;
            if let Some(row) = self.panels.get(top_depth).and_then(|p| p.hovered) {
                if matches!(
                    self.panels[top_depth].items.get(row),
                    Some(GlassMenuItem::Submenu { .. })
                ) {
                    self.open_submenu_at(top_depth, row);
                    if self.panels.len() > top_depth + 1 {
                        let sub = &mut self.panels[top_depth + 1];
                        sub.hovered = sub.items.iter().position(is_selectable);
                        sub.paint(&self.dc_rt, &self.tf_item, &self.tf_hdr, &self.tf_shortcut, self.theme, self.u);
                    }
                    opened_sub = true;
                }
            }
            if !opened_sub && self.panels.len() == 1 {
                self.switch_bar_by_delta(1);
            }
        } else if vk == VK_LEFT.0 {
            if self.panels.len() > 1 {
                let keep = self.panels.len() - 2;
                self.close_submenus_after(keep);
            } else {
                self.switch_bar_by_delta(-1);
            }
        } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
            let top_depth = self.panels.len().saturating_sub(1);
            if let Some(hit) = self.panels.get(top_depth).and_then(|p| p.hovered) {
                match self.panels[top_depth].items.get(hit) {
                    Some(GlassMenuItem::Action { id, enabled: true, .. }) => {
                        self.chosen_id = *id;
                        self.done = true;
                    }
                    Some(GlassMenuItem::Submenu { .. }) => {
                        self.open_submenu_at(top_depth, hit);
                    }
                    _ => {}
                }
            }
        }
    }

    fn poll_tick(&mut self) {
        if let Some((parent_depth, row, since)) = self.pending_sub {
            if since.elapsed() >= Duration::from_millis(95) {
                self.pending_sub = None;
                self.open_submenu_at(parent_depth, row);
            }
        }
        // Seamless macOS-style hover switching across sibling Top Bar menus while dropdown is open.
        if !self.bar_siblings.is_empty() && self.opened_at.elapsed() >= Duration::from_millis(70) {
            unsafe {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() && !self.point_in_any_panel(pt) {
                    let moved = (pt.x - self.open_cursor_pt.x).abs() >= 3
                        || (pt.y - self.open_cursor_pt.y).abs() >= 3;
                    if moved {
                        for &(slot_id, rc) in &self.bar_siblings {
                            if Some(slot_id) != self.active_bar_slot
                                && pt.x >= rc.left
                                && pt.x <= rc.right
                                && pt.y >= rc.top
                                && pt.y <= rc.bottom
                            {
                                self.switched_bar_slot = Some(slot_id);
                                self.done = true;
                                return;
                            }
                        }
                    }
                }
            }
        }
        // Dismiss immediately if user clicked outside our menu cards or another app took focus.
        if self.opened_at.elapsed() >= Duration::from_millis(110) {
            unsafe {
                let fg = GetForegroundWindow();
                if !fg.0.is_null() && !self.owns_hwnd(fg) {
                    self.done = true;
                    return;
                }
                let btn_down = ((GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16) & 0x8000) != 0
                    || ((GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16) & 0x8000) != 0
                    || ((GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16) & 0x8000) != 0;
                if btn_down {
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() && !self.point_in_any_panel(pt) {
                        self.done = true;
                    }
                }
            }
        }
    }
}

impl Drop for ActiveGlassMenu {
    fn drop(&mut self) {
        while let Some(mut panel) = self.panels.pop() {
            panel.backdrop.destroy();
            if !panel.hwnd.0.is_null() {
                unsafe {
                    let _ = DestroyWindow(panel.hwnd);
                }
            }
        }
    }
}

thread_local! {
    static ACTIVE_MENU: RefCell<*mut ActiveGlassMenu> = const { RefCell::new(std::ptr::null_mut()) };
}

unsafe extern "system" fn glass_menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "glass_menu_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || glass_menu_wnd_proc_inner(hwnd, msg, wparam, lparam),
    )
}

unsafe fn glass_menu_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = ACTIVE_MENU.with(|c| c.try_borrow().map(|b| *b).unwrap_or(std::ptr::null_mut()));
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_SETCURSOR => {
            let cur = LoadCursorW(None, IDC_HAND)
                .or_else(|_| LoadCursorW(None, IDC_ARROW))
                .unwrap_or_default();
            if !cur.0.is_null() {
                SetCursor(Some(cur));
            }
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            st.handle_mouse_move(hwnd, lx, ly);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Some(depth) = st.panel_depth_for_hwnd(hwnd) {
                if st.panels[depth].hit_test_client(lx, ly).is_none() {
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() && !st.point_in_any_panel(pt) {
                        st.done = true;
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            st.handle_click(hwnd, lx, ly);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if st.opened_at.elapsed() >= Duration::from_millis(160) {
                let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                st.handle_click(hwnd, lx, ly);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            st.handle_key((wparam.0 & 0xFFFF) as u16);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                let other = HWND(lparam.0 as *mut c_void);
                if !st.owns_hwnd(other) && st.opened_at.elapsed() >= Duration::from_millis(80) {
                    st.done = true;
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_glass_menu_class(hinst: HINSTANCE) {
    REGISTER_CLASS_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(glass_menu_wnd_proc),
            hInstance: hinst,
            lpszClassName: GLASS_MENU_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });
}

/// Displays a sleek custom Direct2D frosted glass popup menu anchored at `pt` and returns the
/// selected command ID (`0` if cancelled). Releases all GPU/GDI resources immediately on close.
pub unsafe fn track_glass_popup_menu(
    hinst: HINSTANCE,
    owner: HWND,
    items: Vec<GlassMenuItem>,
    pt: POINT,
    edge: MacDockEdge,
    mon_rect: RECT,
    theme: GlassMenuTheme,
) -> usize {
    match track_glass_popup_menu_inner(hinst, owner, items, pt, edge, mon_rect, theme, &[], None) {
        GlassMenuOutcome::Selected(id) => id,
        GlassMenuOutcome::SwitchBarSlot(_) | GlassMenuOutcome::Cancelled => 0,
    }
}

/// Top Menu Bar dropdown variant with seamless hover & Left/Right arrow switching across sibling
/// Top Bar menu slots.
pub unsafe fn track_top_bar_glass_menu(
    hinst: HINSTANCE,
    owner: HWND,
    items: Vec<GlassMenuItem>,
    pt: POINT,
    edge: MacDockEdge,
    mon_rect: RECT,
    theme: GlassMenuTheme,
    bar_siblings: &[(usize, RECT)],
    active_bar_slot: usize,
) -> GlassMenuOutcome {
    track_glass_popup_menu_inner(
        hinst,
        owner,
        items,
        pt,
        edge,
        mon_rect,
        theme,
        bar_siblings,
        Some(active_bar_slot),
    )
}

unsafe fn track_glass_popup_menu_inner(
    hinst: HINSTANCE,
    owner: HWND,
    items: Vec<GlassMenuItem>,
    pt: POINT,
    edge: MacDockEdge,
    mon_rect: RECT,
    theme: GlassMenuTheme,
    bar_siblings: &[(usize, RECT)],
    active_bar_slot: Option<usize>,
) -> GlassMenuOutcome {
    if items.is_empty() {
        return GlassMenuOutcome::Cancelled;
    }
    ensure_glass_menu_class(hinst);

    let dpi = if !owner.0.is_null() {
        let d = GetDpiForWindow(owner);
        if d >= 72 { d as f32 } else { 96.0 }
    } else {
        96.0
    };
    let u = (dpi / 96.0).clamp(1.0, 2.5);

    let Ok(d2d) = D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) else {
        return GlassMenuOutcome::Cancelled;
    };
    let Ok(dw) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else {
        return GlassMenuOutcome::Cancelled;
    };
    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
        ..Default::default()
    };
    let Ok(dc_rt) = d2d.CreateDCRenderTarget(&rt_props) else {
        return GlassMenuOutcome::Cancelled;
    };
    let item_fs = if theme.font_size_px.is_finite() && theme.font_size_px >= 9.0 {
        theme.font_size_px.clamp(10.0, 20.0)
    } else {
        12.5
    };
    let hdr_fs = (item_fs - 2.0).clamp(9.0, 18.0);
    let sc_fs = (item_fs - 1.3).clamp(9.0, 17.5);
    let Ok(tf_item) = dw.CreateTextFormat(
        w!("Segoe UI Variable Text"),
        None,
        DWRITE_FONT_WEIGHT_MEDIUM,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        item_fs * u,
        w!("en-US"),
    ) else {
        return GlassMenuOutcome::Cancelled;
    };
    let _ = tf_item.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
    let _ = tf_item.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    let _ = tf_item.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

    let Ok(tf_hdr) = dw.CreateTextFormat(
        w!("Segoe UI Variable Text"),
        None,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        hdr_fs * u,
        w!("en-US"),
    ) else {
        return GlassMenuOutcome::Cancelled;
    };
    let _ = tf_hdr.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
    let _ = tf_hdr.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    let _ = tf_hdr.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

    let Ok(tf_shortcut) = dw.CreateTextFormat(
        w!("Segoe UI Variable Text"),
        None,
        DWRITE_FONT_WEIGHT_MEDIUM,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        sc_fs * u,
        w!("en-US"),
    ) else {
        return GlassMenuOutcome::Cancelled;
    };
    let _ = tf_shortcut.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
    let _ = tf_shortcut.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    let _ = tf_shortcut.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

    let layout = measure_panel(&items, u, item_fs);
    let Some(dib) = MenuDib::create(layout.win_w, layout.win_h) else {
        return GlassMenuOutcome::Cancelled;
    };
    let (wx, wy) = compute_glass_menu_origin(
        pt,
        edge,
        mon_rect,
        layout.card_w.round() as i32,
        layout.card_h.round() as i32,
        layout.pad.round() as i32,
    );
    let Ok(hwnd) = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        GLASS_MENU_CLASS,
        w!("AutumnGlassMenu"),
        WS_POPUP,
        wx,
        wy,
        layout.win_w,
        layout.win_h,
        if owner.0.is_null() { None } else { Some(owner) },
        None,
        Some(hinst),
        None,
    ) else {
        return GlassMenuOutcome::Cancelled;
    };
    if hwnd.0.is_null() {
        return GlassMenuOutcome::Cancelled;
    }

    let mut open_cursor_pt = POINT::default();
    let _ = GetCursorPos(&mut open_cursor_pt);

    let mut backdrop_ctx = LiquidBackdropContext::new();
    let mut root = MenuPanel {
        hwnd,
        win_rect: RECT {
            left: wx,
            top: wy,
            right: wx + layout.win_w,
            bottom: wy + layout.win_h,
        },
        items,
        layout,
        dib,
        backdrop: LiquidBackdropWindow::new(),
        live_blur: false,
        hovered: None,
        active_sub_row: None,
    };
    sync_panel_live_blur(&mut root, hinst, &mut backdrop_ctx, theme, u);

    let mut state = Box::new(ActiveGlassMenu {
        hinst,
        mon_rect,
        theme,
        u,
        dc_rt,
        tf_item,
        tf_hdr,
        tf_shortcut,
        backdrop_ctx,
        panels: vec![root],
        pending_sub: None,
        bar_siblings: bar_siblings.to_vec(),
        active_bar_slot,
        open_cursor_pt,
        switched_bar_slot: None,
        done: false,
        chosen_id: 0,
        opened_at: Instant::now(),
    });

    state.panels[0].paint(
        &state.dc_rt,
        &state.tf_item,
        &state.tf_hdr,
        &state.tf_shortcut,
        state.theme,
        state.u,
    );

    let prev_ptr = ACTIVE_MENU.with(|c| c.replace(&mut *state as *mut ActiveGlassMenu));
    struct ActiveGuard(*mut ActiveGlassMenu);
    impl Drop for ActiveGuard {
        fn drop(&mut self) {
            ACTIVE_MENU.with(|c| {
                if let Ok(mut slot) = c.try_borrow_mut() {
                    *slot = self.0;
                }
            });
        }
    }
    let _active_guard = ActiveGuard(prev_ptr);

    let _ = SetWindowPos(
        state.panels[0].hwnd,
        Some(HWND_TOPMOST),
        wx,
        wy,
        state.panels[0].layout.win_w,
        state.panels[0].layout.win_h,
        SWP_SHOWWINDOW,
    );
    if state.panels[0].live_blur {
        let root_hw = state.panels[0].hwnd;
        state.panels[0].backdrop.ensure_behind(root_hw);
    }
    // Reliably promote the glass popup to foreground even when invoked from a WS_EX_NOACTIVATE
    // dock/tray window (prevents poll_tick from dismissing the popup on non-focused clicks).
    let prev_fg = GetForegroundWindow();
    let fg_hung = !prev_fg.0.is_null() && IsHungAppWindow(prev_fg).as_bool();
    let fg_tid = if !prev_fg.0.is_null() && !fg_hung {
        GetWindowThreadProcessId(prev_fg, None)
    } else {
        0
    };
    let cur_tid = GetCurrentThreadId();
    let attached =
        fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
    let _ = BringWindowToTop(state.panels[0].hwnd);
    let _ = SetForegroundWindow(state.panels[0].hwnd);
    if attached {
        let _ = AttachThreadInput(cur_tid, fg_tid, false);
    }

    let mut msg = MSG::default();
    while !state.done {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                state.done = true;
                windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(msg.wParam.0 as i32);
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if state.done {
                break;
            }
        }
        if state.done {
            break;
        }
        state.poll_tick();
        if state.done {
            break;
        }
        let _ = MsgWaitForMultipleObjects(None, false, 20, QS_ALLINPUT);
    }

    if let Some(slot_id) = state.switched_bar_slot {
        GlassMenuOutcome::SwitchBarSlot(slot_id)
    } else if state.chosen_id != 0 {
        GlassMenuOutcome::Selected(state.chosen_id)
    } else {
        GlassMenuOutcome::Cancelled
    }
}

/// Convenience bridge: renders any constructed Win32 `HMENU` using the modern frosted glass
/// context menu with automatic glyphs, submenus, and theme matching.
pub unsafe fn track_hmenu_as_glass(
    hinst: HINSTANCE,
    owner: HWND,
    hmenu: HMENU,
    pt: POINT,
    edge: MacDockEdge,
    mon_rect: RECT,
    theme: GlassMenuTheme,
) -> usize {
    let items = items_from_hmenu(hmenu);
    if items.is_empty() {
        return 0;
    }
    track_glass_popup_menu(hinst, owner, items, pt, edge, mon_rect, theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_menu_glyph_and_destructive_inference() {
        assert_eq!(infer_glyph_and_destructive("Close Window"), (MenuGlyph::Close, true));
        assert_eq!(infer_glyph_and_destructive("Close all 3 windows"), (MenuGlyph::Close, true));
        assert_eq!(infer_glyph_and_destructive("End Task"), (MenuGlyph::EndTask, true));
        assert_eq!(infer_glyph_and_destructive("Empty Recycle Bin"), (MenuGlyph::Trash, true));
        assert_eq!(infer_glyph_and_destructive("Focus Gemini"), (MenuGlyph::Focus, false));
        assert_eq!(infer_glyph_and_destructive("Run as administrator"), (MenuGlyph::Shield, false));
        assert_eq!(infer_glyph_and_destructive("Open file location"), (MenuGlyph::Folder, false));
        assert_eq!(infer_glyph_and_destructive("Change Icon..."), (MenuGlyph::Image, false));
        assert_eq!(infer_glyph_and_destructive("Reset Custom Icon"), (MenuGlyph::Reset, false));
        assert_eq!(infer_glyph_and_destructive("Properties"), (MenuGlyph::Properties, false));
        assert_eq!(infer_glyph_and_destructive("More Windows Options..."), (MenuGlyph::MoreDots, false));
        assert_eq!(infer_glyph_and_destructive("Pin to Start"), (MenuGlyph::StartGrid, false));
        assert_eq!(infer_glyph_and_destructive("Unpin from Taskbar"), (MenuGlyph::Unpin, false));
    }

    #[test]
    fn glass_menu_origin_stays_clamped_on_all_edges() {
        let mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1200,
        };
        let pad = 12;
        for edge in [
            MacDockEdge::Bottom,
            MacDockEdge::Top,
            MacDockEdge::Left,
            MacDockEdge::Right,
        ] {
            for pt in [
                POINT { x: 2, y: 2 },
                POINT { x: 1915, y: 1195 },
                POINT { x: 960, y: 1150 },
                POINT { x: 40, y: 600 },
            ] {
                let (wx, wy) = compute_glass_menu_origin(pt, edge, mon, 260, 420, pad);
                let cx = wx + pad;
                let cy = wy + pad;
                assert!(cx >= mon.left + 6 && cx + 260 <= mon.right - 6);
                assert!(cy >= mon.top + 6 && cy + 420 <= mon.bottom - 6);
            }
        }
    }

    #[test]
    fn nested_hmenu_preserves_three_levels_of_submenus() {
        use windows::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, MF_POPUP, MF_STRING,
        };
        unsafe {
            let root = CreatePopupMenu().expect("root popup menu");
            let tray_sub = CreatePopupMenu().expect("tray submenu");
            let gauge_sub = CreatePopupMenu().expect("gauge nested submenu");
            let _ = AppendMenuW(gauge_sub, MF_STRING, 777, w!("Compact Ring"));
            let _ = AppendMenuW(
                tray_sub,
                MF_POPUP,
                gauge_sub.0 as usize,
                w!("Battery Gauge Style"),
            );
            let _ = AppendMenuW(
                root,
                MF_POPUP,
                tray_sub.0 as usize,
                w!("Customize System Tray"),
            );

            let items = items_from_hmenu(root);
            assert_eq!(items.len(), 1);
            match &items[0] {
                GlassMenuItem::Submenu { label, children, .. } => {
                    assert_eq!(label, "Customize System Tray");
                    assert_eq!(children.len(), 1);
                    match &children[0] {
                        GlassMenuItem::Submenu { label, children, .. } => {
                            assert_eq!(label, "Battery Gauge Style");
                            assert_eq!(children.len(), 1);
                            match &children[0] {
                                GlassMenuItem::Action { id, label, .. } => {
                                    assert_eq!(*id, 777);
                                    assert_eq!(label, "Compact Ring");
                                }
                                other => panic!("Expected Action leaf item, got {other:?}"),
                            }
                        }
                        other => panic!("Expected level-2 Submenu, got {other:?}"),
                    }
                }
                other => panic!("Expected level-1 Submenu, got {other:?}"),
            }

            let _ = DestroyMenu(root);
        }
    }
}
