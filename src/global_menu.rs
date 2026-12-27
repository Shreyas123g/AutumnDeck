//! Universal 3-Tier Global Menu Bar Engine for AutumnDeck's Top Menu Bar.
//!
//! Dynamically mirrors the active foreground application's menus into the Top Menu Bar
//! without DLL injection (100% Windows Defender & Microsoft Store safe) and without ever
//! blocking the dock/top-bar UI thread:
//!
//! - **Tier 1 (`Win32HMenu`)**: Classic Win32 `GetMenu` / `WM_INITMENUPOPUP` / `WM_COMMAND`
//!   (instant `<1ms`, supports nested submenus, checkmarks, disabled items, shortcuts, plus
//!   native `SC_KEYMENU` fallback for opaque owner-drawn menus).
//! - **Tier 2 (`UiAutomation`)**: Bounded, pruned `IUIAutomation` `MenuBar` / `MenuItem`
//!   inspection on a dedicated background COM worker thread (Windows 11 Notepad, VS Code,
//!   Electron, Qt, WPF, Adobe Premiere/Photoshop). Displays AutumnDeck's frosted-glass
//!   dropdown right below the Top Bar when child items are readable, and cleanly falls back
//!   to opening the app's native menu popup (Option B) for owner-drawn submenus.
//! - **Tier 3 (`SmartApp`)**: Real, functional app-aware menus for modern apps that do not
//!   expose a traditional menu bar (Browsers, File Explorer, Terminals, Chat/Media apps).

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    AccessibleChildren, AccessibleObjectFromWindow, CUIAutomation, ExpandCollapseState_Expanded,
    IAccessible, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern,
    IUIAutomationTreeWalker, ToggleState_On, ROLE_SYSTEM_MENUBAR, ROLE_SYSTEM_MENUITEM,
    ROLE_SYSTEM_MENUPOPUP, ROLE_SYSTEM_SEPARATOR, UIA_ButtonControlTypeId,
    UIA_CustomControlTypeId, UIA_DataGridControlTypeId, UIA_EditControlTypeId,
    UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId, UIA_ImageControlTypeId,
    UIA_InvokePatternId, UIA_ListControlTypeId, UIA_MenuBarControlTypeId, UIA_MenuControlTypeId,
    UIA_MenuItemControlTypeId, UIA_PaneControlTypeId, UIA_ScrollBarControlTypeId,
    UIA_SelectionItemPatternId, UIA_SeparatorControlTypeId, UIA_StatusBarControlTypeId,
    UIA_TableControlTypeId, UIA_TextControlTypeId, UIA_TogglePatternId, UIA_TreeControlTypeId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F11, VK_F12,
    VK_F2, VK_F3, VK_F4, VK_F5, VK_HOME, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK,
    VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MENU, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_MUTE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetMenu, GetMenuItemCount,
    GetMenuItemInfoW, GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsMenu,
    IsWindow, IsWindowVisible,
    IsZoomed, PostMessageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, HMENU,
    MENUITEMINFOW, MFS_CHECKED, MFS_DISABLED, MFS_GRAYED, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID,
    MIIM_STATE, MIIM_STRING, MIIM_SUBMENU, SC_CLOSE, SC_KEYMENU, SC_MAXIMIZE, SC_MINIMIZE,
    SC_RESTORE, SMTO_ABORTIFHUNG, SW_RESTORE, WM_CLOSE, WM_COMMAND, WM_INITMENUPOPUP,
    WM_SYSCOMMAND,
};

use crate::glass_menu::{infer_glyph_and_destructive, GlassMenuItem, MenuGlyph};

/// Maximum number of top-level menu buttons shown beside the bold active app name.
pub const MAX_GLOBAL_MENU_ITEMS: usize = 10;

/// Official Win32 MSAA constants (`oleacc.dll` — zero DLL injection).
const OBJID_MENU_U32: u32 = 0xFFFF_FFFD; // OBJID_MENU (-3)
const STATE_SYSTEM_UNAVAILABLE_U32: u32 = 0x0000_0001;
const STATE_SYSTEM_CHECKED_U32: u32 = 0x0000_0010;

/// Which tier produced the active application's Top Bar menus.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum GlobalMenuSource {
    /// Desktop or AutumnDeck Studio itself — uses standard Files/Windows/Studio/Dock menus.
    Desktop,
    /// Tier 1: Classic Win32 `HMENU` (`GetMenu` + `WM_INITMENUPOPUP` + `WM_COMMAND`).
    Win32HMenu,
    /// Tier 1.5: Official Windows MSAA (`AccessibleObjectFromWindow(OBJID_MENU)`).
    MsaaMenu,
    /// Tier 2: Modern Windows UI Automation (`IUIAutomation` `MenuBar` / `MenuItem`).
    UiAutomation,
    /// Tier 3: Smart app-aware menus (Browsers, Explorer, Spotify, Discord, VS Code, Premiere, etc.).
    SmartApp,
}

impl GlobalMenuSource {
    pub fn badge_label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Win32HMenu => "Live Win32 Menu",
            Self::MsaaMenu => "Live MSAA Menu",
            Self::UiAutomation => "Live App Menu",
            Self::SmartApp => "Smart App Menu",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlobalMenuTopItem {
    pub label: String,
    pub index: u32,
    pub mnemonic: Option<char>,
    pub direct_cmd_id: usize,
    pub has_submenu: bool,
}

#[derive(Clone, Debug)]
pub struct GlobalMenuBarSnapshot {
    pub target_hwnd: isize,
    pub app_name: String,
    pub exe_name: String,
    pub exe_path: String,
    pub class_name: String,
    pub source: GlobalMenuSource,
    pub items: Vec<GlobalMenuTopItem>,
}

impl Default for GlobalMenuBarSnapshot {
    fn default() -> Self {
        Self {
            target_hwnd: 0,
            app_name: "Desktop".to_string(),
            exe_name: String::new(),
            exe_path: String::new(),
            class_name: String::new(),
            source: GlobalMenuSource::Desktop,
            items: Vec::new(),
        }
    }
}

/// Key chord representation for Smart App menus & accelerator-key fast execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u16,
}

impl KeyChord {
    pub const fn new(ctrl: bool, alt: bool, shift: bool, win: bool, vk: u16) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            win,
            vk,
        }
    }
}

/// Action recorded for each clickable row inside an opened Global Menu glass dropdown.
#[derive(Clone, Debug)]
pub enum MenuActionBinding {
    Win32Command(usize),
    MsaaInvoke {
        top_index: u32,
        top_label: String,
        item_path: Vec<String>,
        shortcut: Option<KeyChord>,
    },
    UiaInvoke {
        top_index: u32,
        top_label: String,
        item_path: Vec<String>,
        shortcut: Option<KeyChord>,
    },
    SendChord(KeyChord),
    WindowMinimize,
    WindowToggleMaxRestore,
    WindowClose,
    TaskView,
}

/// Result returned when the user clicks a top-level Global Menu item on the Top Bar.
#[derive(Clone, Debug)]
pub enum OpenMenuOutcome {
    /// Display AutumnDeck's frosted-glass dropdown with these items & action map (`id -> binding`).
    GlassDropdown {
        items: Vec<GlassMenuItem>,
        actions: HashMap<usize, MenuActionBinding>,
    },
    /// Top-level menu item executed directly (no submenu).
    ExecutedDirectly,
    /// Option B fallback: app's native popup menu was opened directly on the target window.
    NativePopupOpened,
    /// Nothing could be opened (window closed or menu unavailable).
    Empty,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SmartAppProfile {
    Browser { firefox_style: bool },
    Explorer,
    Terminal,
    VsCode,
    Spotify,
    Discord,
    Premiere,
    Photoshop,
    Blender,
    ChatApp,
    GenericApp,
}

/// Strips Windows `&` menu accelerators (`"&File"` -> `("File", Some('F'))`, `"A && B"` -> `("A & B", None)`).
pub fn strip_win32_mnemonic(raw: &str) -> (String, Option<char>) {
    let mut out = String::with_capacity(raw.len());
    let mut mnemonic: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if let Some(&next) = chars.peek() {
                if next == '&' {
                    chars.next();
                    out.push('&');
                } else {
                    if mnemonic.is_none() && next.is_alphanumeric() {
                        mnemonic = Some(next.to_ascii_uppercase());
                    }
                    // Consume '&' and let the next iteration push `next`
                }
            }
        } else if ch == '\r' || ch == '\n' {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    let cleaned = out.trim().to_string();
    (cleaned, mnemonic)
}

/// Normalizes a top-level menu bar button label so it fits neatly in the Top Bar.
pub fn normalize_top_menu_label(raw: &str) -> (String, Option<char>) {
    let (stripped, mn) = strip_win32_mnemonic(raw);
    let main = stripped.split('\t').next().unwrap_or(&stripped).trim();
    let trimmed = main.trim_end_matches(':').trim();
    if trimmed.is_empty() {
        return (String::new(), mn);
    }
    let count = trimmed.chars().count();
    let label = if count > 16 {
        let mut s: String = trimmed.chars().take(15).collect();
        s.push('…');
        s
    } else {
        trimmed.to_string()
    };
    (label, mn)
}

/// Returns true if a UIA MenuBar or caption button is actually Windows' built-in titlebar chrome.
pub fn is_system_menubar_name(name: &str, automation_id: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let a = automation_id.trim().to_ascii_lowercase();
    n == "system"
        || n == "system menu bar"
        || a == "systemmenubar"
        || a == "menubar_system"
        || n == "minimize"
        || n == "maximize"
        || n == "restore"
        || n == "close"
}

/// Classifies an application for Tier 3 Smart App Menus and UIA skip heuristics.
pub fn classify_smart_app_profile(exe_lower: &str, class_name: &str) -> SmartAppProfile {
    let exe = exe_lower.trim();
    if matches!(
        exe,
        "chrome.exe"
            | "msedge.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "thorium.exe"
            | "chromium.exe"
            | "helium.exe"
            | "comet.exe"
    ) {
        return SmartAppProfile::Browser {
            firefox_style: false,
        };
    }
    if matches!(
        exe,
        "firefox.exe" | "zen.exe" | "waterfox.exe" | "floorp.exe" | "librewolf.exe"
    ) {
        return SmartAppProfile::Browser {
            firefox_style: true,
        };
    }
    if exe == "explorer.exe"
        || class_name.eq_ignore_ascii_case("CabinetWClass")
        || class_name.eq_ignore_ascii_case("ExploreWClass")
    {
        return SmartAppProfile::Explorer;
    }
    if matches!(
        exe,
        "windowsterminal.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "wezterm-gui.exe"
            | "alacritty.exe"
            | "mintty.exe"
            | "kitty.exe"
            | "conemu64.exe"
            | "warp.exe"
    ) {
        return SmartAppProfile::Terminal;
    }
    if matches!(
        exe,
        "code.exe" | "code - insiders.exe" | "antigravity.exe" | "cursor.exe" | "windsurf.exe"
    ) {
        return SmartAppProfile::VsCode;
    }
    if exe == "spotify.exe" {
        return SmartAppProfile::Spotify;
    }
    if matches!(
        exe,
        "discord.exe" | "discordptb.exe" | "discordcanary.exe" | "vesktop.exe"
    ) {
        return SmartAppProfile::Discord;
    }
    if exe.contains("premiere") || exe == "afterfx.exe" || exe == "resolve.exe" {
        return SmartAppProfile::Premiere;
    }
    if exe == "photoshop.exe" || exe == "illustrator.exe" || exe == "photo.exe" {
        return SmartAppProfile::Photoshop;
    }
    if exe == "blender.exe" {
        return SmartAppProfile::Blender;
    }
    if matches!(
        exe,
        "whatsapp.exe" | "telegram.exe" | "slack.exe" | "ms-teams.exe" | "teams.exe"
    ) {
        return SmartAppProfile::ChatApp;
    }
    SmartAppProfile::GenericApp
}

/// Returns true if this app should skip deep MSAA/UIA MenuBar scanning because it never exposes a
/// standard menu bar (makes Chrome, Edge, Explorer, Terminal, Spotify, and Discord instant `0ms`).
pub fn should_skip_uia_menubar_scan(exe_lower: &str, class_name: &str) -> bool {
    match classify_smart_app_profile(exe_lower, class_name) {
        SmartAppProfile::Browser { firefox_style } => !firefox_style,
        SmartAppProfile::Explorer
        | SmartAppProfile::Terminal
        | SmartAppProfile::Spotify
        | SmartAppProfile::Discord
        | SmartAppProfile::ChatApp => true,
        // Creator / IDE apps ALWAYS try real live MSAA + UIA first, falling back to tailored menus!
        SmartAppProfile::VsCode
        | SmartAppProfile::Premiere
        | SmartAppProfile::Photoshop
        | SmartAppProfile::Blender => false,
        SmartAppProfile::GenericApp => matches!(
            exe_lower.trim(),
            "steam.exe"
                | "steamwebhelper.exe"
                | "applicationframehost.exe"
                | "systemsettings.exe"
                | "winstore.app.exe"
                | "taskmgr.exe"
                | "snippingtool.exe"
                | "screenclippinghost.exe"
        ),
    }
}

/// Parses standard shortcut text like `"Ctrl+Shift+S"`, `"Alt+F4"`, `"F5"`, `"Ctrl++"` into a `KeyChord`.
pub fn parse_shortcut_chord(raw: &str) -> Option<KeyChord> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Reject multi-chord sequences like "Ctrl+K, Ctrl+S" so we invoke via UIA instead
    if s.contains(',') || s.contains(' ') && !s.to_ascii_lowercase().contains("page ") {
        let lower = s.to_ascii_lowercase();
        if !lower.contains("ctrl+") && !lower.contains("alt+") && !lower.contains("shift+") {
            return None;
        }
        if s.contains(',') {
            return None;
        }
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut main_tok = String::new();

    // Handle trailing "++" (e.g. "Ctrl++") cleanly
    let normalized = if let Some(prefix) = s.strip_suffix("++") {
        format!("{}+PLUS", prefix)
    } else if let Some(prefix) = s.strip_suffix("+-") {
        format!("{}+MINUS", prefix)
    } else {
        s.to_string()
    };

    for part in normalized.split('+') {
        let tok = part.trim().to_ascii_lowercase();
        if tok.is_empty() {
            continue;
        }
        match tok.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "menu" => alt = true,
            "shift" => shift = true,
            "win" | "windows" | "meta" | "super" => win = true,
            _ => main_tok = tok,
        }
    }
    if main_tok.is_empty() {
        return None;
    }
    let vk: u16 = if main_tok.len() == 1 {
        let b = main_tok.as_bytes()[0];
        if b.is_ascii_alphabetic() {
            b.to_ascii_uppercase() as u16
        } else if b.is_ascii_digit() {
            b as u16
        } else if b == b'=' {
            VK_OEM_PLUS.0
        } else if b == b'-' {
            VK_OEM_MINUS.0
        } else {
            return None;
        }
    } else {
        match main_tok.as_str() {
            "plus" | "add" | "equal" | "equals" => VK_OEM_PLUS.0,
            "minus" | "subtract" => VK_OEM_MINUS.0,
            "enter" | "return" => VK_RETURN.0,
            "tab" => VK_TAB.0,
            "esc" | "escape" => VK_ESCAPE.0,
            "del" | "delete" => VK_DELETE.0,
            "left" => VK_LEFT.0,
            "right" => VK_RIGHT.0,
            "up" => VK_UP.0,
            "home" => VK_HOME.0,
            "f1" => 0x70,
            "f2" => VK_F2.0,
            "f3" => 0x72,
            "f4" => VK_F4.0,
            "f5" => VK_F5.0,
            "f6" => 0x75,
            "f7" => 0x76,
            "f8" => 0x77,
            "f9" => 0x78,
            "f10" => 0x79,
            "f11" => VK_F11.0,
            "f12" => VK_F12.0,
            _ => return None,
        }
    };
    Some(KeyChord {
        ctrl,
        alt,
        shift,
        win,
        vk,
    })
}

/// Builds Tier 3 Smart App top-level menu headers for a given profile.
pub fn smart_app_top_items(profile: SmartAppProfile) -> Vec<GlobalMenuTopItem> {
    let labels: &[&str] = match profile {
        SmartAppProfile::Browser { .. } => &["File", "Edit", "View", "History", "Window"],
        SmartAppProfile::Explorer => &["File", "Edit", "View", "Go", "Window"],
        SmartAppProfile::Terminal => &["Shell", "Edit", "View", "Window"],
        SmartAppProfile::VsCode => &["File", "Edit", "Selection", "View", "Go", "Run", "Terminal"],
        SmartAppProfile::Spotify => &["Playback", "Edit", "View", "Window"],
        SmartAppProfile::Discord => &["Navigate", "Voice", "Edit", "View", "Window"],
        SmartAppProfile::Premiere => &["File", "Edit", "Clip", "Sequence", "Markers", "Window"],
        SmartAppProfile::Photoshop => &["File", "Edit", "Image", "Layer", "Select", "View", "Window"],
        SmartAppProfile::Blender => &["File", "Edit", "Render", "View", "Window"],
        SmartAppProfile::ChatApp => &["Chat", "Edit", "View", "Window"],
        // Honest fallback: when an app exposes no real Win32/MSAA/UIA menu bar and has no
        // verified app profile (e.g. Microsoft Store, Settings, Task Manager, UWP/games),
        // only show real Window controls instead of fake File / Edit / View menus.
        SmartAppProfile::GenericApp => &["Window"],
    };
    labels
        .iter()
        .enumerate()
        .map(|(i, &lbl)| GlobalMenuTopItem {
            label: lbl.to_string(),
            index: i as u32,
            mnemonic: lbl.chars().next().map(|c| c.to_ascii_uppercase()),
            direct_cmd_id: 0,
            has_submenu: true,
        })
        .collect()
}

fn push_smart_action(
    items: &mut Vec<GlassMenuItem>,
    actions: &mut HashMap<usize, MenuActionBinding>,
    next_id: &mut usize,
    label: &str,
    shortcut: &str,
    binding: MenuActionBinding,
    glyph_override: Option<MenuGlyph>,
    destructive_override: Option<bool>,
) {
    let id = *next_id;
    *next_id += 1;
    let full_label = if shortcut.is_empty() {
        label.to_string()
    } else {
        format!("{}\t{}", label, shortcut)
    };
    let (inferred_glyph, inferred_dest) = infer_glyph_and_destructive(label);
    items.push(GlassMenuItem::Action {
        id,
        label: full_label,
        glyph: glyph_override.unwrap_or(inferred_glyph),
        checked: false,
        enabled: true,
        destructive: destructive_override.unwrap_or(inferred_dest),
    });
    actions.insert(id, binding);
}

/// Builds Tier 3 Smart App dropdown items & executable action bindings for a clicked top menu.
pub fn build_smart_app_dropdown(
    profile: SmartAppProfile,
    top_index: u32,
    is_zoomed: bool,
) -> (Vec<GlassMenuItem>, HashMap<usize, MenuActionBinding>) {
    let mut items = Vec::new();
    let mut actions = HashMap::new();
    let mut id = 100usize;
    let c = |vk: u16| MenuActionBinding::SendChord(KeyChord::new(true, false, false, false, vk));
    let cs = |vk: u16| MenuActionBinding::SendChord(KeyChord::new(true, false, true, false, vk));
    let a = |vk: u16| MenuActionBinding::SendChord(KeyChord::new(false, true, false, false, vk));
    let as_ = |vk: u16| MenuActionBinding::SendChord(KeyChord::new(false, true, true, false, vk));
    let w = |vk: u16| MenuActionBinding::SendChord(KeyChord::new(false, false, false, true, vk));
    let k = |vk: u16| MenuActionBinding::SendChord(KeyChord::new(false, false, false, false, vk));

    let push_window_menu =
        |items: &mut Vec<GlassMenuItem>, actions: &mut HashMap<usize, MenuActionBinding>, id: &mut usize| {
            push_smart_action(
                items,
                actions,
                id,
                "Minimize",
                "",
                MenuActionBinding::WindowMinimize,
                Some(MenuGlyph::Minimize),
                Some(false),
            );
            push_smart_action(
                items,
                actions,
                id,
                if is_zoomed { "Restore Size" } else { "Maximize" },
                "",
                MenuActionBinding::WindowToggleMaxRestore,
                Some(if is_zoomed {
                    MenuGlyph::Restore
                } else {
                    MenuGlyph::Maximize
                }),
                Some(false),
            );
            items.push(GlassMenuItem::Separator);
            push_smart_action(
                items,
                actions,
                id,
                "Snap Left",
                "Win+Left",
                w(VK_LEFT.0),
                Some(MenuGlyph::Monitor),
                Some(false),
            );
            push_smart_action(
                items,
                actions,
                id,
                "Snap Right",
                "Win+Right",
                w(VK_RIGHT.0),
                Some(MenuGlyph::Monitor),
                Some(false),
            );
            items.push(GlassMenuItem::Separator);
            push_smart_action(
                items,
                actions,
                id,
                "Task View",
                "Win+Tab",
                MenuActionBinding::TaskView,
                Some(MenuGlyph::Desktop),
                Some(false),
            );
        };

    match profile {
        SmartAppProfile::Browser { firefox_style } => match top_index {
            0 => {
                // File
                push_smart_action(&mut items, &mut actions, &mut id, "New Tab", "Ctrl+T", c(b'T' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "New Window", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                if firefox_style {
                    push_smart_action(&mut items, &mut actions, &mut id, "New Private Window", "Ctrl+Shift+P", cs(b'P' as u16), Some(MenuGlyph::Shield), Some(false));
                } else {
                    push_smart_action(&mut items, &mut actions, &mut id, "New Private Window", "Ctrl+Shift+N", cs(b'N' as u16), Some(MenuGlyph::Shield), Some(false));
                }
                push_smart_action(&mut items, &mut actions, &mut id, "Reopen Closed Tab", "Ctrl+Shift+T", cs(b'T' as u16), Some(MenuGlyph::Restore), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Save Page As...", "Ctrl+S", c(b'S' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Print...", "Ctrl+P", c(b'P' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Tab", "Ctrl+W", c(b'W' as u16), Some(MenuGlyph::Close), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Close Window", "Alt+F4", MenuActionBinding::WindowClose, Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Redo", "Ctrl+Y", c(b'Y' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Find in Page...", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
            }
            2 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Reload Page", "Ctrl+R", c(b'R' as u16), Some(MenuGlyph::Sync), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Hard Reload", "Ctrl+Shift+R", cs(b'R' as u16), Some(MenuGlyph::Sync), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Actual Size", "Ctrl+0", c(b'0' as u16), Some(MenuGlyph::Reset), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Full Screen", "F11", k(VK_F11.0), Some(MenuGlyph::Maximize), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Developer Tools", "F12", k(VK_F12.0), Some(MenuGlyph::Terminal), Some(false));
            }
            3 => {
                // History
                push_smart_action(&mut items, &mut actions, &mut id, "Back", "Alt+Left", a(VK_LEFT.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Forward", "Alt+Right", a(VK_RIGHT.0), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Show History", "Ctrl+H", c(b'H' as u16), Some(MenuGlyph::Clock), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Downloads", "Ctrl+J", c(b'J' as u16), Some(MenuGlyph::Folder), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Bookmarks Manager", "Ctrl+Shift+O", cs(b'O' as u16), Some(MenuGlyph::Pin), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::Explorer => match top_index {
            0 => {
                // File
                push_smart_action(&mut items, &mut actions, &mut id, "New Tab", "Ctrl+T", c(b'T' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "New Window", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "New Folder", "Ctrl+Shift+N", cs(b'N' as u16), Some(MenuGlyph::Folder), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Properties", "Alt+Enter", a(VK_RETURN.0), Some(MenuGlyph::Properties), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Tab", "Ctrl+W", c(b'W' as u16), Some(MenuGlyph::Close), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Close Window", "Alt+F4", MenuActionBinding::WindowClose, Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Redo", "Ctrl+Y", c(b'Y' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Rename", "F2", k(VK_F2.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Delete", "Del", k(VK_DELETE.0), Some(MenuGlyph::Trash), Some(true));
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
            }
            2 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Refresh", "F5", k(VK_F5.0), Some(MenuGlyph::Sync), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Focus Address Bar", "Alt+D", a(b'D' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Search Folder", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Preview Pane", "Alt+P", a(b'P' as u16), Some(MenuGlyph::Image), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Full Screen", "F11", k(VK_F11.0), Some(MenuGlyph::Maximize), Some(false));
            }
            3 => {
                // Go
                push_smart_action(&mut items, &mut actions, &mut id, "Back", "Alt+Left", a(VK_LEFT.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Forward", "Alt+Right", a(VK_RIGHT.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Enclosing Folder", "Alt+Up", a(VK_UP.0), Some(MenuGlyph::Folder), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Home", "Alt+Home", a(VK_HOME.0), Some(MenuGlyph::Desktop), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::Terminal => match top_index {
            0 => {
                // Shell
                push_smart_action(&mut items, &mut actions, &mut id, "New Tab", "Ctrl+Shift+T", cs(b'T' as u16), Some(MenuGlyph::Terminal), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Split Pane Right", "Alt+Shift++", as_(VK_OEM_PLUS.0), Some(MenuGlyph::Monitor), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Split Pane Down", "Alt+Shift+-", as_(VK_OEM_MINUS.0), Some(MenuGlyph::Monitor), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Command Palette", "Ctrl+Shift+P", cs(b'P' as u16), Some(MenuGlyph::Search), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Pane / Tab", "Ctrl+Shift+W", cs(b'W' as u16), Some(MenuGlyph::Close), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Close Window", "Alt+F4", MenuActionBinding::WindowClose, Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+Shift+C", cs(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+Shift+V", cs(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Find...", "Ctrl+Shift+F", cs(b'F' as u16), Some(MenuGlyph::Search), Some(false));
            }
            2 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Reset Zoom", "Ctrl+0", c(b'0' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Full Screen", "F11", k(VK_F11.0), Some(MenuGlyph::Maximize), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::VsCode => match top_index {
            0 => {
                // File
                push_smart_action(&mut items, &mut actions, &mut id, "New File", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "New Window", "Ctrl+Shift+N", cs(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Open File...", "Ctrl+O", c(b'O' as u16), Some(MenuGlyph::Folder), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Save", "Ctrl+S", c(b'S' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Save As...", "Ctrl+Shift+S", cs(b'S' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Editor", "Ctrl+W", c(b'W' as u16), Some(MenuGlyph::Close), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Close Window", "Alt+F4", MenuActionBinding::WindowClose, Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Redo", "Ctrl+Y", c(b'Y' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Find", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Replace", "Ctrl+H", c(b'H' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Find in Files", "Ctrl+Shift+F", cs(b'F' as u16), Some(MenuGlyph::Search), Some(false));
            }
            2 => {
                // Selection
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Add Next Occurrence", "Ctrl+D", c(b'D' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Select All Occurrences", "Ctrl+Shift+L", cs(b'L' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Move Line Up", "Alt+Up", a(VK_UP.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Move Line Down", "Alt+Down", a(VK_DOWN.0), None, Some(false));
            }
            3 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Command Palette...", "Ctrl+Shift+P", cs(b'P' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Sidebar", "Ctrl+B", c(b'B' as u16), Some(MenuGlyph::Monitor), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Explorer", "Ctrl+Shift+E", cs(b'E' as u16), Some(MenuGlyph::Folder), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Source Control", "Ctrl+Shift+G", cs(b'G' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Problems", "Ctrl+Shift+M", cs(b'M' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Full Screen", "F11", k(VK_F11.0), Some(MenuGlyph::Maximize), Some(false));
            }
            4 => {
                // Go
                push_smart_action(&mut items, &mut actions, &mut id, "Go to File...", "Ctrl+P", c(b'P' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Go to Symbol...", "Ctrl+Shift+O", cs(b'O' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Go to Line...", "Ctrl+G", c(b'G' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Go to Definition", "F12", k(VK_F12.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Back", "Alt+Left", a(VK_LEFT.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Forward", "Alt+Right", a(VK_RIGHT.0), None, Some(false));
            }
            5 => {
                // Run
                push_smart_action(&mut items, &mut actions, &mut id, "Start Debugging", "F5", k(VK_F5.0), Some(MenuGlyph::Sync), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Run Without Debugging", "Ctrl+F5", c(VK_F5.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Stop Debugging", "Shift+F5", MenuActionBinding::SendChord(KeyChord::new(false, false, true, false, VK_F5.0)), Some(MenuGlyph::Close), Some(false));
            }
            _ => {
                // Terminal
                push_smart_action(&mut items, &mut actions, &mut id, "New Terminal", "Ctrl+Shift+`", MenuActionBinding::SendChord(KeyChord::new(true, false, true, false, 0xC0)), Some(MenuGlyph::Terminal), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Panel", "Ctrl+J", c(b'J' as u16), Some(MenuGlyph::Terminal), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Run Build Task...", "Ctrl+Shift+B", cs(b'B' as u16), Some(MenuGlyph::Settings), Some(false));
            }
        },
        SmartAppProfile::Spotify => match top_index {
            0 => {
                // Playback
                push_smart_action(&mut items, &mut actions, &mut id, "Play / Pause", "Space", k(VK_MEDIA_PLAY_PAUSE.0), Some(MenuGlyph::Volume), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Next Track", "Ctrl+Right", k(VK_MEDIA_NEXT_TRACK.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Previous Track", "Ctrl+Left", k(VK_MEDIA_PREV_TRACK.0), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Shuffle", "Ctrl+S", c(b'S' as u16), Some(MenuGlyph::Sync), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Repeat", "Ctrl+R", c(b'R' as u16), Some(MenuGlyph::Sync), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Volume Up", "Ctrl+Up", c(VK_UP.0), Some(MenuGlyph::Volume), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Volume Down", "Ctrl+Down", c(VK_DOWN.0), Some(MenuGlyph::Volume), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Mute", "Ctrl+Shift+Down", k(VK_VOLUME_MUTE.0), Some(MenuGlyph::VolumeMute), Some(false));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Search Spotify", "Ctrl+K", c(b'K' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Filter Playlist", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Preferences...", "Ctrl+P", c(b'P' as u16), Some(MenuGlyph::Settings), Some(false));
            }
            2 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Back", "Alt+Left", a(VK_LEFT.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Forward", "Alt+Right", a(VK_RIGHT.0), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Reset Zoom", "Ctrl+0", c(b'0' as u16), Some(MenuGlyph::Reset), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::Discord => match top_index {
            0 => {
                // Navigate
                push_smart_action(&mut items, &mut actions, &mut id, "Quick Switcher", "Ctrl+K", c(b'K' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Search Messages", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Inbox", "Ctrl+I", c(b'I' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Previous Channel", "Alt+Up", a(VK_UP.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Next Channel", "Alt+Down", a(VK_DOWN.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Mark Server Read", "Shift+Esc", MenuActionBinding::SendChord(KeyChord::new(false, false, true, false, VK_ESCAPE.0)), Some(MenuGlyph::Check), Some(false));
            }
            1 => {
                // Voice
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Mute", "Ctrl+Shift+M", cs(b'M' as u16), Some(MenuGlyph::VolumeMute), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Deafen", "Ctrl+Shift+D", cs(b'D' as u16), Some(MenuGlyph::Volume), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Answer Call", "Ctrl+Enter", c(VK_RETURN.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Decline Call", "Esc", k(VK_ESCAPE.0), Some(MenuGlyph::Close), Some(true));
            }
            2 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
            }
            3 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Reload", "Ctrl+R", c(b'R' as u16), Some(MenuGlyph::Sync), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Reset Zoom", "Ctrl+0", c(b'0' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Full Screen", "F11", k(VK_F11.0), Some(MenuGlyph::Maximize), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::Premiere => match top_index {
            0 => {
                // File
                push_smart_action(&mut items, &mut actions, &mut id, "New Project...", "Ctrl+Alt+N", MenuActionBinding::SendChord(KeyChord::new(true, true, false, false, b'N' as u16)), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "New Sequence...", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Open Project...", "Ctrl+O", c(b'O' as u16), Some(MenuGlyph::Folder), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Save", "Ctrl+S", c(b'S' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Save As...", "Ctrl+Shift+S", cs(b'S' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Import...", "Ctrl+I", c(b'I' as u16), Some(MenuGlyph::Folder), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Export Media...", "Ctrl+M", c(b'M' as u16), Some(MenuGlyph::Sync), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Window", "Alt+F4", MenuActionBinding::WindowClose, Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Redo", "Ctrl+Shift+Z", cs(b'Z' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Find...", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
            }
            2 => {
                // Clip
                push_smart_action(&mut items, &mut actions, &mut id, "Selection Tool", "V", k(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Razor Tool", "C", k(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Add Edit (Cut)", "Ctrl+K", c(b'K' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Speed / Duration...", "Ctrl+R", c(b'R' as u16), Some(MenuGlyph::Clock), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Link / Unlink", "Ctrl+L", c(b'L' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Enable / Disable Clip", "Shift+E", MenuActionBinding::SendChord(KeyChord::new(false, false, true, false, b'E' as u16)), None, Some(false));
            }
            3 => {
                // Sequence
                push_smart_action(&mut items, &mut actions, &mut id, "Play / Stop", "Space", k(VK_SPACE.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Render Effects In to Out", "Enter", k(VK_RETURN.0), Some(MenuGlyph::Sync), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In Timeline", "=", k(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out Timeline", "-", k(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Snap in Timeline", "S", k(b'S' as u16), None, Some(false));
            }
            4 => {
                // Markers
                push_smart_action(&mut items, &mut actions, &mut id, "Add Marker", "M", k(b'M' as u16), Some(MenuGlyph::Pin), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Mark In", "I", k(b'I' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Mark Out", "O", k(b'O' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Clear In and Out", "Ctrl+Shift+X", cs(b'X' as u16), Some(MenuGlyph::Reset), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::Photoshop => match top_index {
            0 => {
                // File
                push_smart_action(&mut items, &mut actions, &mut id, "New...", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Open...", "Ctrl+O", c(b'O' as u16), Some(MenuGlyph::Folder), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Save", "Ctrl+S", c(b'S' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Save As...", "Ctrl+Shift+S", cs(b'S' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Export As...", "Ctrl+Alt+Shift+W", MenuActionBinding::SendChord(KeyChord::new(true, true, true, false, b'W' as u16)), Some(MenuGlyph::Image), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Tab", "Ctrl+W", c(b'W' as u16), Some(MenuGlyph::Close), Some(false));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Redo", "Ctrl+Shift+Z", cs(b'Z' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Free Transform", "Ctrl+T", c(b'T' as u16), Some(MenuGlyph::Sliders), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
            }
            2 => {
                // Image
                push_smart_action(&mut items, &mut actions, &mut id, "Levels...", "Ctrl+L", c(b'L' as u16), Some(MenuGlyph::Sliders), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Curves...", "Ctrl+M", c(b'M' as u16), Some(MenuGlyph::Sliders), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Hue / Saturation...", "Ctrl+U", c(b'U' as u16), Some(MenuGlyph::Palette), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Image Size...", "Ctrl+Alt+I", MenuActionBinding::SendChord(KeyChord::new(true, true, false, false, b'I' as u16)), Some(MenuGlyph::Image), Some(false));
            }
            3 => {
                // Layer
                push_smart_action(&mut items, &mut actions, &mut id, "New Layer...", "Ctrl+Shift+N", cs(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Duplicate Layer", "Ctrl+J", c(b'J' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Group Layers", "Ctrl+G", c(b'G' as u16), Some(MenuGlyph::Folder), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Merge Down", "Ctrl+E", c(b'E' as u16), None, Some(false));
            }
            4 => {
                // Select
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Deselect", "Ctrl+D", c(b'D' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Inverse Selection", "Ctrl+Shift+I", cs(b'I' as u16), None, Some(false));
            }
            5 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Fit on Screen", "Ctrl+0", c(b'0' as u16), Some(MenuGlyph::Maximize), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "100% Actual Pixels", "Ctrl+1", c(b'1' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Rulers", "Ctrl+R", c(b'R' as u16), None, Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::Blender => match top_index {
            0 => {
                // File
                push_smart_action(&mut items, &mut actions, &mut id, "New Scene", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Open...", "Ctrl+O", c(b'O' as u16), Some(MenuGlyph::Folder), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Save", "Ctrl+S", c(b'S' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Save As...", "Ctrl+Shift+S", cs(b'S' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Quit Blender", "Ctrl+Q", c(b'Q' as u16), Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Redo", "Ctrl+Shift+Z", cs(b'Z' as u16), None, Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Menu Search...", "F3", k(VK_F3.0), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Rename Active Item", "F2", k(VK_F2.0), None, Some(false));
            }
            2 => {
                // Render
                push_smart_action(&mut items, &mut actions, &mut id, "Render Image", "F12", k(VK_F12.0), Some(MenuGlyph::Image), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Render Animation", "Ctrl+F12", c(VK_F12.0), Some(MenuGlyph::Sync), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "View Render", "F11", k(VK_F11.0), Some(MenuGlyph::Monitor), Some(false));
            }
            3 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle X-Ray", "Alt+Z", a(b'Z' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Maximize Area", "Ctrl+Space", c(VK_SPACE.0), Some(MenuGlyph::Maximize), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Toolbar", "T", k(b'T' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Toggle Sidebar", "N", k(b'N' as u16), None, Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::ChatApp => match top_index {
            0 => {
                // Chat
                push_smart_action(&mut items, &mut actions, &mut id, "New Chat", "Ctrl+N", c(b'N' as u16), Some(MenuGlyph::NewWindow), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Search Chats", "Ctrl+F", c(b'F' as u16), Some(MenuGlyph::Search), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Quick Jump", "Ctrl+K", c(b'K' as u16), Some(MenuGlyph::Search), Some(false));
                items.push(GlassMenuItem::Separator);
                push_smart_action(&mut items, &mut actions, &mut id, "Close Window", "Alt+F4", MenuActionBinding::WindowClose, Some(MenuGlyph::Close), Some(true));
            }
            1 => {
                // Edit
                push_smart_action(&mut items, &mut actions, &mut id, "Undo", "Ctrl+Z", c(b'Z' as u16), Some(MenuGlyph::Reset), Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Cut", "Ctrl+X", c(b'X' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Copy", "Ctrl+C", c(b'C' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Paste", "Ctrl+V", c(b'V' as u16), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Select All", "Ctrl+A", c(b'A' as u16), None, Some(false));
            }
            2 => {
                // View
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom In", "Ctrl++", c(VK_OEM_PLUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Zoom Out", "Ctrl+-", c(VK_OEM_MINUS.0), None, Some(false));
                push_smart_action(&mut items, &mut actions, &mut id, "Reset Zoom", "Ctrl+0", c(b'0' as u16), Some(MenuGlyph::Reset), Some(false));
            }
            _ => push_window_menu(&mut items, &mut actions, &mut id),
        },
        SmartAppProfile::GenericApp => {
            push_window_menu(&mut items, &mut actions, &mut id);
            items.push(GlassMenuItem::Separator);
            push_smart_action(
                &mut items,
                &mut actions,
                &mut id,
                "Close Window",
                "Alt+F4",
                MenuActionBinding::WindowClose,
                Some(MenuGlyph::Close),
                Some(true),
            );
        }
    }
    (items, actions)
}

// ================================================================================================
// Tier 1 — Classic Win32 HMENU Inspection & Execution
// ================================================================================================

unsafe fn read_win32_top_menu_bar(hwnd: HWND) -> Option<Vec<GlobalMenuTopItem>> {
    if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
        return None;
    }
    let hmenu = GetMenu(hwnd);
    if hmenu.0.is_null() || !IsMenu(hmenu).as_bool() {
        return None;
    }
    let count = GetMenuItemCount(Some(hmenu)).max(0) as u32;
    if count == 0 {
        return None;
    }
    let mut items = Vec::with_capacity(count.min(MAX_GLOBAL_MENU_ITEMS as u32) as usize);
    for pos in 0..count {
        if items.len() >= MAX_GLOBAL_MENU_ITEMS {
            break;
        }
        let mut tbuf = [0u16; 128];
        let mut mii = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING,
            dwTypeData: windows::core::PWSTR(tbuf.as_mut_ptr()),
            cch: tbuf.len() as u32,
            ..Default::default()
        };
        if GetMenuItemInfoW(hmenu, pos, true, &mut mii).is_err() {
            continue;
        }
        if (mii.fType.0 & MFT_SEPARATOR.0) != 0 {
            continue;
        }
        let end = tbuf.iter().position(|&c| c == 0).unwrap_or(0);
        let raw = String::from_utf16_lossy(&tbuf[..end]);
        let (label, mnemonic) = normalize_top_menu_label(&raw);
        if label.is_empty() {
            continue;
        }
        items.push(GlobalMenuTopItem {
            label,
            index: pos,
            mnemonic,
            direct_cmd_id: if mii.hSubMenu.0.is_null() {
                mii.wID as usize
            } else {
                0
            },
            has_submenu: !mii.hSubMenu.0.is_null(),
        });
    }
    if items.is_empty() {
        None
    } else {
        Some(items)
    }
}

unsafe fn read_win32_submenu_recursive(
    hwnd: HWND,
    hmenu: HMENU,
    depth: u8,
    actions: &mut HashMap<usize, MenuActionBinding>,
    next_id: &mut usize,
) -> Vec<GlassMenuItem> {
    if hmenu.0.is_null() || !IsMenu(hmenu).as_bool() || depth > 3 {
        return Vec::new();
    }
    let count = GetMenuItemCount(Some(hmenu)).clamp(0, 72) as u32;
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
        let raw = String::from_utf16_lossy(&tbuf[..end]);
        let (label, _) = strip_win32_mnemonic(&raw);
        if label.is_empty() {
            continue;
        }
        let checked = (mii.fState.0 & MFS_CHECKED.0) != 0;
        let disabled = (mii.fState.0 & (MFS_GRAYED.0 | MFS_DISABLED.0)) != 0;
        let main_for_glyph = label.split('\t').next().unwrap_or(&label);
        let (glyph, destructive) = infer_glyph_and_destructive(main_for_glyph);
        if !mii.hSubMenu.0.is_null() {
            // Wake dynamic Win32 nested submenus (recent files, encoding lists, etc.)
            let _ = SendMessageTimeoutW(
                hwnd,
                WM_INITMENUPOPUP,
                WPARAM(mii.hSubMenu.0 as usize),
                LPARAM(pos as isize),
                SMTO_ABORTIFHUNG,
                75,
                None,
            );
            let children =
                read_win32_submenu_recursive(hwnd, mii.hSubMenu, depth + 1, actions, next_id);
            if !children.is_empty() {
                out.push(GlassMenuItem::Submenu {
                    label: main_for_glyph.to_string(),
                    glyph,
                    children,
                });
            }
        } else if disabled && mii.wID == 0 {
            out.push(GlassMenuItem::Header(main_for_glyph.to_string()));
        } else {
            let bind_id = *next_id;
            *next_id += 1;
            actions.insert(bind_id, MenuActionBinding::Win32Command(mii.wID as usize));
            out.push(GlassMenuItem::Action {
                id: bind_id,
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

// ================================================================================================
// Tier 1.5 — Official Windows MSAA (`AccessibleObjectFromWindow(OBJID_MENU)`, Zero DLL Injection)
// ================================================================================================

unsafe fn msaa_variant_as_i32(v: &VARIANT) -> Option<i32> {
    i32::try_from(v).ok()
}

unsafe fn msaa_variant_as_accessible(parent: &IAccessible, v: &VARIANT) -> Option<(IAccessible, VARIANT)> {
    // 1. Child returned directly as an IDispatch (VT_DISPATCH)
    if let Ok(disp) = IDispatch::try_from(v) {
        if let Ok(acc) = disp.cast::<IAccessible>() {
            return Some((acc, VARIANT::from(0i32)));
        }
    }
    // 2. Child returned as an integer child ID (VT_I4 > 0): try get_accChild for full IAccessible
    if let Some(cid) = msaa_variant_as_i32(v) {
        if cid > 0 {
            if let Ok(disp) = parent.get_accChild(v) {
                if let Ok(acc) = disp.cast::<IAccessible>() {
                    return Some((acc, VARIANT::from(0i32)));
                }
            }
            return Some((parent.clone(), VARIANT::from(cid)));
        }
    }
    None
}

unsafe fn msaa_get_window_menubar(hwnd: HWND) -> Option<IAccessible> {
    if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
        return None;
    }
    let mut raw: *mut c_void = std::ptr::null_mut();
    if AccessibleObjectFromWindow(hwnd, OBJID_MENU_U32, &IAccessible::IID, &mut raw).is_err()
        || raw.is_null()
    {
        return None;
    }
    let acc = IAccessible::from_raw(raw);
    let self_v = VARIANT::from(0i32);
    let role = acc
        .get_accRole(&self_v)
        .ok()
        .and_then(|v| msaa_variant_as_i32(&v))
        .unwrap_or(0) as u32;
    if role != ROLE_SYSTEM_MENUBAR && role != ROLE_SYSTEM_MENUPOPUP && role != 0 {
        return None;
    }
    Some(acc)
}

unsafe fn msaa_fetch_children(acc: &IAccessible, max_items: usize) -> Vec<VARIANT> {
    let count = acc.accChildCount().unwrap_or(0).clamp(0, max_items as i32) as usize;
    if count == 0 {
        return Vec::new();
    }
    let mut vars = vec![VARIANT::default(); count];
    let mut obtained = 0i32;
    if AccessibleChildren(acc, 0, &mut vars, &mut obtained).is_ok() && obtained > 0 {
        vars.truncate(obtained as usize);
        vars
    } else {
        // Fallback: simple 1..=count child IDs when AccessibleChildren isn't implemented
        (1..=count as i32).map(VARIANT::from).collect()
    }
}

/// Reads top-level menu bar headers via official Windows MSAA (`OBJID_MENU`).
/// Fast (~2-8ms) and covers Adobe Premiere/Photoshop, MFC, Qt, and custom Win32 menu bars even
/// when `GetMenu(hwnd)` returns null.
unsafe fn read_msaa_top_menu_bar(hwnd: HWND) -> Option<Vec<GlobalMenuTopItem>> {
    let bar = msaa_get_window_menubar(hwnd)?;
    let bar_name = bar
        .get_accName(&VARIANT::from(0i32))
        .map(|b| b.to_string())
        .unwrap_or_default();
    if is_system_menubar_name(&bar_name, "") {
        return None;
    }
    let children = msaa_fetch_children(&bar, MAX_GLOBAL_MENU_ITEMS * 2);
    let mut out = Vec::new();
    for (idx, child_v) in children.iter().enumerate() {
        if out.len() >= MAX_GLOBAL_MENU_ITEMS {
            break;
        }
        let Some((acc, target_v)) = msaa_variant_as_accessible(&bar, child_v) else {
            continue;
        };
        let role = acc
            .get_accRole(&target_v)
            .ok()
            .and_then(|v| msaa_variant_as_i32(&v))
            .unwrap_or(0) as u32;
        if role != 0 && role != ROLE_SYSTEM_MENUITEM && role != ROLE_SYSTEM_MENUPOPUP {
            continue;
        }
        let raw_name = acc
            .get_accName(&target_v)
            .map(|b| b.to_string())
            .unwrap_or_default();
        if is_system_menubar_name(&raw_name, "") {
            continue;
        }
        let (label, mut mn) = normalize_top_menu_label(&raw_name);
        if label.is_empty() {
            continue;
        }
        if mn.is_none() {
            if let Ok(sc) = acc.get_accKeyboardShortcut(&target_v) {
                let s = sc.to_string();
                mn = s
                    .chars()
                    .rev()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_ascii_uppercase());
            }
        }
        out.push(GlobalMenuTopItem {
            label,
            index: idx as u32,
            mnemonic: mn,
            direct_cmd_id: 0,
            has_submenu: true,
        });
    }
    if out.len() >= 2 {
        Some(out)
    } else {
        None
    }
}

unsafe fn read_msaa_submenu_recursive(
    container: &IAccessible,
    top_index: u32,
    top_label: &str,
    path_prefix: &[String],
    depth: u8,
    actions: &mut HashMap<usize, MenuActionBinding>,
    next_id: &mut usize,
) -> Vec<GlassMenuItem> {
    if depth > 2 {
        return Vec::new();
    }
    let children = msaa_fetch_children(container, 64);
    let mut out = Vec::new();
    for child_v in &children {
        let Some((acc, target_v)) = msaa_variant_as_accessible(container, child_v) else {
            continue;
        };
        let role = acc
            .get_accRole(&target_v)
            .ok()
            .and_then(|v| msaa_variant_as_i32(&v))
            .unwrap_or(0) as u32;
        if role == ROLE_SYSTEM_SEPARATOR {
            if !matches!(out.last(), None | Some(GlassMenuItem::Separator)) {
                out.push(GlassMenuItem::Separator);
            }
            continue;
        }
        // Unwrap intermediate MenuPopup container
        if role == ROLE_SYSTEM_MENUPOPUP && target_v == VARIANT::from(0i32) && out.is_empty() {
            let inner = read_msaa_submenu_recursive(
                &acc,
                top_index,
                top_label,
                path_prefix,
                depth,
                actions,
                next_id,
            );
            if !inner.is_empty() {
                return inner;
            }
            continue;
        }
        let raw_name = acc
            .get_accName(&target_v)
            .map(|b| b.to_string())
            .unwrap_or_default();
        let (clean, _) = strip_win32_mnemonic(&raw_name);
        let main_lbl = clean.split('\t').next().unwrap_or(&clean).trim().to_string();
        if main_lbl.is_empty() {
            continue;
        }
        let kb = acc
            .get_accKeyboardShortcut(&target_v)
            .map(|b| b.to_string())
            .unwrap_or_default();
        let kb_trim = kb.trim();
        let display_label = if !kb_trim.is_empty()
            && !clean.contains('\t')
            && !kb_trim.eq_ignore_ascii_case("alt")
            && kb_trim.len() >= 2
        {
            format!("{}\t{}", main_lbl, kb_trim)
        } else {
            clean.clone()
        };
        let state = acc
            .get_accState(&target_v)
            .ok()
            .and_then(|v| msaa_variant_as_i32(&v))
            .unwrap_or(0) as u32;
        let disabled = (state & STATE_SYSTEM_UNAVAILABLE_U32) != 0;
        let checked = (state & STATE_SYSTEM_CHECKED_U32) != 0;
        let (glyph, destructive) = infer_glyph_and_destructive(&main_lbl);

        let mut cur_path = path_prefix.to_vec();
        cur_path.push(main_lbl.clone());

        let nested = if target_v == VARIANT::from(0i32) && acc.accChildCount().unwrap_or(0) > 0 {
            read_msaa_submenu_recursive(
                &acc,
                top_index,
                top_label,
                &cur_path,
                depth + 1,
                actions,
                next_id,
            )
        } else {
            Vec::new()
        };

        if !nested.is_empty() {
            out.push(GlassMenuItem::Submenu {
                label: main_lbl,
                glyph,
                children: nested,
            });
        } else {
            let bind_id = *next_id;
            *next_id += 1;
            let parsed_sc = if let Some((_, sc)) = clean.split_once('\t') {
                parse_shortcut_chord(sc)
            } else if !kb_trim.is_empty() && kb_trim.contains('+') {
                parse_shortcut_chord(kb_trim)
            } else {
                None
            };
            actions.insert(
                bind_id,
                MenuActionBinding::MsaaInvoke {
                    top_index,
                    top_label: top_label.to_string(),
                    item_path: cur_path,
                    shortcut: parsed_sc,
                },
            );
            out.push(GlassMenuItem::Action {
                id: bind_id,
                label: display_label,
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

unsafe fn open_msaa_top_menu(
    hwnd: HWND,
    top_index: u32,
    top_label: &str,
    mnemonic: Option<char>,
) -> OpenMenuOutcome {
    let Some(bar) = msaa_get_window_menubar(hwnd) else {
        return OpenMenuOutcome::Empty;
    };
    let children = msaa_fetch_children(&bar, MAX_GLOBAL_MENU_ITEMS * 2);
    let mut chosen: Option<(IAccessible, VARIANT)> = None;
    for (idx, child_v) in children.iter().enumerate() {
        let Some((acc, target_v)) = msaa_variant_as_accessible(&bar, child_v) else {
            continue;
        };
        let raw_name = acc
            .get_accName(&target_v)
            .map(|b| b.to_string())
            .unwrap_or_default();
        let (lbl, _) = normalize_top_menu_label(&raw_name);
        if idx as u32 == top_index && lbl.eq_ignore_ascii_case(top_label) {
            chosen = Some((acc, target_v));
            break;
        }
        if chosen.is_none() && lbl.eq_ignore_ascii_case(top_label) {
            chosen = Some((acc, target_v));
        }
    }
    let Some((top_acc, top_v)) = chosen else {
        return OpenMenuOutcome::Empty;
    };

    // 1. Eager MSAA submenu read (zero native flash!)
    if top_v == VARIANT::from(0i32) && top_acc.accChildCount().unwrap_or(0) > 0 {
        let mut actions = HashMap::new();
        let mut next_id = 100usize;
        let items = read_msaa_submenu_recursive(
            &top_acc,
            top_index,
            top_label,
            &[],
            0,
            &mut actions,
            &mut next_id,
        );
        if !items.is_empty() {
            return OpenMenuOutcome::GlassDropdown { items, actions };
        }
    }

    // 2. Option B native fallback for owner-drawn/lazy MSAA menu bars (Adobe Premiere/Photoshop):
    // Focus target window and trigger its native dropdown cleanly via accDoDefaultAction or SC_KEYMENU.
    let _ = restore_focus_to_target(hwnd);
    if top_acc.accDoDefaultAction(&top_v).is_ok() {
        return OpenMenuOutcome::NativePopupOpened;
    }
    let mn = mnemonic
        .or_else(|| top_label.chars().next().map(|c| c.to_ascii_uppercase()))
        .unwrap_or('F');
    let _ = PostMessageW(
        Some(hwnd),
        WM_SYSCOMMAND,
        WPARAM(SC_KEYMENU as usize),
        LPARAM(mn as isize),
    );
    OpenMenuOutcome::NativePopupOpened
}

unsafe fn invoke_msaa_item_path(
    hwnd: HWND,
    top_index: u32,
    top_label: &str,
    item_path: &[String],
) -> bool {
    if item_path.is_empty() {
        return false;
    }
    let _ = restore_focus_to_target(hwnd);
    let Some(bar) = msaa_get_window_menubar(hwnd) else {
        return false;
    };
    let children = msaa_fetch_children(&bar, MAX_GLOBAL_MENU_ITEMS * 2);
    let mut cur_acc: Option<IAccessible> = None;
    for (idx, child_v) in children.iter().enumerate() {
        let Some((acc, target_v)) = msaa_variant_as_accessible(&bar, child_v) else {
            continue;
        };
        let raw_name = acc
            .get_accName(&target_v)
            .map(|b| b.to_string())
            .unwrap_or_default();
        let (lbl, _) = normalize_top_menu_label(&raw_name);
        if (idx as u32 == top_index || cur_acc.is_none())
            && lbl.eq_ignore_ascii_case(top_label)
            && target_v == VARIANT::from(0i32)
        {
            cur_acc = Some(acc);
            if idx as u32 == top_index {
                break;
            }
        }
    }
    let mut container = match cur_acc {
        Some(a) => a,
        None => return false,
    };
    for (seg_idx, wanted) in item_path.iter().enumerate() {
        let mut kids = msaa_fetch_children(&container, 64);
        // Unwrap single MenuPopup wrapper if present
        if kids.len() == 1 {
            if let Some((wrap_acc, wrap_v)) = msaa_variant_as_accessible(&container, &kids[0]) {
                let role = wrap_acc
                    .get_accRole(&wrap_v)
                    .ok()
                    .and_then(|v| msaa_variant_as_i32(&v))
                    .unwrap_or(0) as u32;
                if role == ROLE_SYSTEM_MENUPOPUP && wrap_v == VARIANT::from(0i32) {
                    container = wrap_acc;
                    kids = msaa_fetch_children(&container, 64);
                }
            }
        }
        let mut matched: Option<(IAccessible, VARIANT)> = None;
        for child_v in &kids {
            let Some((acc, target_v)) = msaa_variant_as_accessible(&container, child_v) else {
                continue;
            };
            let raw_name = acc
                .get_accName(&target_v)
                .map(|b| b.to_string())
                .unwrap_or_default();
            let (clean, _) = strip_win32_mnemonic(&raw_name);
            let main_lbl = clean.split('\t').next().unwrap_or(&clean).trim();
            if main_lbl.eq_ignore_ascii_case(wanted) {
                matched = Some((acc, target_v));
                break;
            }
        }
        let Some((acc, target_v)) = matched else {
            return false;
        };
        if seg_idx + 1 == item_path.len() {
            return acc.accDoDefaultAction(&target_v).is_ok();
        }
        if target_v != VARIANT::from(0i32) {
            return false;
        }
        container = acc;
    }
    false
}

// ================================================================================================
// Tier 2 — Bounded Pruned UI Automation (`IUIAutomation`) Inspection & Execution
// ================================================================================================

/// Pure spatial filter for top-strip UIA MenuBar scanning (`y <= window.top + strip_h`).
/// Keeps containers that begin inside or span across the top strip (such as Electron's `Document`),
/// while pruning subtrees whose entire rectangle lies strictly below the top strip.
pub fn uia_rect_below_top_strip(win_top: i32, elem_top: i32, elem_bottom: i32, strip_h: i32) -> bool {
    elem_bottom > elem_top && elem_top > win_top.saturating_add(strip_h)
}

unsafe fn uia_should_prune_subtree(ct: i32) -> bool {
    ct == UIA_EditControlTypeId.0
        || ct == UIA_ListControlTypeId.0
        || ct == UIA_TableControlTypeId.0
        || ct == UIA_TreeControlTypeId.0
        || ct == UIA_DataGridControlTypeId.0
        || ct == UIA_ScrollBarControlTypeId.0
        || ct == UIA_StatusBarControlTypeId.0
        || ct == UIA_TextControlTypeId.0
        || ct == UIA_ImageControlTypeId.0
}

/// Bounded top-strip BFS using `ControlViewWalker` to locate the active application's real
/// `MenuBar`. Spatially prunes subtrees below `window.top + 160px` so deeply nested Electron /
/// VS Code / Antigravity / WinUI / Qt / WPF / Adobe apps (depth 8–15) resolve their REAL menu
/// bar in milliseconds without walking editor, sidebar, or document bodies.
unsafe fn find_uia_app_menubar(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    hwnd: HWND,
    budget_ms: u64,
) -> Option<(IUIAutomationElement, Vec<GlobalMenuTopItem>)> {
    if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
        return None;
    }
    let mut win_rect = RECT::default();
    let has_win_rect = GetWindowRect(hwnd, &mut win_rect).is_ok() && win_rect.bottom > win_rect.top;
    let top_strip_h = 160i32;

    let root = uia.ElementFromHandle(hwnd).ok()?;
    let deadline = Instant::now() + Duration::from_millis(budget_ms);
    let mut queue: VecDeque<(IUIAutomationElement, u8)> = VecDeque::with_capacity(96);
    queue.push_back((root, 0));
    let mut visited = 0usize;
    const MAX_NODES: usize = 700;
    const MAX_DEPTH: u8 = 16;

    while let Some((node, depth)) = queue.pop_front() {
        if visited >= MAX_NODES || Instant::now() >= deadline {
            break;
        }
        visited += 1;

        let ct = node.CurrentControlType().map(|c| c.0).unwrap_or(0);
        if ct == UIA_MenuBarControlTypeId.0 {
            let mb_name = node
                .CurrentName()
                .map(|b| b.to_string())
                .unwrap_or_default();
            let mb_aid = node
                .CurrentAutomationId()
                .map(|b| b.to_string())
                .unwrap_or_default();
            if !is_system_menubar_name(&mb_name, &mb_aid) {
                let items = read_uia_menubar_top_items(walker, &node);
                if items.len() >= 2 {
                    return Some((node, items));
                }
            }
            continue;
        }

        if depth >= MAX_DEPTH || (depth > 0 && uia_should_prune_subtree(ct)) {
            continue;
        }

        // Spatial top-strip pruning: once inside the window tree, skip any branch located
        // strictly below the top titlebar/menubar strip (editor panes, trees, chat bodies, etc.).
        if has_win_rect && depth >= 2 {
            if let Ok(br) = node.CurrentBoundingRectangle() {
                if uia_rect_below_top_strip(win_rect.top, br.top, br.bottom, top_strip_h) {
                    continue;
                }
            }
        }

        let mut child_res = walker.GetFirstChildElement(&node);
        let mut sibling_cap = 0usize;
        while let Ok(child) = child_res {
            sibling_cap += 1;
            if sibling_cap > 64 || Instant::now() >= deadline {
                break;
            }
            let next_res = walker.GetNextSiblingElement(&child);
            queue.push_back((child, depth + 1));
            child_res = next_res;
        }
    }
    None
}

unsafe fn collect_uia_menubar_elements(
    walker: &IUIAutomationTreeWalker,
    container: &IUIAutomationElement,
    allow_buttons: bool,
    depth: u8,
    out: &mut Vec<IUIAutomationElement>,
) {
    if depth > 2 || out.len() >= MAX_GLOBAL_MENU_ITEMS * 2 {
        return;
    }
    let mut child_res = walker.GetFirstChildElement(container);
    let mut cap = 0usize;
    while let Ok(child) = child_res {
        let next_res = walker.GetNextSiblingElement(&child);
        cap += 1;
        if cap > 48 || out.len() >= MAX_GLOBAL_MENU_ITEMS * 2 {
            break;
        }
        let ct = child.CurrentControlType().map(|c| c.0).unwrap_or(0);
        if ct == UIA_MenuItemControlTypeId.0
            || (allow_buttons && ct == UIA_ButtonControlTypeId.0)
        {
            out.push(child);
        } else if depth < 2
            && (ct == UIA_GroupControlTypeId.0
                || ct == UIA_CustomControlTypeId.0
                || ct == UIA_PaneControlTypeId.0)
        {
            collect_uia_menubar_elements(walker, &child, allow_buttons, depth + 1, out);
        }
        child_res = next_res;
    }
}

unsafe fn read_uia_menubar_top_items(
    walker: &IUIAutomationTreeWalker,
    menubar: &IUIAutomationElement,
) -> Vec<GlobalMenuTopItem> {
    let mut elems = Vec::new();
    collect_uia_menubar_elements(walker, menubar, false, 0, &mut elems);
    if elems.is_empty() {
        collect_uia_menubar_elements(walker, menubar, true, 0, &mut elems);
    }

    let mut out = Vec::new();
    for (idx, child) in elems.into_iter().enumerate() {
        if out.len() >= MAX_GLOBAL_MENU_ITEMS {
            break;
        }
        let raw_name = child
            .CurrentName()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let raw_aid = child
            .CurrentAutomationId()
            .map(|b| b.to_string())
            .unwrap_or_default();
        if is_system_menubar_name(&raw_name, &raw_aid) {
            continue;
        }
        let (label, mut mn) = normalize_top_menu_label(&raw_name);
        if mn.is_none() {
            if let Ok(ak) = child.CurrentAccessKey() {
                let s = ak.to_string();
                mn = s
                    .chars()
                    .rev()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_ascii_uppercase());
            }
        }
        if !label.is_empty() {
            out.push(GlobalMenuTopItem {
                label,
                index: idx as u32,
                mnemonic: mn,
                direct_cmd_id: 0,
                has_submenu: true,
            });
        }
    }
    out
}

unsafe fn find_uia_top_menuitem(
    walker: &IUIAutomationTreeWalker,
    menubar: &IUIAutomationElement,
    target_index: u32,
    target_label: &str,
) -> Option<IUIAutomationElement> {
    let mut elems = Vec::new();
    collect_uia_menubar_elements(walker, menubar, false, 0, &mut elems);
    if elems.is_empty() {
        collect_uia_menubar_elements(walker, menubar, true, 0, &mut elems);
    }
    let mut label_match: Option<IUIAutomationElement> = None;
    for (idx, child) in elems.into_iter().enumerate() {
        let raw_name = child
            .CurrentName()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let (lbl, _) = normalize_top_menu_label(&raw_name);
        if idx as u32 == target_index && lbl.eq_ignore_ascii_case(target_label) {
            return Some(child);
        }
        if label_match.is_none() && lbl.eq_ignore_ascii_case(target_label) {
            label_match = Some(child);
        }
    }
    label_match
}

unsafe fn read_uia_menu_children(
    walker: &IUIAutomationTreeWalker,
    container: &IUIAutomationElement,
    top_index: u32,
    top_label: &str,
    path_prefix: &[String],
    depth: u8,
    actions: &mut HashMap<usize, MenuActionBinding>,
    next_id: &mut usize,
) -> Vec<GlassMenuItem> {
    if depth > 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut child_res = walker.GetFirstChildElement(container);
    let mut cap = 0usize;
    while let Ok(child) = child_res {
        let next_res = walker.GetNextSiblingElement(&child);
        cap += 1;
        if cap > 64 {
            break;
        }
        let ct = child.CurrentControlType().map(|c| c.0).unwrap_or(0);
        if ct == UIA_SeparatorControlTypeId.0 {
            if !matches!(out.last(), None | Some(GlassMenuItem::Separator)) {
                out.push(GlassMenuItem::Separator);
            }
            child_res = next_res;
            continue;
        }
        // Some WinUI / Qt / Electron popups wrap items inside an intermediate Menu or Group container
        if ct == UIA_MenuControlTypeId.0 && out.is_empty() {
            let inner = read_uia_menu_children(
                walker,
                &child,
                top_index,
                top_label,
                path_prefix,
                depth,
                actions,
                next_id,
            );
            if !inner.is_empty() {
                return inner;
            }
            child_res = next_res;
            continue;
        }
        if ct != UIA_MenuItemControlTypeId.0 {
            child_res = next_res;
            continue;
        }
        let raw_name = child
            .CurrentName()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let (clean_name, _) = strip_win32_mnemonic(&raw_name);
        let main_lbl = clean_name.split('\t').next().unwrap_or(&clean_name).trim().to_string();
        if main_lbl.is_empty() {
            child_res = next_res;
            continue;
        }
        let accel = child
            .CurrentAcceleratorKey()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let accel_trim = accel.trim();
        let display_label = if !accel_trim.is_empty() && !clean_name.contains('\t') {
            format!("{}\t{}", main_lbl, accel_trim)
        } else {
            clean_name.clone()
        };
        let enabled = child.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
        let checked = child
            .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            .ok()
            .and_then(|t| t.CurrentToggleState().ok())
            .is_some_and(|st| st == ToggleState_On);
        let (glyph, destructive) = infer_glyph_and_destructive(&main_lbl);

        let mut cur_path = path_prefix.to_vec();
        cur_path.push(main_lbl.clone());

        // Check whether this MenuItem already exposes nested child MenuItems
        let nested = read_uia_menu_children(
            walker,
            &child,
            top_index,
            top_label,
            &cur_path,
            depth + 1,
            actions,
            next_id,
        );
        if !nested.is_empty() {
            out.push(GlassMenuItem::Submenu {
                label: main_lbl,
                glyph,
                children: nested,
            });
        } else {
            let bind_id = *next_id;
            *next_id += 1;
            let parsed_sc = if !accel_trim.is_empty() {
                parse_shortcut_chord(accel_trim)
            } else if let Some((_, sc)) = clean_name.split_once('\t') {
                parse_shortcut_chord(sc)
            } else {
                None
            };
            actions.insert(
                bind_id,
                MenuActionBinding::UiaInvoke {
                    top_index,
                    top_label: top_label.to_string(),
                    item_path: cur_path,
                    shortcut: parsed_sc,
                },
            );
            out.push(GlassMenuItem::Action {
                id: bind_id,
                label: display_label,
                glyph: if checked { MenuGlyph::Check } else { glyph },
                checked,
                enabled,
                destructive: destructive && enabled,
            });
        }
        child_res = next_res;
    }
    while matches!(out.last(), Some(GlassMenuItem::Separator)) {
        out.pop();
    }
    out
}

/// Finds a newly opened `Menu` popup belonging to `target_pid` (WinUI 3 `MenuFlyout` and
/// Electron/Qt popups often mount as a top-level popup window or a child `Popup` of `hwnd`).
unsafe fn find_open_popup_menu_for_pid(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    hwnd: HWND,
    target_pid: u32,
) -> Option<IUIAutomationElement> {
    // 1. Check Menu popup descendants of `hwnd` (WinUI 3 PopupHost / XAML Island / Electron DOM)
    if let Ok(root) = uia.ElementFromHandle(hwnd) {
        let deadline = Instant::now() + Duration::from_millis(120);
        let mut q: VecDeque<(IUIAutomationElement, u8)> = VecDeque::new();
        q.push_back((root, 0));
        let mut visited = 0usize;
        while let Some((node, d)) = q.pop_front() {
            visited += 1;
            if visited > 460 || Instant::now() >= deadline {
                break;
            }
            let ct = node.CurrentControlType().map(|c| c.0).unwrap_or(0);
            if ct == UIA_MenuControlTypeId.0 {
                if !node.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                    return Some(node);
                }
                continue;
            }
            if d >= 14 || (d > 0 && uia_should_prune_subtree(ct)) {
                continue;
            }
            let mut ch = walker.GetFirstChildElement(&node);
            let mut c = 0usize;
            while let Ok(child) = ch {
                c += 1;
                if c > 48 || Instant::now() >= deadline {
                    break;
                }
                let nx = walker.GetNextSiblingElement(&child);
                q.push_back((child, d + 1));
                ch = nx;
            }
        }
    }

    // 2. Check visible popup windows owned by `target_pid` (Electron / Qt / Win32 `#32768`)
    struct EnumCtx {
        pid: u32,
        main_hwnd: isize,
        candidates: Vec<HWND>,
    }
    unsafe extern "system" fn enum_cb(hw: HWND, lp: LPARAM) -> windows::core::BOOL {
        crate::diagnostics::guard_ffi(
            "global_menu::enum_cb",
            || windows::core::BOOL(1),
            || {
                let ctx = &mut *(lp.0 as *mut EnumCtx);
                if hw.0 as isize == ctx.main_hwnd || !IsWindowVisible(hw).as_bool() {
                    return windows::core::BOOL(1);
                }
                let mut p = 0u32;
                let _ = GetWindowThreadProcessId(hw, Some(&mut p));
                if p == ctx.pid && ctx.candidates.len() < 8 {
                    ctx.candidates.push(hw);
                }
                windows::core::BOOL(1)
            },
        )
    }
    let mut ctx = EnumCtx {
        pid: target_pid,
        main_hwnd: hwnd.0 as isize,
        candidates: Vec::new(),
    };
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut EnumCtx as isize));
    for cand in ctx.candidates {
        if let Ok(el) = uia.ElementFromHandle(cand) {
            let ct = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
            if ct == UIA_MenuControlTypeId.0 {
                return Some(el);
            }
            if let Ok(first) = walker.GetFirstChildElement(&el) {
                let fct = first.CurrentControlType().map(|c| c.0).unwrap_or(0);
                if fct == UIA_MenuControlTypeId.0 || fct == UIA_MenuItemControlTypeId.0 {
                    return Some(if fct == UIA_MenuControlTypeId.0 {
                        first
                    } else {
                        el
                    });
                }
            }
        }
    }
    None
}

unsafe fn find_uia_child_by_label(
    walker: &IUIAutomationTreeWalker,
    container: &IUIAutomationElement,
    wanted: &str,
) -> Option<IUIAutomationElement> {
    let mut ch = walker.GetFirstChildElement(container);
    let mut cap = 0usize;
    while let Ok(child) = ch {
        let nx = walker.GetNextSiblingElement(&child);
        cap += 1;
        if cap > 72 {
            break;
        }
        let ct = child.CurrentControlType().map(|c| c.0).unwrap_or(0);
        if ct == UIA_MenuControlTypeId.0 {
            if let Some(found) = find_uia_child_by_label(walker, &child, wanted) {
                return Some(found);
            }
        } else if ct == UIA_MenuItemControlTypeId.0 {
            let raw = child
                .CurrentName()
                .map(|b| b.to_string())
                .unwrap_or_default();
            let (clean, _) = strip_win32_mnemonic(&raw);
            let main_lbl = clean.split('\t').next().unwrap_or(&clean).trim();
            if main_lbl.eq_ignore_ascii_case(wanted) {
                return Some(child);
            }
        }
        ch = nx;
    }
    None
}

unsafe fn invoke_uia_element(el: &IUIAutomationElement) -> bool {
    if let Ok(inv) = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
        if inv.Invoke().is_ok() {
            return true;
        }
    }
    if let Ok(tog) = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
        if tog.Toggle().is_ok() {
            return true;
        }
    }
    if let Ok(sel) =
        el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    {
        if sel.Select().is_ok() {
            return true;
        }
    }
    false
}

unsafe fn collapse_uia_top_item(top_el: &IUIAutomationElement) {
    if let Ok(ec) =
        top_el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
    {
        if ec
            .CurrentExpandCollapseState()
            .ok()
            .is_some_and(|st| st == ExpandCollapseState_Expanded)
        {
            let _ = ec.Collapse();
            return;
        }
        let _ = ec.Collapse();
    }
}

// ================================================================================================
// Safe Focus Restoration & Keyboard Chord Dispatch
// ================================================================================================

/// Cleanly restores foreground focus to `target_hwnd` before dispatching a menu command or chord.
pub unsafe fn restore_focus_to_target(target_hwnd: HWND) -> bool {
    if target_hwnd.0.is_null() || !IsWindow(Some(target_hwnd)).as_bool() {
        return false;
    }
    if IsIconic(target_hwnd).as_bool() {
        let _ = ShowWindow(target_hwnd, SW_RESTORE);
    }
    let fg = GetForegroundWindow();
    if fg == target_hwnd {
        return true;
    }
    let fg_hung = !fg.0.is_null() && IsHungAppWindow(fg).as_bool();
    let tgt_hung = IsHungAppWindow(target_hwnd).as_bool();
    let cur_tid = GetCurrentThreadId();
    let fg_tid = if !fg.0.is_null() && !fg_hung {
        GetWindowThreadProcessId(fg, None)
    } else {
        0
    };
    let tgt_tid = if !tgt_hung {
        GetWindowThreadProcessId(target_hwnd, None)
    } else {
        0
    };
    let att1 = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
    let att2 =
        tgt_tid != 0 && tgt_tid != cur_tid && tgt_tid != fg_tid && AttachThreadInput(cur_tid, tgt_tid, true).as_bool();
    let _ = BringWindowToTop(target_hwnd);
    let _ = SetForegroundWindow(target_hwnd);
    if att2 {
        let _ = AttachThreadInput(cur_tid, tgt_tid, false);
    }
    if att1 {
        let _ = AttachThreadInput(cur_tid, fg_tid, false);
    }
    true
}

fn make_key_input(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Sends a clean keyboard chord without ever leaving modifier keys stuck.
pub unsafe fn send_key_chord(chord: KeyChord) {
    let mut seq: Vec<INPUT> = Vec::with_capacity(12);
    // Release any physically lingering modifiers before sending the requested chord
    for &(vk, want) in &[
        (VK_CONTROL.0, chord.ctrl),
        (VK_MENU.0, chord.alt),
        (VK_SHIFT.0, chord.shift),
        (VK_LWIN.0, chord.win),
    ] {
        if !want && ((GetAsyncKeyState(vk as i32) as u16) & 0x8000) != 0 {
            seq.push(make_key_input(vk, true));
        }
    }
    if chord.ctrl {
        seq.push(make_key_input(VK_CONTROL.0, false));
    }
    if chord.alt {
        seq.push(make_key_input(VK_MENU.0, false));
    }
    if chord.shift {
        seq.push(make_key_input(VK_SHIFT.0, false));
    }
    if chord.win {
        seq.push(make_key_input(VK_LWIN.0, false));
    }
    seq.push(make_key_input(chord.vk, false));
    seq.push(make_key_input(chord.vk, true));
    if chord.win {
        seq.push(make_key_input(VK_LWIN.0, true));
    }
    if chord.shift {
        seq.push(make_key_input(VK_SHIFT.0, true));
    }
    if chord.alt {
        seq.push(make_key_input(VK_MENU.0, true));
    }
    if chord.ctrl {
        seq.push(make_key_input(VK_CONTROL.0, true));
    }
    let _ = SendInput(&seq, size_of::<INPUT>() as i32);
}

// ================================================================================================
// Background Worker Engine (`GlobalMenuEngine`)
// ================================================================================================

#[derive(Clone, Debug)]
struct TargetQuery {
    hwnd: isize,
    exe_name: String,
    class_name: String,
}

enum WorkerSyncCmd {
    OpenMsaaMenu {
        hwnd: isize,
        top_index: u32,
        top_label: String,
        mnemonic: Option<char>,
    },
    InvokeMsaaItem {
        hwnd: isize,
        top_index: u32,
        top_label: String,
        item_path: Vec<String>,
    },
    OpenUiaMenu {
        hwnd: isize,
        top_index: u32,
        top_label: String,
        mnemonic: Option<char>,
    },
    InvokeUiaItem {
        hwnd: isize,
        top_index: u32,
        top_label: String,
        item_path: Vec<String>,
    },
}

enum WorkerSyncReply {
    OpenMenu(OpenMenuOutcome),
    Invoked(bool),
}

struct CachedBarEntry {
    source: GlobalMenuSource,
    items: Vec<GlobalMenuTopItem>,
    cached_at: Instant,
}

struct CachedSubmenuEntry {
    items: Vec<GlassMenuItem>,
    actions: HashMap<usize, MenuActionBinding>,
    cached_at: Instant,
}

struct SharedState {
    shutdown: bool,
    pending_query: Option<TargetQuery>,
    snapshot: GlobalMenuBarSnapshot,
    sync_req: Option<(u64, WorkerSyncCmd)>,
    sync_reply: Option<(u64, WorkerSyncReply)>,
}

/// Asynchronous 3-Tier Global Menu Bar controller.
///
/// The Dock/Top Bar UI thread NEVER touches `IUIAutomation` directly; it pushes foreground window
/// metadata via `notify_target(...)` and reads the latest `GlobalMenuBarSnapshot` lock-lightly.
pub struct GlobalMenuEngine {
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    generation: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
    last_notified_hwnd: isize,
    last_notified_app: String,
    next_sync_id: u64,
    worker: Option<JoinHandle<()>>,
}

impl GlobalMenuEngine {
    pub fn new() -> Self {
        let shared = Arc::new((
            Mutex::new(SharedState {
                shutdown: false,
                pending_query: None,
                snapshot: GlobalMenuBarSnapshot::default(),
                sync_req: None,
                sync_reply: None,
            }),
            Condvar::new(),
        ));
        let generation = Arc::new(AtomicU64::new(1));
        let alive = Arc::new(AtomicBool::new(true));

        let shared_bg = Arc::clone(&shared);
        let gen_bg = Arc::clone(&generation);
        let alive_bg = Arc::clone(&alive);

        let worker = thread::Builder::new()
            .name("AutumnGlobalMenu".to_string())
            .spawn(move || {
                worker_loop(shared_bg, gen_bg, alive_bg);
            })
            .ok();

        Self {
            shared,
            generation,
            alive,
            last_notified_hwnd: 0,
            last_notified_app: String::new(),
            next_sync_id: 1,
            worker,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// Reads the latest resolved Global Menu Bar snapshot (non-blocking, `<0.01ms`).
    pub fn snapshot(&self) -> GlobalMenuBarSnapshot {
        self.shared
            .0
            .lock()
            .map(|g| g.snapshot.clone())
            .unwrap_or_default()
    }

    /// Notifies the engine of the active foreground target window.
    /// Pass `hwnd == 0` when Desktop or AutumnDeck Studio itself is focused.
    pub fn notify_target(
        &mut self,
        hwnd: HWND,
        app_name: &str,
        exe_name: &str,
        exe_path: &str,
        class_name: &str,
    ) {
        let raw = hwnd.0 as isize;
        if raw == self.last_notified_hwnd && self.last_notified_app == app_name {
            return;
        }
        self.last_notified_hwnd = raw;
        self.last_notified_app = app_name.to_string();

        if raw == 0 {
            if let Ok(mut g) = self.shared.0.lock() {
                g.pending_query = None;
                g.snapshot = GlobalMenuBarSnapshot {
                    target_hwnd: 0,
                    app_name: if app_name.trim().is_empty() {
                        "Desktop".to_string()
                    } else {
                        app_name.to_string()
                    },
                    exe_name: exe_name.to_string(),
                    exe_path: exe_path.to_string(),
                    class_name: class_name.to_string(),
                    source: GlobalMenuSource::Desktop,
                    items: Vec::new(),
                };
            }
            self.generation.fetch_add(1, Ordering::Relaxed);
            return;
        }

        // Fast-path synchronous Tier 1 check (`GetMenu` is <0.1ms and never blocks) + immediate
        // Tier 3 placeholder so the Top Bar updates in the same frame while Tier 2 UIA resolves!
        let exe_low = exe_name.to_ascii_lowercase();
        let tier1 = unsafe { read_win32_top_menu_bar(hwnd) };
        if let Some(items) = tier1 {
            if let Ok(mut g) = self.shared.0.lock() {
                g.pending_query = None;
                g.snapshot = GlobalMenuBarSnapshot {
                    target_hwnd: raw,
                    app_name: app_name.to_string(),
                    exe_name: exe_low,
                    exe_path: exe_path.to_string(),
                    class_name: class_name.to_string(),
                    source: GlobalMenuSource::Win32HMenu,
                    items,
                };
            }
            self.generation.fetch_add(1, Ordering::Relaxed);
            return;
        }

        let profile = classify_smart_app_profile(&exe_low, class_name);
        let skip_uia = should_skip_uia_menubar_scan(&exe_low, class_name);
        let smart_items = smart_app_top_items(profile);

        if let Ok(mut g) = self.shared.0.lock() {
            g.snapshot = GlobalMenuBarSnapshot {
                target_hwnd: raw,
                app_name: app_name.to_string(),
                exe_name: exe_low.clone(),
                exe_path: exe_path.to_string(),
                class_name: class_name.to_string(),
                source: GlobalMenuSource::SmartApp,
                items: smart_items,
            };
            if !skip_uia {
                g.pending_query = Some(TargetQuery {
                    hwnd: raw,
                    exe_name: exe_low,
                    class_name: class_name.to_string(),
                });
                self.shared.1.notify_all();
            } else {
                g.pending_query = None;
            }
        }
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Resolves the dropdown menu (or triggers Option B native fallback) for a clicked Top Bar item.
    pub fn open_top_menu(
        &mut self,
        snap: &GlobalMenuBarSnapshot,
        top_slot_idx: usize,
    ) -> OpenMenuOutcome {
        let Some(top_item) = snap.items.get(top_slot_idx) else {
            return OpenMenuOutcome::Empty;
        };
        let hwnd = HWND(snap.target_hwnd as *mut _);
        if hwnd.0.is_null() || unsafe { !IsWindow(Some(hwnd)).as_bool() } {
            return OpenMenuOutcome::Empty;
        }

        match snap.source {
            GlobalMenuSource::Desktop => OpenMenuOutcome::Empty,
            GlobalMenuSource::Win32HMenu => unsafe {
                let hmenu = GetMenu(hwnd);
                if hmenu.0.is_null() || !IsMenu(hmenu).as_bool() {
                    return OpenMenuOutcome::Empty;
                }
                let mut mii = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_ID | MIIM_SUBMENU,
                    ..Default::default()
                };
                if GetMenuItemInfoW(hmenu, top_item.index, true, &mut mii).is_err() {
                    return OpenMenuOutcome::Empty;
                }
                if mii.hSubMenu.0.is_null() {
                    if mii.wID != 0 {
                        let _ = restore_focus_to_target(hwnd);
                        let _ = PostMessageW(
                            Some(hwnd),
                            WM_COMMAND,
                            WPARAM(mii.wID as usize),
                            LPARAM(0),
                        );
                        return OpenMenuOutcome::ExecutedDirectly;
                    }
                    return OpenMenuOutcome::Empty;
                }
                // Let dynamic Win32 apps populate recent files / checkmarks / enabled states
                let _ = SendMessageTimeoutW(
                    hwnd,
                    WM_INITMENUPOPUP,
                    WPARAM(mii.hSubMenu.0 as usize),
                    LPARAM(top_item.index as isize),
                    SMTO_ABORTIFHUNG,
                    120,
                    None,
                );
                let mut actions = HashMap::new();
                let mut next_id = 100usize;
                let items = read_win32_submenu_recursive(
                    hwnd,
                    mii.hSubMenu,
                    0,
                    &mut actions,
                    &mut next_id,
                );
                if !items.is_empty() {
                    OpenMenuOutcome::GlassDropdown { items, actions }
                } else {
                    // Option B fallback for owner-drawn Win32 menus with blank text strings
                    let _ = restore_focus_to_target(hwnd);
                    let mn = top_item
                        .mnemonic
                        .or_else(|| top_item.label.chars().next().map(|c| c.to_ascii_uppercase()))
                        .unwrap_or('F');
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_SYSCOMMAND,
                        WPARAM(SC_KEYMENU as usize),
                        LPARAM(mn as isize),
                    );
                    OpenMenuOutcome::NativePopupOpened
                }
            },
            GlobalMenuSource::MsaaMenu => {
                if !self.alive.load(Ordering::Relaxed) {
                    return OpenMenuOutcome::Empty;
                }
                let reply = self.call_worker_sync(
                    WorkerSyncCmd::OpenMsaaMenu {
                        hwnd: snap.target_hwnd,
                        top_index: top_item.index,
                        top_label: top_item.label.clone(),
                        mnemonic: top_item.mnemonic,
                    },
                    Duration::from_millis(550),
                );
                match reply {
                    Some(WorkerSyncReply::OpenMenu(outcome)) => outcome,
                    _ => OpenMenuOutcome::Empty,
                }
            }
            GlobalMenuSource::UiAutomation => {
                if !self.alive.load(Ordering::Relaxed) {
                    return OpenMenuOutcome::Empty;
                }
                let reply = self.call_worker_sync(
                    WorkerSyncCmd::OpenUiaMenu {
                        hwnd: snap.target_hwnd,
                        top_index: top_item.index,
                        top_label: top_item.label.clone(),
                        mnemonic: top_item.mnemonic,
                    },
                    Duration::from_millis(650),
                );
                match reply {
                    Some(WorkerSyncReply::OpenMenu(outcome)) => outcome,
                    _ => OpenMenuOutcome::Empty,
                }
            }
            GlobalMenuSource::SmartApp => {
                let profile = classify_smart_app_profile(&snap.exe_name, &snap.class_name);
                let zoomed = unsafe { IsZoomed(hwnd).as_bool() };
                let (items, actions) = build_smart_app_dropdown(profile, top_item.index, zoomed);
                if items.is_empty() {
                    OpenMenuOutcome::Empty
                } else {
                    OpenMenuOutcome::GlassDropdown { items, actions }
                }
            }
        }
    }

    /// Executes a chosen action from an opened Global Menu glass dropdown on `target_hwnd`.
    pub fn execute_action(&mut self, target_hwnd: isize, binding: &MenuActionBinding) -> bool {
        let hwnd = HWND(target_hwnd as *mut _);
        if hwnd.0.is_null() || unsafe { !IsWindow(Some(hwnd)).as_bool() } {
            return false;
        }
        match binding {
            MenuActionBinding::Win32Command(cmd_id) => unsafe {
                let _ = restore_focus_to_target(hwnd);
                PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(*cmd_id), LPARAM(0)).is_ok()
            },
            MenuActionBinding::MsaaInvoke {
                top_index,
                top_label,
                item_path,
                shortcut,
            } => {
                if let Some(chord) = *shortcut {
                    unsafe {
                        let _ = restore_focus_to_target(hwnd);
                        thread::sleep(Duration::from_millis(24));
                        send_key_chord(chord);
                    }
                    return true;
                }
                if !self.alive.load(Ordering::Relaxed) {
                    return false;
                }
                matches!(
                    self.call_worker_sync(
                        WorkerSyncCmd::InvokeMsaaItem {
                            hwnd: target_hwnd,
                            top_index: *top_index,
                            top_label: top_label.clone(),
                            item_path: item_path.clone(),
                        },
                        Duration::from_millis(650),
                    ),
                    Some(WorkerSyncReply::Invoked(true))
                )
            }
            MenuActionBinding::UiaInvoke {
                top_index,
                top_label,
                item_path,
                shortcut,
            } => {
                // Fast zero-flicker path: if the UIA menu item advertised an exact shortcut chord,
                // restore focus and dispatch it directly!
                if let Some(chord) = *shortcut {
                    unsafe {
                        let _ = restore_focus_to_target(hwnd);
                        thread::sleep(Duration::from_millis(28));
                        send_key_chord(chord);
                    }
                    return true;
                }
                if !self.alive.load(Ordering::Relaxed) {
                    return false;
                }
                matches!(
                    self.call_worker_sync(
                        WorkerSyncCmd::InvokeUiaItem {
                            hwnd: target_hwnd,
                            top_index: *top_index,
                            top_label: top_label.clone(),
                            item_path: item_path.clone(),
                        },
                        Duration::from_millis(800),
                    ),
                    Some(WorkerSyncReply::Invoked(true))
                )
            }
            MenuActionBinding::SendChord(chord) => unsafe {
                let _ = restore_focus_to_target(hwnd);
                thread::sleep(Duration::from_millis(28));
                send_key_chord(*chord);
                true
            },
            MenuActionBinding::WindowMinimize => unsafe {
                PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0))
                    .is_ok()
            },
            MenuActionBinding::WindowToggleMaxRestore => unsafe {
                let cmd = if IsZoomed(hwnd).as_bool() {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                let _ = restore_focus_to_target(hwnd);
                PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0)).is_ok()
            },
            MenuActionBinding::WindowClose => unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
                true
            },
            MenuActionBinding::TaskView => unsafe {
                send_key_chord(KeyChord::new(false, false, false, true, VK_TAB.0));
                true
            },
        }
    }

    fn call_worker_sync(
        &mut self,
        cmd: WorkerSyncCmd,
        timeout: Duration,
    ) -> Option<WorkerSyncReply> {
        let req_id = self.next_sync_id;
        self.next_sync_id = self.next_sync_id.wrapping_add(1).max(1);
        let Ok(mut g) = self.shared.0.lock() else {
            return None;
        };
        g.sync_reply = None;
        g.sync_req = Some((req_id, cmd));
        self.shared.1.notify_all();

        let deadline = Instant::now() + timeout;
        loop {
            if let Some((rid, _)) = &g.sync_reply {
                if *rid == req_id {
                    return g.sync_reply.take().map(|(_, rep)| rep);
                }
            }
            let now = Instant::now();
            if now >= deadline || g.shutdown {
                if g.sync_req.as_ref().is_some_and(|(id, _)| *id == req_id) {
                    g.sync_req = None;
                }
                return None;
            }
            let (guard, _) = match self.shared.1.wait_timeout(g, deadline - now) {
                Ok(pair) => pair,
                Err(_) => return None,
            };
            g = guard;
        }
    }
}

impl Drop for GlobalMenuEngine {
    fn drop(&mut self) {
        if let Ok(mut g) = self.shared.0.lock() {
            g.shutdown = true;
            g.pending_query = None;
            g.sync_req = None;
            self.shared.1.notify_all();
        }
        if let Some(h) = self.worker.take() {
            let deadline = Instant::now() + Duration::from_millis(200);
            while !h.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }
}

fn worker_loop(
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    generation: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let uia: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
    let walker: Option<IUIAutomationTreeWalker> =
        uia.as_ref().and_then(|u| unsafe { u.ControlViewWalker().ok() });

    let mut bar_cache: HashMap<isize, CachedBarEntry> = HashMap::new();
    let mut sub_cache: HashMap<(isize, u32), CachedSubmenuEntry> = HashMap::new();

    loop {
        let (sync_job, query_job) = {
            let Ok(mut g) = shared.0.lock() else {
                break;
            };
            while !g.shutdown && g.sync_req.is_none() && g.pending_query.is_none() {
                g = match shared.1.wait(g) {
                    Ok(ng) => ng,
                    Err(_) => {
                        alive.store(false, Ordering::Relaxed);
                        return;
                    }
                };
            }
            if g.shutdown {
                break;
            }
            // Prioritize user-initiated click requests ahead of background scans
            if let Some(req) = g.sync_req.take() {
                (Some(req), None)
            } else {
                (None, g.pending_query.take())
            }
        };

        if let Some((req_id, cmd)) = sync_job {
            let reply = match cmd {
                WorkerSyncCmd::OpenMsaaMenu {
                    hwnd,
                    top_index,
                    top_label,
                    mnemonic,
                } => {
                    let out = unsafe {
                        open_msaa_top_menu(HWND(hwnd as *mut _), top_index, &top_label, mnemonic)
                    };
                    WorkerSyncReply::OpenMenu(out)
                }
                WorkerSyncCmd::InvokeMsaaItem {
                    hwnd,
                    top_index,
                    top_label,
                    item_path,
                } => {
                    let ok = unsafe {
                        invoke_msaa_item_path(
                            HWND(hwnd as *mut _),
                            top_index,
                            &top_label,
                            &item_path,
                        )
                    };
                    WorkerSyncReply::Invoked(ok)
                }
                other => match (&uia, &walker) {
                    (Some(u), Some(w)) => handle_uia_sync_cmd(u, w, other, &mut sub_cache),
                    _ => match other {
                        WorkerSyncCmd::OpenUiaMenu { .. } => {
                            WorkerSyncReply::OpenMenu(OpenMenuOutcome::Empty)
                        }
                        _ => WorkerSyncReply::Invoked(false),
                    },
                },
            };
            if let Ok(mut g) = shared.0.lock() {
                g.sync_reply = Some((req_id, reply));
                shared.1.notify_all();
            }
            continue;
        }

        if let Some(q) = query_job {
            // Prune stale caches if they grew
            if bar_cache.len() > 32 {
                let now = Instant::now();
                bar_cache.retain(|_, v| now.duration_since(v.cached_at) < Duration::from_secs(20));
            }
            if sub_cache.len() > 48 {
                let now = Instant::now();
                sub_cache.retain(|_, v| now.duration_since(v.cached_at) < Duration::from_secs(12));
            }

            let resolved: Option<(GlobalMenuSource, Vec<GlobalMenuTopItem>)> =
                if let Some(hit) = bar_cache.get(&q.hwnd) {
                    if hit.cached_at.elapsed() < Duration::from_secs(15) {
                        Some((hit.source, hit.items.clone()))
                    } else {
                        None
                    }
                } else {
                    None
                };

            let result = if let Some(r) = resolved {
                Some(r)
            } else {
                let hw = HWND(q.hwnd as *mut _);
                // Tier 1.5: Fast official MSAA (`OBJID_MENU`) check (~2-8ms) before deeper UIA BFS
                if let Some(msaa_items) = unsafe { read_msaa_top_menu_bar(hw) } {
                    bar_cache.insert(
                        q.hwnd,
                        CachedBarEntry {
                            source: GlobalMenuSource::MsaaMenu,
                            items: msaa_items.clone(),
                            cached_at: Instant::now(),
                        },
                    );
                    Some((GlobalMenuSource::MsaaMenu, msaa_items))
                } else if let (Some(u), Some(w)) = (&uia, &walker) {
                    let found = unsafe { find_uia_app_menubar(u, w, hw, 240) };
                    if let Some((_, items)) = found {
                        bar_cache.insert(
                            q.hwnd,
                            CachedBarEntry {
                                source: GlobalMenuSource::UiAutomation,
                                items: items.clone(),
                                cached_at: Instant::now(),
                            },
                        );
                        Some((GlobalMenuSource::UiAutomation, items))
                    } else {
                        let profile = classify_smart_app_profile(&q.exe_name, &q.class_name);
                        let smart = smart_app_top_items(profile);
                        bar_cache.insert(
                            q.hwnd,
                            CachedBarEntry {
                                source: GlobalMenuSource::SmartApp,
                                items: smart.clone(),
                                cached_at: Instant::now(),
                            },
                        );
                        Some((GlobalMenuSource::SmartApp, smart))
                    }
                } else {
                    None
                }
            };

            if let Some((source, items)) = result {
                let mut updated = false;
                if let Ok(mut g) = shared.0.lock() {
                    if g.snapshot.target_hwnd == q.hwnd
                        && (g.snapshot.source != source || g.snapshot.items != items)
                    {
                        g.snapshot.source = source;
                        g.snapshot.items = items;
                        updated = true;
                    }
                }
                if updated {
                    generation.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    alive.store(false, Ordering::Relaxed);
    drop(walker);
    drop(uia);
    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
}

fn handle_uia_sync_cmd(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    cmd: WorkerSyncCmd,
    sub_cache: &mut HashMap<(isize, u32), CachedSubmenuEntry>,
) -> WorkerSyncReply {
    match cmd {
        WorkerSyncCmd::OpenUiaMenu {
            hwnd,
            top_index,
            top_label,
            mnemonic,
        } => {
            // Serve hot cached UIA submenu instantly so hovering File -> Edit -> View feels snappy!
            if let Some(hit) = sub_cache.get(&(hwnd, top_index)) {
                if hit.cached_at.elapsed() < Duration::from_secs(8) && !hit.items.is_empty() {
                    return WorkerSyncReply::OpenMenu(OpenMenuOutcome::GlassDropdown {
                        items: hit.items.clone(),
                        actions: hit.actions.clone(),
                    });
                }
            }
            let hw = HWND(hwnd as *mut _);
            unsafe {
                let Some((menubar, _)) = find_uia_app_menubar(uia, walker, hw, 180) else {
                    return WorkerSyncReply::OpenMenu(OpenMenuOutcome::Empty);
                };
                let Some(top_el) = find_uia_top_menuitem(walker, &menubar, top_index, &top_label)
                else {
                    return WorkerSyncReply::OpenMenu(OpenMenuOutcome::Empty);
                };

                // 1. Eager path (WPF / Qt / already-populated submenus): zero flicker!
                let mut actions = HashMap::new();
                let mut next_id = 100usize;
                let eager = read_uia_menu_children(
                    walker,
                    &top_el,
                    top_index,
                    &top_label,
                    &[],
                    0,
                    &mut actions,
                    &mut next_id,
                );
                if !eager.is_empty() {
                    sub_cache.insert(
                        (hwnd, top_index),
                        CachedSubmenuEntry {
                            items: eager.clone(),
                            actions: actions.clone(),
                            cached_at: Instant::now(),
                        },
                    );
                    return WorkerSyncReply::OpenMenu(OpenMenuOutcome::GlassDropdown {
                        items: eager,
                        actions,
                    });
                }

                // 2. Lazy UIA path (Windows 11 Notepad, VS Code, Electron, Adobe Premiere):
                // Expand the real menu item, inspect if readable UIA children populate, otherwise
                // keep the native popup open cleanly (Option B)!
                let _ = restore_focus_to_target(hw);
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(hw, Some(&mut pid));

                let mut expanded = false;
                if let Ok(ec) = top_el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                    UIA_ExpandCollapsePatternId,
                ) {
                    if ec.Expand().is_ok() {
                        expanded = true;
                    }
                }
                if !expanded {
                    expanded = invoke_uia_element(&top_el);
                }
                if !expanded {
                    // Option B mnemonic fallback
                    if let Some(ch) = mnemonic.or_else(|| {
                        top_label
                            .chars()
                            .next()
                            .map(|c| c.to_ascii_uppercase())
                    }) {
                        send_key_chord(KeyChord::new(false, true, false, false, ch as u16));
                        return WorkerSyncReply::OpenMenu(OpenMenuOutcome::NativePopupOpened);
                    }
                    return WorkerSyncReply::OpenMenu(OpenMenuOutcome::Empty);
                }

                let mut scraped_items = Vec::new();
                let mut scraped_actions = HashMap::new();
                for _ in 0..5 {
                    thread::sleep(Duration::from_millis(28));
                    let mut try_actions = HashMap::new();
                    let mut try_id = 100usize;
                    let mut found = read_uia_menu_children(
                        walker,
                        &top_el,
                        top_index,
                        &top_label,
                        &[],
                        0,
                        &mut try_actions,
                        &mut try_id,
                    );
                    if found.is_empty() && pid != 0 {
                        if let Some(popup) = find_open_popup_menu_for_pid(uia, walker, hw, pid) {
                            found = read_uia_menu_children(
                                walker,
                                &popup,
                                top_index,
                                &top_label,
                                &[],
                                0,
                                &mut try_actions,
                                &mut try_id,
                            );
                        }
                    }
                    if !found.is_empty() {
                        scraped_items = found;
                        scraped_actions = try_actions;
                        break;
                    }
                }

                if !scraped_items.is_empty() {
                    collapse_uia_top_item(&top_el);
                    // Ensure ephemeral popup closes cleanly before showing our glass dropdown
                    if pid != 0 && find_open_popup_menu_for_pid(uia, walker, hw, pid).is_some() {
                        send_key_chord(KeyChord::new(false, false, false, false, VK_ESCAPE.0));
                        thread::sleep(Duration::from_millis(16));
                    }
                    sub_cache.insert(
                        (hwnd, top_index),
                        CachedSubmenuEntry {
                            items: scraped_items.clone(),
                            actions: scraped_actions.clone(),
                            cached_at: Instant::now(),
                        },
                    );
                    WorkerSyncReply::OpenMenu(OpenMenuOutcome::GlassDropdown {
                        items: scraped_items,
                        actions: scraped_actions,
                    })
                } else {
                    // Option B native fallback: owner-drawn or complex menu (e.g. Adobe Premiere)
                    // stays open right where the app rendered it so the user can click immediately!
                    WorkerSyncReply::OpenMenu(OpenMenuOutcome::NativePopupOpened)
                }
            }
        }
        WorkerSyncCmd::InvokeUiaItem {
            hwnd,
            top_index,
            top_label,
            item_path,
        } => {
            if item_path.is_empty() {
                return WorkerSyncReply::Invoked(false);
            }
            let hw = HWND(hwnd as *mut _);
            unsafe {
                let _ = restore_focus_to_target(hw);
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(hw, Some(&mut pid));
                let Some((menubar, _)) = find_uia_app_menubar(uia, walker, hw, 200) else {
                    return WorkerSyncReply::Invoked(false);
                };
                let Some(top_el) = find_uia_top_menuitem(walker, &menubar, top_index, &top_label)
                else {
                    return WorkerSyncReply::Invoked(false);
                };

                // Expand parent menu if child is not already exposed
                let mut container: Option<IUIAutomationElement> =
                    if find_uia_child_by_label(walker, &top_el, &item_path[0]).is_some() {
                        Some(top_el.clone())
                    } else {
                        if let Ok(ec) = top_el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                            UIA_ExpandCollapsePatternId,
                        ) {
                            let _ = ec.Expand();
                        } else {
                            let _ = invoke_uia_element(&top_el);
                        }
                        let mut found_cont = None;
                        for _ in 0..6 {
                            thread::sleep(Duration::from_millis(28));
                            if find_uia_child_by_label(walker, &top_el, &item_path[0]).is_some() {
                                found_cont = Some(top_el.clone());
                                break;
                            }
                            if pid != 0 {
                                if let Some(popup) =
                                    find_open_popup_menu_for_pid(uia, walker, hw, pid)
                                {
                                    if find_uia_child_by_label(walker, &popup, &item_path[0])
                                        .is_some()
                                    {
                                        found_cont = Some(popup);
                                        break;
                                    }
                                }
                            }
                        }
                        found_cont
                    };

                // Walk nested submenu path segments and invoke the leaf MenuItem
                for (seg_idx, seg) in item_path.iter().enumerate() {
                    let Some(cont) = container.take() else {
                        return WorkerSyncReply::Invoked(false);
                    };
                    let Some(found) = find_uia_child_by_label(walker, &cont, seg) else {
                        return WorkerSyncReply::Invoked(false);
                    };
                    if seg_idx + 1 == item_path.len() {
                        let ok = invoke_uia_element(&found);
                        return WorkerSyncReply::Invoked(ok);
                    }
                    // Intermediate submenu: expand and continue walking
                    if let Ok(ec) = found.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                        UIA_ExpandCollapsePatternId,
                    ) {
                        let _ = ec.Expand();
                        thread::sleep(Duration::from_millis(35));
                    }
                    container = Some(found);
                }
                WorkerSyncReply::Invoked(false)
            }
        }
        _ => WorkerSyncReply::Invoked(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win32_mnemonic_and_top_label_normalization() {
        assert_eq!(strip_win32_mnemonic("&File"), ("File".to_string(), Some('F')));
        assert_eq!(
            strip_win32_mnemonic("Save &As...\tCtrl+Shift+S"),
            ("Save As...\tCtrl+Shift+S".to_string(), Some('A'))
        );
        assert_eq!(
            strip_win32_mnemonic("Search && Replace"),
            ("Search & Replace".to_string(), None)
        );
        assert_eq!(
            normalize_top_menu_label("&Sequence:\tAlt+S"),
            ("Sequence".to_string(), Some('S'))
        );
        assert!(is_system_menubar_name("System", ""));
        assert!(is_system_menubar_name("App", "SystemMenuBar"));
        assert!(!is_system_menubar_name("Application", "MenuBar"));
    }

    #[test]
    fn shortcut_chord_parsing_covers_common_accelerators() {
        assert_eq!(
            parse_shortcut_chord("Ctrl+S"),
            Some(KeyChord::new(true, false, false, false, b'S' as u16))
        );
        assert_eq!(
            parse_shortcut_chord("Ctrl+Shift+S"),
            Some(KeyChord::new(true, false, true, false, b'S' as u16))
        );
        assert_eq!(
            parse_shortcut_chord("Alt+F4"),
            Some(KeyChord::new(false, true, false, false, VK_F4.0))
        );
        assert_eq!(
            parse_shortcut_chord("Ctrl++"),
            Some(KeyChord::new(true, false, false, false, VK_OEM_PLUS.0))
        );
        assert_eq!(
            parse_shortcut_chord("F5"),
            Some(KeyChord::new(false, false, false, false, VK_F5.0))
        );
        assert_eq!(parse_shortcut_chord("Ctrl+K, Ctrl+S"), None);
    }

    #[test]
    fn smart_app_profiles_and_dropdowns_are_valid() {
        assert_eq!(
            classify_smart_app_profile("msedge.exe", "Chrome_WidgetWin_1"),
            SmartAppProfile::Browser {
                firefox_style: false
            }
        );
        assert_eq!(
            classify_smart_app_profile("firefox.exe", "MozillaWindowClass"),
            SmartAppProfile::Browser {
                firefox_style: true
            }
        );
        assert_eq!(
            classify_smart_app_profile("explorer.exe", "CabinetWClass"),
            SmartAppProfile::Explorer
        );
        assert_eq!(
            classify_smart_app_profile("windowsterminal.exe", "CASCADIA_HOSTING_WINDOW_CLASS"),
            SmartAppProfile::Terminal
        );
        assert!(should_skip_uia_menubar_scan("chrome.exe", "Chrome_WidgetWin_1"));
        assert!(should_skip_uia_menubar_scan("spotify.exe", "Chrome_WidgetWin_0"));
        assert!(should_skip_uia_menubar_scan("discord.exe", "Chrome_WidgetWin_1"));
        assert!(!should_skip_uia_menubar_scan("notepad.exe", "Notepad"));
        assert!(!should_skip_uia_menubar_scan("code.exe", "Chrome_WidgetWin_1"));
        assert!(!should_skip_uia_menubar_scan("adobe premiere pro.exe", "Premiere Pro"));
        assert!(!should_skip_uia_menubar_scan("photoshop.exe", "Photoshop"));
        assert!(!should_skip_uia_menubar_scan("blender.exe", "GHOST_WindowClass"));

        for profile in [
            SmartAppProfile::Browser {
                firefox_style: false,
            },
            SmartAppProfile::Explorer,
            SmartAppProfile::Terminal,
            SmartAppProfile::VsCode,
            SmartAppProfile::Spotify,
            SmartAppProfile::Discord,
            SmartAppProfile::Premiere,
            SmartAppProfile::Photoshop,
            SmartAppProfile::Blender,
            SmartAppProfile::ChatApp,
        ] {
            let tops = smart_app_top_items(profile);
            assert!(tops.len() >= 4);
            for t in &tops {
                let (items, actions) = build_smart_app_dropdown(profile, t.index, false);
                assert!(!items.is_empty(), "empty dropdown for {:?} {:?}", profile, t.label);
                assert!(!actions.is_empty(), "no actions for {:?} {:?}", profile, t.label);
            }
        }

        // Honest GenericApp fallback: never fabricate File / Edit / View menus!
        let generic_tops = smart_app_top_items(SmartAppProfile::GenericApp);
        assert_eq!(generic_tops.len(), 1);
        assert_eq!(generic_tops[0].label, "Window");
        let (gen_items, gen_actions) = build_smart_app_dropdown(SmartAppProfile::GenericApp, 0, false);
        assert!(gen_items.len() >= 6);
        assert!(gen_actions.len() >= 6);

        // Spatial top-strip UIA filter: keeps containers spanning or inside the top strip,
        // prunes editor/content subtrees located strictly below the top strip.
        assert!(!uia_rect_below_top_strip(100, 100, 1080, 160)); // Document container spanning window
        assert!(!uia_rect_below_top_strip(100, 130, 165, 160)); // Titlebar / MenuBar
        assert!(!uia_rect_below_top_strip(100, 300, 300, 160)); // Zero-height logical wrapper
        assert!(uia_rect_below_top_strip(100, 290, 950, 160)); // Editor / content pane below strip
    }

    #[test]
    fn win32_hmenu_real_window_smoke_test() {
        use windows::core::w;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
            DestroyWindow, RegisterClassW, CS_HREDRAW, MF_POPUP, MF_SEPARATOR, MF_STRING,
            WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
        };
        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = w!("AutumnGlobalMenuTestWnd");
            let wc = WNDCLASSW {
                style: CS_HREDRAW,
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let hbar = CreateMenu().expect("CreateMenu");
            let hfile = CreatePopupMenu().expect("CreatePopupMenu");
            let _ = AppendMenuW(hfile, MF_STRING, 1001, w!("&New\tCtrl+N"));
            let _ = AppendMenuW(hfile, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(hfile, MF_STRING, 1002, w!("E&xit\tAlt+F4"));
            let hedit = CreatePopupMenu().expect("CreatePopupMenu");
            let _ = AppendMenuW(hedit, MF_STRING, 2001, w!("&Undo\tCtrl+Z"));
            let _ = AppendMenuW(hbar, MF_POPUP, hfile.0 as usize, w!("&File"));
            let _ = AppendMenuW(hbar, MF_POPUP, hedit.0 as usize, w!("&Edit"));

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                cls,
                w!("Test Menu Window"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                300,
                200,
                None,
                Some(hbar),
                Some(hinst.into()),
                None,
            )
            .expect("CreateWindowExW");

            let tops = read_win32_top_menu_bar(hwnd).expect("should read Win32 menu bar");
            assert_eq!(tops.len(), 2);
            assert_eq!(tops[0].label, "File");
            assert_eq!(tops[0].mnemonic, Some('F'));
            assert_eq!(tops[1].label, "Edit");

            let mut eng = GlobalMenuEngine::new();
            eng.notify_target(hwnd, "TestApp", "testapp.exe", "", "AutumnGlobalMenuTestWnd");
            let snap = eng.snapshot();
            assert_eq!(snap.source, GlobalMenuSource::Win32HMenu);
            assert_eq!(snap.items.len(), 2);

            let opened = eng.open_top_menu(&snap, 0);
            match opened {
                OpenMenuOutcome::GlassDropdown { items, actions } => {
                    assert_eq!(items.len(), 3); // New, Separator, Exit
                    assert_eq!(actions.len(), 2);
                }
                other => panic!("expected GlassDropdown, got {:?}", other),
            }

            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn top_bar_global_menu_layout_has_zero_overlap_with_status_wing() {
        use crate::config::{parse_config_ini, serialize_config_ini, AppConfig};
        use crate::dock_themes::{
            layout_clean_top_bar_cfg, CleanTopBarItem, CleanTopBarRenderInfo,
        };
        use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

        // 1. INI roundtrip for `top_bar_global_menus`
        let mut cfg = AppConfig::default();
        assert!(cfg.top_bar_global_menus, "Global Menus should default ON");
        cfg.top_bar_global_menus = false;
        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("top_bar_global_menus=0"));
        let reparsed = parse_config_ini(&ini).expect("parse_config_ini");
        assert!(!reparsed.top_bar_global_menus);

        // 2. Adobe Premiere Pro-style 8-item menu bar on 1920px and tight 1024px widths
        let mut cfg_on = AppConfig::default();
        cfg_on.top_bar_global_menus = true;
        let labels: Vec<String> = [
            "File", "Edit", "Clip", "Sequence", "Markers", "Graphics", "Window", "Help",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let info = CleanTopBarRenderInfo {
            fg_app_name: "Adobe Premiere Pro",
            global_menu_labels: &labels,
            clock_label: "Mon Dec 14  10:30 PM",
            vol_pct: 70,
            vol_muted: false,
            net_connected: true,
            net_wifi: true,
            net_strength: 90,
            bat_pct: Some(92),
            bat_charging: false,
            bat_saver: false,
            hovered: Some(CleanTopBarItem::GlobalMenu(3)),
            pressed: None,
            floating: false,
            at_bottom: false,
        };

        // Full HD 1920px: all 8 menus must fit with generous gap before right wing
        let slots_hd = layout_clean_top_bar_cfg(
            D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: 1920.0,
                bottom: 32.0,
            },
            &info,
            &cfg_on,
            1.0,
        );
        let gm_count_hd = slots_hd
            .iter()
            .filter(|s| matches!(s.item, CleanTopBarItem::GlobalMenu(_)))
            .count();
        assert_eq!(gm_count_hd, 8, "all 8 Premiere menus must fit on 1920px Top Bar");

        // Tight 900px screen: zero pairwise overlap between left and right wing
        let slots_narrow = layout_clean_top_bar_cfg(
            D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: 900.0,
                bottom: 32.0,
            },
            &info,
            &cfg_on,
            1.0,
        );
        let max_left_r = slots_narrow
            .iter()
            .filter(|s| {
                matches!(
                    s.item,
                    CleanTopBarItem::StartLogo
                        | CleanTopBarItem::ActiveApp
                        | CleanTopBarItem::GlobalMenu(_)
                )
            })
            .map(|s| s.rect.right)
            .fold(0.0f32, f32::max);
        let min_right_l = slots_narrow
            .iter()
            .filter(|s| {
                matches!(
                    s.item,
                    CleanTopBarItem::HiddenTray
                        | CleanTopBarItem::Volume
                        | CleanTopBarItem::Wifi
                        | CleanTopBarItem::Battery
                        | CleanTopBarItem::Search
                        | CleanTopBarItem::ControlCenter
                        | CleanTopBarItem::Clock
                )
            })
            .map(|s| s.rect.left)
            .fold(f32::MAX, f32::min);
        assert!(
            max_left_r + 8.0 <= min_right_l,
            "left global menus (right={max_left_r}) must never overlap right status wing (left={min_right_l})"
        );
    }

    #[test]
    fn tier2_uia_menubar_discovery_skips_system_bar_and_reads_all_items() {
        use std::sync::mpsc;
        use windows::core::w;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
            DestroyWindow, DispatchMessageW, GetMessageW, PostThreadMessageW, RegisterClassW,
            ShowWindow, TranslateMessage, CS_HREDRAW, MF_POPUP, MF_STRING, MSG, SW_SHOWNOACTIVATE,
            WINDOW_EX_STYLE, WM_QUIT, WNDCLASSW, WS_OVERLAPPEDWINDOW,
        };

        unsafe extern "system" fn uia_test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            DefWindowProcW(hwnd, msg, wp, lp)
        }

        // Host the test window on its own pumping thread so cross-thread UIA queries succeed
        // identically to real external Windows applications.
        let (tx, rx) = mpsc::channel::<(isize, u32)>();
        let ui_thread = thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = w!("AutumnGlobalMenuUiaTestWnd");
            let wc = WNDCLASSW {
                style: CS_HREDRAW,
                lpfnWndProc: Some(uia_test_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hbar = CreateMenu().expect("CreateMenu");
            for (idx, title) in [
                "&File",
                "&Edit",
                "&Clip",
                "&Sequence",
                "&Markers",
                "&Graphics",
                "&Window",
                "&Help",
            ]
            .iter()
            .enumerate()
            {
                let hsub = CreatePopupMenu().expect("CreatePopupMenu");
                let _ = AppendMenuW(hsub, MF_STRING, 3000 + idx, w!("&Action\tCtrl+S"));
                let wide = crate::config::to_wide(title);
                let _ = AppendMenuW(
                    hbar,
                    MF_POPUP,
                    hsub.0 as usize,
                    windows::core::PCWSTR(wide.as_ptr()),
                );
            }

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                cls,
                w!("Premiere Pro UIA Test"),
                WS_OVERLAPPEDWINDOW,
                20,
                20,
                720,
                300,
                None,
                Some(hbar),
                Some(hinst.into()),
                None,
            )
            .expect("CreateWindowExW");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let tid = GetCurrentThreadId();
            let _ = tx.send((hwnd.0 as isize, tid));

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = DestroyWindow(hwnd);
        });

        let (raw_hwnd, ui_tid) = rx.recv_timeout(Duration::from_secs(5)).expect("window ready");
        thread::sleep(Duration::from_millis(60));

        let (msaa_labels, found_labels): (Vec<String>, Vec<String>) = unsafe {
            let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let hw = HWND(raw_hwnd as *mut _);
            let msaa = read_msaa_top_menu_bar(hw)
                .map(|items| items.into_iter().map(|i| i.label).collect())
                .unwrap_or_default();
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("CUIAutomation");
            let walker = uia.ControlViewWalker().expect("ControlViewWalker");
            let res = find_uia_app_menubar(&uia, &walker, hw, 800);
            let labels = res
                .map(|(_, items)| items.into_iter().map(|i| i.label).collect())
                .unwrap_or_default();
            drop(walker);
            drop(uia);
            if com_ok {
                CoUninitialize();
            }
            (msaa, labels)
        };

        unsafe {
            let _ = PostThreadMessageW(ui_tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = ui_thread.join();

        let expected = vec![
            "File", "Edit", "Clip", "Sequence", "Markers", "Graphics", "Window", "Help",
        ];
        assert_eq!(
            msaa_labels, expected,
            "Tier 1.5 MSAA (OBJID_MENU) must discover all 8 real menu items"
        );
        assert_eq!(
            found_labels, expected,
            "Tier 2 UIA must discover all 8 real menu items and skip the System menu bar"
        );
    }
}
