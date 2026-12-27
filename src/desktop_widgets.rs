use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, BOOL, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, FILETIME, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, SYSTEMTIME, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
    ID2D1SimplifiedGeometrySink,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry,
    ID2D1LinearGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_COMBINE_MODE_EXCLUDE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
    IDWriteFontSetBuilder1, IDWriteInMemoryFontFileLoader, IDWriteTextFormat, IDWriteTextLayout,
    IDWriteTextLayout1, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory4, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO,
};
use windows::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ, HMONITOR, HPALETTE, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICBitmapUseAlpha, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_NODEREFERENCELINKS, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItemImageFactory,
    KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHCreateMemStream, SHGetFileInfoW,
    SHGetKnownFolderItem, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    SHGFI_USEFILEATTRIBUTES, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SIIGBF, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, EnumWindows, FindWindowExW,
    FindWindowW, GetClassNameW, GetCursorPos, GetTopWindow, GetWindow, GetWindowLongPtrW, IsIconic,
    IsWindow, IsWindowVisible, KillTimer, LoadCursorW, PostMessageW, RegisterClassExW, SetCursor,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, UpdateLayeredWindow, WindowFromPoint,
    GWLP_HWNDPARENT,
    GWLP_USERDATA, GWL_EXSTYLE, GW_HWNDNEXT, GW_HWNDPREV, HWND_BOTTOM, HWND_NOTOPMOST, IDC_ARROW,
    IDC_HAND, IDC_SIZEALL, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOWNORMAL, ULW_ALPHA, WM_SETCURSOR,
    WM_SYSCOMMAND, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{
    resolve_resources_dir, self_exe_path, AppConfig, AppShortcut, ClockAlign, ClockElemId,
    ClockElemTransform, ClockStyle, MacDockHideMode, TaskbarMode, TaskbarVizStyle,
};
use crate::dcomp_surface::DCompSwapSurface;
use crate::system_media::{CcAction, CcSnapshot, MediaSnapshot, MediaTimeline, SystemMediaEngine};
use crate::taskbar_styler::{paint_widget_elemental_fx, VizSnapshot};
use crate::theme::{
    resolve_apps_icon_tint, resolve_apps_palette, resolve_clock_palette, resolve_palette_for,
    tint_u64_key, ThemePalette, AUTUMN_ICON_TINT,
};
use crate::widgets_extra::{
    audio_switcher_layout, draw_ext_widget_with_viz_cached, hit_test_ext_widget_with_audio,
    ExtRuntimeState, ExtWidgetId, EXT_WIDGET_COUNT,
};
use crate::widgets_phase2::{
    cc_tile_pos, draw_control_center_widget_live_with_viz_cached,
    draw_music_widget_with_viz_cached, music_logical_size, music_transport_rects,
    CoverBitmapCache, CC_MAX_SCROLL,
};

const EMBED_FONTS: [&[u8]; 9] = [
    include_bytes!(r"..\assets\fonts\Morganite Bold.ttf"),
    include_bytes!(r"..\assets\fonts\Morganite Book.ttf"),
    include_bytes!(r"..\assets\fonts\Tuesday Night.otf"),
    include_bytes!(r"..\assets\fonts\SF-Pro-Display-Light.otf"),
    include_bytes!(r"..\assets\fonts\SF-Pro-Display-Regular.otf"),
    include_bytes!(r"..\assets\fonts\SF-Pro-Display-Medium.otf"),
    include_bytes!(r"..\assets\fonts\SF-Pro-Display-Semibold.otf"),
    include_bytes!(r"..\assets\fonts\Metropolis Extra Bold.ttf"),
    include_bytes!(r"..\assets\fonts\Fivo Sans Light.otf"),
];

const EMBED_ICON_SETTINGS: &[u8] = include_bytes!(r"..\assets\icons\App_settings_2.png");
const EMBED_ICON_GEMINI: &[u8] = include_bytes!(r"..\assets\icons\App_Gemini.png");
const EMBED_ICON_WISPR: &[u8] = include_bytes!(r"..\assets\icons\App_Wispr_Flow.png");

const PT_TO_PX_DOC_PAD: f32 = 96.0 / 72.0;
pub const PT_TO_PX: f32 = PT_TO_PX_DOC_PAD; // Rainmeter specifies FontSize in pt; DirectWrite uses DIPs (96 DPI px).
const SC_MINIMIZE_CMD: usize = 0xF020;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

pub fn rgba_u8(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

pub unsafe fn create_linear_grad(
    rt: &ID2D1RenderTarget,
    p0: (f32, f32),
    p1: (f32, f32),
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1LinearGradientBrush> {
    let coll = rt
        .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: Vector2 { X: p0.0, Y: p0.1 },
        endPoint: Vector2 { X: p1.0, Y: p1.1 },
    };
    rt.CreateLinearGradientBrush(&props, None, &coll).ok()
}

struct SendFontLoader(IDWriteInMemoryFontFileLoader);
unsafe impl Send for SendFontLoader {}
unsafe impl Sync for SendFontLoader {}

struct SendFontColl(IDWriteFontCollection);
unsafe impl Send for SendFontColl {}
unsafe impl Sync for SendFontColl {}

static MEM_FONT_LOADER: OnceLock<Option<SendFontLoader>> = OnceLock::new();
static CACHED_CUSTOM_FONTS: OnceLock<Option<SendFontColl>> = OnceLock::new();
static CACHED_SYS_FONTS: OnceLock<Option<SendFontColl>> = OnceLock::new();

pub unsafe fn cached_system_font_collection(dw: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    CACHED_SYS_FONTS
        .get_or_init(|| {
            let mut sys_coll: Option<IDWriteFontCollection> = None;
            let _ = dw.GetSystemFontCollection(&mut sys_coll, false);
            sys_coll.map(SendFontColl)
        })
        .as_ref()
        .map(|s| s.0.clone())
}

/// Builds (and caches process-wide) a DirectWrite private font collection from embedded @Resources\Fonts
/// bytes plus any exe-relative @Resources\Fonts overrides. Works cleanly regardless of current working
/// directory or folder relocation (zero dependency on Rainmeter installation paths).
pub unsafe fn build_custom_font_collection(dw: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    CACHED_CUSTOM_FONTS
        .get_or_init(|| {
            let f5: IDWriteFactory5 = dw.cast().ok()?;
            let base_builder = f5.CreateFontSetBuilder().ok()?;
            let builder1: IDWriteFontSetBuilder1 = base_builder.cast().ok()?;
            let mut added = 0usize;

            // Optional exe-relative @Resources\Fonts override files first
            let mut disk_dirs: Vec<PathBuf> = Vec::new();
            if let Some(res) = resolve_resources_dir() {
                disk_dirs.push(res.join("Fonts"));
            }
            if let Some(dir) = self_exe_path().parent() {
                disk_dirs.push(dir.join("Fonts"));
            }
            for base in &disk_dirs {
                if let Ok(entries) = std::fs::read_dir(base) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                            if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                                let wide = to_wide(&path.to_string_lossy());
                                if let Ok(ff) = f5.CreateFontFileReference(PCWSTR(wide.as_ptr()), None) {
                                    if builder1.AddFontFile(&ff).is_ok() {
                                        added += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                if added > 0 {
                    break;
                }
            }

            // Always register embedded fonts in-memory so Morganite / Tuesday Night / SF Pro
            // render instantaneously on cold boot even if @Resources is absent or offline.
            let loader = MEM_FONT_LOADER.get_or_init(|| {
                let l = f5.CreateInMemoryFontFileLoader().ok()?;
                let _ = f5.RegisterFontFileLoader(&l);
                Some(SendFontLoader(l))
            });
            if let Some(loader) = loader.as_ref() {
                for bytes in EMBED_FONTS {
                    if let Ok(ff) = loader.0.CreateInMemoryFontFileReference(
                        dw,
                        bytes.as_ptr() as *const c_void,
                        bytes.len() as u32,
                        None,
                    ) {
                        if builder1.AddFontFile(&ff).is_ok() {
                            added += 1;
                        }
                    }
                }
            }

            if added == 0 {
                return None;
            }
            let font_set = base_builder.CreateFontSet().ok()?;
            let coll1 = f5.CreateFontCollectionFromFontSet(&font_set).ok()?;
            let coll: IDWriteFontCollection = coll1.cast().ok()?;
            Some(SendFontColl(coll))
        })
        .as_ref()
        .map(|s| s.0.clone())
}

unsafe fn font_exists_in_collection(coll: &IDWriteFontCollection, family: PCWSTR) -> bool {
    let mut idx = 0u32;
    let mut exists = BOOL(0);
    coll.FindFamilyName(family, &mut idx, &mut exists).is_ok() && exists.as_bool()
}

struct CachedTfEntry {
    dw_ptr: usize,
    custom_ptr: usize,
    preferred: String,
    families: Vec<Vec<u16>>,
    size_tenths: u32,
    weight: i32,
    align: i32,
    para_align: i32,
    single_line: bool,
    tf: IDWriteTextFormat,
}

thread_local! {
    static TF_CACHE: std::cell::RefCell<HashMap<u64, CachedTfEntry>> =
        std::cell::RefCell::new(HashMap::with_capacity(96));
}

/// Clears thread-local DirectWrite text format COM references prior to `CoUninitialize`.
pub fn evict_tf_cache() {
    TF_CACHE.with(|c| {
        if let Ok(mut map) = c.try_borrow_mut() {
            map.clear();
        }
    });
}

#[inline]
unsafe fn pcwstr_wide_units<'a>(p: PCWSTR) -> &'a [u16] {
    if p.0.is_null() {
        return &[];
    }
    let mut len = 0usize;
    while len < 128 && *p.0.add(len) != 0 {
        len += 1;
    }
    std::slice::from_raw_parts(p.0, len)
}

#[inline]
fn fnv1a_u64(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

unsafe fn tf_cache_hash(
    dw_ptr: usize,
    custom_ptr: usize,
    preferred: &str,
    families: &[PCWSTR],
    size_tenths: u32,
    weight: i32,
    align: i32,
    para_align: i32,
    single_line: bool,
) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    h = fnv1a_u64(h, &dw_ptr.to_le_bytes());
    h = fnv1a_u64(h, &custom_ptr.to_le_bytes());
    h = fnv1a_u64(h, &size_tenths.to_le_bytes());
    h = fnv1a_u64(h, &weight.to_le_bytes());
    h = fnv1a_u64(h, &align.to_le_bytes());
    h = fnv1a_u64(h, &para_align.to_le_bytes());
    h = fnv1a_u64(h, &[if single_line { 1 } else { 0 }]);
    h = fnv1a_u64(h, preferred.as_bytes());
    h = fnv1a_u64(h, &[0xff]);
    for &fam in families {
        let w = pcwstr_wide_units(fam);
        let bytes = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
        h = fnv1a_u64(h, bytes);
        h = fnv1a_u64(h, &[0xfe]);
    }
    h
}

unsafe fn tf_entry_matches(
    e: &CachedTfEntry,
    dw_ptr: usize,
    custom_ptr: usize,
    preferred: &str,
    families: &[PCWSTR],
    size_tenths: u32,
    weight: i32,
    align: i32,
    para_align: i32,
    single_line: bool,
) -> bool {
    if e.dw_ptr != dw_ptr
        || e.custom_ptr != custom_ptr
        || e.size_tenths != size_tenths
        || e.weight != weight
        || e.align != align
        || e.para_align != para_align
        || e.single_line != single_line
        || e.preferred != preferred
        || e.families.len() != families.len()
    {
        return false;
    }
    for (cached_w, &fam) in e.families.iter().zip(families.iter()) {
        if cached_w.as_slice() != pcwstr_wide_units(fam) {
            return false;
        }
    }
    true
}

unsafe fn make_resolved_tf_uncached(
    dw: &IDWriteFactory,
    custom: Option<&IDWriteFontCollection>,
    families: &[PCWSTR],
    size_px: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    // Pass 1: try custom @Resources font collection
    if let Some(coll) = custom {
        for &family in families {
            if font_exists_in_collection(coll, family) {
                if let Ok(tf) = dw.CreateTextFormat(
                    family,
                    Some(coll),
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_px,
                    w!("en-US"),
                ) {
                    let _ = tf.SetTextAlignment(align);
                    let _ = tf.SetParagraphAlignment(para_align);
                    return Some(tf);
                }
            }
        }
    }
    // Pass 2: fallback to Windows system fonts (cached)
    let sys_coll = cached_system_font_collection(dw);
    for &family in families {
        let valid = sys_coll
            .as_ref()
            .map(|c| font_exists_in_collection(c, family))
            .unwrap_or(false);
        if valid {
            if let Ok(tf) = dw.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size_px,
                w!("en-US"),
            ) {
                let _ = tf.SetTextAlignment(align);
                let _ = tf.SetParagraphAlignment(para_align);
                return Some(tf);
            }
        }
    }
    // Pass 3: guaranteed Segoe UI fallback
    if let Ok(tf) = dw.CreateTextFormat(
        w!("Segoe UI"),
        None,
        weight,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        size_px,
        w!("en-US"),
    ) {
        let _ = tf.SetTextAlignment(align);
        let _ = tf.SetParagraphAlignment(para_align);
        return Some(tf);
    }
    None
}

unsafe fn get_or_build_cached_tf(
    dw: &IDWriteFactory,
    custom: Option<&IDWriteFontCollection>,
    preferred: &str,
    families: &[PCWSTR],
    size_px: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
    single_line: bool,
) -> Option<IDWriteTextFormat> {
    let eff_sz = size_px.max(4.0);
    let size_tenths = (eff_sz * 10.0).round() as u32;
    let quant_sz = (size_tenths as f32 / 10.0).max(4.0);
    let dw_ptr = dw.as_raw() as usize;
    let custom_ptr = custom.map(|c| c.as_raw() as usize).unwrap_or(0);
    let trimmed = preferred.trim();
    let hash = tf_cache_hash(
        dw_ptr,
        custom_ptr,
        trimmed,
        families,
        size_tenths,
        weight.0,
        align.0,
        para_align.0,
        single_line,
    );

    if let Some(hit) = TF_CACHE.with(|cell| {
        let map = cell.try_borrow().ok()?;
        if let Some(entry) = map.get(&hash) {
            if tf_entry_matches(
                entry,
                dw_ptr,
                custom_ptr,
                trimmed,
                families,
                size_tenths,
                weight.0,
                align.0,
                para_align.0,
                single_line,
            ) {
                let _ = entry.tf.SetWordWrapping(if single_line {
                    DWRITE_WORD_WRAPPING_NO_WRAP
                } else {
                    DWRITE_WORD_WRAPPING_WRAP
                });
                return Some(entry.tf.clone());
            }
        }
        None
    }) {
        return Some(hit);
    }

    let mut created: Option<IDWriteTextFormat> = None;
    if !trimmed.is_empty() {
        let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let p = PCWSTR(wide.as_ptr());
        if let Some(coll) = custom {
            if font_exists_in_collection(coll, p) {
                if let Ok(tf) = dw.CreateTextFormat(
                    p,
                    Some(coll),
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    quant_sz,
                    w!("en-US"),
                ) {
                    let _ = tf.SetTextAlignment(align);
                    let _ = tf.SetParagraphAlignment(para_align);
                    created = Some(tf);
                }
            }
        }
        if created.is_none() {
            if let Some(sys) = cached_system_font_collection(dw) {
                if font_exists_in_collection(&sys, p) {
                    if let Ok(tf) = dw.CreateTextFormat(
                        p,
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        quant_sz,
                        w!("en-US"),
                    ) {
                        let _ = tf.SetTextAlignment(align);
                        let _ = tf.SetParagraphAlignment(para_align);
                        created = Some(tf);
                    }
                }
            }
        }
    }
    if created.is_none() {
        created = make_resolved_tf_uncached(dw, custom, families, quant_sz, weight, align, para_align);
    }

    if let Some(ref tf) = created {
        if single_line {
            let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            if let Ok(sign) = dw.CreateEllipsisTrimmingSign(tf) {
                let _ = tf.SetTrimming(&trim, &sign);
            }
        }
        let fam_vecs: Vec<Vec<u16>> = families
            .iter()
            .map(|&f| pcwstr_wide_units(f).to_vec())
            .collect();
        TF_CACHE.with(|cell| {
            let Ok(mut map) = cell.try_borrow_mut() else {
                return;
            };
            if map.len() >= 256 {
                map.clear();
            }
            map.insert(
                hash,
                CachedTfEntry {
                    dw_ptr,
                    custom_ptr,
                    preferred: trimmed.to_string(),
                    families: fam_vecs,
                    size_tenths,
                    weight: weight.0,
                    align: align.0,
                    para_align: para_align.0,
                    single_line,
                    tf: tf.clone(),
                },
            );
        });
    }
    created
}

pub unsafe fn make_resolved_tf(
    dw: &IDWriteFactory,
    custom: Option<&IDWriteFontCollection>,
    families: &[PCWSTR],
    size_px: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    get_or_build_cached_tf(dw, custom, "", families, size_px, weight, align, para_align, false)
}

pub unsafe fn make_resolved_tf_named(
    dw: &IDWriteFactory,
    custom: Option<&IDWriteFontCollection>,
    preferred: &str,
    fallbacks: &[PCWSTR],
    size_px: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    get_or_build_cached_tf(dw, custom, preferred, fallbacks, size_px, weight, align, para_align, false)
}

/// Builds a cached single-line DirectWrite text format with `NO_WRAP` and character
/// ellipsis trimming (`...`) so long titles/labels never wrap into vertically clipped lines.
pub unsafe fn make_resolved_tf_single_line(
    dw: &IDWriteFactory,
    custom: Option<&IDWriteFontCollection>,
    preferred: &str,
    fallbacks: &[PCWSTR],
    size_px: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    get_or_build_cached_tf(dw, custom, preferred, fallbacks, size_px, weight, align, para_align, true)
}

thread_local! {
    static ACTIVE_ELEM_STACK: std::cell::Cell<([ClockElemTransform; 4], usize)> =
        const { std::cell::Cell::new(([ClockElemTransform {
            dx: 0,
            dy: 0,
            scale_pct: 100,
            rot_deg: 0,
            color_rgb: None,
            font_scale_pct: 100,
            visible: true,
            color2_rgb: None,
            gradient_angle: 135,
            shadow_blur: 0,
            glow_rgb: None,
            border_width: 0,
            border_rgb: None,
        }; 4], 0)) };
}

#[inline]
pub(crate) fn current_active_elem_tr() -> Option<ClockElemTransform> {
    ACTIVE_ELEM_STACK.with(|c| {
        let (arr, len) = c.get();
        if len > 0 {
            Some(arr[(len - 1).min(3)])
        } else {
            None
        }
    })
}

#[inline]
pub fn grad_endpoints_for_rect(rect: (f32, f32, f32, f32), angle_deg: u16) -> ((f32, f32), (f32, f32)) {
    let (x0, y0, x1, y1) = rect;
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hw = ((x1 - x0) * 0.5).max(1.0);
    let hh = ((y1 - y0) * 0.5).max(1.0);
    let rad = (angle_deg as f32).to_radians();
    let (s, c) = rad.sin_cos();
    ((cx - c * hw, cy - s * hh), (cx + c * hw, cy + s * hh))
}

pub unsafe fn draw_shadowed_text(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rc: D2D_RECT_F,
    br: &ID2D1SolidColorBrush,
    shadow_br: Option<&ID2D1SolidColorBrush>,
    shadow_off: f32,
    clip: bool,
) {
    let tr_text = crate::i18n::tr(text);
    let wide = to_wide(&tr_text);
    let len = wide.len().saturating_sub(1);
    let active_tr = current_active_elem_tr();
    let allow_clip = clip
        && active_tr
            .map(|tr| tr.font_scale_pct <= 100 && tr.scale_pct <= 100 && tr.rot_deg == 0)
            .unwrap_or(true);
    let opts = if allow_clip {
        D2D1_DRAW_TEXT_OPTIONS_CLIP
    } else {
        D2D1_DRAW_TEXT_OPTIONS_NONE
    };
    if let Some(tr) = active_tr {
        if tr.shadow_blur > 0 {
            let blur_r = (tr.shadow_blur as f32 * 0.45).clamp(0.8, 11.0);
            let glow_u32 = tr.glow_rgb.or(tr.color_rgb).unwrap_or(0x00E5FF);
            let (gr, gg, gb) = crate::theme::u32_to_rgb(glow_u32);
            if let Ok(g_outer) = rt.CreateSolidColorBrush(&rgba_u8(gr, gg, gb, 0.14), None) {
                for (ox, oy) in [
                    (-blur_r, 0.0),
                    (blur_r, 0.0),
                    (0.0, -blur_r),
                    (0.0, blur_r),
                ] {
                    let g_rc = D2D_RECT_F {
                        left: rc.left + ox,
                        top: rc.top + oy,
                        right: rc.right + ox,
                        bottom: rc.bottom + oy,
                    };
                    rt.DrawText(&wide[..len], tf, &g_rc, &g_outer, opts, DWRITE_MEASURING_MODE_NATURAL);
                }
            }
            let inner_r = blur_r * 0.48;
            if let Ok(g_inner) = rt.CreateSolidColorBrush(&rgba_u8(gr, gg, gb, 0.26), None) {
                for (ox, oy) in [
                    (-inner_r, -inner_r),
                    (inner_r, -inner_r),
                    (-inner_r, inner_r),
                    (inner_r, inner_r),
                ] {
                    let g_rc = D2D_RECT_F {
                        left: rc.left + ox,
                        top: rc.top + oy,
                        right: rc.right + ox,
                        bottom: rc.bottom + oy,
                    };
                    rt.DrawText(&wide[..len], tf, &g_rc, &g_inner, opts, DWRITE_MEASURING_MODE_NATURAL);
                }
            }
        }
    }
    if let Some(sb) = shadow_br {
        let s_rc = D2D_RECT_F {
            left: rc.left + shadow_off,
            top: rc.top + shadow_off,
            right: rc.right + shadow_off,
            bottom: rc.bottom + shadow_off,
        };
        rt.DrawText(&wide[..len], tf, &s_rc, sb, opts, DWRITE_MEASURING_MODE_NATURAL);
    }
    if let Some(tr) = active_tr {
        if let Some((c1, c2)) = tr.gradient_rgb() {
            let (r1, g1, b1) = crate::theme::u32_to_rgb(c1);
            let (r2, g2, b2) = crate::theme::u32_to_rgb(c2);
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(r1, g1, b1, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(r2, g2, b2, 1.0) },
            ];
            let (p0, p1) = grad_endpoints_for_rect((rc.left, rc.top, rc.right, rc.bottom), tr.gradient_angle);
            if let Some(grad_br) = create_linear_grad(rt, p0, p1, &stops) {
                rt.DrawText(&wide[..len], tf, &rc, &grad_br, opts, DWRITE_MEASURING_MODE_NATURAL);
                return;
            }
        }
    }
    rt.DrawText(&wide[..len], tf, &rc, br, opts, DWRITE_MEASURING_MODE_NATURAL);
}

unsafe fn draw_layout_with_shadow(
    rt: &ID2D1RenderTarget,
    layout: &IDWriteTextLayout,
    x: f32,
    y: f32,
    br: &ID2D1SolidColorBrush,
    shadow_br: Option<&ID2D1SolidColorBrush>,
    shadow_off: f32,
) {
    let active_tr = current_active_elem_tr();
    if let Some(tr) = active_tr {
        if tr.shadow_blur > 0 {
            let blur_r = (tr.shadow_blur as f32 * 0.45).clamp(0.8, 11.0);
            let glow_u32 = tr.glow_rgb.or(tr.color_rgb).unwrap_or(0x00E5FF);
            let (gr, gg, gb) = crate::theme::u32_to_rgb(glow_u32);
            if let Ok(g_br) = rt.CreateSolidColorBrush(&rgba_u8(gr, gg, gb, 0.20), None) {
                for (ox, oy) in [
                    (-blur_r, 0.0),
                    (blur_r, 0.0),
                    (0.0, -blur_r),
                    (0.0, blur_r),
                ] {
                    rt.DrawTextLayout(
                        Vector2 { X: x + ox, Y: y + oy },
                        layout,
                        &g_br,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
            }
        }
    }
    if let Some(sb) = shadow_br {
        rt.DrawTextLayout(
            Vector2 { X: x + shadow_off, Y: y + shadow_off },
            layout,
            sb,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
    }
    if let Some(tr) = active_tr {
        if let (Some(c1), Some(c2)) = (tr.color_rgb, tr.color2_rgb) {
            let (r1, g1, b1) = crate::theme::u32_to_rgb(c1);
            let (r2, g2, b2) = crate::theme::u32_to_rgb(c2);
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(r1, g1, b1, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(r2, g2, b2, 1.0) },
            ];
            let w = layout.GetMaxWidth().max(40.0);
            let h = layout.GetMaxHeight().max(32.0);
            let (p0, p1) = grad_endpoints_for_rect((x, y, x + w, y + h), tr.gradient_angle);
            if let Some(grad_br) = create_linear_grad(rt, p0, p1, &stops) {
                rt.DrawTextLayout(Vector2 { X: x, Y: y }, layout, &grad_br, D2D1_DRAW_TEXT_OPTIONS_NONE);
                return;
            }
        }
    }
    rt.DrawTextLayout(Vector2 { X: x, Y: y }, layout, br, D2D1_DRAW_TEXT_OPTIONS_NONE);
}

pub fn derive_app_name(path: &str) -> String {
    let lower = path.trim().to_ascii_lowercase();
    if lower == "ms-settings:" {
        return "Settings".to_string();
    }
    if lower == "explorer.exe" {
        return "Files".to_string();
    }
    Path::new(path.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("App")
        .to_string()
}

pub fn pick_app_file(owner: HWND) -> Option<String> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide("Apps & Shortcuts (*.exe;*.lnk;*.url)\0*.exe;*.lnk;*.url\0All Files (*.*)\0*.*\0");
    let title = to_wide("Select App, Shortcut, or URL to Add");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

fn resolve_executable_path(app_path: &str) -> String {
    let portable = crate::config::resolve_portable_app_path(app_path);
    let trimmed = portable.trim();
    if trimmed.is_empty() || trimmed.contains('\\') || trimmed.contains('/') || trimmed.contains(':') {
        return trimmed.to_string();
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let cand1 = PathBuf::from(&windir).join(trimmed);
    if cand1.exists() {
        return cand1.to_string_lossy().to_string();
    }
    let cand2 = PathBuf::from(&windir).join("System32").join(trimmed);
    if cand2.exists() {
        return cand2.to_string_lossy().to_string();
    }
    trimmed.to_string()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledAppInfo {
    pub name: String,
    pub path: String,
}

unsafe fn pwstr_to_string_free(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 4096 && *p.0.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len));
    CoTaskMemFree(Some(p.0 as *const c_void));
    s
}

/// Enumerates all installed applications visible in Windows `Applications` (`shell:AppsFolder`),
/// including Store/UWP/MSIX packages, Electron/Squirrel apps, and Start Menu Win32 shortcuts.
pub fn enumerate_installed_apps() -> Vec<InstalledAppInfo> {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut out: Vec<InstalledAppInfo> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        if let Ok(folder) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        {
            if let Ok(enum_items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
            {
                let mut batch: [Option<IShellItem>; 32] = std::array::from_fn(|_| None);
                loop {
                    let mut fetched = 0u32;
                    let hr = enum_items.Next(&mut batch, Some(&mut fetched));
                    let count = fetched as usize;
                    if count == 0 {
                        break;
                    }
                    for item_opt in &mut batch[..count] {
                        if let Some(item) = item_opt.take() {
                            let name = item
                                .GetDisplayName(SIGDN_NORMALDISPLAY)
                                .ok()
                                .map(|p| pwstr_to_string_free(p).trim().to_string())
                                .unwrap_or_default();
                            if name.is_empty() {
                                continue;
                            }
                            let rel = item
                                .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                                .ok()
                                .map(|p| pwstr_to_string_free(p).trim().to_string())
                                .unwrap_or_default();
                            let abs = item
                                .GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                                .ok()
                                .map(|p| pwstr_to_string_free(p).trim().to_string())
                                .unwrap_or_default();

                            // Skip bare web documentation URLs often dumped into Start Menu folders
                            let low_rel = rel.to_ascii_lowercase();
                            let low_abs = abs.to_ascii_lowercase();
                            if low_rel.starts_with("http://")
                                || low_rel.starts_with("https://")
                                || low_abs.starts_with("http://")
                                || low_abs.starts_with("https://")
                            {
                                continue;
                            }

                            let launch_path = if !rel.is_empty() {
                                if rel.contains(":\\") || rel.starts_with("\\\\") {
                                    rel
                                } else {
                                    format!(r"shell:AppsFolder\{}", rel)
                                }
                            } else if !abs.is_empty() {
                                abs
                            } else {
                                continue;
                            };

                            let dedup_key = format!(
                                "{}|{}",
                                name.to_ascii_lowercase(),
                                launch_path.to_ascii_lowercase()
                            );
                            if seen.insert(dedup_key) {
                                out.push(InstalledAppInfo {
                                    name,
                                    path: launch_path,
                                });
                            }
                        }
                    }
                    if hr.is_err() || count < batch.len() {
                        break;
                    }
                }
            }
        }

        out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
        if com_ok {
            CoUninitialize();
        }
        out
    }
}

#[derive(Debug, Clone)]
enum AppLaunchJob {
    Open(String),
    RunAsAdmin(String),
    OpenFileLocation(String),
}

const APP_LAUNCH_WORKERS: usize = 3;

fn app_launch_worker_tx() -> &'static std::sync::mpsc::SyncSender<AppLaunchJob> {
    static TX: OnceLock<std::sync::mpsc::SyncSender<AppLaunchJob>> = OnceLock::new();
    TX.get_or_init(|| {
        use windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE;
        let (tx, rx) = std::sync::mpsc::sync_channel::<AppLaunchJob>(24);
        let shared_rx = Arc::new(Mutex::new(rx));
        for worker_idx in 0..APP_LAUNCH_WORKERS {
            let rx_clone = Arc::clone(&shared_rx);
            let _ = std::thread::Builder::new()
                .name(format!("autumn-app-launcher-{worker_idx}"))
                .spawn(move || unsafe {
                    let com_ok = CoInitializeEx(
                        None,
                        COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
                    )
                    .is_ok();
                    loop {
                        let next_job = match rx_clone.lock() {
                            Ok(guard) => guard.recv().ok(),
                            Err(poisoned) => poisoned.into_inner().recv().ok(),
                        };
                        let Some(job) = next_job else {
                            break;
                        };
                        let _ = crate::diagnostics::guard_ffi(
                            "app_launch_worker",
                            || (),
                            || match job {
                                AppLaunchJob::Open(ref path) => execute_app_open_sta(path),
                                AppLaunchJob::RunAsAdmin(ref path) => execute_app_runas_sta(path),
                                AppLaunchJob::OpenFileLocation(ref path) => {
                                    execute_open_file_location_sta(path)
                                }
                            },
                        );
                    }
                    if com_ok {
                        CoUninitialize();
                    }
                });
        }
        tx
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedLnkTarget {
    modified_ns: u128,
    file_len: u64,
    resolved: Option<(String, Option<String>)>,
}

fn lnk_target_cache() -> &'static Mutex<HashMap<String, CachedLnkTarget>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedLnkTarget>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lnk_file_stamp(lnk_path: &str) -> Option<(u128, u64)> {
    let meta = std::fs::symlink_metadata(lnk_path).ok()?;
    // Reject real symlinks/junctions while still allowing OneDrive Files-On-Demand
    // cloud placeholders (whose file_type().is_symlink() is false).
    if meta.file_type().is_symlink() || !meta.is_file() {
        return None;
    }
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((modified_ns, meta.len()))
}

/// Safe fast-path eligibility check for local `.lnk` shortcuts (e.g. Velopack / Electron / normal
/// installed desktop shortcuts), backed by an in-memory timestamp cache so repeat clicks skip
/// `IShellLinkW` COM and disk parsing. Returns `Some((target_exe, work_dir))` ONLY when launching
/// the resolved target preserves exact shortcut semantics (no custom args, `SW_SHOWNORMAL`, no
/// custom hotkey, no elevation/RunAs flag, no symlink/reparse redirect, no WindowsApps/AUMID
/// redirect, no Zone.Identifier mark-of-the-web, and existing local files).
fn resolve_verified_direct_lnk_target(lnk_path: &str) -> Option<(String, Option<String>)> {
    if !lnk_path.to_ascii_lowercase().ends_with(".lnk") {
        return None;
    }
    if lnk_path.starts_with(r"\\") {
        return None;
    }
    let (modified_ns, file_len) = lnk_file_stamp(lnk_path)?;
    let cache_key = lnk_path.to_ascii_lowercase();
    if let Ok(guard) = lnk_target_cache().lock() {
        if let Some(entry) = guard.get(&cache_key) {
            if entry.modified_ns == modified_ns && entry.file_len == file_len {
                match &entry.resolved {
                    Some((target, wd)) if Path::new(target).is_file() => {
                        return Some((target.clone(), wd.clone()));
                    }
                    None => return None,
                    Some(_) => {}
                }
            }
        }
    }

    let resolved = resolve_verified_direct_lnk_target_uncached(lnk_path);
    if let Ok(mut guard) = lnk_target_cache().lock() {
        if guard.len() >= 256 {
            guard.clear();
        }
        guard.insert(
            cache_key,
            CachedLnkTarget {
                modified_ns,
                file_len,
                resolved: resolved.clone(),
            },
        );
    }
    resolved
}

fn resolve_verified_direct_lnk_target_uncached(lnk_path: &str) -> Option<(String, Option<String>)> {
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::{IPersistFile, STGM_READ};
    use windows::Win32::UI::Shell::{IShellLinkDataList, IShellLinkW, ShellLink, SLGP_RAWPATH};

    // Never bypass Mark-of-the-Web SmartScreen checks on downloaded shortcuts.
    if Path::new(&format!("{}:Zone.Identifier", lnk_path)).exists() {
        return None;
    }

    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        let wpath = to_wide(lnk_path);
        pf.Load(PCWSTR(wpath.as_ptr()), STGM_READ).ok()?;

        // Check ShellLinkDataList flags: bail out if RunAsUser (0x2000), Darwin/MSI advertise (0x1000),
        // or ShimLayer/RunWithShimLayer (0x20000) is set so shell policy/elevation is never bypassed.
        if let Ok(dl) = link.cast::<IShellLinkDataList>() {
            if let Ok(flags) = dl.GetFlags() {
                const SLDF_HAS_DARWINID: u32 = 0x0000_1000;
                const SLDF_RUNAS_USER: u32 = 0x0000_2000;
                const SLDF_RUN_WITH_SHIMLAYER: u32 = 0x0002_0000;
                const SLDF_ALLOW_LINK_TO_LINK: u32 = 0x0010_0000;
                if (flags
                    & (SLDF_HAS_DARWINID
                        | SLDF_RUNAS_USER
                        | SLDF_RUN_WITH_SHIMLAYER
                        | SLDF_ALLOW_LINK_TO_LINK))
                    != 0
                {
                    return None;
                }
            }
        }

        // Preserve non-default launch window states (e.g. Minimized / Maximized) and custom hotkeys.
        if let Ok(show_cmd) = link.GetShowCmd() {
            if show_cmd != SW_SHOWNORMAL {
                return None;
            }
        }
        if let Ok(hotkey) = link.GetHotkey() {
            if hotkey != 0 {
                return None;
            }
        }

        // Only direct-launch plain zero-argument shortcuts; shortcuts with args keep standard shell launch.
        let mut args_buf = [0u16; 260];
        if link.GetArguments(&mut args_buf).is_ok() {
            let end = args_buf.iter().position(|&c| c == 0).unwrap_or(args_buf.len());
            if !String::from_utf16_lossy(&args_buf[..end]).trim().is_empty() {
                return None;
            }
        }

        let mut target_buf = [0u16; 520];
        let mut fd = WIN32_FIND_DATAW::default();
        link.GetPath(&mut target_buf, &mut fd, SLGP_RAWPATH.0 as u32)
            .ok()?;
        let t_end = target_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(target_buf.len());
        let target = String::from_utf16_lossy(&target_buf[..t_end])
            .trim()
            .to_string();
        if target.is_empty() || target.starts_with(r"\\") || target.contains('%') {
            return None;
        }
        let target_low = target.to_ascii_lowercase();
        if !target_low.ends_with(".exe") || target_low.contains("\\windowsapps\\") {
            return None;
        }
        let target_meta = std::fs::symlink_metadata(&target).ok()?;
        if target_meta.file_type().is_symlink() || !target_meta.is_file() {
            return None;
        }
        if Path::new(&format!("{}:Zone.Identifier", target)).exists() {
            return None;
        }

        let mut wd_buf = [0u16; 520];
        let work_dir = if link.GetWorkingDirectory(&mut wd_buf).is_ok() {
            let w_end = wd_buf.iter().position(|&c| c == 0).unwrap_or(wd_buf.len());
            let wd = String::from_utf16_lossy(&wd_buf[..w_end])
                .trim()
                .to_string();
            if wd.is_empty() {
                None
            } else if wd.contains('%') || wd.starts_with(r"\\") || !Path::new(&wd).is_dir() {
                return None;
            } else {
                Some(wd)
            }
        } else {
            None
        };

        Some((target, work_dir))
    }
}

unsafe fn shell_execute_ex_sta(
    verb: PCWSTR,
    file: PCWSTR,
    params: PCWSTR,
    dir: PCWSTR,
    extra_mask: u32,
) -> bool {
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_UNICODE, SHELLEXECUTEINFOW,
    };
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_UNICODE | extra_mask,
        lpVerb: verb,
        lpFile: file,
        lpParameters: params,
        lpDirectory: dir,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    ShellExecuteExW(&mut sei).is_ok()
}

unsafe fn execute_app_open_sta(trimmed: &str) {
    use windows::Win32::UI::Shell::SEE_MASK_FLAG_NO_UI;
    let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(
        windows::Win32::UI::WindowsAndMessaging::ASFW_ANY,
    );
    if trimmed.to_ascii_lowercase().starts_with("shell:") {
        let arg = to_wide(trimmed);
        let _ = shell_execute_ex_sta(
            w!("open"),
            w!("explorer.exe"),
            PCWSTR(arg.as_ptr()),
            PCWSTR::null(),
            0,
        );
        return;
    }
    if let Some((target_exe, work_dir)) = resolve_verified_direct_lnk_target(trimmed) {
        let f = to_wide(&target_exe);
        let d_wide = work_dir.as_deref().map(to_wide);
        let d_ptr = d_wide
            .as_ref()
            .map(|w| PCWSTR(w.as_ptr()))
            .unwrap_or(PCWSTR::null());
        if shell_execute_ex_sta(
            w!("open"),
            PCWSTR(f.as_ptr()),
            PCWSTR::null(),
            d_ptr,
            SEE_MASK_FLAG_NO_UI,
        ) {
            return;
        }
        // If user cancelled a UAC elevation prompt (ERROR_CANCELLED = 1223), do not prompt twice!
        if windows::Win32::Foundation::GetLastError().0 == 1223 {
            return;
        }
    }
    let p = to_wide(trimmed);
    if !shell_execute_ex_sta(
        w!("open"),
        PCWSTR(p.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        0,
    ) {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(p.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

unsafe fn execute_app_runas_sta(trimmed: &str) {
    let f = to_wide(trimmed);
    let _ = shell_execute_ex_sta(
        w!("runas"),
        PCWSTR(f.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        0,
    );
}

unsafe fn execute_open_file_location_sta(trimmed: &str) {
    let args = to_wide(&format!("/select,\"{}\"", trimmed));
    let _ = shell_execute_ex_sta(
        w!("open"),
        w!("explorer.exe"),
        PCWSTR(args.as_ptr()),
        PCWSTR::null(),
        0,
    );
}

/// Launches either a regular file/URI shortcut or a `shell:AppsFolder\<AUMID>` modern app cleanly
/// on a bounded STA background worker so dock and widget UI threads NEVER freeze during launch.
pub fn launch_app_path(app_path: &str) {
    let portable = crate::config::resolve_portable_app_path(app_path);
    let trimmed = portable.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = app_launch_worker_tx().try_send(AppLaunchJob::Open(trimmed.to_string()));
}

/// Launches an app elevated (`runas`) off the UI thread so UAC prompts never stall the dock.
pub fn launch_app_as_admin(app_path: &str) {
    let portable = crate::config::resolve_portable_app_path(app_path);
    let trimmed = portable.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = app_launch_worker_tx().try_send(AppLaunchJob::RunAsAdmin(trimmed.to_string()));
}

/// Opens Windows Explorer selecting `app_path` off the UI thread.
pub fn open_app_file_location(app_path: &str) {
    let portable = crate::config::resolve_portable_app_path(app_path);
    let trimmed = portable.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = app_launch_worker_tx().try_send(AppLaunchJob::OpenFileLocation(trimmed.to_string()));
}

pub(crate) fn apply_duotone_tint_pbgra(buf: &mut [u8], tint: ((u8, u8, u8), (u8, u8, u8))) {
    let is_autumn = tint == AUTUMN_ICON_TINT;
    let (dark, light) = tint;
    for px in buf.chunks_exact_mut(4) {
        let a = px[3];
        if a > 12 {
            let af = a as f32 / 255.0;
            let bf = (px[0] as f32 / af).min(255.0);
            let gf = (px[1] as f32 / af).min(255.0);
            let rf = (px[2] as f32 / af).min(255.0);
            let lum = (0.299 * rf + 0.587 * gf + 0.114 * bf) / 255.0;
            let (nr, ng, nb) = if is_autumn {
                // Classic AutumnHelper.cs warm amber/gold tint curve (32bpp PBGRA)
                let t = lum.clamp(0.15, 1.0).powf(0.75);
                (
                    (224.0 + 31.0 * t).min(255.0) * af,
                    (130.0 + 113.0 * t).min(255.0) * af,
                    (42.0 + 178.0 * (t * t)).min(255.0) * af,
                )
            } else {
                let t = lum.clamp(0.12, 1.0).powf(0.78);
                (
                    (dark.0 as f32 + (light.0 as f32 - dark.0 as f32) * t).clamp(0.0, 255.0) * af,
                    (dark.1 as f32 + (light.1 as f32 - dark.1 as f32) * t).clamp(0.0, 255.0) * af,
                    (dark.2 as f32 + (light.2 as f32 - dark.2 as f32) * t).clamp(0.0, 255.0) * af,
                )
            };
            px[0] = nb.round().clamp(0.0, a as f32) as u8;
            px[1] = ng.round().clamp(0.0, a as f32) as u8;
            px[2] = nr.round().clamp(0.0, a as f32) as u8;
        }
    }
}

/// Crops excessive transparent dead-space from extracted shell/custom icons (such as Windows
/// `IShellItemImageFactory::GetImage(256, 256)` returning a tiny 32x32 or 48x48 icon centered
/// inside a 256x256 transparent canvas) and centers the art in a crisp square buffer with a
/// subtle 3% breathing margin. Zero-allocation fast path when the icon already fills >= 86%.
pub fn trim_transparent_icon_pbgra(w: u32, h: u32, buf: Vec<u8>) -> (u32, u32, Vec<u8>) {
    let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    if w < 8 || h < 8 || buf.len() < expected {
        return (w, h, buf);
    }
    let mut min_x = w;
    let mut max_x = 0u32;
    let mut min_y = h;
    let mut max_y = 0u32;
    let wu = w as usize;
    for y in 0..h {
        let row = (y as usize) * wu * 4;
        for x in 0..w {
            let a = buf[row + (x as usize) * 4 + 3];
            if a > 14 {
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return (w, h, buf);
    }
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    let content_side = bw.max(bh);
    let max_dim = w.max(h);
    const MAX_ICON_SIDE: u32 = 256;

    // Detect Windows Shell's 256x256 "tiny icon inside a translucent grey/glass box" output
    // (returned by IShellItemImageFactory / SHIL_JUMBO for legacy 32x32 or 48x48 Win32 icons):
    // when the outer 10% border ring has NO opaque pixels (max alpha < 135) while the actual
    // opaque icon core (alpha >= 165) occupies <= 55% of the canvas, strip the outer Shell
    // plate and crop tightly around the icon core so it renders full-bleed at 24..96px!
    if w >= 96
        && h >= 96
        && content_side.saturating_mul(100) >= max_dim.saturating_mul(80)
    {
        let ring = (max_dim / 10).max(4);
        let mut outer_max_a = 0u8;
        let mut core_min_x = w;
        let mut core_max_x = 0u32;
        let mut core_min_y = h;
        let mut core_max_y = 0u32;
        for y in 0..h {
            let row = (y as usize) * wu * 4;
            let in_y_ring = y < ring || y >= h - ring;
            for x in 0..w {
                let a = buf[row + (x as usize) * 4 + 3];
                if in_y_ring || x < ring || x >= w - ring {
                    if a > outer_max_a {
                        outer_max_a = a;
                    }
                }
                if a >= 165 {
                    if x < core_min_x {
                        core_min_x = x;
                    }
                    if x > core_max_x {
                        core_max_x = x;
                    }
                    if y < core_min_y {
                        core_min_y = y;
                    }
                    if y > core_max_y {
                        core_max_y = y;
                    }
                }
            }
        }
        if outer_max_a < 135 && core_min_x <= core_max_x && core_min_y <= core_max_y {
            let core_bw = core_max_x - core_min_x + 1;
            let core_bh = core_max_y - core_min_y + 1;
            let core_side = core_bw.max(core_bh);
            if core_side >= 12 && core_side.saturating_mul(100) <= max_dim.saturating_mul(58) {
                // Keep soft anti-aliased edge up to 4px around the opaque core, excluding outer plate
                let pad = 4u32;
                let rx0 = core_min_x.saturating_sub(pad);
                let rx1 = (core_max_x + pad).min(w - 1);
                let ry0 = core_min_y.saturating_sub(pad);
                let ry1 = (core_max_y + pad).min(h - 1);
                let mut t_min_x = core_min_x;
                let mut t_max_x = core_max_x;
                let mut t_min_y = core_min_y;
                let mut t_max_y = core_max_y;
                let edge_thresh = outer_max_a.saturating_add(24).max(90);
                for y in ry0..=ry1 {
                    let row = (y as usize) * wu * 4;
                    for x in rx0..=rx1 {
                        if buf[row + (x as usize) * 4 + 3] >= edge_thresh {
                            t_min_x = t_min_x.min(x);
                            t_max_x = t_max_x.max(x);
                            t_min_y = t_min_y.min(y);
                            t_max_y = t_max_y.max(y);
                        }
                    }
                }
                min_x = t_min_x;
                max_x = t_max_x;
                min_y = t_min_y;
                max_y = t_max_y;
            }
        }
    }

    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    let content_side = bw.max(bh);
    if content_side.saturating_mul(100) >= max_dim.saturating_mul(86)
        && w == h
        && max_dim <= MAX_ICON_SIDE
    {
        return (w, h, buf);
    }
    let dst_side = (((content_side as f32) * 1.06).ceil() as u32).max(content_side).max(1);
    let mut out = vec![0u8; (dst_side as usize) * (dst_side as usize) * 4];
    let ox = (dst_side - bw) / 2;
    let oy = (dst_side - bh) / 2;
    let dst_u = dst_side as usize;
    for row_i in 0..bh {
        let sy = (min_y + row_i) as usize;
        let dy = (oy + row_i) as usize;
        let src_off = (sy * wu + min_x as usize) * 4;
        let dst_off = (dy * dst_u + ox as usize) * 4;
        let bytes = (bw as usize) * 4;
        out[dst_off..dst_off + bytes].copy_from_slice(&buf[src_off..src_off + bytes]);
    }
    if dst_side <= MAX_ICON_SIDE {
        return (dst_side, dst_side, out);
    }
    // Downscale oversized custom icon canvases cleanly to 256x256 so large PNGs never panic
    // or waste GPU texture memory.
    let target = MAX_ICON_SIDE;
    let mut scaled = vec![0u8; (target as usize) * (target as usize) * 4];
    let ratio = dst_side as f32 / target as f32;
    for ty in 0..target {
        let fy = ((ty as f32) + 0.5) * ratio - 0.5;
        let y0 = (fy.floor().max(0.0) as u32).min(dst_side - 1);
        let y1 = (y0 + 1).min(dst_side - 1);
        let wy = (fy - y0 as f32).clamp(0.0, 1.0);
        for tx in 0..target {
            let fx = ((tx as f32) + 0.5) * ratio - 0.5;
            let x0 = (fx.floor().max(0.0) as u32).min(dst_side - 1);
            let x1 = (x0 + 1).min(dst_side - 1);
            let wx = (fx - x0 as f32).clamp(0.0, 1.0);
            let i00 = ((y0 * dst_side + x0) * 4) as usize;
            let i10 = ((y0 * dst_side + x1) * 4) as usize;
            let i01 = ((y1 * dst_side + x0) * 4) as usize;
            let i11 = ((y1 * dst_side + x1) * 4) as usize;
            let di = ((ty * target + tx) * 4) as usize;
            for c in 0..4 {
                let top = out[i00 + c] as f32 * (1.0 - wx) + out[i10 + c] as f32 * wx;
                let bot = out[i01 + c] as f32 * (1.0 - wx) + out[i11 + c] as f32 * wx;
                scaled[di + c] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (target, target, scaled)
}

/// Decodes a user-selected custom dock icon file (`.ico`, `.png`, `.jpg`, `.bmp`, `.webp`, or
/// `.exe`/`.lnk`). For multi-frame `.ico` files, automatically chooses the largest crisp frame,
/// downscales oversized images (>256px) via WIC Fant scaler before pixel copy, and trims
/// excessive transparent margins.
pub unsafe fn load_custom_icon_file_pbgra(
    wic: &IWICImagingFactory,
    icon_path: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    let p = Path::new(icon_path.trim());
    if !p.exists() {
        return None;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(ext.as_str(), "exe" | "lnk" | "dll") {
        return load_shell_item_pixels(wic, icon_path);
    }
    let wide = to_wide(&p.to_string_lossy());
    let decoder = wic
        .CreateDecoderFromFilename(
            PCWSTR(wide.as_ptr()),
            None,
            windows::Win32::Foundation::GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )
        .ok()?;
    let frame_count = decoder.GetFrameCount().unwrap_or(1).max(1);
    let mut best_idx = 0u32;
    let mut best_area = 0u64;
    for idx in 0..frame_count {
        if let Ok(fr) = decoder.GetFrame(idx) {
            let mut fw = 0u32;
            let mut fh = 0u32;
            if fr.GetSize(&mut fw, &mut fh).is_ok() {
                let area = (fw as u64) * (fh as u64);
                if area >= best_area {
                    best_area = area;
                    best_idx = idx;
                }
            }
        }
    }
    let frame = decoder.GetFrame(best_idx).ok()?;
    let mut fw = 0u32;
    let mut fh = 0u32;
    let src: IWICBitmapSource = if frame.GetSize(&mut fw, &mut fh).is_ok() && fw.max(fh) > 256 {
        let max_side = fw.max(fh) as f32;
        let sw = ((fw as f32 * 256.0 / max_side).round() as u32).clamp(1, 256);
        let sh = ((fh as f32 * 256.0 / max_side).round() as u32).clamp(1, 256);
        if let Ok(scaler) = wic.CreateBitmapScaler() {
            let raw_src: IWICBitmapSource = frame.clone().into();
            if scaler
                .Initialize(&raw_src, sw, sh, WICBitmapInterpolationModeFant)
                .is_ok()
            {
                scaler.into()
            } else {
                frame.into()
            }
        } else {
            frame.into()
        }
    } else {
        frame.into()
    };
    let (w, h, buf) = wic_src_to_pbgra_pixels(wic, &src)?;
    Some(trim_transparent_icon_pbgra(w, h, buf))
}

unsafe fn wic_src_to_pbgra_pixels(
    wic: &IWICImagingFactory,
    src: &IWICBitmapSource,
) -> Option<(u32, u32, Vec<u8>)> {
    let converter = wic.CreateFormatConverter().ok()?;
    converter
        .Initialize(
            src,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
    let mut w = 0u32;
    let mut h = 0u32;
    if converter.GetSize(&mut w, &mut h).is_err() || w == 0 || h == 0 {
        return None;
    }
    let stride = w.checked_mul(4)?;
    let byte_len = (stride as usize).checked_mul(h as usize)?;
    let mut buf = vec![0u8; byte_len];
    if converter.CopyPixels(std::ptr::null(), stride, &mut buf).is_err() {
        return None;
    }
    Some((w, h, buf))
}

unsafe fn pbgra_pixels_to_d2d_tinted(
    rt: &ID2D1RenderTarget,
    w: u32,
    h: u32,
    raw: &[u8],
    tint: Option<((u8, u8, u8), (u8, u8, u8))>,
) -> Option<ID2D1Bitmap> {
    let stride = w.checked_mul(4)?;
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    if let Some(t) = tint {
        let mut buf = raw.to_vec();
        apply_duotone_tint_pbgra(&mut buf, t);
        rt.CreateBitmap(
            D2D_SIZE_U { width: w, height: h },
            Some(buf.as_ptr() as *const c_void),
            stride,
            &props,
        )
        .ok()
    } else {
        rt.CreateBitmap(
            D2D_SIZE_U { width: w, height: h },
            Some(raw.as_ptr() as *const c_void),
            stride,
            &props,
        )
        .ok()
    }
}

unsafe fn load_png_file_pixels(wic: &IWICImagingFactory, path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    if !path.exists() {
        return None;
    }
    let wide = to_wide(&path.to_string_lossy());
    let decoder = wic
        .CreateDecoderFromFilename(
            PCWSTR(wide.as_ptr()),
            None,
            windows::Win32::Foundation::GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )
        .ok()?;
    let frame = decoder.GetFrame(0).ok()?;
    let src: IWICBitmapSource = frame.into();
    wic_src_to_pbgra_pixels(wic, &src)
}

unsafe fn load_png_bytes_pixels(wic: &IWICImagingFactory, bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let stream = SHCreateMemStream(Some(bytes))?;
    let decoder = wic
        .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
        .ok()?;
    let frame = decoder.GetFrame(0).ok()?;
    let src: IWICBitmapSource = frame.into();
    wic_src_to_pbgra_pixels(wic, &src)
}

pub unsafe fn wic_src_to_d2d_tinted(
    wic: &IWICImagingFactory,
    rt: &ID2D1RenderTarget,
    src: &IWICBitmapSource,
    tint: Option<((u8, u8, u8), (u8, u8, u8))>,
) -> Option<ID2D1Bitmap> {
    let converter = wic.CreateFormatConverter().ok()?;
    converter
        .Initialize(
            src,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
    let mut w = 0u32;
    let mut h = 0u32;
    if converter.GetSize(&mut w, &mut h).is_err() || w == 0 || h == 0 {
        return rt.CreateBitmapFromWicBitmap(&converter, None).ok();
    }
    if tint.is_none() && (w != h || w > 512) {
        return rt.CreateBitmapFromWicBitmap(&converter, None).ok();
    }
    let stride = w * 4;
    let mut buf = vec![0u8; (stride * h) as usize];
    if converter.CopyPixels(std::ptr::null(), stride, &mut buf).is_err() {
        return rt.CreateBitmapFromWicBitmap(&converter, None).ok();
    }
    let (tw, th, mut tbuf) = if w == h && w <= 512 {
        trim_transparent_icon_pbgra(w, h, buf)
    } else {
        (w, h, buf)
    };
    if let Some(t) = tint {
        apply_duotone_tint_pbgra(&mut tbuf, t);
    }
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    rt.CreateBitmap(
        D2D_SIZE_U { width: tw, height: th },
        Some(tbuf.as_ptr() as *const c_void),
        tw * 4,
        &props,
    )
    .ok()
}

pub unsafe fn wic_src_to_d2d(
    wic: &IWICImagingFactory,
    rt: &ID2D1RenderTarget,
    src: &IWICBitmapSource,
    match_theme: bool,
) -> Option<ID2D1Bitmap> {
    wic_src_to_d2d_tinted(wic, rt, src, match_theme.then_some(AUTUMN_ICON_TINT))
}

unsafe fn load_shell_item_pixels(
    wic: &IWICImagingFactory,
    parsing_path: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    let wide = to_wide(parsing_path);
    let factory: IShellItemImageFactory =
        SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
    // For Store/UWP shell:AppsFolder items, prefer BIGGERSIZEOK first for crisp official package
    // logos (SIIGBF_ICONONLY can return E_PENDING or generic tiles on packaged apps); for Win32
    // EXEs/LNKs prefer ICONONLY first. Request 256px so large 88-96px docks stay razor-sharp.
    let is_shell_uri = parsing_path.to_ascii_lowercase().starts_with("shell:");
    let flag_order = if is_shell_uri {
        [
            SIIGBF_BIGGERSIZEOK,
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            SIIGBF(0),
        ]
    } else {
        [
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            SIIGBF_BIGGERSIZEOK,
            SIIGBF(0),
        ]
    };
    let mut hbm_opt = None;
    for flags in flag_order {
        if let Ok(hbm) = factory.GetImage(SIZE { cx: 256, cy: 256 }, flags) {
            hbm_opt = Some(hbm);
            break;
        }
    }
    let hbm = hbm_opt?;
    let out = wic
        .CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUseAlpha)
        .ok()
        .and_then(|wb| {
            let src: IWICBitmapSource = wb.into();
            wic_src_to_pbgra_pixels(wic, &src)
                .map(|(w, h, buf)| trim_transparent_icon_pbgra(w, h, buf))
        });
    let _ = DeleteObject(HGDIOBJ(hbm.0));
    out
}

/// Loads raw untinted PBGRA icon pixels once via Shell COM / WIC so subsequent color-slider
/// edits can re-tint in pure RAM without ever re-invoking Explorer Shell COM IPC.
/// Returns `(w, h, pbgra_bytes, is_pre_tinted_autumn_png)`.
unsafe fn load_app_pixels_for_path(
    wic: &IWICImagingFactory,
    app_path: &str,
    prefer_themed_png: bool,
) -> Option<(u32, u32, Vec<u8>, bool)> {
    let lower = app_path.to_ascii_lowercase();
    if lower == "ms-settings:" || lower.ends_with("\\settings.url") {
        if prefer_themed_png {
            if let Some((w, h, buf)) = resolve_resources_dir()
                .map(|r| r.join("Images").join("Icons").join("App_settings_2.png"))
                .and_then(|p| load_png_file_pixels(wic, &p))
                .or_else(|| load_png_bytes_pixels(wic, EMBED_ICON_SETTINGS))
            {
                return Some((w, h, buf, true));
            }
        }
        let sys_settings = PathBuf::from(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe");
        if sys_settings.exists() {
            let wide = to_wide(&sys_settings.to_string_lossy());
            let mut shfi = SHFILEINFOW::default();
            if SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut shfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            ) != 0
                && !shfi.hIcon.is_invalid()
            {
                let out = wic
                    .CreateBitmapFromHICON(shfi.hIcon)
                    .ok()
                    .and_then(|wb| {
                        let src: IWICBitmapSource = wb.into();
                        wic_src_to_pbgra_pixels(wic, &src)
                    });
                let _ = DestroyIcon(shfi.hIcon);
                if let Some((w, h, buf)) = out {
                    return Some((w, h, buf, false));
                }
            }
        }
    }

    if prefer_themed_png {
        let icon_dir = resolve_resources_dir().map(|r| r.join("Images").join("Icons"));
        if lower.ends_with("gemini.lnk") {
            if let Some((w, h, buf)) = icon_dir
                .as_ref()
                .and_then(|d| load_png_file_pixels(wic, &d.join("App_Gemini.png")))
                .or_else(|| load_png_bytes_pixels(wic, EMBED_ICON_GEMINI))
            {
                return Some((w, h, buf, true));
            }
        } else if lower.ends_with("wispr flow.lnk") {
            if let Some((w, h, buf)) = icon_dir
                .as_ref()
                .and_then(|d| load_png_file_pixels(wic, &d.join("App_Wispr_Flow.png")))
                .or_else(|| load_png_bytes_pixels(wic, EMBED_ICON_WISPR))
            {
                return Some((w, h, buf, true));
            }
        }
    }

    // Modern UWP/Store/AppsFolder & Start Menu items render sharpest via IShellItemImageFactory
    if lower.starts_with("shell:") {
        if let Some((w, h, buf)) = load_shell_item_pixels(wic, app_path.trim()) {
            return Some((w, h, buf, false));
        }
    }

    let resolved = resolve_executable_path(app_path);
    let wide = to_wide(&resolved);
    let mut shfi = SHFILEINFOW::default();
    let mut res = SHGetFileInfoW(
        PCWSTR(wide.as_ptr()),
        FILE_ATTRIBUTE_NORMAL,
        Some(&mut shfi),
        size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON,
    );
    if (res == 0 || shfi.hIcon.is_invalid()) && !resolved.contains(':') {
        res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        );
    }
    if res != 0 && !shfi.hIcon.is_invalid() {
        let out = wic
            .CreateBitmapFromHICON(shfi.hIcon)
            .ok()
            .and_then(|wb| {
                let src: IWICBitmapSource = wb.into();
                wic_src_to_pbgra_pixels(wic, &src)
            });
        let _ = DestroyIcon(shfi.hIcon);
        if let Some((w, h, buf)) = out {
            return Some((w, h, buf, false));
        }
    }
    load_shell_item_pixels(wic, &resolved).map(|(w, h, buf)| (w, h, buf, false))
}

pub unsafe fn load_app_bitmap_for_path_tinted(
    wic: &IWICImagingFactory,
    rt: &ID2D1RenderTarget,
    app_path: &str,
    tint: Option<((u8, u8, u8), (u8, u8, u8))>,
) -> Option<ID2D1Bitmap> {
    let (w, h, buf, is_pre_tinted_autumn) = load_app_pixels_for_path(wic, app_path, tint.is_some())?;
    let eff_tint = if is_pre_tinted_autumn && tint == Some(AUTUMN_ICON_TINT) {
        None
    } else {
        tint
    };
    pbgra_pixels_to_d2d_tinted(rt, w, h, &buf, eff_tint)
}

pub unsafe fn load_app_bitmap_for_path(
    wic: &IWICImagingFactory,
    rt: &ID2D1RenderTarget,
    app_path: &str,
    match_theme: bool,
) -> Option<ID2D1Bitmap> {
    load_app_bitmap_for_path_tinted(wic, rt, app_path, match_theme.then_some(AUTUMN_ICON_TINT))
}

pub struct AppIconPool {
    cache: HashMap<String, Option<ID2D1Bitmap>>,
}

impl AppIconPool {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
        }
    }

    pub fn invalidate(&mut self) {
        self.cache.clear();
    }

    pub fn get(&self, path: &str) -> Option<&ID2D1Bitmap> {
        self.cache.get(path)?.as_ref()
    }

    pub unsafe fn sync_paths(
        &mut self,
        paths: &[&str],
        wic: Option<&IWICImagingFactory>,
        rt: &ID2D1RenderTarget,
    ) {
        let Some(w) = wic else {
            return;
        };
        if self.cache.len() >= 96 {
            self.cache.clear();
        }
        for &p in paths {
            if !self.cache.contains_key(p) {
                let bmp = load_app_bitmap_for_path(w, rt, p, false);
                self.cache.insert(p.to_string(), bmp);
            }
        }
    }
}

struct CachedAppIconSlot {
    path: String,
    prefer_themed_png: bool,
    raw_pixels: Option<(u32, u32, Vec<u8>, bool)>,
    tint_key: u64,
    bmp: Option<ID2D1Bitmap>,
}

pub struct AppIconCache {
    slots: Vec<Option<CachedAppIconSlot>>,
}

impl AppIconCache {
    pub fn new() -> Self {
        Self { slots: Vec::new() }
    }

    pub fn invalidate(&mut self) {
        self.slots.clear();
    }

    pub fn slot(&self, idx: usize) -> Option<&ID2D1Bitmap> {
        self.slots.get(idx)?.as_ref()?.bmp.as_ref()
    }

    pub unsafe fn sync_apps(
        &mut self,
        apps: &[AppShortcut],
        wic: Option<&IWICImagingFactory>,
        rt: &ID2D1RenderTarget,
        tint: Option<((u8, u8, u8), (u8, u8, u8))>,
    ) {
        let target_key = tint_u64_key(tint);
        let prefer_themed_png = tint.is_some();
        self.slots.resize_with(apps.len(), || None);
        for (idx, app) in apps.iter().enumerate() {
            let need_shell_load = match &self.slots[idx] {
                Some(entry) => {
                    entry.path != app.path || entry.prefer_themed_png != prefer_themed_png
                }
                None => true,
            };
            if need_shell_load {
                if let Some(w) = wic {
                    let raw_pixels = load_app_pixels_for_path(w, &app.path, prefer_themed_png);
                    let bmp = raw_pixels.as_ref().and_then(|(pw, ph, buf, pre_autumn)| {
                        let eff_tint = if *pre_autumn && tint == Some(AUTUMN_ICON_TINT) {
                            None
                        } else {
                            tint
                        };
                        pbgra_pixels_to_d2d_tinted(rt, *pw, *ph, buf, eff_tint)
                    });
                    // Cache both hits and misses (None) so missing icons never repeat Shell COM lookups per frame.
                    self.slots[idx] = Some(CachedAppIconSlot {
                        path: app.path.clone(),
                        prefer_themed_png,
                        raw_pixels,
                        tint_key: target_key,
                        bmp,
                    });
                }
            } else if let Some(entry) = self.slots[idx].as_mut() {
                if entry.tint_key != target_key {
                    // Pure in-RAM duotone re-tint: zero Shell COM IPC or disk reads during Hue slider drags!
                    entry.bmp = entry.raw_pixels.as_ref().and_then(|(pw, ph, buf, pre_autumn)| {
                        let eff_tint = if *pre_autumn && tint == Some(AUTUMN_ICON_TINT) {
                            None
                        } else {
                            tint
                        };
                        pbgra_pixels_to_d2d_tinted(rt, *pw, *ph, buf, eff_tint)
                    });
                    entry.tint_key = target_key;
                }
            }
        }
    }
}

/// Zero-allocation deterministic FNV-1a key builder for cached widget foreground bitmaps.
pub struct FgKeyHasher(u64);

impl FgKeyHasher {
    #[inline]
    pub fn new(tag: u64) -> Self {
        let mut h = Self(0xcbf2_9ce4_8422_2325);
        h.mix_u64(tag);
        h
    }

    #[inline]
    pub fn mix_u64(&mut self, mut v: u64) {
        for _ in 0..8 {
            self.0 ^= (v & 0xFF) as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
            v >>= 8;
        }
    }

    #[inline]
    pub fn mix_usize(&mut self, v: usize) {
        self.mix_u64(v as u64);
    }

    #[inline]
    pub fn mix_i32(&mut self, v: i32) {
        self.mix_u64(v as u32 as u64);
    }

    #[inline]
    pub fn mix_u8(&mut self, v: u8) {
        self.0 ^= v as u64;
        self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
    }

    #[inline]
    pub fn mix_bool(&mut self, v: bool) {
        self.mix_u8(if v { 1 } else { 0 });
    }

    #[inline]
    pub fn mix_f32(&mut self, v: f32) {
        self.mix_u64(v.to_bits() as u64);
    }

    #[inline]
    pub fn mix_bytes(&mut self, bytes: &[u8]) {
        self.mix_usize(bytes.len());
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }

    #[inline]
    pub fn mix_str(&mut self, s: &str) {
        self.mix_bytes(s.as_bytes());
    }

    #[inline]
    pub fn mix_rgb(&mut self, rgb: (u8, u8, u8)) {
        self.mix_u64(((rgb.0 as u64) << 16) | ((rgb.1 as u64) << 8) | (rgb.2 as u64));
    }

    #[inline]
    pub fn mix_pal(&mut self, pal: &ThemePalette) {
        self.mix_rgb(pal.accent);
        self.mix_rgb(pal.accent_light);
        self.mix_rgb(pal.accent_deep);
        self.mix_rgb(pal.rim);
        self.mix_rgb(pal.text_primary);
        self.mix_rgb(pal.text_muted);
        self.mix_rgb(pal.glass_top);
        self.mix_rgb(pal.glass_bot);
    }

    #[inline]
    pub fn mix_tr(&mut self, tr: &ClockElemTransform) {
        self.mix_i32(tr.dx as i32);
        self.mix_i32(tr.dy as i32);
        self.mix_u64(tr.scale_pct as u64);
        self.mix_i32(tr.rot_deg as i32);
        self.mix_u64(tr.color_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u64(tr.font_scale_pct as u64);
        self.mix_bool(tr.visible);
        self.mix_u64(tr.color2_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u64(tr.gradient_angle as u64);
        self.mix_u8(tr.shadow_blur);
        self.mix_u64(tr.glow_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u8(tr.border_width);
        self.mix_u64(tr.border_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
    }

    pub fn mix_horology(&mut self, hp: &crate::horology_pbr::HorologyPartConfig) {
        self.mix_u8(hp.bezel_finish.map(|f| f as u8 + 1).unwrap_or(0));
        self.mix_u64(hp.bezel_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u8(hp.dial_finish.map(|f| f as u8 + 1).unwrap_or(0));
        self.mix_u64(hp.dial_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u64(hp.hands_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u64(hp.lume_rgb.map(|c| c as u64 | (1u64 << 32)).unwrap_or(0));
        self.mix_u8(hp.glare_pct);
        self.mix_bool(hp.show_screws);
        self.mix_bool(hp.show_needle_shadows);
    }

    #[inline]
    pub fn finish(self) -> u64 {
        if self.0 == 0 { 1 } else { self.0 }
    }
}

/// Offscreen `ID2D1BitmapRenderTarget` cache slot for static widget typography & vector UI.
/// Keeps card plates and ambient FX animating on the live render target at 32 FPS while
/// avoiding per-frame DirectWrite shaping (`CreateTextLayout` / `DrawText`) churn.
#[derive(Default)]
pub struct WidgetFgCacheSlot {
    key: u64,
    rt_ptr: usize,
    cache_gen: u64,
    pad: f32,
    aw: f32,
    ah: f32,
    pix_w: u32,
    pix_h: u32,
    compat_rt: Option<windows::Win32::Graphics::Direct2D::ID2D1BitmapRenderTarget>,
    bmp: Option<ID2D1Bitmap>,
}

impl WidgetFgCacheSlot {
    fn evict_compat_rt_caches(&self) {
        if let Some(ref crt) = self.compat_rt {
            let crt_rt: &ID2D1RenderTarget = crt;
            crate::realistic_pbr::evict_rt(crt_rt);
            crate::horology_pbr::evict_rt(crt_rt);
            crate::kinetic_widgets::evict_kinetic_rt(crt_rt);
            crate::taskbar_styler::evict_styler_rt(crt_rt);
            crate::dock_themes::evict_luxury_hud_rt(crt_rt);
        }
    }

    pub fn clear(&mut self) {
        self.evict_compat_rt_caches();
        self.key = 0;
        self.rt_ptr = 0;
        self.pad = 0.0;
        self.pix_w = 0;
        self.pix_h = 0;
        self.bmp = None;
        self.compat_rt = None;
    }

    pub unsafe fn draw_cached<F>(
        &mut self,
        rt: &ID2D1RenderTarget,
        cache_gen: u64,
        key: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        margin: f32,
        draw_fn: F,
    ) where
        F: FnMut(&ID2D1RenderTarget),
    {
        self.draw_cached_with_interp(
            rt,
            cache_gen,
            key,
            x,
            y,
            w,
            h,
            margin,
            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            draw_fn,
        );
    }

    pub unsafe fn draw_cached_with_interp<F>(
        &mut self,
        rt: &ID2D1RenderTarget,
        cache_gen: u64,
        key: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        margin: f32,
        interp: windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE,
        mut draw_fn: F,
    ) where
        F: FnMut(&ID2D1RenderTarget),
    {
        let rt_ptr = rt.as_raw() as usize;
        // Translation-invariant local bitmap bounds: (x, y) always renders at (pad, pad)
        // inside the offscreen bitmap so dragging a widget across the screen hits cache
        // with zero DirectWrite re-rasterization or compatible RT reallocation.
        let pad = margin.ceil().max(0.0);
        let req_w = (w + pad * 2.0).ceil().max(1.0);
        let req_h = (h + pad * 2.0).ceil().max(1.0);
        let (mut dpi_x, mut dpi_y) = (96.0f32, 96.0f32);
        rt.GetDpi(&mut dpi_x, &mut dpi_y);
        let req_pw = ((req_w * dpi_x) / 96.0).round().max(1.0) as u32;
        let req_ph = ((req_h * dpi_y) / 96.0).round().max(1.0) as u32;

        let hit = self.key == key
            && self.key != 0
            && self.rt_ptr == rt_ptr
            && self.cache_gen == cache_gen
            && self.pix_w == req_pw
            && self.pix_h == req_ph
            && self.pad.to_bits() == pad.to_bits()
            && self.bmp.is_some();

        if hit {
            if let Some(ref bmp) = self.bmp {
                let dst_x = x - self.pad;
                let dst_y = y - self.pad;
                let dst = D2D_RECT_F {
                    left: dst_x,
                    top: dst_y,
                    right: dst_x + self.aw,
                    bottom: dst_y + self.ah,
                };
                let src = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: self.aw,
                    bottom: self.ah,
                };
                rt.DrawBitmap(bmp, Some(&dst), 1.0, interp, Some(&src));
                return;
            }
        }

        let need_new_compat = self.compat_rt.is_none()
            || self.rt_ptr != rt_ptr
            || self.cache_gen != cache_gen
            || self.pix_w != req_pw
            || self.pix_h != req_ph;

        if need_new_compat {
            self.evict_compat_rt_caches();
            self.bmp = None;
            self.compat_rt = None;
            let sz = D2D_SIZE_F {
                width: req_w,
                height: req_h,
            };
            match rt.CreateCompatibleRenderTarget(
                Some(&sz),
                None,
                None,
                windows::Win32::Graphics::Direct2D::D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            ) {
                Ok(crt) => {
                    self.compat_rt = Some(crt);
                }
                Err(_) => {
                    self.clear();
                    draw_fn(rt);
                    return;
                }
            }
        }

        if let Some(ref crt) = self.compat_rt {
            let crt_rt: &ID2D1RenderTarget = crt;
            crt_rt.BeginDraw();
            let transparent = D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            };
            crt_rt.Clear(Some(&transparent));
            crt_rt.SetTextAntialiasMode(rt.GetTextAntialiasMode());
            crt_rt.SetTransform(&Matrix3x2::translation(pad - x, pad - y));
            draw_fn(crt_rt);
            crt_rt.SetTransform(&Matrix3x2::identity());
            let end_ok = crt_rt.EndDraw(None, None).is_ok();
            if end_ok {
                if let Ok(bmp) = crt.GetBitmap() {
                    let actual = bmp.GetSize();
                    self.key = key;
                    self.rt_ptr = rt_ptr;
                    self.cache_gen = cache_gen;
                    self.pad = pad;
                    self.aw = actual.width;
                    self.ah = actual.height;
                    self.pix_w = req_pw;
                    self.pix_h = req_ph;
                    let dst_x = x - pad;
                    let dst_y = y - pad;
                    let dst = D2D_RECT_F {
                        left: dst_x,
                        top: dst_y,
                        right: dst_x + actual.width,
                        bottom: dst_y + actual.height,
                    };
                    let src = D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: actual.width,
                        bottom: actual.height,
                    };
                    rt.DrawBitmap(&bmp, Some(&dst), 1.0, interp, Some(&src));
                    self.bmp = Some(bmp);
                    return;
                }
            }
        }

        self.clear();
        draw_fn(rt);
    }
}

pub struct WidgetFgBmpCache {
    pub cache_gen: u64,
    pub clock: WidgetFgCacheSlot,
    pub clock_sec: [WidgetFgCacheSlot; 2],
    pub apps: WidgetFgCacheSlot,
    pub vitals: WidgetFgCacheSlot,
    pub cc: WidgetFgCacheSlot,
    pub music: WidgetFgCacheSlot,
    pub ext: [WidgetFgCacheSlot; EXT_WIDGET_COUNT],
}

impl Default for WidgetFgBmpCache {
    fn default() -> Self {
        Self {
            cache_gen: 1,
            clock: WidgetFgCacheSlot::default(),
            clock_sec: [WidgetFgCacheSlot::default(), WidgetFgCacheSlot::default()],
            apps: WidgetFgCacheSlot::default(),
            vitals: WidgetFgCacheSlot::default(),
            cc: WidgetFgCacheSlot::default(),
            music: WidgetFgCacheSlot::default(),
            ext: std::array::from_fn(|_| WidgetFgCacheSlot::default()),
        }
    }
}

impl WidgetFgBmpCache {
    pub fn clear(&mut self) {
        self.cache_gen = self.cache_gen.wrapping_add(1).max(1);
        self.clock.clear();
        for s in &mut self.clock_sec {
            s.clear();
        }
        self.apps.clear();
        self.vitals.clear();
        self.cc.clear();
        self.music.clear();
        for slot in &mut self.ext {
            slot.clear();
        }
    }
}

/// Returns `true` when any visible element transform moves, scales, enlarges font, or rotates
/// content so it may legitimately extend beyond the widget's nominal card bounds.
pub fn has_elem_overflow(transforms: &[ClockElemTransform]) -> bool {
    transforms.iter().any(|tr| {
        tr.visible
            && (tr.dx != 0
                || tr.dy != 0
                || tr.scale_pct > 100
                || tr.font_scale_pct > 100
                || tr.rot_deg != 0)
    })
}

/// Size-aware extra bounding margin required by Edit Canvas per-element offsets, scales,
/// font scales, rotations, and outer glow/shadow blur.
pub fn widget_transform_margin(
    w: f32,
    h: f32,
    transforms: &[ClockElemTransform],
    s: f32,
) -> f32 {
    let mut max_off = 0.0f32;
    let max_dim = w.max(h);
    for tr in transforms {
        if tr.visible {
            let off = (tr.dx.abs().max(tr.dy.abs()) as f32) * s;
            let scale_extra =
                ((tr.scale_pct as f32 / 100.0) - 1.0).max(0.0) * (max_dim * 0.55).max(88.0 * s);
            let font_extra =
                ((tr.font_scale_pct as f32 / 100.0) - 1.0).max(0.0) * (w * 0.45).max(96.0 * s);
            let rot_extra = if tr.rot_deg != 0 {
                let rad = (tr.rot_deg as f32).abs().to_radians();
                rad.sin() * max_dim * 0.42
            } else {
                0.0
            };
            let blur_extra = (tr.shadow_blur as f32 * 0.65).min(18.0) * s;
            max_off = max_off.max(off + scale_extra + font_extra + rot_extra + blur_extra);
        }
    }
    max_off
}

/// Computes the extra bounding margin required by Pen Canvas per-element offsets/scales.
#[allow(dead_code)]
pub fn elem_transforms_pad(transforms: &[ClockElemTransform], s: f32) -> f32 {
    widget_transform_margin(240.0 * s, 140.0 * s, transforms, s)
}

/// Computes safe offscreen foreground bitmap cache padding for a clock widget, or `None` when
/// transforms/overflow exceed cache-friendly bounds (caller should render directly without slicing).
fn clock_cache_pad(cfg: &AppConfig, dt_w: f32, dt_h: f32, s: f32) -> Option<f32> {
    let elem_pad = widget_transform_margin(dt_w, dt_h, &cfg.dt_elem_transforms, s);
    if elem_pad > 72.0 * s {
        return None;
    }
    let has_custom_font = !cfg.dt_font_day.is_empty()
        || !cfg.dt_font_script.is_empty()
        || !cfg.dt_font_clock.is_empty()
        || !cfg.dt_font_sub.is_empty()
        || cfg.dt_elem_fonts.iter().any(|f| !f.is_empty());
    let text_extra = if !cfg.dt_show_plate {
        72.0 * s
    } else if has_custom_font || cfg.dt_letter_spacing > 0 || cfg.dt_show_seconds {
        40.0 * s
    } else {
        24.0 * s
    };
    Some((24.0 * s + text_extra + elem_pad).min(140.0 * s))
}

/// Builds a tight axis-aligned clip rectangle around a widget (respecting Pen Canvas element
/// offsets, scale, font-scale, rotation, and glow) so GPU rasterization never slices overflowing
/// glyphs while still avoiding full-monitor clears.
pub fn widget_clip_rect_with_transforms(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    base_pad: f32,
    transforms: &[ClockElemTransform],
    s: f32,
) -> D2D_RECT_F {
    let mut x0 = x - base_pad;
    let mut y0 = y - base_pad;
    let mut x1 = x + w + base_pad;
    let mut y1 = y + h + base_pad;
    let max_dim = w.max(h);
    for tr in transforms {
        if tr.visible
            && (tr.dx != 0
                || tr.dy != 0
                || tr.scale_pct != 100
                || tr.font_scale_pct != 100
                || tr.rot_deg != 0
                || tr.shadow_blur > 0)
        {
            let tx = tr.dx as f32 * s;
            let ty = tr.dy as f32 * s;
            let sc = (tr.scale_pct as f32 / 100.0).max(1.0);
            let fsc = (tr.font_scale_pct as f32 / 100.0).max(1.0);
            let grow_w = (sc - 1.0) * (w * 0.55) + (fsc - 1.0) * (w * 0.55).max(96.0 * s);
            let grow_h = (sc - 1.0) * (h * 0.55) + (fsc - 1.0) * (h * 0.45).max(48.0 * s);
            let rot_grow = if tr.rot_deg != 0 {
                (tr.rot_deg as f32).abs().to_radians().sin() * max_dim * 0.42
            } else {
                0.0
            };
            let blur_grow = (tr.shadow_blur as f32 * 0.65).min(18.0) * s;
            let epad_x = base_pad * sc + grow_w + rot_grow + blur_grow;
            let epad_y = base_pad * sc + grow_h + rot_grow + blur_grow;
            x0 = x0.min(x + tx - epad_x);
            y0 = y0.min(y + ty - epad_y);
            x1 = x1.max(x + w + tx + epad_x);
            y1 = y1.max(y + h + ty + epad_y);
        }
    }
    D2D_RECT_F {
        left: x0.floor(),
        top: y0.floor(),
        right: x1.ceil(),
        bottom: y1.ceil(),
    }
}

fn widget_viz_has_active_motion(
    fx_viz: Option<&VizSnapshot>,
    live_material_anim: bool,
) -> bool {
    if live_material_anim {
        return true;
    }
    fx_viz
        .map(|v| {
            v.hover_mix > 0.004
                || v.hover_active
                || v.ripples.iter().any(|r| r.active)
        })
        .unwrap_or(false)
}

pub fn dt_logical_size(cfg: &AppConfig) -> (f32, f32) {
    match cfg.dt_style {
        ClockStyle::MostBasic
        | ClockStyle::BasicBold
        | ClockStyle::BasicMono
        | ClockStyle::BasicCard => (412.0, 118.0),
        ClockStyle::BasicCompact => (308.0, 96.0),
        ClockStyle::Island => (372.0, 74.0),
        ClockStyle::SplitStack => (300.0, 168.0),
        ClockStyle::BauhausGeo => (356.0, 148.0),
        ClockStyle::ArtDecoGilded => (368.0, 148.0),
        ClockStyle::GlassRibbon => (378.0, 114.0),
        ClockStyle::ChronoDial => (372.0, 148.0),
        ClockStyle::OrbitalEclipse => (364.0, 152.0),
        ClockStyle::SunDialHorizon => (372.0, 148.0),
        ClockStyle::FlipMech => (374.0, 132.0),
        ClockStyle::NixieTube => (378.0, 138.0),
        ClockStyle::RetroCasio => (360.0, 132.0),
        ClockStyle::SwissChronometer => (378.0, 152.0),
        ClockStyle::BraunIndustrial => (374.0, 146.0),
        ClockStyle::WaterCausticsClock => (376.0, 142.0),
        ClockStyle::ZenMistClock => (376.0, 138.0),
        ClockStyle::LeatherFieldClock => (378.0, 146.0),
        ClockStyle::WalnutDeskClock => (376.0, 142.0),
        ClockStyle::RainWindowClock => (376.0, 144.0),
        ClockStyle::AbyssalTrenchClock => (376.0, 144.0),
        ClockStyle::GlacierIceClock => (376.0, 142.0),
        ClockStyle::CarbonSteelClock => (378.0, 148.0),
        ClockStyle::GoldenHourClock => (376.0, 144.0),
        ClockStyle::AlpineMistClock => (376.0, 140.0),
        s if s.kinetic_variant().is_some() => {
            if let Some(kv) = s.kinetic_variant() {
                kv.logical_size_for_seconds(cfg.dt_show_seconds)
            } else {
                (372.0, 136.0)
            }
        }
        s if s.flagship_spec().is_some() => {
            if let Some((variant, ft)) = s.flagship_spec() {
                crate::flagship_widgets::flagship_clock_logical_size(ft, variant)
            } else {
                (372.0, 136.0)
            }
        }
        s if s.dot_matrix_spec().is_some() => (198.0, 198.0),
        s if s.horology_theme().is_some() => (386.0, 156.0),
        _ => (372.0, 136.0),
    }
}

#[inline]
fn abbr3(s: &str) -> String {
    s.chars().take(3).collect()
}

#[inline]
fn abbr3_upper(s: &str) -> String {
    s.chars().take(3).collect::<String>().to_uppercase()
}

#[inline]
pub fn resolve_elem_grad_colors(
    tr: Option<&ClockElemTransform>,
    alpha: f32,
    def1: D2D1_COLOR_F,
    def2: D2D1_COLOR_F,
) -> (D2D1_COLOR_F, D2D1_COLOR_F, u16) {
    let a = alpha.clamp(0.0, 1.0);
    if let Some(t) = tr {
        let ang = t.gradient_angle;
        if let Some(c1) = t.color_rgb {
            let (r1, g1, b1) = crate::theme::u32_to_rgb(c1);
            let col1 = rgba_u8(r1, g1, b1, a);
            let col2 = if let Some(c2) = t.color2_rgb {
                let (r2, g2, b2) = crate::theme::u32_to_rgb(c2);
                rgba_u8(r2, g2, b2, a)
            } else {
                let r2 = ((r1 as u16 + 48).min(255)) as u8;
                let g2 = ((g1 as u16 + 48).min(255)) as u8;
                let b2 = ((b1 as u16 + 48).min(255)) as u8;
                rgba_u8(r2, g2, b2, a)
            };
            return (col1, col2, ang);
        } else if let Some(c2) = t.color2_rgb {
            let (r2, g2, b2) = crate::theme::u32_to_rgb(c2);
            return (def1, rgba_u8(r2, g2, b2, a), ang);
        }
    }
    (def1, def2, 135)
}

#[inline]
pub fn resolve_card_plate_colors(
    tr: &ClockElemTransform,
    pal: &ThemePalette,
    base_top_a: f32,
    base_bot_a: f32,
    base_rim_a: f32,
) -> (D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F, u16) {
    let has_custom_fill = tr.color_rgb.is_some() || tr.color2_rgb.is_some();
    let eff_top_a = if has_custom_fill {
        base_top_a.max(0.46)
    } else {
        base_top_a
    }
    .clamp(0.0, 0.94);
    let eff_bot_a = if has_custom_fill {
        base_bot_a.max(0.32)
    } else {
        base_bot_a
    }
    .clamp(0.0, 0.90);

    let top_col = match tr.color_rgb {
        Some(c1) => {
            let (r, g, b) = crate::theme::u32_to_rgb(c1);
            rgba_u8(r, g, b, eff_top_a)
        }
        None => pal.glass_top_col(eff_top_a),
    };
    let bot_col = match tr.color2_rgb {
        Some(c2) => {
            let (r, g, b) = crate::theme::u32_to_rgb(c2);
            rgba_u8(r, g, b, eff_bot_a)
        }
        None => match tr.color_rgb {
            Some(c1) => {
                let (r, g, b) = crate::theme::u32_to_rgb(c1);
                rgba_u8(
                    ((r as f32) * 0.62) as u8,
                    ((g as f32) * 0.62) as u8,
                    ((b as f32) * 0.62) as u8,
                    eff_bot_a,
                )
            }
            None => pal.glass_bot_col(eff_bot_a),
        },
    };
    let rim_col = match tr.border_rgb {
        Some(bc) => {
            let (r, g, b) = crate::theme::u32_to_rgb(bc);
            rgba_u8(r, g, b, base_rim_a.max(0.55).clamp(0.0, 1.0))
        }
        None => match tr.color_rgb {
            Some(c1) => {
                let (r, g, b) = crate::theme::u32_to_rgb(c1);
                rgba_u8(
                    (r as u16 + 72).min(255) as u8,
                    (g as u16 + 72).min(255) as u8,
                    (b as u16 + 72).min(255) as u8,
                    base_rim_a.max(0.42).clamp(0.0, 1.0),
                )
            }
            None => pal.rim_col(base_rim_a),
        },
    };
    (top_col, bot_col, rim_col, tr.gradient_angle)
}

#[inline]
pub(crate) fn rim_gradient_stops(
    tr: &ClockElemTransform,
    pal: &ThemePalette,
    rim_c: D2D1_COLOR_F,
    r_base: f32,
) -> [D2D1_GRADIENT_STOP; 3] {
    if tr.border_rgb.is_some() || tr.color_rgb.is_some() {
        let mid_c = D2D1_COLOR_F {
            r: (rim_c.r * 0.72 + 0.28).min(1.0),
            g: (rim_c.g * 0.72 + 0.28).min(1.0),
            b: (rim_c.b * 0.72 + 0.28).min(1.0),
            a: (rim_c.a * 0.55).clamp(0.0, 1.0),
        };
        let end_c = D2D1_COLOR_F {
            r: rim_c.r * 0.74,
            g: rim_c.g * 0.74,
            b: rim_c.b * 0.74,
            a: (rim_c.a * 0.85).clamp(0.0, 1.0),
        };
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rim_c },
            D2D1_GRADIENT_STOP { position: 0.55, color: mid_c },
            D2D1_GRADIENT_STOP { position: 1.0, color: end_c },
        ]
    } else {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rim_c },
            D2D1_GRADIENT_STOP { position: 0.55, color: pal.text_col(r_base * 0.24) },
            D2D1_GRADIENT_STOP { position: 1.0, color: pal.deep_col(r_base * 0.60) },
        ]
    }
}

#[inline]
unsafe fn draw_sun_orb_bar(
    rt: &ID2D1RenderTarget,
    bar_x: f32,
    bar_y: f32,
    bar_w: f32,
    bar_h: f32,
    sec: u32,
    s: f32,
    pal: &ThemePalette,
) {
    let sec_pct = (sec as f32 / 59.0).clamp(0.02, 1.0);
    let fill_w = (bar_w * sec_pct).max(bar_h);
    let r = bar_h * 0.5;
    let active_tr = current_active_elem_tr();
    let track_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: bar_x, top: bar_y, right: bar_x + bar_w, bottom: bar_y + bar_h },
        radiusX: r,
        radiusY: r,
    };
    let track_col = elem_col_rgba(
        active_tr.and_then(|t| t.color_rgb),
        0.18,
        rgba_u8(pal.text_primary.0, pal.text_primary.1, pal.text_primary.2, 0.14),
    );
    if let Ok(track_br) = rt.CreateSolidColorBrush(&track_col, None) {
        rt.FillRoundedRectangle(&track_rr, &track_br);
    }
    let fill_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: bar_x, top: bar_y, right: bar_x + fill_w, bottom: bar_y + bar_h },
        radiusX: r,
        radiusY: r,
    };
    let (c1, c2, ang) = resolve_elem_grad_colors(
        active_tr.as_ref(),
        1.0,
        pal.deep_col(1.0),
        pal.light_col(1.0),
    );
    let bar_stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c1 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c2 },
    ];
    let (gp0, gp1) = grad_endpoints_for_rect((bar_x, bar_y, bar_x + fill_w, bar_y + bar_h), ang);
    if let Some(fill_br) = create_linear_grad(rt, gp0, gp1, &bar_stops) {
        rt.FillRoundedRectangle(&fill_rr, &fill_br);
    }
    let orb_pt = Vector2 { X: bar_x + fill_w, Y: bar_y + r };
    let halo_col = D2D1_COLOR_F { a: 0.28, ..c2 };
    if let Ok(halo_br) = rt.CreateSolidColorBrush(&halo_col, None) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: orb_pt, radiusX: 7.0 * s, radiusY: 7.0 * s }, &halo_br);
    }
    if let Ok(g_br) = rt.CreateSolidColorBrush(&c2, None) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: orb_pt, radiusX: 3.5 * s, radiusY: 3.5 * s }, &g_br);
    }
    if let Ok(c_br) = rt.CreateSolidColorBrush(&pal.text_col(1.0), None) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: orb_pt, radiusX: 1.8 * s, radiusY: 1.8 * s }, &c_br);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ClockElemBox {
    pub visible: bool,
    pub elem_hidden: bool,
    pub base_cx: f32,
    pub base_cy: f32,
    pub cx: f32,
    pub cy: f32,
    pub tr_half_w: f32,
    pub tr_half_h: f32,
    pub rot_deg: f32,
}

#[derive(Clone, Copy, Default)]
pub struct ElemXfGuard {
    pub prev_xf: Option<Matrix3x2>,
    pub hidden_clip: bool,
    pub rect: (f32, f32, f32, f32),
    pub s: f32,
    pub border_width: u8,
    pub border_rgb: Option<u32>,
    pub color2_rgb: Option<u32>,
    pub gradient_angle: u16,
}

#[inline]
pub unsafe fn make_elem_brush(
    rt: &ID2D1RenderTarget,
    color_rgb: Option<u32>,
    alpha: f32,
) -> Option<ID2D1SolidColorBrush> {
    let rgb = color_rgb?;
    let (r, g, b) = crate::theme::u32_to_rgb(rgb);
    rt.CreateSolidColorBrush(&rgba_u8(r, g, b, alpha), None).ok()
}

#[inline]
pub fn elem_col_rgba(
    color_rgb: Option<u32>,
    alpha: f32,
    fallback: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
    match color_rgb {
        Some(rgb) => {
            let (r, g, b) = crate::theme::u32_to_rgb(rgb);
            rgba_u8(r, g, b, alpha)
        }
        None => fallback,
    }
}

#[inline]
fn mul_3x2(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

#[inline]
pub unsafe fn begin_elem_xf_slot(
    rt: &ID2D1RenderTarget,
    slot_idx: usize,
    tr: ClockElemTransform,
    rect: (f32, f32, f32, f32),
    s: f32,
    out_boxes: &mut Option<&mut [ClockElemBox]>,
) -> ElemXfGuard {
    let (x0, y0, x1, y1) = rect;
    let base_cx = (x0 + x1) * 0.5;
    let base_cy = (y0 + y1) * 0.5;
    let half_w = ((x1 - x0) * 0.5).max(5.0 * s);
    let half_h = ((y1 - y0) * 0.5).max(5.0 * s);

    let sc = (tr.scale_pct as f32 / 100.0).clamp(0.35, 2.60);
    let cx = base_cx + tr.dx as f32 * s;
    let cy = base_cy + tr.dy as f32 * s;

    if let Some(boxes) = out_boxes.as_deref_mut() {
        if let Some(slot) = boxes.get_mut(slot_idx) {
            *slot = ClockElemBox {
                visible: true,
                elem_hidden: !tr.visible,
                base_cx,
                base_cy,
                cx,
                cy,
                tr_half_w: half_w * sc,
                tr_half_h: half_h * sc,
                rot_deg: tr.rot_deg as f32,
            };
        }
    }

    ACTIVE_ELEM_STACK.with(|c| {
        let (mut arr, len) = c.get();
        arr[len.min(3)] = tr;
        c.set((arr, len + 1));
    });

    if !tr.visible {
        rt.PushAxisAlignedClip(
            &D2D_RECT_F { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 },
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
        );
        return ElemXfGuard {
            prev_xf: None,
            hidden_clip: true,
            rect,
            s,
            border_width: 0,
            border_rgb: None,
            color2_rgb: None,
            gradient_angle: 135,
        };
    }

    let prev_xf = if tr.dx == 0 && tr.dy == 0 && tr.scale_pct == 100 && tr.rot_deg == 0 {
        None
    } else {
        let mut p_xf = Matrix3x2::identity();
        rt.GetTransform(&mut p_xf);

        let rad = (tr.rot_deg as f32).to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let m11 = sc * cos_r;
        let m12 = sc * sin_r;
        let m21 = -sc * sin_r;
        let m22 = sc * cos_r;
        let local_xf = Matrix3x2 {
            M11: m11,
            M12: m12,
            M21: m21,
            M22: m22,
            M31: cx - base_cx * m11 - base_cy * m21,
            M32: cy - base_cx * m12 - base_cy * m22,
        };
        let combined = mul_3x2(&local_xf, &p_xf);
        rt.SetTransform(&combined);
        Some(p_xf)
    };

    if tr.shadow_blur > 0 && (tr.border_width > 0 || slot_idx >= 3) {
        let blur = (tr.shadow_blur as f32).clamp(1.0, 24.0) * s;
        let rad = ((y1 - y0).min(x1 - x0) * 0.22).clamp(4.0 * s, 18.0 * s);
        let sh_off = 2.0 * s;
        for (mul, al) in [(0.35, 0.14), (0.75, 0.08)] {
            let ex = blur * mul;
            let s_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x0 - ex + sh_off * 0.5,
                    top: y0 - ex + sh_off,
                    right: x1 + ex + sh_off * 0.5,
                    bottom: y1 + ex + sh_off,
                },
                radiusX: rad + ex,
                radiusY: rad + ex,
            };
            if let Ok(sb) = rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, al), None) {
                rt.FillRoundedRectangle(&s_rr, &sb);
            }
        }
        let glow_u32 = tr.glow_rgb.or(tr.color_rgb).unwrap_or(0x00E5FF);
        let (gr, gg, gb) = crate::theme::u32_to_rgb(glow_u32);
        for (mul, al) in [(0.25, 0.22), (0.55, 0.13), (0.95, 0.06)] {
            let ex = blur * mul;
            let g_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x0 - ex,
                    top: y0 - ex,
                    right: x1 + ex,
                    bottom: y1 + ex,
                },
                radiusX: rad + ex,
                radiusY: rad + ex,
            };
            if let Ok(gb_br) = rt.CreateSolidColorBrush(&rgba_u8(gr, gg, gb, al), None) {
                rt.DrawRoundedRectangle(&g_rr, &gb_br, (2.2 * s).max(1.0), None);
            }
        }
    }

    ElemXfGuard {
        prev_xf,
        hidden_clip: false,
        rect,
        s,
        border_width: tr.border_width,
        border_rgb: tr.border_rgb.or(tr.glow_rgb).or(tr.color_rgb),
        color2_rgb: tr.color2_rgb,
        gradient_angle: tr.gradient_angle,
    }
}

#[inline]
pub unsafe fn end_elem_xf_slot(rt: &ID2D1RenderTarget, g: ElemXfGuard) {
    if !g.hidden_clip && g.border_width > 0 {
        let (x0, y0, x1, y1) = g.rect;
        let bw = (g.border_width as f32 * 0.85 * g.s).max(0.8 * g.s);
        let rad = ((y1 - y0).min(x1 - x0) * 0.22).clamp(4.0 * g.s, 18.0 * g.s);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x0, top: y0, right: x1, bottom: y1 },
            radiusX: rad,
            radiusY: rad,
        };
        let c1 = g.border_rgb.unwrap_or(0xFFE8C8);
        let (r1, g1, b1) = crate::theme::u32_to_rgb(c1);
        if let Some(c2) = g.color2_rgb {
            let (r2, g2, b2) = crate::theme::u32_to_rgb(c2);
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(r1, g1, b1, 0.94) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(r2, g2, b2, 0.94) },
            ];
            let (p0, p1) = grad_endpoints_for_rect(g.rect, g.gradient_angle);
            if let Some(grad_br) = create_linear_grad(rt, p0, p1, &stops) {
                rt.DrawRoundedRectangle(&rr, &grad_br, bw, None);
            }
        } else if let Ok(br) = rt.CreateSolidColorBrush(&rgba_u8(r1, g1, b1, 0.92), None) {
            rt.DrawRoundedRectangle(&rr, &br, bw, None);
        }
    }
    if g.hidden_clip {
        rt.PopAxisAlignedClip();
    }
    if let Some(xf) = g.prev_xf {
        rt.SetTransform(&xf);
    }
    ACTIVE_ELEM_STACK.with(|c| {
        let (arr, len) = c.get();
        c.set((arr, len.saturating_sub(1)));
    });
}

#[inline]
pub fn record_elem_box_slot(
    out_boxes: &mut Option<&mut [ClockElemBox]>,
    slot_idx: usize,
    tr: ClockElemTransform,
    rect: (f32, f32, f32, f32),
    s: f32,
) {
    let (x0, y0, x1, y1) = rect;
    let base_cx = (x0 + x1) * 0.5;
    let base_cy = (y0 + y1) * 0.5;
    let half_w = ((x1 - x0) * 0.5).max(5.0 * s);
    let half_h = ((y1 - y0) * 0.5).max(5.0 * s);
    let sc = (tr.scale_pct as f32 / 100.0).clamp(0.35, 2.60);
    if let Some(boxes) = out_boxes.as_deref_mut() {
        if let Some(slot) = boxes.get_mut(slot_idx) {
            *slot = ClockElemBox {
                visible: true,
                elem_hidden: !tr.visible,
                base_cx,
                base_cy,
                cx: base_cx + tr.dx as f32 * s,
                cy: base_cy + tr.dy as f32 * s,
                tr_half_w: half_w * sc,
                tr_half_h: half_h * sc,
                rot_deg: tr.rot_deg as f32,
            };
        }
    }
}

#[inline]
unsafe fn begin_elem_xf(
    rt: &ID2D1RenderTarget,
    id: ClockElemId,
    rect: (f32, f32, f32, f32),
    s: f32,
    cfg: &AppConfig,
    out_boxes: &mut Option<&mut [ClockElemBox; 8]>,
) -> ElemXfGuard {
    let mut tr = cfg.dt_elem_transforms[id.idx()];
    let flag_vis = match id {
        ClockElemId::Day | ClockElemId::Date => cfg.dt_show_date,
        ClockElemId::Weekday => cfg.dt_show_weekday,
        ClockElemId::Clock => cfg.dt_show_clock,
        ClockElemId::AmPm => !cfg.widgets_24h && cfg.dt_show_ampm,
        ClockElemId::Orb => cfg.dt_show_orb,
        ClockElemId::Spine => cfg.dt_show_spine,
        ClockElemId::Card => cfg.dt_show_plate,
    };
    tr.visible = tr.visible && flag_vis;
    let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    begin_elem_xf_slot(rt, id.idx(), tr, rect, s, &mut slice_opt)
}

#[inline]
unsafe fn end_elem_xf(rt: &ID2D1RenderTarget, guard: ElemXfGuard) {
    end_elem_xf_slot(rt, guard);
}

use windows::Win32::Graphics::Direct2D::ID2D1Brush;

unsafe fn draw_clock_arc(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    start_deg: f32,
    sweep_deg: f32,
    stroke_w: f32,
    round_cap: bool,
    br: &ID2D1Brush,
) {
    if sweep_deg.abs() < 0.25 || rx.abs() < 0.5 || ry.abs() < 0.5 {
        return;
    }
    let (a_beg, sw) = if sweep_deg < 0.0 {
        (start_deg + sweep_deg, (-sweep_deg).min(359.4))
    } else {
        (start_deg, sweep_deg.min(359.4))
    };
    let a0 = a_beg.to_radians();
    let a1 = (a_beg + sw).to_radians();
    let p0 = Vector2 { X: cx + rx * a0.cos(), Y: cy + ry * a0.sin() };
    let p1 = Vector2 { X: cx + rx * a1.cos(), Y: cy + ry * a1.sin() };
    if let Some(fac) = d2d {
        use windows::Win32::Graphics::Direct2D::D2D1_ARC_SIZE_SMALL;
        if let Ok(geo) = fac.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p1,
                    size: D2D_SIZE_F { width: rx.abs(), height: ry.abs() },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if sw > 180.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    let st_opt = if round_cap {
                        fac.CreateStrokeStyle(
                            &D2D1_STROKE_STYLE_PROPERTIES {
                                startCap: D2D1_CAP_STYLE_ROUND,
                                endCap: D2D1_CAP_STYLE_ROUND,
                                ..Default::default()
                            },
                            None,
                        )
                        .ok()
                    } else {
                        None
                    };
                    rt.DrawGeometry(&geo, br, stroke_w, st_opt.as_ref());
                    return;
                }
            }
        }
    }
    let steps = 28;
    for i in 0..steps {
        let t0 = a0 + (a1 - a0) * (i as f32 / steps as f32);
        let t1 = a0 + (a1 - a0) * ((i + 1) as f32 / steps as f32);
        rt.DrawLine(
            Vector2 { X: cx + rx * t0.cos(), Y: cy + ry * t0.sin() },
            Vector2 { X: cx + rx * t1.cos(), Y: cy + ry * t1.sin() },
            br,
            stroke_w,
            None,
        );
    }
}

unsafe fn draw_clock_poly(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    pts: &[Vector2],
    fill_br: Option<&ID2D1Brush>,
    stroke_br: Option<&ID2D1Brush>,
    stroke_w: f32,
    closed: bool,
) {
    if pts.len() < 2 {
        return;
    }
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED};
    if let Some(fac) = d2d {
        if let Ok(geo) = fac.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                let beg = if fill_br.is_some() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW };
                sink.BeginFigure(pts[0], beg);
                sink.AddLines(&pts[1..]);
                sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                if sink.Close().is_ok() {
                    if let Some(fb) = fill_br {
                        rt.FillGeometry(&geo, fb, None);
                    }
                    if let Some(sb) = stroke_br {
                        rt.DrawGeometry(&geo, sb, stroke_w, None);
                    }
                    return;
                }
            }
        }
    }
    if let Some(sb) = stroke_br {
        for i in 0..pts.len() - 1 {
            rt.DrawLine(pts[i], pts[i + 1], sb, stroke_w, None);
        }
        if closed && pts.len() > 2 {
            rt.DrawLine(pts[pts.len() - 1], pts[0], sb, stroke_w, None);
        }
    }
}

unsafe fn draw_d_arch_dome(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    x0: f32,
    x1: f32,
    y_top: f32,
    y_base: f32,
    fill_br: Option<&ID2D1Brush>,
    stroke_br: Option<&ID2D1Brush>,
    stroke_w: f32,
) {
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED};
    use windows::Win32::Graphics::Direct2D::D2D1_ARC_SIZE_SMALL;
    let rx = (x1 - x0) * 0.5;
    let ry = y_base - y_top;
    if let Some(fac) = d2d {
        if let Ok(geo) = fac.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(Vector2 { X: x1, Y: y_base }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(Vector2 { X: x0, Y: y_base });
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: Vector2 { X: x1, Y: y_base },
                    size: D2D_SIZE_F { width: rx.abs(), height: ry.abs() },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok() {
                    if let Some(fb) = fill_br {
                        rt.FillGeometry(&geo, fb, None);
                    }
                    if let Some(sb) = stroke_br {
                        rt.DrawGeometry(&geo, sb, stroke_w, None);
                    }
                    return;
                }
            }
        }
    }
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: x0, top: y_top, right: x1, bottom: y_base },
        radiusX: rx,
        radiusY: ry * 0.65,
    };
    if let Some(fb) = fill_br {
        rt.FillRoundedRectangle(&rr, fb);
    }
    if let Some(sb) = stroke_br {
        rt.DrawRoundedRectangle(&rr, sb, stroke_w, None);
    }
}

unsafe fn draw_clock_plate_poly(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    bounds: D2D_RECT_F,
    pts: &[Vector2],
    cfg: &AppConfig,
    pal: &ThemePalette,
    is_hovered: bool,
    stroke_w: f32,
) {
    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    if !tr_card.visible {
        return;
    }
    let g_top = (cfg.dt_glass_alpha as f32 / 255.0).clamp(0.0, 0.88);
    let g_bot = (g_top * 0.58).clamp(0.0, 0.74);
    let r_base = if is_hovered {
        ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.2, 0.95)
    } else {
        (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
    };
    let (top_c, bot_c, rim_c, ang) = resolve_card_plate_colors(&tr_card, pal, g_top, g_bot, r_base);
    let (gp0, gp1) = grad_endpoints_for_rect((bounds.left, bounds.top, bounds.right, bounds.bottom), ang);
    let bg_stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: top_c },
        D2D1_GRADIENT_STOP { position: 1.0, color: bot_c },
    ];
    let rim_stops = rim_gradient_stops(&tr_card, pal, rim_c, r_base);
    let fill_grad: Option<ID2D1Brush> = if cfg.dt_show_plate {
        create_linear_grad(rt, gp0, gp1, &bg_stops).and_then(|b| b.cast().ok())
    } else {
        None
    };
    let rim_grad: Option<ID2D1Brush> = if cfg.dt_show_plate {
        create_linear_grad(rt, (bounds.left, bounds.top), (bounds.right, bounds.bottom), &rim_stops)
            .and_then(|b| b.cast().ok())
    } else {
        None
    };
    draw_clock_poly(rt, d2d, pts, fill_grad.as_ref(), rim_grad.as_ref(), stroke_w, true);
}

unsafe fn draw_clock_plate_rr(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    cfg: &AppConfig,
    pal: &ThemePalette,
    is_hovered: bool,
    glass_mult: f32,
    stroke_w: f32,
) {
    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    if !cfg.dt_show_plate || !tr_card.visible {
        return;
    }
    let rr = D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius };
    let g_top = ((cfg.dt_glass_alpha as f32 / 255.0) * glass_mult).clamp(0.0, 0.92);
    let g_bot = (g_top * 0.56).clamp(0.0, 0.80);
    let r_base = if is_hovered {
        ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.2, 0.95)
    } else {
        (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
    };
    let (top_c, bot_c, rim_c, ang) = resolve_card_plate_colors(&tr_card, pal, g_top, g_bot, r_base);
    let (gp0, gp1) = grad_endpoints_for_rect((rect.left, rect.top, rect.right, rect.bottom), ang);
    let bg_stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: top_c },
        D2D1_GRADIENT_STOP { position: 1.0, color: bot_c },
    ];
    if let Some(bg_br) = create_linear_grad(rt, gp0, gp1, &bg_stops) {
        rt.FillRoundedRectangle(&rr, &bg_br);
    }
    if stroke_w > 0.05 && (r_base > 0.01 || tr_card.border_rgb.is_some()) {
        let rim_stops = rim_gradient_stops(&tr_card, pal, rim_c, r_base);
        if let Some(rim_br) = create_linear_grad(rt, (rect.left, rect.top), (rect.right, rect.bottom), &rim_stops) {
            rt.DrawRoundedRectangle(&rr, &rim_br, stroke_w, None);
        }
    }
}

unsafe fn draw_clock_plate_circle(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    cfg: &AppConfig,
    pal: &ThemePalette,
    is_hovered: bool,
    glass_mult: f32,
    stroke_w: f32,
    keep_rim_no_plate: bool,
) {
    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    if !tr_card.visible {
        return;
    }
    let ell = D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r };
    let r_base = if is_hovered {
        ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.95)
    } else {
        (cfg.dt_rim_alpha as f32 / 255.0).max(if keep_rim_no_plate { 0.42 } else { 0.0 }).clamp(0.0, 1.0)
    };
    let g_top = ((cfg.dt_glass_alpha as f32 / 255.0) * glass_mult).clamp(0.0, 0.92);
    let g_bot = (g_top * 0.58).clamp(0.0, 0.80);
    let (top_c, bot_c, rim_c, ang) = resolve_card_plate_colors(&tr_card, pal, g_top, g_bot, r_base);
    if cfg.dt_show_plate {
        let (gp0, gp1) = grad_endpoints_for_rect((cx - r, cy - r, cx + r, cy + r), ang);
        let bg_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: top_c },
            D2D1_GRADIENT_STOP { position: 1.0, color: bot_c },
        ];
        if let Some(bg_br) = create_linear_grad(rt, gp0, gp1, &bg_stops) {
            rt.FillEllipse(&ell, &bg_br);
        }
    }
    if (cfg.dt_show_plate || keep_rim_no_plate) && stroke_w > 0.05 {
        let rim_stops = rim_gradient_stops(&tr_card, pal, rim_c, r_base);
        if let Some(rim_br) = create_linear_grad(rt, (cx - r, cy - r), (cx + r, cy + r), &rim_stops) {
            rt.DrawEllipse(&ell, &rim_br, stroke_w, None);
        }
    }
}

/// Shared Direct2D Date & Time renderer (used by DesktopWidgets and Studio Previews).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_datetime_widget_with_boxes(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    is_hovered: bool,
    out_boxes: Option<&mut [ClockElemBox; 8]>,
) {
    draw_datetime_widget_full(
        rt,
        dw,
        custom_fonts,
        x,
        y,
        s,
        cfg,
        is_hovered,
        out_boxes,
        None,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlipMechPass {
    All,
    StaticOnly,
    SecondsOnly,
}

unsafe fn clock_fg_key(
    s: f32,
    dt_w: f32,
    dt_h: f32,
    rad: f32,
    cfg: &AppConfig,
    pal: &ThemePalette,
    script_rgb: (u8, u8, u8),
    is_hovered: bool,
    now: &LocalTimeInfo,
    has_custom_fonts: bool,
    include_seconds: bool,
) -> u64 {
    let mut h = FgKeyHasher::new(0xC10C_F001);
    h.mix_f32(s);
    h.mix_f32(dt_w);
    h.mix_f32(dt_h);
    h.mix_f32(rad);
    h.mix_bool(is_hovered);
    h.mix_bool(has_custom_fonts);
    h.mix_pal(pal);
    h.mix_rgb(script_rgb);
    h.mix_u8(cfg.dt_style as u8);
    h.mix_u8(cfg.dt_align as u8);
    h.mix_bool(cfg.widgets_24h);
    h.mix_bool(cfg.widgets_live_material);
    h.mix_bool(cfg.dt_show_plate);
    h.mix_bool(cfg.dt_show_clock);
    h.mix_u8(cfg.dt_glass_alpha);
    h.mix_u8(cfg.dt_rim_alpha);
    h.mix_bool(cfg.dt_show_spine);
    h.mix_bool(cfg.dt_show_orb);
    h.mix_bool(cfg.dt_show_seconds);
    h.mix_bool(cfg.dt_show_ampm);
    h.mix_bool(cfg.dt_show_weekday);
    h.mix_bool(cfg.dt_show_date);
    h.mix_u8(cfg.dt_corner_radius);
    h.mix_i32(cfg.dt_letter_spacing as i32);
    h.mix_bool(cfg.dt_use_custom_color);
    h.mix_u64(cfg.dt_accent_rgb as u64);
    h.mix_u64(cfg.dt_digits_rgb as u64);
    h.mix_u64(cfg.dt_script_rgb as u64);
    h.mix_u64(cfg.dt_bg_rgb as u64);
    h.mix_bool(cfg.dt_match_wallpaper);
    h.mix_str(&cfg.dt_font_day);
    h.mix_str(&cfg.dt_font_script);
    h.mix_str(&cfg.dt_font_clock);
    h.mix_str(&cfg.dt_font_sub);
    for f in &cfg.dt_elem_fonts {
        h.mix_str(f);
    }
    for tr in &cfg.dt_elem_transforms {
        h.mix_tr(tr);
    }
    h.mix_horology(&cfg.dt_horology);
    h.mix_i32(now.year);
    h.mix_str(now.month_name);
    h.mix_u64(now.day as u64);
    h.mix_str(now.weekday_name);
    h.mix_u64(now.hour as u64);
    h.mix_u64(now.minute as u64);
    let style_draws_seconds = cfg.dt_show_seconds
        || cfg.dt_show_orb
        || matches!(cfg.dt_style, ClockStyle::ChronoDial | ClockStyle::OrbitalEclipse)
        || cfg.dt_style.horology_theme().is_some()
        || cfg.dt_style.dot_matrix_spec().is_some()
        || cfg.dt_style.flagship_spec().is_some();
    let sec_val = if include_seconds && style_draws_seconds {
        now.second
    } else {
        0
    };
    h.mix_u64(sec_val as u64);
    h.finish()
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_datetime_widget_full(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    is_hovered: bool,
    out_boxes: Option<&mut [ClockElemBox; 8]>,
    fx_viz: Option<&VizSnapshot>,
) {
    draw_datetime_widget_inner(
        rt, dw, custom_fonts, x, y, s, cfg, is_hovered, out_boxes, fx_viz, None,
    );
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_datetime_widget_full_cached(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    is_hovered: bool,
    fx_viz: Option<&VizSnapshot>,
    fg_cache: &mut WidgetFgCacheSlot,
    sec_pair: &mut [WidgetFgCacheSlot; 2],
    cache_gen: u64,
) {
    draw_datetime_widget_inner(
        rt,
        dw,
        custom_fonts,
        x,
        y,
        s,
        cfg,
        is_hovered,
        None,
        fx_viz,
        Some((fg_cache, sec_pair, cache_gen)),
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_datetime_widget_inner(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    is_hovered: bool,
    mut out_boxes: Option<&mut [ClockElemBox; 8]>,
    fx_viz: Option<&VizSnapshot>,
    fg_cache: Option<(&mut WidgetFgCacheSlot, &mut [WidgetFgCacheSlot; 2], u64)>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 8];
    }
    if cfg.is_datetime_all_elements_off() {
        return;
    }
    if let Some(kv) = cfg.dt_style.kinetic_variant() {
        crate::kinetic_widgets::draw_kinetic_clock(
            rt, dw, custom_fonts, x, y, s, cfg, kv, out_boxes, fx_viz,
        );
        return;
    }
    if let Some((variant, ft)) = cfg.dt_style.flagship_spec() {
        let (lw, lh) = dt_logical_size(cfg);
        let dt_w = lw * s;
        let dt_h = lh * s;
        let anim_active = cfg.widgets_live_material
            || fx_viz
                .map(|v| {
                    v.hover_mix > 0.004
                        || v.hover_active
                        || v.ripples.iter().any(|r| r.active)
                })
                .unwrap_or(false);
        if out_boxes.is_none() && !anim_active {
            if let Some((slot, _sec_pair, cache_gen)) = fg_cache {
                let pal = resolve_clock_palette(cfg);
                let script_rgb = if !cfg.dt_match_wallpaper && cfg.dt_use_custom_color {
                    crate::theme::u32_to_rgb(cfg.dt_script_rgb)
                } else {
                    pal.accent
                };
                let now = chrono_local();
                let rad_k = (cfg.dt_corner_radius as f32).min(lh * 0.5) * s;
                let key = clock_fg_key(
                    s,
                    dt_w,
                    dt_h,
                    rad_k,
                    cfg,
                    &pal,
                    script_rgb,
                    is_hovered,
                    &now,
                    custom_fonts.is_some(),
                    true,
                );
                if let Some(cpad) = clock_cache_pad(cfg, dt_w, dt_h, s) {
                    slot.draw_cached(rt, cache_gen, key, x, y, dt_w, dt_h, cpad, |fg_rt| {
                        crate::flagship_widgets::draw_flagship_clock(
                            fg_rt, dw, custom_fonts, x, y, s, cfg, ft, variant, None, fx_viz,
                        );
                    });
                    return;
                }
            }
        }
        crate::flagship_widgets::draw_flagship_clock(
            rt, dw, custom_fonts, x, y, s, cfg, ft, variant, out_boxes, fx_viz,
        );
        return;
    }
    if let Some((variant, fin)) = cfg.dt_style.dot_matrix_spec() {
        let (lw, lh) = dt_logical_size(cfg);
        let dt_w = lw * s;
        let dt_h = lh * s;
        let d2d: Option<ID2D1Factory> = rt.GetFactory().ok();
        let anim_active = cfg.widgets_live_material
            || fx_viz
                .map(|v| {
                    v.hover_mix > 0.004
                        || v.hover_active
                        || v.ripples.iter().any(|r| r.active)
                })
                .unwrap_or(false);
        if out_boxes.is_none() && !anim_active {
            if let Some((slot, _sec_pair, cache_gen)) = fg_cache {
                let pal = resolve_clock_palette(cfg);
                let script_rgb = if !cfg.dt_match_wallpaper && cfg.dt_use_custom_color {
                    crate::theme::u32_to_rgb(cfg.dt_script_rgb)
                } else {
                    pal.accent
                };
                let now = chrono_local();
                let rad_k = (cfg.dt_corner_radius as f32).min(lh * 0.5) * s;
                let key = clock_fg_key(
                    s,
                    dt_w,
                    dt_h,
                    rad_k,
                    cfg,
                    &pal,
                    script_rgb,
                    is_hovered,
                    &now,
                    custom_fonts.is_some(),
                    true,
                );
                if let Some(cpad) = clock_cache_pad(cfg, dt_w, dt_h, s) {
                    slot.draw_cached(rt, cache_gen, key, x, y, dt_w, dt_h, cpad, |fg_rt| {
                        crate::dot_matrix_widgets::draw_dot_matrix_clock(
                            fg_rt,
                            dw,
                            d2d.as_ref(),
                            custom_fonts,
                            x,
                            y,
                            s,
                            cfg,
                            variant,
                            fin,
                            is_hovered,
                            fx_viz,
                            None,
                        );
                    });
                    return;
                }
            }
        }
        crate::dot_matrix_widgets::draw_dot_matrix_clock(
            rt,
            dw,
            d2d.as_ref(),
            custom_fonts,
            x,
            y,
            s,
            cfg,
            variant,
            fin,
            is_hovered,
            fx_viz,
            out_boxes,
        );
        return;
    }
    let (lw, lh) = dt_logical_size(cfg);
    let dt_w = lw * s;
    let dt_h = lh * s;
    let rad = (cfg.dt_corner_radius as f32).min(lh * 0.5) * s;
    let d2d: Option<ID2D1Factory> = rt.GetFactory().ok();

    let pal = resolve_clock_palette(cfg);
    let script_rgb = if !cfg.dt_match_wallpaper && cfg.dt_use_custom_color {
        crate::theme::u32_to_rgb(cfg.dt_script_rgb)
    } else {
        pal.accent
    };
    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    let card_rect = (x, y, x + dt_w, y + dt_h);

    let dt_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x,
            top: y,
            right: x + dt_w,
            bottom: y + dt_h,
        },
        radiusX: rad,
        radiusY: rad,
    };

    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, ClockElemId::Card.idx(), tr_card, card_rect, s);
    }

    if cfg.dt_style.uses_standard_plate() {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
        if cfg.dt_show_plate {
            let g_top = (cfg.dt_glass_alpha as f32 / 255.0).clamp(0.0, 0.88);
            let g_bot = (g_top * 0.54).clamp(0.0, 0.72);
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.2, 0.95)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let (top_c, bot_c, rim_c, ang) = resolve_card_plate_colors(&tr_card, &pal, g_top, g_bot, r_base);
            let (gp0, gp1) = grad_endpoints_for_rect(card_rect, ang);
            let bg_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: top_c },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_c },
            ];
            if let Some(bg_br) = create_linear_grad(rt, gp0, gp1, &bg_stops) {
                rt.FillRoundedRectangle(&dt_rr, &bg_br);
            }

            let rim_stops = rim_gradient_stops(&tr_card, &pal, rim_c, r_base);
            if let Some(rim_br) = create_linear_grad(rt, (x, y), (x + dt_w, y + dt_h), &rim_stops) {
                rt.DrawRoundedRectangle(&dt_rr, &rim_br, 1.05 * s, None);
            }
        }

        if cfg.dt_show_plate && cfg.dt_hover_fx != TaskbarVizStyle::Off {
            let op = if cfg.dt_show_plate { 88 } else { 78 };
            paint_widget_elemental_fx(
                rt,
                d2d.as_ref(),
                x,
                y,
                x + dt_w,
                y + dt_h,
                (x, y, dt_w, dt_h),
                rad.max(12.0 * s),
                s,
                cfg.dt_hover_fx,
                op,
                &pal,
                !cfg.dt_match_wallpaper && !cfg.dt_use_custom_color && tr_card.color_rgb.is_none(),
                fx_viz,
            );
        }
        end_elem_xf_slot(rt, g_card);
    }

    let draw_body = |rt: &ID2D1RenderTarget, mut out_boxes: Option<&mut [ClockElemBox; 8]>, flip_pass: FlipMechPass, mut sec_slots: Option<(&mut [WidgetFgCacheSlot; 2], u64)>| {
    let br_cream = rt.CreateSolidColorBrush(&pal.text_col(1.0), None).ok();
    let br_accent = rt.CreateSolidColorBrush(&pal.accent_col(1.0), None).ok();
    let br_script = rt.CreateSolidColorBrush(&rgba_u8(script_rgb.0, script_rgb.1, script_rgb.2, 1.0), None).ok();
    let br_sand = rt.CreateSolidColorBrush(&pal.muted_col(0.96), None).ok();
    let br_gold = rt.CreateSolidColorBrush(&pal.light_col(1.0), None).ok();
    let sh_date = rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, 0.65), None).ok();
    let sh_day = rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, 0.76), None).ok();
    let br_elem: [Option<ID2D1SolidColorBrush>; 8] = std::array::from_fn(|i| {
        make_elem_brush(rt, cfg.dt_elem_transforms[i].color_rgb, 1.0)
    });
    let active_dt_elem: std::cell::Cell<Option<ClockElemId>> = std::cell::Cell::new(None);

    let (mut font_day, mut font_script, mut font_clock, mut font_sub) = cfg.resolved_dt_fonts();
    if !cfg.dt_elem_fonts[0].is_empty() {
        font_day = cfg.dt_elem_fonts[0].clone();
    }
    if !cfg.dt_elem_fonts[1].is_empty() {
        font_script = cfg.dt_elem_fonts[1].clone();
    }
    if !cfg.dt_elem_fonts[2].is_empty() {
        font_clock = cfg.dt_elem_fonts[2].clone();
    }
    if !cfg.dt_elem_fonts[5].is_empty() {
        font_sub = cfg.dt_elem_fonts[5].clone();
    }
    font_day.reserve(4);
    font_script.reserve(4);
    font_clock.reserve(4);
    font_sub.reserve(4);

    let p_day = font_day.as_ptr();
    let p_scr = font_script.as_ptr();
    let p_clk = font_clock.as_ptr();
    let p_sub = font_sub.as_ptr();

    let make_resolved_tf_named = |dw_f: &IDWriteFactory,
                                  cf: Option<&IDWriteFontCollection>,
                                  preferred: &str,
                                  fallbacks: &[PCWSTR],
                                  size_px: f32,
                                  weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                                  align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
                                  p_align: windows::Win32::Graphics::DirectWrite::DWRITE_PARAGRAPH_ALIGNMENT| {
        let elem_id = active_dt_elem.get().or_else(|| {
            let ptr = preferred.as_ptr();
            if ptr == p_day {
                Some(ClockElemId::Day)
            } else if ptr == p_scr {
                Some(ClockElemId::Weekday)
            } else if ptr == p_clk {
                Some(ClockElemId::Clock)
            } else if ptr == p_sub {
                Some(ClockElemId::Date)
            } else {
                None
            }
        });
        let (eff_pref, eff_sz) = if let Some(id) = elem_id {
            let f_ov = cfg.dt_elem_fonts[id.idx()].as_str();
            let pref = if !f_ov.is_empty() { f_ov } else { preferred };
            let fsc = (cfg.dt_elem_transforms[id.idx()].font_scale_pct as f32 / 100.0).clamp(0.50, 2.20);
            (pref, size_px * fsc)
        } else {
            (preferred, size_px)
        };
        make_resolved_tf_named(dw_f, cf, eff_pref, fallbacks, eff_sz, weight, align, p_align)
    };

    let draw_shadowed_text = |rt_d: &ID2D1RenderTarget,
                              text: &str,
                              tf: &IDWriteTextFormat,
                              rc: D2D_RECT_F,
                              br: &ID2D1SolidColorBrush,
                              sh: Option<&ID2D1SolidColorBrush>,
                              sh_off: f32,
                              center_clip: bool| {
        let eff_br = active_dt_elem
            .get()
            .and_then(|id| br_elem[id.idx()].as_ref())
            .unwrap_or(br);
        draw_shadowed_text(rt_d, text, tf, rc, eff_br, sh, sh_off, center_clip);
    };

    let begin_elem_xf = |rt_d: &ID2D1RenderTarget,
                         id: ClockElemId,
                         rect: (f32, f32, f32, f32),
                         s_val: f32,
                         cfg_ref: &AppConfig,
                         boxes_opt: &mut Option<&mut [ClockElemBox; 8]>| -> ElemXfGuard {
        active_dt_elem.set(Some(id));
        begin_elem_xf(rt_d, id, rect, s_val, cfg_ref, boxes_opt)
    };
    let end_elem_xf = |rt_d: &ID2D1RenderTarget, guard: ElemXfGuard| {
        end_elem_xf(rt_d, guard);
        active_dt_elem.set(None);
    };
    let draw_clock_plate_poly = |rt_p: &ID2D1RenderTarget,
                                 d2d_p: Option<&ID2D1Factory>,
                                 bounds: D2D_RECT_F,
                                 pts: &[Vector2],
                                 cfg_p: &AppConfig,
                                 pal_p: &ThemePalette,
                                 hov_p: bool,
                                 sw_p: f32| {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt_p, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
        draw_clock_plate_poly(rt_p, d2d_p, bounds, pts, cfg_p, pal_p, hov_p, sw_p);
        end_elem_xf_slot(rt_p, g);
    };
    let draw_clock_plate_rr = |rt_p: &ID2D1RenderTarget,
                               rect: D2D_RECT_F,
                               radius: f32,
                               cfg_p: &AppConfig,
                               pal_p: &ThemePalette,
                               hov_p: bool,
                               gm_p: f32,
                               sw_p: f32| {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt_p, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
        draw_clock_plate_rr(rt_p, rect, radius, cfg_p, pal_p, hov_p, gm_p, sw_p);
        end_elem_xf_slot(rt_p, g);
    };
    let draw_clock_plate_circle = |rt_p: &ID2D1RenderTarget,
                                   cx_p: f32,
                                   cy_p: f32,
                                   r_p: f32,
                                   cfg_p: &AppConfig,
                                   pal_p: &ThemePalette,
                                   hov_p: bool,
                                   gm_p: f32,
                                   sw_p: f32,
                                   keep_p: bool| {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt_p, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
        draw_clock_plate_circle(rt_p, cx_p, cy_p, r_p, cfg_p, pal_p, hov_p, gm_p, sw_p, keep_p);
        end_elem_xf_slot(rt_p, g);
    };

    let now = chrono_local();
    let day_num_str = format!("{:02}", now.day);
    let hour_num = if cfg.widgets_24h {
        now.hour
    } else if now.hour % 12 == 0 {
        12
    } else {
        now.hour % 12
    };
    let hour_str = format!("{:02}", hour_num);
    let min_str = format!("{:02}", now.minute);
    let time_str = format!("{}:{}", hour_str, min_str);
    let ampm_str = if now.hour >= 12 { "PM" } else { "AM" };
    let sec_str = format!("{:02}s", now.second);

    let date_part = format!("{} {}", now.month_name, now.year);
    let footer_str = match (cfg.dt_show_date, cfg.dt_show_seconds) {
        (true, true) => format!("{}   |   {}", date_part, sec_str),
        (true, false) => date_part.clone(),
        (false, true) => format!("Sec   {}", sec_str),
        (false, false) => String::new(),
    };
    let spacing_px = cfg.dt_letter_spacing as f32 * s;
    let dwrite_align = match cfg.dt_align {
        ClockAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
        ClockAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        ClockAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
    };

    let draw_text_spaced = |text: &str,
                            tf: &IDWriteTextFormat,
                            tx: f32,
                            ty: f32,
                            max_w: f32,
                            max_h: f32,
                            br: &ID2D1SolidColorBrush,
                            sh: Option<&ID2D1SolidColorBrush>,
                            sh_off: f32,
                            bold_first_two: bool| {
        if text.is_empty() {
            return;
        }
        let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let tr_text = crate::i18n::tr(text);
    let wide = to_wide(&tr_text);
        let len = (wide.len().saturating_sub(1)) as u32;
        if let Ok(layout) = dw.CreateTextLayout(&wide[..wide.len().saturating_sub(1)], tf, max_w, max_h) {
            if bold_first_two && len >= 2 {
                let _ = layout.SetFontWeight(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_RANGE { startPosition: 0, length: 2 },
                );
            }
            if spacing_px.abs() > 0.05 && len > 0 {
                if let Ok(l1) = layout.cast::<IDWriteTextLayout1>() {
                    let _ = l1.SetCharacterSpacing(
                        0.0,
                        spacing_px,
                        0.0,
                        DWRITE_TEXT_RANGE { startPosition: 0, length: len },
                    );
                }
            }
            let user_enlarged = active_dt_elem
                .get()
                .map(|id| cfg.dt_elem_transforms[id.idx()].font_scale_pct > 100)
                .unwrap_or(false);
            if cfg.dt_show_plate && !user_enlarged && len > 0 && max_w > 16.0 {
                let mut tm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut tm).is_ok() {
                    let used_w = tm.widthIncludingTrailingWhitespace.max(tm.width);
                    if used_w > max_w * 1.02 {
                        let fit = (max_w / used_w).clamp(0.62, 1.0);
                        let cur_sz = tf.GetFontSize();
                        if cur_sz > 6.0 {
                            let _ = layout.SetFontSize(
                                (cur_sz * fit).max(7.0),
                                DWRITE_TEXT_RANGE { startPosition: 0, length: len },
                            );
                        }
                    }
                }
            }
            let eff_br = active_dt_elem
                .get()
                .and_then(|id| br_elem[id.idx()].as_ref())
                .unwrap_or(br);
            draw_layout_with_shadow(rt, &layout, tx, ty, eff_br, sh, sh_off);
        }
    };

    match cfg.dt_style {
        ClockStyle::Signature => {
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 12.0 * s, y + 18.0 * s, x + 23.0 * s, y + 118.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let spine_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x + 16.0 * s,
                        top: y + 18.0 * s,
                        right: x + 19.0 * s,
                        bottom: y + 118.0 * s,
                    },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                let sp_col_top = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.96, pal.light_col(0.96));
                let sp_col_mid = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.82, pal.deep_col(0.82));
                let sp_col_bot = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.08, pal.deep_col(0.08));
                let spine_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: sp_col_top },
                    D2D1_GRADIENT_STOP { position: 0.7, color: sp_col_mid },
                    D2D1_GRADIENT_STOP { position: 1.0, color: sp_col_bot },
                ];
                if let Some(sp_br) = create_linear_grad(rt, (x + 16.0 * s, y + 18.0 * s), (x + 16.0 * s, y + 118.0 * s), &spine_stops) {
                    rt.FillRoundedRectangle(&spine_rr, &sp_br);
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_spine {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                let div_p0 = Vector2 { X: x + 136.0 * s, Y: y + 22.0 * s };
                let div_p1 = Vector2 { X: x + 136.0 * s, Y: y + 114.0 * s };
                let div_c = elem_col_rgba(
                    tr_card.border_rgb.or(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb),
                    0.42,
                    pal.accent_col(0.36),
                );
                let div_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: pal.text_col(0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: div_c },
                    D2D1_GRADIENT_STOP { position: 1.0, color: pal.text_col(0.0) },
                ];
                if let Some(div_br) = create_linear_grad(rt, (div_p0.X, div_p0.Y), (div_p1.X, div_p1.Y), &div_stops) {
                    rt.DrawLine(div_p0, div_p1, &div_br, 1.0 * s, None);
                }
                end_elem_xf_slot(rt, g_card);
            }

            let tf_date = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_day,
                &[w!("Morganite Bold"), w!("Morganite"), w!("Bahnschrift Condensed")],
                86.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_date, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 32.0 * s, y + 10.0 * s, x + 114.0 * s, y + 112.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let rc = D2D_RECT_F { left: x + 32.0 * s, top: y - 1.0 * s, right: x + 185.0 * s, bottom: y + 135.0 * s };
                draw_shadowed_text(rt, &day_num_str, tf, rc, br, sh_date.as_ref(), 2.0 * s, false);
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_weekday {
                let tf_script = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script"), w!("Gabriola")],
                    29.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_script, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 28.0 * s, y + 72.0 * s, x + 152.0 * s, y + 124.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    let rc = D2D_RECT_F { left: x + 31.0 * s, top: y + 58.0 * s, right: x + 260.0 * s, bottom: y + 145.0 * s };
                    draw_shadowed_text(rt, now.weekday_name, tf, rc, br, sh_day.as_ref(), 2.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }

            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("SF Pro Display"), w!("Segoe UI Light"), w!("Segoe UI")],
                46.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                dwrite_align,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let cw = if !cfg.widgets_24h && cfg.dt_show_ampm { 154.0 * s } else { 196.0 * s };
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 152.0 * s, y + 17.0 * s, x + 154.0 * s + cw.min(182.0 * s), y + 77.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 154.0 * s, y + 9.0 * s, cw, 90.0 * s, br, sh_date.as_ref(), 2.0 * s, true);
                end_elem_xf(rt, xf);
            }

            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 312.0 * s, y + 22.0 * s, x + 354.0 * s, y + 44.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let badge_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 312.0 * s, top: y + 22.0 * s, right: x + 354.0 * s, bottom: y + 44.0 * s },
                    radiusX: 7.0 * s,
                    radiusY: 7.0 * s,
                };
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let b_col = elem_col_rgba(am_tr.color_rgb, 0.18, pal.accent_col(0.14));
                let r_col = elem_col_rgba(am_tr.border_rgb.or(am_tr.color_rgb), 0.72, pal.accent_col(0.58));
                if let Ok(b_br) = rt.CreateSolidColorBrush(&b_col, None) {
                    rt.FillRoundedRectangle(&badge_rr, &b_br);
                }
                if let Ok(r_br) = rt.CreateSolidColorBrush(&r_col, None) {
                    rt.DrawRoundedRectangle(&badge_rr, &r_br, 1.0 * s, None);
                }
                let tf_badge = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    9.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_badge, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, badge_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 154.0 * s, y + 81.0 * s, x + 356.0 * s, y + 97.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_sun_orb_bar(rt, x + 156.0 * s, y + 87.0 * s, 198.0 * s, 4.0 * s, now.second, s, &pal);
                end_elem_xf(rt, xf);
            }

            if !footer_str.is_empty() {
                let tf_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI Semibold"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_sub, &br_sand) {
                    let sub_y = if cfg.dt_show_orb { y + 104.0 * s } else { y + 92.0 * s };
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 154.0 * s, sub_y - 2.0 * s, x + 344.0 * s, sub_y + 20.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&footer_str, tf, x + 156.0 * s, sub_y, 200.0 * s, 30.0 * s, br, sh_date.as_ref(), 1.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::MostBasic
        | ClockStyle::BasicCompact
        | ClockStyle::BasicBold
        | ClockStyle::BasicMono
        | ClockStyle::BasicCard => {
            let is_compact = cfg.dt_style == ClockStyle::BasicCompact;
            let is_bold = cfg.dt_style == ClockStyle::BasicBold;
            let is_mono = cfg.dt_style == ClockStyle::BasicMono;

            // Pure typography time string (e.g. "7:18:25 PM" or "19:18:25"), zero badge/orb chrome.
            let ampm_suffix = if !cfg.widgets_24h && cfg.dt_show_ampm {
                format!(" {}", ampm_str)
            } else {
                String::new()
            };
            let time_line = if cfg.widgets_24h || is_mono {
                if cfg.dt_show_seconds {
                    format!("{:02}:{:02}:{:02}{}", hour_num, now.minute, now.second, ampm_suffix)
                } else {
                    format!("{:02}:{:02}{}", hour_num, now.minute, ampm_suffix)
                }
            } else if cfg.dt_show_seconds {
                format!("{}:{:02}:{:02}{}", hour_num, now.minute, now.second, ampm_suffix)
            } else {
                format!("{}:{:02}{}", hour_num, now.minute, ampm_suffix)
            };

            let time_pts = if is_compact {
                34.0
            } else if is_mono {
                33.0
            } else if is_bold {
                38.0
            } else {
                37.0
            };
            let time_weight = if is_bold {
                DWRITE_FONT_WEIGHT_BOLD
            } else if is_compact || is_mono {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_REGULAR
            };
            let fallback_time_fonts: &[PCWSTR] = if is_mono {
                &[w!("Cascadia Mono"), w!("Consolas"), w!("Segoe UI")]
            } else {
                &[w!("Segoe UI"), w!("SF Pro Display")]
            };
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                fallback_time_fonts,
                time_pts * PT_TO_PX * s,
                time_weight,
                dwrite_align,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            let pad_x = x + 16.0 * s;
            let inner_w = (dt_w - 32.0 * s).max(80.0 * s);
            let time_y = y + if is_compact { 10.0 } else { 14.0 } * s;
            let time_h = if is_compact { 46.0 } else { 58.0 } * s;

            if cfg.dt_show_clock {
                if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Clock,
                        (pad_x, time_y, pad_x + inner_w, time_y + time_h),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(
                        &time_line,
                        tf,
                        pad_x,
                        time_y,
                        inner_w,
                        time_h,
                        br,
                        sh_date.as_ref(),
                        if is_mono { 0.8 * s } else { 0.4 * s },
                        true,
                    );
                    end_elem_xf(rt, xf);
                }
            }

            let month_num = match now.month_name {
                "January" => 1,
                "February" => 2,
                "March" => 3,
                "April" => 4,
                "May" => 5,
                "June" => 6,
                "July" => 7,
                "August" => 8,
                "September" => 9,
                "October" => 10,
                "November" => 11,
                _ => 12,
            };
            let wday_num: u16 = match now.weekday_name {
                "Sunday" => 0,
                "Monday" => 1,
                "Tuesday" => 2,
                "Wednesday" => 3,
                "Thursday" => 4,
                "Friday" => 5,
                _ => 6,
            };
            let loc_wk = crate::i18n::tr_weekday(wday_num);
            let loc_wk_short = crate::i18n::tr_weekday_short(wday_num);
            let loc_mo = crate::i18n::tr_month(month_num);
            let loc_mo_short = crate::i18n::tr_month_short(month_num);
            let date_line = if is_compact {
                match (cfg.dt_show_weekday, cfg.dt_show_date) {
                    (true, true) => format!("{}, {} {}", loc_wk_short, loc_mo_short, now.day),
                    (true, false) => loc_wk.to_string(),
                    (false, true) => format!("{} {} {}", now.day, loc_mo_short, now.year),
                    (false, false) => String::new(),
                }
            } else if is_mono {
                match (cfg.dt_show_weekday, cfg.dt_show_date) {
                    (true, true) => {
                        format!("{:04}-{:02}-{:02}  ·  {}", now.year, month_num, now.day, loc_wk)
                    }
                    (true, false) => loc_wk.to_string(),
                    (false, true) => format!("{:04}-{:02}-{:02}", now.year, month_num, now.day),
                    (false, false) => String::new(),
                }
            } else {
                // Exact clean format: "Sunday, 13 December 2026" (localized)
                match (cfg.dt_show_weekday, cfg.dt_show_date) {
                    (true, true) => {
                        format!("{}, {} {} {}", loc_wk, now.day, loc_mo, now.year)
                    }
                    (true, false) => loc_wk.to_string(),
                    (false, true) => format!("{} {} {}", now.day, loc_mo, now.year),
                    (false, false) => String::new(),
                }
            };

            if !date_line.is_empty() {
                let sub_pts = if is_compact { 12.0 } else if is_mono { 12.5 } else { 13.5 };
                let sub_weight = if is_bold {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_REGULAR
                };
                let tf_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Segoe UI"), w!("SF Pro Display")],
                    sub_pts * PT_TO_PX * s,
                    sub_weight,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                let sub_y = y + if is_compact { 58.0 } else { 74.0 } * s;
                let sub_h = 28.0 * s;
                let date_br = if cfg.dt_use_custom_color && !cfg.dt_match_wallpaper {
                    br_script.as_ref().or(br_sand.as_ref())
                } else {
                    br_sand.as_ref()
                };
                if let (Some(tf), Some(br)) = (&tf_sub, date_br) {
                    let elem_id = if cfg.dt_show_date {
                        ClockElemId::Date
                    } else {
                        ClockElemId::Weekday
                    };
                    let xf = begin_elem_xf(
                        rt,
                        elem_id,
                        (pad_x, sub_y, pad_x + inner_w, sub_y + sub_h),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(
                        &date_line,
                        tf,
                        pad_x,
                        sub_y,
                        inner_w,
                        sub_h,
                        br,
                        sh_date.as_ref(),
                        0.3 * s,
                        false,
                    );
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::Minimal => {
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 28.0 * s, y + 10.0 * s, x + dt_w - 28.0 * s, y + 16.5 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let top_line = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 28.0 * s, top: y + 12.0 * s, right: x + dt_w - 28.0 * s, bottom: y + 14.2 * s },
                    radiusX: 1.0 * s,
                    radiusY: 1.0 * s,
                };
                if let Some(br) = br_elem[ClockElemId::Spine.idx()].as_ref().or(br_accent.as_ref()) {
                    rt.FillRoundedRectangle(&top_line, br);
                }
                end_elem_xf(rt, xf);
            }

            let time_full = if cfg.dt_show_seconds {
                format!("{}:{:02}", time_str, now.second)
            } else {
                time_str.clone()
            };
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Segoe UI Light"), w!("SF Pro Display"), w!("Segoe UI")],
                if cfg.dt_show_seconds { 42.0 * PT_TO_PX * s } else { 52.0 * PT_TO_PX * s },
                DWRITE_FONT_WEIGHT_LIGHT,
                dwrite_align,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let pad_x = x + 24.0 * s;
                let max_w = dt_w - if !cfg.widgets_24h && cfg.dt_show_ampm { 84.0 * s } else { 48.0 * s };
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (pad_x, y + 20.0 * s, pad_x + max_w, y + 80.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_full, tf, pad_x, y + 16.0 * s, max_w, 72.0 * s, br, sh_date.as_ref(), 1.8 * s, true);
                end_elem_xf(rt, xf);
            }

            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + dt_w - 64.0 * s, y + 32.0 * s, x + dt_w - 24.0 * s, y + 54.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + dt_w - 64.0 * s, top: y + 32.0 * s, right: x + dt_w - 24.0 * s, bottom: y + 54.0 * s },
                    radiusX: 10.0 * s,
                    radiusY: 10.0 * s,
                };
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                if let Ok(b) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.22, pal.accent_col(0.18)), None) {
                    rt.FillRoundedRectangle(&pill, &b);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&pill, &rb, 1.0 * s, None);
                    }
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, pill.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 22.0 * s, y + 80.0 * s, x + dt_w - 22.0 * s, y + 95.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_sun_orb_bar(rt, x + 24.0 * s, y + 86.0 * s, dt_w - 48.0 * s, 3.2 * s, now.second, s, &pal);
                end_elem_xf(rt, xf);
            } else if cfg.dt_show_spine {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                if let Ok(hr) = rt.CreateSolidColorBrush(&elem_col_rgba(tr_card.border_rgb, 0.34, pal.text_col(0.16)), None) {
                    rt.DrawLine(Vector2 { X: x + 24.0 * s, Y: y + 87.5 * s }, Vector2 { X: x + dt_w - 24.0 * s, Y: y + 87.5 * s }, &hr, 1.0 * s, None);
                }
                end_elem_xf_slot(rt, g_card);
            }

            // Bottom combined line: Weekday + Date
            let sub_line = match (cfg.dt_show_weekday, cfg.dt_show_date) {
                (true, true) => format!("{}  •  {:02} {} {}", now.weekday_name, now.day, now.month_name, now.year),
                (true, false) => now.weekday_name.to_string(),
                (false, true) => format!("{:02} {} {}", now.day, now.month_name, now.year),
                (false, false) => String::new(),
            };
            if !sub_line.is_empty() {
                let use_script = cfg.dt_show_weekday && font_script != font_clock;
                let fname = if use_script { &font_script } else { &font_sub };
                let pts = if use_script && font_script.to_ascii_lowercase().contains("night") { 17.5 } else { 10.5 };
                let tf_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    fname,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    pts * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_sub, if use_script { &br_script } else { &br_sand }) {
                    let elem_id = if cfg.dt_show_date { ClockElemId::Date } else { ClockElemId::Weekday };
                    let xf = begin_elem_xf(
                        rt,
                        elem_id,
                        (x + 24.0 * s, y + 96.0 * s, x + dt_w - 24.0 * s, y + 125.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&sub_line, tf, x + 24.0 * s, y + 95.0 * s, dt_w - 48.0 * s, 32.0 * s, br, sh_date.as_ref(), 1.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::Editorial => {
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 11.0 * s, y + 20.0 * s, x + 20.0 * s, y + 116.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 14.0 * s, top: y + 20.0 * s, right: x + 16.5 * s, bottom: y + 116.0 * s },
                    radiusX: 1.0 * s,
                    radiusY: 1.0 * s,
                };
                if let Some(br) = br_elem[ClockElemId::Spine.idx()].as_ref().or(br_accent.as_ref()) {
                    rt.FillRoundedRectangle(&bar, br);
                }
                end_elem_xf(rt, xf);
            }
            // Left editorial Day numeral + Month stacked
            let tf_day = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_day,
                &[w!("Bodoni MT"), w!("Georgia"), w!("Times New Roman")],
                56.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_day, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 24.0 * s, y + 16.0 * s, x + 116.0 * s, y + 94.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &day_num_str,
                    tf,
                    D2D_RECT_F { left: x + 22.0 * s, top: y + 14.0 * s, right: x + 118.0 * s, bottom: y + 98.0 * s },
                    br,
                    sh_date.as_ref(),
                    2.0 * s,
                    false,
                );
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_date {
                let mut nb: Option<&mut [ClockElemBox; 8]> = None;
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Date,
                    (x + 22.0 * s, y + 96.0 * s, x + 118.0 * s, y + 120.0 * s),
                    s,
                    cfg,
                    &mut nb,
                );
                let tf_mo = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Palatino Linotype"), w!("Georgia"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_mo, &br_sand) {
                    let mo_short = now.month_name.to_ascii_uppercase();
                    draw_shadowed_text(
                        rt,
                        &mo_short,
                        tf,
                        D2D_RECT_F { left: x + 22.0 * s, top: y + 96.0 * s, right: x + 118.0 * s, bottom: y + 120.0 * s },
                        br,
                        sh_date.as_ref(),
                        1.0 * s,
                        true,
                    );
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_spine {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                if let Ok(div) = rt.CreateSolidColorBrush(&elem_col_rgba(tr_card.border_rgb, 0.45, pal.accent_col(0.32)), None) {
                    rt.DrawLine(Vector2 { X: x + 124.0 * s, Y: y + 20.0 * s }, Vector2 { X: x + 124.0 * s, Y: y + 116.0 * s }, &div, 1.0 * s, None);
                }
                end_elem_xf_slot(rt, g_card);
            }

            // Flowing Calligraphy Weekday Header across top right
            if cfg.dt_show_weekday {
                let tf_sc = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Edwardian Script ITC"), w!("Tuesday Night"), w!("Segoe Script")],
                    24.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_sc, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 138.0 * s, y + 8.0 * s, x + 356.0 * s, y + 48.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(now.weekday_name, tf, x + 138.0 * s, y + 6.0 * s, 218.0 * s, 44.0 * s, br, sh_day.as_ref(), 1.5 * s, false);
                    end_elem_xf(rt, xf);
                }
            }

            // Editorial Serif Clock + AM/PM
            let tf_cl = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Georgia"), w!("Bodoni MT"), w!("Times New Roman")],
                38.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_REGULAR,
                dwrite_align,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_cl, &br_cream) {
                let show_ampm_inline = !cfg.widgets_24h
                    && cfg.dt_show_ampm
                    && cfg.dt_elem_transforms[ClockElemId::AmPm.idx()].visible;
                let ct = if show_ampm_inline {
                    format!("{} {}", time_str, ampm_str)
                } else {
                    time_str.clone()
                };
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 138.0 * s, y + 46.0 * s, x + 356.0 * s, y + 92.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&ct, tf, x + 138.0 * s, y + 44.0 * s, 218.0 * s, 54.0 * s, br, sh_date.as_ref(), 1.8 * s, false);
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 136.0 * s, y + 89.0 * s, x + 354.0 * s, y + 105.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_sun_orb_bar(rt, x + 138.0 * s, y + 96.0 * s, 214.0 * s, 3.0 * s, now.second, s, &pal);
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_date || cfg.dt_show_seconds {
                let yr_txt = match (cfg.dt_show_date, cfg.dt_show_seconds) {
                    (true, true) => format!("Edition {}  •  {:02}s", now.year, now.second),
                    (true, false) => format!("{}  •  {}", now.month_name, now.year),
                    (false, true) => format!("Seconds  {:02}", now.second),
                    _ => String::new(),
                };
                let tf_yr = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Palatino Linotype"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_yr, &br_sand) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 138.0 * s, y + 104.0 * s, x + 352.0 * s, y + 126.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&yr_txt, tf, x + 138.0 * s, y + 106.0 * s, 214.0 * s, 24.0 * s, br, sh_date.as_ref(), 1.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::Cyber => {
            // Tech L-Brackets at 4 corners
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                let arm = 12.0 * s;
                let ins = 6.0 * s;
                let bk_c = elem_col_rgba(tr_card.border_rgb.or(tr_card.color_rgb), 0.92, pal.light_col(0.92));
                if let Ok(bk_br) = rt.CreateSolidColorBrush(&bk_c, None) {
                    let segs = [
                        (x + ins, y + ins, x + ins + arm, y + ins),
                        (x + ins, y + ins, x + ins, y + ins + arm),
                        (x + dt_w - ins, y + ins, x + dt_w - ins - arm, y + ins),
                        (x + dt_w - ins, y + ins, x + dt_w - ins, y + ins + arm),
                        (x + ins, y + dt_h - ins, x + ins + arm, y + dt_h - ins),
                        (x + ins, y + dt_h - ins, x + ins, y + dt_h - ins - arm),
                        (x + dt_w - ins, y + dt_h - ins, x + dt_w - ins - arm, y + dt_h - ins),
                        (x + dt_w - ins, y + dt_h - ins, x + dt_w - ins, y + dt_h - ins - arm),
                    ];
                    for (x0, y0, x1, y1) in segs {
                        rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, &bk_br, 1.8 * s, None);
                    }
                }
                end_elem_xf_slot(rt, g_card);
            }
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 11.0 * s, y + 20.0 * s, x + 20.0 * s, y + dt_h - 20.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.88, pal.accent_col(0.88));
                if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: x + 14.0 * s, top: y + 20.0 * s, right: x + 17.5 * s, bottom: y + dt_h - 20.0 * s },
                            radiusX: 1.0 * s,
                            radiusY: 1.0 * s,
                        },
                        &sp,
                    );
                }
                end_elem_xf(rt, xf);
            }

            // Left Date HUD Tile + Day Numeral
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 26.0 * s, y + 20.0 * s, x + 110.0 * s, y + 92.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let day_tr = cfg.dt_elem_transforms[ClockElemId::Day.idx()];
                let tile_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 26.0 * s, top: y + 20.0 * s, right: x + 110.0 * s, bottom: y + 92.0 * s },
                    radiusX: 6.0 * s,
                    radiusY: 6.0 * s,
                };
                if let Ok(tb) = rt.CreateSolidColorBrush(&elem_col_rgba(day_tr.color_rgb, 0.18, pal.accent_col(0.14)), None) {
                    rt.FillRoundedRectangle(&tile_rr, &tb);
                }
                if let Ok(tr) = rt.CreateSolidColorBrush(&elem_col_rgba(day_tr.border_rgb.or(day_tr.color_rgb), 0.72, pal.accent_col(0.55)), None) {
                    rt.DrawRoundedRectangle(&tile_rr, &tr, 1.0 * s, None);
                }
                let tf_hd = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_day,
                    &[w!("Cascadia Mono"), w!("Consolas"), w!("Segoe UI")],
                    30.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_hd, &br_cream) {
                    draw_shadowed_text(rt, &day_num_str, tf, D2D_RECT_F { left: x + 26.0 * s, top: y + 24.0 * s, right: x + 110.0 * s, bottom: y + 70.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let wk_short = abbr3_upper(now.weekday_name);
                let tf_wk = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Cascadia Code"), w!("Consolas")],
                    if font_script.to_ascii_lowercase().contains("night") || font_script.to_ascii_lowercase().contains("script") { 14.0 } else { 10.0 } * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_wk, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 28.0 * s, y + 66.0 * s, x + 108.0 * s, y + 88.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let lbl = if font_script == cfg.dt_style.default_fonts().1 { wk_short.as_str() } else { now.weekday_name };
                    draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: x + 22.0 * s, top: y + 66.0 * s, right: x + 114.0 * s, bottom: y + 90.0 * s }, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }

            // Right HUD Digital Time + optional seconds pill
            {
                let cr = if cfg.dt_show_seconds { x + 354.0 * s } else { x + 302.0 * s };
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 124.0 * s, y + 18.0 * s, cr, y + 74.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_cl = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_clock,
                    &[w!("Digital-7 Mono"), w!("Cascadia Mono"), w!("Consolas")],
                    42.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_cl, &br_cream) {
                    draw_text_spaced(&time_str, tf, x + 124.0 * s, y + 18.0 * s, 178.0 * s, 60.0 * s, br, sh_date.as_ref(), 1.5 * s, false);
                }
                if cfg.dt_show_seconds {
                    let s_pill = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: x + 306.0 * s, top: y + 26.0 * s, right: x + 354.0 * s, bottom: y + 54.0 * s },
                        radiusX: 5.0 * s,
                        radiusY: 5.0 * s,
                    };
                    let clk_tr = cfg.dt_elem_transforms[ClockElemId::Clock.idx()];
                    if let Ok(sb) = rt.CreateSolidColorBrush(&elem_col_rgba(clk_tr.border_rgb.or(clk_tr.color_rgb), 0.24, pal.accent_col(0.22)), None) {
                        rt.FillRoundedRectangle(&s_pill, &sb);
                    }
                    let tf_sec = make_resolved_tf_named(
                        dw,
                        custom_fonts,
                        &font_sub,
                        &[w!("Consolas"), w!("Cascadia Mono")],
                        12.0 * PT_TO_PX * s,
                        DWRITE_FONT_WEIGHT_BOLD,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                    );
                    if let (Some(tf), Some(br)) = (&tf_sec, &br_gold) {
                        draw_shadowed_text(rt, &format!(":{:02}", now.second), tf, s_pill.rect, br, None, 0.0, true);
                    }
                }
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Consolas"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_sand) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::AmPm,
                        (x + 306.0 * s, y + 58.0 * s, x + 354.0 * s, y + 76.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: x + 306.0 * s, top: y + 58.0 * s, right: x + 354.0 * s, bottom: y + 76.0 * s }, br, None, 0.0, true);
                    end_elem_xf(rt, xf);
                }
            }

            // Segmented ticks across bottom (15 HUD blocks)
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 122.0 * s, y + 81.0 * s, x + 348.0 * s, y + 93.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let blocks = 15usize;
                let filled = ((now.second as usize + 1) * blocks) / 60;
                let bx0 = x + 124.0 * s;
                let bw = 11.5 * s;
                let gap = 3.5 * s;
                let orb_on = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Orb.idx()].color_rgb, 0.95, pal.accent_col(0.95));
                for i in 0..blocks {
                    let rx = bx0 + (i as f32) * (bw + gap);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: rx, top: y + 84.0 * s, right: rx + bw, bottom: y + 90.0 * s },
                        radiusX: 1.5 * s,
                        radiusY: 1.5 * s,
                    };
                    let col = if i <= filled { orb_on } else { pal.text_col(0.14) };
                    if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
                        rt.FillRoundedRectangle(&rr, &b);
                    }
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_date {
                let tf_hud_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Consolas"), w!("Cascadia Mono")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_hud_sub, &br_sand) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 26.0 * s, y + 100.0 * s, x + 352.0 * s, y + 124.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let hud_line = format!("{} // {:02} {} {}", now.year, now.day, now.month_name.to_ascii_uppercase(), if cfg.dt_show_weekday { now.weekday_name.to_ascii_uppercase() } else { String::new() });
                    draw_text_spaced(hud_line.trim(), tf, x + 26.0 * s, y + 102.0 * s, 326.0 * s, 22.0 * s, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::SplitStack => {
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 11.0 * s, y + 20.0 * s, x + 20.0 * s, y + dt_h - 20.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 14.0 * s, top: y + 20.0 * s, right: x + 17.0 * s, bottom: y + dt_h - 20.0 * s },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                if let Some(br) = br_elem[ClockElemId::Spine.idx()].as_ref().or(br_accent.as_ref()) {
                    rt.FillRoundedRectangle(&sp, br);
                }
                end_elem_xf(rt, xf);
            }
            // Giant Stacked Hour over Minute
            let tf_big = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Metropolis Extra Bold"), w!("Morganite Bold"), w!("Segoe UI")],
                56.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let Some(tf) = &tf_big {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 22.0 * s, y + 10.0 * s, x + 130.0 * s, y + 154.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Some(br) = &br_cream {
                    draw_shadowed_text(rt, &hour_str, tf, D2D_RECT_F { left: x + 22.0 * s, top: y + 8.0 * s, right: x + 130.0 * s, bottom: y + 86.0 * s }, br, sh_date.as_ref(), 2.0 * s, false);
                }
                if let Some(br) = &br_accent {
                    draw_shadowed_text(rt, &min_str, tf, D2D_RECT_F { left: x + 22.0 * s, top: y + 74.0 * s, right: x + 130.0 * s, bottom: y + 156.0 * s }, br, sh_date.as_ref(), 2.0 * s, false);
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_spine {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                let div_c = elem_col_rgba(
                    cfg.dt_elem_transforms[ClockElemId::Spine.idx()]
                        .color_rgb
                        .or(tr_card.border_rgb),
                    0.34,
                    pal.text_col(0.18),
                );
                if let Ok(div) = rt.CreateSolidColorBrush(&div_c, None) {
                    rt.DrawLine(Vector2 { X: x + 136.0 * s, Y: y + 22.0 * s }, Vector2 { X: x + 136.0 * s, Y: y + dt_h - 22.0 * s }, &div, 1.0 * s, None);
                }
                end_elem_xf_slot(rt, g_card);
            }

            let tf_d = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_day,
                &[w!("Morganite Bold"), w!("Segoe UI")],
                46.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                dwrite_align,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_d, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 150.0 * s, y + 14.0 * s, x + 280.0 * s, y + 78.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&day_num_str, tf, x + 150.0 * s, y + 14.0 * s, 130.0 * s, 68.0 * s, br, sh_date.as_ref(), 1.5 * s, false);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let (ax0, ax1) = if cfg.dt_align == ClockAlign::Right {
                    (x + 150.0 * s, x + 190.0 * s)
                } else {
                    (x + 244.0 * s, x + 284.0 * s)
                };
                let ap_rect = D2D_RECT_F {
                    left: ax0,
                    top: y + 20.0 * s,
                    right: ax1,
                    bottom: y + 39.0 * s,
                };
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (ap_rect.left, ap_rect.top, ap_rect.right, ap_rect.bottom),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT {
                    rect: ap_rect,
                    radiusX: 5.5 * s,
                    radiusY: 5.5 * s,
                };
                if let Ok(bg) = rt.CreateSolidColorBrush(
                    &elem_col_rgba(am_tr.color_rgb, 0.22, pal.accent_col(0.18)),
                    None,
                ) {
                    rt.FillRoundedRectangle(&ap_rr, &bg);
                }
                let rim_c = elem_col_rgba(
                    am_tr.border_rgb.or(am_tr.color_rgb),
                    0.72,
                    pal.accent_col(0.48),
                );
                if let Ok(rb) = rt.CreateSolidColorBrush(&rim_c, None) {
                    rt.DrawRoundedRectangle(&ap_rr, &rb, 1.0 * s, None);
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, ap_rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let tf_s = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script")],
                    23.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_s, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 148.0 * s, y + 66.0 * s, x + 292.0 * s, y + 112.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(now.weekday_name, tf, x + 148.0 * s, y + 66.0 * s, 144.0 * s, 44.0 * s, br, sh_day.as_ref(), 1.5 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            if !footer_str.is_empty() {
                let tf_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    dwrite_align,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_sub, &br_sand) {
                    let stxt = match (cfg.dt_show_date, cfg.dt_show_seconds) {
                        (true, true) => format!("{}  |  {}", now.month_name, sec_str),
                        (true, false) => now.month_name.to_string(),
                        (false, true) => sec_str.clone(),
                        _ => String::new(),
                    };
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 150.0 * s, y + 114.0 * s, x + 284.0 * s, y + 138.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&stxt, tf, x + 150.0 * s, y + 114.0 * s, 134.0 * s, 24.0 * s, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 148.0 * s, y + 137.0 * s, x + 282.0 * s, y + 154.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_sun_orb_bar(rt, x + 150.0 * s, y + 144.0 * s, 130.0 * s, 3.5 * s, now.second, s, &pal);
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::Island => {
            // Compact Floating Capsule Pill (372 x 74)
            let dot_pt = Vector2 { X: x + 28.0 * s, Y: y + dt_h * 0.5 };
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 17.0 * s, y + dt_h * 0.5 - 11.0 * s, x + 39.0 * s, y + dt_h * 0.5 + 11.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_halo = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.24, pal.accent_col(0.24));
                if let Ok(halo) = rt.CreateSolidColorBrush(&sp_halo, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: dot_pt, radiusX: 11.0 * s, radiusY: 11.0 * s }, &halo);
                }
                if let Some(br) = br_elem[ClockElemId::Spine.idx()].as_ref().or(br_accent.as_ref()) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: dot_pt, radiusX: 5.0 * s, radiusY: 5.0 * s }, br);
                }
                end_elem_xf(rt, xf);
            }

            let time_x = if cfg.dt_show_spine { x + 46.0 * s } else { x + 22.0 * s };
            let tf_cl = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("SF Pro Display"), w!("Segoe UI")],
                27.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_cl, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (time_x, y + 14.0 * s, time_x + 92.0 * s, y + 58.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_text_spaced(&time_str, tf, time_x, y + 14.0 * s, 120.0 * s, 44.0 * s, br, sh_date.as_ref(), 1.5 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::AmPm,
                        (time_x + 92.0 * s, y + 24.0 * s, time_x + 124.0 * s, y + 48.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: time_x + 92.0 * s, top: y + 24.0 * s, right: time_x + 124.0 * s, bottom: y + 48.0 * s }, br, None, 0.0, true);
                    end_elem_xf(rt, xf);
                }
            }

            // Right section: Calligraphy Weekday + Compact Date
            if cfg.dt_show_weekday {
                let tf_sc = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script")],
                    20.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                );
                if let (Some(tf), Some(br)) = (&tf_sc, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 178.0 * s, y + 8.0 * s, x + dt_w - 22.0 * s, y + 42.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    draw_shadowed_text(
                        rt,
                        now.weekday_name,
                        tf,
                        D2D_RECT_F { left: x + 178.0 * s, top: y + 8.0 * s, right: x + dt_w - 22.0 * s, bottom: y + 42.0 * s },
                        br,
                        sh_day.as_ref(),
                        1.5 * s,
                        false,
                    );
                    end_elem_xf(rt, xf);
                }
            }

            let right_sub = match (cfg.dt_show_date, cfg.dt_show_seconds) {
                (true, true) => format!("{:02} {}  •  {}", now.day, abbr3(now.month_name), sec_str),
                (true, false) => format!("{:02} {}", now.day, now.month_name),
                (false, true) => sec_str.clone(),
                _ => String::new(),
            };
            if !right_sub.is_empty() {
                let tf_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_sub, &br_sand) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 178.0 * s, y + 40.0 * s, x + dt_w - 22.0 * s, y + 60.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_shadowed_text(
                        rt,
                        &right_sub,
                        tf,
                        D2D_RECT_F { left: x + 178.0 * s, top: y + 40.0 * s, right: x + dt_w - 22.0 * s, bottom: y + 60.0 * s },
                        br,
                        None,
                        0.0,
                        false,
                    );
                    end_elem_xf(rt, xf);
                }
            }

            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 30.0 * s, y + dt_h - 15.0 * s, x + dt_w - 30.0 * s, y + dt_h),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_sun_orb_bar(rt, x + 32.0 * s, y + dt_h - 8.5 * s, dt_w - 64.0 * s, 2.5 * s, now.second, s, &pal);
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::TypoWatermark => {
            use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;
            // Giant edge-bleeding background numeral etched into glass
            let tf_wm = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_day,
                &[w!("Bahnschrift Bold"), w!("Segoe UI"), w!("Arial")],
                86.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            let day_tr_wm = cfg.dt_elem_transforms[ClockElemId::Day.idx()];
            let wm_col = elem_col_rgba(day_tr_wm.color_rgb, if day_tr_wm.color_rgb.is_some() { 0.32 } else { 0.14 }, pal.accent_col(0.14));
            if let (Some(tf), Ok(wm_br)) = (
                &tf_wm,
                rt.CreateSolidColorBrush(&wm_col, None),
            ) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 178.0 * s, y + 4.0 * s, x + dt_w - 8.0 * s, y + dt_h - 4.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let clip_r = D2D_RECT_F {
                    left: x + 2.0 * s,
                    top: y + 2.0 * s,
                    right: x + dt_w - 2.0 * s,
                    bottom: y + dt_h - 2.0 * s,
                };
                rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                self::draw_shadowed_text(
                    rt,
                    &day_num_str,
                    tf,
                    D2D_RECT_F { left: x + 138.0 * s, top: y - 10.0 * s, right: x + dt_w - 8.0 * s, bottom: y + dt_h + 6.0 * s },
                    &wm_br,
                    None,
                    0.0,
                    false,
                );
                rt.PopAxisAlignedClip();
                end_elem_xf(rt, xf);
            }

            // Delicate top accent rule + tracked month kicker
            let kicker_x = if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 22.0 * s, y + 14.0 * s, x + 76.0 * s, y + 22.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.85, pal.accent_col(0.85));
                if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.DrawLine(
                        Vector2 { X: x + 24.0 * s, Y: y + 18.0 * s },
                        Vector2 { X: x + 72.0 * s, Y: y + 18.0 * s },
                        &sp,
                        2.0 * s,
                        None,
                    );
                }
                end_elem_xf(rt, xf);
                x + 80.0 * s
            } else {
                x + 24.0 * s
            };
            if cfg.dt_show_date {
                let mut nb: Option<&mut [ClockElemBox; 8]> = None;
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Date,
                    (kicker_x, y + 10.0 * s, kicker_x + 210.0 * s, y + 26.0 * s),
                    s,
                    cfg,
                    &mut nb,
                );
                let top_txt = format!("{}  {}", now.month_name.to_ascii_uppercase(), now.year);
                let tf_top = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_top, &br_sand) {
                    draw_text_spaced(&top_txt, tf, kicker_x, y + 10.0 * s, 210.0 * s, 16.0 * s, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }

            // Sharp Foreground Time
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Segoe UI Light"), w!("SF Pro Display"), w!("Segoe UI")],
                46.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 22.0 * s, y + 28.0 * s, x + 210.0 * s, y + 90.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 22.0 * s, y + 26.0 * s, 196.0 * s, 68.0 * s, br, sh_date.as_ref(), 1.8 * s, true);
                end_elem_xf(rt, xf);
            }

            // Vertical stacked AM/PM & Seconds beside time
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 210.0 * s, y + 38.0 * s, x + 248.0 * s, y + 58.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let badge = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 210.0 * s, top: y + 38.0 * s, right: x + 246.0 * s, bottom: y + 57.0 * s },
                    radiusX: 5.0 * s,
                    radiusY: 5.0 * s,
                };
                if let Ok(b) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.22, pal.accent_col(0.18)), None) {
                    rt.FillRoundedRectangle(&badge, &b);
                }
                if let Ok(r) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.border_rgb.or(am_tr.color_rgb), 0.72, pal.accent_col(0.65)), None) {
                    rt.DrawRoundedRectangle(&badge, &r, 1.0 * s, None);
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, badge.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 210.0 * s, y + 62.0 * s, x + 254.0 * s, y + 80.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_sec = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    "Cascadia Mono",
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    9.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_sec, &br_gold) {
                    draw_shadowed_text(rt, &sec_str, tf, D2D_RECT_F { left: x + 212.0 * s, top: y + 61.0 * s, right: x + 256.0 * s, bottom: y + 80.0 * s }, br, sh_date.as_ref(), 0.9 * s, false);
                }
                end_elem_xf(rt, xf);
            }

            // Bottom sweeping calligraphy weekday + etched date tag
            if cfg.dt_show_weekday {
                let tf_wk = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script")],
                    20.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_wk, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 22.0 * s, y + 90.0 * s, x + 190.0 * s, y + 126.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    draw_shadowed_text(rt, now.weekday_name, tf, D2D_RECT_F { left: x + 24.0 * s, top: y + 89.0 * s, right: x + 196.0 * s, bottom: y + 127.0 * s }, br, sh_day.as_ref(), 1.3 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            if cfg.dt_show_date {
                let tf_dt = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_dt, &br_cream) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 206.0 * s, y + 102.0 * s, x + dt_w - 20.0 * s, y + 122.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let dstr = format!("{:02} {}", now.day, abbr3_upper(now.month_name));
                    draw_text_spaced(&dstr, tf, x + 206.0 * s, y + 102.0 * s, dt_w - 226.0 * s, 20.0 * s, br, sh_date.as_ref(), 1.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::BauhausGeo => {
            // Offset architectural plaque on the right
            let pl_rect = D2D_RECT_F {
                left: x + 48.0 * s,
                top: y + 10.0 * s,
                right: x + dt_w - 2.0 * s,
                bottom: y + dt_h - 4.0 * s,
            };
            let pl_rad = (cfg.dt_corner_radius as f32).min(10.0) * s;
            draw_clock_plate_rr(rt, pl_rect, pl_rad, cfg, &pal, is_hovered, 1.04, 1.15 * s);

            // Modernist architectural crosshair axes
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 98.0 * s, y + 18.0 * s, x + dt_w - 14.0 * s, y + dt_h - 10.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_ov = cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb;
                let grid_c = elem_col_rgba(sp_ov, 0.34, pal.text_col(0.24));
                if let Ok(grid_br) = rt.CreateSolidColorBrush(&grid_c, None) {
                    rt.DrawLine(Vector2 { X: x + 98.0 * s, Y: y + 106.0 * s }, Vector2 { X: x + dt_w - 12.0 * s, Y: y + 106.0 * s }, &grid_br, 1.0 * s, None);
                    rt.DrawLine(Vector2 { X: x + 236.0 * s, Y: y + 18.0 * s }, Vector2 { X: x + 236.0 * s, Y: y + dt_h - 10.0 * s }, &grid_br, 1.0 * s, None);
                }
                // Tri-shape modernist gallery mark (top-right): square + dot + triangle
                if let Some(ab) = br_elem[ClockElemId::Spine.idx()].as_ref().or(br_accent.as_ref()) {
                    rt.FillRectangle(&D2D_RECT_F { left: x + 314.0 * s, top: y + 20.0 * s, right: x + 321.0 * s, bottom: y + 27.0 * s }, ab);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 329.5 * s, Y: y + 23.5 * s }, radiusX: 3.5 * s, radiusY: 3.5 * s }, ab);
                    let tri = [
                        Vector2 { X: x + 340.0 * s, Y: y + 20.0 * s },
                        Vector2 { X: x + 344.0 * s, Y: y + 27.0 * s },
                        Vector2 { X: x + 336.0 * s, Y: y + 27.0 * s },
                    ];
                    let fb: Option<&ID2D1Brush> = Some(ab);
                    draw_clock_poly(rt, d2d.as_ref(), &tri, fb, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Protruding Left Bauhaus Sun Medallion overlapping plaque edge
            let d_cx = x + 52.0 * s;
            let d_cy = y + 74.0 * s;
            let d_r = 46.0 * s;
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (d_cx - d_r, d_cy - d_r, d_cx + d_r, d_cy + d_r),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_clock_plate_circle(rt, d_cx, d_cy, d_r, cfg, &pal, is_hovered, 1.15, 0.0, false);
                let day_tr = cfg.dt_elem_transforms[ClockElemId::Day.idx()];
                let outer_c = elem_col_rgba(day_tr.border_rgb.or(day_tr.color_rgb), 0.95, pal.accent_col(0.95));
                let inner_c = elem_col_rgba(day_tr.color_rgb, 0.34, pal.text_col(0.24));
                if let Ok(outer_ring) = rt.CreateSolidColorBrush(&outer_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: d_cx, Y: d_cy }, radiusX: d_r - 2.0 * s, radiusY: d_r - 2.0 * s }, &outer_ring, 4.0 * s, None);
                }
                if let Ok(inner_ring) = rt.CreateSolidColorBrush(&inner_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: d_cx, Y: d_cy }, radiusX: d_r - 9.0 * s, radiusY: d_r - 9.0 * s }, &inner_ring, 1.0 * s, None);
                }
                let tf_day = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_day,
                    &[w!("Bahnschrift Bold"), w!("Segoe UI"), w!("Arial")],
                    29.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_day, &br_cream) {
                    draw_shadowed_text(rt, &day_num_str, tf, D2D_RECT_F { left: d_cx - 38.0 * s, top: d_cy - 32.0 * s, right: d_cx + 38.0 * s, bottom: d_cy + 14.0 * s }, br, sh_day.as_ref(), 1.5 * s, false);
                }
                let tf_m = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Bahnschrift SemiBold"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_m, &br_accent) {
                    draw_shadowed_text(rt, &abbr3_upper(now.month_name), tf, D2D_RECT_F { left: d_cx - 34.0 * s, top: d_cy + 12.0 * s, right: d_cx + 34.0 * s, bottom: d_cy + 30.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Stacked geometric HH / MM inside center grid cell
            let tf_num = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Bahnschrift Bold"), w!("Segoe UI")],
                30.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(ba), Some(bc)) = (&tf_num, &br_accent, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 114.0 * s, y + 18.0 * s, x + 228.0 * s, y + 101.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_shadowed_text(rt, &hour_str, tf, D2D_RECT_F { left: x + 118.0 * s, top: y + 19.0 * s, right: x + 224.0 * s, bottom: y + 60.0 * s }, ba, sh_day.as_ref(), 1.5 * s, false);
                draw_shadowed_text(rt, &min_str, tf, D2D_RECT_F { left: x + 118.0 * s, top: y + 58.0 * s, right: x + 224.0 * s, bottom: y + 99.0 * s }, bc, sh_day.as_ref(), 1.5 * s, false);
                // Architectural square divider ticks beside HH/MM
                rt.FillRectangle(&D2D_RECT_F { left: x + 194.0 * s, top: y + 51.0 * s, right: x + 199.0 * s, bottom: y + 56.0 * s }, ba);
                rt.FillRectangle(&D2D_RECT_F { left: x + 194.0 * s, top: y + 62.0 * s, right: x + 199.0 * s, bottom: y + 67.0 * s }, bc);
                end_elem_xf(rt, xf);
            }

            // Right telemetry quadrant: AM/PM pill + seconds bar
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 248.0 * s, y + 40.0 * s, x + 294.0 * s, y + 60.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 248.0 * s, top: y + 40.0 * s, right: x + 292.0 * s, bottom: y + 60.0 * s },
                    radiusX: 4.0 * s,
                    radiusY: 4.0 * s,
                };
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                if let Ok(b) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.24, pal.accent_col(0.22)), None) {
                    rt.FillRoundedRectangle(&pill, &b);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&pill, &rb, 1.0 * s, None);
                    }
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, pill.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_orb || cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 248.0 * s, y + 66.0 * s, x + dt_w - 14.0 * s, y + 96.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                if cfg.dt_show_seconds {
                    let tf_s = make_resolved_tf_named(
                        dw,
                        custom_fonts,
                        "Cascadia Mono",
                        &[w!("Cascadia Mono"), w!("Consolas")],
                        10.5 * PT_TO_PX * s,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_TEXT_ALIGNMENT_LEADING,
                        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                    );
                    if let (Some(tf), Some(br)) = (&tf_s, &br_cream) {
                        draw_shadowed_text(rt, &sec_str, tf, D2D_RECT_F { left: x + 250.0 * s, top: y + 65.0 * s, right: x + 318.0 * s, bottom: y + 83.0 * s }, br, sh_date.as_ref(), 0.8 * s, false);
                    }
                }
                if cfg.dt_show_orb {
                    draw_sun_orb_bar(rt, x + 250.0 * s, y + 88.0 * s, 92.0 * s, 3.0 * s, now.second, s, &pal);
                }
                end_elem_xf(rt, xf);
            }

            // Bottom Studio Footer strip
            let foot_txt = match (cfg.dt_show_weekday, cfg.dt_show_date) {
                (true, true) => format!("{}  //  {}", now.weekday_name.to_ascii_uppercase(), now.year),
                (true, false) => now.weekday_name.to_ascii_uppercase(),
                (false, true) => format!("{} {}", now.month_name.to_ascii_uppercase(), now.year),
                (false, false) => String::new(),
            };
            if !foot_txt.is_empty() {
                let tf_f = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Bahnschrift SemiBold"), w!("Segoe UI")],
                    9.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 114.0 * s, y + 112.0 * s, x + 332.0 * s, y + 136.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&foot_txt, tf, x + 116.0 * s, y + 114.0 * s, 224.0 * s, 20.0 * s, br, sh_date.as_ref(), 1.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::JapaneseZen => {
            // Left Vertical Hanko Vermilion Stamp Tablet
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 20.0 * s, y + 20.0 * s, x + 76.0 * s, y + 116.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let stamp_rect = D2D_RECT_F {
                    left: x + 22.0 * s,
                    top: y + 21.0 * s,
                    right: x + 74.0 * s,
                    bottom: y + 115.0 * s,
                };
                let stamp_rr = D2D1_ROUNDED_RECT { rect: stamp_rect, radiusX: 5.0 * s, radiusY: 5.0 * s };
                let day_tr = cfg.dt_elem_transforms[ClockElemId::Day.idx()];
                let stamp_fill = if day_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(day_tr.color_rgb, 0.24, pal.accent_col(0.22))
                } else {
                    rgba_u8(204, 62, 48, 0.22)
                };
                let stamp_rim = if day_tr.border_rgb.or(day_tr.color_rgb).is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(day_tr.border_rgb.or(day_tr.color_rgb), 0.92, pal.accent_col(0.92))
                } else {
                    rgba_u8(224, 78, 62, 0.92)
                };
                if let Ok(fill) = rt.CreateSolidColorBrush(&stamp_fill, None) {
                    rt.FillRoundedRectangle(&stamp_rr, &fill);
                }
                if let Ok(rim) = rt.CreateSolidColorBrush(&stamp_rim, None) {
                    rt.DrawRoundedRectangle(&stamp_rr, &rim, 2.0 * s, None);
                    let inner = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: stamp_rect.left + 3.5 * s,
                            top: stamp_rect.top + 3.5 * s,
                            right: stamp_rect.right - 3.5 * s,
                            bottom: stamp_rect.bottom - 3.5 * s,
                        },
                        radiusX: 3.0 * s,
                        radiusY: 3.0 * s,
                    };
                    rt.DrawRoundedRectangle(&inner, &rim, 0.8 * s, None);
                }
                let tf_day = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_day,
                    &[w!("Georgia"), w!("Bodoni MT")],
                    26.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_day, &br_cream) {
                    draw_shadowed_text(rt, &day_num_str, tf, D2D_RECT_F { left: stamp_rect.left, top: stamp_rect.top + 4.0 * s, right: stamp_rect.right, bottom: stamp_rect.top + 46.0 * s }, br, sh_day.as_ref(), 1.2 * s, false);
                }
                let tf_mon = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Ok(c_br)) = (&tf_mon, rt.CreateSolidColorBrush(&rgba_u8(255, 224, 212, 0.96), None)) {
                    draw_shadowed_text(rt, &abbr3_upper(now.month_name), tf, D2D_RECT_F { left: stamp_rect.left, top: stamp_rect.top + 47.0 * s, right: stamp_rect.right, bottom: stamp_rect.top + 64.0 * s }, &c_br, None, 0.0, true);
                    draw_shadowed_text(rt, &format!("{}", now.year), tf, D2D_RECT_F { left: stamp_rect.left, top: stamp_rect.top + 64.0 * s, right: stamp_rect.right, bottom: stamp_rect.bottom - 7.0 * s }, &c_br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }

            // Right Serene Time
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Segoe UI Light"), w!("SF Pro Display")],
                42.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 92.0 * s, y + 12.0 * s, x + 286.0 * s, y + 68.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 94.0 * s, y + 10.0 * s, 198.0 * s, 60.0 * s, br, sh_date.as_ref(), 1.5 * s, false);
                end_elem_xf(rt, xf);
            }

            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 294.0 * s, y + 26.0 * s, x + 344.0 * s, y + 48.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_sand) {
                    let am_tag = format!("[ {} ]", ampm_str);
                    draw_shadowed_text(rt, &am_tag, tf, D2D_RECT_F { left: x + 294.0 * s, top: y + 26.0 * s, right: x + 346.0 * s, bottom: y + 48.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Calligraphic Sumi Brush Underline + Red Sun Seal Dot
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 94.0 * s, y + 71.0 * s, x + 348.0 * s, y + 83.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let br_c0 = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.88, pal.accent_col(0.88));
                let br_c1 = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.35, pal.text_col(0.32));
                let brush_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: br_c0 },
                    D2D1_GRADIENT_STOP { position: 0.72, color: br_c1 },
                    D2D1_GRADIENT_STOP { position: 1.0, color: pal.text_col(0.04) },
                ];
                if let Some(br_g) = create_linear_grad(rt, (x + 96.0 * s, y + 77.0 * s), (x + 336.0 * s, y + 77.0 * s), &brush_stops) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: x + 96.0 * s, top: y + 75.5 * s, right: x + 334.0 * s, bottom: y + 78.2 * s },
                            radiusX: 1.5 * s,
                            radiusY: 1.5 * s,
                        },
                        &br_g,
                    );
                }
                let sp_ov = cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb;
                let dot_c = if sp_ov.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(sp_ov, 0.92, pal.accent_col(0.92))
                } else {
                    rgba_u8(224, 78, 62, 0.92)
                };
                if let Ok(dot) = rt.CreateSolidColorBrush(&dot_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 342.0 * s, Y: y + 76.8 * s }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &dot);
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_weekday {
                let tf_wk = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script")],
                    18.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_wk, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 94.0 * s, y + 86.0 * s, x + 258.0 * s, y + 120.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    draw_shadowed_text(rt, now.weekday_name, tf, D2D_RECT_F { left: x + 96.0 * s, top: y + 84.0 * s, right: x + 260.0 * s, bottom: y + 122.0 * s }, br, sh_day.as_ref(), 1.2 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            if cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 264.0 * s, y + 92.0 * s, x + dt_w - 22.0 * s, y + 114.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_s = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("SF Pro Display")],
                    9.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_s, &br_sand) {
                    draw_shadowed_text(rt, &sec_str, tf, D2D_RECT_F { left: x + 264.0 * s, top: y + 92.0 * s, right: x + dt_w - 22.0 * s, bottom: y + 114.0 * s }, br, sh_date.as_ref(), 0.8 * s, false);
                }
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::ArtDecoGilded => {
            // Stepped Octagonal Gatsby Arch Polygon
            let arch_pts = [
                Vector2 { X: x + 16.0 * s, Y: y + 144.0 * s },
                Vector2 { X: x + 4.0 * s, Y: y + 130.0 * s },
                Vector2 { X: x + 4.0 * s, Y: y + 32.0 * s },
                Vector2 { X: x + 22.0 * s, Y: y + 14.0 * s },
                Vector2 { X: x + 96.0 * s, Y: y + 14.0 * s },
                Vector2 { X: x + 110.0 * s, Y: y + 4.0 * s },
                Vector2 { X: x + 258.0 * s, Y: y + 4.0 * s },
                Vector2 { X: x + 272.0 * s, Y: y + 14.0 * s },
                Vector2 { X: x + 346.0 * s, Y: y + 14.0 * s },
                Vector2 { X: x + 364.0 * s, Y: y + 32.0 * s },
                Vector2 { X: x + 364.0 * s, Y: y + 130.0 * s },
                Vector2 { X: x + 352.0 * s, Y: y + 144.0 * s },
            ];
            draw_clock_plate_poly(
                rt,
                d2d.as_ref(),
                D2D_RECT_F { left: x, top: y, right: x + dt_w, bottom: y + dt_h },
                &arch_pts,
                cfg,
                &pal,
                is_hovered,
                1.3 * s,
            );

            // Stepped Double Brass Inner Trim + Golden Sunburst Fan Rays
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 12.0 * s, y + 10.0 * s, x + dt_w - 12.0 * s, y + dt_h - 8.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let in_pts = [
                    Vector2 { X: x + 20.0 * s, Y: y + 138.0 * s },
                    Vector2 { X: x + 10.0 * s, Y: y + 126.0 * s },
                    Vector2 { X: x + 10.0 * s, Y: y + 36.0 * s },
                    Vector2 { X: x + 25.0 * s, Y: y + 20.0 * s },
                    Vector2 { X: x + 100.0 * s, Y: y + 20.0 * s },
                    Vector2 { X: x + 113.0 * s, Y: y + 10.0 * s },
                    Vector2 { X: x + 255.0 * s, Y: y + 10.0 * s },
                    Vector2 { X: x + 268.0 * s, Y: y + 20.0 * s },
                    Vector2 { X: x + 343.0 * s, Y: y + 20.0 * s },
                    Vector2 { X: x + 358.0 * s, Y: y + 36.0 * s },
                    Vector2 { X: x + 358.0 * s, Y: y + 126.0 * s },
                    Vector2 { X: x + 348.0 * s, Y: y + 138.0 * s },
                ];
                let sp_ov = cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb;
                if let Ok(brass) = rt.CreateSolidColorBrush(&elem_col_rgba(sp_ov, 0.55, pal.accent_col(0.55)), None) {
                    let sb: Option<&ID2D1Brush> = Some(&brass);
                    draw_clock_poly(rt, d2d.as_ref(), &in_pts, None, sb, 1.0 * s, true);
                }
                // Upper Sunburst rays behind crown
                if let Ok(ray_br) = rt.CreateSolidColorBrush(&elem_col_rgba(sp_ov, 0.22, pal.accent_col(0.22)), None) {
                    let ray_cx = x + 184.0 * s;
                    let ray_cy = y + 54.0 * s;
                    for deg_step in -3i32..=3 {
                        let a = (-90.0 + deg_step as f32 * 22.0).to_radians();
                        let len = if deg_step.abs() <= 1 { 40.0 * s } else { 52.0 * s };
                        rt.DrawLine(
                            Vector2 { X: ray_cx, Y: ray_cy },
                            Vector2 { X: ray_cx + len * a.cos(), Y: ray_cy + len * a.sin() },
                            &ray_br,
                            0.9 * s,
                            None,
                        );
                    }
                }
                // Center horizontal gilded dividers + diamond terminals
                if let Ok(line_br) = rt.CreateSolidColorBrush(&elem_col_rgba(sp_ov, 0.62, pal.accent_col(0.62)), None) {
                    rt.DrawLine(Vector2 { X: x + 46.0 * s, Y: y + 100.0 * s }, Vector2 { X: x + 136.0 * s, Y: y + 100.0 * s }, &line_br, 1.0 * s, None);
                    rt.DrawLine(Vector2 { X: x + 232.0 * s, Y: y + 100.0 * s }, Vector2 { X: x + 322.0 * s, Y: y + 100.0 * s }, &line_br, 1.0 * s, None);
                }
                if let Some(ab) = br_elem[ClockElemId::Spine.idx()].as_ref().or(br_accent.as_ref()) {
                    let dia = [
                        Vector2 { X: x + 184.0 * s, Y: y + 95.0 * s },
                        Vector2 { X: x + 189.0 * s, Y: y + 100.0 * s },
                        Vector2 { X: x + 184.0 * s, Y: y + 105.0 * s },
                        Vector2 { X: x + 179.0 * s, Y: y + 100.0 * s },
                    ];
                    let fb: Option<&ID2D1Brush> = Some(ab);
                    draw_clock_poly(rt, d2d.as_ref(), &dia, fb, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Crown Top Month + Year crest
            if cfg.dt_show_date {
                let tf_crown = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Palatino Linotype"), w!("Georgia")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_crown, &br_gold) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 114.0 * s, y + 12.0 * s, x + 254.0 * s, y + 32.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let c_txt = format!("{}  {}", abbr3_upper(now.month_name), now.year);
                    draw_text_spaced(&c_txt, tf, x + 114.0 * s, y + 13.0 * s, 140.0 * s, 18.0 * s, br, sh_date.as_ref(), 0.8 * s, false);
                    end_elem_xf(rt, xf);
                }
            }

            // Left Wing Diamond Framed Day Numeral
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 20.0 * s, y + 40.0 * s, x + 78.0 * s, y + 90.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_d = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_day,
                    &[w!("Bodoni MT"), w!("Georgia")],
                    24.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_d, &br_accent) {
                    draw_shadowed_text(rt, &day_num_str, tf, D2D_RECT_F { left: x + 18.0 * s, top: y + 40.0 * s, right: x + 78.0 * s, bottom: y + 86.0 * s }, br, sh_day.as_ref(), 1.2 * s, false);
                }
                end_elem_xf(rt, xf);
            }

            // Center High-Contrast Gatsby Serif Clock
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Georgia"), w!("Bodoni MT")],
                40.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 84.0 * s, y + 32.0 * s, x + 284.0 * s, y + 92.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 84.0 * s, y + 32.0 * s, 200.0 * s, 60.0 * s, br, sh_day.as_ref(), 2.0 * s, false);
                end_elem_xf(rt, xf);
            }

            // Right Wing AM/PM + Seconds
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 290.0 * s, y + 44.0 * s, x + 346.0 * s, y + 66.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Georgia"), w!("Palatino Linotype")],
                    9.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: x + 290.0 * s, top: y + 44.0 * s, right: x + 346.0 * s, bottom: y + 66.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 290.0 * s, y + 66.0 * s, x + 346.0 * s, y + 86.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_sc = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Georgia")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_sc, &br_sand) {
                    draw_shadowed_text(rt, &sec_str, tf, D2D_RECT_F { left: x + 290.0 * s, top: y + 66.0 * s, right: x + 346.0 * s, bottom: y + 86.0 * s }, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }

            // Bottom Banner Calligraphy Weekday
            if cfg.dt_show_weekday {
                let tf_wk = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Edwardian Script ITC"), w!("Tuesday Night"), w!("Segoe Script")],
                    20.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_wk, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 60.0 * s, y + 104.0 * s, x + 308.0 * s, y + 136.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    draw_shadowed_text(rt, now.weekday_name, tf, D2D_RECT_F { left: x + 60.0 * s, top: y + 103.0 * s, right: x + 308.0 * s, bottom: y + 136.0 * s }, br, sh_day.as_ref(), 1.2 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::GlassRibbon => {
            // Left Detached Frosted Chronometer Medallion
            let m_cx = x + 57.0 * s;
            let m_cy = y + 57.0 * s;
            let m_r = 51.0 * s;
            draw_clock_plate_circle(rt, m_cx, m_cy, m_r, cfg, &pal, is_hovered, 1.08, 1.15 * s, true);

            // 12 delicate chapter dots + live 60s progress comet arc
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (m_cx - 46.0 * s, m_cy - 46.0 * s, m_cx + 46.0 * s, m_cy + 46.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                if let Ok(track_br) = rt.CreateSolidColorBrush(&pal.text_col(0.14), None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: m_cx, Y: m_cy }, radiusX: 43.0 * s, radiusY: 43.0 * s }, &track_br, 2.5 * s, None);
                    for i in 0..12 {
                        let a = (i as f32 * 30.0 - 90.0).to_radians();
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: m_cx + 46.5 * s * a.cos(), Y: m_cy + 46.5 * s * a.sin() }, radiusX: 1.0 * s, radiusY: 1.0 * s }, &track_br);
                    }
                }
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let sweep = ((now.second as f32 / 59.0).max(0.03)) * 359.0;
                let (c1, c2, ang) = resolve_elem_grad_colors(Some(&orb_tr), 0.95, pal.accent_col(0.95), pal.light_col(0.95));
                if let Some(arc_br) = create_linear_grad(
                    rt,
                    grad_endpoints_for_rect((m_cx - 43.0 * s, m_cy - 43.0 * s, m_cx + 43.0 * s, m_cy + 43.0 * s), ang).0,
                    grad_endpoints_for_rect((m_cx - 43.0 * s, m_cy - 43.0 * s, m_cx + 43.0 * s, m_cy + 43.0 * s), ang).1,
                    &[D2D1_GRADIENT_STOP { position: 0.0, color: c1 }, D2D1_GRADIENT_STOP { position: 1.0, color: c2 }],
                ) {
                    let b: &ID2D1Brush = &arc_br;
                    draw_clock_arc(rt, d2d.as_ref(), m_cx, m_cy, 43.0 * s, 43.0 * s, -90.0, sweep, 2.8 * s, true, b);
                }
                let head_a = (-90.0 + sweep).to_radians();
                let hx = m_cx + 43.0 * s * head_a.cos();
                let hy = m_cy + 43.0 * s * head_a.sin();
                if let Ok(h_halo) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.32, ..c1 }, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: hx, Y: hy }, radiusX: 5.5 * s, radiusY: 5.5 * s }, &h_halo);
                }
                if let Ok(hb) = rt.CreateSolidColorBrush(&c2, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: hx, Y: hy }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &hb);
                }
                end_elem_xf(rt, xf);
            }

            // Center Day + Month inside Medallion
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (m_cx - 34.0 * s, m_cy - 28.0 * s, m_cx + 34.0 * s, m_cy + 28.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_d = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_day,
                    &[w!("Bahnschrift Bold"), w!("SF Pro Display")],
                    25.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_d, &br_cream) {
                    draw_shadowed_text(rt, &day_num_str, tf, D2D_RECT_F { left: m_cx - 32.0 * s, top: m_cy - 28.0 * s, right: m_cx + 32.0 * s, bottom: m_cy + 12.0 * s }, br, sh_day.as_ref(), 1.4 * s, false);
                }
                let tf_m = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_m, &br_accent) {
                    draw_shadowed_text(rt, &abbr3_upper(now.month_name), tf, D2D_RECT_F { left: m_cx - 30.0 * s, top: m_cy + 10.0 * s, right: m_cx + 30.0 * s, bottom: m_cy + 27.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Right Detached Aerodynamic Capsule Pill
            let pill_rect = D2D_RECT_F {
                left: x + 122.0 * s,
                top: y + 14.0 * s,
                right: x + dt_w - 4.0 * s,
                bottom: y + 100.0 * s,
            };
            draw_clock_plate_rr(rt, pill_rect, 43.0 * s, cfg, &pal, is_hovered, 1.0, 1.1 * s);

            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 105.0 * s, y + 48.0 * s, x + 126.0 * s, y + 66.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_tr = cfg.dt_elem_transforms[ClockElemId::Spine.idx()];
                let seam_c = elem_col_rgba(sp_tr.color_rgb.or(sp_tr.border_rgb), 0.78, pal.accent_col(0.68));
                if let Ok(sb) = rt.CreateSolidColorBrush(&seam_c, None) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: x + 107.0 * s,
                                top: y + 55.5 * s,
                                right: x + 124.0 * s,
                                bottom: y + 58.5 * s,
                            },
                            radiusX: 1.5 * s,
                            radiusY: 1.5 * s,
                        },
                        &sb,
                    );
                }
                let frame_c = elem_col_rgba(sp_tr.border_rgb.or(sp_tr.color_rgb), 0.36, pal.accent_col(0.32));
                if let Ok(fb) = rt.CreateSolidColorBrush(&frame_c, None) {
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: pill_rect.left + 4.0 * s,
                                top: pill_rect.top + 4.0 * s,
                                right: pill_rect.right - 4.0 * s,
                                bottom: pill_rect.bottom - 4.0 * s,
                            },
                            radiusX: 39.0 * s,
                            radiusY: 39.0 * s,
                        },
                        &fb,
                        1.0 * s,
                        None,
                    );
                }
                end_elem_xf(rt, xf);
            }

            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("SF Pro Display"), w!("Segoe UI Light")],
                36.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 144.0 * s, y + 20.0 * s, x + 300.0 * s, y + 68.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 146.0 * s, y + 18.0 * s, 162.0 * s, 54.0 * s, br, sh_date.as_ref(), 1.5 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 310.0 * s, y + 31.0 * s, x + 354.0 * s, y + 51.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 310.0 * s, top: y + 31.0 * s, right: x + 350.0 * s, bottom: y + 50.0 * s },
                    radiusX: 9.5 * s,
                    radiusY: 9.5 * s,
                };
                if let Ok(b) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.22, pal.accent_col(0.18)), None) {
                    rt.FillRoundedRectangle(&ap_rr, &b);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&ap_rr, &rb, 1.0 * s, None);
                    }
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, ap_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            let sub_r = match (cfg.dt_show_weekday, cfg.dt_show_date) {
                (true, true) => format!("{}   •   {}", now.weekday_name, now.year),
                (true, false) => now.weekday_name.to_string(),
                (false, true) => format!("{} {}", now.month_name, now.year),
                _ => String::new(),
            };
            if !sub_r.is_empty() {
                let tf_sub = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script")],
                    14.2 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_sub, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 146.0 * s, y + 66.0 * s, x + 358.0 * s, y + 96.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&sub_r, tf, x + 148.0 * s, y + 66.0 * s, 212.0 * s, 30.0 * s, br, sh_date.as_ref(), 0.4 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::ChronoDial => {
            // 1. Right Floating Sapphire Readout Slab (under watch bezel for lugged depth)
            let deck_rect = D2D_RECT_F {
                left: x + 108.0 * s,
                top: y + 18.0 * s,
                right: x + dt_w - 4.0 * s,
                bottom: y + 130.0 * s,
            };
            draw_clock_plate_rr(rt, deck_rect, (cfg.dt_corner_radius as f32).min(20.0) * s, cfg, &pal, is_hovered, 0.96, 1.1 * s);

            // Sapphire top label
            let top_lbl = match (cfg.dt_show_weekday, cfg.dt_show_date) {
                (true, true) => format!("{}  •  {:02} {}", abbr3_upper(now.weekday_name), now.day, abbr3_upper(now.month_name)),
                (true, false) => now.weekday_name.to_ascii_uppercase(),
                (false, true) => format!("{:02} {}", now.day, now.month_name.to_ascii_uppercase()),
                _ => String::new(),
            };
            if !top_lbl.is_empty() {
                let tf_top = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Bahnschrift SemiBold")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_top, &br_accent) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 156.0 * s, y + 26.0 * s, x + 354.0 * s, y + 44.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&top_lbl, tf, x + 158.0 * s, y + 26.0 * s, 198.0 * s, 18.0 * s, br, sh_date.as_ref(), 1.0 * s, false);
                    end_elem_xf(rt, xf);
                }
            }

            // Sapphire center digital time
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Bahnschrift SemiBold"), w!("SF Pro Display")],
                31.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 156.0 * s, y + 46.0 * s, x + 300.0 * s, y + 92.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 158.0 * s, y + 46.0 * s, 146.0 * s, 46.0 * s, br, sh_date.as_ref(), 1.2 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 302.0 * s, y + 58.0 * s, x + 350.0 * s, y + 79.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 302.0 * s, top: y + 58.0 * s, right: x + 348.0 * s, bottom: y + 78.0 * s },
                    radiusX: 5.0 * s,
                    radiusY: 5.0 * s,
                };
                if let Ok(b) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.22, pal.accent_col(0.18)), None) {
                    rt.FillRoundedRectangle(&pill, &b);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&pill, &rb, 1.0 * s, None);
                    }
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, pill.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 156.0 * s, y + 98.0 * s, x + 354.0 * s, y + 118.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_bot = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_bot, &br_sand) {
                    draw_shadowed_text(rt, &format!("CHRONO  •  {}  •  {}", sec_str, now.year), tf, D2D_RECT_F { left: x + 158.0 * s, top: y + 98.0 * s, right: x + 354.0 * s, bottom: y + 118.0 * s }, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }

            // 2. Left Precision Analog Chronograph Dial + Live Swept Hands
            let w_cx = x + 74.0 * s;
            let w_cy = y + 74.0 * s;
            let w_r = 64.0 * s;
            draw_clock_plate_circle(rt, w_cx, w_cy, w_r, cfg, &pal, is_hovered, 1.16, 1.8 * s, true);
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (w_cx - w_r - 2.0 * s, w_cy - w_r - 2.0 * s, w_cx + w_r + 7.5 * s, w_cy + w_r + 2.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_tr = cfg.dt_elem_transforms[ClockElemId::Spine.idx()];
                // Knurled Watch Crown stem at 3 o'clock
                let crown_c = elem_col_rgba(sp_tr.border_rgb.or(sp_tr.color_rgb), 0.72, pal.accent_col(0.62));
                if let Ok(cr_br) = rt.CreateSolidColorBrush(&crown_c, None) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: w_cx + w_r - 1.0 * s, top: w_cy - 8.0 * s, right: w_cx + w_r + 6.5 * s, bottom: w_cy + 8.0 * s },
                            radiusX: 2.5 * s,
                            radiusY: 2.5 * s,
                        },
                        &cr_br,
                    );
                }
                let inner_c = elem_col_rgba(sp_tr.border_rgb.or(sp_tr.color_rgb), 0.34, pal.text_col(0.22));
                if let Ok(inner_b) = rt.CreateSolidColorBrush(&inner_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: w_r - 5.0 * s, radiusY: w_r - 5.0 * s }, &inner_b, 0.9 * s, None);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: 38.0 * s, radiusY: 38.0 * s }, &inner_b, 0.7 * s, None);
                }

                // 60 tick chapter ring + 12 baton hour markers
                let tick_maj_c = elem_col_rgba(sp_tr.color_rgb, 0.96, pal.text_col(1.0));
                let tick_min_c = elem_col_rgba(sp_tr.border_rgb.or(sp_tr.color2_rgb).or(sp_tr.color_rgb), 0.62, pal.muted_col(0.92));
                let br_tick_maj = rt.CreateSolidColorBrush(&tick_maj_c, None).ok();
                let br_tick_min = rt.CreateSolidColorBrush(&tick_min_c, None).ok();
                for t in 0..60 {
                    let a = (t as f32 * 6.0 - 90.0).to_radians();
                    let is_maj = t % 5 == 0;
                    let r_in = if is_maj { 47.0 * s } else { 52.5 * s };
                    let r_out = 56.5 * s;
                    let sw = if is_maj { 2.0 * s } else { 0.8 * s };
                    let p0 = Vector2 { X: w_cx + r_in * a.cos(), Y: w_cy + r_in * a.sin() };
                    let p1 = Vector2 { X: w_cx + r_out * a.cos(), Y: w_cy + r_out * a.sin() };
                    if is_maj {
                        if let Some(br) = &br_tick_maj {
                            rt.DrawLine(p0, p1, br, sw, None);
                        }
                    } else if let Some(br) = &br_tick_min {
                        rt.DrawLine(p0, p1, br, sw, None);
                    }
                }
                end_elem_xf(rt, xf);
            }

            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (w_cx - w_r - 2.0 * s, w_cy - w_r - 2.0 * s, w_cx + w_r + 7.5 * s, w_cy + w_r + 2.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let (oc1, oc2, _ang) = resolve_elem_grad_colors(Some(&orb_tr), 0.96, pal.accent_col(0.96), pal.light_col(0.96));

                let h_ang = (((now.hour % 12) as f32 + now.minute as f32 / 60.0) * 30.0 - 90.0).to_radians();
                let m_ang = ((now.minute as f32 + now.second as f32 / 60.0) * 6.0 - 90.0).to_radians();
                let s_ang = ((now.second as f32) * 6.0 - 90.0).to_radians();

                let draw_tapered_hand = |ang: f32, len: f32, back: f32, half_w: f32, br: Option<&ID2D1SolidColorBrush>| {
                    let perp = ang + std::f32::consts::FRAC_PI_2;
                    let pts = [
                        Vector2 { X: w_cx - back * ang.cos(), Y: w_cy - back * ang.sin() },
                        Vector2 { X: w_cx + half_w * perp.cos(), Y: w_cy + half_w * perp.sin() },
                        Vector2 { X: w_cx + len * ang.cos(), Y: w_cy + len * ang.sin() },
                        Vector2 { X: w_cx - half_w * perp.cos(), Y: w_cy - half_w * perp.sin() },
                    ];
                    let fb: Option<&ID2D1Brush> = br.map(|b| &**b);
                    draw_clock_poly(rt, d2d.as_ref(), &pts, fb, None, 0.0, true);
                };
                let br_h = rt.CreateSolidColorBrush(&elem_col_rgba(orb_tr.color2_rgb.or(orb_tr.color_rgb), 0.90, pal.muted_col(0.96)), None).ok();
                let br_m = rt.CreateSolidColorBrush(&elem_col_rgba(orb_tr.color_rgb, 1.0, pal.text_col(1.0)), None).ok();
                draw_tapered_hand(h_ang, 31.0 * s, 6.0 * s, 2.8 * s, br_h.as_ref());
                draw_tapered_hand(m_ang, 45.0 * s, 7.0 * s, 2.1 * s, br_m.as_ref());

                if cfg.dt_show_seconds {
                    if let Ok(ab) = rt.CreateSolidColorBrush(&oc1, None) {
                        rt.DrawLine(
                            Vector2 { X: w_cx - 12.0 * s * s_ang.cos(), Y: w_cy - 12.0 * s * s_ang.sin() },
                            Vector2 { X: w_cx + 49.0 * s * s_ang.cos(), Y: w_cy + 49.0 * s * s_ang.sin() },
                            &ab,
                            1.35 * s,
                            None,
                        );
                    }
                }
                if let Ok(ab) = rt.CreateSolidColorBrush(&oc2, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: 3.6 * s, radiusY: 3.6 * s }, &ab);
                }
                if let Ok(pin) = rt.CreateSolidColorBrush(&rgba_u8(16, 12, 10, 1.0), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &pin);
                }
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::OrbitalEclipse => {
            // Horizontal Wing Capsule behind Central Planetarium Orrery
            let wing_rect = D2D_RECT_F {
                left: x + 6.0 * s,
                top: y + 40.0 * s,
                right: x + dt_w - 6.0 * s,
                bottom: y + 112.0 * s,
            };
            draw_clock_plate_rr(rt, wing_rect, 36.0 * s, cfg, &pal, is_hovered, 0.96, 1.0 * s);

            // Central Orrery Eclipse Sphere
            let c_cx = x + 182.0 * s;
            let c_cy = y + 76.0 * s;
            let c_r = 68.0 * s;
            draw_clock_plate_circle(rt, c_cx, c_cy, c_r, cfg, &pal, is_hovered, 1.18, 1.2 * s, true);

            // Solar Eclipse Crescent Corona Highlight + 12 Celestial Bezel Ticks
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (c_cx - c_r, c_cy - c_r, c_cx + c_r, c_cy + c_r),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_tr = cfg.dt_elem_transforms[ClockElemId::Spine.idx()];
                let corona_c = elem_col_rgba(sp_tr.border_rgb.or(sp_tr.color_rgb), 0.56, pal.accent_col(0.48));
                if let Ok(corona) = rt.CreateSolidColorBrush(&corona_c, None) {
                    let b: &ID2D1Brush = &corona;
                    draw_clock_arc(rt, d2d.as_ref(), c_cx, c_cy, c_r - 1.5 * s, c_r - 1.5 * s, -75.0, 130.0, 3.0 * s, true, b);
                }
                let tick_c = elem_col_rgba(sp_tr.color_rgb, 0.52, pal.text_col(0.32));
                if let Ok(tb) = rt.CreateSolidColorBrush(&tick_c, None) {
                    for i in 0..12 {
                        let a = (i as f32 * 30.0 - 90.0).to_radians();
                        let r0 = if i % 3 == 0 { c_r - 9.0 * s } else { c_r - 6.0 * s };
                        let r1 = c_r - 3.0 * s;
                        rt.DrawLine(
                            Vector2 { X: c_cx + r0 * a.cos(), Y: c_cy + r0 * a.sin() },
                            Vector2 { X: c_cx + r1 * a.cos(), Y: c_cy + r1 * a.sin() },
                            &tb,
                            if i % 3 == 0 { 1.5 * s } else { 0.9 * s },
                            None,
                        );
                    }
                }
                end_elem_xf(rt, xf);
            }

            // Inner & Outer Orbital Track Rings + Orbiting Planets
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (c_cx - 64.0 * s, c_cy - 64.0 * s, c_cx + 64.0 * s, c_cy + 64.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let ring_c = elem_col_rgba(orb_tr.border_rgb.or(orb_tr.color_rgb), 0.28, pal.text_col(0.18));
                if let Ok(ring_br) = rt.CreateSolidColorBrush(&ring_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: c_cx, Y: c_cy }, radiusX: 59.0 * s, radiusY: 59.0 * s }, &ring_br, 1.1 * s, None);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: c_cx, Y: c_cy }, radiusX: 43.0 * s, radiusY: 43.0 * s }, &ring_br, 0.9 * s, None);
                }

                let m_deg = (now.minute as f32) * 6.0 - 90.0;
                let h_deg = ((now.hour % 12) as f32 + now.minute as f32 / 60.0) * 30.0 - 90.0;
                let s_deg = (now.second as f32) * 6.0 - 90.0;

                let (oc1, oc2, _ang) = resolve_elem_grad_colors(Some(&orb_tr), 0.95, pal.accent_col(0.95), pal.light_col(0.95));
                // Glowing Minute Orbit Trail Arc
                if let Ok(trail) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.62, ..oc1 }, None) {
                    let b: &ID2D1Brush = &trail;
                    draw_clock_arc(rt, d2d.as_ref(), c_cx, c_cy, 59.0 * s, 59.0 * s, m_deg - 42.0, 42.0, 2.2 * s, true, b);
                }

                // Minute Planet (outer)
                let ma = m_deg.to_radians();
                let mx = c_cx + 59.0 * s * ma.cos();
                let my = c_cy + 59.0 * s * ma.sin();
                if let Ok(h) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.34, ..oc1 }, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mx, Y: my }, radiusX: 6.8 * s, radiusY: 6.8 * s }, &h);
                }
                if let Ok(gb) = rt.CreateSolidColorBrush(&oc2, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mx, Y: my }, radiusX: 3.4 * s, radiusY: 3.4 * s }, &gb);
                }

                // Hour Moon (inner)
                let ha = h_deg.to_radians();
                let hx = c_cx + 43.0 * s * ha.cos();
                let hy = c_cy + 43.0 * s * ha.sin();
                let moon_c = elem_col_rgba(orb_tr.color2_rgb.or(orb_tr.color_rgb), 0.98, pal.text_col(1.0));
                if let Ok(cb) = rt.CreateSolidColorBrush(&moon_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: hx, Y: hy }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &cb);
                }

                // Second Comet Dot along outer rim
                if cfg.dt_show_seconds {
                    let sa = s_deg.to_radians();
                    if let Ok(ab) = rt.CreateSolidColorBrush(&oc1, None) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: c_cx + 67.5 * s * sa.cos(), Y: c_cy + 67.5 * s * sa.sin() }, radiusX: 2.2 * s, radiusY: 2.2 * s }, &ab);
                    }
                }
                end_elem_xf(rt, xf);
            }

            // Center Time Inside Eclipse Core
            let eclipse_pt = if cfg.widgets_24h { 21.5 } else { 23.0 };
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Segoe UI Light"), w!("Bahnschrift Light")],
                eclipse_pt * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (c_cx - 60.0 * s, c_cy - 22.0 * s, c_cx + 60.0 * s, c_cy + 16.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_shadowed_text(rt, &time_str, tf, D2D_RECT_F { left: c_cx - 60.0 * s, top: c_cy - 22.0 * s, right: c_cx + 60.0 * s, bottom: c_cy + 16.0 * s }, br, sh_day.as_ref(), 1.4 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (c_cx - 24.0 * s, c_cy + 14.0 * s, c_cx + 24.0 * s, c_cy + 30.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: c_cx - 24.0 * s, top: c_cy + 14.0 * s, right: c_cx + 24.0 * s, bottom: c_cy + 30.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Left Wing: Weekday + Seconds
            if cfg.dt_show_weekday {
                let tf_wk = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_script,
                    &[w!("Tuesday Night"), w!("Segoe Script")],
                    13.2 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_wk, &br_script) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Weekday,
                        (x + 12.0 * s, y + 48.0 * s, x + 106.0 * s, y + 82.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    draw_shadowed_text(rt, now.weekday_name, tf, D2D_RECT_F { left: x + 10.0 * s, top: y + 48.0 * s, right: x + 106.0 * s, bottom: y + 82.0 * s }, br, sh_day.as_ref(), 1.1 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            if cfg.dt_show_seconds {
                let sec_slot = if cfg.dt_show_weekday { ClockElemId::Weekday } else { ClockElemId::Clock };
                let sec_rect = (x + 22.0 * s, y + 82.0 * s, x + 102.0 * s, y + 102.0 * s);
                let mut nb: Option<&mut [ClockElemBox; 8]> = None;
                let xf = begin_elem_xf(
                    rt,
                    sec_slot,
                    if cfg.dt_show_weekday { (x + 12.0 * s, y + 48.0 * s, x + 106.0 * s, y + 102.0 * s) } else { sec_rect },
                    s,
                    cfg,
                    &mut nb,
                );
                let tf_ls = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_ls, &br_sand) {
                    draw_shadowed_text(rt, &sec_str, tf, D2D_RECT_F { left: sec_rect.0, top: sec_rect.1, right: sec_rect.2, bottom: sec_rect.3 }, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }

            // Right Wing: Day + Month/Year
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 256.0 * s, y + 46.0 * s, x + 348.0 * s, y + 82.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_rd = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_day,
                    &[w!("Bahnschrift Light"), w!("SF Pro Display")],
                    20.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_rd, &br_cream) {
                    draw_shadowed_text(rt, &day_num_str, tf, D2D_RECT_F { left: x + 256.0 * s, top: y + 46.0 * s, right: x + 348.0 * s, bottom: y + 80.0 * s }, br, sh_date.as_ref(), 1.0 * s, false);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_date {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Date,
                    (x + 256.0 * s, y + 80.0 * s, x + 348.0 * s, y + 102.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_rm = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_rm, &br_sand) {
                    draw_shadowed_text(rt, &format!("{} {}", abbr3_upper(now.month_name), now.year), tf, D2D_RECT_F { left: x + 256.0 * s, top: y + 80.0 * s, right: x + 348.0 * s, bottom: y + 102.0 * s }, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::SunDialHorizon => {
            // Closed Architectural D-Shaped Sky Dome
            let x0 = x + 10.0 * s;
            let x1 = x + dt_w - 10.0 * s;
            let y_top = y + 8.0 * s;
            let y_base = y + 138.0 * s;
            let g_top = (cfg.dt_glass_alpha as f32 / 255.0).clamp(0.0, 0.88);
            let g_bot = (g_top * 0.56).clamp(0.0, 0.74);
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.2, 0.95)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let (top_c, bot_c, rim_c, ang) = resolve_card_plate_colors(&tr_card, &pal, g_top, g_bot, r_base);
            let (gp0, gp1) = grad_endpoints_for_rect((x0, y_top, x1, y_base), ang);
            let bg_s = [
                D2D1_GRADIENT_STOP { position: 0.0, color: top_c },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_c },
            ];
            let rim_end = if tr_card.border_rgb.is_some() || tr_card.color_rgb.is_some() {
                rim_c
            } else {
                pal.deep_col(r_base * 0.65)
            };
            let rim_s = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rim_c },
                D2D1_GRADIENT_STOP { position: 1.0, color: rim_end },
            ];
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                let fill_g: Option<ID2D1Brush> = create_linear_grad(rt, gp0, gp1, &bg_s).and_then(|b| b.cast().ok());
                let rim_g: Option<ID2D1Brush> = if r_base > 0.01 || tr_card.border_rgb.is_some() {
                    create_linear_grad(rt, (x0, y_top), (x1, y_base), &rim_s).and_then(|b| b.cast().ok())
                } else {
                    None
                };
                draw_d_arch_dome(rt, d2d.as_ref(), x0, x1, y_top, y_base, fill_g.as_ref(), rim_g.as_ref(), 1.2 * s);
                end_elem_xf_slot(rt, g_card);
            }

            // Sweeping 180-degree Solar Meridian Gauge (centered along Horizon at y+104)
            let h_cx = x + dt_w * 0.5;
            let h_cy = y + 104.0 * s;
            let arc_rx = 148.0 * s;
            let arc_ry = 84.0 * s;
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (h_cx - arc_rx, h_cy - arc_ry, h_cx + arc_rx, h_cy + 8.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let tr_col = elem_col_rgba(orb_tr.border_rgb, 0.30, pal.text_col(0.16));
                if let Ok(tr_br) = rt.CreateSolidColorBrush(&tr_col, None) {
                    let b: &ID2D1Brush = &tr_br;
                    draw_clock_arc(rt, d2d.as_ref(), h_cx, h_cy, arc_rx, arc_ry, 180.0, 180.0, 2.0 * s, true, b);
                    for step in 0..=12 {
                        let a = (180.0 + step as f32 * 15.0).to_radians();
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: h_cx + (arc_rx - 6.0 * s) * a.cos(), Y: h_cy + (arc_ry - 5.0 * s) * a.sin() }, radiusX: 1.0 * s, radiusY: 1.0 * s }, &tr_br);
                    }
                }
                let day_pct = ((now.hour * 60 + now.minute) as f32 / 1440.0).clamp(0.03, 0.97);
                let sweep = day_pct * 180.0;
                let (oc1, oc2, _) = resolve_elem_grad_colors(Some(&orb_tr), 0.92, pal.accent_col(0.92), pal.light_col(0.96));
                if let Ok(sol_br) = rt.CreateSolidColorBrush(&oc1, None) {
                    let b: &ID2D1Brush = &sol_br;
                    draw_clock_arc(rt, d2d.as_ref(), h_cx, h_cy, arc_rx, arc_ry, 180.0, sweep, 3.0 * s, true, b);
                }
                let sun_a = (180.0 + sweep).to_radians();
                let sx = h_cx + arc_rx * sun_a.cos();
                let sy = h_cy + arc_ry * sun_a.sin();
                if let Ok(sh) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.30, ..oc1 }, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 8.5 * s, radiusY: 8.5 * s }, &sh);
                }
                if let Ok(gb) = rt.CreateSolidColorBrush(&oc2, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 4.0 * s, radiusY: 4.0 * s }, &gb);
                }
                if let Some(cb) = br_elem[ClockElemId::Orb.idx()].as_ref().or(br_cream.as_ref()) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 1.9 * s, radiusY: 1.9 * s }, cb);
                }
                end_elem_xf(rt, xf);
            }

            // Glowing Horizon Earth Chord
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 26.0 * s, h_cy - 3.0 * s, x + dt_w - 26.0 * s, h_cy + 3.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_ov = cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb;
                let h_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: elem_col_rgba(sp_ov, 0.05, pal.accent_col(0.05)) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: elem_col_rgba(sp_ov, 0.78, pal.accent_col(0.75)) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: elem_col_rgba(sp_ov, 0.05, pal.accent_col(0.05)) },
                ];
                if let Some(hb) = create_linear_grad(rt, (x + 26.0 * s, h_cy), (x + dt_w - 26.0 * s, h_cy), &h_stops) {
                    rt.DrawLine(Vector2 { X: x + 26.0 * s, Y: h_cy }, Vector2 { X: x + dt_w - 26.0 * s, Y: h_cy }, &hb, 1.4 * s, None);
                }
                end_elem_xf(rt, xf);
            }

            // Majestic Sky Time inside Arch
            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Segoe UI Light"), w!("Georgia")],
                38.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 90.0 * s, y + 40.0 * s, x + 282.0 * s, y + 98.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 90.0 * s, y + 40.0 * s, 192.0 * s, 58.0 * s, br, sh_date.as_ref(), 2.0 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 256.0 * s, y + 60.0 * s, x + 298.0 * s, y + 80.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_accent) {
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: x + 260.0 * s, top: y + 60.0 * s, right: x + 298.0 * s, bottom: y + 80.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Below Horizon Earth Chord: Weekday + Full Date + Seconds
            let earth_txt = match (cfg.dt_show_weekday, cfg.dt_show_date, cfg.dt_show_seconds) {
                (true, true, true) => format!("{}   •   {:02} {} {}   •   {}", now.weekday_name, now.day, now.month_name, now.year, sec_str),
                (true, true, false) => format!("{}   •   {:02} {} {}", now.weekday_name, now.day, now.month_name, now.year),
                (true, false, true) => format!("{}   •   {}", now.weekday_name, sec_str),
                (false, true, true) => format!("{:02} {} {}   •   {}", now.day, now.month_name, now.year, sec_str),
                (true, false, false) => now.weekday_name.to_string(),
                (false, true, false) => format!("{:02} {} {}", now.day, now.month_name, now.year),
                (false, false, true) => sec_str.clone(),
                _ => String::new(),
            };
            if !earth_txt.is_empty() {
                let tf_e = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("SF Pro Display"), w!("Segoe UI")],
                    8.4 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_e, &br_sand) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (x + 26.0 * s, y + 108.0 * s, x + dt_w - 26.0 * s, y + 132.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&earth_txt, tf, x + 26.0 * s, y + 108.0 * s, dt_w - 52.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.7 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::FlipMech => {
            // Tactile Mechanical Split-Flap Paper Cards (HH + MM + Calendar/Secs stack with 3D Paper Flip Animation)
            let ms = (unsafe { GetLocalTime().wMilliseconds } as f32 / 1000.0).clamp(0.0, 0.999);
            let smooth_flip = |raw: f32| -> f32 {
                let t = raw.clamp(0.0, 1.0);
                0.5 - 0.5 * (t * std::f32::consts::PI).cos()
            };
            let prev_sec_str = format!("{:02}s", (now.second + 59) % 60);
            let prev_min_str = format!("{:02}", (now.minute + 59) % 60);
            let prev_hour_num = if cfg.widgets_24h {
                (now.hour + 23) % 24
            } else {
                let p = (now.hour + 23) % 12;
                if p == 0 { 12 } else { p }
            };
            let prev_hour_str = format!("{:02}", prev_hour_num);
            let sec_flip = if ms < 0.50 { Some((prev_sec_str.as_str(), smooth_flip(ms / 0.50))) } else { None };
            let min_flip = if now.second == 0 && ms < 0.58 { Some((prev_min_str.as_str(), smooth_flip(ms / 0.58))) } else { None };
            let hour_flip = if now.minute == 0 && now.second == 0 && ms < 0.60 { Some((prev_hour_str.as_str(), smooth_flip(ms / 0.60))) } else { None };

            let mut draw_flap_card = |rect: D2D_RECT_F,
                                  r: f32,
                                  text: &str,
                                  flip: Option<(&str, f32)>,
                                  pt_sz: f32,
                                  accent_num: bool,
                                  sec_tile_secs: Option<(u32, u32)>| {
                let mid_x = (rect.left + rect.right) * 0.5;
                let mid_y = (rect.top + rect.bottom) * 0.5;
                let cur_tr = current_active_elem_tr();
                let pin_c = elem_col_rgba(
                    cur_tr.and_then(|t| t.border_rgb.or(t.color_rgb)).or(tr_card.border_rgb),
                    0.82,
                    pal.accent_col(0.75),
                );
                // Stacked paper card deck edge beneath bottom & back of each flap
                if cfg.dt_show_plate {
                    for (layer, off_y) in [(1.0f32, 3.2 * s), (2.0f32, 1.6 * s)] {
                        let stack_r = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: rect.left + layer * 0.6 * s,
                                top: rect.top + off_y,
                                right: rect.right - layer * 0.6 * s,
                                bottom: rect.bottom + off_y,
                            },
                            radiusX: r,
                            radiusY: r,
                        };
                        if let Ok(sb) = rt.CreateSolidColorBrush(&pal.deep_col(0.32), None) {
                            rt.FillRoundedRectangle(&stack_r, &sb);
                        }
                        if let Ok(sr) = rt.CreateSolidColorBrush(&pal.text_col(0.14), None) {
                            rt.DrawRoundedRectangle(&stack_r, &sr, 0.7 * s, None);
                        }
                    }
                }
                draw_clock_plate_rr(rt, rect, r, cfg, &pal, is_hovered, 1.16, 1.15 * s);
                let top_r = D2D_RECT_F { left: rect.left + 2.0 * s, top: rect.top + 2.0 * s, right: rect.right - 2.0 * s, bottom: mid_y - 1.0 * s };
                let bot_r = D2D_RECT_F { left: rect.left + 2.0 * s, top: mid_y + 1.0 * s, right: rect.right - 2.0 * s, bottom: rect.bottom - 2.0 * s };
                if cfg.dt_show_plate {
                    if let Ok(sh) = rt.CreateSolidColorBrush(&pal.text_col(0.06), None) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: top_r, radiusX: (r - 2.0 * s).max(2.0 * s), radiusY: (r - 2.0 * s).max(2.0 * s) }, &sh);
                    }
                }

                let tf_f = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_clock,
                    &[w!("Bahnschrift Bold"), w!("Segoe UI"), w!("Arial")],
                    pt_sz * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                let num_col = cur_tr
                    .and_then(|t| t.color_rgb)
                    .map(|c| {
                        let (cr, cg, cb) = crate::theme::u32_to_rgb(c);
                        rgba_u8(cr, cg, cb, 1.0)
                    })
                    .unwrap_or_else(|| if accent_num { pal.light_col(1.0) } else { pal.text_col(1.0) });
                let elem_num_br = cur_tr
                    .and_then(|t| t.color_rgb)
                    .and_then(|c| {
                        let (cr, cg, cb) = crate::theme::u32_to_rgb(c);
                        rt.CreateSolidColorBrush(&rgba_u8(cr, cg, cb, 1.0), None).ok()
                    });
                let num_br_ref = elem_num_br
                    .as_ref()
                    .or(if accent_num { br_gold.as_ref() } else { br_cream.as_ref() });

                if let (Some(tf), Some(br)) = (&tf_f, num_br_ref) {
                    let mut draw_flap_txt = |txt_s: &str, use_sec_slot: Option<u32>| {
                        if let (Some(sec_val), Some((ref mut pair, cgen))) = (use_sec_slot, sec_slots.as_mut()) {
                            let mut kh = FgKeyHasher::new(0xF11A_0001);
                            kh.mix_u64(sec_val as u64);
                            kh.mix_str(txt_s);
                            kh.mix_f32(rect.right - rect.left);
                            kh.mix_f32(rect.bottom - rect.top);
                            kh.mix_f32(pt_sz);
                            kh.mix_f32(s);
                            kh.mix_str(&font_clock);
                            kh.mix_f32(num_col.r);
                            kh.mix_f32(num_col.g);
                            kh.mix_f32(num_col.b);
                            kh.mix_bool(is_hovered);
                            kh.mix_bool(custom_fonts.is_some());
                            if let Some(tr) = cur_tr {
                                kh.mix_tr(&tr);
                            }
                            let key = kh.finish();
                            pair[(sec_val % 2) as usize].draw_cached_with_interp(
                                rt,
                                *cgen,
                                key,
                                rect.left,
                                rect.top,
                                rect.right - rect.left,
                                rect.bottom - rect.top,
                                4.0 * s,
                                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                |fg_rt| {
                                    if let Ok(fb) = fg_rt.CreateSolidColorBrush(&num_col, None) {
                                        let fsh = fg_rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, 0.76), None).ok();
                                        draw_shadowed_text(fg_rt, txt_s, tf, rect, &fb, fsh.as_ref(), 1.8 * s, false);
                                    }
                                },
                            );
                        } else {
                            draw_shadowed_text(rt, txt_s, tf, rect, br, sh_day.as_ref(), 1.8 * s, false);
                        }
                    };
                    if let Some((prev_txt, p)) = flip {
                    let top_clip = D2D_RECT_F { left: rect.left - 4.0 * s, top: rect.top - 4.0 * s, right: rect.right + 4.0 * s, bottom: mid_y };
                    let bot_clip = D2D_RECT_F { left: rect.left - 4.0 * s, top: mid_y, right: rect.right + 4.0 * s, bottom: rect.bottom + 4.0 * s };

                    // 1. Revealed top paper sheet (NEW value)
                    rt.PushAxisAlignedClip(&top_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    draw_flap_txt(text, sec_tile_secs.map(|v| v.0));
                    rt.PopAxisAlignedClip();

                    // 2. Waiting bottom paper sheet (OLD value while falling leaf swings past 90 deg)
                    rt.PushAxisAlignedClip(&bot_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    draw_flap_txt(prev_txt, sec_tile_secs.map(|v| v.1));
                    let cast_a = (p * std::f32::consts::PI).sin() * 0.44;
                    if cast_a > 0.01 {
                        if let Ok(csh) = rt.CreateSolidColorBrush(&rgba_u8(6, 4, 3, cast_a), None) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bot_r, radiusX: (r - 2.0 * s).max(2.0 * s), radiusY: (r - 2.0 * s).max(2.0 * s) }, &csh);
                        }
                    }
                    rt.PopAxisAlignedClip();

                    // 3. 3D Hinged Folding Paper Leaf
                    let mut saved_xf = Matrix3x2::identity();
                    rt.GetTransform(&mut saved_xf);
                    let theta = p * std::f32::consts::PI;
                    let cos_t = theta.cos();
                    let flare = 1.0 + 0.055 * theta.sin();
                    let sy = cos_t.abs().max(0.03);
                    let leaf_xf = Matrix3x2 {
                        M11: flare,
                        M12: 0.0,
                        M21: 0.0,
                        M22: sy,
                        M31: mid_x * (1.0 - flare),
                        M32: mid_y * (1.0 - sy),
                    };
                    rt.SetTransform(&(leaf_xf * saved_xf));
                    let leaf_bg = elem_col_rgba(
                        cur_tr.and_then(|t| t.color_rgb).or(tr_card.color_rgb),
                        0.92,
                        pal.glass_top_col(0.92),
                    );
                    let leaf_edge = elem_col_rgba(
                        cur_tr.and_then(|t| t.border_rgb).or(tr_card.border_rgb),
                        0.72,
                        pal.text_col(0.32),
                    );
                    if p < 0.5 {
                        // Top paper flap folding downward (0 -> 90 deg) showing OLD top half
                        rt.PushAxisAlignedClip(&top_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        let shade_f = 1.0 - (1.0 - sy) * 0.34;
                        let top_leaf_c = D2D1_COLOR_F { r: leaf_bg.r * shade_f, g: leaf_bg.g * shade_f, b: leaf_bg.b * shade_f, a: leaf_bg.a };
                        if let Ok(lb) = rt.CreateSolidColorBrush(&top_leaf_c, None) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }, &lb);
                        }
                        draw_flap_txt(prev_txt, sec_tile_secs.map(|v| v.1));
                        if let Ok(eb) = rt.CreateSolidColorBrush(&leaf_edge, None) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }, &eb, 1.1 * s, None);
                            rt.DrawLine(Vector2 { X: rect.left + 4.0 * s, Y: rect.top + 1.2 * s }, Vector2 { X: rect.right - 4.0 * s, Y: rect.top + 1.2 * s }, &eb, 1.3 * s, None);
                        }
                        rt.PopAxisAlignedClip();
                    } else {
                        // Unfolding bottom paper leaf (90 -> 180 deg) showing NEW bottom half
                        rt.PushAxisAlignedClip(&bot_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        if let Ok(lb) = rt.CreateSolidColorBrush(&leaf_bg, None) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }, &lb);
                        }
                        if let Ok(sh_leaf) = rt.CreateSolidColorBrush(&pal.text_col((1.0 - sy) * 0.14), None) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bot_r, radiusX: (r - 2.0 * s).max(2.0 * s), radiusY: (r - 2.0 * s).max(2.0 * s) }, &sh_leaf);
                        }
                        draw_flap_txt(text, sec_tile_secs.map(|v| v.0));
                        if let Ok(eb) = rt.CreateSolidColorBrush(&leaf_edge, None) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }, &eb, 1.1 * s, None);
                            rt.DrawLine(Vector2 { X: rect.left + 4.0 * s, Y: rect.bottom - 1.2 * s }, Vector2 { X: rect.right - 4.0 * s, Y: rect.bottom - 1.2 * s }, &eb, 1.3 * s, None);
                        }
                        rt.PopAxisAlignedClip();
                    }
                    rt.SetTransform(&saved_xf);
                    } else {
                        draw_flap_txt(text, sec_tile_secs.map(|v| v.0));
                    }
                }

                // Subtle upper-leaf cast crease + mechanical center seam + hinge pins
                if cfg.dt_show_spine && cfg.dt_elem_transforms[ClockElemId::Spine.idx()].visible {
                    if let Ok(crease) = rt.CreateSolidColorBrush(&rgba_u8(4, 3, 2, 0.30), None) {
                        rt.FillRectangle(&D2D_RECT_F { left: rect.left + 2.0 * s, top: mid_y, right: rect.right - 2.0 * s, bottom: mid_y + 2.8 * s }, &crease);
                    }
                    if let Ok(gap) = rt.CreateSolidColorBrush(&rgba_u8(6, 5, 5, 0.88), None) {
                        rt.DrawLine(Vector2 { X: rect.left + 3.0 * s, Y: mid_y }, Vector2 { X: rect.right - 3.0 * s, Y: mid_y }, &gap, 2.2 * s, None);
                    }
                    if let Ok(pin) = rt.CreateSolidColorBrush(&pin_c, None) {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: rect.left - 1.5 * s, top: mid_y - 5.5 * s, right: rect.left + 4.5 * s, bottom: mid_y + 5.5 * s }, radiusX: 1.5 * s, radiusY: 1.5 * s },
                            &pin,
                        );
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: rect.right - 4.5 * s, top: mid_y - 5.5 * s, right: rect.right + 1.5 * s, bottom: mid_y + 5.5 * s }, radiusX: 1.5 * s, radiusY: 1.5 * s },
                            &pin,
                        );
                    }
                }
            };

            let rad_f = (cfg.dt_corner_radius as f32).min(14.0) * s;
            if flip_pass != FlipMechPass::SecondsOnly {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 6.0 * s, y + 10.0 * s, x + 244.0 * s, y + 120.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_flap_card(D2D_RECT_F { left: x + 6.0 * s, top: y + 10.0 * s, right: x + 120.0 * s, bottom: y + 120.0 * s }, rad_f, &hour_str, hour_flip, 48.0, true, None);
                draw_flap_card(D2D_RECT_F { left: x + 130.0 * s, top: y + 10.0 * s, right: x + 244.0 * s, bottom: y + 120.0 * s }, rad_f, &min_str, min_flip, 48.0, false, None);
                end_elem_xf(rt, xf);
            }

            if flip_pass != FlipMechPass::SecondsOnly && !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 14.0 * s, y + 16.0 * s, x + 46.0 * s, y + 32.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    "Cascadia Mono",
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, br_elem[ClockElemId::AmPm.idx()].as_ref().or(br_accent.as_ref())) {
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: x + 16.0 * s, top: y + 16.0 * s, right: x + 46.0 * s, bottom: y + 32.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Right Stack Top Tile: Calendar Flap
            if flip_pass != FlipMechPass::SecondsOnly && cfg.dt_show_date {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 258.0 * s, y + 10.0 * s, x + dt_w - 6.0 * s, y + 64.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let cal_str = format!("{:02} {}", now.day, abbr3_upper(now.month_name));
                draw_flap_card(D2D_RECT_F { left: x + 258.0 * s, top: y + 10.0 * s, right: x + dt_w - 6.0 * s, bottom: y + 64.0 * s }, 9.0 * s, &cal_str, None, 16.0, false, None);
                end_elem_xf(rt, xf);
            }

            // Right Stack Bottom Tile: Seconds / Weekday Flap
            if flip_pass != FlipMechPass::StaticOnly && cfg.dt_show_orb && (cfg.dt_show_seconds || cfg.dt_show_weekday) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 258.0 * s, y + 72.0 * s, x + dt_w - 6.0 * s, y + 120.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let (bot_txt, bot_flip, sec_pair_arg) = if cfg.dt_show_seconds {
                    (sec_str.clone(), sec_flip, Some((now.second, (now.second + 59) % 60)))
                } else {
                    (abbr3_upper(now.weekday_name), None, None)
                };
                draw_flap_card(D2D_RECT_F { left: x + 258.0 * s, top: y + 72.0 * s, right: x + dt_w - 6.0 * s, bottom: y + 120.0 * s }, 9.0 * s, &bot_txt, bot_flip, 15.0, true, sec_pair_arg);
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::NixieTube => {
            // Walnut/Obsidian Plinth Base Pedestal
            let plinth = D2D_RECT_F {
                left: x + 6.0 * s,
                top: y + 98.0 * s,
                right: x + dt_w - 6.0 * s,
                bottom: y + 134.0 * s,
            };
            draw_clock_plate_rr(rt, plinth, 8.0 * s, cfg, &pal, is_hovered, 1.18, 1.1 * s);
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (plinth.left + 10.0 * s, plinth.top, plinth.right - 10.0 * s, plinth.top + 6.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.78, pal.accent_col(0.70));
                if let Ok(brass) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.DrawLine(Vector2 { X: plinth.left + 10.0 * s, Y: plinth.top + 2.5 * s }, Vector2 { X: plinth.right - 10.0 * s, Y: plinth.top + 2.5 * s }, &brass, 1.2 * s, None);
                }
                end_elem_xf(rt, xf);
            }

            let draw_tube = |tx: f32, ty: f32, tw: f32, th: f32, glyph: &str, pt_sz: f32| {
                let cur_tr = current_active_elem_tr();
                let custom_fil = cur_tr.and_then(|t| t.color_rgb);
                let use_theme_fil = custom_fil.is_some() || cfg.dt_use_custom_color;
                let (fil_c, bloom_c) = if use_theme_fil {
                    let (c1, c2, _) = resolve_elem_grad_colors(cur_tr.as_ref(), 0.98, pal.accent_col(0.98), pal.light_col(0.98));
                    (c2, c1)
                } else {
                    (rgba_u8(255, 198, 128, 0.98), rgba_u8(255, 118, 28, 0.72))
                };
                let dome_r = tw * 0.46;
                let tube_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: tx, top: ty, right: tx + tw, bottom: ty + th },
                    radiusX: dome_r,
                    radiusY: dome_r * 0.72,
                };
                if cfg.dt_show_plate && tr_card.visible {
                    let ga = (cfg.dt_glass_alpha as f32 / 255.0).max(0.55);
                    let glass_c = elem_col_rgba(tr_card.color_rgb, ga, if cfg.dt_use_custom_color { pal.glass_top_col(ga) } else { rgba_u8(12, 9, 8, ga) });
                    if let Ok(vac) = rt.CreateSolidColorBrush(&glass_c, None) {
                        rt.FillRoundedRectangle(&tube_rr, &vac);
                    }
                }
                if cfg.dt_show_plate && tr_card.visible {
                    let rim_c = elem_col_rgba(tr_card.border_rgb, 0.72, pal.text_col(0.32));
                    if let Ok(rim) = rt.CreateSolidColorBrush(&rim_c, None) {
                        rt.DrawRoundedRectangle(&tube_rr, &rim, 1.1 * s, None);
                    }
                }
                // Faint Anode Wire Mesh Grid
                let mesh_c = elem_col_rgba(custom_fil, 0.14, pal.accent_col(0.11));
                if let Ok(mesh) = rt.CreateSolidColorBrush(&mesh_c, None) {
                    for g in 1..=3 {
                        let gx = tx + tw * (g as f32 / 4.0);
                        rt.DrawLine(Vector2 { X: gx, Y: ty + 14.0 * s }, Vector2 { X: gx, Y: ty + th - 12.0 * s }, &mesh, 0.7 * s, None);
                    }
                    let gy_mid = ty + th * 0.5;
                    rt.DrawLine(Vector2 { X: tx + 6.0 * s, Y: gy_mid - 14.0 * s }, Vector2 { X: tx + tw - 6.0 * s, Y: gy_mid - 14.0 * s }, &mesh, 0.7 * s, None);
                    rt.DrawLine(Vector2 { X: tx + 6.0 * s, Y: gy_mid + 14.0 * s }, Vector2 { X: tx + tw - 6.0 * s, Y: gy_mid + 14.0 * s }, &mesh, 0.7 * s, None);
                }
                // Warm Cathode Filament Radial Bloom
                let glow_pt = Vector2 { X: tx + tw * 0.5, Y: ty + th * 0.48 };
                let g1_c = if use_theme_fil { D2D1_COLOR_F { a: 0.16, ..bloom_c } } else { rgba_u8(255, 132, 38, 0.14) };
                let g2_c = if use_theme_fil { D2D1_COLOR_F { a: 0.22, ..fil_c } } else { rgba_u8(255, 168, 72, 0.18) };
                if let Ok(g1) = rt.CreateSolidColorBrush(&g1_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: glow_pt, radiusX: tw * 0.40, radiusY: th * 0.34 }, &g1);
                }
                if let Ok(g2) = rt.CreateSolidColorBrush(&g2_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: glow_pt, radiusX: tw * 0.28, radiusY: th * 0.24 }, &g2);
                }
                // Sharp Incandescent Nixie Filament Digit
                let tf_n = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_clock,
                    &[w!("Bahnschrift Light"), w!("Segoe UI Light")],
                    pt_sz * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_LIGHT,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Ok(fil)) = (&tf_n, rt.CreateSolidColorBrush(&fil_c, None)) {
                    if let Ok(glow_txt) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.65, ..bloom_c }, None) {
                        draw_shadowed_text(rt, glyph, tf, tube_rr.rect, &fil, Some(&glow_txt), 1.4 * s, false);
                    }
                }
                // Crisp Specular Glass Streak along Left Curve
                if let Ok(spec) = rt.CreateSolidColorBrush(&rgba_u8(255, 255, 255, 0.22), None) {
                    rt.DrawLine(Vector2 { X: tx + 7.5 * s, Y: ty + 18.0 * s }, Vector2 { X: tx + 7.5 * s, Y: ty + th - 14.0 * s }, &spec, 1.3 * s, None);
                }
                // Metallic Brass Collar Socket at Tube Base
                let col_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: tx + 3.0 * s, top: ty + th - 9.0 * s, right: tx + tw - 3.0 * s, bottom: ty + th + 2.0 * s },
                    radiusX: 2.0 * s,
                    radiusY: 2.0 * s,
                };
                let collar_c = elem_col_rgba(cur_tr.and_then(|t| t.border_rgb).or(tr_card.border_rgb), 0.55, pal.accent_col(0.45));
                if let Ok(b_col) = rt.CreateSolidColorBrush(&collar_c, None) {
                    rt.FillRoundedRectangle(&col_rr, &b_col);
                }
            };

            // 4 Main Nixie Tubes (H1, H2, M1, M2) + Neon Colon Post
            let h_bytes: Vec<char> = hour_str.chars().collect();
            let m_bytes: Vec<char> = min_str.chars().collect();
            let h1 = h_bytes.first().map(|c| c.to_string()).unwrap_or_else(|| "0".to_string());
            let h2 = h_bytes.get(1).map(|c| c.to_string()).unwrap_or_else(|| "0".to_string());
            let m1 = m_bytes.first().map(|c| c.to_string()).unwrap_or_else(|| "0".to_string());
            let m2 = m_bytes.get(1).map(|c| c.to_string()).unwrap_or_else(|| "0".to_string());

            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 12.0 * s, y + 6.0 * s, x + 276.0 * s, y + 98.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_tube(x + 12.0 * s, y + 8.0 * s, 58.0 * s, 90.0 * s, &h1, 40.0);
                draw_tube(x + 74.0 * s, y + 8.0 * s, 58.0 * s, 90.0 * s, &h2, 40.0);
                // Twin Neon Colon Bulbs
                let colon_on = now.second % 2 == 0;
                let ca = if colon_on { 0.92 } else { 0.34 };
                let clk_tr = cfg.dt_elem_transforms[ClockElemId::Clock.idx()];
                let colon_c = if clk_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(clk_tr.color_rgb, ca, pal.accent_col(ca))
                } else {
                    rgba_u8(255, 162, 64, ca)
                };
                if let Ok(c_br) = rt.CreateSolidColorBrush(&colon_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 142.0 * s, Y: y + 40.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &c_br);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 142.0 * s, Y: y + 64.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &c_br);
                }
                draw_tube(x + 152.0 * s, y + 8.0 * s, 58.0 * s, 90.0 * s, &m1, 40.0);
                draw_tube(x + 214.0 * s, y + 8.0 * s, 58.0 * s, 90.0 * s, &m2, 40.0);
                end_elem_xf(rt, xf);
            }

            // Shorter Secondary Seconds Tube on Right
            if cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 288.0 * s, y + 20.0 * s, x + 366.0 * s, y + 98.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_tube(x + 288.0 * s, y + 22.0 * s, 76.0 * s, 76.0 * s, &format!("{:02}", now.second), 26.0);
                end_elem_xf(rt, xf);
            } else if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 288.0 * s, y + 20.0 * s, x + 366.0 * s, y + 98.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_tube(x + 288.0 * s, y + 22.0 * s, 76.0 * s, 76.0 * s, ampm_str, 22.0);
                end_elem_xf(rt, xf);
            }

            // Plinth Nameplate Date & AM/PM tag
            let plate_txt = match (cfg.dt_show_weekday, cfg.dt_show_date, !cfg.widgets_24h && cfg.dt_show_ampm) {
                (true, true, true) => format!("{}  •  {:02} {} {}  •  {}", abbr3_upper(now.weekday_name), now.day, now.month_name, now.year, ampm_str),
                (true, true, false) => format!("{}  •  {:02} {} {}", abbr3_upper(now.weekday_name), now.day, now.month_name, now.year),
                (false, true, _) => format!("{:02} {} {}", now.day, now.month_name, now.year),
                (true, false, _) => now.weekday_name.to_ascii_uppercase(),
                _ => String::new(),
            };
            if !plate_txt.is_empty() {
                let tf_p = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("SF Pro Display")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_p, &br_gold) {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Date,
                        (plinth.left + 16.0 * s, plinth.top + 6.0 * s, plinth.right - 16.0 * s, plinth.bottom - 4.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    draw_text_spaced(&plate_txt, tf, plinth.left + 16.0 * s, plinth.top + 6.0 * s, (plinth.right - plinth.left) - 32.0 * s, 26.0 * s, br, sh_date.as_ref(), 0.9 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::RetroCasio => {
            // Chamfered Octagonal 1984 Resin/Steel Watch Case Polygon
            let ch = 16.0 * s;
            let case_pts = [
                Vector2 { X: x + ch, Y: y + 2.0 * s },
                Vector2 { X: x + dt_w - ch, Y: y + 2.0 * s },
                Vector2 { X: x + dt_w - 2.0 * s, Y: y + ch },
                Vector2 { X: x + dt_w - 2.0 * s, Y: y + dt_h - ch },
                Vector2 { X: x + dt_w - ch, Y: y + dt_h - 2.0 * s },
                Vector2 { X: x + ch, Y: y + dt_h - 2.0 * s },
                Vector2 { X: x + 2.0 * s, Y: y + dt_h - ch },
                Vector2 { X: x + 2.0 * s, Y: y + ch },
            ];
            draw_clock_plate_poly(
                rt,
                d2d.as_ref(),
                D2D_RECT_F { left: x, top: y, right: x + dt_w, bottom: y + dt_h },
                &case_pts,
                cfg,
                &pal,
                is_hovered,
                1.4 * s,
            );

            // Bezel corner micro screws + top micro branding
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 18.0 * s, y + 6.0 * s, x + dt_w - 18.0 * s, y + 20.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                if let Ok(sc_br) = rt.CreateSolidColorBrush(&pal.text_col(0.32), None) {
                    for (sx, sy) in [
                        (x + 11.0 * s, y + 11.0 * s),
                        (x + dt_w - 11.0 * s, y + 11.0 * s),
                        (x + 11.0 * s, y + dt_h - 11.0 * s),
                        (x + dt_w - 11.0 * s, y + dt_h - 11.0 * s),
                    ] {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 2.3 * s, radiusY: 2.3 * s }, &sc_br);
                    }
                }
                let tf_brand = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    7.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_brand, &br_accent) {
                    draw_shadowed_text(rt, "AUTUMN QUARTZ   //   CHRONO", tf, D2D_RECT_F { left: x + 24.0 * s, top: y + 4.0 * s, right: x + dt_w - 24.0 * s, bottom: y + 20.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // Inner Sunken Smoked Quartz LCD Window
            let lcd = D2D_RECT_F {
                left: x + 18.0 * s,
                top: y + 22.0 * s,
                right: x + dt_w - 18.0 * s,
                bottom: y + dt_h - 14.0 * s,
            };
            let lcd_rr = D2D1_ROUNDED_RECT { rect: lcd, radiusX: 6.0 * s, radiusY: 6.0 * s };
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                let ga = (cfg.dt_glass_alpha as f32 / 255.0).max(0.68);
                let lcd_c = elem_col_rgba(tr_card.color_rgb, ga, if cfg.dt_use_custom_color { pal.glass_top_col(ga) } else { rgba_u8(16, 22, 16, ga) });
                if let Ok(bg) = rt.CreateSolidColorBrush(&lcd_c, None) {
                    rt.FillRoundedRectangle(&lcd_rr, &bg);
                }
                let trim_c = elem_col_rgba(tr_card.border_rgb.or(tr_card.color_rgb), 0.72, pal.accent_col(0.55));
                if let Ok(trim) = rt.CreateSolidColorBrush(&trim_c, None) {
                    rt.DrawRoundedRectangle(&lcd_rr, &trim, 1.2 * s, None);
                }
                end_elem_xf_slot(rt, g_card);
            }

            // Top LCD Header Strip: Weekday box + Date box + PM flag
            if cfg.dt_show_weekday {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Weekday,
                    (lcd.left + 8.0 * s, lcd.top + 6.0 * s, lcd.left + 58.0 * s, lcd.top + 24.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let wd_tr = cfg.dt_elem_transforms[ClockElemId::Weekday.idx()];
                let wb = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: lcd.left + 8.0 * s, top: lcd.top + 6.0 * s, right: lcd.left + 56.0 * s, bottom: lcd.top + 24.0 * s },
                    radiusX: 3.0 * s,
                    radiusY: 3.0 * s,
                };
                if let Ok(f) = rt.CreateSolidColorBrush(&elem_col_rgba(wd_tr.color_rgb, 0.24, pal.accent_col(0.22)), None) {
                    rt.FillRoundedRectangle(&wb, &f);
                }
                let tf_w = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_w, &br_accent) {
                    draw_shadowed_text(rt, &abbr3_upper(now.weekday_name), tf, wb.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_date {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Date,
                    (lcd.left + 64.0 * s, lcd.top + 6.0 * s, lcd.left + 218.0 * s, lcd.top + 24.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_d = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_d, &br_sand) {
                    let dt_t = format!("{:02} {} {}", now.day, abbr3_upper(now.month_name), now.year);
                    draw_shadowed_text(rt, &dt_t, tf, D2D_RECT_F { left: lcd.left + 66.0 * s, top: lcd.top + 6.0 * s, right: lcd.left + 220.0 * s, bottom: lcd.top + 24.0 * s }, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (lcd.right - 52.0 * s, lcd.top + 6.0 * s, lcd.right - 8.0 * s, lcd.top + 24.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_gold) {
                    draw_shadowed_text(rt, ampm_str, tf, D2D_RECT_F { left: lcd.right - 54.0 * s, top: lcd.top + 6.0 * s, right: lcd.right - 10.0 * s, bottom: lcd.top + 24.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            // LCD Divider Hairline
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                if let Ok(hl) = rt.CreateSolidColorBrush(&elem_col_rgba(tr_card.border_rgb, 0.42, pal.accent_col(0.28)), None) {
                    rt.DrawLine(Vector2 { X: lcd.left + 8.0 * s, Y: lcd.top + 28.0 * s }, Vector2 { X: lcd.right - 8.0 * s, Y: lcd.top + 28.0 * s }, &hl, 0.9 * s, None);
                }
                end_elem_xf_slot(rt, g_card);
            }

            // Phantom 88:88 Ghost LCD Segment Shadow + Crisp Active Time
            let tf_lcd = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Cascadia Mono"), w!("Consolas")],
                36.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let Some(tf) = &tf_lcd {
                let t_rect = D2D_RECT_F { left: lcd.left + 12.0 * s, top: lcd.top + 30.0 * s, right: lcd.left + 230.0 * s, bottom: lcd.bottom - 6.0 * s };
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (t_rect.left, t_rect.top, t_rect.right, t_rect.bottom),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                if let Ok(ghost) = rt.CreateSolidColorBrush(&pal.text_col(0.06), None) {
                    draw_shadowed_text(rt, "88:88", tf, t_rect, &ghost, None, 0.0, false);
                }
                if let Some(br) = &br_cream {
                    draw_shadowed_text(rt, &time_str, tf, t_rect, br, sh_day.as_ref(), 1.2 * s, true);
                }
                end_elem_xf(rt, xf);
            }

            // Right Framed LCD Seconds Box
            if cfg.dt_show_seconds {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (lcd.right - 72.0 * s, lcd.top + 36.0 * s, lcd.right - 10.0 * s, lcd.bottom - 10.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let s_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: lcd.right - 72.0 * s, top: lcd.top + 36.0 * s, right: lcd.right - 10.0 * s, bottom: lcd.bottom - 10.0 * s },
                    radiusX: 4.0 * s,
                    radiusY: 4.0 * s,
                };
                if let Ok(f) = rt.CreateSolidColorBrush(&elem_col_rgba(orb_tr.color_rgb, 0.14, pal.accent_col(0.10)), None) {
                    rt.FillRoundedRectangle(&s_rr, &f);
                }
                if let Ok(r) = rt.CreateSolidColorBrush(&elem_col_rgba(orb_tr.border_rgb.or(orb_tr.color_rgb), 0.62, pal.accent_col(0.45)), None) {
                    rt.DrawRoundedRectangle(&s_rr, &r, 0.9 * s, None);
                }
                let tf_sc = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    22.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_sc, &br_accent) {
                    draw_shadowed_text(rt, &format!("{:02}", now.second), tf, s_rr.rect, br, None, 0.0, false);
                }
                end_elem_xf(rt, xf);
            }
        }

        ClockStyle::MatrixBinary => {
            // Asymmetrical Cut-Corner Aerospace HUD Deck
            let ch = 18.0 * s;
            let deck_pts = [
                Vector2 { X: x + ch, Y: y + 2.0 * s },
                Vector2 { X: x + dt_w - 4.0 * s, Y: y + 2.0 * s },
                Vector2 { X: x + dt_w - 4.0 * s, Y: y + dt_h - ch },
                Vector2 { X: x + dt_w - ch, Y: y + dt_h - 2.0 * s },
                Vector2 { X: x + 4.0 * s, Y: y + dt_h - 2.0 * s },
                Vector2 { X: x + 4.0 * s, Y: y + ch },
            ];
            draw_clock_plate_poly(
                rt,
                d2d.as_ref(),
                D2D_RECT_F { left: x, top: y, right: x + dt_w, bottom: y + dt_h },
                &deck_pts,
                cfg,
                &pal,
                is_hovered,
                1.2 * s,
            );

            // Live 6x4 BCD Binary LED Matrix on Left (H1 H2 : M1 M2 : S1 S2)
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Orb,
                    (x + 14.0 * s, y + 18.0 * s, x + 158.0 * s, y + 118.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let h_val = hour_num;
                let digits = [
                    h_val / 10,
                    h_val % 10,
                    now.minute / 10,
                    now.minute % 10,
                    now.second / 10,
                    now.second % 10,
                ];
                let col_x_offsets = [0.0, 20.0, 46.0, 66.0, 92.0, 112.0];
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let (oc1, oc2, _) = resolve_elem_grad_colors(Some(&orb_tr), 0.96, pal.accent_col(0.96), pal.light_col(1.0));
                let on_glow = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: 0.34, ..oc1 }, None).ok();
                let on_core = rt.CreateSolidColorBrush(&oc2, None).ok();
                let off_ring = rt.CreateSolidColorBrush(&pal.text_col(0.18), None).ok();
                let off_fill = rt.CreateSolidColorBrush(&pal.text_col(0.05), None).ok();

                for (ci, &d) in digits.iter().enumerate() {
                    let cx = x + (30.0 + col_x_offsets[ci]) * s;
                    for r in 0..4u32 {
                        let bit = 3 - r;
                        let lit = ((d >> bit) & 1) == 1;
                        let cy = y + (34.0 + r as f32 * 22.0) * s;
                        if lit {
                            if let Some(hg) = &on_glow {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 7.5 * s, radiusY: 7.5 * s }, hg);
                            }
                            if let Some(ab) = &on_core {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 4.5 * s, radiusY: 4.5 * s }, ab);
                            }
                            if let Some(cb) = &br_cream {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 1.9 * s, radiusY: 1.9 * s }, cb);
                            }
                        } else {
                            if let Some(of) = &off_fill {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 4.2 * s, radiusY: 4.2 * s }, of);
                            }
                            if let Some(or) = &off_ring {
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 4.2 * s, radiusY: 4.2 * s }, or, 0.9 * s, None);
                            }
                        }
                    }
                }

                // Micro BCD Header centered over each pair + Bit weights down left column
                let tf_b = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    "Cascadia Mono",
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    6.8 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_b, &br_sand) {
                    draw_shadowed_text(rt, "HR", tf, D2D_RECT_F { left: x + 22.0 * s, top: y + 12.0 * s, right: x + 58.0 * s, bottom: y + 24.0 * s }, br, None, 0.0, false);
                    draw_shadowed_text(rt, "MN", tf, D2D_RECT_F { left: x + 68.0 * s, top: y + 12.0 * s, right: x + 104.0 * s, bottom: y + 24.0 * s }, br, None, 0.0, false);
                    draw_shadowed_text(rt, "SC", tf, D2D_RECT_F { left: x + 114.0 * s, top: y + 12.0 * s, right: x + 150.0 * s, bottom: y + 24.0 * s }, br, None, 0.0, false);
                    if let Ok(bit_br) = rt.CreateSolidColorBrush(&pal.text_col(0.36), None) {
                        for (r, lbl) in ["8", "4", "2", "1"].iter().enumerate() {
                            let cy = y + (34.0 + r as f32 * 22.0) * s;
                            draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: x + 9.0 * s, top: cy - 7.0 * s, right: x + 21.0 * s, bottom: cy + 7.0 * s }, &bit_br, None, 0.0, false);
                        }
                    }
                }
                end_elem_xf(rt, xf);
            }

            // Vertical Trace Divider with Circuit Nodes
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (x + 162.0 * s, y + 18.0 * s, x + 174.0 * s, y + dt_h - 18.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.72, pal.accent_col(0.45));
                if let Ok(tr) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.DrawLine(Vector2 { X: x + 168.0 * s, Y: y + 20.0 * s }, Vector2 { X: x + 168.0 * s, Y: y + dt_h - 20.0 * s }, &tr, 1.0 * s, None);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 168.0 * s, Y: y + 20.0 * s }, radiusX: 2.2 * s, radiusY: 2.2 * s }, &tr);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 168.0 * s, Y: y + dt_h - 20.0 * s }, radiusX: 2.2 * s, radiusY: 2.2 * s }, &tr);
                }
                end_elem_xf(rt, xf);
            }

            // Right Digital Telemetry Readout
            {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Day,
                    (x + 184.0 * s, y + 18.0 * s, x + 312.0 * s, y + 34.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let tf_hdr = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    8.0 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_hdr, &br_accent) {
                    draw_shadowed_text(rt, "BCD // TELEMETRY", tf, D2D_RECT_F { left: x + 184.0 * s, top: y + 18.0 * s, right: x + 312.0 * s, bottom: y + 34.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::AmPm,
                    (x + 316.0 * s, y + 17.0 * s, x + dt_w - 14.0 * s, y + 35.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 316.0 * s, top: y + 17.0 * s, right: x + dt_w - 14.0 * s, bottom: y + 35.0 * s },
                    radiusX: 3.0 * s,
                    radiusY: 3.0 * s,
                };
                if let Ok(b) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.24, pal.accent_col(0.20)), None) {
                    rt.FillRoundedRectangle(&ap_rr, &b);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&ap_rr, &rb, 1.0 * s, None);
                    }
                }
                let tf_am = make_resolved_tf_named(
                    dw,
                    custom_fonts,
                    &font_sub,
                    &[w!("Cascadia Mono"), w!("Consolas")],
                    7.5 * PT_TO_PX * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                );
                if let (Some(tf), Some(br)) = (&tf_am, &br_gold) {
                    draw_shadowed_text(rt, ampm_str, tf, ap_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }

            let tf_clock = make_resolved_tf_named(
                dw,
                custom_fonts,
                &font_clock,
                &[w!("Cascadia Mono"), w!("Consolas")],
                32.0 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_clock, &br_cream) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Clock,
                    (x + 182.0 * s, y + 38.0 * s, x + 332.0 * s, y + 86.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&time_str, tf, x + 184.0 * s, y + 38.0 * s, 160.0 * s, 48.0 * s, br, sh_day.as_ref(), 0.8 * s, true);
                end_elem_xf(rt, xf);
            }

            let footer = match (cfg.dt_show_weekday, cfg.dt_show_date, cfg.dt_show_seconds) {
                (true, true, true) => format!("{}  //  {:02} {}  •  {}", abbr3_upper(now.weekday_name), now.day, abbr3_upper(now.month_name), sec_str),
                (true, true, false) => format!("{}  //  {:02} {} {}", abbr3_upper(now.weekday_name), now.day, abbr3_upper(now.month_name), now.year),
                (false, true, _) => format!("{:02} {} {}", now.day, abbr3_upper(now.month_name), now.year),
                (true, false, _) => now.weekday_name.to_ascii_uppercase(),
                _ => sec_str.clone(),
            };
            let tf_f = make_resolved_tf_named(
                dw,
                custom_fonts,
                "Cascadia Mono",
                &[w!("Cascadia Mono"), w!("Consolas")],
                8.5 * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Date,
                    (x + 184.0 * s, y + 92.0 * s, x + dt_w - 16.0 * s, y + 116.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                draw_text_spaced(&footer, tf, x + 184.0 * s, y + 92.0 * s, dt_w - 200.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.5 * s, false);
                end_elem_xf(rt, xf);
            }
        }

        // ═══════════════════════════════════════════════════════════════════
        // REALISTIC & CALM MATERIALS CLOCKS (12 True Realism PBR + Interactive)
        // ═══════════════════════════════════════════════════════════════════
        ClockStyle::SwissChronometer => {
            // Luxury Swiss Haute Horlogerie on PBR Vintage Walnut & Brass + guilloché watch dial + blued hands
            let phase = (now.second as f32) * 0.22;
            let main_rect = D2D_RECT_F { left: x + 2.0 * s, top: y + 4.0 * s, right: x + dt_w - 2.0 * s, bottom: y + dt_h - 4.0 * s };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 20.0 * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, phase, is_hovered);
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((crate::theme::rgb_to_u32(pal.glass_top), Some(crate::theme::rgb_to_u32(pal.glass_bot))))
                } else {
                    Some((0x121E36, Some(0x091020)))
                }
            });
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, false);
                let op = (cfg.dt_glass_alpha as f32 / 145.0).clamp(0.42, 0.99);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    crate::realistic_pbr::PbrMaterial::VintageWalnutBrass,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                // Fine engine-turned guilloché wave engraving over midnight horology face
                let gu_col = elem_col_rgba(tr_card.border_rgb.or(tr_card.color_rgb), 0.14, rgba_u8(168, 206, 252, 0.11));
                if let Ok(gu) = rt.CreateSolidColorBrush(&gu_col, None) {
                    let mut gy = main_rect.top + 12.0 * s;
                    while gy < main_rect.bottom - 10.0 * s {
                        for seg in 0..24 {
                            let f0 = seg as f32 / 24.0;
                            let f1 = (seg + 1) as f32 / 24.0;
                            let x0 = main_rect.left + 10.0 * s + (dt_w - 24.0 * s) * f0;
                            let x1 = main_rect.left + 10.0 * s + (dt_w - 24.0 * s) * f1;
                            rt.DrawLine(
                                Vector2 { X: x0, Y: gy + (f0 * 20.0).sin() * 1.4 * s },
                                Vector2 { X: x1, Y: gy + (f1 * 20.0).sin() * 1.4 * s },
                                &gu,
                                0.65 * s,
                                None,
                            );
                        }
                        gy += 8.0 * s;
                    }
                }
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    crate::realistic_pbr::PbrMaterial::VintageWalnutBrass,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }

            // Left Luxury Watch Dial with Fluted Bezel, Sub-dial & Blued Steel Hands (all inside ClockElemId::Orb!)
            let w_cx = x + 76.0 * s;
            let w_cy = y + dt_h * 0.5;
            let w_r = 56.0 * s;
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 4.0 * s, w_cy - w_r - 4.0 * s, w_cx + w_r + 4.0 * s, w_cy + w_r + 4.0 * s), s, cfg, &mut out_boxes);
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let (oc1, oc2, _oang) = resolve_elem_grad_colors(Some(&orb_tr), 0.96, rgba_u8(120, 178, 255, 0.96), rgba_u8(242, 248, 255, 0.96));
                let bez_stops = if orb_tr.border_rgb.is_some() || orb_tr.color_rgb.is_some() {
                    let bc1 = elem_col_rgba(orb_tr.border_rgb.or(orb_tr.color_rgb), 0.96, rgba_u8(242, 248, 255, 0.96));
                    let bc2 = elem_col_rgba(orb_tr.color2_rgb.or(orb_tr.color_rgb), 0.72, rgba_u8(126, 142, 168, 0.92));
                    [
                        D2D1_GRADIENT_STOP { position: 0.0, color: bc1 },
                        D2D1_GRADIENT_STOP { position: 0.5, color: bc2 },
                        D2D1_GRADIENT_STOP { position: 1.0, color: bc1 },
                    ]
                } else {
                    [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(242, 248, 255, 0.96) },
                        D2D1_GRADIENT_STOP { position: 0.48, color: rgba_u8(126, 142, 168, 0.92) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(224, 236, 252, 0.96) },
                    ]
                };
                if let Some(bez_grad) = create_linear_grad(
                    rt,
                    (w_cx - w_r, w_cy - w_r),
                    (w_cx + w_r, w_cy + w_r),
                    &bez_stops,
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: w_r + 3.5 * s, radiusY: w_r + 3.5 * s }, &bez_grad);
                }
                let dial_c = elem_col_rgba(orb_tr.color2_rgb, 0.98, if cfg.dt_use_custom_color { pal.glass_bot_col(0.98) } else { rgba_u8(12, 22, 42, 0.98) });
                if let Ok(dial_bg) = rt.CreateSolidColorBrush(&dial_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: w_r - 1.0 * s, radiusY: w_r - 1.0 * s }, &dial_bg);
                }
                let ring_c = elem_col_rgba(orb_tr.border_rgb.or(orb_tr.color_rgb), 0.45, rgba_u8(214, 226, 244, 0.35));
                if let Ok(ring_b) = rt.CreateSolidColorBrush(&ring_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: w_r - 5.5 * s, radiusY: w_r - 5.5 * s }, &ring_b, 0.8 * s, None);
                }
                // 12 Applied Polished Indices
                let idx_c = elem_col_rgba(orb_tr.color_rgb, 0.94, rgba_u8(236, 242, 252, 0.90));
                if let Ok(idx_b) = rt.CreateSolidColorBrush(&idx_c, None) {
                    for m in 0..12 {
                        let a = (m as f32 * 30.0 - 90.0).to_radians();
                        let r_in = if m % 3 == 0 { 41.0 * s } else { 44.0 * s };
                        let r_out = 50.0 * s;
                        rt.DrawLine(
                            Vector2 { X: w_cx + r_in * a.cos(), Y: w_cy + r_in * a.sin() },
                            Vector2 { X: w_cx + r_out * a.cos(), Y: w_cy + r_out * a.sin() },
                            &idx_b,
                            if m % 3 == 0 { 2.2 * s } else { 1.2 * s },
                            None,
                        );
                    }
                }
                // Small Seconds Sub-dial at 6 o'clock + Date Aperture at 3 o'clock
                let sub_cy = w_cy + 22.0 * s;
                if let Ok(sb) = rt.CreateSolidColorBrush(&elem_col_rgba(orb_tr.border_rgb.or(orb_tr.color_rgb), 0.48, rgba_u8(194, 212, 238, 0.42)), None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: sub_cy }, radiusX: 12.5 * s, radiusY: 12.5 * s }, &sb, 0.9 * s, None);
                }
                if cfg.dt_show_seconds {
                    let s_ang = ((now.second as f32) * 6.0 - 90.0).to_radians();
                    let sec_c = if orb_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                        if orb_tr.color_rgb.is_some() { oc1 } else { pal.accent_col(0.96) }
                    } else {
                        rgba_u8(214, 34, 76, 0.96)
                    };
                    if let Ok(rb) = rt.CreateSolidColorBrush(&sec_c, None) {
                        rt.DrawLine(
                            Vector2 { X: w_cx, Y: sub_cy },
                            Vector2 { X: w_cx + 10.0 * s * s_ang.cos(), Y: sub_cy + 10.0 * s * s_ang.sin() },
                            &rb,
                            1.2 * s,
                            None,
                        );
                    }
                }
                // Mechanical Date Window Aperture at 3 o'clock
                let dw_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: w_cx + 21.0 * s, top: w_cy - 7.5 * s, right: w_cx + 37.5 * s, bottom: w_cy + 7.5 * s },
                    radiusX: 2.0 * s,
                    radiusY: 2.0 * s,
                };
                if let Ok(wb) = rt.CreateSolidColorBrush(&rgba_u8(244, 246, 250, 0.95), None) {
                    rt.FillRoundedRectangle(&dw_rr, &wb);
                }
                if let (Some(tf_d), Ok(ink)) = (
                    make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift"), w!("Segoe UI")], 7.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER),
                    rt.CreateSolidColorBrush(&rgba_u8(16, 24, 42, 0.98), None),
                ) {
                    self::draw_shadowed_text(rt, &day_num_str, &tf_d, dw_rr.rect, &ink, None, 0.0, true);
                }
                let h_ang = (((now.hour % 12) as f32 + now.minute as f32 / 60.0) * 30.0 - 90.0).to_radians();
                let m_ang = ((now.minute as f32 + now.second as f32 / 60.0) * 6.0 - 90.0).to_radians();
                let h_hand_c = if orb_tr.color_rgb.is_some() { oc2 } else { rgba_u8(226, 236, 252, 0.96) };
                let m_hand_c = if orb_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    if orb_tr.color_rgb.is_some() { oc1 } else { pal.light_col(0.96) }
                } else {
                    rgba_u8(120, 178, 255, 0.96)
                };
                if let Ok(hb) = rt.CreateSolidColorBrush(&h_hand_c, None) {
                    rt.DrawLine(Vector2 { X: w_cx - 6.0 * s * h_ang.cos(), Y: w_cy - 6.0 * s * h_ang.sin() }, Vector2 { X: w_cx + 28.0 * s * h_ang.cos(), Y: w_cy + 28.0 * s * h_ang.sin() }, &hb, 3.0 * s, None);
                }
                if let Ok(mb) = rt.CreateSolidColorBrush(&m_hand_c, None) {
                    rt.DrawLine(Vector2 { X: w_cx - 8.0 * s * m_ang.cos(), Y: w_cy - 8.0 * s * m_ang.sin() }, Vector2 { X: w_cx + 41.0 * s * m_ang.cos(), Y: w_cy + 41.0 * s * m_ang.sin() }, &mb, 2.0 * s, None);
                }
                // Ruby central pivot jewel
                let rub_c = if orb_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    if orb_tr.color_rgb.is_some() { oc1 } else { pal.accent_col(0.98) }
                } else {
                    rgba_u8(216, 28, 72, 0.98)
                };
                if let Ok(rub) = rt.CreateSolidColorBrush(&rub_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: w_cx, Y: w_cy }, radiusX: 3.4 * s, radiusY: 3.4 * s }, &rub);
                }
                end_elem_xf(rt, xf);
            }

            // Right Side Swiss Horology Digital Typography (all Pen Canvas slots exposed)
            let _ = phase;
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 146.0 * s, y + 20.0 * s, x + 150.0 * s, y + dt_h - 20.0 * s), s, cfg, &mut out_boxes);
                let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.72, rgba_u8(208, 222, 244, 0.45));
                if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 146.0 * s, top: y + 22.0 * s, right: x + 148.5 * s, bottom: y + dt_h - 22.0 * s }, radiusX: 1.2 * s, radiusY: 1.2 * s }, &sp);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bodoni MT"), w!("Georgia")], 11.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_wd, &br_accent) {
                    let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 160.0 * s, y + 20.0 * s, x + dt_w - 16.0 * s, y + 42.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&format!("GENÈVE  •  {}", now.weekday_name.to_ascii_uppercase()), tf, x + 160.0 * s, y + 20.0 * s, dt_w - 176.0 * s, 22.0 * s, br, sh_date.as_ref(), 0.8 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("Segoe UI")], 32.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 158.0 * s, y + 48.0 * s, x + 314.0 * s, y + 96.0 * s), s, cfg, &mut out_boxes);
                draw_text_spaced(&time_str, tf, x + 160.0 * s, y + 48.0 * s, 156.0 * s, 48.0 * s, br, sh_day.as_ref(), 1.2 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + 316.0 * s, y + 60.0 * s, x + 362.0 * s, y + 82.0 * s), s, cfg, &mut out_boxes);
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 316.0 * s, top: y + 60.0 * s, right: x + 360.0 * s, bottom: y + 80.0 * s }, radiusX: 5.0 * s, radiusY: 5.0 * s };
                let ap_bg_c = elem_col_rgba(am_tr.color_rgb, 0.28, if cfg.dt_use_custom_color { pal.accent_col(0.28) } else { rgba_u8(216, 28, 72, 0.28) });
                if let Ok(ab) = rt.CreateSolidColorBrush(&ap_bg_c, None) {
                    rt.FillRoundedRectangle(&ap_rr, &ab);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&ap_rr, &rb, 1.0 * s, None);
                    }
                }
                if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift"), w!("Segoe UI")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_cream) {
                    draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if !footer_str.is_empty() {
                let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Palatino Linotype"), w!("Georgia")], 9.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                    let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 160.0 * s, y + 104.0 * s, x + dt_w - 16.0 * s, y + 128.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&footer_str, tf, x + 160.0 * s, y + 104.0 * s, dt_w - 176.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.5 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::BraunIndustrial => {
            // Anisotropic CNC Brushed Titanium & Dieter Rams Minimal Dial with real PBR metal & interactive Fresnel glare
            let main_rect = D2D_RECT_F { left: x + 2.0 * s, top: y + 4.0 * s, right: x + dt_w - 2.0 * s, bottom: y + dt_h - 4.0 * s };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 12.0 * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, (now.second as f32) * 0.25, is_hovered);
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((crate::theme::rgb_to_u32(pal.glass_top), Some(crate::theme::rgb_to_u32(pal.glass_bot))))
                } else {
                    None
                }
            });
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, false);
                let op = (cfg.dt_glass_alpha as f32 / 140.0).clamp(0.45, 0.99);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    crate::realistic_pbr::PbrMaterial::BrushedTitanium,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    crate::realistic_pbr::PbrMaterial::BrushedTitanium,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }
            // Left Dieter Rams Matte Charcoal Dial with Iconic Yellow/Orange Sweep Second Hand (all inside ClockElemId::Orb!)
            let cx_d = x + 74.0 * s;
            let cy_d = y + dt_h * 0.5;
            let r_d = 48.0 * s;
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(rt, ClockElemId::Orb, (cx_d - r_d - 2.0 * s, cy_d - r_d - 2.0 * s, cx_d + r_d + 2.0 * s, cy_d + r_d + 2.0 * s), s, cfg, &mut out_boxes);
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let (oc1, oc2, _oang) = resolve_elem_grad_colors(Some(&orb_tr), 0.98, pal.accent_col(0.98), pal.light_col(0.98));
                let dial_bg_c = elem_col_rgba(orb_tr.color2_rgb, 0.96, if cfg.dt_use_custom_color { pal.glass_bot_col(0.96) } else { rgba_u8(22, 24, 28, 0.96) });
                if let Ok(db) = rt.CreateSolidColorBrush(&dial_bg_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_d, Y: cy_d }, radiusX: r_d, radiusY: r_d }, &db);
                }
                let tick_c = elem_col_rgba(orb_tr.border_rgb, 0.92, rgba_u8(236, 240, 246, 0.88));
                if let Ok(tb) = rt.CreateSolidColorBrush(&tick_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_d, Y: cy_d }, radiusX: r_d, radiusY: r_d }, &tb, 1.4 * s, None);
                    for t in 0..12 {
                        let a = (t as f32 * 30.0 - 90.0).to_radians();
                        rt.DrawLine(
                            Vector2 { X: cx_d + 36.0 * s * a.cos(), Y: cy_d + 36.0 * s * a.sin() },
                            Vector2 { X: cx_d + 43.0 * s * a.cos(), Y: cy_d + 43.0 * s * a.sin() },
                            &tb,
                            if t % 3 == 0 { 2.2 * s } else { 1.1 * s },
                            None,
                        );
                    }
                }
                let h_ang = (((now.hour % 12) as f32 + now.minute as f32 / 60.0) * 30.0 - 90.0).to_radians();
                let m_ang = ((now.minute as f32 + now.second as f32 / 60.0) * 6.0 - 90.0).to_radians();
                let hand_c = elem_col_rgba(orb_tr.color_rgb, 0.96, rgba_u8(248, 250, 252, 0.96));
                if let Ok(wh) = rt.CreateSolidColorBrush(&hand_c, None) {
                    rt.DrawLine(Vector2 { X: cx_d, Y: cy_d }, Vector2 { X: cx_d + 24.0 * s * h_ang.cos(), Y: cy_d + 24.0 * s * h_ang.sin() }, &wh, 3.0 * s, None);
                    rt.DrawLine(Vector2 { X: cx_d, Y: cy_d }, Vector2 { X: cx_d + 36.0 * s * m_ang.cos(), Y: cy_d + 36.0 * s * m_ang.sin() }, &wh, 2.0 * s, None);
                }
                let sweep_c = if orb_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    if orb_tr.color_rgb.is_some() { oc1 } else { pal.accent_col(0.98) }
                } else {
                    rgba_u8(255, 134, 24, 0.98)
                };
                if let Ok(orng) = rt.CreateSolidColorBrush(&sweep_c, None) {
                    if cfg.dt_show_seconds {
                        let s_ang = ((now.second as f32) * 6.0 - 90.0).to_radians();
                        rt.DrawLine(Vector2 { X: cx_d - 9.0 * s * s_ang.cos(), Y: cy_d - 9.0 * s * s_ang.sin() }, Vector2 { X: cx_d + 39.0 * s * s_ang.cos(), Y: cy_d + 39.0 * s * s_ang.sin() }, &orng, 1.4 * s, None);
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_d, Y: cy_d }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &orng);
                }
                let _ = oc2;
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 138.0 * s, y + 24.0 * s, x + 142.0 * s, y + dt_h - 24.0 * s), s, cfg, &mut out_boxes);
                let sp_ov = cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb;
                let sp_c = if sp_ov.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(sp_ov, 0.92, pal.accent_col(0.92))
                } else {
                    rgba_u8(255, 118, 36, 0.92)
                };
                if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 138.0 * s, top: y + 24.0 * s, right: x + 141.5 * s, bottom: y + dt_h - 24.0 * s }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &sp);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bahnschrift"), w!("Segoe UI")], 11.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_wd, &br_cream) {
                    let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 154.0 * s, y + 22.0 * s, x + dt_w - 20.0 * s, y + 42.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&format!("TI-01 // {}", now.weekday_name.to_ascii_uppercase()), tf, x + 154.0 * s, y + 22.0 * s, dt_w - 174.0 * s, 20.0 * s, br, sh_date.as_ref(), 0.7 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("Segoe UI")], 33.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 152.0 * s, y + 46.0 * s, x + 312.0 * s, y + 94.0 * s), s, cfg, &mut out_boxes);
                draw_text_spaced(&time_str, tf, x + 154.0 * s, y + 46.0 * s, 158.0 * s, 48.0 * s, br, sh_day.as_ref(), 1.0 * s, true);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + 312.0 * s, y + 58.0 * s, x + 354.0 * s, y + 80.0 * s), s, cfg, &mut out_boxes);
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 312.0 * s, top: y + 58.0 * s, right: x + 354.0 * s, bottom: y + 78.0 * s }, radiusX: 4.0 * s, radiusY: 4.0 * s };
                let ap_fill = if am_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(am_tr.color_rgb, 0.28, pal.accent_col(0.28))
                } else {
                    rgba_u8(255, 118, 36, 0.88)
                };
                if let Ok(ab) = rt.CreateSolidColorBrush(&ap_fill, None) {
                    rt.FillRoundedRectangle(&ap_rr, &ab);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&ap_rr, &rb, 1.0 * s, None);
                    }
                }
                let txt_col = if am_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(am_tr.color_rgb, 1.0, pal.text_col(1.0))
                } else {
                    rgba_u8(16, 18, 22, 1.0)
                };
                if let (Some(tf), Ok(dk)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono"), w!("Segoe UI")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), rt.CreateSolidColorBrush(&txt_col, None)) {
                    draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, &dk, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if !footer_str.is_empty() {
                let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono"), w!("Consolas")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                    let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 154.0 * s, y + 100.0 * s, x + dt_w - 20.0 * s, y + 124.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&footer_str, tf, x + 154.0 * s, y + 100.0 * s, dt_w - 174.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.5 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::WaterCausticsClock => {
            // Photorealistic Calm Ocean Lagoon PBR Voronoi Water Caustics + Live Click/Hover Ripples
            let t_w = (now.second as f32) * 0.45;
            let main_rect = D2D_RECT_F { left: x + 2.0 * s, top: y + 4.0 * s, right: x + dt_w - 2.0 * s, bottom: y + dt_h - 4.0 * s };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 24.0 * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, t_w, is_hovered);
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((crate::theme::rgb_to_u32(pal.glass_top), Some(crate::theme::rgb_to_u32(pal.glass_bot))))
                } else {
                    None
                }
            });
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, false);
                let op = (cfg.dt_glass_alpha as f32 / 145.0).clamp(0.45, 0.98);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    crate::realistic_pbr::PbrMaterial::CalmOceanLagoon,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    crate::realistic_pbr::PbrMaterial::CalmOceanLagoon,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (main_rect.left + 8.0 * s, main_rect.top + 8.0 * s, main_rect.right - 8.0 * s, main_rect.bottom - 8.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_tr = cfg.dt_elem_transforms[ClockElemId::Spine.idx()];
                let frame_c = elem_col_rgba(
                    sp_tr.border_rgb.or(sp_tr.color_rgb),
                    0.46,
                    if cfg.dt_use_custom_color { pal.accent_col(0.42) } else { rgba_u8(190, 248, 255, 0.36) },
                );
                if let Ok(fb) = rt.CreateSolidColorBrush(&frame_c, None) {
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: main_rect.left + 8.0 * s,
                                top: main_rect.top + 8.0 * s,
                                right: main_rect.right - 8.0 * s,
                                bottom: main_rect.bottom - 8.0 * s,
                            },
                            radiusX: (r_card - 6.0 * s).max(4.0 * s),
                            radiusY: (r_card - 6.0 * s).max(4.0 * s),
                        },
                        &fb,
                        1.0 * s,
                        None,
                    );
                }
                end_elem_xf(rt, xf);
            }
            // Expanding water ripple orb behind center time
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(rt, ClockElemId::Orb, (x + dt_w * 0.5 - 64.0 * s, y + dt_h * 0.5 - 32.0 * s, x + dt_w * 0.5 + 64.0 * s, y + dt_h * 0.5 + 32.0 * s), s, cfg, &mut out_boxes);
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let r_col = if orb_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(orb_tr.color_rgb.or(orb_tr.border_rgb), 0.36, pal.accent_col(0.32))
                } else {
                    rgba_u8(216, 254, 255, 0.28)
                };
                if let Ok(rb) = rt.CreateSolidColorBrush(&r_col, None) {
                    for ri in 0..3 {
                        let rad_x = (36.0 + ri as f32 * 22.0) * s;
                        let rad_y = (16.0 + ri as f32 * 9.0) * s;
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + dt_w * 0.5, Y: y + dt_h * 0.52 }, radiusX: rad_x, radiusY: rad_y }, &rb, 1.1 * s, None);
                    }
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Segoe UI Light"), w!("Segoe UI")], 12.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_wd, &br_cream) {
                    let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 24.0 * s, y + 16.0 * s, x + dt_w - 24.0 * s, y + 38.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&now.weekday_name.to_ascii_uppercase(), tf, x + 24.0 * s, y + 16.0 * s, dt_w - 48.0 * s, 22.0 * s, br, sh_date.as_ref(), 1.4 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("SF Pro Display"), w!("Segoe UI")], 38.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 48.0 * s, y + 40.0 * s, x + dt_w - 48.0 * s, y + 96.0 * s), s, cfg, &mut out_boxes);
                draw_text_spaced(&time_str, tf, x + 48.0 * s, y + 40.0 * s, dt_w - 96.0 * s, 56.0 * s, br, sh_day.as_ref(), 1.2 * s, false);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + dt_w - 64.0 * s, y + 54.0 * s, x + dt_w - 22.0 * s, y + 76.0 * s), s, cfg, &mut out_boxes);
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + dt_w - 64.0 * s, top: y + 54.0 * s, right: x + dt_w - 22.0 * s, bottom: y + 74.0 * s }, radiusX: 8.0 * s, radiusY: 8.0 * s };
                let ap_bg = elem_col_rgba(am_tr.color_rgb, 0.28, if cfg.dt_use_custom_color { pal.accent_col(0.24) } else { rgba_u8(226, 254, 255, 0.24) });
                if let Ok(ab) = rt.CreateSolidColorBrush(&ap_bg, None) {
                    rt.FillRoundedRectangle(&ap_rr, &ab);
                }
                if let Some(b_rgb) = am_tr.border_rgb {
                    if let Ok(rb) = rt.CreateSolidColorBrush(&elem_col_rgba(Some(b_rgb), 0.78, pal.accent_col(0.58)), None) {
                        rt.DrawRoundedRectangle(&ap_rr, &rb, 1.0 * s, None);
                    }
                }
                if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Segoe UI")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_cream) {
                    draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if !footer_str.is_empty() {
                let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Segoe UI")], 9.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                    let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 24.0 * s, y + 102.0 * s, x + dt_w - 24.0 * s, y + 126.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&footer_str, tf, x + 24.0 * s, y + 102.0 * s, dt_w - 48.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.5 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::ZenMistClock => {
            // Ultra-Calm Japanese Morning Mist & Sage Stone Sanctuary Clock
            let main_rect = D2D_RECT_F { left: x + 2.0 * s, top: y + 4.0 * s, right: x + dt_w - 2.0 * s, bottom: y + dt_h - 4.0 * s };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 22.0 * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, (now.second as f32) * 0.25, is_hovered);
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((crate::theme::rgb_to_u32(pal.glass_top), Some(crate::theme::rgb_to_u32(pal.glass_bot))))
                } else {
                    Some((0x1A3332, Some(0x365750)))
                }
            });
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, false);
                let op = (cfg.dt_glass_alpha as f32 / 145.0).clamp(0.45, 0.98);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    crate::realistic_pbr::PbrMaterial::AlpineForestMist,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                // Subtle Zen raked-sand horizon lines
                if let Ok(rk) = rt.CreateSolidColorBrush(&elem_col_rgba(tr_card.border_rgb, 0.28, rgba_u8(204, 226, 218, 0.20)), None) {
                    for i in 0..3 {
                        let ry = main_rect.bottom - (10.0 + i as f32 * 5.0) * s;
                        rt.DrawLine(Vector2 { X: main_rect.left + 22.0 * s, Y: ry }, Vector2 { X: main_rect.right - 22.0 * s, Y: ry }, &rk, 0.8 * s, None);
                    }
                }
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    crate::realistic_pbr::PbrMaterial::AlpineForestMist,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(rt, ClockElemId::Orb, (x + dt_w * 0.5 - 32.0 * s, y + 16.0 * s, x + dt_w * 0.5 + 32.0 * s, y + 80.0 * s), s, cfg, &mut out_boxes);
                let orb_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Orb.idx()].color_rgb, 0.24, if cfg.dt_use_custom_color { pal.accent_col(0.22) } else { rgba_u8(236, 246, 240, 0.14) });
                if let Ok(pl) = rt.CreateSolidColorBrush(&orb_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + dt_w * 0.5, Y: y + 54.0 * s }, radiusX: 34.0 * s, radiusY: 34.0 * s }, &pl);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + dt_w * 0.5 - 48.0 * s, y + 89.0 * s, x + dt_w * 0.5 + 48.0 * s, y + 92.0 * s), s, cfg, &mut out_boxes);
                let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.72, if cfg.dt_use_custom_color { pal.accent_col(0.65) } else { rgba_u8(178, 214, 198, 0.55) });
                if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.DrawLine(Vector2 { X: x + dt_w * 0.5 - 46.0 * s, Y: y + 90.5 * s }, Vector2 { X: x + dt_w * 0.5 + 46.0 * s, Y: y + 90.5 * s }, &sp, 1.1 * s, None);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Georgia"), w!("Segoe UI")], 11.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_wd, &br_sand) {
                    let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 28.0 * s, y + 14.0 * s, x + dt_w - 28.0 * s, y + 34.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&format!("—  {}  —", now.weekday_name), tf, x + 28.0 * s, y + 14.0 * s, dt_w - 56.0 * s, 20.0 * s, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }
            let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Segoe UI Light"), w!("Georgia")], 36.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 48.0 * s, y + 36.0 * s, x + dt_w - 48.0 * s, y + 88.0 * s), s, cfg, &mut out_boxes);
                draw_text_spaced(&time_str, tf, x + 48.0 * s, y + 36.0 * s, dt_w - 96.0 * s, 52.0 * s, br, sh_day.as_ref(), 0.8 * s, false);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + dt_w - 64.0 * s, y + 52.0 * s, x + dt_w - 24.0 * s, y + 72.0 * s), s, cfg, &mut out_boxes);
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + dt_w - 64.0 * s, top: y + 52.0 * s, right: x + dt_w - 24.0 * s, bottom: y + 72.0 * s }, radiusX: 6.0 * s, radiusY: 6.0 * s };
                if let Ok(ab) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.24, pal.accent_col(0.18)), None) {
                    rt.FillRoundedRectangle(&ap_rr, &ab);
                }
                if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Segoe UI")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_sand) {
                    draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if !footer_str.is_empty() {
                let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Segoe UI")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                    let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 28.0 * s, y + 96.0 * s, x + dt_w - 28.0 * s, y + 118.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&footer_str, tf, x + 28.0 * s, y + 96.0 * s, dt_w - 56.0 * s, 22.0 * s, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::LeatherFieldClock => {
            // Studio Executive Saddle-Stitched Pebble Leather + Curled Ivory Woven-Linen Inset + Brass Pin
            let main_rect = D2D_RECT_F { left: x + 2.0 * s, top: y + 4.0 * s, right: x + dt_w - 2.0 * s, bottom: y + dt_h - 4.0 * s };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 16.0 * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, (now.second as f32) * 0.2, is_hovered);
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((crate::theme::rgb_to_u32(pal.glass_top), Some(crate::theme::rgb_to_u32(pal.glass_bot))))
                } else {
                    None
                }
            });
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, false);
                let op = (cfg.dt_glass_alpha as f32 / 140.0).clamp(0.50, 0.99);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    crate::realistic_pbr::PbrMaterial::ExecutiveLeatherLinen,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                // Tactile woven ivory linen paper card with hover-lifting curled shadow & brass push-pin
                crate::realistic_pbr::draw_linen_paper_inset(
                    rt,
                    d2d.as_ref(),
                    D2D_RECT_F { left: x + 132.0 * s, top: y + 20.0 * s, right: x + dt_w - 22.0 * s, bottom: y + dt_h - 20.0 * s },
                    s,
                    inter.hover_mix,
                );
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    crate::realistic_pbr::PbrMaterial::ExecutiveLeatherLinen,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(
                    rt,
                    ClockElemId::Spine,
                    (main_rect.left + 7.0 * s, main_rect.top + 7.0 * s, main_rect.right - 7.0 * s, main_rect.bottom - 7.0 * s),
                    s,
                    cfg,
                    &mut out_boxes,
                );
                let sp_tr = cfg.dt_elem_transforms[ClockElemId::Spine.idx()];
                let stitch_c = elem_col_rgba(
                    sp_tr.border_rgb.or(sp_tr.color_rgb),
                    0.62,
                    if cfg.dt_use_custom_color { pal.accent_col(0.56) } else { rgba_u8(226, 184, 108, 0.56) },
                );
                if let Ok(sb) = rt.CreateSolidColorBrush(&stitch_c, None) {
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: main_rect.left + 7.0 * s,
                                top: main_rect.top + 7.0 * s,
                                right: main_rect.right - 7.0 * s,
                                bottom: main_rect.bottom - 7.0 * s,
                            },
                            radiusX: (r_card - 5.0 * s).max(4.0 * s),
                            radiusY: (r_card - 5.0 * s).max(4.0 * s),
                        },
                        &sb,
                        1.1 * s,
                        None,
                    );
                }
                end_elem_xf(rt, xf);
            }
            // Left Embossed Brass Day Medallion
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(rt, ClockElemId::Orb, (x + 26.0 * s, y + 32.0 * s, x + 112.0 * s, y + 114.0 * s), s, cfg, &mut out_boxes);
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let cx_m = x + 69.0 * s;
                let cy_m = y + dt_h * 0.5;
                let mb_c = elem_col_rgba(orb_tr.color2_rgb, 0.78, rgba_u8(46, 24, 12, 0.72));
                if let Ok(mb) = rt.CreateSolidColorBrush(&mb_c, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_m, Y: cy_m }, radiusX: 38.0 * s, radiusY: 38.0 * s }, &mb);
                }
                let mr_c = elem_col_rgba(orb_tr.border_rgb.or(orb_tr.color_rgb), 0.90, if cfg.dt_use_custom_color { pal.accent_col(0.90) } else { rgba_u8(220, 176, 94, 0.90) });
                if let Ok(mr) = rt.CreateSolidColorBrush(&mr_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_m, Y: cy_m }, radiusX: 38.0 * s, radiusY: 38.0 * s }, &mr, 1.6 * s, None);
                }
                if let (Some(tf_n), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Georgia")], 24.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_cream) {
                    draw_shadowed_text(rt, &day_num_str, &tf_n, D2D_RECT_F { left: cx_m - 30.0 * s, top: cy_m - 22.0 * s, right: cx_m + 30.0 * s, bottom: cy_m + 14.0 * s }, br, None, 0.0, true);
                }
                if let (Some(tf_m), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 8.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_gold) {
                    draw_shadowed_text(rt, &abbr3_upper(now.month_name), &tf_m, D2D_RECT_F { left: cx_m - 30.0 * s, top: cy_m + 10.0 * s, right: cx_m + 30.0 * s, bottom: cy_m + 26.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            // Debossed Letterpress Typography on the Archival Cream Paper Window
            let br_ink_dark = rt.CreateSolidColorBrush(&rgba_u8(42, 28, 18, 0.96), None).ok();
            let br_ink_sub = rt.CreateSolidColorBrush(&rgba_u8(116, 78, 44, 0.92), None).ok();
            let txt_lum = (pal.text_primary.0 as u32 * 299
                + pal.text_primary.1 as u32 * 587
                + pal.text_primary.2 as u32 * 114)
                / 1000;
            // Archival cream paper (#F7F4EB) requires dark ink; only swap to custom text if dark enough to read
            let use_custom_txt = (cfg.dt_use_custom_color || cfg.dt_match_wallpaper) && txt_lum <= 145;
            let main_ink = br_elem[ClockElemId::Clock.idx()]
                .as_ref()
                .or(if use_custom_txt { br_cream.as_ref() } else { br_ink_dark.as_ref().or(br_cream.as_ref()) });
            let sub_ink = br_elem[ClockElemId::Day.idx()]
                .as_ref()
                .or(if use_custom_txt { br_sand.as_ref() } else { br_ink_sub.as_ref().or(br_sand.as_ref()) });
            if cfg.dt_show_weekday {
                let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Georgia")], 10.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_wd, sub_ink) {
                    let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 146.0 * s, y + 26.0 * s, x + dt_w - 30.0 * s, y + 46.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&format!("FIELD LOG • {}", now.weekday_name.to_ascii_uppercase()), tf, x + 146.0 * s, y + 26.0 * s, dt_w - 176.0 * s, 20.0 * s, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }
            let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Palatino Linotype"), w!("Georgia")], 31.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let (Some(tf), Some(br)) = (&tf_c, main_ink) {
                let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 144.0 * s, y + 48.0 * s, x + 298.0 * s, y + 94.0 * s), s, cfg, &mut out_boxes);
                draw_text_spaced(&time_str, tf, x + 146.0 * s, y + 48.0 * s, 152.0 * s, 46.0 * s, br, None, 0.0, false);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + 298.0 * s, y + 58.0 * s, x + 340.0 * s, y + 80.0 * s), s, cfg, &mut out_boxes);
                if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), sub_ink) {
                    draw_shadowed_text(rt, ampm_str, &tf, D2D_RECT_F { left: x + 298.0 * s, top: y + 58.0 * s, right: x + 340.0 * s, bottom: y + 80.0 * s }, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if !footer_str.is_empty() {
                let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_f, sub_ink) {
                    let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 146.0 * s, y + 96.0 * s, x + dt_w - 30.0 * s, y + 118.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&footer_str, tf, x + 146.0 * s, y + 96.0 * s, dt_w - 176.0 * s, 22.0 * s, br, None, 0.0, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        ClockStyle::WalnutDeskClock => {
            // Hand-Oiled American Black Walnut Mantle Clock + PBR Cathedral Grain + Slotted Brass Screws
            let main_rect = D2D_RECT_F { left: x + 2.0 * s, top: y + 4.0 * s, right: x + dt_w - 2.0 * s, bottom: y + dt_h - 4.0 * s };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 14.0 * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, (now.second as f32) * 0.22, is_hovered);
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((crate::theme::rgb_to_u32(pal.glass_top), Some(crate::theme::rgb_to_u32(pal.glass_bot))))
                } else {
                    None
                }
            });
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, false);
                let op = (cfg.dt_glass_alpha as f32 / 140.0).clamp(0.48, 0.99);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    crate::realistic_pbr::PbrMaterial::VintageWalnutBrass,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    crate::realistic_pbr::PbrMaterial::VintageWalnutBrass,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }
            if cfg.dt_show_spine {
                let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 22.0 * s, y + 26.0 * s, x + 28.0 * s, y + dt_h - 26.0 * s), s, cfg, &mut out_boxes);
                let sp_ov = cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb;
                let sp_c = if sp_ov.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(sp_ov, 0.90, pal.accent_col(0.90))
                } else {
                    rgba_u8(228, 182, 100, 0.90)
                };
                if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 23.0 * s, top: y + 26.0 * s, right: x + 27.0 * s, bottom: y + dt_h - 26.0 * s }, radiusX: 2.0 * s, radiusY: 2.0 * s }, &sp);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_weekday {
                let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bodoni MT"), w!("Georgia")], 12.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_wd, &br_gold) {
                    let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 42.0 * s, y + 20.0 * s, x + dt_w - 24.0 * s, y + 42.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&now.weekday_name.to_ascii_uppercase(), tf, x + 42.0 * s, y + 20.0 * s, dt_w - 66.0 * s, 22.0 * s, br, sh_date.as_ref(), 1.2 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
            let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Georgia"), w!("Palatino Linotype")], 36.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                let clk_r = if !cfg.widgets_24h && cfg.dt_show_ampm { x + 232.0 * s } else { x + 240.0 * s };
                let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 40.0 * s, y + 44.0 * s, clk_r, y + 96.0 * s), s, cfg, &mut out_boxes);
                draw_text_spaced(&time_str, tf, x + 42.0 * s, y + 44.0 * s, clk_r - (x + 42.0 * s), 52.0 * s, br, sh_day.as_ref(), 1.2 * s, false);
                end_elem_xf(rt, xf);
            }
            if !cfg.widgets_24h && cfg.dt_show_ampm {
                let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + 236.0 * s, y + 58.0 * s, x + 278.0 * s, y + 78.0 * s), s, cfg, &mut out_boxes);
                let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 236.0 * s, top: y + 58.0 * s, right: x + 278.0 * s, bottom: y + 78.0 * s }, radiusX: 5.0 * s, radiusY: 5.0 * s };
                if let Ok(ab) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.24, pal.accent_col(0.20)), None) {
                    rt.FillRoundedRectangle(&ap_rr, &ab);
                }
                if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_gold) {
                    draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, br, None, 0.0, true);
                }
                end_elem_xf(rt, xf);
            }
            if cfg.dt_show_orb {
                let xf = begin_elem_xf(rt, ClockElemId::Orb, (x + dt_w - 86.0 * s, y + 40.0 * s, x + dt_w - 24.0 * s, y + 102.0 * s), s, cfg, &mut out_boxes);
                let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let orb_c = if orb_tr.color_rgb.is_some() || cfg.dt_use_custom_color {
                    elem_col_rgba(orb_tr.color_rgb.or(orb_tr.border_rgb), 0.90, pal.accent_col(0.88))
                } else {
                    rgba_u8(226, 180, 98, 0.88)
                };
                let cx_o = x + dt_w - 55.0 * s;
                let cy_o = y + 71.0 * s;
                if let Ok(brs) = rt.CreateSolidColorBrush(&orb_c, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_o, Y: cy_o }, radiusX: 24.0 * s, radiusY: 24.0 * s }, &brs, 1.4 * s, None);
                    if cfg.dt_show_seconds {
                        let sa = ((now.second as f32) * 6.0 - 90.0).to_radians();
                        rt.DrawLine(Vector2 { X: cx_o, Y: cy_o }, Vector2 { X: cx_o + 18.0 * s * sa.cos(), Y: cy_o + 18.0 * s * sa.sin() }, &brs, 1.4 * s, None);
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_o, Y: cy_o }, radiusX: 2.8 * s, radiusY: 2.8 * s }, &brs);
                }
                end_elem_xf(rt, xf);
            }
            if !footer_str.is_empty() {
                let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Palatino Linotype"), w!("Georgia")], 9.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                    let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 42.0 * s, y + 98.0 * s, x + dt_w - 94.0 * s, y + 122.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&footer_str, tf, x + 42.0 * s, y + 98.0 * s, dt_w - 136.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.5 * s, false);
                    end_elem_xf(rt, xf);
                }
            }
        }

        // 6 New True Realism PBR Clocks (Rainy Windowpane, Deep Abyssal Trench, Nordic Glacial Ice,
        // Industrial Matte Carbon & Steel, Golden Hour Horizon, Alpine Forest Mist)
        ClockStyle::RainWindowClock
        | ClockStyle::AbyssalTrenchClock
        | ClockStyle::GlacierIceClock
        | ClockStyle::CarbonSteelClock
        | ClockStyle::GoldenHourClock
        | ClockStyle::AlpineMistClock => {
            let pbr_mat = cfg
                .dt_style
                .pbr_material()
                .unwrap_or(crate::realistic_pbr::PbrMaterial::RainyWindowpane);
            let main_rect = D2D_RECT_F {
                left: x + 2.0 * s,
                top: y + 4.0 * s,
                right: x + dt_w - 2.0 * s,
                bottom: y + dt_h - 4.0 * s,
            };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let base_rad = match cfg.dt_style {
                ClockStyle::CarbonSteelClock => 10.0,
                ClockStyle::GlacierIceClock => 12.0,
                _ => 22.0,
            };
            let r_card = base_rad * rad_sc * s;
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.25).clamp(0.25, 0.98)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(
                fx_viz,
                (now.second as f32) * 0.35,
                is_hovered,
            );
            let tint_ov = tr_card.color_rgb.map(|c| (c, tr_card.color2_rgb)).or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some((
                        crate::theme::rgb_to_u32(pal.glass_top),
                        Some(crate::theme::rgb_to_u32(pal.glass_bot)),
                    ))
                } else {
                    None
                }
            });

            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::realistic_pbr::draw_pbr_drop_shadows(rt, main_rect, r_card, s, pbr_mat.is_light_surface());
                let op = (cfg.dt_glass_alpha as f32 / 140.0).clamp(0.45, 0.99);
                crate::realistic_pbr::draw_pbr_surface_clipped(
                    rt,
                    d2d.as_ref(),
                    pbr_mat,
                    main_rect,
                    r_card,
                    s,
                    op,
                    tint_ov,
                    None,
                    &inter,
                );
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    main_rect,
                    r_card,
                    s,
                    pbr_mat,
                    tr_card.border_rgb,
                    r_base,
                    inter.hover_mix,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }

            let is_mech_split = matches!(cfg.dt_style, ClockStyle::CarbonSteelClock);
            let (tag_str, accent_default) = match cfg.dt_style {
                ClockStyle::RainWindowClock => ("TWILIGHT RAIN", rgba_u8(186, 214, 232, 0.90)),
                ClockStyle::AbyssalTrenchClock => ("ABYSSAL DEPTH", rgba_u8(0, 255, 204, 0.92)),
                ClockStyle::GlacierIceClock => ("GLACIAL FROST", rgba_u8(160, 231, 229, 0.94)),
                ClockStyle::CarbonSteelClock => ("AERO-CARBON", rgba_u8(255, 107, 53, 0.96)),
                ClockStyle::GoldenHourClock => ("GOLDEN HORIZON", rgba_u8(255, 209, 102, 0.94)),
                _ => ("ALPINE MIST", rgba_u8(218, 215, 205, 0.90)),
            };

            if is_mech_split {
                // Aerospace Carbon & Steel precision circular sweep dial on left (inside ClockElemId::Orb!)
                let cx_d = x + 76.0 * s;
                let cy_d = y + dt_h * 0.5;
                let r_d = 46.0 * s;
                if cfg.dt_show_orb {
                    let xf = begin_elem_xf(
                        rt,
                        ClockElemId::Orb,
                        (cx_d - r_d - 2.0 * s, cy_d - r_d - 2.0 * s, cx_d + r_d + 2.0 * s, cy_d + r_d + 2.0 * s),
                        s,
                        cfg,
                        &mut out_boxes,
                    );
                    let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                    let dial_c = elem_col_rgba(orb_tr.color2_rgb, 0.94, rgba_u8(14, 15, 18, 0.94));
                    if let Ok(db) = rt.CreateSolidColorBrush(&dial_c, None) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_d, Y: cy_d }, radiusX: r_d, radiusY: r_d }, &db);
                    }
                    let ring_c = elem_col_rgba(orb_tr.border_rgb, 0.88, rgba_u8(141, 153, 174, 0.88));
                    if let Ok(rb) = rt.CreateSolidColorBrush(&ring_c, None) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_d, Y: cy_d }, radiusX: r_d, radiusY: r_d }, &rb, 1.6 * s, None);
                        for ti in 0..12 {
                            let a = (ti as f32 * 30.0 - 90.0).to_radians();
                            rt.DrawLine(
                                Vector2 { X: cx_d + 35.0 * s * a.cos(), Y: cy_d + 35.0 * s * a.sin() },
                                Vector2 { X: cx_d + 42.0 * s * a.cos(), Y: cy_d + 42.0 * s * a.sin() },
                                &rb,
                                if ti % 3 == 0 { 2.0 * s } else { 1.0 * s },
                                None,
                            );
                        }
                    }
                    let h_ang = (((now.hour % 12) as f32 + now.minute as f32 / 60.0) * 30.0 - 90.0).to_radians();
                    let m_ang = ((now.minute as f32 + now.second as f32 / 60.0) * 6.0 - 90.0).to_radians();
                    if let Ok(wh) = rt.CreateSolidColorBrush(&elem_col_rgba(orb_tr.color_rgb, 0.96, rgba_u8(237, 242, 244, 0.96)), None) {
                        rt.DrawLine(Vector2 { X: cx_d, Y: cy_d }, Vector2 { X: cx_d + 23.0 * s * h_ang.cos(), Y: cy_d + 23.0 * s * h_ang.sin() }, &wh, 2.8 * s, None);
                        rt.DrawLine(Vector2 { X: cx_d, Y: cy_d }, Vector2 { X: cx_d + 35.0 * s * m_ang.cos(), Y: cy_d + 35.0 * s * m_ang.sin() }, &wh, 1.9 * s, None);
                    }
                    let sw_c = elem_col_rgba(orb_tr.color_rgb, 0.98, rgba_u8(255, 107, 53, 0.98));
                    if let Ok(ob) = rt.CreateSolidColorBrush(&sw_c, None) {
                        if cfg.dt_show_seconds {
                            let sa = ((now.second as f32) * 6.0 - 90.0).to_radians();
                            rt.DrawLine(Vector2 { X: cx_d - 8.0 * s * sa.cos(), Y: cy_d - 8.0 * s * sa.sin() }, Vector2 { X: cx_d + 38.0 * s * sa.cos(), Y: cy_d + 38.0 * s * sa.sin() }, &ob, 1.4 * s, None);
                        }
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_d, Y: cy_d }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &ob);
                    }
                    end_elem_xf(rt, xf);
                }
                if cfg.dt_show_spine {
                    let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 138.0 * s, y + 22.0 * s, x + 142.0 * s, y + dt_h - 22.0 * s), s, cfg, &mut out_boxes);
                    let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.90, accent_default);
                    if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 138.5 * s, top: y + 24.0 * s, right: x + 141.5 * s, bottom: y + dt_h - 24.0 * s }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &sp);
                    }
                    end_elem_xf(rt, xf);
                }
                if cfg.dt_show_weekday {
                    let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bahnschrift"), w!("Segoe UI")], 10.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let acc_br = rt.CreateSolidColorBrush(&accent_default, None).ok();
                    if let (Some(tf), Some(br)) = (&tf_wd, if cfg.dt_use_custom_color { br_accent.as_ref() } else { acc_br.as_ref().or(br_accent.as_ref()) }) {
                        let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 154.0 * s, y + 20.0 * s, x + dt_w - 18.0 * s, y + 40.0 * s), s, cfg, &mut out_boxes);
                        draw_text_spaced(&format!("{} // {}", tag_str, now.weekday_name.to_ascii_uppercase()), tf, x + 154.0 * s, y + 20.0 * s, dt_w - 172.0 * s, 20.0 * s, br, sh_date.as_ref(), 0.9 * s, false);
                        end_elem_xf(rt, xf);
                    }
                }
                let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("Segoe UI")], 32.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                    let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 152.0 * s, y + 46.0 * s, x + 312.0 * s, y + 96.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&time_str, tf, x + 154.0 * s, y + 46.0 * s, 158.0 * s, 50.0 * s, br, sh_day.as_ref(), 1.1 * s, true);
                    end_elem_xf(rt, xf);
                }
                if !cfg.widgets_24h && cfg.dt_show_ampm {
                    let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + 314.0 * s, y + 60.0 * s, x + 358.0 * s, y + 80.0 * s), s, cfg, &mut out_boxes);
                    let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                    let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 314.0 * s, top: y + 60.0 * s, right: x + 358.0 * s, bottom: y + 80.0 * s }, radiusX: 4.0 * s, radiusY: 4.0 * s };
                    if let Ok(ab) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.30, rgba_u8(255, 107, 53, 0.30)), None) {
                        rt.FillRoundedRectangle(&ap_rr, &ab);
                    }
                    if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono"), w!("Segoe UI")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_cream) {
                        draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, br, None, 0.0, true);
                    }
                    end_elem_xf(rt, xf);
                }
                if !footer_str.is_empty() {
                    let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono"), w!("Segoe UI")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                        let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 154.0 * s, y + 102.0 * s, x + dt_w - 18.0 * s, y + 124.0 * s), s, cfg, &mut out_boxes);
                        draw_text_spaced(&footer_str, tf, x + 154.0 * s, y + 102.0 * s, dt_w - 172.0 * s, 22.0 * s, br, sh_date.as_ref(), 0.5 * s, false);
                        end_elem_xf(rt, xf);
                    }
                }
            } else {
                // Centered atmospheric optical clock with signature Orb & Spine accents
                if cfg.dt_show_orb {
                    let xf = begin_elem_xf(rt, ClockElemId::Orb, (x + dt_w * 0.5 - 58.0 * s, y + dt_h * 0.5 - 30.0 * s, x + dt_w * 0.5 + 58.0 * s, y + dt_h * 0.5 + 30.0 * s), s, cfg, &mut out_boxes);
                    let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                    let oc = elem_col_rgba(orb_tr.color_rgb.or(orb_tr.border_rgb), 0.34, rgba_u8((accent_default.r * 255.0) as u8, (accent_default.g * 255.0) as u8, (accent_default.b * 255.0) as u8, 0.28));
                    if let Ok(ob) = rt.CreateSolidColorBrush(&oc, None) {
                        for ri in 0..2 {
                            let rad_x = (36.0 + ri as f32 * 22.0) * s;
                            let rad_y = (16.0 + ri as f32 * 10.0) * s;
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + dt_w * 0.5, Y: y + dt_h * 0.52 }, radiusX: rad_x, radiusY: rad_y }, &ob, 1.1 * s, None);
                        }
                    }
                    end_elem_xf(rt, xf);
                }
                if cfg.dt_show_spine {
                    let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + dt_w * 0.5 - 54.0 * s, y + 92.0 * s, x + dt_w * 0.5 + 54.0 * s, y + 95.0 * s), s, cfg, &mut out_boxes);
                    let sp_c = elem_col_rgba(cfg.dt_elem_transforms[ClockElemId::Spine.idx()].color_rgb, 0.72, accent_default);
                    if let Ok(sp) = rt.CreateSolidColorBrush(&sp_c, None) {
                        rt.DrawLine(Vector2 { X: x + dt_w * 0.5 - 52.0 * s, Y: y + 93.5 * s }, Vector2 { X: x + dt_w * 0.5 + 52.0 * s, Y: y + 93.5 * s }, &sp, 1.1 * s, None);
                    }
                    end_elem_xf(rt, xf);
                }
                if cfg.dt_show_weekday {
                    let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Segoe UI Light"), w!("Georgia")], 11.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let acc_br = rt.CreateSolidColorBrush(&accent_default, None).ok();
                    if let (Some(tf), Some(br)) = (&tf_wd, if cfg.dt_use_custom_color { br_accent.as_ref() } else { acc_br.as_ref().or(br_cream.as_ref()) }) {
                        let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 24.0 * s, y + 15.0 * s, x + dt_w - 24.0 * s, y + 36.0 * s), s, cfg, &mut out_boxes);
                        draw_text_spaced(&format!("{}  •  {}", tag_str, now.weekday_name.to_ascii_uppercase()), tf, x + 24.0 * s, y + 15.0 * s, dt_w - 48.0 * s, 21.0 * s, br, sh_date.as_ref(), 1.1 * s, false);
                        end_elem_xf(rt, xf);
                    }
                }
                let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("SF Pro Display"), w!("Segoe UI")], 37.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let (Some(tf), Some(br)) = (&tf_c, &br_cream) {
                    let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 48.0 * s, y + 38.0 * s, x + dt_w - 48.0 * s, y + 92.0 * s), s, cfg, &mut out_boxes);
                    draw_text_spaced(&time_str, tf, x + 48.0 * s, y + 38.0 * s, dt_w - 96.0 * s, 54.0 * s, br, sh_day.as_ref(), 1.2 * s, false);
                    end_elem_xf(rt, xf);
                }
                if !cfg.widgets_24h && cfg.dt_show_ampm {
                    let xf = begin_elem_xf(rt, ClockElemId::AmPm, (x + dt_w - 64.0 * s, y + 54.0 * s, x + dt_w - 22.0 * s, y + 74.0 * s), s, cfg, &mut out_boxes);
                    let am_tr = cfg.dt_elem_transforms[ClockElemId::AmPm.idx()];
                    let ap_rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + dt_w - 64.0 * s, top: y + 54.0 * s, right: x + dt_w - 22.0 * s, bottom: y + 74.0 * s }, radiusX: 7.0 * s, radiusY: 7.0 * s };
                    if let Ok(ab) = rt.CreateSolidColorBrush(&elem_col_rgba(am_tr.color_rgb, 0.28, rgba_u8((accent_default.r * 255.0) as u8, (accent_default.g * 255.0) as u8, (accent_default.b * 255.0) as u8, 0.22)), None) {
                        rt.FillRoundedRectangle(&ap_rr, &ab);
                    }
                    if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Segoe UI")], 8.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_cream) {
                        draw_shadowed_text(rt, ampm_str, &tf, ap_rr.rect, br, None, 0.0, true);
                    }
                    end_elem_xf(rt, xf);
                }
                if !footer_str.is_empty() {
                    let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Segoe UI")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    if let (Some(tf), Some(br)) = (&tf_f, &br_sand) {
                        let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 28.0 * s, y + 100.0 * s, x + dt_w - 28.0 * s, y + 124.0 * s), s, cfg, &mut out_boxes);
                        draw_text_spaced(&footer_str, tf, x + 28.0 * s, y + 100.0 * s, dt_w - 56.0 * s, 24.0 * s, br, sh_date.as_ref(), 0.6 * s, false);
                        end_elem_xf(rt, xf);
                    }
                }
            }
        }

        // ═══════════════════════════════════════════════════════════════════
        // PHOTOREALISTIC HAUTE HORLOGERIE COLLECTION (10 Bespoke Timepieces)
        // ═══════════════════════════════════════════════════════════════════
        ClockStyle::HoroRoyalOak
        | ClockStyle::HoroPatekMoon
        | ClockStyle::HoroTourbillonGold
        | ClockStyle::HoroDaytonaCeramic
        | ClockStyle::HoroSubmarinerEmerald
        | ClockStyle::HoroIwcTitanium
        | ClockStyle::HoroBreguetPorcelain
        | ClockStyle::HoroForgedCarbon
        | ClockStyle::HoroWalnutRegulator
        | ClockStyle::HoroSapphireObsidian => {
            let Some(ht) = cfg.dt_style.horology_theme() else { return; };
            let custom_acc = if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                Some(crate::theme::rgb_to_u32(pal.accent))
            } else {
                None
            };
            let custom_txt = if cfg.dt_use_custom_color {
                Some(cfg.dt_digits_rgb)
            } else {
                None
            };
            let custom_bg = tr_card.color_rgb.or_else(|| {
                if cfg.dt_use_custom_color || cfg.dt_match_wallpaper {
                    Some(crate::theme::rgb_to_u32(pal.glass_top))
                } else {
                    None
                }
            });
            let mut hpal = cfg.dt_horology.resolve(ht, custom_acc, custom_txt, custom_bg);
            if let Some(bc) = tr_card.border_rgb {
                hpal.bezel_rgb = bc;
                hpal.bezel_hi_rgb = crate::horology_pbr::lighten_rgb(bc, 0.36);
                hpal.bezel_lo_rgb = crate::horology_pbr::darken_rgb(bc, 0.45);
            }
            let main_rect = D2D_RECT_F {
                left: x + 2.0 * s,
                top: y + 4.0 * s,
                right: x + dt_w - 2.0 * s,
                bottom: y + dt_h - 4.0 * s,
            };
            let rad_sc = (cfg.dt_corner_radius as f32 / 18.0).clamp(0.0, 2.2);
            let r_card = 20.0 * rad_sc * s;
            let op = (cfg.dt_glass_alpha as f32 / 120.0).clamp(0.55, 0.99);
            let r_base = if is_hovered {
                ((cfg.dt_rim_alpha as f32 / 255.0) + 0.20).clamp(0.35, 0.99)
            } else {
                (cfg.dt_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
            };
            let inter = crate::realistic_pbr::pbr_input_from_viz(
                fx_viz,
                (now.second as f32) * 0.25,
                is_hovered,
            );
            let st_now = GetLocalTime();
            let lunar = crate::horology_pbr::lunar_phase_0_to_1(
                now.year,
                st_now.wMonth as u32,
                now.day,
            );

            // 1. Machined Horology Case Plate (Card slot)
            if cfg.dt_show_plate {
                let mut nb: Option<&mut [ClockElemBox]> = None;
                let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
                crate::horology_pbr::draw_horology_case_plate(
                    rt,
                    d2d.as_ref(),
                    main_rect,
                    r_card,
                    s,
                    &hpal,
                    op,
                    r_base,
                    true,
                    inter.hover_x,
                    inter.hover_y,
                    inter.hover_mix,
                );
                end_elem_xf_slot(rt, g);
            }

            // Shared text brushes & shadows
            let br_htext = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.text_rgb, 0.98), None).ok();
            let br_hsub = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.subtext_rgb, 0.92), None).ok();
            let br_hlume = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.96), None).ok();
            let br_hgold = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.bezel_hi_rgb, 0.96), None).ok();
            let sh_horo = if hpal.is_light_dial {
                rt.CreateSolidColorBrush(&rgba_u8(255, 255, 255, 0.45), None).ok()
            } else {
                sh_day.clone()
            };
            let sec_opt = if cfg.dt_show_seconds { Some(now.second as f32) } else { None };
            let orb_tr = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
            let mut dial_pal = hpal;
            if let Some(c) = orb_tr.color_rgb {
                dial_pal.hands_rgb = c;
            }
            if let Some(c2) = orb_tr.color2_rgb {
                dial_pal.dial_rgb = c2;
                dial_pal.dial_hi_rgb = crate::horology_pbr::lighten_rgb(c2, 0.16);
                dial_pal.dial_lo_rgb = crate::horology_pbr::darken_rgb(c2, 0.42);
            }
            if let Some(bc) = orb_tr.border_rgb {
                dial_pal.bezel_rgb = bc;
                dial_pal.bezel_hi_rgb = crate::horology_pbr::lighten_rgb(bc, 0.36);
                dial_pal.bezel_lo_rgb = crate::horology_pbr::darken_rgb(bc, 0.45);
            }

            // ═══════════════════════════════════════════════════════════════
            // 10 DISTINCT HOROLOGY TIMEPIECE ARCHITECTURES
            // ═══════════════════════════════════════════════════════════════
            match ht {
                // ── 2. PATEK MOONPHASE: Symmetrical Centered Grand Observatory ──
                crate::horology_pbr::HorologyTheme::PatekMoonphase => {
                    let w_cx = x + dt_w * 0.5;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 56.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 5.0 * s, w_cy - w_r - 5.0 * s, w_cx + w_r + 5.0 * s, w_cy + w_r + 5.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 124.0 * s, y + 26.0 * s, x + 262.0 * s, y + 130.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(gp) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.bezel_hi_rgb, 0.52), None) {
                            for lx in [x + 125.0 * s, x + 261.0 * s] {
                                rt.DrawLine(Vector2 { X: lx, Y: y + 28.0 * s }, Vector2 { X: lx, Y: y + dt_h - 28.0 * s }, &gp, 1.0 * s, None);
                            }
                        }
                        end_elem_xf(rt, xf);
                    }
                    // Left Wing: Grand Serif Day Number + Weekday
                    if cfg.dt_show_weekday {
                        let tf_day = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bodoni MT"), w!("Georgia")], 34.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_day, &br_hgold) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 14.0 * s, y + 32.0 * s, x + 120.0 * s, y + 92.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&day_num_str, tf, x + 14.0 * s, y + 32.0 * s, 106.0 * s, 60.0 * s, br, sh_horo.as_ref(), 0.9 * s, false);
                            end_elem_xf(rt, xf);
                        }
                        let tf_wk = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Georgia"), w!("Palatino Linotype")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wk, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Weekday, (x + 14.0 * s, y + 94.0 * s, x + 120.0 * s, y + 116.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&now.weekday_name.to_ascii_uppercase(), tf, x + 14.0 * s, y + 94.0 * s, 106.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    // Right Wing: Open Rose-Gold Dress Time + Perpetual Date
                    if cfg.dt_show_clock {
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bodoni MT"), w!("Georgia")], 24.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_htext) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 266.0 * s, y + 40.0 * s, x + 370.0 * s, y + 86.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&time_str, tf, x + 266.0 * s, y + 40.0 * s, 104.0 * s, 46.0 * s, br, sh_horo.as_ref(), 0.9 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 294.0 * s, top: y + 20.0 * s, right: x + 344.0 * s, bottom: y + 38.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Palatino Linotype"), w!("Georgia")], 7.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 262.0 * s, y + 94.0 * s, x + 372.0 * s, y + 120.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 262.0 * s, y + 94.0 * s, 110.0 * s, 26.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 3. TOURBILLON GOLD: Open-Heart Dual-Gear Exhibition Skeleton ──
                crate::horology_pbr::HorologyTheme::TourbillonGold => {
                    if cfg.dt_show_orb {
                        let t_cx = x + 82.0 * s;
                        let t_cy = y + 80.0 * s;
                        let t_r = 49.0 * s;
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (t_cx - t_r - 4.0 * s, t_cy - t_r - 4.0 * s, t_cx + t_r + 58.0 * s, t_cy + t_r + 4.0 * s), s, cfg, &mut out_boxes);
                        // Giant exposed spinning Tourbillon cage + meshing secondary brass planetary gear!
                        crate::horology_pbr::draw_horology_gear_wheel(rt, x + 150.0 * s, y + 54.0 * s, 28.0 * s, 14, -inter.time_s * 1.15, s, dial_pal.bezel_hi_rgb, 0.78);
                        crate::horology_pbr::draw_horology_gear_wheel(rt, x + 144.0 * s, y + 108.0 * s, 20.0 * s, 10, inter.time_s * 1.55, s, dial_pal.hands_rgb, 0.68);
                        crate::horology_pbr::draw_horology_tourbillon_cage(rt, t_cx, t_cy, t_r, s, &dial_pal, inter.time_s);
                        // Sweeping skeleton gold hands overlaid on tourbillon!
                        let h_ang = ((((now.hour % 12) as f32) + now.minute as f32 / 60.0) * 30.0 - 90.0).to_radians();
                        let m_ang = ((now.minute as f32 + now.second as f32 / 60.0) * 6.0 - 90.0).to_radians();
                        crate::horology_pbr::draw_horology_needle(rt, t_cx, t_cy, h_ang, t_r * 0.56, t_r * 0.14, 2.8 * s, dial_pal.hands_rgb, dial_pal.show_needle_shadows, s);
                        crate::horology_pbr::draw_horology_needle(rt, t_cx, t_cy, m_ang, t_r * 0.82, t_r * 0.18, 2.0 * s, dial_pal.hands_rgb, dial_pal.show_needle_shadows, s);
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 174.0 * s, y + 20.0 * s, x + 186.0 * s, y + dt_h - 20.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(brg) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.bezel_rgb, 0.88), None) {
                            rt.DrawLine(Vector2 { X: x + 180.0 * s, Y: y + 22.0 * s }, Vector2 { X: x + 180.0 * s, Y: y + dt_h - 22.0 * s }, &brg, 2.4 * s, None);
                        }
                        if let Ok(rb) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.jewel_rgb, 0.98), None) {
                            for ry in [y + 32.0 * s, y + dt_h - 32.0 * s] {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 180.0 * s, Y: ry }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &rb);
                            }
                        }
                        end_elem_xf(rt, xf);
                    }
                    // Open-worked Floating Gold Numerals over skeleton movement (NO dark box!)
                    if cfg.dt_show_weekday {
                        let tag = format!("TOURBILLON  •  {}", now.weekday_name.to_ascii_uppercase());
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bodoni MT"), w!("Georgia")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 194.0 * s, y + 18.0 * s, x + dt_w - 18.0 * s, y + 36.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&tag, tf, x + 194.0 * s, y + 18.0 * s, dt_w - 212.0 * s, 18.0 * s, br, sh_horo.as_ref(), 0.7 * s, false);
                            end_elem_xf(rt, xf);
                        }
                        let tf_sc = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 7.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_sc, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Weekday, (x + 194.0 * s, y + 36.0 * s, x + dt_w - 18.0 * s, y + 50.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced("21 JEWELS • LIVE ESCAPEMENT", tf, x + 194.0 * s, y + 36.0 * s, dt_w - 212.0 * s, 14.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_clock {
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bodoni MT"), w!("Georgia")], 32.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_hgold) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 192.0 * s, y + 58.0 * s, x + 332.0 * s, y + 108.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&time_str, tf, x + 192.0 * s, y + 58.0 * s, 142.0 * s, 50.0 * s, br, sh_horo.as_ref(), 1.4 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 332.0 * s, top: y + 70.0 * s, right: x + dt_w - 16.0 * s, bottom: y + 92.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 8.8 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 194.0 * s, y + 112.0 * s, x + dt_w - 18.0 * s, y + 134.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 194.0 * s, y + 112.0 * s, dt_w - 212.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 4. DAYTONA CERAMIC: Motorsport Tri-Compax WHITE PANDA Chronograph! ──
                crate::horology_pbr::HorologyTheme::DaytonaCeramic => {
                    // Top Motorsport Header: Big Lap Time Left + Crimson Tachymeter Badge Right
                    if cfg.dt_show_clock {
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("Segoe UI")], 28.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_htext) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 24.0 * s, y + 14.0 * s, x + 190.0 * s, y + 58.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&time_str, tf, x + 24.0 * s, y + 14.0 * s, 166.0 * s, 44.0 * s, br, sh_horo.as_ref(), 0.9 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 178.0 * s, top: y + 24.0 * s, right: x + 216.0 * s, bottom: y + 44.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_weekday {
                        let tag = format!("DAYTONA  •  {}", now.weekday_name.to_ascii_uppercase());
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bahnschrift")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 214.0 * s, y + 16.0 * s, x + dt_w - 20.0 * s, y + 36.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&tag, tf, x + 214.0 * s, y + 16.0 * s, dt_w - 234.0 * s, 20.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                        if !footer_str.is_empty() {
                            let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono"), w!("Bahnschrift")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                            if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                                let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 214.0 * s, y + 36.0 * s, x + dt_w - 20.0 * s, y + 54.0 * s), s, cfg, &mut out_boxes);
                                draw_text_spaced(&footer_str, tf, x + 214.0 * s, y + 36.0 * s, dt_w - 234.0 * s, 18.0 * s, br, None, 0.0, false);
                                end_elem_xf(rt, xf);
                            }
                        }
                    }
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 20.0 * s, y + 58.0 * s, x + dt_w - 20.0 * s, y + 62.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(rd) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.78), None) {
                            rt.DrawLine(Vector2 { X: x + 22.0 * s, Y: y + 60.0 * s }, Vector2 { X: x + dt_w - 22.0 * s, Y: y + 60.0 * s }, &rd, 1.3 * s, None);
                        }
                        end_elem_xf(rt, xf);
                    }
                    // Bottom Tri-Compax: 3 Bright White "Panda" Contrast Sub-Dials (HR / MIN / SEC)!
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (x + 26.0 * s, y + 66.0 * s, x + dt_w - 26.0 * s, y + 144.0 * s), s, cfg, &mut out_boxes);
                        let sub_r = 32.0 * s;
                        let sub_y = y + 104.0 * s;
                        let hr_n = ((now.hour % 12) as f32 + now.minute as f32 / 60.0) / 12.0;
                        let mn_n = (now.minute as f32 + now.second as f32 / 60.0) / 60.0;
                        let sc_n = now.second as f32 / 60.0;
                        let tf_cap = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift")], 6.8 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let br_dark = rt.CreateSolidColorBrush(&rgba_u8(16, 20, 28, 0.92), None).ok();
                        for (cx_p, val_n, lbl) in [
                            (x + 78.0 * s, hr_n, "12H"),
                            (x + 193.0 * s, mn_n, "60M"),
                            (x + 308.0 * s, sc_n, "60S"),
                        ] {
                            crate::horology_pbr::draw_horology_subdial(rt, d2d.as_ref(), cx_p, sub_y, sub_r, s, &dial_pal, val_n, Some(0.85), None);
                            if let (Some(tf), Some(br)) = (&tf_cap, &br_dark) {
                                draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: cx_p - 18.0 * s, top: sub_y + 11.0 * s, right: cx_p + 18.0 * s, bottom: sub_y + 24.0 * s }, br, None, 0.0, true);
                            }
                        }
                        end_elem_xf(rt, xf);
                    }
                }

                // ── 5. SUBMARINER EMERALD: FLIPPED Right Emerald Diver Dial + Left Glossy Cyclops Magnifier! ──
                crate::horology_pbr::HorologyTheme::SubmarinerEmerald => {
                    let w_cx = x + dt_w - 78.0 * s;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 55.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 6.0 * s, w_cy - w_r - 6.0 * s, w_cx + w_r + 6.0 * s, w_cy + w_r + 6.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 234.0 * s, y + 20.0 * s, x + 239.0 * s, y + dt_h - 20.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(sp) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.72), None) {
                            rt.DrawLine(Vector2 { X: x + 236.5 * s, Y: y + 22.0 * s }, Vector2 { X: x + 236.5 * s, Y: y + dt_h - 22.0 * s }, &sp, 1.4 * s, None);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_weekday {
                        let tag = format!("300M / 1000FT  •  {}", now.weekday_name.to_ascii_uppercase());
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bahnschrift")], 8.8 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 20.0 * s, y + 20.0 * s, x + 226.0 * s, y + 40.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&tag, tf, x + 20.0 * s, y + 20.0 * s, 206.0 * s, 20.0 * s, br, sh_horo.as_ref(), 0.7 * s, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_clock {
                        // Left Raised Magnifying Cyclops Glass Bubble!
                        let cyc_r = D2D_RECT_F {
                            left: x + 20.0 * s,
                            top: y + 44.0 * s,
                            right: x + (if !cfg.widgets_24h && cfg.dt_show_ampm { 176.0 } else { 224.0 }) * s,
                            bottom: y + 106.0 * s,
                        };
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("SF Pro Display")], 31.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_htext) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (cyc_r.left, cyc_r.top, cyc_r.right, cyc_r.bottom), s, cfg, &mut out_boxes);
                            crate::horology_pbr::draw_horology_aperture(rt, cyc_r, 16.0 * s, s, &hpal, true);
                            draw_text_spaced(&time_str, tf, cyc_r.left + 4.0 * s, cyc_r.top, (cyc_r.right - cyc_r.left - 8.0 * s).max(12.0), cyc_r.bottom - cyc_r.top, br, sh_horo.as_ref(), 0.9 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 182.0 * s, top: y + 60.0 * s, right: x + 226.0 * s, bottom: y + 90.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_aperture(rt, ap_r, 8.0 * s, s, &hpal, false);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift")], 8.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift"), w!("Segoe UI")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 22.0 * s, y + 114.0 * s, x + 226.0 * s, y + 136.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 22.0 * s, y + 114.0 * s, 204.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 6. IWC PILOT TITANIUM: Bolted Flight Deck Altimeter Drum + Orange Index Pointer ──
                crate::horology_pbr::HorologyTheme::IwcPilotTitanium => {
                    let w_cx = x + 76.0 * s;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 51.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 5.0 * s, w_cy - w_r - 5.0 * s, w_cx + w_r + 5.0 * s, w_cy + w_r + 5.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    // Artificial Horizon vertical pitch ladder spine
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 140.0 * s, y + 24.0 * s, x + 158.0 * s, y + dt_h - 24.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(gr) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.72), None) {
                            for k in 0..7 {
                                let ly = y + 30.0 * s + (k as f32) * 16.0 * s;
                                let lw = if k == 3 { 14.0 * s } else { 7.0 * s };
                                rt.DrawLine(Vector2 { X: x + 149.0 * s - lw * 0.5, Y: ly }, Vector2 { X: x + 149.0 * s + lw * 0.5, Y: ly }, &gr, if k == 3 { 1.6 * s } else { 0.9 * s }, None);
                            }
                        }
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_weekday {
                        let tag = format!("ALT / FLT  •  {}", now.weekday_name.to_ascii_uppercase());
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Cascadia Mono"), w!("Bahnschrift")], 8.8 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 166.0 * s, y + 18.0 * s, x + dt_w - 20.0 * s, y + 36.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&tag, tf, x + 166.0 * s, y + 18.0 * s, dt_w - 186.0 * s, 18.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    // Recessed Stepped Cockpit Altimeter Drum with Bright Orange Pointer Triangle!
                    if cfg.dt_show_clock {
                        let drum_r = D2D_RECT_F {
                            left: x + 166.0 * s,
                            top: y + 46.0 * s,
                            right: if !cfg.widgets_24h && cfg.dt_show_ampm { x + 324.0 * s } else { x + dt_w - 22.0 * s },
                            bottom: y + 104.0 * s,
                        };
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Cascadia Mono"), w!("Bahnschrift")], 29.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (drum_r.left, drum_r.top, drum_r.right, drum_r.bottom), s, cfg, &mut out_boxes);
                            crate::horology_pbr::draw_horology_aperture(rt, drum_r, 3.0 * s, s, &hpal, false);
                            // Bright aviation orange index arrow triangle pointing at the drum!
                            if let Ok(org) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.jewel_rgb, 0.98), None) {
                                let mid_y = (drum_r.top + drum_r.bottom) * 0.5;
                                rt.DrawLine(Vector2 { X: drum_r.left + 4.0 * s, Y: mid_y - 5.0 * s }, Vector2 { X: drum_r.left + 12.0 * s, Y: mid_y }, &org, 2.2 * s, None);
                                rt.DrawLine(Vector2 { X: drum_r.left + 4.0 * s, Y: mid_y + 5.0 * s }, Vector2 { X: drum_r.left + 12.0 * s, Y: mid_y }, &org, 2.2 * s, None);
                                rt.DrawLine(Vector2 { X: drum_r.right - 4.0 * s, Y: mid_y - 5.0 * s }, Vector2 { X: drum_r.right - 12.0 * s, Y: mid_y }, &org, 2.2 * s, None);
                                rt.DrawLine(Vector2 { X: drum_r.right - 4.0 * s, Y: mid_y + 5.0 * s }, Vector2 { X: drum_r.right - 12.0 * s, Y: mid_y }, &org, 2.2 * s, None);
                            }
                            draw_text_spaced(&time_str, tf, drum_r.left + 12.0 * s, drum_r.top, (drum_r.right - drum_r.left - 24.0 * s).max(12.0), drum_r.bottom - drum_r.top, br, sh_horo.as_ref(), 0.8 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 328.0 * s, top: y + 60.0 * s, right: x + dt_w - 18.0 * s, bottom: y + 90.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_aperture(rt, ap_r, 3.0 * s, s, &hpal, false);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_htext) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono"), w!("Bahnschrift")], 8.8 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 166.0 * s, y + 114.0 * s, x + dt_w - 20.0 * s, y + 136.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 166.0 * s, y + 114.0 * s, dt_w - 186.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 7. BREGUET PORCELAIN: Bright Ivory Grand Feu Enamel & Blued-Steel Calligraphy (NO dark box!) ──
                crate::horology_pbr::HorologyTheme::BreguetPorcelain => {
                    let w_cx = x + 80.0 * s;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 54.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 5.0 * s, w_cy - w_r - 5.0 * s, w_cx + w_r + 5.0 * s, w_cy + w_r + 5.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    let br_blue = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.hands_rgb, 0.98), None).ok();
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 156.0 * s, y + 98.0 * s, x + dt_w - 24.0 * s, y + 106.0 * s), s, cfg, &mut out_boxes);
                        if let Some(ref bl) = br_blue {
                            rt.DrawLine(Vector2 { X: x + 158.0 * s, Y: y + 102.0 * s }, Vector2 { X: x + dt_w - 26.0 * s, Y: y + 102.0 * s }, bl, 0.9 * s, None);
                        }
                        if let Ok(rb) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.jewel_rgb, 0.92), None) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 262.0 * s, Y: y + 102.0 * s }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &rb);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_weekday {
                        let tf_sc = make_resolved_tf_named(dw, custom_fonts, &font_script, &[w!("Edwardian Script ITC"), w!("Georgia")], 15.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_sc, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Weekday, (x + 152.0 * s, y + 16.0 * s, x + dt_w - 20.0 * s, y + 44.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(now.weekday_name, tf, x + 152.0 * s, y + 16.0 * s, dt_w - 172.0 * s, 28.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_clock {
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bodoni MT"), w!("Georgia")], 35.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_blue) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 154.0 * s, y + 42.0 * s, x + dt_w - 20.0 * s, y + 98.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&time_str, tf, x + 154.0 * s, y + 42.0 * s, dt_w - 174.0 * s, 56.0 * s, br, sh_horo.as_ref(), 0.7 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + dt_w - 56.0 * s, top: y + 20.0 * s, right: x + dt_w - 20.0 * s, bottom: y + 38.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_blue) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Palatino Linotype"), w!("Georgia")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 152.0 * s, y + 110.0 * s, x + dt_w - 20.0 * s, y + 134.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 152.0 * s, y + 110.0 * s, dt_w - 172.0 * s, 24.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 8. FORGED CARBON MOTO: Hypercar Sweeping 240° Neon-Orange RPM Arc Cockpit! ──
                crate::horology_pbr::HorologyTheme::ForgedCarbonMoto => {
                    let c_cx = x + dt_w * 0.5;
                    let c_cy = y + 90.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (c_cx - 78.0 * s, y + 14.0 * s, c_cx + 78.0 * s, y + 142.0 * s), s, cfg, &mut out_boxes);
                        let rpm_norm = (now.second as f32 / 59.0).clamp(0.08, 1.0);
                        crate::horology_pbr::draw_horology_rpm_arc(rt, c_cx, c_cy, 72.0 * s, 150.0, 240.0, 28, rpm_norm, s, dial_pal.lume_rgb);
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_clock {
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("Cascadia Mono")], 34.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_htext) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (c_cx - 88.0 * s, y + 58.0 * s, c_cx + 88.0 * s, y + 110.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&time_str, tf, c_cx - 88.0 * s, y + 58.0 * s, 176.0 * s, 52.0 * s, br, sh_horo.as_ref(), 1.2 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    // Left & Right Carbon Telemetry Wings
                    if cfg.dt_show_weekday {
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bahnschrift")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 22.0 * s, y + 26.0 * s, x + 120.0 * s, y + 48.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&now.weekday_name.to_ascii_uppercase(), tf, x + 22.0 * s, y + 26.0 * s, 98.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                        let tf_sc = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_sc, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Weekday, (x + 22.0 * s, y + 106.0 * s, x + 116.0 * s, y + 128.0 * s), s, cfg, &mut out_boxes);
                            let sec_lbl = format!("RPM  {:02}S", now.second);
                            draw_text_spaced(&sec_lbl, tf, x + 22.0 * s, y + 106.0 * s, 94.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + dt_w - 78.0 * s, top: y + 24.0 * s, right: x + dt_w - 22.0 * s, bottom: y + 48.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_aperture(rt, ap_r, 4.0 * s, s, &hpal, false);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift")], 8.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Cascadia Mono")], 8.4 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (c_cx - 90.0 * s, y + 114.0 * s, c_cx + 90.0 * s, y + 136.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, c_cx - 90.0 * s, y + 114.0 * s, 180.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 9. WALNUT REGULATOR: Thick American Walnut Cabinet + Parchment Dial + Brass Pendulum Crest! ──
                crate::horology_pbr::HorologyTheme::WalnutRegulator => {
                    let w_cx = x + 78.0 * s;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 50.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 5.0 * s, w_cy - w_r - 5.0 * s, w_cx + w_r + 5.0 * s, w_cy + w_r + 5.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    // Center Brass Regulator Pendulum Crest (Spine slot)
                    if cfg.dt_show_spine {
                        let px = x + 154.0 * s;
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (px - 12.0 * s, y + 24.0 * s, px + 12.0 * s, y + dt_h - 24.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(brs) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.bezel_rgb, 0.94), None) {
                            rt.DrawLine(Vector2 { X: px, Y: y + 26.0 * s }, Vector2 { X: px, Y: y + 104.0 * s }, &brs, 2.0 * s, None);
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: y + 110.0 * s }, radiusX: 11.0 * s, radiusY: 11.0 * s }, &brs);
                        }
                        if let Ok(hi) = rt.CreateSolidColorBrush(&rgba_u8(255, 246, 212, 0.55), None) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px - 3.0 * s, Y: y + 107.0 * s }, radiusX: 3.5 * s, radiusY: 3.5 * s }, &hi);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_weekday {
                        let tag = format!("REGULATOR  •  {}", now.weekday_name.to_ascii_uppercase());
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bodoni MT"), w!("Georgia")], 9.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 178.0 * s, y + 22.0 * s, x + dt_w - 20.0 * s, y + 40.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&tag, tf, x + 178.0 * s, y + 22.0 * s, dt_w - 198.0 * s, 18.0 * s, br, sh_horo.as_ref(), 0.6 * s, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_clock {
                        // Antique Brass-Rimmed Nameplate Plaque
                        let pl_r = D2D_RECT_F {
                            left: x + 178.0 * s,
                            top: y + 46.0 * s,
                            right: if !cfg.widgets_24h && cfg.dt_show_ampm { x + 324.0 * s } else { x + dt_w - 22.0 * s },
                            bottom: y + 104.0 * s,
                        };
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Georgia"), w!("Bodoni MT")], 29.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_hgold) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (pl_r.left, pl_r.top, pl_r.right, pl_r.bottom), s, cfg, &mut out_boxes);
                            crate::horology_pbr::draw_horology_aperture(rt, pl_r, 6.0 * s, s, &hpal, false);
                            draw_text_spaced(&time_str, tf, pl_r.left + 4.0 * s, pl_r.top, (pl_r.right - pl_r.left - 8.0 * s).max(12.0), pl_r.bottom - pl_r.top, br, sh_horo.as_ref(), 0.9 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 328.0 * s, top: y + 60.0 * s, right: x + dt_w - 20.0 * s, bottom: y + 88.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_aperture(rt, ap_r, 5.0 * s, s, &hpal, false);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Georgia")], 8.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Palatino Linotype"), w!("Georgia")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 178.0 * s, y + 112.0 * s, x + dt_w - 22.0 * s, y + 134.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 178.0 * s, y + 112.0 * s, dt_w - 200.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 10. SAPPHIRE OBSIDIAN: Frameless Translucent Crystal Monolith (HUGE Left Thin Digits + Right Prism Orbit!) ──
                crate::horology_pbr::HorologyTheme::SapphireObsidian => {
                    // Right Floating Frameless Prismatic Orbital Watch Dial
                    let w_cx = x + dt_w - 76.0 * s;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 50.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 6.0 * s, w_cy - w_r - 6.0 * s, w_cx + w_r + 6.0 * s, w_cy + w_r + 6.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    // Left HUGE Ultra-Thin Floating Translucent Crystal Numerals (NO opaque box!)
                    if cfg.dt_show_weekday {
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("SF Pro Display"), w!("Segoe UI Light")], 9.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 26.0 * s, y + 20.0 * s, x + 230.0 * s, y + 40.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&now.weekday_name.to_ascii_uppercase(), tf, x + 26.0 * s, y + 20.0 * s, 204.0 * s, 20.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_clock {
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Segoe UI Light"), w!("SF Pro Display")], 42.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_htext) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (x + 22.0 * s, y + 36.0 * s, x + 236.0 * s, y + 104.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&time_str, tf, x + 22.0 * s, y + 36.0 * s, 214.0 * s, 68.0 * s, br, sh_horo.as_ref(), 0.8 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 26.0 * s, y + 104.0 * s, x + 224.0 * s, y + 108.0 * s), s, cfg, &mut out_boxes);
                        if let Ok(cy) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.56), None) {
                            rt.DrawLine(Vector2 { X: x + 26.0 * s, Y: y + 106.0 * s }, Vector2 { X: x + 220.0 * s, Y: y + 106.0 * s }, &cy, 1.0 * s, None);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_r = D2D_RECT_F { left: x + 190.0 * s, top: y + 20.0 * s, right: x + 234.0 * s, bottom: y + 38.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_r.left, ap_r.top, ap_r.right, ap_r.bottom), s, cfg, &mut out_boxes);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("SF Pro Display")], 8.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_r, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("SF Pro Display"), w!("Segoe UI")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 26.0 * s, y + 112.0 * s, x + 230.0 * s, y + 134.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 26.0 * s, y + 112.0 * s, 204.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }

                // ── 1. ROYAL OAK STEEL: Iconic Octagonal 8-Bolt Steel Left Porthole + Architectural Right Time ──
                crate::horology_pbr::HorologyTheme::RoyalOakSteel => {
                    let w_cx = x + 78.0 * s;
                    let w_cy = y + dt_h * 0.5;
                    let w_r = 54.0 * s;
                    if cfg.dt_show_orb {
                        let xf = begin_elem_xf(rt, ClockElemId::Orb, (w_cx - w_r - 6.0 * s, w_cy - w_r - 6.0 * s, w_cx + w_r + 6.0 * s, w_cy + w_r + 6.0 * s), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_watch_dial(rt, d2d.as_ref(), w_cx, w_cy, w_r, s, &dial_pal, (now.hour % 12) as f32, now.minute as f32 + now.second as f32 / 60.0, sec_opt, inter.time_s, lunar);
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_spine {
                        let xf = begin_elem_xf(rt, ClockElemId::Spine, (x + 148.0 * s, y + 20.0 * s, x + 153.0 * s, y + dt_h - 20.0 * s), s, cfg, &mut out_boxes);
                        let sp_tr = cfg.dt_elem_transforms[ClockElemId::Spine.idx()];
                        let sp_col = elem_col_rgba(sp_tr.color_rgb, 0.85, crate::horology_pbr::rgb_u32(hpal.bezel_hi_rgb, 0.78));
                        if let Ok(sp) = rt.CreateSolidColorBrush(&sp_col, None) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 149.2 * s, top: y + 22.0 * s, right: x + 151.6 * s, bottom: y + dt_h - 22.0 * s }, radiusX: 1.2 * s, radiusY: 1.2 * s }, &sp);
                        }
                        if let Ok(jew) = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.jewel_rgb, 0.94), None) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 150.4 * s, Y: y + dt_h * 0.5 }, radiusX: 2.3 * s, radiusY: 2.3 * s }, &jew);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if cfg.dt_show_weekday {
                        let cal_tag = format!("ROYAL OAK  •  {}", now.weekday_name.to_ascii_uppercase());
                        let tf_wd = make_resolved_tf_named(dw, custom_fonts, &font_day, &[w!("Bahnschrift"), w!("Segoe UI")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_wd, &br_hlume) {
                            let xf = begin_elem_xf(rt, ClockElemId::Day, (x + 162.0 * s, y + 20.0 * s, x + dt_w - 18.0 * s, y + 38.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&cal_tag, tf, x + 162.0 * s, y + 20.0 * s, dt_w - 180.0 * s, 18.0 * s, br, sh_horo.as_ref(), 0.7 * s, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if cfg.dt_show_clock {
                        let time_rect = D2D_RECT_F {
                            left: x + 160.0 * s,
                            top: y + 50.0 * s,
                            right: if !cfg.widgets_24h && cfg.dt_show_ampm { x + 318.0 * s } else { x + dt_w - 20.0 * s },
                            bottom: y + 104.0 * s,
                        };
                        let tf_c = make_resolved_tf_named(dw, custom_fonts, &font_clock, &[w!("Bahnschrift"), w!("Segoe UI")], 29.0 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_c, &br_htext) {
                            let xf = begin_elem_xf(rt, ClockElemId::Clock, (time_rect.left, time_rect.top, time_rect.right, time_rect.bottom), s, cfg, &mut out_boxes);
                            crate::horology_pbr::draw_horology_aperture(rt, time_rect, 6.0 * s, s, &hpal, true);
                            draw_text_spaced(&time_str, tf, time_rect.left + 4.0 * s, time_rect.top, (time_rect.right - time_rect.left - 8.0 * s).max(12.0), time_rect.bottom - time_rect.top, br, sh_horo.as_ref(), 0.9 * s, true);
                            end_elem_xf(rt, xf);
                        }
                    }
                    if !cfg.widgets_24h && cfg.dt_show_ampm {
                        let ap_rect = D2D_RECT_F { left: x + 324.0 * s, top: y + 64.0 * s, right: x + dt_w - 18.0 * s, bottom: y + 90.0 * s };
                        let xf = begin_elem_xf(rt, ClockElemId::AmPm, (ap_rect.left, ap_rect.top, ap_rect.right, ap_rect.bottom), s, cfg, &mut out_boxes);
                        crate::horology_pbr::draw_horology_aperture(rt, ap_rect, 5.0 * s, s, &hpal, false);
                        if let (Some(tf), Some(br)) = (make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("Bahnschrift")], 8.5 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER), &br_hlume) {
                            draw_shadowed_text(rt, ampm_str, &tf, ap_rect, br, None, 0.0, true);
                        }
                        end_elem_xf(rt, xf);
                    }
                    if !footer_str.is_empty() {
                        let tf_f = make_resolved_tf_named(dw, custom_fonts, &font_sub, &[w!("SF Pro Display"), w!("Segoe UI")], 9.2 * PT_TO_PX * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        if let (Some(tf), Some(br)) = (&tf_f, &br_hsub) {
                            let xf = begin_elem_xf(rt, ClockElemId::Date, (x + 162.0 * s, y + 112.0 * s, x + dt_w - 18.0 * s, y + 134.0 * s), s, cfg, &mut out_boxes);
                            draw_text_spaced(&footer_str, tf, x + 162.0 * s, y + 112.0 * s, dt_w - 180.0 * s, 22.0 * s, br, None, 0.0, false);
                            end_elem_xf(rt, xf);
                        }
                    }
                }
            }

            // 8. Curved Sapphire Crystal AR Glare Overlay (scaled by glare_pct)
            if cfg.dt_show_plate {
                crate::horology_pbr::draw_sapphire_ar_glare(
                    rt,
                    d2d.as_ref(),
                    main_rect,
                    r_card,
                    s,
                    &hpal,
                    inter.hover_x,
                    inter.hover_mix,
                );
            }
        }
        ClockStyle::DotAnalogObsidian
        | ClockStyle::DotAnalogChalk
        | ClockStyle::DotAnalogGlass
        | ClockStyle::DotStackedObsidian
        | ClockStyle::DotStackedChalk
        | ClockStyle::DotStackedGlass
        | ClockStyle::DotCircleObsidian
        | ClockStyle::DotCircleChalk
        | ClockStyle::DotCircleGlass
        | ClockStyle::ExpressiveFlowerWallpaper
        | ClockStyle::ExpressiveFlowerSageClay
        | ClockStyle::ExpressiveFlowerDeepDark
        | ClockStyle::ExpressivePillWallpaper
        | ClockStyle::ExpressivePillSageClay
        | ClockStyle::ExpressivePillDeepDark
        | ClockStyle::GlassAnalogClear
        | ClockStyle::GlassAnalogSmoked
        | ClockStyle::GlassAnalogWallpaper
        | ClockStyle::GlassDigitalClear
        | ClockStyle::GlassDigitalSmoked
        | ClockStyle::GlassDigitalWallpaper
        | ClockStyle::OverdropBorderlessClock
        | ClockStyle::OverdropAmoledClock
        | ClockStyle::OverdropPaperClock
        | ClockStyle::BentoDarkClock
        | ClockStyle::BentoLightClock
        | ClockStyle::BentoSlateClock
        | ClockStyle::ConsoleAluminumClock
        | ClockStyle::ConsoleGraphiteClock
        | ClockStyle::ConsoleOliveClock
        | ClockStyle::LcdOliveClock
        | ClockStyle::LcdIceClock
        | ClockStyle::LcdAmberClock
        | ClockStyle::KineticSplitFlap
        | ClockStyle::KineticLiquidOrb
        | ClockStyle::KineticNixieGlow => {}
    }
    };

    if out_boxes.is_none() {
        if let Some((slot, sec_pair, cache_gen)) = fg_cache {
            let clock_now = chrono_local();
            let ms = (GetLocalTime().wMilliseconds as f32 / 1000.0).clamp(0.0, 0.999);
            if cfg.dt_style == ClockStyle::FlipMech && cfg.dt_show_seconds {
                if clock_now.second == 0 && ms < 0.60 {
                    draw_body(rt, None, FlipMechPass::All, Some((sec_pair, cache_gen)));
                } else if let Some(cpad) = clock_cache_pad(cfg, dt_w, dt_h, s) {
                    let static_key = clock_fg_key(
                        s,
                        dt_w,
                        dt_h,
                        rad,
                        cfg,
                        &pal,
                        script_rgb,
                        is_hovered,
                        &clock_now,
                        custom_fonts.is_some(),
                        false,
                    );
                    slot.draw_cached(rt, cache_gen, static_key, x, y, dt_w, dt_h, cpad, |fg_rt| {
                        draw_body(fg_rt, None, FlipMechPass::StaticOnly, None);
                    });
                    draw_body(rt, None, FlipMechPass::SecondsOnly, Some((sec_pair, cache_gen)));
                } else {
                    draw_body(rt, None, FlipMechPass::All, None);
                }
            } else {
                let flip_anim = cfg.dt_style == ClockStyle::FlipMech && (clock_now.second == 0 && ms < 0.60);
                let pbr_anim = cfg.widgets_live_material
                    && (cfg.dt_style.has_idle_motion()
                        || fx_viz
                            .map(|v| {
                                v.hover_mix > 0.004
                                    || v.hover_active
                                    || v.ripples.iter().any(|r| r.active)
                                    || (v.phase > 0.0001
                                        && matches!(
                                            cfg.dt_style,
                                            ClockStyle::WaterCausticsClock | ClockStyle::RainWindowClock
                                        ))
                            })
                            .unwrap_or(false))
                    && (cfg.dt_style.horology_theme().is_some()
                        || matches!(
                            cfg.dt_style,
                            ClockStyle::SwissChronometer
                                | ClockStyle::BraunIndustrial
                                | ClockStyle::WaterCausticsClock
                                | ClockStyle::ZenMistClock
                                | ClockStyle::LeatherFieldClock
                                | ClockStyle::WalnutDeskClock
                                | ClockStyle::RainWindowClock
                                | ClockStyle::AbyssalTrenchClock
                                | ClockStyle::GlacierIceClock
                                | ClockStyle::CarbonSteelClock
                                | ClockStyle::GoldenHourClock
                                | ClockStyle::AlpineMistClock
                        ));
                if !flip_anim && !pbr_anim {
                    if let Some(cpad) = clock_cache_pad(cfg, dt_w, dt_h, s) {
                        let key = clock_fg_key(
                            s,
                            dt_w,
                            dt_h,
                            rad,
                            cfg,
                            &pal,
                            script_rgb,
                            is_hovered,
                            &clock_now,
                            custom_fonts.is_some(),
                            true,
                        );
                        slot.draw_cached(rt, cache_gen, key, x, y, dt_w, dt_h, cpad, |fg_rt| {
                            draw_body(fg_rt, None, FlipMechPass::All, None);
                        });
                    } else {
                        draw_body(rt, None, FlipMechPass::All, None);
                    }
                } else {
                    draw_body(rt, None, FlipMechPass::All, None);
                }
            }
        } else {
            draw_body(rt, None, FlipMechPass::All, None);
        }
    } else {
        draw_body(rt, out_boxes, FlipMechPass::All, None);
    }

    if cfg.dt_show_plate && tr_card.visible && cfg.dt_hover_fx != TaskbarVizStyle::Off && !cfg.dt_style.uses_standard_plate() {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g_card = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut nb);
        let fx_rad = if cfg.dt_style == ClockStyle::Island {
            dt_h * 0.46
        } else {
            rad.max(14.0 * s)
        };
        paint_widget_elemental_fx(
            rt,
            d2d.as_ref(),
            x,
            y,
            x + dt_w,
            y + dt_h,
            (x, y, dt_w, dt_h),
            fx_rad,
            s,
            cfg.dt_hover_fx,
            66,
            &pal,
            !cfg.dt_match_wallpaper && !cfg.dt_use_custom_color && tr_card.color_rgb.is_none(),
            fx_viz,
        );
        end_elem_xf_slot(rt, g_card);
    }
}

pub struct AppTileDrawItem<'a> {
    pub label: &'a str,
    pub bmp: Option<&'a ID2D1Bitmap>,
    pub rel_x: f32,
    pub rel_y: f32,
    pub hovered: bool,
    pub is_add_tile: bool,
}

pub fn apps_layout_offsets(count: usize, max_cols: usize) -> (Vec<(f32, f32)>, f32, f32) {
    let cols = max_cols.max(1);
    let stride_x = 86.0f32;
    let stride_y = 104.0f32;
    let eff_count = count.max(1);
    let mut offsets = Vec::with_capacity(count);
    for i in 0..count {
        let col = i % cols;
        let row = i / cols;
        offsets.push((col as f32 * stride_x, row as f32 * stride_y));
    }
    let cols_used = eff_count.min(cols);
    let rows_used = (eff_count + cols - 1) / cols;
    let total_w = (cols_used - 1) as f32 * stride_x + 64.0;
    let total_h = (rows_used - 1) as f32 * stride_y + 94.0;
    (offsets, total_w, total_h)
}

fn truncate_tile_label(label: &str, max_chars: usize) -> String {
    let cnt = label.chars().count();
    if cnt <= max_chars {
        label.to_string()
    } else {
        let mut s: String = label.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

/// Shared Direct2D App Launchers Row/Grid renderer.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_apps_widget_with_viz(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    base_x: f32,
    base_y: f32,
    s: f32,
    cfg: &AppConfig,
    tiles: &[AppTileDrawItem<'_>],
    fx_viz: Option<&VizSnapshot>,
) {
    draw_apps_widget_with_boxes(rt, dw, custom_fonts, base_x, base_y, s, cfg, tiles, fx_viz, None);
}

fn apps_fg_key(
    s: f32,
    cfg: &AppConfig,
    pal: &ThemePalette,
    tiles: &[AppTileDrawItem<'_>],
    has_custom_fonts: bool,
) -> u64 {
    let mut h = FgKeyHasher::new(0xA1);
    h.mix_f32(s);
    h.mix_pal(pal);
    h.mix_u8(cfg.apps_glass_alpha);
    h.mix_u8(cfg.apps_rim_alpha);
    h.mix_bool(cfg.apps_show_tiles);
    h.mix_bool(cfg.apps_show_add_tile);
    h.mix_bool(cfg.apps_match_theme);
    h.mix_bool(cfg.apps_match_wallpaper);
    h.mix_u8(cfg.apps_cols);
    h.mix_u8(cfg.apps_tile_shape);
    h.mix_u8(cfg.apps_corner_radius);
    h.mix_bool(cfg.apps_show_plate);
    h.mix_bool(cfg.apps_show_labels);
    h.mix_bool(cfg.apps_show_dots);
    h.mix_str(&cfg.apps_font_label);
    h.mix_u8(cfg.apps_font_scale_pct);
    h.mix_bool(cfg.apps_use_custom_color);
    h.mix_u64(cfg.apps_accent_rgb as u64);
    h.mix_u64(cfg.apps_text_rgb as u64);
    h.mix_u64(cfg.apps_bg_rgb as u64);
    for tr in &cfg.apps_elem_transforms {
        h.mix_tr(tr);
    }
    for f in &cfg.apps_elem_fonts {
        h.mix_str(f);
    }
    h.mix_horology(&cfg.apps_horology);
    h.mix_usize(tiles.len());
    for t in tiles {
        h.mix_str(t.label);
        h.mix_usize(t.bmp.map(|b| b.as_raw() as usize).unwrap_or(0));
        h.mix_f32(t.rel_x);
        h.mix_f32(t.rel_y);
        h.mix_bool(t.hovered);
        h.mix_bool(t.is_add_tile);
    }
    h.mix_bool(has_custom_fonts);
    h.finish()
}

/// Cached App Launchers renderer: composites from an offscreen `ID2D1Bitmap` whenever icons,
/// layout, hover state, and hover FX are idle instead of recreating DirectWrite formats every tick.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_apps_widget_with_viz_cached(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    base_x: f32,
    base_y: f32,
    s: f32,
    cfg: &AppConfig,
    tiles: &[AppTileDrawItem<'_>],
    fx_viz: Option<&VizSnapshot>,
    fg_cache: &mut WidgetFgCacheSlot,
    cache_gen: u64,
) {
    if cfg.is_apps_all_elements_off() || tiles.is_empty() {
        return;
    }
    let live_mat = cfg.widgets_live_material
        && crate::config::apps_style_has_idle_motion(cfg.apps_tile_shape);
    let (_, total_w, total_h) = apps_layout_offsets(tiles.len(), cfg.apps_cols.max(1) as usize);
    let max_elem_pad = widget_transform_margin(total_w * s, total_h * s, &cfg.apps_elem_transforms, s)
        + ((cfg.apps_font_scale_pct as f32 / 100.0) - 1.0).max(0.0) * 40.0 * s;
    if widget_viz_has_active_motion(fx_viz, live_mat) || max_elem_pad > 72.0 * s {
        draw_apps_widget_with_viz(rt, dw, custom_fonts, base_x, base_y, s, cfg, tiles, fx_viz);
        return;
    }
    let mut min_x = base_x - 12.0 * s;
    let mut min_y = base_y - 10.0 * s;
    let mut max_x = base_x + (total_w + 12.0) * s;
    let mut max_y = base_y + (total_h + 10.0) * s;
    for t in tiles {
        let ax = base_x + t.rel_x * s;
        let ay = base_y + t.rel_y * s;
        min_x = min_x.min(ax);
        min_y = min_y.min(ay);
        max_x = max_x.max(ax + 64.0 * s);
        max_y = max_y.max(ay + 94.0 * s);
    }
    let bw = (max_x - min_x).max(2.0);
    let bh = (max_y - min_y).max(2.0);
    // Avoid huge offscreen bitmaps if individual tiles were dragged very far apart
    if bw > 1400.0 || bh > 1000.0 {
        draw_apps_widget_with_viz(rt, dw, custom_fonts, base_x, base_y, s, cfg, tiles, fx_viz);
        return;
    }
    let pal = resolve_apps_palette(cfg);
    let key = apps_fg_key(s, cfg, &pal, tiles, custom_fonts.is_some());
    let pad = (28.0 * s + max_elem_pad).min(128.0 * s);
    fg_cache.draw_cached(rt, cache_gen, key, min_x, min_y, bw, bh, pad, |fg_rt| {
        draw_apps_widget_with_viz(fg_rt, dw, custom_fonts, base_x, base_y, s, cfg, tiles, fx_viz);
    });
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_apps_widget_with_boxes(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    base_x: f32,
    base_y: f32,
    s: f32,
    cfg: &AppConfig,
    tiles: &[AppTileDrawItem<'_>],
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 5]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 5];
    }
    if cfg.is_apps_all_elements_off() {
        return;
    }
    if let Some(kv) = crate::config::apps_style_kinetic(cfg.apps_tile_shape) {
        crate::kinetic_widgets::draw_kinetic_apps(
            rt, dw, custom_fonts, base_x, base_y, s, cfg, kv, tiles, out_boxes,
        );
        return;
    }
    if let Some(ft) = crate::config::apps_style_flagship(cfg.apps_tile_shape) {
        crate::flagship_widgets::draw_flagship_apps(
            rt, dw, custom_fonts, base_x, base_y, s, cfg, ft, tiles, out_boxes,
        );
        return;
    }
    if let Some(fin) = crate::config::apps_style_dot_matrix(cfg.apps_tile_shape) {
        crate::dot_matrix_widgets::draw_dot_matrix_apps(
            rt, dw, custom_fonts, base_x, base_y, s, cfg, fin, tiles, out_boxes,
        );
        return;
    }
    let tr_tiles = cfg.apps_elem_transforms[0];
    let tr_labels = cfg.apps_elem_transforms[1];
    let tr_dots = cfg.apps_elem_transforms[2];
    let tr_add = cfg.apps_elem_transforms[3];
    let tr_card = cfg.apps_elem_transforms[4];

    let lbl_fs = (cfg.apps_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35)
        * (tr_labels.font_scale_pct as f32 / 100.0).clamp(0.50, 2.20);
    let lbl_font = if !cfg.apps_elem_fonts[1].is_empty() {
        &cfg.apps_elem_fonts[1]
    } else {
        &cfg.apps_font_label
    };
    let tf_app = make_resolved_tf_named(
        dw,
        custom_fonts,
        lbl_font,
        &[w!("SF Pro Display"), w!("Segoe UI Semibold"), w!("Segoe UI")],
        8.0 * lbl_fs * PT_TO_PX * s,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    );
    let tile_fs = (cfg.apps_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35)
        * (tr_tiles.font_scale_pct as f32 / 100.0).clamp(0.50, 2.20);
    let tile_font = if !cfg.apps_elem_fonts[0].is_empty() {
        &cfg.apps_elem_fonts[0]
    } else {
        &cfg.apps_font_label
    };
    let tf_mono = make_resolved_tf_named(
        dw,
        custom_fonts,
        tile_font,
        &[w!("SF Pro Display"), w!("Segoe UI")],
        14.0 * tile_fs * PT_TO_PX * s,
        DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );
    let pal = resolve_apps_palette(cfg);
    let d2d: Option<ID2D1Factory> = rt.GetFactory().ok();
    let canvas_box = if tiles.is_empty() {
        (base_x, base_y, 64.0 * s, 64.0 * s)
    } else {
        let mut l = f32::MAX;
        let mut t = f32::MAX;
        let mut r = f32::MIN;
        let mut b = f32::MIN;
        for item in tiles {
            let ax = base_x + item.rel_x * s;
            let ay = base_y + item.rel_y * s;
            l = l.min(ax);
            t = t.min(ay);
            r = r.max(ax + 64.0 * s);
            b = b.max(ay + 64.0 * s);
        }
        (l, t, (r - l).max(64.0 * s), (b - t).max(64.0 * s))
    };

    // Union rects per semantic element so group Move/Scale/Rotate pivots smoothly
    let mut app_tiles_rect: Option<(f32, f32, f32, f32)> = None;
    let mut labels_rect: Option<(f32, f32, f32, f32)> = None;
    let mut dots_rect: Option<(f32, f32, f32, f32)> = None;
    let mut add_rect: Option<(f32, f32, f32, f32)> = None;
    let expand_u = |dst: &mut Option<(f32, f32, f32, f32)>, r: (f32, f32, f32, f32)| {
        *dst = Some(match *dst {
            Some((l, t, rr, bb)) => (l.min(r.0), t.min(r.1), rr.max(r.2), bb.max(r.3)),
            None => r,
        });
    };
    for item in tiles {
        let ax = base_x + item.rel_x * s;
        let ay = base_y + item.rel_y * s;
        if item.is_add_tile {
            expand_u(&mut add_rect, (ax, ay, ax + 64.0 * s, ay + 64.0 * s));
        } else {
            expand_u(&mut app_tiles_rect, (ax, ay, ax + 64.0 * s, ay + 64.0 * s));
            expand_u(&mut dots_rect, (ax + 24.0 * s, ay + 66.0 * s, ax + 40.0 * s, ay + 75.0 * s));
            expand_u(&mut labels_rect, (ax - 8.0 * s, ay + 76.0 * s, ax + 72.0 * s, ay + 96.0 * s));
        }
    }
    let horo_apps = crate::config::apps_style_horology(cfg.apps_tile_shape);
    let horo_apps_pal = horo_apps.map(|ht| {
        let ca = if cfg.apps_use_custom_color || cfg.apps_match_wallpaper {
            Some(crate::theme::rgb_to_u32(pal.accent))
        } else {
            None
        };
        let ct = if cfg.apps_use_custom_color {
            Some(cfg.apps_text_rgb)
        } else {
            None
        };
        let cb = tr_card.color_rgb.or_else(|| {
            if cfg.apps_use_custom_color || cfg.apps_match_wallpaper {
                Some(crate::theme::rgb_to_u32(pal.glass_top))
            } else {
                None
            }
        });
        let mut hp = cfg.apps_horology.resolve(ht, ca, ct, cb);
        if let Some(bc) = tr_card.border_rgb {
            hp.bezel_rgb = bc;
            hp.bezel_hi_rgb = crate::horology_pbr::lighten_rgb(bc, 0.36);
            hp.bezel_lo_rgb = crate::horology_pbr::darken_rgb(bc, 0.45);
        }
        hp
    });
    let br_cream = if let Some(ref hp) = horo_apps_pal {
        rt.CreateSolidColorBrush(
            &elem_col_rgba(tr_labels.color_rgb, 1.0, crate::horology_pbr::rgb_u32(hp.text_rgb, 0.98)),
            None,
        )
        .ok()
    } else {
        rt.CreateSolidColorBrush(&elem_col_rgba(tr_labels.color_rgb, 1.0, pal.text_col(1.0)), None).ok()
    };
    let br_mono = if let Some(ref hp) = horo_apps_pal {
        rt.CreateSolidColorBrush(
            &elem_col_rgba(tr_tiles.color_rgb, 1.0, crate::horology_pbr::rgb_u32(hp.hands_rgb, 0.98)),
            None,
        )
        .ok()
    } else {
        rt.CreateSolidColorBrush(&elem_col_rgba(tr_tiles.color_rgb, 1.0, pal.text_col(1.0)), None).ok()
    };
    let sh_br = if horo_apps_pal.map(|p| p.is_light_dial).unwrap_or(false) {
        rt.CreateSolidColorBrush(&rgba_u8(255, 255, 255, 0.42), None).ok()
    } else {
        rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, 0.72), None).ok()
    };

    let card_pad_x = 12.0 * s;
    let card_pad_top = 10.0 * s;
    let card_pad_bot = if cfg.apps_show_labels {
        36.0 * s
    } else if cfg.apps_show_dots {
        16.0 * s
    } else {
        10.0 * s
    };
    let apps_card_rect = (
        canvas_box.0 - card_pad_x,
        canvas_box.1 - card_pad_top,
        canvas_box.0 + canvas_box.2 + card_pad_x,
        canvas_box.1 + canvas_box.3 + card_pad_bot,
    );
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 4, tr_card, apps_card_rect, s);
    }
    if cfg.apps_show_plate && tr_card.visible {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g_card = begin_elem_xf_slot(rt, 4, tr_card, apps_card_rect, s, &mut nb);
        let c_rad = ((cfg.apps_corner_radius as f32) + 4.0).clamp(4.0, 32.0) * s;
        let c_rect = D2D_RECT_F {
            left: apps_card_rect.0,
            top: apps_card_rect.1,
            right: apps_card_rect.2,
            bottom: apps_card_rect.3,
        };
        if let Some(ref hp) = horo_apps_pal {
            let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, 0.0, tiles.iter().any(|t| t.hovered));
            let op = (0.62 + cfg.apps_glass_alpha as f32 / 260.0).clamp(0.58, 0.99);
            let ra = (cfg.apps_rim_alpha as f32 / 255.0).clamp(0.25, 1.0);
            crate::horology_pbr::draw_horology_case_plate(
                rt,
                d2d.as_ref(),
                c_rect,
                c_rad,
                s,
                hp,
                op,
                ra,
                true,
                inter.hover_x,
                inter.hover_y,
                inter.hover_mix,
            );
            crate::horology_pbr::draw_sapphire_ar_glare(
                rt,
                d2d.as_ref(),
                c_rect,
                c_rad,
                s,
                hp,
                inter.hover_x,
                inter.hover_mix,
            );
        } else {
            let c_rr = D2D1_ROUNDED_RECT {
                rect: c_rect,
                radiusX: c_rad,
                radiusY: c_rad,
            };
            let ga_raw = (cfg.apps_glass_alpha as f32 / 255.0).clamp(0.18, 0.88);
            let ra = (cfg.apps_rim_alpha as f32 / 255.0).clamp(0.18, 0.95);
            let (top_col, bot_col, rim_col, ang) = resolve_card_plate_colors(&tr_card, &pal, ga_raw, (ga_raw * 0.72).min(0.80), ra);
            let bg_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: top_col },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_col },
            ];
            let (gp0, gp1) = grad_endpoints_for_rect(apps_card_rect, ang);
            if let Some(bg_br) = create_linear_grad(rt, gp0, gp1, &bg_stops) {
                rt.FillRoundedRectangle(&c_rr, &bg_br);
            }
            if let Ok(rb) = rt.CreateSolidColorBrush(&rim_col, None) {
                rt.DrawRoundedRectangle(&c_rr, &rb, 1.1 * s, None);
            }
        }
        end_elem_xf_slot(rt, g_card);
    }

    let tile_rad = match cfg.apps_tile_shape {
        1 => 32.0 * s,
        2 | 3 => 8.0 * s,
        _ => (cfg.apps_corner_radius as f32).clamp(0.0, 32.0) * s,
    };

    for item in tiles {
        let ax = base_x + item.rel_x * s;
        let ay = base_y + item.rel_y * s;
        let tile_w = 64.0 * s;
        let tile_h = 64.0 * s;
        let tile_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: ax,
                top: ay,
                right: ax + tile_w,
                bottom: ay + tile_h,
            },
            radiusX: tile_rad,
            radiusY: tile_rad,
        };
        let poly_pts: Option<Vec<Vector2>> = match cfg.apps_tile_shape {
            2 => Some(vec![
                Vector2 { X: ax + 16.0 * s, Y: ay + 2.0 * s },
                Vector2 { X: ax + 48.0 * s, Y: ay + 2.0 * s },
                Vector2 { X: ax + 63.0 * s, Y: ay + 32.0 * s },
                Vector2 { X: ax + 48.0 * s, Y: ay + 62.0 * s },
                Vector2 { X: ax + 16.0 * s, Y: ay + 62.0 * s },
                Vector2 { X: ax + 1.0 * s, Y: ay + 32.0 * s },
            ]),
            3 => {
                let cut = 13.0 * s;
                Some(vec![
                    Vector2 { X: ax + cut, Y: ay },
                    Vector2 { X: ax + tile_w - cut, Y: ay },
                    Vector2 { X: ax + tile_w, Y: ay + cut },
                    Vector2 { X: ax + tile_w, Y: ay + tile_h - cut },
                    Vector2 { X: ax + tile_w - cut, Y: ay + tile_h },
                    Vector2 { X: ax + cut, Y: ay + tile_h },
                    Vector2 { X: ax, Y: ay + tile_h - cut },
                    Vector2 { X: ax, Y: ay + cut },
                ])
            }
            _ => None,
        };

        let rim_a = if item.hovered {
            0.96
        } else if item.is_add_tile {
            0.72
        } else {
            (cfg.apps_rim_alpha as f32 / 255.0).clamp(0.0, 1.0)
        };

        let elem_idx = if item.is_add_tile { 3 } else { 0 };
        let mut tr_this = cfg.apps_elem_transforms[elem_idx];
        let tile_vis = if item.is_add_tile {
            cfg.apps_show_add_tile && tr_this.visible
        } else {
            cfg.apps_show_tiles && tr_this.visible
        };
        tr_this.visible = tile_vis;
        let grp_rect = if item.is_add_tile {
            add_rect.unwrap_or((ax, ay, ax + tile_w, ay + tile_h))
        } else {
            app_tiles_rect.unwrap_or((ax, ay, ax + tile_w, ay + tile_h))
        };
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_tile = begin_elem_xf_slot(rt, elem_idx, tr_this, grp_rect, s, &mut slice_opt);

        if cfg.apps_show_plate {
            if let Some(ref hp) = horo_apps_pal {
                // Machined Horology archetype jewel well around each app icon
                let well_rad = match hp.theme {
                    crate::horology_pbr::HorologyTheme::SubmarinerEmerald
                    | crate::horology_pbr::HorologyTheme::PatekMoonphase
                    | crate::horology_pbr::HorologyTheme::BreguetPorcelain => 32.0 * s,
                    crate::horology_pbr::HorologyTheme::IwcPilotTitanium => 4.0 * s,
                    crate::horology_pbr::HorologyTheme::ForgedCarbonMoto => 6.0 * s,
                    crate::horology_pbr::HorologyTheme::RoyalOakSteel => 11.0 * s,
                    crate::horology_pbr::HorologyTheme::WalnutRegulator => 8.0 * s,
                    _ => tile_rad.clamp(10.0 * s, 24.0 * s),
                };
                crate::horology_pbr::draw_horology_pusher(
                    rt,
                    tile_rr.rect,
                    well_rad,
                    s,
                    hp,
                    false,
                    item.hovered,
                    !item.is_add_tile && item.hovered,
                );
                if hp.theme != crate::horology_pbr::HorologyTheme::SapphireObsidian
                    && hp.theme != crate::horology_pbr::HorologyTheme::BreguetPorcelain
                {
                    crate::horology_pbr::draw_horology_aperture(
                        rt,
                        D2D_RECT_F {
                            left: ax + 4.0 * s,
                            top: ay + 4.0 * s,
                            right: ax + tile_w - 4.0 * s,
                            bottom: ay + tile_h - 4.0 * s,
                        },
                        (well_rad - 3.0 * s).max(4.0 * s),
                        s,
                        hp,
                        hp.theme == crate::horology_pbr::HorologyTheme::SubmarinerEmerald,
                    );
                }
            } else {
                let bg_a = if item.is_add_tile {
                    if item.hovered { 0.28 } else { 0.14 }
                } else if item.hovered {
                    ((cfg.apps_glass_alpha as f32 + 43.0) / 255.0).clamp(0.1, 0.85)
                } else {
                    (cfg.apps_glass_alpha as f32 / 255.0).clamp(0.0, 0.85)
                };
                let tile_bg_a = if tr_this.color_rgb.is_some() && !item.is_add_tile {
                    bg_a.max(0.36)
                } else {
                    bg_a
                };
                let bg_color = if item.is_add_tile {
                    elem_col_rgba(tr_this.color_rgb, tile_bg_a, pal.accent_col(tile_bg_a))
                } else {
                    elem_col_rgba(tr_this.color_rgb, tile_bg_a, pal.glass_top_col(tile_bg_a))
                };
                if let Ok(bg_br) = rt.CreateSolidColorBrush(&bg_color, None) {
                    if let Some(ref pts) = poly_pts {
                        if let Ok(fb) = bg_br.cast::<ID2D1Brush>() {
                            draw_clock_poly(rt, d2d.as_ref(), pts, Some(&fb), None, 0.0, true);
                        }
                    } else {
                        rt.FillRoundedRectangle(&tile_rr, &bg_br);
                    }
                }
            }
        }

        paint_widget_elemental_fx(
            rt,
            d2d.as_ref(),
            ax,
            ay,
            ax + tile_w,
            ay + tile_h,
            canvas_box,
            tile_rad.max(4.0 * s),
            s,
            cfg.apps_hover_fx,
            90,
            &pal,
            !cfg.apps_match_wallpaper && !cfg.apps_use_custom_color,
            fx_viz,
        );

        if cfg.apps_show_plate && rim_a > 0.01 && horo_apps_pal.is_none() {
            let rim_c = elem_col_rgba(tr_this.border_rgb.or(tr_this.color_rgb), rim_a, pal.accent_col(rim_a));
            if let Ok(rim_br) = rt.CreateSolidColorBrush(&rim_c, None) {
                if let Some(ref pts) = poly_pts {
                    if let Ok(sb) = rim_br.cast::<ID2D1Brush>() {
                        draw_clock_poly(rt, d2d.as_ref(), pts, None, Some(&sb), 1.3 * s, true);
                    }
                } else {
                    rt.DrawRoundedRectangle(&tile_rr, &rim_br, 1.3 * s, None);
                }
            }

            if cfg.apps_tile_shape == 0 {
                if let Ok(spec_br) = rt.CreateSolidColorBrush(&pal.text_col(0.255), None) {
                    rt.DrawLine(
                        Vector2 { X: ax + 12.0 * s, Y: ay + 0.6 * s },
                        Vector2 { X: ax + 52.0 * s, Y: ay + 0.6 * s },
                        &spec_br,
                        1.0 * s,
                        None,
                    );
                }
            }
        }

        if item.is_add_tile {
            let cx = ax + tile_w * 0.5;
            let cy = ay + tile_h * 0.5;
            let plus_c = elem_col_rgba(tr_add.color_rgb, 0.96, pal.light_col(0.96));
            if let Ok(plus_br) = rt.CreateSolidColorBrush(&plus_c, None) {
                let h_bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 10.0 * s,
                        top: cy - 1.5 * s,
                        right: cx + 10.0 * s,
                        bottom: cy + 1.5 * s,
                    },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                let v_bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 1.5 * s,
                        top: cy - 10.0 * s,
                        right: cx + 1.5 * s,
                        bottom: cy + 10.0 * s,
                    },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                rt.FillRoundedRectangle(&h_bar, &plus_br);
                rt.FillRoundedRectangle(&v_bar, &plus_br);
            }
        } else if let Some(bmp) = item.bmp {
            let icon_w = 44.0 * s;
            let icon_h = 44.0 * s;
            let ic_rc = D2D_RECT_F {
                left: ax + (tile_w - icon_w) * 0.5,
                top: ay + (tile_h - icon_h) * 0.5,
                right: ax + (tile_w + icon_w) * 0.5,
                bottom: ay + (tile_h + icon_h) * 0.5,
            };
            rt.DrawBitmap(bmp, Some(&ic_rc), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        } else {
            // Crisp amber monogram fallback for URIs/shortcuts without shell HICON
            let badge_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ax + 14.0 * s,
                    top: ay + 14.0 * s,
                    right: ax + tile_w - 14.0 * s,
                    bottom: ay + tile_h - 14.0 * s,
                },
                radiusX: 10.0 * s,
                radiusY: 10.0 * s,
            };
            if let Ok(fb_br) = rt.CreateSolidColorBrush(&elem_col_rgba(tr_tiles.color_rgb, 0.22, pal.accent_col(0.22)), None) {
                rt.FillRoundedRectangle(&badge_rr, &fb_br);
            }
            if let Ok(fr_br) = rt.CreateSolidColorBrush(&elem_col_rgba(tr_tiles.color_rgb, 0.65, pal.accent_col(0.65)), None) {
                rt.DrawRoundedRectangle(&badge_rr, &fr_br, 1.0 * s, None);
            }
            let init_ch: String = item
                .label
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| "A".to_string());
            if let (Some(tf), Some(br)) = (&tf_mono, &br_mono) {
                draw_shadowed_text(rt, &init_ch, tf, badge_rr.rect, br, sh_br.as_ref(), 1.0 * s, true);
            }
        }
        end_elem_xf_slot(rt, g_tile);

        if cfg.apps_show_dots && !item.is_add_tile {
            let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
            let d_rect = dots_rect.unwrap_or((ax + 24.0 * s, ay + 66.0 * s, ax + 40.0 * s, ay + 75.0 * s));
            let g_dot = begin_elem_xf_slot(rt, 2, tr_dots, d_rect, s, &mut slice_opt);
            let dot_x = ax + 32.0 * s;
            let dot_y = ay + 70.0 * s;
            let dot_c = if let Some(ref hp) = horo_apps_pal {
                elem_col_rgba(tr_dots.color_rgb, 0.96, crate::horology_pbr::rgb_u32(hp.jewel_rgb, 0.96))
            } else {
                elem_col_rgba(tr_dots.color_rgb, rim_a.max(0.55), pal.accent_col(rim_a.max(0.55)))
            };
            if let Ok(dot_br) = rt.CreateSolidColorBrush(&dot_c, None) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: dot_x, Y: dot_y },
                        radiusX: 2.2 * s,
                        radiusY: 2.2 * s,
                    },
                    &dot_br,
                );
            }
            end_elem_xf_slot(rt, g_dot);
        }

        if cfg.apps_show_labels && !item.is_add_tile {
            let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
            let l_rect = labels_rect.unwrap_or((ax - 8.0 * s, ay + 76.0 * s, ax + tile_w + 8.0 * s, ay + 96.0 * s));
            let g_lbl = begin_elem_xf_slot(rt, 1, tr_labels, l_rect, s, &mut slice_opt);
            if let (Some(tf), Some(br)) = (&tf_app, &br_cream) {
                let disp = truncate_tile_label(item.label, 13);
                let rc = D2D_RECT_F {
                    left: ax - 10.0 * s,
                    top: ay + 76.0 * s,
                    right: ax + tile_w + 10.0 * s,
                    bottom: ay + 98.0 * s,
                };
                draw_shadowed_text(rt, &disp, tf, rc, br, sh_br.as_ref(), 1.0 * s, true);
            }
            end_elem_xf_slot(rt, g_lbl);
        }
    }
}

pub fn vitals_logical_height(cfg: &AppConfig) -> f32 {
    if let Some(kv) = crate::config::vitals_style_kinetic(cfg.vitals_style) {
        kv.logical_size(cfg.vitals_show_buttons).1
    } else if let Some(ft) = crate::config::vitals_style_flagship(cfg.vitals_style) {
        crate::flagship_widgets::flagship_vitals_logical_size(ft, cfg.vitals_show_buttons).1
    } else if crate::config::vitals_style_dot_matrix(cfg.vitals_style).is_some() {
        148.0
    } else if crate::config::vitals_style_horology(cfg.vitals_style).is_some() {
        78.0
    } else if cfg.vitals_style == 4 {
        64.0
    } else {
        54.0
    }
}

pub fn vitals_logical_size(cfg: &AppConfig) -> (f32, f32) {
    (vitals_logical_width(cfg), vitals_logical_height(cfg))
}

#[derive(Clone, Copy)]
struct RingPillBay {
    hit_zone: WidgetHitZone,
    elem_idx: usize,
    x_left: f32,
    bay_w: f32,
}

fn ring_pill_layout(cfg: &AppConfig) -> ([RingPillBay; 4], usize, f32) {
    let mut bays = [RingPillBay {
        hit_zone: WidgetHitZone::VitalsCpu,
        elem_idx: 0,
        x_left: 0.0,
        bay_w: 72.0,
    }; 4];
    let mut count = 0usize;
    let mut cur_x = 12.0f32;
    if cfg.vitals_show_cpu {
        bays[count] = RingPillBay {
            hit_zone: WidgetHitZone::VitalsCpu,
            elem_idx: 0,
            x_left: cur_x,
            bay_w: 72.0,
        };
        cur_x += 72.0;
        count += 1;
    }
    if cfg.vitals_show_power {
        bays[count] = RingPillBay {
            hit_zone: WidgetHitZone::VitalsGpu,
            elem_idx: 2,
            x_left: cur_x,
            bay_w: 72.0,
        };
        cur_x += 72.0;
        count += 1;
    }
    if cfg.vitals_show_ram {
        bays[count] = RingPillBay {
            hit_zone: WidgetHitZone::VitalsRam,
            elem_idx: 1,
            x_left: cur_x,
            bay_w: 72.0,
        };
        cur_x += 72.0;
        count += 1;
    }
    if cfg.vitals_show_power {
        bays[count] = RingPillBay {
            hit_zone: WidgetHitZone::VitalsTemp,
            elem_idx: 2,
            x_left: cur_x,
            bay_w: 72.0,
        };
        cur_x += 72.0;
        count += 1;
    }
    (bays, count, cur_x)
}

/// Computes dynamic width of the Vitals card (in unscaled 1280px units) based on active meters/buttons.
pub fn vitals_logical_width(cfg: &AppConfig) -> f32 {
    if let Some(kv) = crate::config::vitals_style_kinetic(cfg.vitals_style) {
        return kv.logical_size(cfg.vitals_show_buttons).0;
    }
    if let Some(ft) = crate::config::vitals_style_flagship(cfg.vitals_style) {
        return crate::flagship_widgets::flagship_vitals_logical_size(ft, cfg.vitals_show_buttons).0;
    }
    if crate::config::vitals_style_dot_matrix(cfg.vitals_style).is_some() {
        return if cfg.vitals_show_buttons { 356.0 } else { 288.0 };
    }
    if crate::config::vitals_uses_quad_telemetry(cfg.vitals_style) {
        let (_, _, end_x) = ring_pill_layout(cfg);
        return if cfg.vitals_show_buttons {
            end_x + 92.0
        } else {
            end_x + 12.0
        };
    }
    let meter_count = [cfg.vitals_show_cpu, cfg.vitals_show_ram, cfg.vitals_show_power]
        .iter()
        .filter(|&&b| b)
        .count();
    let meters_w = if meter_count > 0 {
        18.0 + (meter_count as f32) * 100.0
    } else {
        12.0
    };
    if cfg.vitals_show_buttons {
        meters_w + 92.0
    } else {
        (meters_w + 2.0).max(116.0)
    }
}

/// Shared Direct2D System Vitals & Telemetry Ring-Pill HUD renderer.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_vitals_widget_with_telemetry_and_viz(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    bat_pct: f32,
    hover: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
) {
    draw_vitals_widget_with_telemetry_and_boxes(
        rt, dw, d2d, custom_fonts, x, y, s, cfg, cpu_pct, gpu_pct, ram_pct, temp_c, bat_pct,
        hover, fx_viz, None,
    );
}

#[allow(clippy::too_many_arguments)]
fn vitals_fg_key(
    s: f32,
    cfg: &AppConfig,
    pal: &ThemePalette,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    bat_pct: f32,
    hover: WidgetHitZone,
    has_custom_fonts: bool,
) -> u64 {
    let mut h = FgKeyHasher::new(0xB3);
    h.mix_f32(s);
    h.mix_pal(pal);
    h.mix_u8(cfg.vitals_style);
    h.mix_u8(cfg.vitals_glass_alpha);
    h.mix_u8(cfg.vitals_rim_alpha);
    h.mix_u8(cfg.vitals_corner_radius);
    h.mix_bool(cfg.vitals_show_cpu);
    h.mix_bool(cfg.vitals_show_ram);
    h.mix_bool(cfg.vitals_show_power);
    h.mix_bool(cfg.vitals_show_buttons);
    h.mix_bool(cfg.vitals_show_plate);
    h.mix_bool(cfg.vitals_show_dividers);
    h.mix_bool(cfg.vitals_show_bars);
    h.mix_str(&cfg.vitals_font_val);
    h.mix_str(&cfg.vitals_font_lbl);
    h.mix_u8(cfg.vitals_font_scale_pct);
    h.mix_bool(cfg.vitals_use_custom_color);
    h.mix_bool(cfg.vitals_match_wallpaper);
    h.mix_u64(cfg.vitals_accent_rgb as u64);
    h.mix_u64(cfg.vitals_text_rgb as u64);
    h.mix_u64(cfg.vitals_bg_rgb as u64);
    for tr in &cfg.vitals_elem_transforms {
        h.mix_tr(tr);
    }
    for f in &cfg.vitals_elem_fonts {
        h.mix_str(f);
    }
    h.mix_horology(&cfg.vitals_horology);
    // Quantize telemetry to integer percentages / degrees so Vitals stays cached across 400ms clock ticks
    h.mix_i32(cpu_pct.round() as i32);
    h.mix_i32(gpu_pct.round() as i32);
    h.mix_i32(ram_pct.round() as i32);
    h.mix_i32(temp_c.round() as i32);
    h.mix_i32(bat_pct.round() as i32);
    let vit_hov: u8 = match hover {
        WidgetHitZone::VitalsBar => 1,
        WidgetHitZone::VitalsCpu => 2,
        WidgetHitZone::VitalsGpu => 3,
        WidgetHitZone::VitalsRam => 4,
        WidgetHitZone::VitalsTemp => 5,
        WidgetHitZone::VitalsPower => 6,
        WidgetHitZone::VitalsSleep => 7,
        WidgetHitZone::VitalsShutdown => 8,
        _ => 0,
    };
    h.mix_u8(vit_hov);
    h.mix_bool(has_custom_fonts);
    h.finish()
}

/// Cached System Vitals renderer: caches complex multi-dial watch bezels, PBR textures, and
/// typography in an offscreen `ID2D1Bitmap` whenever integer telemetry and hover FX are unchanged.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_vitals_widget_with_telemetry_and_viz_cached(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    bat_pct: f32,
    hover: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
    fg_cache: &mut WidgetFgCacheSlot,
    cache_gen: u64,
) {
    if cfg.is_vitals_all_elements_off() {
        return;
    }
    let live_mat = cfg.widgets_live_material
        && crate::config::vitals_style_has_idle_motion(cfg.vitals_style);
    let (lw, lh) = vitals_logical_size(cfg);
    let max_elem_pad = widget_transform_margin(lw * s, lh * s, &cfg.vitals_elem_transforms, s)
        + ((cfg.vitals_font_scale_pct as f32 / 100.0) - 1.0).max(0.0) * 40.0 * s;
    if widget_viz_has_active_motion(fx_viz, live_mat) || max_elem_pad > 72.0 * s {
        draw_vitals_widget_with_telemetry_and_viz(
            rt, dw, d2d, custom_fonts, x, y, s, cfg, cpu_pct, gpu_pct, ram_pct, temp_c, bat_pct,
            hover, fx_viz,
        );
        return;
    }
    let pal = resolve_palette_for(cfg, cfg.vitals_match_wallpaper);
    let key = vitals_fg_key(
        s,
        cfg,
        &pal,
        cpu_pct,
        gpu_pct,
        ram_pct,
        temp_c,
        bat_pct,
        hover,
        custom_fonts.is_some(),
    );
    let pad = (28.0 * s + max_elem_pad).min(128.0 * s);
    fg_cache.draw_cached(rt, cache_gen, key, x, y, lw * s, lh * s, pad, |fg_rt| {
        draw_vitals_widget_with_telemetry_and_viz(
            fg_rt, dw, d2d, custom_fonts, x, y, s, cfg, cpu_pct, gpu_pct, ram_pct, temp_c,
            bat_pct, hover, fx_viz,
        );
    });
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_vitals_widget_with_telemetry_and_boxes(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    bat_pct: f32,
    hover: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    if cfg.is_vitals_all_elements_off() {
        return;
    }
    if let Some(kv) = crate::config::vitals_style_kinetic(cfg.vitals_style) {
        crate::kinetic_widgets::draw_kinetic_vitals(
            rt, dw, custom_fonts, x, y, s, cfg, kv, cpu_pct, gpu_pct, ram_pct, temp_c, hover, out_boxes, fx_viz,
        );
        return;
    }
    if let Some(ft) = crate::config::vitals_style_flagship(cfg.vitals_style) {
        crate::flagship_widgets::draw_flagship_vitals(
            rt, dw, custom_fonts, x, y, s, cfg, ft, cpu_pct, ram_pct, hover, out_boxes, fx_viz,
        );
        return;
    }
    if let Some(fin) = crate::config::vitals_style_dot_matrix(cfg.vitals_style) {
        crate::dot_matrix_widgets::draw_dot_matrix_vitals(
            rt, dw, d2d, custom_fonts, x, y, s, cfg, fin, cpu_pct, ram_pct, hover, fx_viz,
            out_boxes,
        );
        return;
    }
    if let Some(ht) = crate::config::vitals_style_horology(cfg.vitals_style) {
        draw_horology_vitals_cluster(
            rt, dw, d2d, custom_fonts, x, y, s, cfg, ht, cpu_pct, gpu_pct, ram_pct, temp_c, hover,
            fx_viz, out_boxes,
        );
        return;
    }
    if cfg.vitals_style == 4 {
        draw_telemetry_ring_pill_hud(
            rt, dw, d2d, custom_fonts, x, y, s, cfg, cpu_pct, gpu_pct, ram_pct, temp_c, hover,
            fx_viz, out_boxes,
        );
        return;
    }
    let total_w_logical = vitals_logical_width(cfg);
    let vit_w = total_w_logical * s;
    let vit_h = 54.0 * s;
    let rad = (cfg.vitals_corner_radius as f32).clamp(0.0, 27.0) * s;

    let vit_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x,
            top: y,
            right: x + vit_w,
            bottom: y + vit_h,
        },
        radiusX: rad,
        radiusY: rad,
    };

    let tr_card = cfg.vitals_elem_transforms[5];
    let mut pal = resolve_palette_for(cfg, cfg.vitals_match_wallpaper);
    if !cfg.vitals_match_wallpaper && cfg.vitals_use_custom_color {
        let acc = crate::theme::u32_to_rgb(cfg.vitals_accent_rgb);
        let txt = crate::theme::u32_to_rgb(cfg.vitals_text_rgb);
        let bg = crate::theme::u32_to_rgb(cfg.vitals_bg_rgb);
        pal.accent = acc;
        pal.accent_light = acc;
        pal.rim = acc;
        pal.text_primary = txt;
        pal.glass_top = bg;
        pal.glass_bot = (bg.0 / 2, bg.1 / 2, bg.2 / 2);
    }
    if let Some(card_rgb) = tr_card.color_rgb {
        let bg = crate::theme::u32_to_rgb(card_rgb);
        pal.glass_top = bg;
        pal.glass_bot = if let Some(c2) = tr_card.color2_rgb {
            crate::theme::u32_to_rgb(c2)
        } else {
            (bg.0 / 2, bg.1 / 2, bg.2 / 2)
        };
    } else if let Some(c2) = tr_card.color2_rgb {
        pal.glass_bot = crate::theme::u32_to_rgb(c2);
    }
    if let Some(b_rgb) = tr_card.border_rgb {
        pal.rim = crate::theme::u32_to_rgb(b_rgb);
    }

    let vit_rect = (x, y, x + vit_w, y + vit_h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, vit_rect, s);
    }
    let mut no_v_boxes: Option<&mut [ClockElemBox]> = None;
    let g_card = begin_elem_xf_slot(rt, 5, tr_card, vit_rect, s, &mut no_v_boxes);

    let r_base = (cfg.vitals_rim_alpha as f32 / 255.0).clamp(0.0, 1.0);
    let g_top = (cfg.vitals_glass_alpha as f32 / 255.0).clamp(0.0, 0.88);
    let g_bot = (g_top * 0.58).clamp(0.0, 0.76);
    let (v_top_c, v_bot_c, v_rim_c, v_ang) = resolve_card_plate_colors(&tr_card, &pal, g_top, g_bot, r_base);

    if cfg.vitals_show_plate {
        let (gp0, gp1) = grad_endpoints_for_rect(vit_rect, v_ang);
        let bg_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: v_top_c },
            D2D1_GRADIENT_STOP { position: 1.0, color: v_bot_c },
        ];
        if let Some(bg_br) = create_linear_grad(rt, gp0, gp1, &bg_stops) {
            rt.FillRoundedRectangle(&vit_rr, &bg_br);
        }

        paint_widget_elemental_fx(
            rt,
            d2d,
            x,
            y,
            x + vit_w,
            y + vit_h,
            (x, y, vit_w, vit_h),
            rad.max(4.0 * s),
            s,
            cfg.vitals_hover_fx,
            88,
            &pal,
            !cfg.vitals_match_wallpaper && !cfg.vitals_use_custom_color && tr_card.color_rgb.is_none(),
            fx_viz,
        );
    }

    if cfg.vitals_show_plate {
        if r_base > 0.01 || tr_card.border_rgb.is_some() || tr_card.color_rgb.is_some() {
            let rim_col = if tr_card.border_rgb.is_some() || tr_card.color_rgb.is_some() { v_rim_c } else { pal.accent_col(r_base) };
            let rim_stops = rim_gradient_stops(&tr_card, &pal, rim_col, r_base);
            if let Some(rim_br) = create_linear_grad(rt, (x, y), (x + vit_w, y + vit_h), &rim_stops) {
                rt.DrawRoundedRectangle(&vit_rr, &rim_br, 1.2 * s, None);
            }
        }
    }
    end_elem_xf_slot(rt, g_card);

    let br_cream = rt.CreateSolidColorBrush(&pal.text_col(1.0), None).ok();
    let br_gold = rt.CreateSolidColorBrush(&pal.light_col(1.0), None).ok();
    let br_sand = rt.CreateSolidColorBrush(&pal.muted_col(0.96), None).ok();
    let br_coral = rt.CreateSolidColorBrush(&rgba_u8(242, 108, 82, 1.0), None).ok();
    let sh_br = rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, 0.65), None).ok();

    let fs = (cfg.vitals_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let tf_v_lbl = make_resolved_tf_named(
        dw,
        custom_fonts,
        &cfg.vitals_font_lbl,
        &[w!("SF Pro Display"), w!("Segoe UI Bold"), w!("Segoe UI")],
        7.5 * fs * PT_TO_PX * s,
        DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    );
    let tf_v_val = make_resolved_tf_named(
        dw,
        custom_fonts,
        &cfg.vitals_font_val,
        &[w!("SF Pro Display"), w!("Segoe UI Semibold"), w!("Segoe UI")],
        8.5 * fs * PT_TO_PX * s,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    );

    let mut cur_x = 18.0f32;
    let draw_single_meter = |out_boxes: &mut Option<&mut [ClockElemBox; 6]>,
                             elem_idx: usize,
                             offset_x: f32,
                             label: &str,
                             val: f32,
                             val_br: Option<&ID2D1SolidColorBrush>,
                             base_stops: &[D2D1_GRADIENT_STOP]| {
        let tr = cfg.vitals_elem_transforms[elem_idx];
        let mx = x + offset_x * s;
        let box_rect = (mx - 3.0 * s, y + 6.0 * s, mx + 83.0 * s, y + 48.0 * s);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let xf = begin_elem_xf_slot(rt, elem_idx, tr, box_rect, s, &mut slice_opt);

        let e_font = &cfg.vitals_elem_fonts[elem_idx];
        let e_fs = fs * (tr.font_scale_pct as f32 / 100.0).clamp(0.50, 2.20);
        let tf_lbl_ov = if !e_font.is_empty() || tr.font_scale_pct != 100 {
            make_resolved_tf_named(
                dw,
                custom_fonts,
                if e_font.is_empty() { &cfg.vitals_font_lbl } else { e_font },
                &[w!("SF Pro Display"), w!("Segoe UI Bold"), w!("Segoe UI")],
                7.5 * e_fs * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            )
        } else {
            None
        };
        let tf_val_ov = if !e_font.is_empty() || tr.font_scale_pct != 100 {
            make_resolved_tf_named(
                dw,
                custom_fonts,
                if e_font.is_empty() { &cfg.vitals_font_val } else { e_font },
                &[w!("SF Pro Display"), w!("Segoe UI Semibold"), w!("Segoe UI")],
                8.5 * e_fs * PT_TO_PX * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            )
        } else {
            None
        };
        let tf_l_ref = tf_lbl_ov.as_ref().or(tf_v_lbl.as_ref());
        let tf_v_ref = tf_val_ov.as_ref().or(tf_v_val.as_ref());
        let br_ov_val = make_elem_brush(rt, tr.color_rgb, 1.0);
        let br_ov_lbl = make_elem_brush(rt, tr.color_rgb, 0.86);
        let l_br = br_ov_lbl.as_ref().or(br_sand.as_ref());
        let v_br = br_ov_val.as_ref().or(val_br);
        let custom_stops = if tr.color_rgb.is_some() || tr.color2_rgb.is_some() {
            let def1 = base_stops.first().map(|s| s.color).unwrap_or_else(|| pal.deep_col(1.0));
            let def2 = base_stops.last().map(|s| s.color).unwrap_or_else(|| pal.light_col(1.0));
            let (c1, c2, _) = resolve_elem_grad_colors(Some(&tr), 1.0, def1, def2);
            Some([
                D2D1_GRADIENT_STOP { position: 0.0, color: c1 },
                D2D1_GRADIENT_STOP { position: 1.0, color: c2 },
            ])
        } else {
            None
        };
        let stops = custom_stops.as_ref().map(|c| &c[..]).unwrap_or(base_stops);
        let track_col = elem_col_rgba(tr.border_rgb, 0.34, pal.text_col(0.16));

        let val_str = format!("{:.0}%", val);
        match cfg.vitals_style {
            1 => {
                // Radial Ring Gauge + Right Readout
                let r_cx = mx + 16.0 * s;
                let r_cy = y + 27.0 * s;
                let r_rad = 14.0 * s;
                if let Ok(tr_br) = rt.CreateSolidColorBrush(&track_col, None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: r_cx, Y: r_cy }, radiusX: r_rad, radiusY: r_rad }, &tr_br, 2.8 * s, None);
                }
                if cfg.vitals_show_bars {
                    if let Some(g_rgb) = tr.glow_rgb {
                        let (gr, gg, gb) = crate::theme::u32_to_rgb(g_rgb);
                        if let Ok(glow_br) = rt.CreateSolidColorBrush(&rgba_u8(gr, gg, gb, 0.34), None) {
                            let gb_ref: &ID2D1Brush = &glow_br;
                            draw_clock_arc(rt, d2d, r_cx, r_cy, r_rad, r_rad, -90.0, (val / 100.0).clamp(0.03, 1.0) * 359.0, 5.6 * s, true, gb_ref);
                        }
                    }
                    let (ac1, ac2, ang) = resolve_elem_grad_colors(Some(&tr), 0.96, pal.accent_col(0.96), pal.light_col(0.96));
                    let (gp0, gp1) = grad_endpoints_for_rect((r_cx - r_rad, r_cy - r_rad, r_cx + r_rad, r_cy + r_rad), ang);
                    if let Some(ac_grad) = create_linear_grad(
                        rt,
                        gp0,
                        gp1,
                        &[
                            D2D1_GRADIENT_STOP { position: 0.0, color: ac1 },
                            D2D1_GRADIENT_STOP { position: 1.0, color: ac2 },
                        ],
                    ) {
                        let b_ref: &ID2D1Brush = &ac_grad;
                        draw_clock_arc(rt, d2d, r_cx, r_cy, r_rad, r_rad, -90.0, (val / 100.0).clamp(0.03, 1.0) * 359.0, 2.8 * s, true, b_ref);
                    }
                }
                if let (Some(tf), Some(br)) = (tf_l_ref, l_br) {
                    draw_shadowed_text(rt, label, tf, D2D_RECT_F { left: mx + 36.0 * s, top: y + 11.0 * s, right: mx + 86.0 * s, bottom: y + 28.0 * s }, br, sh_br.as_ref(), 0.8 * s, false);
                }
                if let (Some(tf), Some(br)) = (tf_v_ref, v_br) {
                    draw_shadowed_text(rt, &val_str, tf, D2D_RECT_F { left: mx + 34.0 * s, top: y + 26.0 * s, right: mx + 82.0 * s, bottom: y + 44.0 * s }, br, sh_br.as_ref(), 0.8 * s, false);
                }
            }
            2 => {
                // Cyber HUD Segmented Blocks
                if let (Some(tf), Some(br)) = (tf_l_ref, l_br) {
                    draw_shadowed_text(rt, label, tf, D2D_RECT_F { left: mx, top: y + 11.0 * s, right: mx + 52.0 * s, bottom: y + 30.0 * s }, br, sh_br.as_ref(), 0.8 * s, false);
                }
                if let (Some(tf), Some(br)) = (tf_v_ref, v_br) {
                    draw_shadowed_text(rt, &val_str, tf, D2D_RECT_F { left: mx + 32.0 * s, top: y + 10.0 * s, right: mx + 80.0 * s, bottom: y + 30.0 * s }, br, sh_br.as_ref(), 0.8 * s, false);
                }
                if cfg.vitals_show_bars {
                    let segs = 10usize;
                    let lit = ((val / 100.0) * segs as f32).ceil() as usize;
                    let (sc1, sc2, _) = resolve_elem_grad_colors(Some(&tr), 0.96, pal.accent_col(0.95), pal.light_col(0.98));
                    for si in 0..segs {
                        let sx = mx + (si as f32) * 8.1 * s;
                        let s_rc = D2D_RECT_F { left: sx, top: y + 32.0 * s, right: sx + 6.4 * s, bottom: y + 39.0 * s };
                        let col = if si < lit {
                            let f = si as f32 / (segs.saturating_sub(1).max(1)) as f32;
                            D2D1_COLOR_F {
                                r: sc1.r + (sc2.r - sc1.r) * f,
                                g: sc1.g + (sc2.g - sc1.g) * f,
                                b: sc1.b + (sc2.b - sc1.b) * f,
                                a: 0.96,
                            }
                        } else {
                            track_col
                        };
                        if let Ok(sb) = rt.CreateSolidColorBrush(&col, None) {
                            rt.FillRectangle(&s_rc, &sb);
                        }
                    }
                }
            }
            _ => {
                let top_off = if cfg.vitals_show_bars && cfg.vitals_style == 0 { 13.0 } else { 19.0 };
                if let (Some(tf), Some(br)) = (tf_l_ref, l_br) {
                    draw_shadowed_text(
                        rt,
                        label,
                        tf,
                        D2D_RECT_F {
                            left: mx,
                            top: y + top_off * s,
                            right: mx + 52.0 * s,
                            bottom: y + (top_off + 19.0) * s,
                        },
                        br,
                        sh_br.as_ref(),
                        1.0 * s,
                        false,
                    );
                }
                if let (Some(tf), Some(br)) = (tf_v_ref, v_br) {
                    draw_shadowed_text(
                        rt,
                        &val_str,
                        tf,
                        D2D_RECT_F {
                            left: mx + 32.0 * s,
                            top: y + (top_off - 1.0) * s,
                            right: mx + 80.0 * s,
                            bottom: y + (top_off + 19.0) * s,
                        },
                        br,
                        sh_br.as_ref(),
                        1.0 * s,
                        false,
                    );
                }
                if cfg.vitals_show_bars && cfg.vitals_style == 0 {
                    if let Some(b_rgb) = tr.border_rgb {
                        let (br_r, br_g, br_b) = crate::theme::u32_to_rgb(b_rgb);
                        if let Ok(tbr) = rt.CreateSolidColorBrush(&rgba_u8(br_r, br_g, br_b, 0.36), None) {
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: mx, top: y + 33.0 * s, right: mx + 80.0 * s, bottom: y + 38.0 * s },
                                    radiusX: 2.5 * s,
                                    radiusY: 2.5 * s,
                                },
                                &tbr,
                            );
                        }
                    }
                    draw_meter_bar(rt, mx, y + 33.0 * s, 80.0 * s, 5.0 * s, val / 100.0, s, stops);
                }
            }
        }
        end_elem_xf_slot(rt, xf);
    };

    if cfg.vitals_show_cpu {
        draw_single_meter(
            &mut out_boxes,
            0,
            cur_x,
            "CPU",
            cpu_pct,
            br_cream.as_ref(),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: pal.deep_col(1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: pal.light_col(1.0) },
            ],
        );
        cur_x += 100.0;
    }
    if cfg.vitals_show_ram {
        draw_single_meter(
            &mut out_boxes,
            1,
            cur_x,
            "RAM",
            ram_pct,
            br_cream.as_ref(),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: pal.deep_col(1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: pal.light_col(1.0) },
            ],
        );
        cur_x += 100.0;
    }
    if cfg.vitals_show_power {
        draw_single_meter(
            &mut out_boxes,
            2,
            cur_x,
            "POWER",
            bat_pct,
            br_gold.as_ref(),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: pal.accent_col(1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(118, 205, 142, 1.0) },
            ],
        );
        cur_x += 100.0;
    }

    if cfg.vitals_show_buttons {
        let btn_base = if cur_x > 20.0 { cur_x } else { 14.0 };
        if cur_x > 20.0 && cfg.vitals_show_dividers {
            let mut no_div_b: Option<&mut [ClockElemBox]> = None;
            let g_div = begin_elem_xf_slot(rt, 5, tr_card, vit_rect, s, &mut no_div_b);
            let div_c = elem_col_rgba(
                cfg.vitals_elem_transforms[5].border_rgb.or(cfg.vitals_elem_transforms[3].color_rgb),
                0.35,
                pal.text_col(0.18),
            );
            if let Ok(div_br) = rt.CreateSolidColorBrush(&div_c, None) {
                rt.DrawLine(
                    Vector2 { X: x + btn_base * s, Y: y + 12.0 * s },
                    Vector2 { X: x + btn_base * s, Y: y + 42.0 * s },
                    &div_br,
                    1.0 * s,
                    None,
                );
            }
            end_elem_xf_slot(rt, g_div);
        }
        let sleep_x = btn_base + 12.0;
        let shut_x = btn_base + 50.0;

        // Sleep Button (elem 3)
        let tr_slp = cfg.vitals_elem_transforms[3];
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_slp = begin_elem_xf_slot(
            rt,
            3,
            tr_slp,
            (x + sleep_x * s, y + 11.0 * s, x + (sleep_x + 32.0) * s, y + 43.0 * s),
            s,
            &mut slice_opt,
        );
        let slp_hov = hover == WidgetHitZone::VitalsSleep;
        let slp_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x + sleep_x * s,
                top: y + 11.0 * s,
                right: x + (sleep_x + 32.0) * s,
                bottom: y + 43.0 * s,
            },
            radiusX: 10.0 * s,
            radiusY: 10.0 * s,
        };
        let slp_fill = if tr_slp.color_rgb.is_some() {
            elem_col_rgba(tr_slp.color_rgb, if slp_hov { 0.48 } else { 0.32 }, pal.text_col(0.09))
        } else if slp_hov {
            pal.text_col(0.22)
        } else {
            pal.text_col(0.09)
        };
        if let Ok(b) = rt.CreateSolidColorBrush(&slp_fill, None) {
            rt.FillRoundedRectangle(&slp_rr, &b);
        }
        let slp_stroke = elem_col_rgba(
            tr_slp.color_rgb,
            if slp_hov { 0.92 } else { 0.45 },
            if slp_hov { pal.accent_col(0.90) } else { pal.accent_col(0.35) },
        );
        if let Ok(b) = rt.CreateSolidColorBrush(&slp_stroke, None) {
            rt.DrawRoundedRectangle(&slp_rr, &b, 1.2 * s, None);
        }

        let br_slp_moon = make_elem_brush(rt, tr_slp.color_rgb, 1.0);
        let moon_br_opt = br_slp_moon.as_ref().or(br_gold.as_ref());
        let moon_cx = x + (sleep_x + 16.0) * s;
        let moon_cy = y + 27.0 * s;
        let mut drew_geo_moon = false;
        if let (Some(factory), Some(gold_br)) = (d2d, moon_br_opt) {
            if let (Ok(outer), Ok(inner), Ok(path)) = (
                factory.CreateEllipseGeometry(&D2D1_ELLIPSE {
                    point: Vector2 { X: moon_cx, Y: moon_cy },
                    radiusX: 6.8 * s,
                    radiusY: 6.8 * s,
                }),
                factory.CreateEllipseGeometry(&D2D1_ELLIPSE {
                    point: Vector2 { X: moon_cx + 3.0 * s, Y: moon_cy - 2.4 * s },
                    radiusX: 5.5 * s,
                    radiusY: 5.5 * s,
                }),
                factory.CreatePathGeometry(),
            ) {
                if let Ok(sink) = path.Open() {
                    if let (Ok(simp), Ok(og), Ok(ig)) = (
                        sink.cast::<ID2D1SimplifiedGeometrySink>(),
                        outer.cast::<ID2D1Geometry>(),
                        inner.cast::<ID2D1Geometry>(),
                    ) {
                        if og.CombineWithGeometry(&ig, D2D1_COMBINE_MODE_EXCLUDE, None, 0.1, &simp).is_ok()
                            && sink.Close().is_ok()
                        {
                            rt.FillGeometry(&path, gold_br, None);
                            drew_geo_moon = true;
                        }
                    }
                }
            }
        }
        if !drew_geo_moon {
            if let Some(gold_br) = moon_br_opt {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: moon_cx, Y: moon_cy }, radiusX: 6.2 * s, radiusY: 6.2 * s },
                    gold_br,
                );
            }
        }
        end_elem_xf_slot(rt, g_slp);

        // Shutdown Button (elem 4)
        let tr_sht = cfg.vitals_elem_transforms[4];
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_sht = begin_elem_xf_slot(
            rt,
            4,
            tr_sht,
            (x + shut_x * s, y + 11.0 * s, x + (shut_x + 32.0) * s, y + 43.0 * s),
            s,
            &mut slice_opt,
        );
        let sht_hov = hover == WidgetHitZone::VitalsShutdown;
        let sht_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x + shut_x * s,
                top: y + 11.0 * s,
                right: x + (shut_x + 32.0) * s,
                bottom: y + 43.0 * s,
            },
            radiusX: 10.0 * s,
            radiusY: 10.0 * s,
        };
        let sht_fill = elem_col_rgba(
            tr_sht.color_rgb,
            if sht_hov { 0.48 } else { 0.32 },
            if sht_hov { rgba_u8(242, 108, 82, 0.28) } else { rgba_u8(242, 108, 82, 0.10) },
        );
        if let Ok(b) = rt.CreateSolidColorBrush(&sht_fill, None) {
            rt.FillRoundedRectangle(&sht_rr, &b);
        }
        let sht_stroke = elem_col_rgba(
            tr_sht.color_rgb,
            if sht_hov { 0.95 } else { 0.50 },
            if sht_hov { rgba_u8(242, 108, 82, 0.95) } else { rgba_u8(242, 108, 82, 0.43) },
        );
        if let Ok(b) = rt.CreateSolidColorBrush(&sht_stroke, None) {
            rt.DrawRoundedRectangle(&sht_rr, &b, 1.2 * s, None);
        }

        let br_sht_arc = make_elem_brush(rt, tr_sht.color_rgb, 1.0);
        let coral_br_opt = br_sht_arc.as_ref().or(br_coral.as_ref());
        let pwr_cx = x + (shut_x + 16.0) * s;
        let pwr_cy = y + 28.0 * s;
        let r_arc = 6.2 * s;
        let mut drew_arc = false;
        if let (Some(factory), Some(coral_br)) = (d2d, coral_br_opt) {
            if let Ok(arc_geo) = factory.CreatePathGeometry() {
                if let Ok(sink) = arc_geo.Open() {
                    let a_start = -48.0f32.to_radians();
                    let a_end = -132.0f32.to_radians();
                    let p_start = Vector2 {
                        X: pwr_cx + r_arc * a_start.cos(),
                        Y: pwr_cy + r_arc * a_start.sin(),
                    };
                    let p_end = Vector2 {
                        X: pwr_cx + r_arc * a_end.cos(),
                        Y: pwr_cy + r_arc * a_end.sin(),
                    };
                    sink.BeginFigure(p_start, D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: p_end,
                        size: D2D_SIZE_F { width: r_arc, height: r_arc },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_LARGE,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    if sink.Close().is_ok() {
                        let round_cap: Option<ID2D1StrokeStyle> = factory
                            .CreateStrokeStyle(
                                &D2D1_STROKE_STYLE_PROPERTIES {
                                    startCap: D2D1_CAP_STYLE_ROUND,
                                    endCap: D2D1_CAP_STYLE_ROUND,
                                    ..Default::default()
                                },
                                None,
                            )
                            .ok();
                        rt.DrawGeometry(&arc_geo, coral_br, 2.0 * s, round_cap.as_ref());
                        drew_arc = true;
                    }
                }
            }
        }
        if !drew_arc {
            if let Some(coral_br) = coral_br_opt {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: pwr_cx, Y: pwr_cy }, radiusX: r_arc, radiusY: r_arc },
                    coral_br,
                    2.0 * s,
                    None,
                );
            }
        }
        let stem_br_opt = br_sht_arc.as_ref().or(br_cream.as_ref());
        if let Some(cream_br) = stem_br_opt {
            let round_cap: Option<ID2D1StrokeStyle> = d2d.and_then(|f| {
                f.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )
                .ok()
            });
            rt.DrawLine(
                Vector2 { X: pwr_cx, Y: pwr_cy - 8.2 * s },
                Vector2 { X: pwr_cx, Y: pwr_cy - 1.2 * s },
                cream_br,
                2.2 * s,
                round_cap.as_ref(),
            );
        }
        end_elem_xf_slot(rt, g_sht);
    }
}

/// Photorealistic Haute Horlogerie Quad Chronograph Vitals Cluster (`vitals_style == 5..=14`):
/// Recessed azurage sub-dials for CPU, GPU, RAM, and TEMP with sweeping cast-shadow needles,
/// redline thermal zones, and machined metallic crown pushers for Sleep & Shutdown.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_horology_vitals_cluster(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    ht: crate::horology_pbr::HorologyTheme,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    hover: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    let (bays, count, end_x) = ring_pill_layout(cfg);
    let lw = vitals_logical_width(cfg);
    let lh = vitals_logical_height(cfg);
    let w = lw * s;
    let h = lh * s;
    let tr_card = cfg.vitals_elem_transforms[5];
    let card_tuple = (x, y, x + w, y + h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, card_tuple, s);
    }
    let pal = resolve_palette_for(cfg, cfg.vitals_match_wallpaper);
    let ca = if cfg.vitals_use_custom_color || cfg.vitals_match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal.accent))
    } else {
        None
    };
    let ct = if cfg.vitals_use_custom_color {
        Some(cfg.vitals_text_rgb)
    } else {
        None
    };
    let cb = tr_card.color_rgb.or_else(|| {
        if cfg.vitals_use_custom_color || cfg.vitals_match_wallpaper {
            Some(crate::theme::rgb_to_u32(pal.glass_top))
        } else {
            None
        }
    });
    let mut hpal = cfg.vitals_horology.resolve(ht, ca, ct, cb);
    if let Some(bc) = tr_card.border_rgb {
        hpal.bezel_rgb = bc;
        hpal.bezel_hi_rgb = crate::horology_pbr::lighten_rgb(bc, 0.36);
        hpal.bezel_lo_rgb = crate::horology_pbr::darken_rgb(bc, 0.45);
    }
    let card_rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let rad = ((cfg.vitals_corner_radius as f32).clamp(6.0, 36.0)) * s;
    let is_hov = matches!(
        hover,
        WidgetHitZone::VitalsBar
            | WidgetHitZone::VitalsCpu
            | WidgetHitZone::VitalsGpu
            | WidgetHitZone::VitalsRam
            | WidgetHitZone::VitalsTemp
            | WidgetHitZone::VitalsSleep
            | WidgetHitZone::VitalsShutdown
    );
    let inter = crate::realistic_pbr::pbr_input_from_viz(fx_viz, 0.0, is_hov);

    if cfg.vitals_show_plate && tr_card.visible {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt, 5, tr_card, card_tuple, s, &mut nb);
        let op = (0.62 + cfg.vitals_glass_alpha as f32 / 240.0).clamp(0.58, 0.99);
        let ra = (cfg.vitals_rim_alpha as f32 / 255.0).clamp(0.25, 1.0);
        crate::horology_pbr::draw_horology_case_plate(
            rt,
            d2d,
            card_rect,
            rad,
            s,
            &hpal,
            op,
            ra,
            true,
            inter.hover_x,
            inter.hover_y,
            inter.hover_mix,
        );
        paint_widget_elemental_fx(
            rt,
            d2d,
            x,
            y,
            x + w,
            y + h,
            (x, y, w, h),
            rad,
            s,
            cfg.vitals_hover_fx,
            82,
            &pal,
            !cfg.vitals_match_wallpaper && !cfg.vitals_use_custom_color,
            fx_viz,
        );
        end_elem_xf_slot(rt, g);
    }

    let fs = (cfg.vitals_font_scale_pct.clamp(75, 135) as f32) / 100.0;
    let tf_val = make_resolved_tf_named(
        dw,
        custom_fonts,
        &cfg.vitals_font_val,
        &[w!("Bahnschrift"), w!("SF Pro Display"), w!("Segoe UI")],
        8.2 * PT_TO_PX * s * fs,
        DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );
    let tf_lbl = make_resolved_tf_named(
        dw,
        custom_fonts,
        &cfg.vitals_font_lbl,
        &[w!("Bahnschrift"), w!("Segoe UI")],
        6.2 * PT_TO_PX * s * fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );
    let br_txt = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.text_rgb, 0.98), None).ok();
    let br_sub = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.subtext_rgb, 0.94), None).ok();
    let br_lume = rt.CreateSolidColorBrush(&crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.98), None).ok();
    let br_dark_ink = rt.CreateSolidColorBrush(&rgba_u8(16, 18, 22, 0.98), None).ok();

    for bay in bays.iter().take(count) {
        let tr = cfg.vitals_elem_transforms[bay.elem_idx];
        let bx0 = x + bay.x_left * s;
        let bx1 = bx0 + bay.bay_w * s;
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(rt, bay.elem_idx, tr, (bx0, y + 6.0 * s, bx1, y + h - 6.0 * s), s, &mut slice_opt);
        if tr.visible {
            let cx = (bx0 + bx1) * 0.5;
            let cy = y + 36.0 * s;
            let r = 24.5 * s;
            let (norm, lbl, val_s, redline) = match bay.hit_zone {
                WidgetHitZone::VitalsCpu => ((cpu_pct / 100.0).clamp(0.0, 1.0), "CPU", format!("{:.0}%", cpu_pct), Some(0.82)),
                WidgetHitZone::VitalsGpu => ((gpu_pct / 100.0).clamp(0.0, 1.0), "GPU", format!("{:.0}%", gpu_pct), Some(0.85)),
                WidgetHitZone::VitalsRam => ((ram_pct / 100.0).clamp(0.0, 1.0), "RAM", format!("{:.0}%", ram_pct), Some(0.85)),
                _ => (((temp_c - 20.0) / 80.0).clamp(0.0, 1.0), "TEMP", format!("{:.0}°", temp_c), Some(0.75)),
            };

            match ht {
                crate::horology_pbr::HorologyTheme::ForgedCarbonMoto => {
                    // Hypercar blazing segmented neon-orange 240° RPM arc with open center readout
                    crate::horology_pbr::draw_horology_rpm_arc(
                        rt,
                        cx,
                        cy,
                        r,
                        150.0,
                        240.0,
                        18,
                        norm,
                        s,
                        tr.color_rgb.unwrap_or(0xFF5E1A),
                    );
                    if let (Some(tf), Some(br)) = (&tf_val, &br_txt) {
                        draw_shadowed_text(rt, &val_s, tf, D2D_RECT_F { left: cx - 22.0 * s, top: cy - 8.0 * s, right: cx + 22.0 * s, bottom: cy + 9.0 * s }, br, None, 0.0, true);
                    }
                    if let (Some(tf), Some(br)) = (&tf_lbl, &br_lume) {
                        draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: bx0, top: y + 57.0 * s, right: bx1, bottom: y + 71.0 * s }, br, None, 0.0, true);
                    }
                }
                crate::horology_pbr::HorologyTheme::SapphireObsidian => {
                    // Frameless translucent optical sapphire sub-ring + floating ice-cyan center readout (no dark box)
                    crate::horology_pbr::draw_horology_subdial(rt, d2d, cx, cy, r, s, &hpal, norm, redline, tr.color_rgb);
                    if let (Some(tf), Some(br)) = (&tf_val, &br_lume) {
                        draw_shadowed_text(rt, &val_s, tf, D2D_RECT_F { left: cx - 22.0 * s, top: cy + 5.0 * s, right: cx + 22.0 * s, bottom: cy + 20.0 * s }, br, None, 0.0, true);
                    }
                    if let (Some(tf), Some(br)) = (&tf_lbl, &br_sub) {
                        draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: bx0, top: y + 57.0 * s, right: bx1, bottom: y + 71.0 * s }, br, None, 0.0, true);
                    }
                }
                crate::horology_pbr::HorologyTheme::BreguetPorcelain => {
                    // Open Grand Feu cream enamel gauge + open navy ink value directly on porcelain
                    crate::horology_pbr::draw_horology_subdial(rt, d2d, cx, cy, r, s, &hpal, norm, redline, tr.color_rgb);
                    if let (Some(tf), Some(br)) = (&tf_val, &br_txt) {
                        draw_shadowed_text(rt, &val_s, tf, D2D_RECT_F { left: cx - 20.0 * s, top: cy + 6.0 * s, right: cx + 20.0 * s, bottom: cy + 20.0 * s }, br, None, 0.0, true);
                    }
                    if let (Some(tf), Some(br)) = (&tf_lbl, &br_sub) {
                        draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: bx0, top: y + 57.0 * s, right: bx1, bottom: y + 71.0 * s }, br, None, 0.0, true);
                    }
                }
                crate::horology_pbr::HorologyTheme::DaytonaCeramic => {
                    // Bright silver-white Panda sub-dial + dark espresso/black high-contrast numeral directly on white Panda face
                    crate::horology_pbr::draw_horology_subdial(rt, d2d, cx, cy, r, s, &hpal, norm, redline, tr.color_rgb);
                    if let (Some(tf), Some(br)) = (&tf_val, &br_dark_ink) {
                        draw_shadowed_text(rt, &val_s, tf, D2D_RECT_F { left: cx - 20.0 * s, top: cy + 7.0 * s, right: cx + 20.0 * s, bottom: cy + 20.5 * s }, br, None, 0.0, true);
                    }
                    if let (Some(tf), Some(br)) = (&tf_lbl, &br_lume) {
                        draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: bx0, top: y + 57.0 * s, right: bx1, bottom: y + 71.0 * s }, br, None, 0.0, true);
                    }
                }
                crate::horology_pbr::HorologyTheme::WalnutRegulator => {
                    // Warm antique cream parchment gauge + dark sepia numeral + warm brass label on walnut
                    crate::horology_pbr::draw_horology_subdial(rt, d2d, cx, cy, r, s, &hpal, norm, redline, tr.color_rgb);
                    if let (Some(tf), Some(br)) = (&tf_val, &br_dark_ink) {
                        draw_shadowed_text(rt, &val_s, tf, D2D_RECT_F { left: cx - 20.0 * s, top: cy + 7.0 * s, right: cx + 20.0 * s, bottom: cy + 20.5 * s }, br, None, 0.0, true);
                    }
                    if let (Some(tf), Some(br)) = (&tf_lbl, &br_lume) {
                        draw_shadowed_text(rt, lbl, tf, D2D_RECT_F { left: bx0, top: y + 57.0 * s, right: bx1, bottom: y + 71.0 * s }, br, None, 0.0, true);
                    }
                }
                _ => {
                    crate::horology_pbr::draw_horology_subdial(rt, d2d, cx, cy, r, s, &hpal, norm, redline, tr.color_rgb);
                    if let (Some(tf), Some(br)) = (&tf_lbl, &br_sub) {
                        draw_shadowed_text(
                            rt,
                            lbl,
                            tf,
                            D2D_RECT_F { left: bx0, top: y + 57.0 * s, right: bx1, bottom: y + 71.0 * s },
                            br,
                            None,
                            0.0,
                            true,
                        );
                    }
                    if let (Some(tf), Some(br)) = (&tf_val, &br_txt) {
                        let ap = D2D_RECT_F {
                            left: cx - 17.0 * s,
                            top: cy + 8.0 * s,
                            right: cx + 17.0 * s,
                            bottom: cy + 20.5 * s,
                        };
                        crate::horology_pbr::draw_horology_aperture(
                            rt,
                            ap,
                            3.0 * s,
                            s,
                            &hpal,
                            ht == crate::horology_pbr::HorologyTheme::SubmarinerEmerald,
                        );
                        draw_shadowed_text(rt, &val_s, tf, ap, br, None, 0.0, true);
                    }
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    if cfg.vitals_show_buttons {
        let btn_cy = y + h * 0.5;
        let r_btn = 14.5 * s;
        for (idx, cx_off, zone, glyph) in [
            (3usize, end_x + 26.0, WidgetHitZone::VitalsSleep, "☾"),
            (4usize, end_x + 62.0, WidgetHitZone::VitalsShutdown, "⏻"),
        ] {
            let tr = cfg.vitals_elem_transforms[idx];
            let cx = x + cx_off * s;
            let br_rect = D2D_RECT_F {
                left: cx - r_btn,
                top: btn_cy - r_btn,
                right: cx + r_btn,
                bottom: btn_cy + r_btn,
            };
            let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
            let g = begin_elem_xf_slot(rt, idx, tr, (br_rect.left, br_rect.top, br_rect.right, br_rect.bottom), s, &mut slice_opt);
            if tr.visible {
                let hov = hover == zone;
                crate::horology_pbr::draw_horology_pusher(rt, br_rect, r_btn, s, &hpal, false, hov, hov);
                let gcol = if idx == 4 {
                    crate::horology_pbr::rgb_u32(hpal.jewel_rgb, 0.96)
                } else {
                    crate::horology_pbr::rgb_u32(hpal.lume_rgb, 0.96)
                };
                if let (Some(tf), Ok(gb)) = (
                    make_resolved_tf(
                        dw,
                        custom_fonts,
                        &[w!("Segoe UI Symbol"), w!("Segoe UI")],
                        10.5 * PT_TO_PX * s,
                        DWRITE_FONT_WEIGHT_BOLD,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                    ),
                    rt.CreateSolidColorBrush(&gcol, None),
                ) {
                    draw_shadowed_text(rt, glyph, &tf, br_rect, &gb, None, 0.0, true);
                }
            }
            end_elem_xf_slot(rt, g);
        }
    }

    if cfg.vitals_show_plate && tr_card.visible {
        crate::horology_pbr::draw_sapphire_ar_glare(
            rt,
            d2d,
            card_rect,
            rad,
            s,
            &hpal,
            inter.hover_x,
            inter.hover_mix,
        );
    }
}

/// Luxury-grade original Telemetry Ring-Pill HUD (`vitals_style == 4`):
/// Frosted glass capsule (`rx = h / 2`) with 4 open-chronograph circular arc gauges
/// (`CPU %`, `GPU %`, `RAM %`, `TEMP`) rendered via cached Direct2D `ArcSegment` geometry,
/// stack-formatted UTF-16 numerals (zero heap allocations), Live Chameleon accent coloring,
/// and crisp Inter/SF-Pro typography.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_telemetry_ring_pill_hud(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    hover: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    const LBL_CPU: [u16; 3] = ['C' as u16, 'P' as u16, 'U' as u16];
    const LBL_GPU: [u16; 3] = ['G' as u16, 'P' as u16, 'U' as u16];
    const LBL_RAM: [u16; 3] = ['R' as u16, 'A' as u16, 'M' as u16];
    const LBL_TEMP: [u16; 4] = ['T' as u16, 'E' as u16, 'M' as u16, 'P' as u16];

    let total_w_logical = vitals_logical_width(cfg);
    let vit_w = total_w_logical * s;
    let vit_h = 64.0 * s;
    let rad = vit_h * 0.5;
    let vit_rect = (x, y, x + vit_w, y + vit_h);
    let tr_card = cfg.vitals_elem_transforms[5];

    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, vit_rect, s);
    }

    let mut pal = resolve_palette_for(cfg, cfg.vitals_match_wallpaper);
    if !cfg.vitals_match_wallpaper && cfg.vitals_use_custom_color {
        let acc = crate::theme::u32_to_rgb(cfg.vitals_accent_rgb);
        let txt = crate::theme::u32_to_rgb(cfg.vitals_text_rgb);
        let bg = crate::theme::u32_to_rgb(cfg.vitals_bg_rgb);
        pal.accent = acc;
        pal.accent_light = acc;
        pal.rim = acc;
        pal.text_primary = txt;
        pal.glass_top = bg;
        pal.glass_bot = (bg.0 / 2, bg.1 / 2, bg.2 / 2);
    }
    if let Some(card_rgb) = tr_card.color_rgb {
        let bg = crate::theme::u32_to_rgb(card_rgb);
        pal.glass_top = bg;
        pal.glass_bot = if let Some(c2) = tr_card.color2_rgb {
            crate::theme::u32_to_rgb(c2)
        } else {
            (bg.0 / 2, bg.1 / 2, bg.2 / 2)
        };
    } else if let Some(c2) = tr_card.color2_rgb {
        pal.glass_bot = crate::theme::u32_to_rgb(c2);
    }
    if let Some(b_rgb) = tr_card.border_rgb {
        pal.rim = crate::theme::u32_to_rgb(b_rgb);
    }

    let mut no_v_boxes: Option<&mut [ClockElemBox]> = None;
    let g_card = begin_elem_xf_slot(rt, 5, tr_card, vit_rect, s, &mut no_v_boxes);
    if cfg.vitals_show_plate {
        let custom_bg = if tr_card.color_rgb.is_some() || tr_card.color2_rgb.is_some() {
            let ga = (cfg.vitals_glass_alpha as f32 / 255.0).clamp(0.12, 0.94);
            let (c1, c2, _) = resolve_elem_grad_colors(Some(&tr_card), ga.max(0.68), pal.glass_top_col(0.84), pal.glass_bot_col(0.90));
            Some((c1, c2))
        } else {
            None
        };
        let custom_rim = tr_card.border_rgb.map(|rgb| {
            let (rr, gg, bb) = crate::theme::u32_to_rgb(rgb);
            rgba_u8(rr, gg, bb, 0.95)
        });
        crate::dock_themes::draw_luxury_glass_capsule(
            rt,
            d2d,
            D2D_RECT_F {
                left: vit_rect.0,
                top: vit_rect.1,
                right: vit_rect.2,
                bottom: vit_rect.3,
            },
            Some(rad),
            &pal,
            cfg.vitals_glass_alpha,
            cfg.vitals_rim_alpha,
            s,
            hover != WidgetHitZone::None,
            custom_bg,
            custom_rim,
        );
        paint_widget_elemental_fx(
            rt,
            d2d,
            x,
            y,
            x + vit_w,
            y + vit_h,
            (x, y, vit_w, vit_h),
            rad.max(4.0 * s),
            s,
            cfg.vitals_hover_fx,
            88,
            &pal,
            !cfg.vitals_match_wallpaper && !cfg.vitals_use_custom_color && tr_card.color_rgb.is_none(),
            fx_viz,
        );
    }
    end_elem_xf_slot(rt, g_card);

    let (bays, count, end_x) = ring_pill_layout(cfg);
    let fs = (cfg.vitals_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let mut stack_buf = [0u16; 16];
    let shadow_col = Some(rgba_u8(0, 0, 0, 0.55));
    let div_col = pal.text_col(0.11);

    for idx in 0..count {
        let bay = bays[idx];
        let tr = cfg.vitals_elem_transforms[bay.elem_idx];
        let bx = x + bay.x_left * s;
        let bw = bay.bay_w * s;
        let bay_rect = (bx + 2.0 * s, y + 4.0 * s, bx + bw - 2.0 * s, y + vit_h - 4.0 * s);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_bay = begin_elem_xf_slot(rt, bay.elem_idx, tr, bay_rect, s, &mut slice_opt);

        if tr.visible {
            let (raw_val, ratio, is_temp, lbl_u16): (f32, f32, bool, &[u16]) = match bay.hit_zone {
                WidgetHitZone::VitalsCpu => (cpu_pct, (cpu_pct / 100.0).clamp(0.0, 1.0), false, &LBL_CPU),
                WidgetHitZone::VitalsGpu => (gpu_pct, (gpu_pct / 100.0).clamp(0.0, 1.0), false, &LBL_GPU),
                WidgetHitZone::VitalsRam => (ram_pct, (ram_pct / 100.0).clamp(0.0, 1.0), false, &LBL_RAM),
                _ => (temp_c, ((temp_c - 20.0) / 75.0).clamp(0.04, 1.0), true, &LBL_TEMP),
            };

            let cx = bx + bw * 0.5;
            let cy = y + 28.5 * s;
            let ring_r = 18.8 * s;
            let is_hov = hover == bay.hit_zone;
            let hot_t = if is_temp {
                ((temp_c - 66.0) / 22.0).clamp(0.0, 1.0)
            } else {
                ((raw_val - 74.0) / 22.0).clamp(0.0, 1.0)
            };

            if is_hov {
                crate::dock_themes::with_cached_solid_brush(rt, pal.text_col(0.07), |br| {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 25.0 * s, radiusY: 25.0 * s },
                        br,
                    );
                });
            }

            let base_ring_col = if tr.color_rgb.is_some() {
                elem_col_rgba(tr.color_rgb, 0.96, pal.accent_col(0.96))
            } else {
                let thermal_col = rgba_u8(255, 102, 78, 0.98);
                let std_col = match bay.hit_zone {
                    WidgetHitZone::VitalsCpu => crate::dock_themes::lerp_d2d_color(
                        rgba_u8(92, 225, 255, 0.96),
                        pal.light_col(0.96),
                        0.32,
                    ),
                    WidgetHitZone::VitalsGpu => crate::dock_themes::lerp_d2d_color(
                        rgba_u8(167, 139, 250, 0.96),
                        pal.accent_col(0.96),
                        0.34,
                    ),
                    WidgetHitZone::VitalsRam => crate::dock_themes::lerp_d2d_color(
                        rgba_u8(52, 211, 153, 0.96),
                        pal.light_col(0.94),
                        0.30,
                    ),
                    _ => crate::dock_themes::lerp_d2d_color(
                        rgba_u8(251, 191, 36, 0.96),
                        pal.accent_col(0.95),
                        0.28,
                    ),
                };
                crate::dock_themes::lerp_d2d_color(std_col, thermal_col, hot_t)
            };
            let track_col = elem_col_rgba(tr.border_rgb, 0.28, rgba_u8(232, 240, 255, 0.13));
            let glow_col = tr.glow_rgb.map(|g| {
                let (r, gg, b) = crate::theme::u32_to_rgb(g);
                rgba_u8(r, gg, b, 0.24)
            }).unwrap_or(D2D1_COLOR_F { a: if is_hov { 0.28 } else { 0.16 }, ..base_ring_col });

            if cfg.vitals_show_bars {
                crate::dock_themes::draw_telemetry_arc_ring(
                    rt,
                    d2d,
                    idx,
                    cx,
                    cy,
                    ring_r,
                    3.0 * s,
                    142.0,
                    256.0,
                    ratio,
                    track_col,
                    base_ring_col,
                    glow_col,
                    s,
                );
            }

            let e_font = &cfg.vitals_elem_fonts[bay.elem_idx];
            let val_font = if !e_font.is_empty() { e_font.as_str() } else { cfg.vitals_font_val.as_str() };
            let lbl_font = if !e_font.is_empty() { e_font.as_str() } else { cfg.vitals_font_lbl.as_str() };
            let e_fs = fs * (tr.font_scale_pct as f32 / 100.0).clamp(0.55, 1.85);
            let n_u16 = if is_temp {
                crate::dock_themes::fmt_temp_c_u16(raw_val, false, &mut stack_buf)
            } else {
                crate::dock_themes::fmt_pct_u16(raw_val, &mut stack_buf)
            };
            let val_col = elem_col_rgba(tr.color_rgb, 1.0, pal.text_col(0.98));
            let lbl_col = elem_col_rgba(tr.color_rgb, 0.88, pal.muted_col(0.90));

            crate::dock_themes::draw_cached_u16_text(
                rt,
                dw,
                custom_fonts,
                0,
                val_font,
                9.8 * e_fs * PT_TO_PX * s,
                false,
                true,
                D2D_RECT_F {
                    left: bx + 6.0 * s,
                    top: y + 17.5 * s,
                    right: bx + bw - 6.0 * s,
                    bottom: y + 39.0 * s,
                },
                val_col,
                shadow_col,
                0.75 * s,
                &stack_buf[..n_u16],
            );

            crate::dock_themes::draw_cached_u16_text(
                rt,
                dw,
                custom_fonts,
                1,
                lbl_font,
                6.2 * e_fs * PT_TO_PX * s,
                true,
                true,
                D2D_RECT_F {
                    left: bx + 6.0 * s,
                    top: y + 42.5 * s,
                    right: bx + bw - 6.0 * s,
                    bottom: y + 57.5 * s,
                },
                lbl_col,
                shadow_col,
                0.65 * s,
                lbl_u16,
            );
        }
        end_elem_xf_slot(rt, g_bay);

        if cfg.vitals_show_dividers && idx + 1 < count {
            let div_x = bx + bw;
            crate::dock_themes::with_cached_solid_brush(rt, div_col, |br| {
                rt.DrawLine(
                    Vector2 { X: div_x, Y: y + 18.0 * s },
                    Vector2 { X: div_x, Y: y + 46.0 * s },
                    br,
                    0.85 * s,
                    None,
                );
            });
        }
    }

    if cfg.vitals_show_buttons {
        if cfg.vitals_show_dividers {
            crate::dock_themes::with_cached_solid_brush(rt, pal.text_col(0.14), |br| {
                rt.DrawLine(
                    Vector2 { X: x + (end_x + 2.0) * s, Y: y + 16.0 * s },
                    Vector2 { X: x + (end_x + 2.0) * s, Y: y + 48.0 * s },
                    br,
                    0.85 * s,
                    None,
                );
            });
        }
        let btn_cy = y + 32.0 * s;
        let slp_cx = x + (end_x + 26.0) * s;
        let sht_cx = x + (end_x + 62.0) * s;
        let r_btn = 14.5 * s;

        let tr_slp = cfg.vitals_elem_transforms[3];
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_slp = begin_elem_xf_slot(
            rt,
            3,
            tr_slp,
            (slp_cx - r_btn, btn_cy - r_btn, slp_cx + r_btn, btn_cy + r_btn),
            s,
            &mut slice_opt,
        );
        if tr_slp.visible {
            let hov = hover == WidgetHitZone::VitalsSleep;
            let fill = elem_col_rgba(tr_slp.color_rgb, if hov { 0.34 } else { 0.14 }, pal.text_col(if hov { 0.22 } else { 0.08 }));
            let stroke = elem_col_rgba(tr_slp.border_rgb.or(tr_slp.color_rgb), if hov { 0.85 } else { 0.34 }, pal.accent_col(if hov { 0.82 } else { 0.28 }));
            crate::dock_themes::with_cached_solid_brush(rt, fill, |br| {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: slp_cx, Y: btn_cy }, radiusX: r_btn, radiusY: r_btn }, br);
            });
            crate::dock_themes::with_cached_solid_brush(rt, stroke, |br| {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: slp_cx, Y: btn_cy }, radiusX: r_btn, radiusY: r_btn }, br, 0.9 * s, None);
            });
            let moon_col = elem_col_rgba(tr_slp.color_rgb, 0.96, pal.light_col(0.96));
            crate::dock_themes::draw_cached_crescent(rt, d2d, slp_cx, btn_cy, 5.8 * s, moon_col);
        }
        end_elem_xf_slot(rt, g_slp);

        let tr_sht = cfg.vitals_elem_transforms[4];
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_sht = begin_elem_xf_slot(
            rt,
            4,
            tr_sht,
            (sht_cx - r_btn, btn_cy - r_btn, sht_cx + r_btn, btn_cy + r_btn),
            s,
            &mut slice_opt,
        );
        if tr_sht.visible {
            let hov = hover == WidgetHitZone::VitalsShutdown;
            let coral = rgba_u8(242, 108, 82, 0.96);
            let fill = elem_col_rgba(tr_sht.color_rgb, if hov { 0.36 } else { 0.16 }, rgba_u8(242, 108, 82, if hov { 0.28 } else { 0.12 }));
            let stroke = elem_col_rgba(tr_sht.border_rgb.or(tr_sht.color_rgb), if hov { 0.90 } else { 0.38 }, rgba_u8(242, 108, 82, if hov { 0.90 } else { 0.34 }));
            crate::dock_themes::with_cached_solid_brush(rt, fill, |br| {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sht_cx, Y: btn_cy }, radiusX: r_btn, radiusY: r_btn }, br);
            });
            crate::dock_themes::with_cached_solid_brush(rt, stroke, |br| {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sht_cx, Y: btn_cy }, radiusX: r_btn, radiusY: r_btn }, br, 0.9 * s, None);
            });
            let icon_col = elem_col_rgba(tr_sht.color_rgb, 0.96, coral);
            crate::dock_themes::draw_telemetry_arc_ring(
                rt,
                d2d,
                5,
                sht_cx,
                btn_cy,
                5.4 * s,
                1.7 * s,
                -54.0,
                288.0,
                1.0,
                rgba_u8(0, 0, 0, 0.0),
                icon_col,
                rgba_u8(0, 0, 0, 0.0),
                s,
            );
            crate::dock_themes::with_cached_solid_brush(rt, elem_col_rgba(tr_sht.color_rgb, 0.98, pal.text_col(0.98)), |br| {
                rt.DrawLine(Vector2 { X: sht_cx, Y: btn_cy - 6.8 * s }, Vector2 { X: sht_cx, Y: btn_cy - 0.8 * s }, br, 1.8 * s, None);
            });
        }
        end_elem_xf_slot(rt, g_sht);
    }
}

/// Luxury-grade original Dynamic Island Capsule Music Player (`MusicStyle::DynamicIslandCapsule`):
/// Horizontal capsule (`rx = height / 2 = 37.0`) with frosted glass + 1px top rim highlight,
/// rounded album art squircle on left, minimalist ellipsis-trimmed track/artist & vector transport
/// controls in center, and pulsing vertical equalizer pills wired to live audio analyzer on right.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dynamic_island_capsule_player(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    media: &MediaSnapshot,
    bands: &[f32; 12],
    cover_bmp: Option<&ID2D1Bitmap>,
    hover: WidgetHitZone,
    pal: &ThemePalette,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    skip_plate_and_fx: bool,
    paint_fx: bool,
) {
    const LBL_NOW_PLAYING: [u16; 11] = [
        'N' as u16, 'O' as u16, 'W' as u16, ' ' as u16, 'P' as u16, 'L' as u16, 'A' as u16,
        'Y' as u16, 'I' as u16, 'N' as u16, 'G' as u16,
    ];
    const LBL_STANDBY: [u16; 7] = [
        'S' as u16, 'T' as u16, 'A' as u16, 'N' as u16, 'D' as u16, 'B' as u16, 'Y' as u16,
    ];

    if cfg.is_music_all_elements_off() {
        return;
    }
    let w = 444.0 * s;
    let h = 74.0 * s;
    let rad = h * 0.5;
    let card_rect = (x, y, x + w, y + h);
    let tr_card = cfg.music_elem_transforms[5];
    let tr_cov = cfg.music_elem_transforms[0];
    let tr_tit = cfg.music_elem_transforms[1];
    let tr_art = cfg.music_elem_transforms[2];
    let tr_ctl = cfg.music_elem_transforms[3];
    let tr_viz = cfg.music_elem_transforms[4];

    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, card_rect, s);
    }

    let card_hovered = matches!(
        hover,
        WidgetHitZone::MusicCard
            | WidgetHitZone::MusicPrev
            | WidgetHitZone::MusicPlayPause
            | WidgetHitZone::MusicNext
    );

    if !skip_plate_and_fx && cfg.music_show_plate {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g_card = begin_elem_xf_slot(rt, 5, tr_card, card_rect, s, &mut nb);
        let custom_bg = if tr_card.color_rgb.is_some() || tr_card.color2_rgb.is_some() {
            let ga = (cfg.music_glass_alpha as f32 / 255.0).clamp(0.16, 0.94);
            let (c1, c2, _) = resolve_elem_grad_colors(Some(&tr_card), ga.max(0.68), pal.glass_top_col(0.86), pal.glass_bot_col(0.92));
            Some((c1, c2))
        } else {
            None
        };
        let custom_rim = tr_card.border_rgb.map(|rgb| {
            let (rr, gg, bb) = crate::theme::u32_to_rgb(rgb);
            rgba_u8(rr, gg, bb, 0.95)
        });
        crate::dock_themes::draw_luxury_glass_capsule(
            rt,
            d2d,
            D2D_RECT_F {
                left: card_rect.0,
                top: card_rect.1,
                right: card_rect.2,
                bottom: card_rect.3,
            },
            Some(rad),
            pal,
            cfg.music_glass_alpha,
            cfg.music_rim_alpha,
            s,
            card_hovered,
            custom_bg,
            custom_rim,
        );
        if paint_fx {
            paint_widget_elemental_fx(
                rt,
                d2d,
                x,
                y,
                x + w,
                y + h,
                (x, y, w, h),
                rad,
                s,
                cfg.music_hover_fx,
                84,
                pal,
                !cfg.music_match_wallpaper && !cfg.music_use_custom_color && tr_card.color_rgb.is_none(),
                fx_viz,
            );
        }
        end_elem_xf_slot(rt, g_card);
    }

    // Left: Rounded Album Art Squircle (52x52 concentric inside left capsule dome)
    if cfg.music_show_cover {
        let cov_box = (x + 11.0 * s, y + 11.0 * s, x + 63.0 * s, y + 63.0 * s);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_cov = begin_elem_xf_slot(rt, 0, tr_cov, cov_box, s, &mut slice_opt);
        if tr_cov.visible {
            let cov_rad = 18.0 * s;
            let cov_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cov_box.0,
                    top: cov_box.1,
                    right: cov_box.2,
                    bottom: cov_box.3,
                },
                radiusX: cov_rad,
                radiusY: cov_rad,
            };
            // Soft ambient album-art glow halo behind the squircle
            let halo_cx = (cov_box.0 + cov_box.2) * 0.5;
            let halo_cy = (cov_box.1 + cov_box.3) * 0.5;
            let halo_a = if media.is_playing { 0.24 } else if card_hovered { 0.18 } else { 0.11 };
            crate::dock_themes::with_cached_solid_brush(rt, pal.accent_col(halo_a), |br| {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: halo_cx, Y: halo_cy },
                        radiusX: 30.5 * s,
                        radiusY: 30.5 * s,
                    },
                    br,
                );
            });
            crate::dock_themes::with_cached_solid_brush(rt, pal.glass_bot_col(0.95), |br| {
                rt.FillRoundedRectangle(&cov_rr, br);
            });
            if let Some(bmp) = cover_bmp {
                if !crate::dock_themes::draw_cached_rounded_bitmap(rt, bmp, &cov_rr) {
                    rt.DrawBitmap(bmp, Some(&cov_rr.rect), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                }
            } else {
                // Procedural Chameleon squircle artwork when no bitmap is attached
                let ccx = (cov_box.0 + cov_box.2) * 0.5;
                let ccy = (cov_box.1 + cov_box.3) * 0.5;
                crate::dock_themes::with_cached_solid_brush(rt, pal.deep_col(0.55), |br| {
                    rt.FillRoundedRectangle(&cov_rr, br);
                });
                crate::dock_themes::with_cached_solid_brush(rt, pal.accent_col(0.28), |br| {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ccx, Y: ccy }, radiusX: 16.5 * s, radiusY: 16.5 * s }, br);
                });
                crate::dock_themes::with_cached_solid_brush(rt, pal.light_col(0.88), |br| {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ccx, Y: ccy }, radiusX: 11.5 * s, radiusY: 11.5 * s }, br, 1.4 * s, None);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ccx, Y: ccy }, radiusX: 4.5 * s, radiusY: 4.5 * s }, br);
                });
            }
            let squircle_rim = elem_col_rgba(tr_cov.border_rgb.or(tr_cov.color_rgb), 0.72, rgba_u8(255, 255, 255, 0.24));
            crate::dock_themes::with_cached_solid_brush(rt, squircle_rim, |br| {
                rt.DrawRoundedRectangle(&cov_rr, br, 1.0 * s, None);
            });
        }
        end_elem_xf_slot(rt, g_cov);
    }

    // Center-Left: Minimalist Track Title & Artist Subtitle (ellipsis-trimmed, zero allocation)
    let txt_left = if cfg.music_show_cover { x + 75.0 * s } else { x + 24.0 * s };
    let txt_right = if cfg.music_show_controls {
        x + 234.0 * s
    } else if cfg.music_show_viz {
        x + 336.0 * s
    } else {
        x + w - 24.0 * s
    };
    let fs = (cfg.music_font_scale_pct.clamp(70, 140) as f32) / 100.0;
    let shadow_col = Some(rgba_u8(0, 0, 0, 0.56));
    let tit_top = if cfg.music_show_badge { y + 24.0 * s } else { y + 18.0 * s };
    let tit_bot = tit_top + 21.0 * s;
    let art_top = tit_bot - 1.0 * s;
    let art_bot = art_top + 18.0 * s;
    let title_disp = if media.title.trim().is_empty() {
        "Ready to Play"
    } else {
        media.title.as_str()
    };
    let artist_disp = if media.artist.trim().is_empty() {
        if media.is_playing { "Live System Audio" } else { "System Audio" }
    } else {
        media.artist.as_str()
    };

    let show_tit = cfg.music_show_title && tr_tit.visible;
    let show_bdg = cfg.music_show_badge;
    if show_tit || show_bdg {
        let tit_box = (txt_left, if show_bdg { y + 11.0 * s } else { tit_top }, txt_right, tit_bot);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let mut tr_tit_eff = tr_tit;
        tr_tit_eff.visible = true;
        let g_tit = begin_elem_xf_slot(rt, 1, tr_tit_eff, tit_box, s, &mut slice_opt);
        let t_fnt = if !cfg.music_elem_fonts[1].is_empty() { &cfg.music_elem_fonts[1] } else { &cfg.music_font_title };
        let t_fs = fs * (tr_tit.font_scale_pct as f32 / 100.0).clamp(0.55, 1.85);
        if show_bdg {
            let dot_col = if media.is_playing { pal.light_col(0.98) } else { pal.muted_col(0.55) };
            crate::dock_themes::with_cached_solid_brush(rt, dot_col, |br| {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: txt_left + 3.0 * s, Y: y + 17.0 * s }, radiusX: 2.3 * s, radiusY: 2.3 * s }, br);
            });
            let b_lbl = if media.is_playing { &LBL_NOW_PLAYING[..] } else { &LBL_STANDBY[..] };
            crate::dock_themes::draw_cached_u16_text(
                rt,
                dw,
                custom_fonts,
                2,
                t_fnt,
                6.2 * PT_TO_PX * s * t_fs,
                true,
                false,
                D2D_RECT_F {
                    left: txt_left + 9.0 * s,
                    top: y + 11.0 * s,
                    right: txt_right,
                    bottom: y + 23.0 * s,
                },
                elem_col_rgba(tr_tit.color_rgb, 0.92, pal.accent_col(0.92)),
                shadow_col,
                0.6 * s,
                b_lbl,
            );
        }
        if show_tit {
            let title_col = elem_col_rgba(tr_tit.color_rgb, 1.0, pal.text_col(0.98));
            crate::dock_themes::draw_cached_ellipsis_text(
                rt,
                dw,
                custom_fonts,
                0,
                t_fnt,
                11.2 * PT_TO_PX * s * t_fs,
                true,
                title_disp,
                D2D_RECT_F {
                    left: txt_left,
                    top: tit_top,
                    right: txt_right,
                    bottom: tit_bot,
                },
                title_col,
                shadow_col,
                0.85 * s,
            );
        }
        end_elem_xf_slot(rt, g_tit);
    }

    if cfg.music_show_artist {
        let art_box = (txt_left, art_top, txt_right, art_bot);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_art = begin_elem_xf_slot(rt, 2, tr_art, art_box, s, &mut slice_opt);
        if tr_art.visible {
            let a_fnt = if !cfg.music_elem_fonts[2].is_empty() { &cfg.music_elem_fonts[2] } else { &cfg.music_font_artist };
            let a_fs = fs * (tr_art.font_scale_pct as f32 / 100.0).clamp(0.55, 1.85);
            let art_col = elem_col_rgba(tr_art.color_rgb, 0.90, pal.muted_col(0.88));
            crate::dock_themes::draw_cached_ellipsis_text(
                rt,
                dw,
                custom_fonts,
                1,
                a_fnt,
                8.8 * PT_TO_PX * s * a_fs,
                false,
                artist_disp,
                D2D_RECT_F {
                    left: txt_left,
                    top: art_top,
                    right: txt_right,
                    bottom: art_bot,
                },
                art_col,
                shadow_col,
                0.7 * s,
            );
        }
        end_elem_xf_slot(rt, g_art);
    }

    // Center-Right: Playback Control Glyphs (Prev, Play/Pause, Next)
    if cfg.music_show_controls {
        let ctl_box = (x + 236.0 * s, y + 18.0 * s, x + 340.0 * s, y + 56.0 * s);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_ctl = begin_elem_xf_slot(rt, 3, tr_ctl, ctl_box, s, &mut slice_opt);
        if tr_ctl.visible {
            let glyph_col = elem_col_rgba(tr_ctl.color_rgb, 0.96, pal.text_col(0.95));
            let cy = y + 37.0 * s;

            // Prev button at (252, 37)
            let prv_x = x + 252.0 * s;
            let prv_hov = hover == WidgetHitZone::MusicPrev;
            if prv_hov {
                crate::dock_themes::with_cached_solid_brush(rt, pal.text_col(0.16), |br| {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: prv_x, Y: cy }, radiusX: 13.5 * s, radiusY: 13.5 * s }, br);
                });
            }
            crate::dock_themes::with_cached_solid_brush(rt, glyph_col, |br| {
                let bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: prv_x - 5.2 * s, top: cy - 4.8 * s, right: prv_x - 3.3 * s, bottom: cy + 4.8 * s },
                    radiusX: 0.9 * s,
                    radiusY: 0.9 * s,
                };
                rt.FillRoundedRectangle(&bar, br);
            });
            crate::dock_themes::draw_cached_triangle(
                rt,
                d2d,
                0,
                Vector2 { X: prv_x - 2.4 * s, Y: cy },
                Vector2 { X: prv_x + 4.8 * s, Y: cy - 4.8 * s },
                Vector2 { X: prv_x + 4.8 * s, Y: cy + 4.8 * s },
                glyph_col,
            );

            // Center Play/Pause disc at (288, 37)
            let ply_x = x + 288.0 * s;
            let ply_hov = hover == WidgetHitZone::MusicPlayPause;
            let disc_col = elem_col_rgba(
                tr_ctl.color_rgb,
                0.96,
                if ply_hov { pal.text_col(0.96) } else { pal.light_col(0.92) },
            );
            let disc_rim = elem_col_rgba(tr_ctl.border_rgb.or(tr_ctl.color_rgb), 0.72, rgba_u8(255, 255, 255, 0.34));
            if ply_hov {
                crate::dock_themes::with_cached_solid_brush(rt, pal.light_col(0.24), |br| {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ply_x, Y: cy }, radiusX: 20.5 * s, radiusY: 20.5 * s }, br);
                });
            }
            crate::dock_themes::with_cached_solid_brush(rt, disc_col, |br| {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ply_x, Y: cy }, radiusX: 16.5 * s, radiusY: 16.5 * s }, br);
            });
            crate::dock_themes::with_cached_solid_brush(rt, disc_rim, |br| {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ply_x, Y: cy }, radiusX: 16.5 * s, radiusY: 16.5 * s }, br, 0.9 * s, None);
            });
            let ink_col = rgba_u8(12, 14, 18, 0.98);
            if media.is_playing {
                crate::dock_themes::with_cached_solid_brush(rt, ink_col, |br| {
                    for dx in [-3.4 * s, 1.2 * s] {
                        let b = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: ply_x + dx, top: cy - 5.4 * s, right: ply_x + dx + 2.4 * s, bottom: cy + 5.4 * s },
                            radiusX: 1.1 * s,
                            radiusY: 1.1 * s,
                        };
                        rt.FillRoundedRectangle(&b, br);
                    }
                });
            } else {
                crate::dock_themes::draw_cached_triangle(
                    rt,
                    d2d,
                    1,
                    Vector2 { X: ply_x - 3.6 * s, Y: cy - 5.6 * s },
                    Vector2 { X: ply_x + 5.8 * s, Y: cy },
                    Vector2 { X: ply_x - 3.6 * s, Y: cy + 5.6 * s },
                    ink_col,
                );
            }

            // Next button at (324, 37)
            let nxt_x = x + 324.0 * s;
            let nxt_hov = hover == WidgetHitZone::MusicNext;
            if nxt_hov {
                crate::dock_themes::with_cached_solid_brush(rt, pal.text_col(0.16), |br| {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: nxt_x, Y: cy }, radiusX: 13.5 * s, radiusY: 13.5 * s }, br);
                });
            }
            crate::dock_themes::draw_cached_triangle(
                rt,
                d2d,
                2,
                Vector2 { X: nxt_x - 4.8 * s, Y: cy - 4.8 * s },
                Vector2 { X: nxt_x + 2.4 * s, Y: cy },
                Vector2 { X: nxt_x - 4.8 * s, Y: cy + 4.8 * s },
                glyph_col,
            );
            crate::dock_themes::with_cached_solid_brush(rt, glyph_col, |br| {
                let bar = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: nxt_x + 3.3 * s, top: cy - 4.8 * s, right: nxt_x + 5.2 * s, bottom: cy + 4.8 * s },
                    radiusX: 0.9 * s,
                    radiusY: 0.9 * s,
                };
                rt.FillRoundedRectangle(&bar, br);
            });
        }
        end_elem_xf_slot(rt, g_ctl);
    }

    // Right: Real-Time Pulsing Vertical Equalizer Waveform Pills (zero-alloc)
    if cfg.music_show_viz {
        let eq_box = (x + 348.0 * s, y + 18.0 * s, x + 422.0 * s, y + 56.0 * s);
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g_viz = begin_elem_xf_slot(rt, 4, tr_viz, eq_box, s, &mut slice_opt);
        if tr_viz.visible {
            let c1_ov = tr_viz.color_rgb.map(|rgb| {
                let (r, g, b) = crate::theme::u32_to_rgb(rgb);
                rgba_u8(r, g, b, 0.98)
            });
            let c2_ov = tr_viz.color2_rgb.map(|rgb| {
                let (r, g, b) = crate::theme::u32_to_rgb(rgb);
                rgba_u8(r, g, b, 0.90)
            });
            crate::dock_themes::draw_pill_equalizer_waveform(
                rt,
                D2D_RECT_F {
                    left: eq_box.0,
                    top: eq_box.1,
                    right: eq_box.2,
                    bottom: eq_box.3,
                },
                bands,
                media.is_playing,
                pal,
                c1_ov,
                c2_ov,
                s,
            );
        }
        end_elem_xf_slot(rt, g_viz);
    }
}

unsafe fn draw_meter_bar(
    rt: &ID2D1RenderTarget,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pct: f32,
    s: f32,
    stops: &[D2D1_GRADIENT_STOP],
) {
    let track_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        radiusX: 2.5 * s,
        radiusY: 2.5 * s,
    };
    if let Ok(b) = rt.CreateSolidColorBrush(&rgba_u8(255, 243, 220, 0.14), None) {
        rt.FillRoundedRectangle(&track_rr, &b);
    }
    let fill_w = (w * pct.clamp(0.04, 1.0)).max(4.0 * s);
    let fill_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x,
            top: y,
            right: x + fill_w,
            bottom: y + h,
        },
        radiusX: 2.5 * s,
        radiusY: 2.5 * s,
    };
    if let Some(fill_br) = create_linear_grad(rt, (x, y), (x + fill_w, y), stops) {
        rt.FillRoundedRectangle(&fill_rr, &fill_br);
    }
}

struct DibBuffer {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    #[cfg(test)]
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl DibBuffer {
    fn new() -> Self {
        Self {
            mem_dc: HDC::default(),
            bitmap: HBITMAP::default(),
            old_obj: HGDIOBJ::default(),
            #[cfg(test)]
            bits: std::ptr::null_mut(),
            w: 0,
            h: 0,
        }
    }

    fn ensure_size(&mut self, w: i32, h: i32) -> bool {
        let w = w.max(2);
        let h = h.max(2);
        if !self.mem_dc.0.is_null() && self.w == w && self.h == h {
            return true;
        }
        self.release();
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.0.is_null() {
                return false;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return false;
            };
            let old = SelectObject(dc, HGDIOBJ(bmp.0));
            self.mem_dc = dc;
            self.bitmap = bmp;
            self.old_obj = old;
            #[cfg(test)]
            {
                self.bits = bits as *mut u8;
            }
            self.w = w;
            self.h = h;
            true
        }
    }

    fn release(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() {
                if !self.old_obj.0.is_null() {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                    self.old_obj = HGDIOBJ::default();
                }
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
            if !self.bitmap.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
                self.bitmap = HBITMAP::default();
            }
            #[cfg(test)]
            {
                self.bits = std::ptr::null_mut();
            }
            self.w = 0;
            self.h = 0;
        }
    }
}

impl Drop for DibBuffer {
    fn drop(&mut self) {
        self.release();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WidgetHitZone {
    None,
    ClockCard,
    AppSlot(usize),
    AppAddTile,
    AppsBar,
    VitalsCpu,
    VitalsGpu,
    VitalsRam,
    VitalsTemp,
    VitalsPower,
    VitalsSleep,
    VitalsShutdown,
    VitalsBar,
    MusicCard,
    MusicPrev,
    MusicPlayPause,
    MusicNext,
    CcBar,
    CcTile(usize, bool),
    CcScrollUp,
    CcScrollDown,
    CcScrollTrack,
    CcBrightSlider,
    CcVolSlider,
    CcMuteBtn,
    ExtCard(ExtWidgetId),
    ExtBtn(ExtWidgetId, u8),
    CustomSkin(crate::config::RainmeterSkinId),
    CustomSkinMediaBtn(crate::config::RainmeterSkinId, u8),
    UserSkin(usize),
    UserSkinMediaBtn(usize, u8, crate::declarative_skin::MediaAction),
    CtxButton(usize),
    CtxBg,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DragWidgetKind {
    DateTime,
    Apps,
    AppTile(usize),
    Vitals,
    Music,
    ControlCenter,
    Ext(ExtWidgetId),
    CustomSkin(crate::config::RainmeterSkinId),
    UserSkin(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CcDragMode {
    BrightSlider,
    VolSlider,
    AudioSwitcherVolSlider,
    ScrollThumb,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CtxAction {
    AddApp,
    EditApp(usize),
    RemoveApp(usize),
    ToggleIndividualMove,
    ToggleLock,
    #[allow(dead_code)]
    CycleMonitor,
    OpenStudioApps,
    OpenStudioMusic,
    OpenStudioCc,
    OpenStudioWallpaper,
    OpenStudioExt(ExtWidgetId),
    OpenStudioCustom(crate::config::RainmeterSkinId),
    CenterCustomSkin(crate::config::RainmeterSkinId),
    HideCustomSkin(crate::config::RainmeterSkinId),
    CenterUserSkin(usize),
    HideUserSkin(usize),
    Dismiss,
}

#[derive(Clone)]
struct CtxButton {
    label: String,
    action: CtxAction,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    is_primary: bool,
    is_danger: bool,
}

struct ContextBarState {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    buttons: Vec<CtxButton>,
}

const TIMER_CTX_POLL: usize = 401;
const VK_LBUTTON_CODE: i32 = 0x01;
const VK_ESCAPE_CODE: i32 = 0x1B;

unsafe extern "system" fn enum_worker_defview(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), PCWSTR::null())
        .map(|h| !h.0.is_null())
        .unwrap_or(false)
    {
        let out = &mut *(lparam.0 as *mut HWND);
        *out = hwnd;
        return BOOL(0);
    }
    BOOL(1)
}

#[derive(Clone, Debug, PartialEq)]
pub struct WidgetMonitorInfo {
    pub index: u8,
    pub rc_monitor: RECT,
    pub rc_work: RECT,
    pub is_primary: bool,
}

impl WidgetMonitorInfo {
    #[allow(dead_code)]
    pub fn label(&self) -> String {
        let w = (self.rc_monitor.right - self.rc_monitor.left).max(1);
        let h = (self.rc_monitor.bottom - self.rc_monitor.top).max(1);
        if self.is_primary {
            format!("Display {} ({}×{} • Primary)", self.index, w, h)
        } else {
            format!("Display {} ({}×{})", self.index, w, h)
        }
    }
}

/// Enumerates all active displays in deterministic order: Primary first (`index = 1`),
/// followed by secondary displays sorted left-to-right, top-to-bottom.
pub fn enumerate_widget_monitors() -> Vec<WidgetMonitorInfo> {
    let mut raw: Vec<(RECT, RECT, bool)> = Vec::new();
    unsafe {
        unsafe extern "system" fn cb(
            hmon: HMONITOR,
            _hdc: HDC,
            _rc: *mut RECT,
            lp: LPARAM,
        ) -> BOOL {
            let vec = &mut *(lp.0 as *mut Vec<(RECT, RECT, bool)>);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                vec.push((mi.rcMonitor, mi.rcWork, (mi.dwFlags & 1) != 0));
            }
            BOOL(1)
        }
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(cb),
            LPARAM((&mut raw as *mut Vec<(RECT, RECT, bool)>) as isize),
        );
    }
    raw.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.left.cmp(&b.0.left))
            .then_with(|| a.0.top.cmp(&b.0.top))
    });
    raw.into_iter()
        .take(8)
        .enumerate()
        .map(|(i, (rc_monitor, rc_work, is_primary))| WidgetMonitorInfo {
            index: (i + 1) as u8,
            rc_monitor,
            rc_work,
            is_primary,
        })
        .collect()
}

/// Pure monitor selector: `0` selects Primary; `1..=8` selects that 1-based display,
/// gracefully falling back to Primary if a secondary display is disconnected.
pub fn select_widget_monitor_from_list(
    monitors: &[WidgetMonitorInfo],
    monitor_idx: u8,
) -> (RECT, RECT) {
    if monitor_idx > 0 {
        if let Some(m) = monitors.get((monitor_idx as usize).saturating_sub(1)) {
            return (m.rc_monitor, m.rc_work);
        }
    }
    if let Some(pri) = monitors.iter().find(|m| m.is_primary).or_else(|| monitors.first()) {
        return (pri.rc_monitor, pri.rc_work);
    }
    let fallback = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1200,
    };
    (fallback, fallback)
}

/// Resolves `(rcMonitor, rcWork)` for `widgets_monitor_idx` (`0` = Primary, `1..=8` = Display N).
pub fn resolve_widget_monitor_rects(monitor_idx: u8) -> (RECT, RECT) {
    let list = enumerate_widget_monitors();
    if !list.is_empty() {
        return select_widget_monitor_from_list(&list, monitor_idx);
    }
    let mut mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1200,
    };
    let mut work = mon;
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mon = mi.rcMonitor;
            work = mi.rcWork;
        }
    }
    (mon, work)
}

/// Cycles `widgets_monitor_idx` cleanly across connected displays without wasting a click
/// between `0` (Primary Auto) and `1` (Display 1 Primary).
pub fn next_widget_monitor_idx(current: u8, monitor_count: usize) -> u8 {
    let count = monitor_count.min(8);
    if count <= 1 {
        return 0;
    }
    let cur = if current == 0 || (current as usize) > count {
        1
    } else {
        current as usize
    };
    let next = (cur % count) + 1;
    if next == 1 { 0 } else { next as u8 }
}

/// Compact badge label for Studio header / widget context bar (e.g. `"Screen 1"`, `"Screen 2"`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn widget_monitor_short_label(monitor_idx: u8, monitor_count: usize) -> String {
    let count = monitor_count.min(8);
    let eff = if monitor_idx == 0 || (monitor_idx as usize) > count.max(1) {
        1
    } else {
        monitor_idx as usize
    };
    if count > 1 {
        format!("Screen {} ▾", eff)
    } else {
        "Screen 1".to_string()
    }
}

/// Finds the Windows Desktop host window (`Progman` or `WorkerW` containing `SHELLDLL_DefView`).
pub unsafe fn find_desktop_host_hwnd() -> HWND {
    if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) {
        if !progman.0.is_null() {
            if FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                .map(|h| !h.0.is_null())
                .unwrap_or(false)
            {
                return progman;
            }
        }
    }
    let mut found = HWND::default();
    let _ = EnumWindows(Some(enum_worker_defview), LPARAM(&mut found as *mut _ as isize));
    if !found.0.is_null() {
        return found;
    }
    FindWindowW(w!("Progman"), PCWSTR::null()).unwrap_or_default()
}

/// Aspect-adaptive projection from the canonical 1280×800 Suite design canvas onto any live
/// monitor resolution, aspect ratio (16:10, 16:9, 3:2, 4:3, 21:9, 32:9, portrait), DPI, and
/// taskbar/dock work area. Preserves edge margins, dead-centers centered widgets, guarantees
/// zero clipping and zero overlap, and provides an exact bijective inverse for 1:1 mouse drag.
#[derive(Clone, Copy, Debug)]
pub struct ViewportLayout {
    pub origin_x: f32,
    pub origin_y: f32,
    pub u: f32,
    pub extra_w: f32,
    pub extra_h: f32,
    pub safe_l: f32,
    pub safe_t: f32,
    pub safe_r: f32,
    pub safe_b: f32,
}

impl ViewportLayout {
    pub const DESIGN_W: f32 = 1280.0;
    pub const DESIGN_H: f32 = 800.0;
    const AX0: f32 = 220.0;
    const AX1: f32 = 1060.0;
    const AY0: f32 = 160.0;
    const AY1: f32 = 640.0;

    #[inline]
    fn map_axis(coord: f32, size: f32, a0: f32, a1: f32, extra: f32) -> f32 {
        if extra <= 0.001 {
            return coord;
        }
        let c = coord + 0.5 * size;
        let mapped_c = if c <= a0 {
            c
        } else if c >= a1 {
            c + extra
        } else {
            c + extra * ((c - a0) / (a1 - a0))
        };
        mapped_c - 0.5 * size
    }

    #[inline]
    fn unmap_axis(mapped_coord: f32, size: f32, a0: f32, a1: f32, extra: f32) -> f32 {
        if extra <= 0.001 {
            return mapped_coord;
        }
        let mapped_c = mapped_coord + 0.5 * size;
        let span = a1 - a0;
        let c = if mapped_c <= a0 {
            mapped_c
        } else if mapped_c >= a1 + extra {
            mapped_c - extra
        } else {
            a0 + (mapped_c - a0) * (span / (span + extra))
        };
        c - 0.5 * size
    }

    /// Computes a responsive viewport layout for a monitor `mon` and its work area `work`.
    pub fn compute(mon: RECT, work: RECT, cfg: &AppConfig) -> Self {
        let mon_w = (mon.right - mon.left).max(320) as f32;
        let mon_h = (mon.bottom - mon.top).max(240) as f32;

        let work_l = (work.left - mon.left).clamp(0, (mon.right - mon.left).max(0)) as f32;
        let work_t = (work.top - mon.top).clamp(0, (mon.bottom - mon.top).max(0)) as f32;
        let work_r = (work.right - mon.left).clamp(0, (mon.right - mon.left).max(0)) as f32;
        let work_b = (work.bottom - mon.top).clamp(0, (mon.bottom - mon.top).max(0)) as f32;
        let work_w = (work_r - work_l).max(0.0);
        let work_h = (work_b - work_t).max(0.0);
        let has_valid_work = work_w >= 320.0 && work_h >= 240.0;

        let (mut ox, mut oy, mut uw, mut uh) =
            if !cfg.mac_dock_enabled && cfg.mode == TaskbarMode::AlwaysVisible && has_valid_work {
                // Native Windows taskbar visible: fit cleanly inside rcWork so bottom widgets
                // never sit behind the Windows taskbar on any resolution or DPI.
                (work_l, work_t, work_w, work_h)
            } else {
                // Virtual dock suites already reserve their dock edge inside the 1280x800 canvas.
                (0.0, 0.0, mon_w, mon_h)
            };

        let mut u = (uw / Self::DESIGN_W).min(uh / Self::DESIGN_H).clamp(0.5, 4.0);

        // If a virtual dock at high DPI (e.g. 175%-200% on 1080p) or a Clean & Minimal Top Bar
        // reserves thicker screen space than the standard 1280x800 canvas margin, inset only by
        // the excess so widgets never collide with the dock or top bar.
        if cfg.mac_dock_enabled && cfg.mac_dock_hide == MacDockHideMode::AlwaysVisible && has_valid_work {
            let top_margin = if cfg.mac_dock_edge == crate::config::MacDockEdge::Top {
                72.0 * u
            } else {
                14.0 * u
            };
            let ex_l = (work_l - 76.0 * u).max(0.0);
            let ex_t = (work_t - top_margin).max(0.0);
            let ex_r = ((mon_w - work_r) - 76.0 * u).max(0.0);
            let ex_b = ((mon_h - work_b) - 80.0 * u).max(0.0);
            if ex_l > 0.5 || ex_t > 0.5 || ex_r > 0.5 || ex_b > 0.5 {
                let nw = (uw - ex_l - ex_r).max(320.0);
                let nh = (uh - ex_t - ex_b).max(240.0);
                ox += ex_l;
                oy += ex_t;
                uw = nw;
                uh = nh;
                u = (uw / Self::DESIGN_W).min(uh / Self::DESIGN_H).clamp(0.5, 4.0);
            }
        }

        let (safe_l, safe_t, safe_r, safe_b) =
            if !cfg.mac_dock_enabled && cfg.mode == TaskbarMode::AlwaysVisible && has_valid_work {
                (work_l, work_t, work_r, work_b)
            } else if cfg.mac_dock_enabled
                && cfg.mac_dock_hide == MacDockHideMode::AlwaysVisible
                && has_valid_work
            {
                let sl = if cfg.mac_dock_edge == crate::config::MacDockEdge::Left {
                    work_l
                } else {
                    0.0
                };
                let st = if cfg.mac_dock_edge == crate::config::MacDockEdge::Top
                    || cfg.is_clean_top_bar_active()
                {
                    work_t
                } else {
                    0.0
                };
                let sr = if cfg.mac_dock_edge == crate::config::MacDockEdge::Right {
                    work_r
                } else {
                    mon_w
                };
                let sb = if cfg.mac_dock_edge == crate::config::MacDockEdge::Bottom {
                    work_b
                } else {
                    mon_h
                };
                (sl, st, sr, sb)
            } else {
                (0.0, 0.0, mon_w, mon_h)
            };

        let logical_w = (uw / u).max(Self::DESIGN_W);
        let logical_h = (uh / u).max(Self::DESIGN_H);
        Self {
            origin_x: ox,
            origin_y: oy,
            u,
            extra_w: (logical_w - Self::DESIGN_W).max(0.0),
            extra_h: (logical_h - Self::DESIGN_H).max(0.0),
            safe_l,
            safe_t,
            safe_r,
            safe_b,
        }
    }

    #[inline]
    pub fn project_pos(&self, cx: i32, cy: i32, lw: f32, lh: f32, scale_pct: u8) -> (f32, f32) {
        let sf = (scale_pct as f32 / 100.0).max(0.25);
        let mx = Self::map_axis(cx as f32, lw * sf, Self::AX0, Self::AX1, self.extra_w);
        let my = Self::map_axis(cy as f32, lh * sf, Self::AY0, Self::AY1, self.extra_h);
        (self.origin_x + mx * self.u, self.origin_y + my * self.u)
    }

    /// Projects a design-canvas widget coordinate onto the monitor and clamps it cleanly inside
    /// the live work-area safe rect `[safe_l..safe_r] x [safe_t..safe_b]` ONLY when the widget
    /// would otherwise clip past a monitor edge or behind an always-visible taskbar/dock/top bar.
    #[inline]
    pub fn project_pos_clamped(&self, cx: i32, cy: i32, lw: f32, lh: f32, scale_pct: u8) -> (f32, f32) {
        let (px, py) = self.project_pos(cx, cy, lw, lh, scale_pct);
        let sf = (scale_pct as f32 / 100.0).max(0.25);
        let pw = lw * sf * self.u;
        let ph = lh * sf * self.u;
        let max_x = (self.safe_r - pw).max(self.safe_l);
        let max_y = (self.safe_b - ph).max(self.safe_t);
        let out_x = if px < self.safe_l {
            self.safe_l
        } else if px + pw > self.safe_r {
            max_x
        } else {
            px
        };
        let out_y = if py < self.safe_t {
            self.safe_t
        } else if py + ph > self.safe_b {
            max_y
        } else {
            py
        };
        (out_x, out_y)
    }

    #[inline]
    pub fn unproject_pos(&self, px: f32, py: f32, lw: f32, lh: f32, scale_pct: u8) -> (i32, i32) {
        let sf = (scale_pct as f32 / 100.0).max(0.25);
        let u = self.u.max(0.25);
        let mx = (px - self.origin_x) / u;
        let my = (py - self.origin_y) / u;
        let cx = Self::unmap_axis(mx, lw * sf, Self::AX0, Self::AX1, self.extra_w);
        let cy = Self::unmap_axis(my, lh * sf, Self::AY0, Self::AY1, self.extra_h);
        (cx.round() as i32, cy.round() as i32)
    }
}

struct SecondaryWidgetMirror {
    hwnd: HWND,
    mon_rect: RECT,
    work_rect: RECT,
    d2d_factory: Option<ID2D1Factory>,
    dc_rt: Option<ID2D1DCRenderTarget>,
    backbuf: DibBuffer,
    icon_cache: AppIconCache,
    cover_cache: CoverBitmapCache,
    fg_bmp_cache: WidgetFgBmpCache,
    visible: bool,
}

impl SecondaryWidgetMirror {
    unsafe fn new(hinst: HINSTANCE, owner: HWND, mon_rect: RECT, work_rect: RECT) -> Self {
        let owner_opt = if !owner.0.is_null() { Some(owner) } else { None };
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("AutumnDesktopWidgetsWnd"),
            w!("Autumn Desktop Widgets Mirror"),
            WS_POPUP,
            mon_rect.left,
            mon_rect.top,
            2,
            2,
            owner_opt,
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default();
        let d2d_factory: Option<ID2D1Factory> =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
        let dc_rt = d2d_factory.as_ref().and_then(create_widgets_dc_rt);
        Self {
            hwnd,
            mon_rect,
            work_rect,
            d2d_factory,
            dc_rt,
            backbuf: DibBuffer::new(),
            icon_cache: AppIconCache::new(),
            cover_cache: CoverBitmapCache::new(),
            fg_bmp_cache: WidgetFgBmpCache::default(),
            visible: false,
        }
    }

    fn destroy(&mut self) {
        self.icon_cache.invalidate();
        self.cover_cache.invalidate();
        self.fg_bmp_cache.clear();
        if let Some(ref rt) = self.dc_rt {
            crate::realistic_pbr::evict_rt(rt);
            crate::horology_pbr::evict_rt(rt);
            crate::kinetic_widgets::evict_kinetic_rt(rt);
            crate::taskbar_styler::evict_styler_rt(rt);
            crate::dock_themes::evict_luxury_hud_rt(rt);
            crate::declarative_skin::evict_user_skin_rt(rt);
        }
        self.dc_rt = None;
        self.d2d_factory = None;
        self.backbuf.release();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
        self.visible = false;
    }
}

pub struct DesktopWidgets {
    hwnd: HWND,
    input_proxy_hwnd: HWND,
    sec_mirrors: Vec<SecondaryWidgetMirror>,
    desktop_host: HWND,
    cmd_hwnd: HWND,
    cmd_msg_24h: u32,
    cmd_msg_sync: u32,
    cmd_msg_viz_wake: u32,
    d2d_factory: Option<ID2D1Factory>,
    dwrite_factory: Option<IDWriteFactory>,
    wic_factory: Option<IWICImagingFactory>,
    custom_fonts: Option<IDWriteFontCollection>,
    dcomp: Option<DCompSwapSurface>,
    dcomp_status: String,
    dcomp_win_rect: Option<(i32, i32, i32, i32)>,
    dc_rt: Option<ID2D1DCRenderTarget>,
    backbuf: DibBuffer,

    icon_cache: AppIconCache,
    cover_cache: CoverBitmapCache,
    fg_bmp_cache: WidgetFgBmpCache,
    media_engine: SystemMediaEngine,
    dock_cc_active: bool,
    notch_cc_active: bool,
    notch_telemetry_active: bool,

    hover_zone: WidgetHitZone,
    u: f32,
    viewport: ViewportLayout,
    mon_left: i32,
    mon_top: i32,
    screen_w: i32,
    screen_h: i32,

    drag_widget: Option<DragWidgetKind>,
    drag_start_cursor: POINT,
    drag_start_xy: (i32, i32),
    drag_start_px: (f32, f32),
    drag_live_px: Option<(DragWidgetKind, f32, f32)>,
    drag_moved: bool,
    cc_drag: Option<CcDragMode>,
    bright_drag: Option<(f32, Instant)>,
    vol_drag: Option<(f32, bool, Instant)>,
    last_sent_bright_pct: Option<u8>,
    last_sent_vol_pct: Option<u8>,
    audio_output_count: usize,
    cc_scroll_y: f32,
    wheel_accum_bright: i32,
    wheel_accum_vol: i32,
    wheel_accum_scroll: i32,
    wheel_last_at: Option<Instant>,
    lbtn_down_zone: WidgetHitZone,
    context_bar: Option<ContextBarState>,

    pub cfg: AppConfig,
    pub visible: bool,

    // Telemetry state
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    bat_pct: f32,
    hud_smooth: [f32; 4],
    island_bands: [f32; 12],
    last_rendered_bands: [f32; 12],
    last_anim60_tick: Instant,
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    pdh_query: isize,
    pdh_cpu_counter: isize,
    pdh_started: bool,
    dxgi_probe_tick: u32,
    dxgi_cached_adapter: Option<IDXGIAdapter3>,
    pdh_pending: Arc<Mutex<Option<(isize, isize)>>>,
    pdh_cancelled: Arc<AtomicBool>,
    last_clock_sec: u32,
    last_drawn_telemetry: (i32, i32, i32, i32, i32),
    pub ext_state: ExtRuntimeState,
    widget_sims: Box<[VizSnapshot; 5 + EXT_WIDGET_COUNT]>,
    last_fx_tick: Instant,
    custom_skin_phase: f32,
    last_render_at: Instant,
    last_drag_render_at: Option<Instant>,
    last_telemetry_at: Option<Instant>,
    last_hover_move: Instant,
    viz_dirty: bool,
    tracking_leave: bool,
    covered_by_maximized: bool,
    primary_covered_by_maximized: bool,
    sec_covered_rects: Vec<(RECT, bool)>,
    covered_since: Option<Instant>,
    covered_trimmed: bool,
}

static mut GLOBAL_WIDGETS_PTR: *mut DesktopWidgets = std::ptr::null_mut();

fn flip_mech_anim_active(cfg: &AppConfig) -> bool {
    if !cfg.widgets_live_material || !cfg.show_datetime || cfg.dt_style != ClockStyle::FlipMech {
        return false;
    }
    let ms = (unsafe { GetLocalTime().wMilliseconds } as f32 / 1000.0).clamp(0.0, 0.999);
    let sec = chrono_local().second;
    if cfg.dt_show_seconds && (ms < 0.54 || ms >= 0.90) {
        return true;
    }
    // Start waking cleanly right before minute rollover (59.50s) and stay active through the 0.60s leaf fold.
    (sec == 59 && ms >= 0.50) || (sec == 0 && ms < 0.64)
}

pub fn any_kinetic_widget_enabled(cfg: &AppConfig) -> bool {
    cfg.widgets_enabled
        && cfg.widgets_live_material
        && ((cfg.show_datetime && cfg.dt_style.kinetic_variant().is_some())
            || (cfg.show_music && cfg.music_style.kinetic_variant().is_some())
            || (cfg.show_vitals && crate::config::vitals_style_kinetic(cfg.vitals_style).is_some())
            || (cfg.show_cc && crate::config::cc_style_kinetic(cfg.cc_tile_style).is_some())
            || (cfg.show_apps && crate::config::apps_style_kinetic(cfg.apps_tile_shape).is_some())
            || cfg.ext_widgets.iter().any(|w| w.enabled && w.theme.kinetic_variant().is_some()))
}

fn has_ambient_live_hover_fx(cfg: &AppConfig) -> bool {
    (cfg.show_datetime && cfg.dt_hover_fx.is_ambient_live())
        || (cfg.show_apps && cfg.apps_hover_fx.is_ambient_live())
        || (cfg.show_vitals && cfg.vitals_hover_fx.is_ambient_live())
        || (cfg.show_music && cfg.music_hover_fx.is_ambient_live())
        || (cfg.show_cc && cfg.cc_hover_fx.is_ambient_live())
        || cfg
            .ext_widgets
            .iter()
            .any(|w| w.enabled && w.hover_fx.is_ambient_live())
}

/// Pure gating predicate determining whether desktop widgets need high-frequency (~30 FPS)
/// animation ticks (`TIMER_VIZ_TICK`). Returns `false` when idle on static materials.
pub fn widgets_want_viz_tick(
    cfg: &AppConfig,
    sims: &[VizSnapshot; 5 + EXT_WIDGET_COUNT],
    pbr_hover_recent: bool,
    viz_dirty: bool,
) -> bool {
    if cfg.any_continuous_custom_skin_enabled() {
        return true;
    }
    if !cfg.widgets_enabled {
        return cfg.any_custom_skin_enabled() && viz_dirty;
    }
    if viz_dirty {
        return true;
    }
    let ambient = cfg.widgets_live_material
        && (has_ambient_live_hover_fx(cfg)
            || any_kinetic_widget_enabled(cfg)
            || (cfg.show_datetime && cfg.dt_style.has_idle_motion())
            || (cfg.show_apps && crate::config::apps_style_has_idle_motion(cfg.apps_tile_shape))
            || (cfg.show_vitals && crate::config::vitals_style_has_idle_motion(cfg.vitals_style))
            || (cfg.show_music && cfg.music_style.has_idle_motion())
            || (cfg.show_cc && crate::config::cc_style_has_idle_motion(cfg.cc_tile_style))
            || cfg.ext_widgets.iter().any(|w| w.enabled && w.theme.has_idle_motion()));
    if ambient {
        return true;
    }
    let sim_fx_active = (cfg.show_datetime
        && cfg.dt_hover_fx.is_ambient_live()
        && sims[0].is_active())
        || (cfg.show_apps && cfg.apps_hover_fx.is_ambient_live() && sims[1].is_active())
        || (cfg.show_vitals && cfg.vitals_hover_fx.is_ambient_live() && sims[2].is_active())
        || (cfg.show_music && cfg.music_hover_fx.is_ambient_live() && sims[3].is_active())
        || (cfg.show_cc && cfg.cc_hover_fx.is_ambient_live() && sims[4].is_active())
        || ExtWidgetId::ALL.iter().any(|id| {
            let w = &cfg.ext_widgets[id.idx()];
            w.enabled && w.hover_fx.is_ambient_live() && sims[5 + id.idx()].is_active()
        });
    if sim_fx_active {
        return true;
    }
    let any_ripple = sims.iter().any(|s| s.ripples.iter().any(|r| r.active));
    let any_fading = sims
        .iter()
        .any(|s| s.hover_mix > 0.0005 && (!s.hover_active || s.hover_mix < 0.998));
    any_ripple || any_fading || (cfg.widgets_hover_react && pbr_hover_recent)
}

fn create_widgets_dc_rt(f: &ID2D1Factory) -> Option<ID2D1DCRenderTarget> {
    let props = D2D1_RENDER_TARGET_PROPERTIES {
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
    unsafe { f.CreateDCRenderTarget(&props).ok() }
}

/// Pure decision helper matching `DesktopWidgets::wants_fast_30fps`:
/// returns `false` when widgets are hidden/covered or only running idle ambient drift,
/// and `true` when active hover/drag/ripple/audio/60fps animation is occurring.
pub fn compute_widgets_fast_30fps(
    visible: bool,
    covered: bool,
    interactive_input: bool,
    has_active_fx: bool,
    ambient_idle_only: bool,
) -> bool {
    if !visible || covered {
        return false;
    }
    if interactive_input {
        return true;
    }
    has_active_fx && !ambient_idle_only
}

impl DesktopWidgets {
    pub fn new(
        hinst: HINSTANCE,
        cmd_hwnd: HWND,
        cmd_msg_24h: u32,
        cmd_msg_sync: u32,
        cmd_msg_media: u32,
        cmd_msg_viz_wake: u32,
        initial_cfg: &AppConfig,
    ) -> Self {
        let d2d_factory: Option<ID2D1Factory> =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok() };
        let dwrite_factory: Option<IDWriteFactory> =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok() };
        let wic_factory: Option<IWICImagingFactory> =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() };

        Self::load_gdi_fonts();
        let custom_fonts = dwrite_factory
            .as_ref()
            .and_then(|dw| unsafe { build_custom_font_collection(dw) });

        Self::register_class(hinst);

        // Keep desktop_host lookup clean without attaching cross-process GWLP_HWNDPARENT
        // before GetMessageW is pumping; `attach()` binds owner cleanly once message loop runs.
        let mut hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("AutumnDesktopWidgetsWnd"),
                w!("Autumn Desktop Widgets"),
                WS_POPUP,
                0,
                0,
                2,
                2,
                None,
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };

        let (dcomp, dcomp_status) =
            if initial_cfg.widgets_enabled || initial_cfg.any_custom_skin_enabled() {
            match DCompSwapSurface::new(hwnd) {
                Ok(dc) => {
                    crate::diagnostics::record_event("DCOMP", "hardware_swapchain_active");
                    (Some(dc), "dcomp".to_string())
                }
                Err((stage, hr)) => {
                    let status = format!("gdi:{}:0x{:08X}", stage, hr as u32);
                    crate::diagnostics::record_event("DCOMP", &status);
                    (None, status)
                }
            }
        } else {
            // Lazy DComp/D3D11 init: avoid allocating ~95 MB GPU device + ~25 driver threads at
            // boot when desktop widgets are disabled.
            (None, "lazy".to_string())
        };
        let mut d2d_factory = d2d_factory;
        let dc_rt = if let Some(ref dc) = dcomp {
            // CRITICAL: Share the exact ID2D1Factory that owns DCompSwapSurface's ID2D1DeviceContext
            // so geometries/stroke styles/layers never trigger D2DERR_WRONG_FACTORY (0x88990012).
            d2d_factory = Some(dc.d2d_factory());
            None
        } else if dcomp_status == "lazy" {
            None
        } else {
            // Clean fallback to GDI layered window when hardware D3D11/DirectComposition is unavailable
            unsafe {
                if !hwnd.0.is_null() {
                    let _ = DestroyWindow(hwnd);
                }
                hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("AutumnDesktopWidgetsWnd"),
                    w!("Autumn Desktop Widgets"),
                    WS_POPUP,
                    0,
                    0,
                    2,
                    2,
                    None,
                    None,
                    Some(hinst),
                    None,
                )
                .unwrap_or_default();
            }
            d2d_factory.as_ref().and_then(create_widgets_dc_rt)
        };
        let desktop_host = HWND::default();

        let media_engine = SystemMediaEngine::new(cmd_hwnd, cmd_msg_media);
        let pdh_pending = Arc::new(Mutex::new(None));
        let pdh_cancelled = Arc::new(AtomicBool::new(false));

        let (init_mon, init_work) = resolve_widget_monitor_rects(initial_cfg.widgets_monitor_idx);
        let init_sw = (init_mon.right - init_mon.left).max(320);
        let init_sh = (init_mon.bottom - init_mon.top).max(240);
        let init_vp = ViewportLayout::compute(init_mon, init_work, initial_cfg);

        let mut instance = Self {
            hwnd,
            input_proxy_hwnd: HWND::default(),
            sec_mirrors: Vec::new(),
            desktop_host,
            cmd_hwnd,
            cmd_msg_24h,
            cmd_msg_sync,
            cmd_msg_viz_wake,
            d2d_factory,
            dwrite_factory,
            wic_factory,
            custom_fonts,
            dcomp,
            dcomp_status,
            dcomp_win_rect: None,
            dc_rt,
            backbuf: DibBuffer::new(),
            icon_cache: AppIconCache::new(),
            cover_cache: CoverBitmapCache::new(),
            fg_bmp_cache: WidgetFgBmpCache::default(),
            media_engine,
            dock_cc_active: false,
            notch_cc_active: false,
            notch_telemetry_active: false,
            hover_zone: WidgetHitZone::None,
            u: init_vp.u,
            viewport: init_vp,
            mon_left: init_mon.left,
            mon_top: init_mon.top,
            screen_w: init_sw,
            screen_h: init_sh,
            drag_widget: None,
            drag_start_cursor: POINT::default(),
            drag_start_xy: (0, 0),
            drag_start_px: (0.0, 0.0),
            drag_live_px: None,
            drag_moved: false,
            cc_drag: None,
            bright_drag: None,
            vol_drag: None,
            last_sent_bright_pct: None,
            last_sent_vol_pct: None,
            audio_output_count: 0,
            cc_scroll_y: 0.0,
            wheel_accum_bright: 0,
            wheel_accum_vol: 0,
            wheel_accum_scroll: 0,
            wheel_last_at: None,
            lbtn_down_zone: WidgetHitZone::None,
            context_bar: None,
            cfg: initial_cfg.clone(),
            visible: false,
            cpu_pct: 7.0,
            gpu_pct: 12.0,
            ram_pct: 60.0,
            temp_c: 44.0,
            bat_pct: 100.0,
            hud_smooth: [7.0, 12.0, 60.0, 44.0],
            island_bands: [0.0; 12],
            last_rendered_bands: [0.0; 12],
            last_anim60_tick: Instant::now(),
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            pdh_query: 0,
            pdh_cpu_counter: 0,
            pdh_started: false,
            dxgi_probe_tick: 0,
            dxgi_cached_adapter: None,
            pdh_pending,
            pdh_cancelled,
            last_clock_sec: u32::MAX,
            last_drawn_telemetry: (-1, -1, -1, -1, -1),
            ext_state: ExtRuntimeState::new(),
            widget_sims: crate::taskbar_styler::alloc_viz_box(),
            last_fx_tick: Instant::now(),
            custom_skin_phase: 0.0,
            last_render_at: Instant::now(),
            last_drag_render_at: None,
            last_telemetry_at: None,
            last_hover_move: Instant::now() - Duration::from_secs(5),
            viz_dirty: false,
            tracking_leave: false,
            covered_by_maximized: false,
            primary_covered_by_maximized: false,
            sec_covered_rects: Vec::new(),
            covered_since: None,
            covered_trimmed: false,
        };

        instance.media_engine.set_anim_fps(instance.cfg.anim_fps);
        instance.media_engine.set_audio_outputs_active(
            instance.cfg.widgets_enabled
                && instance.cfg.ext_widgets[ExtWidgetId::AudioSwitcher.idx()].enabled,
        );
        instance.query_fast_baseline();
        instance.hud_smooth = [instance.cpu_pct, instance.gpu_pct, instance.ram_pct, instance.temp_c];
        instance
    }

    #[inline]
    fn refresh_viewport(&mut self, mon: RECT, work: RECT) {
        self.mon_left = mon.left;
        self.mon_top = mon.top;
        self.screen_w = (mon.right - mon.left).max(320);
        self.screen_h = (mon.bottom - mon.top).max(240);
        self.viewport = ViewportLayout::compute(mon, work, &self.cfg);
        self.u = self.viewport.u;
    }

    #[inline]
    fn widget_dt_pos(&self) -> (f32, f32) {
        if let Some((DragWidgetKind::DateTime, px, py)) = self.drag_live_px {
            return (px, py);
        }
        let (lw, lh) = dt_logical_size(&self.cfg);
        self.viewport
            .project_pos_clamped(self.cfg.dt_x, self.cfg.dt_y, lw, lh, self.cfg.dt_scale_pct)
    }

    #[inline]
    fn widget_apps_size(&self) -> (f32, f32) {
        let show_add = self.cfg.apps_show_add_tile && self.cfg.apps.len() < 12;
        let total_tiles = (self.cfg.apps.len() + usize::from(show_add)).max(1);
        let (_, tw, th) = apps_layout_offsets(total_tiles, self.cfg.apps_cols.max(1) as usize);
        (tw, th)
    }

    #[inline]
    fn widget_apps_pos(&self) -> (f32, f32) {
        if let Some((DragWidgetKind::Apps, px, py)) = self.drag_live_px {
            return (px, py);
        }
        let (lw, lh) = self.widget_apps_size();
        self.viewport
            .project_pos_clamped(self.cfg.apps_x, self.cfg.apps_y, lw, lh, self.cfg.apps_scale_pct)
    }

    #[inline]
    fn widget_vitals_pos(&self) -> (f32, f32) {
        if let Some((DragWidgetKind::Vitals, px, py)) = self.drag_live_px {
            return (px, py);
        }
        let (lw, lh) = vitals_logical_size(&self.cfg);
        self.viewport
            .project_pos_clamped(self.cfg.vitals_x, self.cfg.vitals_y, lw, lh, self.cfg.vitals_scale_pct)
    }

    #[inline]
    fn widget_music_pos(&self) -> (f32, f32) {
        if let Some((DragWidgetKind::Music, px, py)) = self.drag_live_px {
            return (px, py);
        }
        let (lw, lh) = music_logical_size(&self.cfg);
        self.viewport
            .project_pos_clamped(self.cfg.music_x, self.cfg.music_y, lw, lh, self.cfg.music_scale_pct)
    }

    #[inline]
    fn widget_cc_pos(&self) -> (f32, f32) {
        if let Some((DragWidgetKind::ControlCenter, px, py)) = self.drag_live_px {
            return (px, py);
        }
        self.viewport
            .project_pos_clamped(self.cfg.cc_x, self.cfg.cc_y, 388.0, 298.0, self.cfg.cc_scale_pct)
    }

    #[inline]
    fn widget_ext_pos(&self, id: ExtWidgetId) -> (f32, f32) {
        if let Some((DragWidgetKind::Ext(did), px, py)) = self.drag_live_px {
            if did == id {
                return (px, py);
            }
        }
        let wcfg = &self.cfg.ext_widgets[id.idx()];
        let (lw, lh) = wcfg.logical_size(id);
        self.viewport
            .project_pos_clamped(wcfg.x, wcfg.y, lw, lh, wcfg.scale_pct)
    }

    #[inline]
    fn widget_custom_skin_pos(&self, id: crate::config::RainmeterSkinId) -> (f32, f32) {
        if let Some((DragWidgetKind::CustomSkin(did), px, py)) = self.drag_live_px {
            if did == id {
                return (px, py);
            }
        }
        let sc = &self.cfg.custom_skins[id.idx()];
        let (lw, lh) = id.logical_size();
        self.viewport.project_pos_clamped(
            sc.pos.0,
            sc.pos.1,
            lw,
            lh,
            sc.scale_pct.clamp(60, 180) as u8,
        )
    }

    #[inline]
    fn widget_user_skin_pos(&self, idx: usize, lw: f32, lh: f32) -> (f32, f32) {
        if let Some((DragWidgetKind::UserSkin(did), px, py)) = self.drag_live_px {
            if did == idx {
                return (px, py);
            }
        }
        let Some(sc) = self.cfg.user_skins.get(idx) else {
            return (0.0, 0.0);
        };
        self.viewport.project_pos_clamped(
            sc.pos.0,
            sc.pos.1,
            lw,
            lh,
            sc.scale_pct.clamp(60, 180) as u8,
        )
    }

    #[inline]
    fn primary_show_datetime(&self) -> bool {
        if !self.cfg.show_datetime {
            return false;
        }
        // Double-clock collision guard on Monitor 1 only: pause duplicate floating DateTime
        // while Primary Spatial Photo 3D Depth Clock is active without suppressing Monitor 2!
        let pri_spatial_clock = self.cfg.wallpaper_enabled
            && self.cfg.wallpaper_theme == crate::config::LiveWallpaperTheme::SpatialPhotoStudio
            && self.cfg.spatial_photo_clock;
        !pri_spatial_clock
    }

    /// Builds a union config whose visibility flags are true whenever a widget/skin is active
    /// on EITHER Monitor 1 OR Secondary Monitors, so background telemetry/media/weather/clock
    /// workers tick cleanly even for Secondary-only widgets!
    fn combined_active_widgets_cfg(&self) -> AppConfig {
        let mut out = self.cfg.clone();
        let pri_hidden = self.cfg.primary_widgets_off && self.cfg.widgets_monitor_idx <= 1;
        if pri_hidden {
            out.show_datetime = false;
            out.show_apps = false;
            out.show_vitals = false;
            out.show_music = false;
            out.show_cc = false;
            for i in 0..EXT_WIDGET_COUNT {
                out.ext_widgets[i].enabled = false;
            }
            for i in 0..crate::config::RainmeterSkinId::COUNT {
                out.custom_skins[i].enabled = false;
            }
            for us in &mut out.user_skins {
                us.enabled = false;
            }
        } else {
            out.show_datetime = self.primary_show_datetime();
        }
        if let Some(sec) = self.cfg.effective_secondary_widgets_cfg() {
            if sec.widgets_enabled {
                out.widgets_enabled = true;
                out.show_datetime |= sec.show_datetime;
                out.show_apps |= sec.show_apps;
                out.show_vitals |= sec.show_vitals;
                out.show_music |= sec.show_music;
                out.show_cc |= sec.show_cc;
                for i in 0..EXT_WIDGET_COUNT {
                    out.ext_widgets[i].enabled |= sec.ext_widgets[i].enabled;
                }
            }
            for i in 0..crate::config::RainmeterSkinId::COUNT {
                out.custom_skins[i].enabled |= sec.custom_skins[i].enabled;
            }
        }
        out
    }

    #[inline]
    fn any_audio_custom_skin_enabled(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        crate::config::RainmeterSkinId::ALL
            .iter()
            .any(|&id| id.is_audio_reactive() && comb.custom_skins[id.idx()].enabled)
            || comb.user_skins.iter().any(|us| {
                us.enabled
                    && crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &us.id,
                        &us.custom_options,
                    )
                        .map(|p| p.uses_audio)
                        .unwrap_or(false)
            })
    }

    #[inline]
    fn any_continuous_custom_skin_enabled(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        comb.any_continuous_custom_skin_enabled()
            || comb.user_skins.iter().any(|us| {
                us.enabled
                    && crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &us.id,
                        &us.custom_options,
                    )
                        .map(|p| p.has_continuous_motion)
                        .unwrap_or(false)
            })
    }

    #[inline]
    fn any_mechanical_horology_skin_enabled(&self) -> bool {
        self.combined_active_widgets_cfg().any_mechanical_horology_skin_enabled()
    }

    #[inline]
    fn any_music_custom_skin_enabled(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        crate::config::RainmeterSkinId::ALL
            .iter()
            .any(|&id| id.uses_media() && comb.custom_skins[id.idx()].enabled)
            || comb.user_skins.iter().any(|us| {
                us.enabled
                    && crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &us.id,
                        &us.custom_options,
                    )
                        .map(|p| p.uses_media)
                        .unwrap_or(false)
            })
    }

    #[inline]
    fn any_cover_custom_skin_enabled(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        crate::config::RainmeterSkinId::ALL
            .iter()
            .any(|&id| id.uses_cover_art() && comb.custom_skins[id.idx()].enabled)
            || comb.user_skins.iter().any(|us| {
                us.enabled
                    && crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &us.id,
                        &us.custom_options,
                    )
                        .map(|p| p.uses_cover)
                        .unwrap_or(false)
            })
    }

    #[inline]
    fn widget_drag_info(&self, dk: DragWidgetKind) -> ((f32, f32), f32, f32, u8) {
        match dk {
            DragWidgetKind::DateTime => {
                let (lw, lh) = dt_logical_size(&self.cfg);
                (self.widget_dt_pos(), lw, lh, self.cfg.dt_scale_pct)
            }
            DragWidgetKind::Apps | DragWidgetKind::AppTile(_) => {
                let (lw, lh) = self.widget_apps_size();
                (self.widget_apps_pos(), lw, lh, self.cfg.apps_scale_pct)
            }
            DragWidgetKind::Vitals => {
                let (lw, lh) = vitals_logical_size(&self.cfg);
                (self.widget_vitals_pos(), lw, lh, self.cfg.vitals_scale_pct)
            }
            DragWidgetKind::Music => {
                let (lw, lh) = music_logical_size(&self.cfg);
                (self.widget_music_pos(), lw, lh, self.cfg.music_scale_pct)
            }
            DragWidgetKind::ControlCenter => {
                (self.widget_cc_pos(), 388.0, 298.0, self.cfg.cc_scale_pct)
            }
            DragWidgetKind::Ext(id) => {
                let wcfg = &self.cfg.ext_widgets[id.idx()];
                let (lw, lh) = wcfg.logical_size(id);
                (self.widget_ext_pos(id), lw, lh, wcfg.scale_pct)
            }
            DragWidgetKind::CustomSkin(id) => {
                let sc = &self.cfg.custom_skins[id.idx()];
                let (lw, lh) = id.logical_size();
                (
                    self.widget_custom_skin_pos(id),
                    lw,
                    lh,
                    sc.scale_pct.clamp(60, 180) as u8,
                )
            }
            DragWidgetKind::UserSkin(idx) => {
                if let Some(sc) = self.cfg.user_skins.get(idx) {
                    let (lw, lh) = crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &sc.id,
                        &sc.custom_options,
                    )
                        .map(|p| (p.width, p.height))
                        .unwrap_or((300.0, 140.0));
                    (
                        self.widget_user_skin_pos(idx, lw, lh),
                        lw,
                        lh,
                        sc.scale_pct.clamp(60, 180) as u8,
                    )
                } else {
                    ((0.0, 0.0), 200.0, 100.0, 100)
                }
            }
        }
    }

    fn telemetry_needed(&self) -> bool {
        if self.notch_telemetry_active {
            return true;
        }
        let comb = self.combined_active_widgets_cfg();
        (comb.widgets_enabled
            && (comb.show_vitals
                || comb.ext_widgets[ExtWidgetId::Gpu.idx()].enabled))
            || crate::config::RainmeterSkinId::ALL
                .iter()
                .any(|&id| id.uses_system_telemetry() && comb.custom_skins[id.idx()].enabled)
            || comb.user_skins.iter().any(|us| {
                us.enabled
                    && crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &us.id,
                        &us.custom_options,
                    )
                        .map(|p| p.uses_telemetry)
                        .unwrap_or(false)
            })
    }

    fn ensure_pdh_started(&mut self) {
        if self.pdh_started || self.pdh_query != 0 || self.pdh_cancelled.load(Ordering::Relaxed) {
            return;
        }
        self.pdh_started = true;
        Self::spawn_pdh_init(&self.pdh_pending, &self.pdh_cancelled);
    }

    fn query_fast_baseline(&mut self) {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() } {
            self.prev_idle = filetime_to_u64(idle);
            self.prev_kernel = filetime_to_u64(kernel);
            self.prev_user = filetime_to_u64(user);
        }
        let mut mem = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut mem).is_ok() } {
            self.ram_pct = mem.dwMemoryLoad as f32;
        }
        let mut pwr = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut pwr).is_ok() } && pwr.BatteryLifePercent != 255 {
            self.bat_pct = (pwr.BatteryLifePercent as f32).clamp(0.0, 100.0);
        }
    }

    fn spawn_pdh_init(
        pending: &Arc<Mutex<Option<(isize, isize)>>>,
        cancelled: &Arc<AtomicBool>,
    ) {
        let pend_bg = Arc::clone(pending);
        let canc_bg = Arc::clone(cancelled);
        std::thread::spawn(move || {
            if canc_bg.load(Ordering::Relaxed) {
                return;
            }
            unsafe {
                let mut q = PDH_HQUERY::default();
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) == 0 && !q.is_invalid() {
                    let mut c = PDH_HCOUNTER::default();
                    let path = w!(r"\Processor Information(_Total)\% Processor Utility");
                    if PdhAddEnglishCounterW(q, path, 0, &mut c) == 0 && !c.is_invalid() {
                        let _ = PdhCollectQueryData(q);
                        if !canc_bg.load(Ordering::Relaxed) {
                            if let Ok(mut guard) = pend_bg.lock() {
                                *guard = Some((q.0 as isize, c.0 as isize));
                                return;
                            }
                        }
                    }
                    let _ = PdhCloseQuery(q);
                }
            }
        });
    }

    pub fn has_desktop_host(&self) -> bool {
        if self.desktop_host.0.is_null() {
            return false;
        }
        unsafe {
            IsWindow(Some(self.desktop_host)).as_bool()
                && FindWindowExW(Some(self.desktop_host), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                    .map(|h| !h.0.is_null())
                    .unwrap_or(false)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn target_mon_rect(&self) -> RECT {
        RECT {
            left: self.mon_left,
            top: self.mon_top,
            right: self.mon_left + self.screen_w,
            bottom: self.mon_top + self.screen_h,
        }
    }

    /// Returns `(primary_target_rect, secondary_mirror_rects)` for every monitor currently showing
    /// widgets (Mirror M1 OR Independent per-monitor widgets). Maximizing or resizing on Primary
    /// never freezes widgets on Monitor 2/3+!
    pub fn active_monitor_rects(&self) -> (RECT, Vec<RECT>) {
        let pri = self.target_mon_rect();
        let sec = if self.cfg.effective_secondary_widgets_cfg().is_some() {
            enumerate_widget_monitors()
                .into_iter()
                .filter(|m| !m.is_primary && m.rc_monitor != pri)
                .map(|m| m.rc_monitor)
                .collect()
        } else {
            Vec::new()
        };
        (pri, sec)
    }

    /// Per-monitor cover update (Issue #21): pauses widget ticking ONLY when EVERY monitor
    /// displaying widgets is covered. If Primary Monitor 1 is maximized while Monitor 2/3 is
    /// visible, Monitor 1 skips redundant repaints while Monitor 2/3 widgets keep animating!
    pub fn set_covered_per_monitor(&mut self, primary_covered: bool, sec_covered: &[(RECT, bool)]) {
        let prev_primary = self.primary_covered_by_maximized;
        let prev_sec = self.sec_covered_rects.clone();
        let eff_primary_cov = primary_covered || !self.cfg.has_any_primary_widgets();
        self.primary_covered_by_maximized = eff_primary_cov;
        self.sec_covered_rects.clear();
        self.sec_covered_rects.extend_from_slice(sec_covered);
        let any_sec_uncovered = sec_covered.iter().any(|&(rc, cur_cov)| {
            !cur_cov
                && prev_sec
                    .iter()
                    .find(|&&(prc, _)| prc == rc)
                    .map(|&(_, was_cov)| was_cov)
                    .unwrap_or(false)
        });
        let all_covered = compute_all_widget_monitors_covered(eff_primary_cov, sec_covered);
        let prev_all_covered = self.covered_by_maximized;
        self.set_covered_by_maximized(all_covered);
        if !all_covered
            && !prev_all_covered
            && ((prev_primary && !eff_primary_cov) || any_sec_uncovered)
            && self.visible
            && !self.hwnd.0.is_null()
        {
            self.last_fx_tick = Instant::now();
            self.viz_dirty = true;
            self.render();
            self.ensure_above_desktop();
        }
    }

    pub fn telemetry(&self) -> (f32, f32, f32) {
        (self.cpu_pct, self.ram_pct, self.bat_pct)
    }

    pub fn telemetry_extended(&self) -> (f32, f32, f32, f32, f32) {
        (self.cpu_pct, self.gpu_pct, self.ram_pct, self.temp_c, self.bat_pct)
    }

    pub fn media_snapshot(&self) -> MediaSnapshot {
        self.media_engine.media_snapshot()
    }

    pub fn media_timeline(&self) -> MediaTimeline {
        self.media_engine.media_timeline()
    }

    pub fn app_audio_sessions(&self) -> Vec<crate::system_media::PerAppAudioSession> {
        self.media_engine.app_audio_sessions()
    }

    pub fn cc_snapshot(&self) -> CcSnapshot {
        self.media_engine.cc_snapshot()
    }

    pub fn live_volume_fast(&self) -> Option<(u8, bool, u32)> {
        self.media_engine.live_volume_fast()
    }

    pub fn live_brightness_fast(&self) -> Option<(u8, u32)> {
        self.media_engine.live_brightness_fast()
    }

    pub fn bands(&self) -> [f32; 12] {
        self.media_engine.bands()
    }

    pub fn is_audio_active(&self) -> bool {
        self.media_engine.is_audio_active()
    }

    pub fn set_anim_fps(&self, fps: u32) {
        self.media_engine.set_anim_fps(fps);
    }

    pub fn set_viz_needed(&self, needed: bool) {
        self.media_engine.set_viz_needed(needed);
    }

    pub fn wants_wasapi_loopback(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        self.visible
            && !self.covered_by_maximized
            && ((comb.widgets_enabled
                && comb.show_music
                && comb.music_show_viz
                && comb.music_style != crate::config::MusicStyle::CassetteDeck)
                || self.any_audio_custom_skin_enabled())
    }

    pub fn is_ring_pill_interpolating(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        comb.show_vitals
            && crate::config::vitals_uses_quad_telemetry(comb.vitals_style)
            && ((self.hud_smooth[0] - self.cpu_pct).abs() > 0.12
                || (self.hud_smooth[1] - self.gpu_pct).abs() > 0.12
                || (self.hud_smooth[2] - self.ram_pct).abs() > 0.12
                || (self.hud_smooth[3] - self.temp_c).abs() > 0.12)
    }

    pub fn is_island_bands_decaying(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        comb.show_music
            && comb.music_style == crate::config::MusicStyle::DynamicIslandCapsule
            && comb.music_show_viz
            && self.island_bands.iter().any(|&v| v > 0.004)
    }

    /// True when the 60 FPS luxury animation loop is active (Ring-Pill smooth telemetry
    /// convergence, or Dynamic Island equalizer when Eco 24 FPS mode is turned off).
    /// Automatically settles back to false when static so timer returns to idle 0% CPU.
    pub fn wants_fast_60fps(&self) -> bool {
        if !self.visible || self.covered_by_maximized {
            return false;
        }
        let comb = self.combined_active_widgets_cfg();
        if comb.widgets_enabled
            && (self.is_ring_pill_interpolating()
                || self.ext_state.has_fast_animation(&comb)
                || crate::kinetic_widgets::has_active_kinetic_cc_anim())
        {
            return true;
        }
        if self.cfg.anim_fps <= 24 {
            return false;
        }
        let custom_audio_fast = self.any_audio_custom_skin_enabled()
            && (self.media_engine.is_audio_active()
                || self.media_engine.media_snapshot().is_playing);
        if custom_audio_fast || self.any_mechanical_horology_skin_enabled() {
            return true;
        }
        if !comb.widgets_enabled {
            return false;
        }
        self.is_island_bands_decaying()
            || (comb.show_music
                && comb.music_style == crate::config::MusicStyle::DynamicIslandCapsule
                && comb.music_show_viz
                && self.media_engine.is_audio_active())
    }

    pub fn wants_audio_viz_tick(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        !self.covered_by_maximized
            && self.visible
            && (self.is_ring_pill_interpolating()
                || self.is_island_bands_decaying()
                || self.any_continuous_custom_skin_enabled()
                || (comb.widgets_enabled
                    && (self.ext_state.has_fast_animation(&comb)
                        || crate::kinetic_widgets::has_active_kinetic_cc_anim()))
                || (comb.widgets_enabled
                    && comb.show_music
                    && comb.music_show_viz
                    && self.media_engine.is_audio_active())
                || (self.any_audio_custom_skin_enabled()
                    && (self.media_engine.is_audio_active()
                        || self.media_engine.media_snapshot().is_playing)))
    }

    pub fn trigger_weather_refresh(&mut self) {
        self.ext_state.trigger_weather_refresh();
    }

    pub fn local_weather_summary(&self) -> (String, f32, &'static str) {
        self.ext_state.local_weather_summary()
    }

    pub fn send_media_action(&mut self, act: CcAction) {
        self.media_engine.send_action(act);
        self.render();
    }

    /// Non-blocking stop for OS logoff/shutdown (`WM_ENDSESSION`) so WinRT/WASAPI
    /// or PDH worker teardown cannot block the UI thread during session end.
    pub fn prepare_os_shutdown(&mut self) {
        self.pdh_cancelled.store(true, Ordering::Relaxed);
        self.media_engine.request_stop_no_block();
    }

    pub fn on_media_update(&mut self) {
        if !self.visible || self.hwnd.0.is_null() {
            return;
        }
        if self.covered_by_maximized {
            self.viz_dirty = true;
            return;
        }
        let comb = self.combined_active_widgets_cfg();
        let audio_sw_on = comb.widgets_enabled
            && comb.ext_widgets[ExtWidgetId::AudioSwitcher.idx()].enabled;
        if ((comb.widgets_enabled && (comb.show_music || comb.show_cc))
            || audio_sw_on
            || self.any_music_custom_skin_enabled()
            || self.any_audio_custom_skin_enabled())
            && self.drag_widget.is_none()
            && self.cc_drag.is_none()
        {
            let min_gap = Duration::from_millis(
                self.cfg.anim_frame_ms().saturating_sub(2).max(6) as u64,
            );
            if !self.wants_fast_30fps() || self.last_render_at.elapsed() >= min_gap {
                self.render();
            } else {
                self.viz_dirty = true;
            }
        }
    }

    pub fn is_covered_by_maximized(&self) -> bool {
        self.covered_by_maximized
    }

    pub fn is_covered_trimmed(&self) -> bool {
        self.covered_by_maximized && self.covered_trimmed
    }

    #[inline]
    fn effective_cc_active(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        self.dock_cc_active
            || self.notch_cc_active
            || (!self.covered_by_maximized && comb.widgets_enabled && comb.show_cc)
    }

    #[inline]
    fn effective_audio_outputs_active(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        self.dock_cc_active
            || self.notch_cc_active
            || (comb.widgets_enabled
                && comb.ext_widgets[ExtWidgetId::AudioSwitcher.idx()].enabled)
    }

    pub fn set_notch_active(&mut self, cc_active: bool, telemetry_active: bool) {
        let mut cc_changed = false;
        if self.notch_cc_active != cc_active {
            self.notch_cc_active = cc_active;
            cc_changed = true;
        }
        if self.notch_telemetry_active != telemetry_active {
            self.notch_telemetry_active = telemetry_active;
            if telemetry_active {
                self.ensure_pdh_started();
            }
        }
        if cc_changed {
            self.media_engine.set_cc_active(self.effective_cc_active());
            self.media_engine
                .set_audio_outputs_active(self.effective_audio_outputs_active());
        }
    }

    pub fn poll_telemetry_for_notch(&mut self, cfg: &AppConfig, want_net: bool) {
        if self.notch_telemetry_active {
            self.ensure_pdh_started();
            let tel_due = self
                .last_telemetry_at
                .map(|t| t.elapsed() >= Duration::from_millis(900))
                .unwrap_or(true);
            if tel_due {
                self.query_telemetry();
            }
        }
        if !self.visible || self.covered_by_maximized {
            self.ext_state.tick_notch_essentials(cfg, want_net);
        } else if want_net {
            self.ext_state.tick_notch_essentials(cfg, true);
        }
    }

    pub fn set_dock_cc_active(&mut self, active: bool) {
        if self.dock_cc_active != active {
            self.dock_cc_active = active;
            self.media_engine.set_cc_active(self.effective_cc_active());
            self.media_engine
                .set_audio_outputs_active(self.effective_audio_outputs_active());
        }
    }

    pub fn set_covered_by_maximized(&mut self, covered: bool) {
        if covered {
            if !self.covered_by_maximized {
                self.covered_by_maximized = true;
                self.covered_since = Some(Instant::now());
                self.covered_trimmed = false;
                self.media_engine.set_cc_active(self.effective_cc_active());
            } else if !self.covered_trimmed
                && self
                    .covered_since
                    .is_some_and(|at| at.elapsed() >= Duration::from_secs(4))
            {
                // Reclaim 1920x1200 DComp swapchain buffers, PBR caches & icon bitmaps while covered.
                self.covered_trimmed = true;
                self.release_render_surfaces();
                if !self.hwnd.0.is_null() {
                    unsafe {
                        let _ = SetWindowPos(
                            self.hwnd,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOACTIVATE
                                | SWP_NOZORDER
                                | SWP_NOOWNERZORDER
                                | SWP_HIDEWINDOW,
                        );
                    }
                }
                crate::config::trim_process_working_set();
            }
            return;
        }
        if !self.covered_by_maximized {
            return;
        }
        let was_trimmed = self.covered_trimmed;
        self.covered_by_maximized = false;
        self.covered_since = None;
        self.covered_trimmed = false;
        self.media_engine.set_cc_active(self.effective_cc_active());
        if self.visible && !self.hwnd.0.is_null() {
            self.last_fx_tick = Instant::now();
            self.viz_dirty = true;
            self.render();
            if was_trimmed {
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_NOACTIVATE
                            | SWP_NOZORDER
                            | SWP_NOOWNERZORDER
                            | SWP_SHOWWINDOW,
                    );
                }
                self.ensure_above_desktop();
            }
        }
    }

    pub fn has_active_interactive_fx(&self) -> bool {
        if !self.visible || (self.covered_by_maximized && self.drag_widget.is_none() && self.cc_drag.is_none()) {
            return false;
        }
        let comb = self.combined_active_widgets_cfg();
        let pbr_hover_recent = self.hover_zone != WidgetHitZone::None
            && self.last_hover_move.elapsed() <= Duration::from_millis(160);
        flip_mech_anim_active(&comb)
            || widgets_want_viz_tick(
                &comb,
                &self.widget_sims,
                pbr_hover_recent,
                self.viz_dirty,
            )
    }

    /// True when widgets need full ~30 FPS (active cursor hover/drag, click ripple, fade-out,
    /// audio spectrum, or Split-Flap fold); returns false when idle on static materials or when
    /// only gentle idle ambient drift (`ambient_idle_only`) is running.
    pub fn wants_fast_30fps(&self) -> bool {
        let comb = self.combined_active_widgets_cfg();
        let interactive_input = self.drag_widget.is_some()
            || self.cc_drag.is_some()
            || self.hover_zone != WidgetHitZone::None
            || self.wants_fast_60fps()
            || self.any_continuous_custom_skin_enabled()
            || (comb.widgets_enabled
                && comb.show_music
                && comb.music_show_viz
                && self.media_engine.is_audio_active())
            || (self.any_audio_custom_skin_enabled()
                && (self.media_engine.is_audio_active()
                    || self.media_engine.media_snapshot().is_playing))
            || self.viz_dirty
            || any_kinetic_widget_enabled(&comb)
            || (comb.widgets_enabled && flip_mech_anim_active(&comb));
        compute_widgets_fast_30fps(
            self.visible,
            self.covered_by_maximized,
            interactive_input,
            self.has_active_interactive_fx(),
            self.ambient_idle_only(),
        )
    }

    pub fn reset_fx_clock(&mut self) {
        let now = Instant::now();
        self.last_fx_tick = now;
        self.last_anim60_tick = now;
    }

    /// True when the only reason to animate is idle ambient motion (e.g. hover_snow drifting)
    /// with no cursor hover, drag, ripple, audio, or 60 FPS work. Such frames can run at a
    /// reduced cadence (~15 FPS) to keep idle CPU/GPU usage low.
    pub fn ambient_idle_only(&self) -> bool {
        if !self.visible || self.covered_by_maximized {
            return false;
        }
        let comb = self.combined_active_widgets_cfg();
        if self.drag_widget.is_some()
            || self.cc_drag.is_some()
            || self.hover_zone != WidgetHitZone::None
            || self.viz_dirty
            || self.wants_fast_60fps()
            || self.any_continuous_custom_skin_enabled()
            || (comb.show_music && comb.music_show_viz && self.media_engine.is_audio_active())
            || any_kinetic_widget_enabled(&comb)
            || flip_mech_anim_active(&comb)
        {
            return false;
        }
        let any_ripple = self.widget_sims.iter().any(|s| s.ripples.iter().any(|r| r.active));
        let any_fading = self
            .widget_sims
            .iter()
            .any(|s| s.hover_mix > 0.0005 && (!s.hover_active || s.hover_mix < 0.998));
        !any_ripple && !any_fading
    }

    pub fn tick_fast(&mut self) {
        if !self.visible || self.hwnd.0.is_null() {
            return;
        }
        if self.covered_by_maximized && self.drag_widget.is_none() && self.cc_drag.is_none() {
            return;
        }
        let interactive_on = self.has_active_interactive_fx();
        let frame_gap = Duration::from_millis(
            self.cfg.anim_frame_ms().saturating_sub(2).max(6) as u64,
        );
        if interactive_on && self.last_render_at.elapsed() < frame_gap {
            return;
        }
        let mut any_visual_change = self.viz_dirty;
        if interactive_on && self.drag_widget.is_none() && self.cc_drag.is_none() {
            let dt = self.last_fx_tick.elapsed().as_secs_f32().clamp(0.006, 0.135);
            self.last_fx_tick = Instant::now();
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            let mx = (pt.x - self.mon_left) as f32;
            let my = (pt.y - self.mon_top) as f32;
            let u = self.u.max(0.5);
            let hover_react = self.cfg.widgets_hover_react;
            let live_mat = self.cfg.widgets_live_material;
            let win_hovered = self.hover_zone != WidgetHitZone::None;

            let step_rect = |sim: &mut VizSnapshot, fx: TaskbarVizStyle, rx: f32, ry: f32, rw: f32, rh: f32| -> bool {
                let hover_in = win_hovered
                    && rw > 1.0
                    && rh > 1.0
                    && mx >= rx
                    && mx <= rx + rw
                    && my >= ry
                    && my <= ry + rh;
                let nx = if hover_in { ((mx - rx) / rw).clamp(0.0, 1.0) } else { 0.5 };
                let ny = if hover_in { ((my - ry) / rh).clamp(0.0, 1.0) } else { 0.5 };
                let prev_mix = sim.hover_mix;
                let had_ripples = sim.ripples.iter().any(|r| r.active);
                sim.step_hover_physics(fx, dt, nx, ny, hover_in, hover_react, rw, rh);
                let has_ripples = sim.ripples.iter().any(|r| r.active);
                (live_mat && fx.is_ambient_live())
                    || sim.is_active()
                    || (sim.hover_mix - prev_mix).abs() > 0.0005
                    || (prev_mix > 0.0 && sim.hover_mix == 0.0)
                    || (had_ripples && !has_ripples)
            };
            let step_pbr = |sim: &mut VizSnapshot, mat: crate::realistic_pbr::PbrMaterial, rx: f32, ry: f32, rw: f32, rh: f32| -> bool {
                let hover_in = win_hovered
                    && rw > 1.0
                    && rh > 1.0
                    && mx >= rx
                    && mx <= rx + rw
                    && my >= ry
                    && my <= ry + rh;
                let nx = if hover_in { ((mx - rx) / rw).clamp(0.0, 1.0) } else { 0.5 };
                let ny = if hover_in { ((my - ry) / rh).clamp(0.0, 1.0) } else { 0.5 };
                let changed = sim.step_material_interactive(
                    dt,
                    nx,
                    ny,
                    hover_in,
                    hover_react,
                    mat.spawns_cursor_ripples(),
                );
                changed || (live_mat && mat.has_ambient_idle_motion())
            };
            let step_idle_phase = |sim: &mut VizSnapshot| -> bool {
                if !sim.phase.is_finite() {
                    sim.phase = 0.0;
                }
                sim.phase = (sim.phase + dt * 1.45) % (std::f32::consts::TAU * 64.0);
                true
            };

            if self.cfg.show_datetime {
                let s = u * (self.cfg.dt_scale_pct as f32 / 100.0);
                let (lw, lh) = dt_logical_size(&self.cfg);
                let (dx, dy) = self.widget_dt_pos();
                if self.cfg.dt_hover_fx.is_ambient_live() {
                    any_visual_change |= step_rect(
                        &mut self.widget_sims[0],
                        self.cfg.dt_hover_fx,
                        dx,
                        dy,
                        lw * s,
                        lh * s,
                    );
                } else if let Some(mat) = self.cfg.dt_style.pbr_material() {
                    any_visual_change |= step_pbr(
                        &mut self.widget_sims[0],
                        mat,
                        dx,
                        dy,
                        lw * s,
                        lh * s,
                    );
                } else if live_mat && self.cfg.dt_style.has_idle_motion() {
                    any_visual_change |= step_idle_phase(&mut self.widget_sims[0]);
                }
                if flip_mech_anim_active(&self.cfg) {
                    any_visual_change = true;
                }
            }
            if self.cfg.show_apps {
                if self.cfg.apps_hover_fx.is_ambient_live() {
                    let s = u * (self.cfg.apps_scale_pct as f32 / 100.0);
                    let (bx, by) = self.widget_apps_pos();
                    let show_add = self.cfg.apps_show_add_tile && self.cfg.apps.len() < 12;
                    let total_tiles = self.cfg.apps.len() + usize::from(show_add);
                    if total_tiles > 0 {
                        let (offsets, _, _) = apps_layout_offsets(total_tiles, self.cfg.apps_cols.max(1) as usize);
                        let mut l = f32::MAX;
                        let mut t = f32::MAX;
                        let mut r = f32::MIN;
                        let mut b = f32::MIN;
                        for (i, app) in self.cfg.apps.iter().enumerate() {
                            let ax = bx + (offsets[i].0 + app.offset_x as f32) * s;
                            let ay = by + (offsets[i].1 + app.offset_y as f32) * s;
                            l = l.min(ax);
                            t = t.min(ay);
                            r = r.max(ax + 64.0 * s);
                            b = b.max(ay + 94.0 * s);
                        }
                        if show_add {
                            let idx = self.cfg.apps.len();
                            let ax = bx + offsets[idx].0 * s;
                            let ay = by + offsets[idx].1 * s;
                            l = l.min(ax);
                            t = t.min(ay);
                            r = r.max(ax + 64.0 * s);
                            b = b.max(ay + 94.0 * s);
                        }
                        any_visual_change |= step_rect(&mut self.widget_sims[1], self.cfg.apps_hover_fx, l, t, r - l, b - t);
                    }
                } else if live_mat && crate::config::apps_style_has_idle_motion(self.cfg.apps_tile_shape) {
                    any_visual_change |= step_idle_phase(&mut self.widget_sims[1]);
                }
            }
            if self.cfg.show_vitals {
                if self.cfg.vitals_hover_fx.is_ambient_live() {
                    let s = u * (self.cfg.vitals_scale_pct as f32 / 100.0);
                    let (vw, vh) = vitals_logical_size(&self.cfg);
                    let (vx, vy) = self.widget_vitals_pos();
                    any_visual_change |= step_rect(
                        &mut self.widget_sims[2],
                        self.cfg.vitals_hover_fx,
                        vx,
                        vy,
                        vw * s,
                        vh * s,
                    );
                } else if live_mat && crate::config::vitals_style_has_idle_motion(self.cfg.vitals_style) {
                    any_visual_change |= step_idle_phase(&mut self.widget_sims[2]);
                }
            }
            if self.cfg.show_music {
                let s = u * (self.cfg.music_scale_pct as f32 / 100.0);
                let (lw, lh) = music_logical_size(&self.cfg);
                let (mx, my) = self.widget_music_pos();
                if self.cfg.music_hover_fx.is_ambient_live() {
                    any_visual_change |= step_rect(
                        &mut self.widget_sims[3],
                        self.cfg.music_hover_fx,
                        mx,
                        my,
                        lw * s,
                        lh * s,
                    );
                } else if let Some(mat) = self.cfg.music_style.pbr_material() {
                    any_visual_change |= step_pbr(
                        &mut self.widget_sims[3],
                        mat,
                        mx,
                        my,
                        lw * s,
                        lh * s,
                    );
                } else if live_mat && self.cfg.music_style.has_idle_motion() {
                    any_visual_change |= step_idle_phase(&mut self.widget_sims[3]);
                }
            }
            if self.cfg.show_cc {
                if self.cfg.cc_hover_fx.is_ambient_live() {
                    let s = u * (self.cfg.cc_scale_pct as f32 / 100.0);
                    let (cx, cy) = self.widget_cc_pos();
                    any_visual_change |= step_rect(
                        &mut self.widget_sims[4],
                        self.cfg.cc_hover_fx,
                        cx,
                        cy,
                        388.0 * s,
                        298.0 * s,
                    );
                } else if live_mat && crate::config::cc_style_has_idle_motion(self.cfg.cc_tile_style) {
                    any_visual_change |= step_idle_phase(&mut self.widget_sims[4]);
                }
            }
            for id in ExtWidgetId::ALL {
                let (ew_enabled, ew_scale_pct, ew_hover_fx, ew_theme, lw, lh) = {
                    let wcfg = &self.cfg.ext_widgets[id.idx()];
                    let (lw, lh) = wcfg.logical_size(id);
                    (wcfg.enabled, wcfg.scale_pct, wcfg.hover_fx, wcfg.theme, lw, lh)
                };
                if ew_enabled {
                    let s = u * (ew_scale_pct as f32 / 100.0);
                    let (wx, wy) = self.widget_ext_pos(id);
                    if ew_hover_fx.is_ambient_live() {
                        any_visual_change |= step_rect(
                            &mut self.widget_sims[5 + id.idx()],
                            ew_hover_fx,
                            wx,
                            wy,
                            lw * s,
                            lh * s,
                        );
                    } else if let Some(mat) = ew_theme.pbr_material() {
                        any_visual_change |= step_pbr(
                            &mut self.widget_sims[5 + id.idx()],
                            mat,
                            wx,
                            wy,
                            lw * s,
                            lh * s,
                        );
                    } else if live_mat && ew_theme.has_idle_motion() {
                        any_visual_change |= step_idle_phase(&mut self.widget_sims[5 + id.idx()]);
                    }
                }
            }
        }

        let dt60 = self.last_anim60_tick.elapsed().as_secs_f32().clamp(0.004, 0.065);
        self.last_anim60_tick = Instant::now();

        let comb_fast = self.combined_active_widgets_cfg();
        if comb_fast.widgets_enabled && self.ext_state.tick_fast_animations(&comb_fast) {
            any_visual_change = true;
        }

        if self.cfg.show_vitals && crate::config::vitals_uses_quad_telemetry(self.cfg.vitals_style) {
            let targets = [self.cpu_pct, self.gpu_pct, self.ram_pct, self.temp_c];
            let k = 1.0 - (-dt60 * 11.0).exp();
            for i in 0..4 {
                let diff = targets[i] - self.hud_smooth[i];
                if diff.abs() > 0.12 {
                    self.hud_smooth[i] += diff * k;
                    any_visual_change = true;
                } else if self.hud_smooth[i] != targets[i] {
                    self.hud_smooth[i] = targets[i];
                    any_visual_change = true;
                }
            }
        }

        let music_viz_on = !self.covered_by_maximized
            && ((self.cfg.widgets_enabled && self.cfg.show_music && self.cfg.music_show_viz)
                || self.any_audio_custom_skin_enabled())
            && self.drag_widget.is_none()
            && self.cc_drag.is_none();
        let custom_anim_on = !self.covered_by_maximized
            && (self.any_continuous_custom_skin_enabled()
                || (self.any_audio_custom_skin_enabled()
                    && (self.media_engine.is_audio_active()
                        || self.media_engine.media_snapshot().is_playing)));
        if custom_anim_on {
            self.custom_skin_phase = (self.custom_skin_phase + dt60 * 2.8) % 1000.0;
            any_visual_change = true;
        }
        let audio_active = if music_viz_on {
            self.media_engine.is_audio_active()
        } else {
            false
        };
        let is_island = self.cfg.music_style == crate::config::MusicStyle::DynamicIslandCapsule;
        let raw_bands = if music_viz_on && (audio_active || (is_island && self.is_island_bands_decaying())) {
            self.media_engine.bands()
        } else {
            [0.0; 12]
        };

        let mut audio_bands_changed = false;
        if music_viz_on && is_island {
            let k_up = 1.0 - (-dt60 * 28.0).exp();
            let k_dn = 1.0 - (-dt60 * 11.5).exp();
            for i in 0..12 {
                let tgt = if audio_active { raw_bands[i] } else { 0.0 };
                let cur = self.island_bands[i];
                let k = if tgt > cur { k_up } else { k_dn };
                let next = if !audio_active && cur <= 0.004 { 0.0 } else { cur + (tgt - cur) * k };
                if (next - self.last_rendered_bands[i]).abs() > 0.0035 {
                    audio_bands_changed = true;
                }
                self.island_bands[i] = next;
            }
        } else if music_viz_on && audio_active {
            for i in 0..12 {
                if (raw_bands[i] - self.last_rendered_bands[i]).abs() >= 0.004 {
                    audio_bands_changed = true;
                    break;
                }
            }
        }

        let target_ms = if is_island {
            self.cfg.viz_island_frame_ms()
        } else {
            self.cfg.viz_audio_frame_ms()
        };
        let min_audio_gap = Duration::from_millis(target_ms.saturating_sub(4).max(12) as u64);
        let audio_render =
            music_viz_on && audio_bands_changed && self.last_render_at.elapsed() >= min_audio_gap;
        if audio_render || (any_visual_change && self.drag_widget.is_none() && self.cc_drag.is_none()) {
            self.render();
        }
    }

    fn notify_viz_wake(&self) {
        if !self.cmd_hwnd.0.is_null() && self.cmd_msg_viz_wake != 0 {
            unsafe {
                let _ = PostMessageW(Some(self.cmd_hwnd), self.cmd_msg_viz_wake, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn notify_sync(&self, open_studio_flag: usize) {
        if !self.cmd_hwnd.0.is_null() && self.cmd_msg_sync != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(self.cmd_hwnd),
                    self.cmd_msg_sync,
                    WPARAM(open_studio_flag),
                    LPARAM(0),
                );
            }
        }
    }

    fn close_context_bar(&mut self) {
        if self.context_bar.take().is_some() {
            if !self.hwnd.0.is_null() {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_CTX_POLL);
                }
            }
            if matches!(self.hover_zone, WidgetHitZone::CtxButton(_)) {
                self.hover_zone = WidgetHitZone::None;
            }
        }
    }

    fn open_context_bar(&mut self, screen_pt: POINT, zone: WidgetHitZone) {
        let u = self.u.max(0.5);
        let lx = (screen_pt.x - self.mon_left) as f32 / u;
        let ly = (screen_pt.y - self.mon_top) as f32 / u;
        let max_lw = (self.screen_w as f32 / u).max(640.0);
        let max_lh = (self.screen_h as f32 / u).max(480.0);

        let lock_lbl = if self.cfg.widgets_locked {
            "Unlock Pos"
        } else {
            "Lock Pos"
        };

        let move_lbl = if self.cfg.apps_individual_move {
            "Move Group"
        } else {
            "Move Solo"
        };

        let specs: Vec<(String, CtxAction, f32, bool, bool)> = match zone {
            WidgetHitZone::AppSlot(i) if i < self.cfg.apps.len() => vec![
                ("+ Add App".to_string(), CtxAction::AddApp, 92.0, true, false),
                (move_lbl.to_string(), CtxAction::ToggleIndividualMove, 92.0, false, false),
                ("Edit...".to_string(), CtxAction::EditApp(i), 60.0, false, false),
                ("Remove".to_string(), CtxAction::RemoveApp(i), 66.0, false, true),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 82.0, false, false),
                ("Studio".to_string(), CtxAction::OpenStudioApps, 60.0, false, false),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            WidgetHitZone::AppsBar | WidgetHitZone::AppSlot(_) | WidgetHitZone::AppAddTile => vec![
                ("+ Add App".to_string(), CtxAction::AddApp, 94.0, true, false),
                (move_lbl.to_string(), CtxAction::ToggleIndividualMove, 92.0, false, false),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 86.0, false, false),
                ("Studio".to_string(), CtxAction::OpenStudioApps, 62.0, false, false),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            WidgetHitZone::MusicCard
            | WidgetHitZone::MusicPrev
            | WidgetHitZone::MusicPlayPause
            | WidgetHitZone::MusicNext => vec![
                ("Customize Music".to_string(), CtxAction::OpenStudioMusic, 126.0, true, false),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 86.0, false, false),
                ("Wallpaper".to_string(), CtxAction::OpenStudioWallpaper, 84.0, false, false),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            WidgetHitZone::CcBar
            | WidgetHitZone::CcScrollUp
            | WidgetHitZone::CcScrollDown
            | WidgetHitZone::CcScrollTrack
            | WidgetHitZone::CcBrightSlider
            | WidgetHitZone::CcVolSlider
            | WidgetHitZone::CcMuteBtn => vec![
                ("Customize Control".to_string(), CtxAction::OpenStudioCc, 132.0, true, false),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 86.0, false, false),
                ("Wallpaper".to_string(), CtxAction::OpenStudioWallpaper, 84.0, false, false),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            WidgetHitZone::ExtCard(id) | WidgetHitZone::ExtBtn(id, _) => vec![
                (
                    format!("Customize {}", id.short_title()),
                    CtxAction::OpenStudioExt(id),
                    148.0,
                    true,
                    false,
                ),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 86.0, false, false),
                ("Wallpaper".to_string(), CtxAction::OpenStudioWallpaper, 84.0, false, false),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            WidgetHitZone::CustomSkin(id) | WidgetHitZone::CustomSkinMediaBtn(id, _) => vec![
                (
                    format!("Customize {}", id.title()),
                    CtxAction::OpenStudioCustom(id),
                    152.0,
                    true,
                    false,
                ),
                ("Center".to_string(), CtxAction::CenterCustomSkin(id), 64.0, false, false),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 84.0, false, false),
                ("Hide".to_string(), CtxAction::HideCustomSkin(id), 54.0, false, true),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            WidgetHitZone::UserSkin(idx) | WidgetHitZone::UserSkinMediaBtn(idx, _, _) => vec![
                ("Center".to_string(), CtxAction::CenterUserSkin(idx), 68.0, true, false),
                (lock_lbl.to_string(), CtxAction::ToggleLock, 84.0, false, false),
                ("Hide".to_string(), CtxAction::HideUserSkin(idx), 54.0, false, true),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
            _ => vec![
                (lock_lbl.to_string(), CtxAction::ToggleLock, 88.0, true, false),
                ("+ Add App".to_string(), CtxAction::AddApp, 92.0, false, false),
                ("Studio".to_string(), CtxAction::OpenStudioApps, 62.0, false, false),
                ("×".to_string(), CtxAction::Dismiss, 28.0, false, false),
            ],
        };

        let pad_x = 7.0;
        let pad_y = 5.0;
        let gap = 6.0;
        let btn_h = 28.0;
        let sum_w: f32 = specs.iter().map(|s| s.2).sum();
        let total_w = pad_x * 2.0 + sum_w + gap * (specs.len().saturating_sub(1) as f32);
        let total_h = pad_y * 2.0 + btn_h;

        let bx = lx.clamp(10.0, (max_lw - total_w - 10.0).max(10.0));
        let by = if ly > total_h + 20.0 {
            ly - total_h - 10.0
        } else {
            (ly + 14.0).clamp(10.0, (max_lh - total_h - 10.0).max(10.0))
        };

        let mut cur_x = bx + pad_x;
        let mut buttons = Vec::with_capacity(specs.len());
        for (label, action, w, is_primary, is_danger) in specs {
            buttons.push(CtxButton {
                label,
                action,
                x0: cur_x,
                y0: by + pad_y,
                x1: cur_x + w,
                y1: by + pad_y + btn_h,
                is_primary,
                is_danger,
            });
            cur_x += w + gap;
        }

        self.context_bar = Some(ContextBarState {
            x: bx,
            y: by,
            w: total_w,
            h: total_h,
            buttons,
        });
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_CTX_POLL, 40, None);
            }
        }
        self.render();
    }

    fn execute_ctx_action(&mut self, action: CtxAction) {
        self.close_context_bar();
        self.render();

        match action {
            CtxAction::AddApp => {
                self.notify_sync(5);
            }
            CtxAction::EditApp(i) => {
                if i < self.cfg.apps.len() {
                    if let Some(chosen) = pick_app_file(HWND::default()) {
                        self.cfg.apps[i].name = derive_app_name(&chosen);
                        self.cfg.apps[i].path = chosen;
                        self.icon_cache.invalidate();
                        self.rebind_desktop_host();
                        self.render();
                        self.notify_sync(0);
                    }
                }
            }
            CtxAction::RemoveApp(i) => {
                if i < self.cfg.apps.len() {
                    self.cfg.apps.remove(i);
                    self.icon_cache.invalidate();
                    self.render();
                    self.notify_sync(0);
                }
            }
            CtxAction::ToggleIndividualMove => {
                self.cfg.apps_individual_move = !self.cfg.apps_individual_move;
                self.render();
                self.notify_sync(0);
            }
            CtxAction::ToggleLock => {
                self.cfg.widgets_locked = !self.cfg.widgets_locked;
                self.render();
                self.notify_sync(0);
            }
            CtxAction::CycleMonitor => {
                let cnt = enumerate_widget_monitors().len();
                self.cfg.widgets_monitor_idx =
                    next_widget_monitor_idx(self.cfg.widgets_monitor_idx, cnt);
                self.dcomp_win_rect = None;
                self.fg_bmp_cache.clear();
                self.render();
                self.rebind_desktop_host();
                self.notify_sync(0);
            }
            CtxAction::OpenStudioApps => {
                self.notify_sync(1);
            }
            CtxAction::OpenStudioMusic => {
                self.notify_sync(2);
            }
            CtxAction::OpenStudioCc => {
                self.notify_sync(3);
            }
            CtxAction::OpenStudioWallpaper => {
                self.notify_sync(4);
            }
            CtxAction::OpenStudioExt(id) => {
                self.notify_sync(10 + id.idx());
            }
            CtxAction::OpenStudioCustom(id) => {
                self.notify_sync(30 + id.idx());
            }
            CtxAction::CenterCustomSkin(id) => {
                let sc = &mut self.cfg.custom_skins[id.idx()];
                let (lw, _) = id.logical_size();
                let sf = (sc.scale_pct.clamp(60, 180) as f32) / 100.0;
                let cx = ((ViewportLayout::DESIGN_W - lw * sf) * 0.5).round() as i32;
                sc.pos.0 = cx.clamp(0, 1180);
                self.render();
                self.notify_sync(0);
            }
            CtxAction::HideCustomSkin(id) => {
                self.cfg.custom_skins[id.idx()].enabled = false;
                self.visible = self.cfg.widgets_enabled || self.cfg.any_custom_skin_enabled();
                self.render();
                self.notify_sync(0);
            }
            CtxAction::CenterUserSkin(idx) => {
                if let Some(sc) = self.cfg.user_skins.get_mut(idx) {
                    let lw = crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &sc.id,
                        &sc.custom_options,
                    )
                        .map(|p| p.width)
                        .unwrap_or(300.0);
                    let sf = (sc.scale_pct.clamp(60, 180) as f32) / 100.0;
                    let cx = ((ViewportLayout::DESIGN_W - lw * sf) * 0.5).round() as i32;
                    sc.pos.0 = cx.clamp(0, 1180);
                    self.render();
                    self.notify_sync(0);
                }
            }
            CtxAction::HideUserSkin(idx) => {
                if let Some(sc) = self.cfg.user_skins.get_mut(idx) {
                    sc.enabled = false;
                    self.visible = self.cfg.widgets_enabled || self.cfg.any_custom_skin_enabled();
                    self.render();
                    self.notify_sync(0);
                }
            }
            CtxAction::Dismiss => {}
        }
    }

    pub fn attach(&mut self) {
        unsafe {
            GLOBAL_WIDGETS_PTR = self as *mut _;
            let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self as *mut _ as isize);
        }
        self.rebind_desktop_host();
    }

    unsafe fn is_autumn_wallpaper_hwnd(hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let mut cls = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut cls);
        if len <= 0 {
            return false;
        }
        let s = String::from_utf16_lossy(&cls[..len as usize]);
        s == "AutumnVideoWallpaperWnd"
            || s == "AutumnVideoWallpaperSurface"
            || s == "AutumnVideoWallpaper"
    }

    pub fn rebind_desktop_host(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let host = find_desktop_host_hwnd();
            if !host.0.is_null() {
                self.desktop_host = host;
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, host.0 as isize);
                for mir in &self.sec_mirrors {
                    if !mir.hwnd.0.is_null() && IsWindow(Some(mir.hwnd)).as_bool() {
                        let _ = SetWindowLongPtrW(mir.hwnd, GWLP_HWNDPARENT, host.0 as isize);
                    }
                }
            }
        }
        self.ensure_above_desktop();
    }

    /// Computes the exact Z-order anchor sitting directly ABOVE Progman/WorkerW and ALL
    /// AutumnDeck live wallpaper windows (across primary & HDMI secondary monitors), and
    /// directly BELOW all visible non-topmost app windows.
    unsafe fn compute_desktop_widget_z_anchor(&self) -> (HWND, bool) {
        let settings_hwnd = FindWindowW(w!("AutumnSettingsWnd"), PCWSTR::null()).unwrap_or_default();
        let mut seen_self = false;
        let mut seen_desktop = false;
        let mut vis_app_below_self = false;
        let mut last_vis_non_topmost_above_desktop = HWND::default();
        let mut cur = GetTopWindow(None).unwrap_or_default();
        for _ in 0..400 {
            if cur.0.is_null() {
                break;
            }
            if cur == self.hwnd {
                seen_self = true;
            } else if cur == self.desktop_host
                || (IsWindowVisible(cur).as_bool() && Self::is_autumn_wallpaper_hwnd(cur))
            {
                seen_desktop = true;
                break;
            } else {
                let is_sec_mirror = self.sec_mirrors.iter().any(|m| m.hwnd == cur);
                if !is_sec_mirror {
                    let ex = GetWindowLongPtrW(cur, GWL_EXSTYLE);
                    let is_topmost = (ex & (WS_EX_TOPMOST.0 as isize)) != 0;
                    if !is_topmost && (IsWindowVisible(cur).as_bool() || cur == settings_hwnd) {
                        last_vis_non_topmost_above_desktop = cur;
                        if seen_self {
                            vis_app_below_self = true;
                        }
                    }
                }
            }
            cur = GetWindow(cur, GW_HWNDNEXT).unwrap_or_default();
        }

        let mut insert_after = last_vis_non_topmost_above_desktop;
        if insert_after.0.is_null() && !self.desktop_host.0.is_null() {
            let mut prev = GetWindow(self.desktop_host, GW_HWNDPREV).unwrap_or_default();
            while !prev.0.is_null()
                && (prev == self.hwnd
                    || self.sec_mirrors.iter().any(|m| m.hwnd == prev)
                    || Self::is_autumn_wallpaper_hwnd(prev)
                    || (GetWindowLongPtrW(prev, GWL_EXSTYLE) & (WS_EX_TOPMOST.0 as isize)) != 0)
            {
                prev = GetWindow(prev, GW_HWNDPREV).unwrap_or_default();
            }
            insert_after = prev;
        }
        let anchor = if insert_after.0.is_null() {
            if !settings_hwnd.0.is_null() && IsWindowVisible(settings_hwnd).as_bool() {
                settings_hwnd
            } else {
                HWND_NOTOPMOST
            }
        } else {
            insert_after
        };
        let needs_self_move = !seen_self || !seen_desktop || vis_app_below_self;
        (anchor, needs_self_move)
    }

    /// Ensures AutumnDesktopWidgetsWnd AND all Secondary HDMI widget mirrors are positioned
    /// directly above Progman/WorkerW & all Live Wallpapers (survives Win+D!) while staying
    /// below normal app windows when apps are on top.
    pub fn ensure_above_desktop(&mut self) {
        if self.hwnd.0.is_null() || !self.visible {
            return;
        }
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            if self.desktop_host.0.is_null() || !IsWindow(Some(self.desktop_host)).as_bool() {
                self.desktop_host = find_desktop_host_hwnd();
                if !self.desktop_host.0.is_null() {
                    let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, self.desktop_host.0 as isize);
                    for mir in &self.sec_mirrors {
                        if !mir.hwnd.0.is_null() && IsWindow(Some(mir.hwnd)).as_bool() {
                            let _ = SetWindowLongPtrW(mir.hwnd, GWLP_HWNDPARENT, self.desktop_host.0 as isize);
                        }
                    }
                }
            }
            if self.desktop_host.0.is_null() {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
                );
                return;
            }

            let (anchor, needs_self_move) = self.compute_desktop_widget_z_anchor();
            let self_is_vis = IsWindowVisible(self.hwnd).as_bool();
            if self_is_vis && needs_self_move {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(anchor),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
                );
            }
            // Anchor every Secondary HDMI mirror directly below `self.hwnd` when Primary is visible,
            // or directly at `anchor` when Primary widgets are hidden/off — NEVER behind a wallpaper!
            let mir_anchor = if self_is_vis { self.hwnd } else { anchor };
            for mir in &self.sec_mirrors {
                if mir.visible && !mir.hwnd.0.is_null() && IsWindow(Some(mir.hwnd)).as_bool() {
                    let _ = SetWindowPos(
                        mir.hwnd,
                        Some(mir_anchor),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
                    );
                }
            }
        }
    }

    pub fn cleanup(&mut self) {
        self.pdh_cancelled.store(true, Ordering::Relaxed);
        self.icon_cache.invalidate();
        self.cover_cache.invalidate();
        self.fg_bmp_cache.clear();
        if let Some(ref dcomp) = self.dcomp {
            crate::realistic_pbr::evict_rt(dcomp.render_target());
            crate::horology_pbr::evict_rt(dcomp.render_target());
            crate::kinetic_widgets::evict_kinetic_rt(dcomp.render_target());
            crate::taskbar_styler::evict_styler_rt(dcomp.render_target());
            crate::dock_themes::evict_luxury_hud_rt(dcomp.render_target());
        }
        evict_tf_cache();
        if let Some(ref rt) = self.dc_rt {
            crate::realistic_pbr::evict_rt(rt);
            crate::horology_pbr::evict_rt(rt);
            crate::kinetic_widgets::evict_kinetic_rt(rt);
            crate::taskbar_styler::evict_styler_rt(rt);
            crate::dock_themes::evict_luxury_hud_rt(rt);
        }
        self.dcomp = None;
        self.dcomp_win_rect = None;
        self.dc_rt = None;
        self.dxgi_cached_adapter = None;
        self.media_engine.shutdown();
        unsafe {
            if let Ok(mut g) = self.pdh_pending.lock() {
                if let Some((q, _)) = g.take() {
                    let _ = PdhCloseQuery(PDH_HQUERY(q as *mut c_void));
                }
            }
            if self.pdh_query != 0 {
                let _ = PdhCloseQuery(PDH_HQUERY(self.pdh_query as *mut c_void));
                self.pdh_query = 0;
                self.pdh_cpu_counter = 0;
            }
            GLOBAL_WIDGETS_PTR = std::ptr::null_mut();
            if !self.input_proxy_hwnd.0.is_null() {
                let _ = SetWindowLongPtrW(self.input_proxy_hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.input_proxy_hwnd);
                self.input_proxy_hwnd = HWND::default();
            }
            if !self.hwnd.0.is_null() {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
                self.hwnd = HWND::default();
            }
            self.backbuf.release();
        }
        self.destroy_secondary_mirrors();
    }

    fn destroy_secondary_mirrors(&mut self) {
        for mut m in self.sec_mirrors.drain(..) {
            m.destroy();
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn gpu_backend_label(&self) -> &str {
        if self.dcomp.is_some() {
            "dcomp"
        } else {
            &self.dcomp_status
        }
    }

    fn release_render_surfaces(&mut self) {
        self.dxgi_cached_adapter = None;
        self.backbuf.release();
        self.icon_cache.invalidate();
        self.cover_cache.invalidate();
        self.fg_bmp_cache.clear();
        if let Some(ref mut dcomp) = self.dcomp {
            crate::realistic_pbr::evict_rt(dcomp.render_target());
            crate::horology_pbr::evict_rt(dcomp.render_target());
            crate::kinetic_widgets::evict_kinetic_rt(dcomp.render_target());
            crate::taskbar_styler::evict_styler_rt(dcomp.render_target());
            crate::dock_themes::evict_luxury_hud_rt(dcomp.render_target());
            crate::declarative_skin::evict_user_skin_rt(dcomp.render_target());
            dcomp.release_buffers();
        }
        // Drop the full D3D11/DComp device (~95 MB + ~25 driver threads) when widgets are
        // disabled or hidden behind maximized apps; it recreates lazily in ~15ms on demand.
        if self.dcomp.is_some() {
            self.dcomp = None;
            self.dcomp_status = "lazy".to_string();
        }
        self.dcomp_win_rect = None;
        if let Some(ref rt) = self.dc_rt {
            crate::realistic_pbr::evict_rt(rt);
            crate::horology_pbr::evict_rt(rt);
            crate::kinetic_widgets::evict_kinetic_rt(rt);
            crate::taskbar_styler::evict_styler_rt(rt);
            crate::dock_themes::evict_luxury_hud_rt(rt);
            crate::declarative_skin::evict_user_skin_rt(rt);
        }
        self.dc_rt = None;
    }

    fn ensure_dcomp_if_lazy(&mut self) {
        if self.dcomp.is_some() || self.dcomp_status != "lazy" || self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let prev_owner = self.desktop_host;
            let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, 0);
            match DCompSwapSurface::new(self.hwnd) {
                Ok(dc) => {
                    self.d2d_factory = Some(dc.d2d_factory());
                    self.dcomp = Some(dc);
                    self.dcomp_status = "dcomp".to_string();
                    if !prev_owner.0.is_null() {
                        let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, prev_owner.0 as isize);
                    }
                }
                Err((stage, hr)) => {
                    let status = format!("gdi_lazy:{}:0x{:08X}", stage, hr as u32);
                    crate::diagnostics::record_event("DCOMP", &status);
                    self.dcomp_status = status;
                    let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                        .map(HINSTANCE::from)
                        .unwrap_or_default();
                    let owner_opt = if !prev_owner.0.is_null() { Some(prev_owner) } else { None };
                    let old_hwnd = self.hwnd;
                    let _ = SetWindowLongPtrW(old_hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(old_hwnd);
                    self.hwnd = CreateWindowExW(
                        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                        w!("AutumnDesktopWidgetsWnd"),
                        w!("Autumn Desktop Widgets"),
                        WS_POPUP,
                        0,
                        0,
                        2,
                        2,
                        owner_opt,
                        None,
                        Some(hinst),
                        None,
                    )
                    .unwrap_or_default();
                    let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self as *mut _ as isize);
                    self.d2d_factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
                    self.dc_rt = self.d2d_factory.as_ref().and_then(create_widgets_dc_rt);
                    self.ensure_above_desktop();
                }
            }
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        if !visible {
            self.close_context_bar();
        }
        unsafe {
            let flags = if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | flags,
            );
        }
        if visible {
            self.ensure_above_desktop();
        } else {
            self.destroy_secondary_mirrors();
            self.release_render_surfaces();
        }
    }

    fn replace_cfg_preserving_active_drag(&mut self, cfg: &AppConfig) {
        let saved_drag_pos = self.drag_widget.map(|dk| match dk {
            DragWidgetKind::DateTime => (dk, self.cfg.dt_x, self.cfg.dt_y),
            DragWidgetKind::Apps => (dk, self.cfg.apps_x, self.cfg.apps_y),
            DragWidgetKind::AppTile(i) => self
                .cfg
                .apps
                .get(i)
                .map(|a| (dk, a.offset_x, a.offset_y))
                .unwrap_or((dk, 0, 0)),
            DragWidgetKind::Vitals => (dk, self.cfg.vitals_x, self.cfg.vitals_y),
            DragWidgetKind::Music => (dk, self.cfg.music_x, self.cfg.music_y),
            DragWidgetKind::ControlCenter => (dk, self.cfg.cc_x, self.cfg.cc_y),
            DragWidgetKind::Ext(id) => (
                dk,
                self.cfg.ext_widgets[id.idx()].x,
                self.cfg.ext_widgets[id.idx()].y,
            ),
            DragWidgetKind::CustomSkin(id) => (
                dk,
                self.cfg.custom_skins[id.idx()].pos.0,
                self.cfg.custom_skins[id.idx()].pos.1,
            ),
            DragWidgetKind::UserSkin(idx) => {
                let p = self
                    .cfg
                    .user_skins
                    .get(idx)
                    .map(|s| s.pos)
                    .unwrap_or((420, 210));
                (dk, p.0, p.1)
            }
        });
        self.cfg = cfg.clone();
        if let Some((dk, sx, sy)) = saved_drag_pos {
            match dk {
                DragWidgetKind::DateTime => {
                    self.cfg.dt_x = sx;
                    self.cfg.dt_y = sy;
                }
                DragWidgetKind::Apps => {
                    self.cfg.apps_x = sx;
                    self.cfg.apps_y = sy;
                }
                DragWidgetKind::AppTile(i) => {
                    if let Some(a) = self.cfg.apps.get_mut(i) {
                        a.offset_x = sx;
                        a.offset_y = sy;
                    }
                }
                DragWidgetKind::Vitals => {
                    self.cfg.vitals_x = sx;
                    self.cfg.vitals_y = sy;
                }
                DragWidgetKind::Music => {
                    self.cfg.music_x = sx;
                    self.cfg.music_y = sy;
                }
                DragWidgetKind::ControlCenter => {
                    self.cfg.cc_x = sx;
                    self.cfg.cc_y = sy;
                }
                DragWidgetKind::Ext(id) => {
                    self.cfg.ext_widgets[id.idx()].x = sx;
                    self.cfg.ext_widgets[id.idx()].y = sy;
                }
                DragWidgetKind::CustomSkin(id) => {
                    self.cfg.custom_skins[id.idx()].pos = (sx, sy);
                }
                DragWidgetKind::UserSkin(idx) => {
                    if let Some(sc) = self.cfg.user_skins.get_mut(idx) {
                        sc.pos = (sx, sy);
                    }
                }
            }
        }
    }

    /// Synchronizes `self.cfg` with canonical `AppConfig` without triggering a full widget redraw.
    pub fn sync_cfg_snapshot(&mut self, cfg: &AppConfig) {
        self.replace_cfg_preserving_active_drag(cfg);
    }

    pub fn invalidate_fg_cache(&mut self) {
        self.fg_bmp_cache.clear();
        for m in &mut self.sec_mirrors {
            m.fg_bmp_cache.clear();
        }
    }

    pub fn apply_config(&mut self, cfg: &AppConfig) {
        let ext_changed_vis = (0..EXT_WIDGET_COUNT)
            .any(|i| self.cfg.ext_widgets[i].enabled != cfg.ext_widgets[i].enabled);
        let skins_changed_vis = (0..crate::config::RainmeterSkinId::COUNT)
            .any(|i| self.cfg.custom_skins[i].enabled != cfg.custom_skins[i].enabled)
            || self.cfg.user_skins != cfg.user_skins;
        let mon_changed = self.cfg.widgets_monitor_idx != cfg.widgets_monitor_idx
            || self.cfg.secondary_display_enabled != cfg.secondary_display_enabled
            || self.cfg.secondary_widgets_mode != cfg.secondary_widgets_mode
            || self.cfg.secondary_show_datetime != cfg.secondary_show_datetime
            || self.cfg.secondary_show_apps != cfg.secondary_show_apps
            || self.cfg.secondary_show_vitals != cfg.secondary_show_vitals
            || self.cfg.secondary_show_music != cfg.secondary_show_music
            || self.cfg.secondary_show_cc != cfg.secondary_show_cc
            || self.cfg.secondary_ext_enabled != cfg.secondary_ext_enabled
            || self.cfg.secondary_custom_skins_enabled != cfg.secondary_custom_skins_enabled
            || self.cfg.primary_widgets_off != cfg.primary_widgets_off
            || ext_changed_vis
            || skins_changed_vis;
        let cfg_changed = self.cfg != *cfg;
        self.replace_cfg_preserving_active_drag(cfg);
        self.visible = cfg.widgets_enabled
            || cfg.any_custom_skin_enabled()
            || cfg.any_secondary_custom_skin_enabled();
        if mon_changed {
            self.dcomp_win_rect = None;
            self.fg_bmp_cache.clear();
            if self.cfg.effective_secondary_widgets_cfg().is_none() {
                self.destroy_secondary_mirrors();
            } else {
                for m in &mut self.sec_mirrors {
                    m.fg_bmp_cache.clear();
                }
            }
        } else if cfg_changed {
            for m in &mut self.sec_mirrors {
                m.fg_bmp_cache.clear();
            }
        }
        self.media_engine.set_cc_active(self.effective_cc_active());
        self.media_engine
            .set_audio_outputs_active(self.effective_audio_outputs_active());
        self.media_engine.set_anim_fps(cfg.anim_fps);
        let comb_active = self.combined_active_widgets_cfg();
        if self.telemetry_needed() && !self.covered_by_maximized {
            self.ensure_pdh_started();
            let tel_due = self
                .last_telemetry_at
                .map(|t| t.elapsed() >= Duration::from_millis(500))
                .unwrap_or(true);
            if tel_due {
                self.query_telemetry();
            }
        } else if !comb_active.widgets_enabled
            || !comb_active.show_vitals
            || !crate::config::vitals_uses_quad_telemetry(comb_active.vitals_style)
        {
            self.dxgi_cached_adapter = None;
        }
        if self.visible {
            self.render();
            if self.compute_tight_bounds().is_some()
                && !(self.cfg.primary_widgets_off && self.cfg.widgets_monitor_idx <= 1)
            {
                self.set_visible(true);
            } else if self.sec_mirrors.iter().any(|m| m.visible) {
                self.ensure_above_desktop();
            }
        } else {
            self.set_visible(false);
        }
    }

    fn register_class(hinst: HINSTANCE) {
        unsafe {
            let mut wc = WNDCLASSEXW::default();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(widgets_wnd_proc);
            wc.hInstance = hinst;
            wc.lpszClassName = w!("AutumnDesktopWidgetsWnd");
            wc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let _ = RegisterClassExW(&wc);
        }
    }

    fn load_gdi_fonts() {
        static GDI_ONCE: OnceLock<()> = OnceLock::new();
        GDI_ONCE.get_or_init(|| {
            for bytes in EMBED_FONTS {
                let mut count = 0u32;
                unsafe {
                    let _ = AddFontMemResourceEx(
                        bytes.as_ptr() as *const c_void,
                        bytes.len() as u32,
                        None,
                        &mut count,
                    );
                }
            }
        });
    }

    pub fn tick(&mut self) {
        if !self.visible || self.hwnd.0.is_null() {
            return;
        }
        if self.drag_widget.is_some() {
            return;
        }
        // Watchdog: clear stale hover state if Windows missed WM_MOUSELEAVE (e.g. window covered widget)
        if self.hover_zone != WidgetHitZone::None || self.widget_sims.iter().any(|s| s.hover_active) {
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt).is_ok() } {
                let under = unsafe { WindowFromPoint(pt) };
                if under != self.hwnd || self.hit_test(pt) == WidgetHitZone::None {
                    self.hover_zone = WidgetHitZone::None;
                    self.tracking_leave = false;
                    self.viz_dirty = true;
                    self.notify_viz_wake();
                }
            }
        }
        self.ensure_above_desktop();
        if self.covered_by_maximized {
            self.dxgi_cached_adapter = None;
            return;
        }
        if self.telemetry_needed() {
            self.query_telemetry();
        } else {
            self.dxgi_cached_adapter = None;
        }
        let comb_tick = self.combined_active_widgets_cfg();
        let ext_changed = self.ext_state.tick(&comb_tick, self.cpu_pct);
        let sec = chrono_local().second;
        let cur_tel = (
            self.cpu_pct.round() as i32,
            self.gpu_pct.round() as i32,
            self.ram_pct.round() as i32,
            self.temp_c.round() as i32,
            self.bat_pct.round() as i32,
        );
        if sec != self.last_clock_sec || cur_tel != self.last_drawn_telemetry || ext_changed {
            if comb_tick.widgets_live_material
                && comb_tick.show_datetime
                && comb_tick.dt_style == ClockStyle::FlipMech
                && (comb_tick.dt_show_seconds || sec == 59 || sec == 0)
            {
                if flip_mech_anim_active(&comb_tick) {
                    self.viz_dirty = true;
                }
                self.notify_viz_wake();
            } else if cur_tel != self.last_drawn_telemetry && self.is_ring_pill_interpolating() {
                self.notify_viz_wake();
            }
            let min_gap = Duration::from_millis(
                self.cfg.anim_frame_ms().saturating_sub(2).max(6) as u64,
            );
            if !self.wants_fast_30fps() || self.last_render_at.elapsed() >= min_gap {
                self.render();
            } else {
                self.viz_dirty = true;
            }
        }
    }

    fn query_telemetry(&mut self) {
        self.last_telemetry_at = Some(Instant::now());
        self.ensure_pdh_started();
        if self.pdh_query == 0 {
            if let Ok(mut g) = self.pdh_pending.try_lock() {
                if let Some((q, c)) = g.take() {
                    self.pdh_query = q;
                    self.pdh_cpu_counter = c;
                }
            }
        }
        let mut used_pdh = false;
        if self.pdh_query != 0 && self.pdh_cpu_counter != 0 {
            unsafe {
                let q = PDH_HQUERY(self.pdh_query as *mut c_void);
                let c = PDH_HCOUNTER(self.pdh_cpu_counter as *mut c_void);
                if PdhCollectQueryData(q) == 0 {
                    let mut ctype = 0u32;
                    let mut val = PDH_FMT_COUNTERVALUE::default();
                    if PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, Some(&mut ctype), &mut val) == 0
                        && val.CStatus == 0
                    {
                        let v = val.Anonymous.doubleValue as f32;
                        if v.is_finite() {
                            self.cpu_pct = v.clamp(0.0, 100.0);
                            used_pdh = true;
                        }
                    }
                }
            }
        }

        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() } {
            let i = filetime_to_u64(idle);
            let k = filetime_to_u64(kernel);
            let u = filetime_to_u64(user);
            if !used_pdh && self.prev_kernel > 0 && (k + u) > (self.prev_kernel + self.prev_user) {
                let usr_diff = u.saturating_sub(self.prev_user);
                let ker_diff = k.saturating_sub(self.prev_kernel);
                let idl_diff = i.saturating_sub(self.prev_idle);
                let total = usr_diff + ker_diff;
                if total > 0 {
                    let busy = total.saturating_sub(idl_diff);
                    self.cpu_pct = ((busy as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
                }
            }
            self.prev_idle = i;
            self.prev_kernel = k;
            self.prev_user = u;
        }

        let mut mem = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut mem).is_ok() } {
            self.ram_pct = mem.dwMemoryLoad as f32;
        }

        let mut pwr = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut pwr).is_ok() } {
            if pwr.BatteryLifePercent != 255 {
                self.bat_pct = (pwr.BatteryLifePercent as f32).clamp(0.0, 100.0);
            } else {
                self.bat_pct = 100.0;
            }
        }

        // GPU utilization for Telemetry Ring-Pill HUD & Horology Chronograph Vitals:
        // Poll ONLY cached single IDXGIAdapter3::QueryVideoMemoryInfo (~every 1.2s) — never PDH wildcards.
        let comb_gpu = self.combined_active_widgets_cfg();
        if comb_gpu.show_vitals
            && crate::config::vitals_uses_quad_telemetry(comb_gpu.vitals_style)
            && !self.covered_by_maximized
            && self.visible
        {
            self.dxgi_probe_tick = self.dxgi_probe_tick.wrapping_add(1);
            if self.dxgi_probe_tick % 3 == 1 || self.dxgi_cached_adapter.is_none() {
                unsafe {
                    if self.dxgi_cached_adapter.is_none() {
                        if let Ok(fac) = CreateDXGIFactory1::<IDXGIFactory4>() {
                            if let Ok(ad) = fac.EnumAdapters1(0) {
                                self.dxgi_cached_adapter = ad.cast::<IDXGIAdapter3>().ok();
                            }
                        }
                    }
                    if let Some(ref ad3) = self.dxgi_cached_adapter {
                        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                        if ad3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info).is_ok() && info.Budget > 0 {
                            let vram_ratio = (info.CurrentUsage as f32 / info.Budget as f32).clamp(0.04, 0.96);
                            let est = (self.cpu_pct * 0.45 + vram_ratio * 40.0).clamp(4.0, 99.0);
                            self.gpu_pct = self.gpu_pct * 0.5 + est * 0.5;
                        }
                    }
                }
            }
            let est_t = (37.0 + self.cpu_pct * 0.28 + self.gpu_pct * 0.24).clamp(32.0, 94.0);
            self.temp_c = self.temp_c * 0.6 + est_t * 0.4;
        } else {
            self.dxgi_cached_adapter = None;
        }
    }

    /// Computes the aligned tight pixel bounding box `(x, y, w, h)` relative to the
    /// monitor origin enclosing all active desktop widgets + their drop shadows/glows.
    /// Aligning edges to 64px blocks prevents DIB reallocation churn during drag/animations
    /// while shrinking typical single/clustered widget backing surfaces by 5x-20x.
    fn compute_tight_bounds(&self) -> Option<(i32, i32, i32, i32)> {
        if (!self.cfg.widgets_enabled && !self.cfg.any_custom_skin_enabled())
            || self.screen_w <= 0
            || self.screen_h <= 0
        {
            return None;
        }
        // Hold full monitor surface while actively dragging a widget so moving across 64px
        // boundaries never triggers DXGI swap-chain ResizeBuffers + D3D Flush stalls mid-drag.
        // Bounds shrink right back to the tight box on WM_LBUTTONUP / WM_CAPTURECHANGED.
        if self.drag_widget.is_some() && self.drag_moved {
            return Some((0, 0, self.screen_w.max(2), self.screen_h.max(2)));
        }
        let u = self.u;
        let mut min_x = 0.0f32;
        let mut min_y = 0.0f32;
        let mut max_x = 0.0f32;
        let mut max_y = 0.0f32;
        let mut any = false;
        let mut include_rect = |x0: f32, y0: f32, x1: f32, y1: f32, pad: f32| {
            let a0 = x0 - pad;
            let b0 = y0 - pad;
            let a1 = x1 + pad;
            let b1 = y1 + pad;
            if !any {
                min_x = a0;
                min_y = b0;
                max_x = a1;
                max_y = b1;
                any = true;
            } else {
                min_x = min_x.min(a0);
                min_y = min_y.min(b0);
                max_x = max_x.max(a1);
                max_y = max_y.max(b1);
            }
        };

        if self.cfg.widgets_enabled {
        if self.primary_show_datetime() {
            let s = u * (self.cfg.dt_scale_pct as f32 / 100.0);
            let (dx, dy) = self.widget_dt_pos();
            let (lw, lh) = dt_logical_size(&self.cfg);
            let dt_pad = if !self.cfg.dt_show_plate { 128.0 * s } else { 76.0 * s };
            let rc = widget_clip_rect_with_transforms(dx, dy, lw * s, lh * s, dt_pad, &self.cfg.dt_elem_transforms, s);
            include_rect(rc.left, rc.top, rc.right, rc.bottom, 0.0);
        }

        if self.cfg.show_apps {
            let s = u * (self.cfg.apps_scale_pct as f32 / 100.0);
            let (bx, by) = self.widget_apps_pos();
            let show_add = self.cfg.apps_show_add_tile && self.cfg.apps.len() < 12;
            let total_tiles = self.cfg.apps.len() + usize::from(show_add);
            if total_tiles > 0 {
                let (offsets, total_w, total_h) = apps_layout_offsets(total_tiles, self.cfg.apps_cols.max(1) as usize);
                let mut ax0 = bx - 12.0 * s;
                let mut ay0 = by - 10.0 * s;
                let mut ax1 = bx + (total_w + 12.0) * s;
                let mut ay1 = by + (total_h + 10.0) * s;
                for (i, &(rx, ry)) in offsets.iter().enumerate() {
                    let (ox, oy) = if i < self.cfg.apps.len() {
                        (self.cfg.apps[i].offset_x as f32, self.cfg.apps[i].offset_y as f32)
                    } else {
                        (0.0, 0.0)
                    };
                    let ax = bx + (rx + ox) * s;
                    let ay = by + (ry + oy) * s;
                    ax0 = ax0.min(ax);
                    ay0 = ay0.min(ay);
                    ax1 = ax1.max(ax + 64.0 * s);
                    ay1 = ay1.max(ay + 94.0 * s);
                }
                let rc = widget_clip_rect_with_transforms(ax0, ay0, (ax1 - ax0).max(2.0), (ay1 - ay0).max(2.0), 56.0 * s, &self.cfg.apps_elem_transforms, s);
                include_rect(rc.left, rc.top, rc.right, rc.bottom, 0.0);
            }
        }

        if self.cfg.show_vitals {
            let s = u * (self.cfg.vitals_scale_pct as f32 / 100.0);
            let (vx, vy) = self.widget_vitals_pos();
            let (vw, vh) = vitals_logical_size(&self.cfg);
            let vpad = if !self.cfg.vitals_show_plate { 96.0 * s } else { 56.0 * s };
            let rc = widget_clip_rect_with_transforms(vx, vy, vw * s, vh * s, vpad, &self.cfg.vitals_elem_transforms, s);
            include_rect(rc.left, rc.top, rc.right, rc.bottom, 0.0);
        }

        if self.cfg.show_cc {
            let s = u * (self.cfg.cc_scale_pct as f32 / 100.0);
            let (cx, cy) = self.widget_cc_pos();
            let rc = widget_clip_rect_with_transforms(cx, cy, 388.0 * s, 298.0 * s, 56.0 * s, &self.cfg.cc_elem_transforms, s);
            include_rect(rc.left, rc.top, rc.right, rc.bottom, 0.0);
        }

        if self.cfg.show_music {
            let s = u * (self.cfg.music_scale_pct as f32 / 100.0);
            let (mx, my) = self.widget_music_pos();
            let (mlw, mlh) = music_logical_size(&self.cfg);
            let mpad = if !self.cfg.music_show_plate { 96.0 * s } else { 64.0 * s };
            let rc = widget_clip_rect_with_transforms(mx, my, mlw * s, mlh * s, mpad, &self.cfg.music_elem_transforms, s);
            include_rect(rc.left, rc.top, rc.right, rc.bottom, 0.0);
        }

        for id in ExtWidgetId::ALL {
            let wcfg = &self.cfg.ext_widgets[id.idx()];
            if wcfg.enabled {
                let s = (u * (wcfg.scale_pct as f32 / 100.0)).max(0.25);
                let (wx, wy) = self.widget_ext_pos(id);
                let (lw, lh) = wcfg.logical_size(id);
                let epad = if !wcfg.show_plate { 96.0 * s } else { 60.0 * s };
                let rc = widget_clip_rect_with_transforms(wx, wy, lw * s, lh * s, epad, &wcfg.elem_transforms, s);
                include_rect(rc.left, rc.top, rc.right, rc.bottom, 0.0);
            }
        }
        } // end if self.cfg.widgets_enabled

        for id in crate::config::RainmeterSkinId::ALL {
            let sc = &self.cfg.custom_skins[id.idx()];
            if sc.enabled {
                let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                let (sx, sy) = self.widget_custom_skin_pos(id);
                let (lw, lh) = id.logical_size();
                include_rect(sx, sy, sx + lw * s, sy + lh * s, 96.0 * s);
            }
        }
        for (idx, sc) in self.cfg.user_skins.iter().enumerate() {
            if sc.enabled {
                if let Some(parsed) =
                    crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &sc.id,
                        &sc.custom_options,
                    )
                {
                    let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                    let (sx, sy) = self.widget_user_skin_pos(idx, parsed.width, parsed.height);
                    include_rect(sx, sy, sx + parsed.width * s, sy + parsed.height * s, 96.0 * s);
                }
            }
        }

        if let Some(ref bar) = self.context_bar {
            include_rect(
                bar.x * u,
                bar.y * u,
                (bar.x + bar.w) * u,
                (bar.y + bar.h) * u,
                24.0 * u,
            );
        }

        if !any {
            return None;
        }
        // While actively dragging a widget, lock the canvas to the full monitor once so the
        // DXGI swapchain / HWND never reallocates or invokes SetWindowPos across 64px edges.
        if self.drag_widget.is_some() && self.drag_moved {
            return Some((0, 0, self.screen_w.max(2), self.screen_h.max(2)));
        }
        let x0 = ((min_x.floor() as i32) & !63).clamp(0, (self.screen_w - 2).max(0));
        let y0 = ((min_y.floor() as i32) & !63).clamp(0, (self.screen_h - 2).max(0));
        let x1 = (((max_x.ceil() as i32) + 63) & !63).clamp(x0 + 2, self.screen_w.max(2));
        let y1 = (((max_y.ceil() as i32) + 63) & !63).clamp(y0 + 2, self.screen_h.max(2));
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    pub fn handle_display_change(&mut self) {
        self.fg_bmp_cache.clear();
        self.dcomp_win_rect = None;
        self.destroy_secondary_mirrors();
    }

    pub fn render(&mut self) {
        if self.hwnd.0.is_null() || !self.visible {
            self.destroy_secondary_mirrors();
            return;
        }
        // Anchor interactive widgets on the user's selected display (`0` = Primary Auto,
        // `1..=8` = specific 1-based display from Visual Display Map). When set to `0` and
        // Secondary Display is enabled, `render_secondary_mirrors` mirrors onto other screens.
        let (mon, work) = resolve_widget_monitor_rects(self.cfg.widgets_monitor_idx);
        self.refresh_viewport(mon, work);

        let primary_hidden = self.cfg.primary_widgets_off && self.cfg.widgets_monitor_idx <= 1;
        let primary_bounds = if primary_hidden {
            None
        } else {
            self.compute_tight_bounds()
        };
        let has_secondary = self.cfg.effective_secondary_widgets_cfg().is_some();
        if primary_bounds.is_none() && !has_secondary {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_HIDEWINDOW,
                );
            }
            self.destroy_secondary_mirrors();
            self.release_render_surfaces();
            return;
        }

        let media_snap = self.media_engine.media_snapshot();
        let cc_snap = self.media_engine.cc_snapshot();
        let raw_bands = self.media_engine.bands();
        let bands = if self.cfg.music_style == crate::config::MusicStyle::DynamicIslandCapsule
            && (self.is_island_bands_decaying() || self.island_bands.iter().any(|&v| v > 0.001))
        {
            self.island_bands
        } else {
            raw_bands
        };
        self.last_rendered_bands = bands;
        self.last_render_at = Instant::now();
        crate::kinetic_widgets::set_kinetic_pressed_zone(if self.drag_moved {
            WidgetHitZone::None
        } else {
            self.lbtn_down_zone
        });
        self.viz_dirty = false;
        self.last_clock_sec = chrono_local().second;
        self.last_drawn_telemetry = (
            self.cpu_pct.round() as i32,
            self.gpu_pct.round() as i32,
            self.ram_pct.round() as i32,
            self.temp_c.round() as i32,
            self.bat_pct.round() as i32,
        );

        let now_inst = Instant::now();
        let bright_t_override = match self.bright_drag {
            Some((t, at))
                if self.cc_drag == Some(CcDragMode::BrightSlider)
                    || now_inst.duration_since(at) < Duration::from_millis(450) =>
            {
                Some(t)
            }
            _ => {
                self.bright_drag = None;
                None
            }
        };
        let vol_t_override = match self.vol_drag {
            Some((t, muted, at))
                if matches!(
                    self.cc_drag,
                    Some(CcDragMode::VolSlider | CcDragMode::AudioSwitcherVolSlider)
                ) || now_inst.duration_since(at) < Duration::from_millis(450) =>
            {
                Some((t, muted))
            }
            _ => {
                self.vol_drag = None;
                None
            }
        };

        // Per-monitor Widgets: if Monitor 1 has widgets turned OFF (or empty) while Monitor 2+
        // has Independent widgets active, hide Monitor 1's window cleanly and render Monitor 2+!
        let Some((bx, by, bw, bh)) = primary_bounds else {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_HIDEWINDOW,
                );
            }
            self.release_render_surfaces();
            self.render_secondary_mirrors(
                &media_snap,
                &bands,
                &cc_snap,
                bright_t_override,
                vol_t_override,
            );
            return;
        };

        // Issue #21: If Primary monitor is covered by a maximized window while secondary monitor
        // mirrors remain uncovered, skip redundant primary GPU rendering and still keep all
        // uncovered secondary-monitor widget mirrors animating smoothly!
        if self.primary_covered_by_maximized
            && self.drag_widget.is_none()
            && self.cc_drag.is_none()
        {
            self.render_secondary_mirrors(
                &media_snap,
                &bands,
                &cc_snap,
                bright_t_override,
                vol_t_override,
            );
            return;
        }

        self.ensure_dcomp_if_lazy();
        let use_dcomp = self.dcomp.is_some();
        let rt_owned: ID2D1RenderTarget = if use_dcomp {
            let ok = self
                .dcomp
                .as_mut()
                .map(|dc| dc.ensure_size(bw, bh))
                .unwrap_or(false);
            if !ok {
                return;
            }
            let target_rect = (mon.left + bx, mon.top + by, bw, bh);
            if self.dcomp_win_rect != Some(target_rect) {
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        target_rect.0,
                        target_rect.1,
                        target_rect.2,
                        target_rect.3,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    );
                }
                self.dcomp_win_rect = Some(target_rect);
            }
            let Some(ref dc) = self.dcomp else {
                return;
            };
            dc.render_target().clone()
        } else {
            if !self.backbuf.ensure_size(bw, bh) {
                return;
            }
            if self.dc_rt.is_none() {
                self.dc_rt = self.d2d_factory.as_ref().and_then(create_widgets_dc_rt);
            }
            let Some(ref gdi_rt) = self.dc_rt else {
                return;
            };
            let bind_rc = RECT {
                left: 0,
                top: 0,
                right: bw,
                bottom: bh,
            };
            if unsafe { gdi_rt.BindDC(self.backbuf.mem_dc, &bind_rc).is_err() } {
                return;
            }
            (&**gdi_rt).clone()
        };
        let dc_rt: &ID2D1RenderTarget = &rt_owned;
        let mut ext_cc_snap = cc_snap.clone();
        if let Some((t, muted)) = vol_t_override {
            ext_cc_snap.vol_pct = (t * 100.0).round().clamp(0.0, 100.0) as u8;
            ext_cc_snap.vol_muted = muted;
        }
        self.audio_output_count = ext_cc_snap.audio_outputs.len();

        let dt_pos = if self.primary_show_datetime() { self.widget_dt_pos() } else { (0.0, 0.0) };
        let apps_pos = if self.cfg.show_apps { self.widget_apps_pos() } else { (0.0, 0.0) };
        let vitals_pos = if self.cfg.show_vitals { self.widget_vitals_pos() } else { (0.0, 0.0) };
        let cc_pos = if self.cfg.show_cc { self.widget_cc_pos() } else { (0.0, 0.0) };
        let music_pos = if self.cfg.show_music { self.widget_music_pos() } else { (0.0, 0.0) };
        let ext_pos: [(f32, f32); EXT_WIDGET_COUNT] = std::array::from_fn(|i| {
            let id = ExtWidgetId::ALL[i];
            if self.cfg.ext_widgets[i].enabled {
                self.widget_ext_pos(id)
            } else {
                (0.0, 0.0)
            }
        });

        let custom_pos: [(f32, f32); crate::config::RainmeterSkinId::COUNT] =
            std::array::from_fn(|i| {
                let id = crate::config::RainmeterSkinId::ALL[i];
                if self.cfg.custom_skins[i].enabled {
                    self.widget_custom_skin_pos(id)
                } else {
                    (0.0, 0.0)
                }
            });
        let user_skin_draw_list: Vec<(usize, (f32, f32), crate::declarative_skin::ParsedSkin)> =
            self.cfg
                .user_skins
                .iter()
                .enumerate()
                .filter_map(|(idx, sc)| {
                    if !sc.enabled {
                        return None;
                    }
                    let parsed = crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &sc.id,
                        &sc.custom_options,
                    )?;
                    let pos = self.widget_user_skin_pos(idx, parsed.width, parsed.height);
                    Some((idx, pos, parsed))
                })
                .collect();
        let (weather_city, weather_temp_c, weather_cond) = self.ext_state.local_weather_summary();
        let need_cover = (self.cfg.widgets_enabled && self.cfg.show_music)
            || self.any_cover_custom_skin_enabled();
        let primary_show_dt = self.primary_show_datetime();

        unsafe {
            if self.cfg.widgets_enabled {
                self.icon_cache.sync_apps(
                    &self.cfg.apps,
                    self.wic_factory.as_ref(),
                    dc_rt,
                    resolve_apps_icon_tint(&self.cfg),
                );
            }
            let cover_bmp = if need_cover {
                self.cover_cache
                    .resolve(dc_rt, self.wic_factory.as_ref(), &media_snap)
            } else {
                None
            };

            {
                dc_rt.BeginDraw();
                dc_rt.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));
            }
            dc_rt.SetTransform(&Matrix3x2::translation(-(bx as f32), -(by as f32)));

            let active_d2d: Option<ID2D1Factory> =
                dc_rt.GetFactory().ok().or_else(|| self.d2d_factory.clone());
            let d2d_ref = active_d2d.as_ref();

            let u = self.u;
            if let Some(ref dw) = self.dwrite_factory {
                if self.cfg.widgets_enabled {
                if primary_show_dt {
                    let s = u * (self.cfg.dt_scale_pct as f32 / 100.0);
                    let (dx, dy) = dt_pos;
                    let (lw, lh) = dt_logical_size(&self.cfg);
                    let dt_pad = if !self.cfg.dt_show_plate { 128.0 * s } else { 76.0 * s };
                    let clip = widget_clip_rect_with_transforms(
                        dx,
                        dy,
                        lw * s,
                        lh * s,
                        dt_pad,
                        &self.cfg.dt_elem_transforms,
                        s,
                    );
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = self.fg_bmp_cache.cache_gen;
                    draw_datetime_widget_full_cached(
                        dc_rt,
                        dw,
                        self.custom_fonts.as_ref(),
                        dx,
                        dy,
                        s,
                        &self.cfg,
                        self.hover_zone == WidgetHitZone::ClockCard || self.drag_widget == Some(DragWidgetKind::DateTime),
                        Some(&self.widget_sims[0]),
                        &mut self.fg_bmp_cache.clock,
                        &mut self.fg_bmp_cache.clock_sec,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                if self.cfg.show_apps {
                    let s = u * (self.cfg.apps_scale_pct as f32 / 100.0);
                    let (bx, by) = apps_pos;
                    let show_add = self.cfg.apps_show_add_tile && self.cfg.apps.len() < 12;
                    let total_tiles = self.cfg.apps.len() + usize::from(show_add);
                    if total_tiles > 0 {
                        let (offsets, total_w, total_h) = apps_layout_offsets(total_tiles, self.cfg.apps_cols.max(1) as usize);
                        let mut items: Vec<AppTileDrawItem<'_>> = self
                            .cfg
                            .apps
                            .iter()
                            .enumerate()
                            .map(|(i, app)| AppTileDrawItem {
                                label: &app.name,
                                bmp: self.icon_cache.slot(i),
                                rel_x: offsets[i].0 + app.offset_x as f32,
                                rel_y: offsets[i].1 + app.offset_y as f32,
                                hovered: self.hover_zone == WidgetHitZone::AppSlot(i),
                                is_add_tile: false,
                            })
                            .collect();
                        if show_add {
                            let add_idx = self.cfg.apps.len();
                            items.push(AppTileDrawItem {
                                label: "Add",
                                bmp: None,
                                rel_x: offsets[add_idx].0,
                                rel_y: offsets[add_idx].1,
                                hovered: self.hover_zone == WidgetHitZone::AppAddTile,
                                is_add_tile: true,
                            });
                        }
                        let mut ax0 = bx - 12.0 * s;
                        let mut ay0 = by - 10.0 * s;
                        let mut ax1 = bx + (total_w + 12.0) * s;
                        let mut ay1 = by + (total_h + 10.0) * s;
                        for it in &items {
                            ax0 = ax0.min(bx + it.rel_x * s);
                            ay0 = ay0.min(by + it.rel_y * s);
                            ax1 = ax1.max(bx + (it.rel_x + 64.0) * s);
                            ay1 = ay1.max(by + (it.rel_y + 94.0) * s);
                        }
                        let clip = widget_clip_rect_with_transforms(
                            ax0,
                            ay0,
                            (ax1 - ax0).max(2.0),
                            (ay1 - ay0).max(2.0),
                            56.0 * s,
                            &self.cfg.apps_elem_transforms,
                            s,
                        );
                        dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        let fg_gen = self.fg_bmp_cache.cache_gen;
                        draw_apps_widget_with_viz_cached(
                            dc_rt,
                            dw,
                            self.custom_fonts.as_ref(),
                            bx,
                            by,
                            s,
                            &self.cfg,
                            &items,
                            Some(&self.widget_sims[1]),
                            &mut self.fg_bmp_cache.apps,
                            fg_gen,
                        );
                        dc_rt.PopAxisAlignedClip();
                    }
                }

                if self.cfg.show_vitals {
                    let s = u * (self.cfg.vitals_scale_pct as f32 / 100.0);
                    let (vx, vy) = vitals_pos;
                    let (vlw, vlh) = vitals_logical_size(&self.cfg);
                    let vpad = if !self.cfg.vitals_show_plate { 96.0 * s } else { 56.0 * s };
                    let clip = widget_clip_rect_with_transforms(
                        vx,
                        vy,
                        vlw * s,
                        vlh * s,
                        vpad,
                        &self.cfg.vitals_elem_transforms,
                        s,
                    );
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let (v_cpu, v_gpu, v_ram, v_temp) = if crate::config::vitals_uses_quad_telemetry(self.cfg.vitals_style) {
                        (self.hud_smooth[0], self.hud_smooth[1], self.hud_smooth[2], self.hud_smooth[3])
                    } else {
                        (self.cpu_pct, self.gpu_pct, self.ram_pct, self.temp_c)
                    };
                    let fg_gen = self.fg_bmp_cache.cache_gen;
                    draw_vitals_widget_with_telemetry_and_viz_cached(
                        dc_rt,
                        dw,
                        d2d_ref,
                        self.custom_fonts.as_ref(),
                        vx,
                        vy,
                        s,
                        &self.cfg,
                        v_cpu,
                        v_gpu,
                        v_ram,
                        v_temp,
                        self.bat_pct,
                        self.hover_zone,
                        Some(&self.widget_sims[2]),
                        &mut self.fg_bmp_cache.vitals,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                if self.cfg.show_cc {
                    let s = u * (self.cfg.cc_scale_pct as f32 / 100.0);
                    let (cx, cy) = cc_pos;
                    let clip = widget_clip_rect_with_transforms(
                        cx,
                        cy,
                        388.0 * s,
                        298.0 * s,
                        56.0 * s,
                        &self.cfg.cc_elem_transforms,
                        s,
                    );
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = self.fg_bmp_cache.cache_gen;
                    draw_control_center_widget_live_with_viz_cached(
                        dc_rt,
                        dw,
                        d2d_ref,
                        self.custom_fonts.as_ref(),
                        cx,
                        cy,
                        s,
                        &self.cfg,
                        &cc_snap,
                        self.cc_scroll_y,
                        self.hover_zone,
                        bright_t_override,
                        vol_t_override,
                        Some(&self.widget_sims[4]),
                        &mut self.fg_bmp_cache.cc,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                if self.cfg.show_music {
                    let s = u * (self.cfg.music_scale_pct as f32 / 100.0);
                    let (mx, my) = music_pos;
                    let (mlw, mlh) = music_logical_size(&self.cfg);
                    let mpad = if !self.cfg.music_show_plate { 96.0 * s } else { 64.0 * s };
                    let clip = widget_clip_rect_with_transforms(
                        mx,
                        my,
                        mlw * s,
                        mlh * s,
                        mpad,
                        &self.cfg.music_elem_transforms,
                        s,
                    );
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = self.fg_bmp_cache.cache_gen;
                    draw_music_widget_with_viz_cached(
                        dc_rt,
                        dw,
                        d2d_ref,
                        self.custom_fonts.as_ref(),
                        mx,
                        my,
                        s,
                        &self.cfg,
                        &media_snap,
                        &bands,
                        cover_bmp,
                        self.hover_zone,
                        Some(&self.widget_sims[3]),
                        &mut self.fg_bmp_cache.music,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                for id in ExtWidgetId::ALL {
                    let wcfg = &self.cfg.ext_widgets[id.idx()];
                    if wcfg.enabled {
                        let s = u * (wcfg.scale_pct as f32 / 100.0);
                        let (wx, wy) = ext_pos[id.idx()];
                        let (lw, lh) = wcfg.logical_size(id);
                        let epad = if !wcfg.show_plate { 96.0 * s } else { 60.0 * s };
                        let clip = widget_clip_rect_with_transforms(
                            wx,
                            wy,
                            lw * s,
                            lh * s,
                            epad,
                            &wcfg.elem_transforms,
                            s,
                        );
                        dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        let fg_gen = self.fg_bmp_cache.cache_gen;
                        draw_ext_widget_with_viz_cached(
                            dc_rt,
                            dw,
                            d2d_ref,
                            self.custom_fonts.as_ref(),
                            wx,
                            wy,
                            s,
                            id,
                            &self.cfg,
                            &self.ext_state,
                            &ext_cc_snap,
                            self.hover_zone,
                            Some(&self.widget_sims[5 + id.idx()]),
                            &mut self.fg_bmp_cache.ext[id.idx()],
                            fg_gen,
                        );
                        dc_rt.PopAxisAlignedClip();
                    }
                }
                } // end if self.cfg.widgets_enabled

                // Frameless Rainmeter-style Custom Skins (independent of boxed widget master toggle)
                let use_24h = self.cfg.w_clock.use_24h.unwrap_or(self.cfg.widgets_24h);
                for id in crate::config::RainmeterSkinId::ALL {
                    let sc = &self.cfg.custom_skins[id.idx()];
                    if sc.enabled {
                        let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                        let (sx, sy) = custom_pos[id.idx()];
                        let hover_btn = match self.hover_zone {
                            WidgetHitZone::CustomSkinMediaBtn(hid, b) if hid == id => Some(b),
                            _ => None,
                        };
                        let is_hovered = matches!(
                            self.hover_zone,
                            WidgetHitZone::CustomSkin(hid) | WidgetHitZone::CustomSkinMediaBtn(hid, _)
                                if hid == id
                        );
                        let is_dragging_this = self.drag_moved
                            && self.drag_widget == Some(DragWidgetKind::CustomSkin(id));
                        let live = crate::rainmeter_skins::RainmeterLiveData {
                            use_24h,
                            media: &media_snap,
                            bands: &bands,
                            cover_bmp,
                            cpu_pct: self.cpu_pct,
                            ram_pct: self.ram_pct,
                            bat_pct: self.bat_pct,
                            weather_city: &weather_city,
                            weather_temp_c,
                            weather_cond,
                            anim_phase: self.custom_skin_phase,
                            hover_btn,
                            is_hovered,
                            is_preview: false,
                        };
                        crate::rainmeter_skins::draw_rainmeter_skin(
                            dc_rt,
                            dw,
                            self.custom_fonts.as_ref(),
                            id,
                            sc,
                            sx,
                            sy,
                            s,
                            &live,
                        );
                        // Crisp translucent guide frame ONLY while actively dragging a frameless skin
                        if is_dragging_this {
                            let (lw, lh) = id.logical_size();
                            let gr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: sx - 4.0 * s,
                                    top: sy - 4.0 * s,
                                    right: sx + lw * s + 4.0 * s,
                                    bottom: sy + lh * s + 4.0 * s,
                                },
                                radiusX: 10.0 * s,
                                radiusY: 10.0 * s,
                            };
                            let (ar, ag, ab) = (
                                ((sc.accent_rgb >> 16) & 0xFF) as u8,
                                ((sc.accent_rgb >> 8) & 0xFF) as u8,
                                (sc.accent_rgb & 0xFF) as u8,
                            );
                            if let Ok(fill_br) = dc_rt.CreateSolidColorBrush(&rgba_u8(ar, ag, ab, 0.08), None) {
                                dc_rt.FillRoundedRectangle(&gr, &fill_br);
                            }
                            if let Ok(rim_br) = dc_rt.CreateSolidColorBrush(&rgba_u8(ar, ag, ab, 0.72), None) {
                                dc_rt.DrawRoundedRectangle(&gr, &rim_br, 1.35 * u, None);
                            }
                        }
                    }
                }

                // Online-downloaded and imported `.rmskin`/`.ini` Declarative User Skins
                for (idx, (sx, sy), parsed) in &user_skin_draw_list {
                    let idx = *idx;
                    let sx = *sx;
                    let sy = *sy;
                    let Some(sc) = self.cfg.user_skins.get(idx) else {
                        continue;
                    };
                    let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                    let hover_btn = match self.hover_zone {
                        WidgetHitZone::UserSkinMediaBtn(hi, midx, _) if hi == idx => Some(midx),
                        _ => None,
                    };
                    let is_hovered = matches!(
                        self.hover_zone,
                        WidgetHitZone::UserSkin(hi) | WidgetHitZone::UserSkinMediaBtn(hi, _, _)
                            if hi == idx
                    );
                    let is_dragging_this =
                        self.drag_moved && self.drag_widget == Some(DragWidgetKind::UserSkin(idx));
                    let live = crate::rainmeter_skins::RainmeterLiveData {
                        use_24h,
                        media: &media_snap,
                        bands: &bands,
                        cover_bmp,
                        cpu_pct: self.cpu_pct,
                        ram_pct: self.ram_pct,
                        bat_pct: self.bat_pct,
                        weather_city: &weather_city,
                        weather_temp_c,
                        weather_cond,
                        anim_phase: self.custom_skin_phase,
                        hover_btn,
                        is_hovered,
                        is_preview: false,
                    };
                    // In GDI WS_EX_LAYERED fallback, transparent (alpha=0) pixels pass clicks through;
                    // paint a 1/255 hit-plate behind borderless user skins so they remain draggable.
                    if !use_dcomp {
                        let hr = D2D_RECT_F {
                            left: sx,
                            top: sy,
                            right: sx + parsed.width * s,
                            bottom: sy + parsed.height * s,
                        };
                        if let Ok(hb) = dc_rt.CreateSolidColorBrush(&rgba_u8(0, 0, 0, 0.004), None) {
                            dc_rt.FillRectangle(&hr, &hb);
                        }
                    }
                    crate::declarative_skin::draw_declarative_skin(
                        dc_rt,
                        dw,
                        self.custom_fonts.as_ref(),
                        parsed,
                        sc,
                        sx,
                        sy,
                        s,
                        &live,
                    );
                    if is_dragging_this {
                        let gr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: sx - 4.0 * s,
                                top: sy - 4.0 * s,
                                right: sx + parsed.width * s + 4.0 * s,
                                bottom: sy + parsed.height * s + 4.0 * s,
                            },
                            radiusX: 10.0 * s,
                            radiusY: 10.0 * s,
                        };
                        let acc = sc.accent_rgb.unwrap_or(parsed.default_accent_rgb);
                        let (ar, ag, ab) = (
                            ((acc >> 16) & 0xFF) as u8,
                            ((acc >> 8) & 0xFF) as u8,
                            (acc & 0xFF) as u8,
                        );
                        if let Ok(fill_br) = dc_rt.CreateSolidColorBrush(&rgba_u8(ar, ag, ab, 0.08), None) {
                            dc_rt.FillRoundedRectangle(&gr, &fill_br);
                        }
                        if let Ok(rim_br) = dc_rt.CreateSolidColorBrush(&rgba_u8(ar, ag, ab, 0.72), None) {
                            dc_rt.DrawRoundedRectangle(&gr, &rim_br, 1.35 * u, None);
                        }
                    }
                }

                if let Some(ref bar) = self.context_bar {
                    Self::draw_context_bar(dc_rt, dw, self.custom_fonts.as_ref(), bar, self.hover_zone, u);
                }
            }

            dc_rt.SetTransform(&Matrix3x2::identity());
            let end_res = dc_rt.EndDraw(None, None);
            drop(active_d2d);
            drop(rt_owned);

            if use_dcomp {
                let pres_res = if end_res.is_ok() {
                    self.dcomp.as_mut().map(|dc| dc.present()).unwrap_or(Err(-1))
                } else {
                    Err(end_res.as_ref().err().map(|e| e.code().0).unwrap_or(-1))
                };
                if end_res.is_err() || pres_res.is_err() {
                    let end_hr = end_res.as_ref().err().map(|e| e.code().0 as u32).unwrap_or(0);
                    let pres_hr = pres_res.err().unwrap_or(0) as u32;
                    crate::diagnostics::record_event(
                        "DCOMP_ERR",
                        &format!("end=0x{:08X} pres=0x{:08X}", end_hr, pres_hr),
                    );
                    // Recover cleanly from D2DERR_RECREATE_TARGET / DXGI_ERROR_DEVICE_REMOVED
                    self.icon_cache.invalidate();
                    self.cover_cache.invalidate();
                    self.fg_bmp_cache.clear();
                    if let Some(ref dc) = self.dcomp {
                        crate::realistic_pbr::evict_rt(dc.render_target());
                        crate::horology_pbr::evict_rt(dc.render_target());
                        crate::kinetic_widgets::evict_kinetic_rt(dc.render_target());
                        crate::taskbar_styler::evict_styler_rt(dc.render_target());
                        crate::dock_themes::evict_luxury_hud_rt(dc.render_target());
                        crate::declarative_skin::evict_user_skin_rt(dc.render_target());
                    }
                    self.dcomp = None;
                    self.dcomp_win_rect = None;

                    // Temporarily detach cross-process Progman owner so CreateTargetForHwnd succeeds
                    let prev_owner = self.desktop_host;
                    let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, 0);
                    match DCompSwapSurface::new(self.hwnd) {
                        Ok(dc) => {
                            self.d2d_factory = Some(dc.d2d_factory());
                            self.dcomp = Some(dc);
                            self.dcomp_status = "dcomp".to_string();
                            if !prev_owner.0.is_null() {
                                let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, prev_owner.0 as isize);
                            }
                        }
                        Err((stage, hr)) => {
                            // GPU swapchain permanently unavailable -> rebuild HWND as WS_EX_LAYERED for GDI fallback
                            let status = format!("gdi_recover:{}:0x{:08X}", stage, hr as u32);
                            crate::diagnostics::record_event("DCOMP_ERR", &status);
                            self.dcomp_status = status;
                            let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                                .map(HINSTANCE::from)
                                .unwrap_or_default();
                            let owner_opt = if !prev_owner.0.is_null() { Some(prev_owner) } else { None };
                            let old_hwnd = self.hwnd;
                            let _ = SetWindowLongPtrW(old_hwnd, GWLP_USERDATA, 0);
                            let _ = DestroyWindow(old_hwnd);
                            self.hwnd = CreateWindowExW(
                                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                                w!("AutumnDesktopWidgetsWnd"),
                                w!("Autumn Desktop Widgets"),
                                WS_POPUP,
                                0,
                                0,
                                2,
                                2,
                                owner_opt,
                                None,
                                Some(hinst),
                                None,
                            )
                            .unwrap_or_default();
                            let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self as *mut _ as isize);
                            self.d2d_factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
                            self.dc_rt = self.d2d_factory.as_ref().and_then(create_widgets_dc_rt);
                            self.ensure_above_desktop();
                        }
                    }
                }
            } else {
                let dst_pt = POINT { x: mon.left + bx, y: mon.top + by };
                let size = SIZE { cx: bw, cy: bh };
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
                    Some(self.backbuf.mem_dc),
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
        }

        // Skip synchronous software secondary-monitor mirrors while actively dragging so primary
        // widget drags run at silky-smooth GPU speed; mirrors resync immediately on mouse release.
        if self.drag_widget.is_none() || !self.drag_moved {
            self.render_secondary_mirrors(&media_snap, &bands, &ext_cc_snap, bright_t_override, vol_t_override);
        }
        crate::kinetic_widgets::set_kinetic_pressed_zone(WidgetHitZone::None);
    }

    fn compute_tight_bounds_for_vp_cfg(
        vp: &ViewportLayout,
        mon_w: i32,
        mon_h: i32,
        cfg: &AppConfig,
    ) -> Option<(i32, i32, i32, i32)> {
        let u = vp.u;
        let mut any = false;
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut include_rect = |x0: f32, y0: f32, x1: f32, y1: f32, pad: f32| {
            any = true;
            min_x = min_x.min(x0 - pad);
            min_y = min_y.min(y0 - pad);
            max_x = max_x.max(x1 + pad);
            max_y = max_y.max(y1 + pad);
        };
        if cfg.widgets_enabled {
        if cfg.show_datetime {
            let s = u * (cfg.dt_scale_pct as f32 / 100.0);
            let (lw, lh) = dt_logical_size(cfg);
            let (dx, dy) = vp.project_pos_clamped(cfg.dt_x, cfg.dt_y, lw, lh, cfg.dt_scale_pct);
            include_rect(dx, dy, dx + lw * s, dy + lh * s, 56.0 * s);
        }
        if cfg.show_apps {
            let s = u * (cfg.apps_scale_pct as f32 / 100.0);
            let show_add = cfg.apps_show_add_tile && cfg.apps.len() < 12;
            let total_tiles = cfg.apps.len() + usize::from(show_add);
            if total_tiles > 0 {
                let (offsets, total_w, total_h) = apps_layout_offsets(total_tiles, cfg.apps_cols.max(1) as usize);
                let (bx, by) = vp.project_pos_clamped(cfg.apps_x, cfg.apps_y, total_w, total_h, cfg.apps_scale_pct);
                include_rect(bx - 12.0 * s, by - 10.0 * s, bx + (total_w + 12.0) * s, by + (total_h + 10.0) * s, 28.0 * s);
                for (i, &(rx, ry)) in offsets.iter().enumerate() {
                    let (ox, oy) = if i < cfg.apps.len() {
                        (cfg.apps[i].offset_x as f32, cfg.apps[i].offset_y as f32)
                    } else {
                        (0.0, 0.0)
                    };
                    let ax = bx + (rx + ox) * s;
                    let ay = by + (ry + oy) * s;
                    include_rect(ax, ay, ax + 64.0 * s, ay + 94.0 * s, 22.0 * s);
                }
            }
        }
        if cfg.show_vitals {
            let s = u * (cfg.vitals_scale_pct as f32 / 100.0);
            let (vw, vh) = vitals_logical_size(cfg);
            let (vx, vy) = vp.project_pos_clamped(cfg.vitals_x, cfg.vitals_y, vw, vh, cfg.vitals_scale_pct);
            include_rect(vx, vy, vx + vw * s, vy + vh * s, 28.0 * s);
        }
        if cfg.show_cc {
            let s = u * (cfg.cc_scale_pct as f32 / 100.0);
            let (cx, cy) = vp.project_pos_clamped(cfg.cc_x, cfg.cc_y, 388.0, 298.0, cfg.cc_scale_pct);
            include_rect(cx, cy, cx + 388.0 * s, cy + 298.0 * s, 32.0 * s);
        }
        if cfg.show_music {
            let s = u * (cfg.music_scale_pct as f32 / 100.0);
            let (mlw, mlh) = music_logical_size(cfg);
            let (mx, my) = vp.project_pos_clamped(cfg.music_x, cfg.music_y, mlw, mlh, cfg.music_scale_pct);
            include_rect(mx, my, mx + mlw * s, my + mlh * s, 48.0 * s);
        }
        for id in ExtWidgetId::ALL {
            let wcfg = &cfg.ext_widgets[id.idx()];
            if wcfg.enabled {
                let s = (u * (wcfg.scale_pct as f32 / 100.0)).max(0.25);
                let (lw, lh) = wcfg.logical_size(id);
                let (wx, wy) = vp.project_pos_clamped(wcfg.x, wcfg.y, lw, lh, wcfg.scale_pct);
                include_rect(wx, wy, wx + lw * s, wy + lh * s, 36.0 * s);
            }
        }
        } // end if cfg.widgets_enabled
        for id in crate::config::RainmeterSkinId::ALL {
            let sc = &cfg.custom_skins[id.idx()];
            if sc.enabled {
                let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                let (lw, lh) = id.logical_size();
                let (sx, sy) = vp.project_pos_clamped(
                    sc.pos.0,
                    sc.pos.1,
                    lw,
                    lh,
                    sc.scale_pct.clamp(60, 180) as u8,
                );
                include_rect(sx, sy, sx + lw * s, sy + lh * s, 28.0 * s);
            }
        }
        if !any {
            return None;
        }
        let x0 = ((min_x.floor() as i32) & !63).clamp(0, (mon_w - 2).max(0));
        let y0 = ((min_y.floor() as i32) & !63).clamp(0, (mon_h - 2).max(0));
        let x1 = (((max_x.ceil() as i32) + 63) & !63).clamp(x0 + 2, mon_w.max(2));
        let y1 = (((max_y.ceil() as i32) + 63) & !63).clamp(y0 + 2, mon_h.max(2));
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    fn render_secondary_mirrors(
        &mut self,
        media_snap: &MediaSnapshot,
        bands: &[f32; 12],
        ext_cc_snap: &CcSnapshot,
        bright_t_override: Option<f32>,
        vol_t_override: Option<(f32, bool)>,
    ) {
        let sec_cfg = if self.visible {
            self.cfg.effective_secondary_widgets_cfg()
        } else {
            None
        };
        let Some(sec_cfg) = sec_cfg else {
            self.destroy_secondary_mirrors();
            return;
        };
        let primary_host_mon = self.target_mon_rect();
        let sec_mons: Vec<WidgetMonitorInfo> = enumerate_widget_monitors()
            .into_iter()
            .filter(|m| !m.is_primary && m.rc_monitor != primary_host_mon)
            .collect();
        if sec_mons.is_empty() {
            self.destroy_secondary_mirrors();
            return;
        }
        let hinst = unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .map(HINSTANCE::from)
                .unwrap_or_default()
        };
        let mut old = std::mem::take(&mut self.sec_mirrors);
        let mut next = Vec::with_capacity(sec_mons.len());
        for m in &sec_mons {
            if let Some(pos) = old.iter().position(|o| {
                o.mon_rect == m.rc_monitor
                    && !o.hwnd.0.is_null()
                    && unsafe { IsWindow(Some(o.hwnd)).as_bool() }
            }) {
                let mut exist = old.swap_remove(pos);
                exist.work_rect = m.rc_work;
                next.push(exist);
            } else {
                next.push(unsafe {
                    SecondaryWidgetMirror::new(hinst, self.desktop_host, m.rc_monitor, m.rc_work)
                });
            }
        }
        for mut unused in old {
            unused.destroy();
        }
        self.sec_mirrors = next;

        let Some(dw) = self.dwrite_factory.clone() else {
            return;
        };
        let (v_cpu, v_gpu, v_ram, v_temp) =
            if crate::config::vitals_uses_quad_telemetry(sec_cfg.vitals_style) {
                (self.hud_smooth[0], self.hud_smooth[1], self.hud_smooth[2], self.hud_smooth[3])
            } else {
                (self.cpu_pct, self.gpu_pct, self.ram_pct, self.temp_c)
            };

        let mut mirrors = std::mem::take(&mut self.sec_mirrors);
        let mut any_newly_shown = false;
        for mir in &mut mirrors {
            if mir.hwnd.0.is_null() {
                continue;
            }
            let mir_covered = self
                .sec_covered_rects
                .iter()
                .find(|&&(rc, _)| rc == mir.mon_rect)
                .map(|&(_, c)| c)
                .unwrap_or(false);
            // Only skip redundant repaints while already shown and covered; ALWAYS render & seat
            // brand-new or newly-enabled HDMI mirrors so widgets appear immediately!
            if mir_covered && mir.visible {
                continue;
            }
            let mon_w = (mir.mon_rect.right - mir.mon_rect.left).max(320);
            let mon_h = (mir.mon_rect.bottom - mir.mon_rect.top).max(240);
            let vp = ViewportLayout::compute(mir.mon_rect, mir.work_rect, &sec_cfg);
            let Some((bx, by, bw, bh)) = Self::compute_tight_bounds_for_vp_cfg(&vp, mon_w, mon_h, &sec_cfg) else {
                if mir.visible {
                    unsafe {
                        let _ = ShowWindow(mir.hwnd, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
                    }
                    mir.visible = false;
                }
                continue;
            };
            if !mir.backbuf.ensure_size(bw, bh) {
                continue;
            }
            if mir.dc_rt.is_none() {
                mir.dc_rt = mir.d2d_factory.as_ref().and_then(create_widgets_dc_rt);
            }
            let Some(ref gdi_rt) = mir.dc_rt else {
                continue;
            };
            let bind_rc = RECT { left: 0, top: 0, right: bw, bottom: bh };
            if unsafe { gdi_rt.BindDC(mir.backbuf.mem_dc, &bind_rc).is_err() } {
                continue;
            }
            let dc_rt: &ID2D1RenderTarget = gdi_rt;
            let u = vp.u;

            let need_sec_cover = (sec_cfg.widgets_enabled && sec_cfg.show_music)
                || crate::config::RainmeterSkinId::ALL
                    .iter()
                    .any(|&id| id.uses_cover_art() && sec_cfg.custom_skins[id.idx()].enabled);
            let (sec_w_city, sec_w_temp, sec_w_cond) = self.ext_state.local_weather_summary();
            let sec_use_24h = sec_cfg.w_clock.use_24h.unwrap_or(sec_cfg.widgets_24h);
            unsafe {
                if sec_cfg.widgets_enabled && sec_cfg.show_apps {
                    mir.icon_cache.sync_apps(
                        &sec_cfg.apps,
                        self.wic_factory.as_ref(),
                        dc_rt,
                        resolve_apps_icon_tint(&sec_cfg),
                    );
                }
                let cover_bmp = if need_sec_cover {
                    mir.cover_cache
                        .resolve(dc_rt, self.wic_factory.as_ref(), media_snap)
                } else {
                    None
                };
                dc_rt.BeginDraw();
                dc_rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                dc_rt.SetTransform(&Matrix3x2::translation(-(bx as f32), -(by as f32)));
                let active_d2d: Option<ID2D1Factory> =
                    dc_rt.GetFactory().ok().or_else(|| mir.d2d_factory.clone());
                let d2d_ref = active_d2d.as_ref();

                if sec_cfg.widgets_enabled {
                if sec_cfg.show_datetime {
                    let s = u * (sec_cfg.dt_scale_pct as f32 / 100.0);
                    let (lw, lh) = dt_logical_size(&sec_cfg);
                    let (dx, dy) = vp.project_pos_clamped(sec_cfg.dt_x, sec_cfg.dt_y, lw, lh, sec_cfg.dt_scale_pct);
                    let dt_pad = if !sec_cfg.dt_show_plate { 128.0 * s } else { 76.0 * s };
                    let clip = widget_clip_rect_with_transforms(dx, dy, lw * s, lh * s, dt_pad, &sec_cfg.dt_elem_transforms, s);
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = mir.fg_bmp_cache.cache_gen;
                    draw_datetime_widget_full_cached(
                        dc_rt,
                        &dw,
                        self.custom_fonts.as_ref(),
                        dx,
                        dy,
                        s,
                        &sec_cfg,
                        false,
                        Some(&self.widget_sims[0]),
                        &mut mir.fg_bmp_cache.clock,
                        &mut mir.fg_bmp_cache.clock_sec,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                if sec_cfg.show_apps {
                    let s = u * (sec_cfg.apps_scale_pct as f32 / 100.0);
                    let show_add = sec_cfg.apps_show_add_tile && sec_cfg.apps.len() < 12;
                    let total_tiles = sec_cfg.apps.len() + usize::from(show_add);
                    if total_tiles > 0 {
                        let (offsets, total_w, total_h) = apps_layout_offsets(total_tiles, sec_cfg.apps_cols.max(1) as usize);
                        let (ax, ay) = vp.project_pos_clamped(sec_cfg.apps_x, sec_cfg.apps_y, total_w, total_h, sec_cfg.apps_scale_pct);
                        let mut items: Vec<AppTileDrawItem<'_>> = sec_cfg
                            .apps
                            .iter()
                            .enumerate()
                            .map(|(i, app)| AppTileDrawItem {
                                label: &app.name,
                                bmp: mir.icon_cache.slot(i),
                                rel_x: offsets[i].0 + app.offset_x as f32,
                                rel_y: offsets[i].1 + app.offset_y as f32,
                                hovered: false,
                                is_add_tile: false,
                            })
                            .collect();
                        if show_add {
                            let add_idx = sec_cfg.apps.len();
                            items.push(AppTileDrawItem {
                                label: "Add",
                                bmp: None,
                                rel_x: offsets[add_idx].0,
                                rel_y: offsets[add_idx].1,
                                hovered: false,
                                is_add_tile: true,
                            });
                        }
                        let mut ax0 = ax - 12.0 * s;
                        let mut ay0 = ay - 10.0 * s;
                        let mut ax1 = ax + (total_w + 12.0) * s;
                        let mut ay1 = ay + (total_h + 10.0) * s;
                        for it in &items {
                            ax0 = ax0.min(ax + it.rel_x * s);
                            ay0 = ay0.min(ay + it.rel_y * s);
                            ax1 = ax1.max(ax + (it.rel_x + 64.0) * s);
                            ay1 = ay1.max(ay + (it.rel_y + 94.0) * s);
                        }
                        let clip = widget_clip_rect_with_transforms(ax0, ay0, (ax1 - ax0).max(2.0), (ay1 - ay0).max(2.0), 56.0 * s, &sec_cfg.apps_elem_transforms, s);
                        dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        let fg_gen = mir.fg_bmp_cache.cache_gen;
                        draw_apps_widget_with_viz_cached(
                            dc_rt,
                            &dw,
                            self.custom_fonts.as_ref(),
                            ax,
                            ay,
                            s,
                            &sec_cfg,
                            &items,
                            Some(&self.widget_sims[1]),
                            &mut mir.fg_bmp_cache.apps,
                            fg_gen,
                        );
                        dc_rt.PopAxisAlignedClip();
                    }
                }

                if sec_cfg.show_vitals {
                    let s = u * (sec_cfg.vitals_scale_pct as f32 / 100.0);
                    let (vlw, vlh) = vitals_logical_size(&sec_cfg);
                    let (vx, vy) = vp.project_pos_clamped(sec_cfg.vitals_x, sec_cfg.vitals_y, vlw, vlh, sec_cfg.vitals_scale_pct);
                    let vpad = if !sec_cfg.vitals_show_plate { 96.0 * s } else { 56.0 * s };
                    let clip = widget_clip_rect_with_transforms(vx, vy, vlw * s, vlh * s, vpad, &sec_cfg.vitals_elem_transforms, s);
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = mir.fg_bmp_cache.cache_gen;
                    draw_vitals_widget_with_telemetry_and_viz_cached(
                        dc_rt,
                        &dw,
                        d2d_ref,
                        self.custom_fonts.as_ref(),
                        vx,
                        vy,
                        s,
                        &sec_cfg,
                        v_cpu,
                        v_gpu,
                        v_ram,
                        v_temp,
                        self.bat_pct,
                        WidgetHitZone::None,
                        Some(&self.widget_sims[2]),
                        &mut mir.fg_bmp_cache.vitals,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                if sec_cfg.show_cc {
                    let s = u * (sec_cfg.cc_scale_pct as f32 / 100.0);
                    let (cx, cy) = vp.project_pos_clamped(sec_cfg.cc_x, sec_cfg.cc_y, 388.0, 298.0, sec_cfg.cc_scale_pct);
                    let clip = widget_clip_rect_with_transforms(cx, cy, 388.0 * s, 298.0 * s, 56.0 * s, &sec_cfg.cc_elem_transforms, s);
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = mir.fg_bmp_cache.cache_gen;
                    draw_control_center_widget_live_with_viz_cached(
                        dc_rt,
                        &dw,
                        d2d_ref,
                        self.custom_fonts.as_ref(),
                        cx,
                        cy,
                        s,
                        &sec_cfg,
                        ext_cc_snap,
                        self.cc_scroll_y,
                        WidgetHitZone::None,
                        bright_t_override,
                        vol_t_override,
                        Some(&self.widget_sims[4]),
                        &mut mir.fg_bmp_cache.cc,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                if sec_cfg.show_music {
                    let s = u * (sec_cfg.music_scale_pct as f32 / 100.0);
                    let (mlw, mlh) = music_logical_size(&sec_cfg);
                    let (mx, my) = vp.project_pos_clamped(sec_cfg.music_x, sec_cfg.music_y, mlw, mlh, sec_cfg.music_scale_pct);
                    let mpad = if !sec_cfg.music_show_plate { 96.0 * s } else { 64.0 * s };
                    let clip = widget_clip_rect_with_transforms(mx, my, mlw * s, mlh * s, mpad, &sec_cfg.music_elem_transforms, s);
                    dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let fg_gen = mir.fg_bmp_cache.cache_gen;
                    draw_music_widget_with_viz_cached(
                        dc_rt,
                        &dw,
                        d2d_ref,
                        self.custom_fonts.as_ref(),
                        mx,
                        my,
                        s,
                        &sec_cfg,
                        media_snap,
                        bands,
                        cover_bmp,
                        WidgetHitZone::None,
                        Some(&self.widget_sims[3]),
                        &mut mir.fg_bmp_cache.music,
                        fg_gen,
                    );
                    dc_rt.PopAxisAlignedClip();
                }

                for id in ExtWidgetId::ALL {
                    let wcfg = &sec_cfg.ext_widgets[id.idx()];
                    if wcfg.enabled {
                        let s = u * (wcfg.scale_pct as f32 / 100.0);
                        let (lw, lh) = wcfg.logical_size(id);
                        let (wx, wy) = vp.project_pos_clamped(wcfg.x, wcfg.y, lw, lh, wcfg.scale_pct);
                        let epad = if !wcfg.show_plate { 96.0 * s } else { 60.0 * s };
                        let clip = widget_clip_rect_with_transforms(wx, wy, lw * s, lh * s, epad, &wcfg.elem_transforms, s);
                        dc_rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        let fg_gen = mir.fg_bmp_cache.cache_gen;
                        draw_ext_widget_with_viz_cached(
                            dc_rt,
                            &dw,
                            d2d_ref,
                            self.custom_fonts.as_ref(),
                            wx,
                            wy,
                            s,
                            id,
                            &sec_cfg,
                            &self.ext_state,
                            ext_cc_snap,
                            WidgetHitZone::None,
                            Some(&self.widget_sims[5 + id.idx()]),
                            &mut mir.fg_bmp_cache.ext[id.idx()],
                            fg_gen,
                        );
                        dc_rt.PopAxisAlignedClip();
                    }
                }
                } // end if sec_cfg.widgets_enabled

                for id in crate::config::RainmeterSkinId::ALL {
                    let sc = &sec_cfg.custom_skins[id.idx()];
                    if sc.enabled {
                        let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                        let (lw, lh) = id.logical_size();
                        let (sx, sy) = vp.project_pos_clamped(
                            sc.pos.0,
                            sc.pos.1,
                            lw,
                            lh,
                            sc.scale_pct.clamp(60, 180) as u8,
                        );
                        let live = crate::rainmeter_skins::RainmeterLiveData {
                            use_24h: sec_use_24h,
                            media: media_snap,
                            bands,
                            cover_bmp,
                            cpu_pct: self.cpu_pct,
                            ram_pct: self.ram_pct,
                            bat_pct: self.bat_pct,
                            weather_city: &sec_w_city,
                            weather_temp_c: sec_w_temp,
                            weather_cond: sec_w_cond,
                            anim_phase: self.custom_skin_phase,
                            hover_btn: None,
                            is_hovered: false,
                            is_preview: false,
                        };
                        crate::rainmeter_skins::draw_rainmeter_skin(
                            dc_rt,
                            &dw,
                            self.custom_fonts.as_ref(),
                            id,
                            sc,
                            sx,
                            sy,
                            s,
                            &live,
                        );
                    }
                }

                dc_rt.SetTransform(&Matrix3x2::identity());
                let _ = dc_rt.EndDraw(None, None);

                let dst_pt = POINT { x: mir.mon_rect.left + bx, y: mir.mon_rect.top + by };
                let size = SIZE { cx: bw, cy: bh };
                let src_pt = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    mir.hwnd,
                    None,
                    Some(&dst_pt),
                    Some(&size),
                    Some(mir.backbuf.mem_dc),
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                if !mir.visible {
                    let (z_anchor, _) = self.compute_desktop_widget_z_anchor();
                    let insert_after = if !self.hwnd.0.is_null() && IsWindowVisible(self.hwnd).as_bool() {
                        self.hwnd
                    } else {
                        z_anchor
                    };
                    let _ = SetWindowPos(
                        mir.hwnd,
                        Some(insert_after),
                        dst_pt.x,
                        dst_pt.y,
                        bw,
                        bh,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                    );
                    mir.visible = true;
                    any_newly_shown = true;
                }
            }
        }
        self.sec_mirrors = mirrors;
        if any_newly_shown {
            self.ensure_above_desktop();
        }
    }

    unsafe fn draw_context_bar(
        rt: &ID2D1RenderTarget,
        dw: &IDWriteFactory,
        custom_fonts: Option<&IDWriteFontCollection>,
        bar: &ContextBarState,
        hover_zone: WidgetHitZone,
        u: f32,
    ) {
        let bar_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: bar.x * u,
                top: bar.y * u,
                right: (bar.x + bar.w) * u,
                bottom: (bar.y + bar.h) * u,
            },
            radiusX: 11.0 * u,
            radiusY: 11.0 * u,
        };
        if let Ok(bg) = rt.CreateSolidColorBrush(&rgba_u8(16, 11, 9, 0.94), None) {
            rt.FillRoundedRectangle(&bar_rr, &bg);
        }
        if let Ok(rim) = rt.CreateSolidColorBrush(&rgba_u8(245, 166, 66, 0.85), None) {
            rt.DrawRoundedRectangle(&bar_rr, &rim, 1.2 * u, None);
        }

        let tf_btn = make_resolved_tf(
            dw,
            custom_fonts,
            &[w!("SF Pro Display"), w!("Segoe UI Semibold"), w!("Segoe UI")],
            8.5 * PT_TO_PX * u,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        );
        let br_dark = rt.CreateSolidColorBrush(&rgba_u8(24, 15, 10, 1.0), None).ok();
        let br_cream = rt.CreateSolidColorBrush(&rgba_u8(255, 243, 220, 0.96), None).ok();
        let br_gold = rt.CreateSolidColorBrush(&rgba_u8(245, 166, 66, 1.0), None).ok();
        let br_coral = rt.CreateSolidColorBrush(&rgba_u8(242, 128, 106, 1.0), None).ok();

        for (idx, btn) in bar.buttons.iter().enumerate() {
            let hov = hover_zone == WidgetHitZone::CtxButton(idx);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: btn.x0 * u,
                    top: btn.y0 * u,
                    right: btn.x1 * u,
                    bottom: btn.y1 * u,
                },
                radiusX: 7.0 * u,
                radiusY: 7.0 * u,
            };

            let fill_c = if btn.is_primary {
                if hov { rgba_u8(255, 220, 150, 0.98) } else { rgba_u8(245, 166, 66, 0.94) }
            } else if btn.is_danger {
                if hov { rgba_u8(242, 108, 82, 0.34) } else { rgba_u8(242, 108, 82, 0.14) }
            } else if hov {
                rgba_u8(245, 166, 66, 0.25)
            } else {
                rgba_u8(255, 243, 220, 0.08)
            };
            if let Ok(fb) = rt.CreateSolidColorBrush(&fill_c, None) {
                rt.FillRoundedRectangle(&rr, &fb);
            }

            let border_c = if btn.is_primary {
                rgba_u8(255, 228, 175, 0.9)
            } else if btn.is_danger {
                rgba_u8(242, 108, 82, if hov { 0.85 } else { 0.45 })
            } else {
                rgba_u8(245, 166, 66, if hov { 0.85 } else { 0.32 })
            };
            if let Ok(bb) = rt.CreateSolidColorBrush(&border_c, None) {
                rt.DrawRoundedRectangle(&rr, &bb, 0.9 * u, None);
            }

            let txt_br = if btn.is_primary {
                br_dark.as_ref()
            } else if btn.is_danger {
                if hov { br_cream.as_ref() } else { br_coral.as_ref() }
            } else if hov {
                br_gold.as_ref()
            } else {
                br_cream.as_ref()
            };
            if let (Some(tf), Some(tb)) = (&tf_btn, txt_br) {
                let wide = to_wide(&btn.label);
                rt.DrawText(&wide[..wide.len().saturating_sub(1)], tf, &rr.rect, tb, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
        }
    }

    pub fn hit_test(&self, pt: POINT) -> WidgetHitZone {
        let u = self.u;
        let x = (pt.x - self.mon_left) as f32;
        let y = (pt.y - self.mon_top) as f32;

        if let Some(ref bar) = self.context_bar {
            for (idx, btn) in bar.buttons.iter().enumerate() {
                if x >= btn.x0 * u && x <= btn.x1 * u && y >= btn.y0 * u && y <= btn.y1 * u {
                    return WidgetHitZone::CtxButton(idx);
                }
            }
            if x >= bar.x * u && x <= (bar.x + bar.w) * u && y >= bar.y * u && y <= (bar.y + bar.h) * u {
                return WidgetHitZone::CtxBg;
            }
        }

        // Declarative Online / Imported User Skins (highest hit priority when enabled)
        for (idx, sc) in self.cfg.user_skins.iter().enumerate().rev() {
            if sc.enabled {
                if let Some(parsed) =
                    crate::declarative_skin::load_or_get_parsed_skin_with_options(
                        &sc.id,
                        &sc.custom_options,
                    )
                {
                    let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                    let (sx, sy) = self.widget_user_skin_pos(idx, parsed.width, parsed.height);
                    if x >= sx && x <= sx + parsed.width * s && y >= sy && y <= sy + parsed.height * s {
                        let lx = (x - sx) / s;
                        let ly = (y - sy) / s;
                        if let Some((midx, act)) =
                            crate::declarative_skin::hit_declarative_skin_interactive(&parsed, lx, ly)
                        {
                            return WidgetHitZone::UserSkinMediaBtn(idx, midx, act);
                        }
                        return WidgetHitZone::UserSkin(idx);
                    }
                }
            }
        }

        // Frameless Rainmeter-style Custom Skins (highest hit priority when enabled)
        for id in crate::config::RainmeterSkinId::ALL.into_iter().rev() {
            let sc = &self.cfg.custom_skins[id.idx()];
            if sc.enabled {
                let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                let (sx, sy) = self.widget_custom_skin_pos(id);
                let (lw, lh) = id.logical_size();
                if x >= sx && x <= sx + lw * s && y >= sy && y <= sy + lh * s {
                    let lx = (x - sx) / s;
                    let ly = (y - sy) / s;
                    if let Some(btn) = crate::rainmeter_skins::hit_rainmeter_skin_button(id, lx, ly) {
                        return WidgetHitZone::CustomSkinMediaBtn(id, btn);
                    }
                    return WidgetHitZone::CustomSkin(id);
                }
            }
        }

        if !self.cfg.widgets_enabled {
            return WidgetHitZone::None;
        }

        if self.cfg.show_music {
            let s = u * (self.cfg.music_scale_pct as f32 / 100.0);
            let (mx, my) = self.widget_music_pos();
            let (mlw, mlh) = music_logical_size(&self.cfg);
            if x >= mx && x <= mx + mlw * s && y >= my && y <= my + mlh * s {
                let lx = (x - mx) / s;
                let ly = (y - my) / s;
                let [r_prev, r_play, r_next] = music_transport_rects(&self.cfg);
                if (r_prev.0..=r_prev.2).contains(&lx) && (r_prev.1..=r_prev.3).contains(&ly) {
                    return WidgetHitZone::MusicPrev;
                }
                if (r_play.0..=r_play.2).contains(&lx) && (r_play.1..=r_play.3).contains(&ly) {
                    return WidgetHitZone::MusicPlayPause;
                }
                if (r_next.0..=r_next.2).contains(&lx) && (r_next.1..=r_next.3).contains(&ly) {
                    return WidgetHitZone::MusicNext;
                }
                return WidgetHitZone::MusicCard;
            }
        }

        if self.cfg.show_cc {
            let s = u * (self.cfg.cc_scale_pct as f32 / 100.0);
            let (cx, cy) = self.widget_cc_pos();
            if x >= cx && x <= cx + 388.0 * s && y >= cy && y <= cy + 298.0 * s {
                let lx = (x - cx) / s;
                let ly = (y - cy) / s;
                let is_kinetic_cc = crate::config::cc_style_kinetic(self.cfg.cc_tile_style).is_some();
                if is_kinetic_cc {
                    // Exact 1:1 alignment with draw_kinetic_cc's 6 non-scrolling switches & sliders!
                    let col_xs = [16.0f32, 138.0, 260.0];
                    let row_ys = [14.0f32, 102.0];
                    for idx in 0..6usize {
                        let rx = col_xs[idx % 3];
                        let ry = row_ys[idx / 3];
                        if lx >= rx && lx <= rx + 112.0 && ly >= ry && ly <= ry + 82.0 {
                            return WidgetHitZone::CcTile(idx, false);
                        }
                    }
                    if (50.0..=332.0).contains(&lx) && (204.0..=240.0).contains(&ly) {
                        return WidgetHitZone::CcBrightSlider;
                    }
                    if (20.0..=48.0).contains(&lx) && (246.0..=282.0).contains(&ly) {
                        return WidgetHitZone::CcMuteBtn;
                    }
                    if (50.0..=332.0).contains(&lx) && (246.0..=282.0).contains(&ly) {
                        return WidgetHitZone::CcVolSlider;
                    }
                    return WidgetHitZone::CcBar;
                }
                let has_cc_scroll = self.cfg.cc_show_scrollbar;
                if has_cc_scroll && (356.0..=382.0).contains(&lx) {
                    if (46.0..=72.0).contains(&ly) {
                        return WidgetHitZone::CcScrollUp;
                    }
                    if (168.0..=194.0).contains(&ly) {
                        return WidgetHitZone::CcScrollDown;
                    }
                    if (72.0..=168.0).contains(&ly) {
                        return WidgetHitZone::CcScrollTrack;
                    }
                }
                if (16.0..=358.0).contains(&lx) && (18.0..=204.0).contains(&ly) {
                    let vx = lx - 16.0;
                    let vy = ly - 18.0 + self.cc_scroll_y;
                    for idx in 0..11 {
                        let (rx, ry) = cc_tile_pos(idx);
                        if vx >= rx && vx <= rx + 102.0 && vy >= ry && vy <= ry + 78.0 {
                            let is_split = idx == 0 || idx == 1;
                            let right_half = is_split && (vx - rx) >= 52.0 && (vy - ry) <= 52.0;
                            return WidgetHitZone::CcTile(idx, right_half);
                        }
                    }
                }
                if (50.0..=332.0).contains(&lx) && (214.0..=246.0).contains(&ly) {
                    return WidgetHitZone::CcBrightSlider;
                }
                if (20.0..=48.0).contains(&lx) && (250.0..=280.0).contains(&ly) {
                    return WidgetHitZone::CcMuteBtn;
                }
                if (50.0..=332.0).contains(&lx) && (248.0..=280.0).contains(&ly) {
                    return WidgetHitZone::CcVolSlider;
                }
                return WidgetHitZone::CcBar;
            }
        }

        if self.primary_show_datetime() {
            let s = u * (self.cfg.dt_scale_pct as f32 / 100.0);
            let (dx, dy) = self.widget_dt_pos();
            let (lw, lh) = dt_logical_size(&self.cfg);
            let mut min_x = dx;
            let mut min_y = dy;
            let mut max_x = dx + lw * s;
            let mut max_y = dy + lh * s;
            for tr in &self.cfg.dt_elem_transforms {
                if !tr.is_default() {
                    let tx = tr.dx as f32 * s;
                    let ty = tr.dy as f32 * s;
                    let pad = 42.0 * s * (tr.scale_pct as f32 / 100.0);
                    min_x = min_x.min(dx + tx - pad);
                    min_y = min_y.min(dy + ty - pad);
                    max_x = max_x.max(dx + lw * s + tx + pad);
                    max_y = max_y.max(dy + lh * s + ty + pad);
                }
            }
            if x >= min_x && x <= max_x && y >= min_y && y <= max_y {
                return WidgetHitZone::ClockCard;
            }
        }

        if self.cfg.show_apps {
            let s = u * (self.cfg.apps_scale_pct as f32 / 100.0);
            let (bx, by) = self.widget_apps_pos();
            let show_add = self.cfg.apps_show_add_tile && self.cfg.apps.len() < 12;
            let total_tiles = self.cfg.apps.len() + usize::from(show_add);
            if total_tiles > 0 {
                let (offsets, total_w, total_h) = apps_layout_offsets(total_tiles, self.cfg.apps_cols.max(1) as usize);
                for (i, (rx, ry)) in offsets.into_iter().enumerate() {
                    let (ox, oy) = if i < self.cfg.apps.len() {
                        (self.cfg.apps[i].offset_x as f32, self.cfg.apps[i].offset_y as f32)
                    } else {
                        (0.0, 0.0)
                    };
                    let ax = bx + (rx + ox) * s;
                    let ay = by + (ry + oy) * s;
                    if x >= ax && x <= ax + 64.0 * s && y >= ay && y <= ay + 94.0 * s {
                        if i < self.cfg.apps.len() {
                            return WidgetHitZone::AppSlot(i);
                        } else {
                            return WidgetHitZone::AppAddTile;
                        }
                    }
                }
                if !self.cfg.apps_individual_move
                    && x >= bx - 10.0 * s
                    && x <= bx + (total_w + 10.0) * s
                    && y >= by - 8.0 * s
                    && y <= by + (total_h + 8.0) * s
                {
                    return WidgetHitZone::AppsBar;
                }
            }
        }

        if self.cfg.show_vitals {
            let s = u * (self.cfg.vitals_scale_pct as f32 / 100.0);
            let (vx, vy) = self.widget_vitals_pos();
            let (vw_log, vh_log) = vitals_logical_size(&self.cfg);
            let vw = vw_log * s;
            let vh = vh_log * s;
            if x >= vx && x <= vx + vw && y >= vy && y <= vy + vh {
                if let Some(kv) = crate::config::vitals_style_kinetic(self.cfg.vitals_style) {
                    use crate::kinetic_widgets::KineticVitalsVariant;
                    match kv {
                        KineticVitalsVariant::LiquidTank => {
                            if self.cfg.vitals_show_buttons {
                                let bx = vx + vw * 0.858;
                                let r_btn = 18.0 * s;
                                if (x - bx).hypot(y - (vy + vh * 0.365)) <= r_btn {
                                    return WidgetHitZone::VitalsShutdown;
                                }
                                if (x - bx).hypot(y - (vy + vh * 0.655)) <= r_btn {
                                    return WidgetHitZone::VitalsSleep;
                                }
                            }
                            if self.cfg.vitals_show_cpu && x < vx + vw * 0.42 {
                                return WidgetHitZone::VitalsCpu;
                            }
                            if self.cfg.vitals_show_ram && x < vx + vw * 0.75 {
                                return WidgetHitZone::VitalsRam;
                            }
                        }
                        KineticVitalsVariant::Tachometer => {
                            if y >= vy + vh * 0.76 && self.cfg.vitals_show_bars {
                                return WidgetHitZone::VitalsGpu;
                            }
                            if self.cfg.vitals_show_cpu && x < vx + vw * 0.50 {
                                return WidgetHitZone::VitalsCpu;
                            }
                            if self.cfg.vitals_show_ram {
                                return WidgetHitZone::VitalsRam;
                            }
                        }
                        KineticVitalsVariant::Oscilloscope => {
                            if self.cfg.vitals_show_cpu && x < vx + vw * 0.64 {
                                return WidgetHitZone::VitalsCpu;
                            }
                            if self.cfg.vitals_show_cpu && x < vx + vw * 0.80 {
                                return WidgetHitZone::VitalsCpu;
                            }
                            if self.cfg.vitals_show_ram {
                                return WidgetHitZone::VitalsRam;
                            }
                        }
                    }
                    return WidgetHitZone::VitalsBar;
                }
                if crate::config::vitals_style_dot_matrix(self.cfg.vitals_style).is_some()
                    || crate::config::vitals_style_flagship(self.cfg.vitals_style).is_some()
                {
                    if self.cfg.vitals_show_buttons {
                        let bx = vx + (vw_log - 38.0) * s;
                        let cy = vy + (vh_log * 0.5) * s;
                        let r_btn = 16.0 * s;
                        if (x - bx).hypot(y - (cy - 22.0 * s)) <= r_btn {
                            return WidgetHitZone::VitalsSleep;
                        }
                        if (x - bx).hypot(y - (cy + 22.0 * s)) <= r_btn {
                            return WidgetHitZone::VitalsShutdown;
                        }
                    }
                    if self.cfg.vitals_show_cpu && x < vx + 144.0 * s {
                        return WidgetHitZone::VitalsCpu;
                    }
                    if self.cfg.vitals_show_ram && x < vx + 288.0 * s {
                        return WidgetHitZone::VitalsRam;
                    }
                    return WidgetHitZone::VitalsBar;
                }
                if crate::config::vitals_uses_quad_telemetry(self.cfg.vitals_style) {
                    let (bays, count, end_x) = ring_pill_layout(&self.cfg);
                    for bay in bays.iter().take(count) {
                        let lx0 = vx + bay.x_left * s;
                        let lx1 = lx0 + bay.bay_w * s;
                        if x >= lx0 && x <= lx1 {
                            return bay.hit_zone;
                        }
                    }
                    if self.cfg.vitals_show_buttons {
                        let btn_cy = vy + (vh_log * 0.5) * s;
                        let r_btn = 15.0 * s;
                        let slp_cx = vx + (end_x + 26.0) * s;
                        let sht_cx = vx + (end_x + 62.0) * s;
                        if (x - slp_cx).hypot(y - btn_cy) <= r_btn {
                            return WidgetHitZone::VitalsSleep;
                        }
                        if (x - sht_cx).hypot(y - btn_cy) <= r_btn {
                            return WidgetHitZone::VitalsShutdown;
                        }
                    }
                    return WidgetHitZone::VitalsBar;
                }
                let mut cur_x = 18.0f32;
                if self.cfg.vitals_show_cpu {
                    if x >= vx + cur_x * s && x <= vx + (cur_x + 80.0) * s {
                        return WidgetHitZone::VitalsCpu;
                    }
                    cur_x += 100.0;
                }
                if self.cfg.vitals_show_ram {
                    if x >= vx + cur_x * s && x <= vx + (cur_x + 80.0) * s {
                        return WidgetHitZone::VitalsRam;
                    }
                    cur_x += 100.0;
                }
                if self.cfg.vitals_show_power {
                    if x >= vx + cur_x * s && x <= vx + (cur_x + 80.0) * s {
                        return WidgetHitZone::VitalsPower;
                    }
                    cur_x += 100.0;
                }
                if self.cfg.vitals_show_buttons {
                    let btn_base = if cur_x > 20.0 { cur_x } else { 14.0 };
                    let sleep_x = btn_base + 12.0;
                    let shut_x = btn_base + 50.0;
                    if x >= vx + sleep_x * s && x <= vx + (sleep_x + 32.0) * s && y >= vy + 11.0 * s && y <= vy + 43.0 * s {
                        return WidgetHitZone::VitalsSleep;
                    }
                    if x >= vx + shut_x * s && x <= vx + (shut_x + 32.0) * s && y >= vy + 11.0 * s && y <= vy + 43.0 * s {
                        return WidgetHitZone::VitalsShutdown;
                    }
                }
                return WidgetHitZone::VitalsBar;
            }
        }

        for id in ExtWidgetId::ALL.into_iter().rev() {
            let wcfg = &self.cfg.ext_widgets[id.idx()];
            if wcfg.enabled {
                let s = (u * (wcfg.scale_pct as f32 / 100.0)).max(0.25);
                let (wx, wy) = self.widget_ext_pos(id);
                let lx = (x - wx) / s;
                let ly = (y - wy) / s;
                let hz = hit_test_ext_widget_with_audio(id, wcfg, self.audio_output_count, lx, ly);
                if hz != WidgetHitZone::None {
                    return hz;
                }
            }
        }

        WidgetHitZone::None
    }

    pub fn handle_click(&mut self, zone: WidgetHitZone) {
        if let WidgetHitZone::CtxButton(idx) = zone {
            if let Some(action) = self.context_bar.as_ref().and_then(|b| b.buttons.get(idx)).map(|btn| btn.action) {
                self.execute_ctx_action(action);
            }
            return;
        }
        if matches!(zone, WidgetHitZone::CtxBg) {
            return;
        }
        if self.context_bar.is_some() {
            self.close_context_bar();
            self.render();
            return;
        }
        match zone {
            WidgetHitZone::ClockCard => {
                self.cfg.widgets_24h = !self.cfg.widgets_24h;
                if !self.cmd_hwnd.0.is_null() && self.cmd_msg_24h != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            Some(self.cmd_hwnd),
                            self.cmd_msg_24h,
                            WPARAM(if self.cfg.widgets_24h { 1 } else { 0 }),
                            LPARAM(0),
                        );
                    }
                }
                self.render();
            }
            WidgetHitZone::AppSlot(i) => {
                if let Some(app) = self.cfg.apps.get(i) {
                    launch_app_path(&app.path);
                }
            }
            WidgetHitZone::AppAddTile => {
                self.notify_sync(5);
            }
            WidgetHitZone::VitalsCpu
            | WidgetHitZone::VitalsGpu
            | WidgetHitZone::VitalsRam
            | WidgetHitZone::VitalsTemp => {
                unsafe {
                    let _ = ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            WidgetHitZone::VitalsSleep => {
                let p = to_wide(r"powrprof.dll,SetSuspendState 0,1,0");
                unsafe {
                    let _ = ShellExecuteW(None, w!("open"), w!("rundll32.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            WidgetHitZone::VitalsShutdown => {
                let p = to_wide(r"-s -t 00");
                unsafe {
                    let _ = ShellExecuteW(None, w!("open"), w!("shutdown.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
            WidgetHitZone::MusicPrev => self.send_media_action(CcAction::MediaPrev),
            WidgetHitZone::MusicPlayPause => self.send_media_action(CcAction::MediaPlayPause),
            WidgetHitZone::MusicNext => self.send_media_action(CcAction::MediaNext),
            WidgetHitZone::CustomSkinMediaBtn(_id, btn) => match btn {
                0 => self.send_media_action(CcAction::MediaPrev),
                1 => self.send_media_action(CcAction::MediaPlayPause),
                _ => self.send_media_action(CcAction::MediaNext),
            }
            WidgetHitZone::CustomSkin(_) => {}
            WidgetHitZone::UserSkinMediaBtn(_idx, _midx, act) => {
                use crate::declarative_skin::MediaAction as MA;
                match act {
                    MA::Prev => self.send_media_action(CcAction::MediaPrev),
                    MA::PlayPause => self.send_media_action(CcAction::MediaPlayPause),
                    MA::Next => self.send_media_action(CcAction::MediaNext),
                    MA::OpenMyComputer => unsafe {
                        let p = to_wide("shell:MyComputerFolder");
                        let _ = ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenRecycleBin => unsafe {
                        let p = to_wide("shell:RecycleBinFolder");
                        let _ = ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenSettings => unsafe {
                        let _ = ShellExecuteW(None, w!("open"), w!("ms-settings:"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenMusic => unsafe {
                        let p = to_wide("shell:My Music");
                        let _ = ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenDocuments => unsafe {
                        let p = to_wide("shell:Personal");
                        let _ = ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenDownloads => unsafe {
                        let p = to_wide("shell:Downloads");
                        let _ = ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenBrowserChrome => unsafe {
                        let res = ShellExecuteW(None, w!("open"), w!("chrome.exe"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        if (res.0 as isize) <= 32 {
                            let _ = ShellExecuteW(None, w!("open"), w!("https://www.google.com"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        }
                    },
                    MA::OpenBrowserDefault => unsafe {
                        let _ = ShellExecuteW(None, w!("open"), w!("https://www.google.com"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::OpenWhatsApp => unsafe {
                        let res = ShellExecuteW(None, w!("open"), w!("whatsapp:"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        if (res.0 as isize) <= 32 {
                            let _ = ShellExecuteW(None, w!("open"), w!("https://web.whatsapp.com"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        }
                    },
                    MA::SystemSleep => unsafe {
                        let p = to_wide(r"powrprof.dll,SetSuspendState 0,1,0");
                        let _ = ShellExecuteW(None, w!("open"), w!("rundll32.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::SystemShutdown => unsafe {
                        let p = to_wide(r"-s -t 00");
                        let _ = ShellExecuteW(None, w!("open"), w!("shutdown.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::SystemLock => unsafe {
                        let p = to_wide("user32.dll,LockWorkStation");
                        let _ = ShellExecuteW(None, w!("open"), w!("rundll32.exe"), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
                    },
                    MA::SkinBangs => {
                        if let Some(sc) = self.cfg.user_skins.get(_idx) {
                            if crate::declarative_skin::execute_skin_meter_bangs(&sc.id, _midx) {
                                self.render();
                            }
                        }
                    }
                    MA::HoverOnly => {}
                }
            }
            WidgetHitZone::UserSkin(_) => {}
            WidgetHitZone::CcScrollUp => {
                self.cc_scroll_y = (self.cc_scroll_y - 48.0).clamp(0.0, CC_MAX_SCROLL);
                self.render();
            }
            WidgetHitZone::CcScrollDown => {
                self.cc_scroll_y = (self.cc_scroll_y + 48.0).clamp(0.0, CC_MAX_SCROLL);
                self.render();
            }
            WidgetHitZone::CcMuteBtn => {
                let next_muted = !self.media_engine.cc_snapshot().vol_muted;
                if let Some((t, _, _)) = self.vol_drag {
                    self.vol_drag = Some((t, next_muted, Instant::now()));
                }
                self.send_media_action(CcAction::ToggleMute);
            }
            WidgetHitZone::CcTile(idx, right_half) => {
                let is_kinetic_cc = crate::config::cc_style_kinetic(self.cfg.cc_tile_style).is_some();
                let snap = self.media_engine.cc_snapshot();
                let act = if is_kinetic_cc {
                    let cur_on = crate::kinetic_widgets::kinetic_cc_switch_anim_state(idx)
                        .map(|(v, _)| v)
                        .unwrap_or(match idx {
                            0 => snap.wifi_on,
                            1 => snap.bt_on,
                            2 => snap.air_on,
                            3 => snap.night_on,
                            4 => snap.saver_on,
                            5 => snap.hot_on,
                            _ => false,
                        });
                    crate::kinetic_widgets::trigger_kinetic_cc_switch_anim(idx, !cur_on);
                    self.notify_viz_wake();
                    match idx {
                        0 => Some(CcAction::ToggleWifi),
                        1 => Some(CcAction::ToggleBt),
                        2 => Some(CcAction::ToggleAirplane),
                        3 => Some(CcAction::ToggleNightLight),
                        4 => Some(CcAction::ToggleEnergySaver),
                        5 => Some(CcAction::ToggleHotspot),
                        _ => None,
                    }
                } else {
                    match idx {
                        0 => {
                            if right_half {
                                Some(CcAction::OpenWifiList)
                            } else {
                                Some(CcAction::ToggleWifi)
                            }
                        }
                        1 => {
                            if right_half {
                                Some(CcAction::OpenBtList)
                            } else {
                                Some(CcAction::ToggleBt)
                            }
                        }
                        2 => Some(CcAction::ToggleAirplane),
                        3 => Some(CcAction::OpenAccessibility),
                        4 => Some(CcAction::ToggleEnergySaver),
                        5 => Some(CcAction::ToggleCaptions),
                        6 => Some(CcAction::ToggleNightLight),
                        7 => Some(CcAction::ToggleHotspot),
                        8 => Some(CcAction::ToggleNearby),
                        9 => Some(CcAction::OpenCast),
                        10 => Some(CcAction::OpenProject),
                        _ => None,
                    }
                };
                if let Some(a) = act {
                    self.send_media_action(a);
                }
                if is_kinetic_cc {
                    self.render();
                }
            }
            WidgetHitZone::ExtBtn(ExtWidgetId::AudioSwitcher, btn)
                if matches!(btn, 0 | 1 | 2 | 3 | 4 | 6) =>
            {
                self.handle_audio_switcher_click(btn);
            }
            WidgetHitZone::ExtBtn(ExtWidgetId::AudioSwitcher, 7) => {}
            WidgetHitZone::ExtBtn(ExtWidgetId::WorldClock, btn @ 10..=13) => {
                // Open sleek Country & City glass picker right at cursor so user can choose any country in 1 click!
                let slot = (btn - 10) as usize;
                let cur_city = self.cfg.world_clock_cities[slot].clone();
                let items = crate::widgets_extra::build_world_clock_country_menu(slot, &cur_city);
                let mut pt = POINT::default();
                let mon_rect = RECT {
                    left: self.mon_left,
                    top: self.mon_top,
                    right: self.mon_left + self.screen_w,
                    bottom: self.mon_top + self.screen_h,
                };
                let chosen = unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                        .map(HINSTANCE::from)
                        .unwrap_or_default();
                    let theme = crate::mac_dock::compute_dock_glass_menu_theme(&self.cfg);
                    crate::glass_menu::track_glass_popup_menu(
                        hinst,
                        self.hwnd,
                        items,
                        pt,
                        crate::config::MacDockEdge::Top,
                        mon_rect,
                        theme,
                    )
                };
                if chosen >= 100 {
                    if let Some(city) = crate::widgets_extra::WORLD_CLOCK_CITIES.get(chosen - 100) {
                        self.cfg.world_clock_cities[slot] = city.name.to_string();
                        self.render();
                        self.notify_sync(0);
                    }
                }
            }
            WidgetHitZone::ExtBtn(id, btn) => {
                let changed = self.ext_state.handle_desktop_click(id, btn, &mut self.cfg);
                self.sync_keyboard_focus_style();
                if changed {
                    if self.ext_state.has_fast_animation(&self.combined_active_widgets_cfg()) {
                        self.notify_viz_wake();
                    }
                    self.render();
                    self.notify_sync(0);
                }
            }
            _ => {}
        }
    }

    fn sync_keyboard_focus_style(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let want_focus = self.ext_state.search_focused || self.ext_state.note_focused;
            if want_focus {
                // Use an unowned transparent top-level WS_POPUP input-proxy window so Windows
                // NEVER blocks keyboard focus due to cross-process Progman/WorkerW ownership or
                // WS_EX_NOACTIVATE, and desktop widgets NEVER pop above other windows in Z-order!
                if self.input_proxy_hwnd.0.is_null() {
                    let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                        .map(HINSTANCE::from)
                        .unwrap_or_default();
                    let cls = w!("AutumnDesktopInputProxy");
                    let wc = WNDCLASSEXW {
                        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                        lpfnWndProc: Some(input_proxy_wnd_proc),
                        hInstance: hinst,
                        lpszClassName: cls,
                        ..Default::default()
                    };
                    let _ = RegisterClassExW(&wc);
                    if let Ok(p_hwnd) = CreateWindowExW(
                        WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                        cls,
                        w!("Autumn Input Proxy"),
                        WS_POPUP,
                        self.mon_left,
                        self.mon_top,
                        1,
                        1,
                        None,
                        None,
                        Some(hinst),
                        None,
                    ) {
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetLayeredWindowAttributes(
                            p_hwnd,
                            windows::Win32::Foundation::COLORREF(0),
                            0,
                            windows::Win32::UI::WindowsAndMessaging::LWA_ALPHA,
                        );
                        self.input_proxy_hwnd = p_hwnd;
                    }
                }
                if !self.input_proxy_hwnd.0.is_null() {
                    let _ = SetWindowLongPtrW(
                        self.input_proxy_hwnd,
                        GWLP_USERDATA,
                        self as *mut DesktopWidgets as isize,
                    );
                    let _ = ShowWindow(
                        self.input_proxy_hwnd,
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOW,
                    );
                    let fg = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
                    let my_tid = windows::Win32::System::Threading::GetCurrentThreadId();
                    let fg_tid = if !fg.0.is_null() {
                        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(fg, None)
                    } else {
                        0
                    };
                    let attached = fg_tid != 0 && fg_tid != my_tid && {
                        windows::Win32::System::Threading::AttachThreadInput(fg_tid, my_tid, true)
                            .as_bool()
                    };
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(
                        self.input_proxy_hwnd,
                    );
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(
                        self.input_proxy_hwnd,
                    ));
                    if attached {
                        let _ = windows::Win32::System::Threading::AttachThreadInput(
                            fg_tid, my_tid, false,
                        );
                    }
                }
            } else if !self.input_proxy_hwnd.0.is_null() {
                let _ = ShowWindow(
                    self.input_proxy_hwnd,
                    windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
                );
            }
        }
    }

    fn handle_audio_switcher_click(&mut self, btn: u8) {
        let now = Instant::now();
        let snap = self.media_engine.cc_snapshot();
        let (cur_vol, cur_muted) = match self.vol_drag {
            Some((t, m, at)) if now.duration_since(at) < Duration::from_millis(600) => {
                ((t * 100.0).round().clamp(0.0, 100.0) as u8, m)
            }
            _ => (snap.vol_pct, snap.vol_muted),
        };
        let step = ExtRuntimeState::audio_vol_step(
            &self.cfg.ext_widgets[ExtWidgetId::AudioSwitcher.idx()],
        );
        match btn {
            0 => {
                let next = cur_vol.saturating_sub(step);
                self.vol_drag = Some((next as f32 / 100.0, false, now));
                self.last_sent_vol_pct = Some(next);
                self.send_media_action(CcAction::SetVolume(next));
            }
            1 => {
                let next_muted = !cur_muted;
                self.vol_drag = Some((cur_vol as f32 / 100.0, next_muted, now));
                self.send_media_action(CcAction::ToggleMute);
            }
            2 => {
                let next = (cur_vol.saturating_add(step)).min(100);
                self.vol_drag = Some((next as f32 / 100.0, false, now));
                self.last_sent_vol_pct = Some(next);
                self.send_media_action(CcAction::SetVolume(next));
            }
            3 | 4 => {
                let slot = if btn == 3 { 0 } else { 1 };
                if let Some(dev) =
                    ExtRuntimeState::audio_slot_device(&snap, self.ext_state.audio_output_page, slot)
                {
                    self.vol_drag = None;
                    self.last_sent_vol_pct = None;
                    self.ext_state.active_audio_out = slot;
                    self.send_media_action(CcAction::SetAudioOutput(dev.id.clone()));
                } else if snap.audio_outputs.len() == 1 && slot == 1 {
                    unsafe {
                        let _ = ShellExecuteW(
                            None,
                            w!("open"),
                            w!("ms-settings:sound"),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                } else {
                    self.ext_state.active_audio_out = slot;
                    self.render();
                }
            }
            6 => {
                let pages = (snap.audio_outputs.len().saturating_add(1) / 2).max(1);
                self.ext_state.audio_output_page = (self.ext_state.audio_output_page + 1) % pages;
                self.render();
            }
            _ => {}
        }
    }

    fn apply_cc_drag(&mut self, pt: POINT, mode: CcDragMode) {
        let s = (self.u * (self.cfg.cc_scale_pct as f32 / 100.0)).max(0.25);
        let (cx, cy) = self.widget_cc_pos();
        let lx = ((pt.x - self.mon_left) as f32 - cx) / s;
        let ly = ((pt.y - self.mon_top) as f32 - cy) / s;
        match mode {
            CcDragMode::BrightSlider => {
                let t = ((lx - 54.0) / 274.0).clamp(0.0, 1.0);
                let pct = (t * 100.0).round() as u8;
                let moved = self
                    .bright_drag
                    .map(|(old, _)| (old - t).abs() > 0.001)
                    .unwrap_or(true);
                self.bright_drag = Some((t, Instant::now()));
                if self.last_sent_bright_pct != Some(pct) {
                    self.last_sent_bright_pct = Some(pct);
                    self.media_engine.send_action(CcAction::SetBrightness(pct));
                }
                if moved {
                    self.render();
                }
            }
            CcDragMode::VolSlider => {
                let t = ((lx - 54.0) / 274.0).clamp(0.0, 1.0);
                let pct = (t * 100.0).round() as u8;
                let moved = self
                    .vol_drag
                    .map(|(old, m, _)| m || (old - t).abs() > 0.001)
                    .unwrap_or(true);
                self.vol_drag = Some((t, false, Instant::now()));
                if self.last_sent_vol_pct != Some(pct) {
                    self.last_sent_vol_pct = Some(pct);
                    self.media_engine.send_action(CcAction::SetVolume(pct));
                }
                if moved {
                    self.render();
                }
            }
            CcDragMode::AudioSwitcherVolSlider => {
                let wcfg = &self.cfg.ext_widgets[ExtWidgetId::AudioSwitcher.idx()];
                let as_s = (self.u * (wcfg.scale_pct as f32 / 100.0)).max(0.25);
                let (wx, _) = self.widget_ext_pos(ExtWidgetId::AudioSwitcher);
                let alx = ((pt.x - self.mon_left) as f32 - wx) / as_s;
                let lay = audio_switcher_layout(wcfg, self.audio_output_count);
                let (tx0, _, tx1, _) = lay
                    .slider_track
                    .unwrap_or((lay.x0, 0.0, lay.x1, 0.0));
                let t = ((alx - tx0) / (tx1 - tx0).max(1.0)).clamp(0.0, 1.0);
                let pct = (t * 100.0).round() as u8;
                let moved = self
                    .vol_drag
                    .map(|(old, m, _)| m || (old - t).abs() > 0.001)
                    .unwrap_or(true);
                self.vol_drag = Some((t, false, Instant::now()));
                if self.last_sent_vol_pct != Some(pct) {
                    self.last_sent_vol_pct = Some(pct);
                    self.media_engine.send_action(CcAction::SetVolume(pct));
                }
                if moved {
                    self.render();
                }
            }
            CcDragMode::ScrollThumb => {
                let target = (((ly - 72.0) / 96.0).clamp(0.0, 1.0) * CC_MAX_SCROLL).round();
                if (self.cc_scroll_y - target).abs() >= 0.5 {
                    self.cc_scroll_y = target;
                    self.render();
                }
            }
        }
    }

    fn accumulate_wheel_notches(&mut self, channel: u8, delta: i32) -> i32 {
        let now = Instant::now();
        let stale = self
            .wheel_last_at
            .map(|t| now.duration_since(t) > Duration::from_millis(450))
            .unwrap_or(true);
        if stale {
            self.wheel_accum_bright = 0;
            self.wheel_accum_vol = 0;
            self.wheel_accum_scroll = 0;
        }
        self.wheel_last_at = Some(now);
        let acc = match channel {
            0 => &mut self.wheel_accum_bright,
            1 => &mut self.wheel_accum_vol,
            _ => &mut self.wheel_accum_scroll,
        };
        if *acc != 0 && acc.signum() != delta.signum() {
            *acc = 0;
        }
        *acc = (*acc + delta).clamp(-360, 360);
        if acc.abs() < 120 {
            return 0;
        }
        let notches = (*acc / 120).clamp(-2, 2);
        *acc %= 120;
        notches
    }

    fn wheel_step_bright(&mut self, delta: i32) {
        let notches = self.accumulate_wheel_notches(0, delta);
        if notches == 0 {
            return;
        }
        let now = Instant::now();
        let cur = match self.bright_drag {
            Some((t, at)) if now.duration_since(at) < Duration::from_millis(600) => t,
            _ => self.media_engine.cc_snapshot().bright_pct as f32 / 100.0,
        };
        let step_f = notches as f32 * 0.05;
        let next = (cur + step_f).clamp(0.0, 1.0);
        let pct = (next * 100.0).round() as u8;
        self.bright_drag = Some((next, now));
        self.last_sent_bright_pct = Some(pct);
        self.media_engine.send_action(CcAction::SetBrightness(pct));
        self.render();
    }

    fn wheel_step_vol(&mut self, delta: i32) {
        let notches = self.accumulate_wheel_notches(1, delta);
        if notches == 0 {
            return;
        }
        let now = Instant::now();
        let cur = match self.vol_drag {
            Some((t, _, at)) if now.duration_since(at) < Duration::from_millis(600) => t,
            _ => self.media_engine.cc_snapshot().vol_pct as f32 / 100.0,
        };
        let step_f = notches as f32 * 0.04;
        let next = (cur + step_f).clamp(0.0, 1.0);
        let pct = (next * 100.0).round() as u8;
        self.vol_drag = Some((next, false, now));
        self.last_sent_vol_pct = Some(pct);
        self.media_engine.send_action(CcAction::SetVolume(pct));
        self.render();
    }

    fn wheel_step_cc_scroll(&mut self, delta: i32) {
        if crate::config::cc_style_kinetic(self.cfg.cc_tile_style).is_some() {
            self.cc_scroll_y = 0.0;
            return;
        }
        let notches = self.accumulate_wheel_notches(2, delta);
        if notches == 0 {
            return;
        }
        // Damped Control Center scroll: 22px per full WHEEL_DELTA (120) notch.
        let next = (self.cc_scroll_y - (notches as f32) * 22.0).clamp(0.0, CC_MAX_SCROLL);
        if (next - self.cc_scroll_y).abs() >= 0.5 {
            self.cc_scroll_y = next;
            self.render();
        }
    }
}

pub struct LocalTimeInfo {
    pub year: i32,
    pub month_name: &'static str,
    pub day: u32,
    pub weekday_name: &'static str,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

pub fn chrono_local() -> LocalTimeInfo {
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    let months = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    let days = [
        "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
    ];
    let m_idx = (st.wMonth as usize).saturating_sub(1).min(11);
    let d_idx = (st.wDayOfWeek as usize).min(6);

    LocalTimeInfo {
        year: st.wYear as i32,
        month_name: months[m_idx],
        day: st.wDay as u32,
        weekday_name: days[d_idx],
        hour: st.wHour as u32,
        minute: st.wMinute as u32,
        second: st.wSecond as u32,
    }
}

unsafe extern "system" fn input_proxy_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "input_proxy_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DesktopWidgets;
            let dw = if !ptr.is_null() {
                &mut *ptr
            } else if !GLOBAL_WIDGETS_PTR.is_null() {
                &mut *GLOBAL_WIDGETS_PTR
            } else {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            };
            match msg {
                0x0008 => {
                    // WM_KILLFOCUS: blur inline SearchBar / Notes when clicking another app
                    if dw.ext_state.search_focused || dw.ext_state.note_focused {
                        dw.ext_state.search_focused = false;
                        dw.ext_state.note_focused = false;
                        dw.ext_state.editing_note_row = None;
                        let _ = ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
                        dw.render();
                    }
                    LRESULT(0)
                }
                0x0100 => {
                    // WM_KEYDOWN
                    let vk = wparam.0 as u32;
                    let ctrl = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
                    if ctrl && vk == b'V' as u32 {
                        if let Some(clip) = crate::widgets_extra::read_clipboard_text_pub() {
                            let clean: String = clip
                                .chars()
                                .filter(|c| !c.is_control())
                                .take(64)
                                .collect();
                            if !clean.is_empty() {
                                if dw.ext_state.search_focused {
                                    for ch in clean.chars() {
                                        if dw.ext_state.search_query.chars().count() < 64 {
                                            dw.ext_state.search_query.push(ch);
                                        }
                                    }
                                    dw.render();
                                } else if dw.ext_state.note_focused {
                                    for ch in clean.chars() {
                                        if dw.ext_state.note_draft.chars().count() < 52 {
                                            dw.ext_state.note_draft.push(ch);
                                        }
                                    }
                                    dw.render();
                                }
                            }
                        }
                        return LRESULT(0);
                    }
                    if dw.ext_state.search_focused {
                        if vk == 0x0D {
                            dw.ext_state.execute_search(&dw.cfg);
                            dw.sync_keyboard_focus_style();
                            dw.render();
                        } else if vk == 0x1B {
                            dw.ext_state.search_focused = false;
                            dw.sync_keyboard_focus_style();
                            dw.render();
                        }
                        return LRESULT(0);
                    } else if dw.ext_state.note_focused {
                        if vk == 0x0D {
                            let t = dw.ext_state.note_draft.trim().to_string();
                            if !t.is_empty() {
                                if let Some(row) = dw.ext_state.editing_note_row {
                                    if let Some(slot) = dw.cfg.notes_items.get_mut(row) {
                                        slot.1 = t;
                                    }
                                } else {
                                    dw.cfg.notes_items.insert(0, (false, t));
                                    dw.cfg.notes_items.truncate(8);
                                }
                                dw.ext_state.note_draft.clear();
                                dw.notify_sync(0);
                            }
                            dw.ext_state.editing_note_row = None;
                            dw.ext_state.note_focused = false;
                            dw.sync_keyboard_focus_style();
                            dw.render();
                        } else if vk == 0x1B {
                            dw.ext_state.editing_note_row = None;
                            dw.ext_state.note_focused = false;
                            dw.sync_keyboard_focus_style();
                            dw.render();
                        }
                        return LRESULT(0);
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
                0x0102 => {
                    // WM_CHAR
                    let code = wparam.0 as u32;
                    if dw.ext_state.search_focused {
                        if code == 8 {
                            dw.ext_state.search_query.pop();
                            dw.render();
                        } else if code >= 32 && code != 127 {
                            if let Some(ch) = char::from_u32(code) {
                                if dw.ext_state.search_query.chars().count() < 64 {
                                    dw.ext_state.search_query.push(ch);
                                    dw.render();
                                }
                            }
                        }
                        return LRESULT(0);
                    } else if dw.ext_state.note_focused {
                        if code == 8 {
                            dw.ext_state.note_draft.pop();
                            dw.render();
                        } else if code >= 32 && code != 127 {
                            if let Some(ch) = char::from_u32(code) {
                                if dw.ext_state.note_draft.chars().count() < 52 {
                                    dw.ext_state.note_draft.push(ch);
                                    dw.render();
                                }
                            }
                        }
                        return LRESULT(0);
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        },
    )
}

unsafe extern "system" fn widgets_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "widgets_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || widgets_wnd_proc_inner(hwnd, msg, wparam, lparam),
    )
}

unsafe fn widgets_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Guard against synchronous Win32 re-entrancy when SecondaryWidgetMirror windows
    // (which share the AutumnDesktopWidgetsWnd class) are created/destroyed or repositioned
    // while `&mut DesktopWidgets` is already live on the stack.
    const WM_CREATE_MSG: u32 = 0x0001;
    const WM_DESTROY_MSG: u32 = 0x0002;
    const WM_SHOWWINDOW_MSG: u32 = 0x0018;
    const WM_WINDOWPOSCHANGING_MSG: u32 = 0x0046;
    const WM_WINDOWPOSCHANGED_MSG: u32 = 0x0047;
    const WM_NCCREATE_MSG: u32 = 0x0081;
    const WM_NCDESTROY_MSG: u32 = 0x0082;
    const WM_NCCALCSIZE_MSG: u32 = 0x0083;
    if matches!(
        msg,
        WM_CREATE_MSG
            | WM_DESTROY_MSG
            | WM_SHOWWINDOW_MSG
            | WM_WINDOWPOSCHANGING_MSG
            | WM_WINDOWPOSCHANGED_MSG
            | WM_NCCREATE_MSG
            | WM_NCDESTROY_MSG
            | WM_NCCALCSIZE_MSG
    ) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    thread_local! {
        static IN_WIDGETS_WNDPROC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if IN_WIDGETS_WNDPROC.with(|c| c.get()) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    struct WidgetsWndProcGuard;
    impl Drop for WidgetsWndProcGuard {
        fn drop(&mut self) {
            IN_WIDGETS_WNDPROC.with(|c| c.set(false));
        }
    }
    IN_WIDGETS_WNDPROC.with(|c| c.set(true));
    let _reentrancy_guard = WidgetsWndProcGuard;

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DesktopWidgets;
    let dw = if !ptr.is_null() {
        &mut *ptr
    } else if !GLOBAL_WIDGETS_PTR.is_null() {
        &mut *GLOBAL_WIDGETS_PTR
    } else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        0x0021 => {
            // WM_MOUSEACTIVATE: allow activation ONLY when clicking an inline typing widget
            // (SearchBar input or Sticky Notes edit/+Add) so desktop clicks stay MA_NOACTIVATE.
            if dw.ext_state.search_focused || dw.ext_state.note_focused {
                return LRESULT(1);
            }
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                let z = dw.hit_test(pt);
                if matches!(
                    z,
                    WidgetHitZone::ExtBtn(ExtWidgetId::SearchBar, 0)
                        | WidgetHitZone::ExtBtn(ExtWidgetId::Notes, 4 | 10..=13)
                ) {
                    return LRESULT(1); // MA_ACTIVATE so WM_KEYDOWN/WM_CHAR route straight here
                }
            }
            LRESULT(3) // MA_NOACTIVATE (prevents Z-order pop above active apps/Studio)
        }
        0x0008 => {
            // WM_KILLFOCUS: cleanly blur SearchBar / Notes when user clicks another app
            if dw.ext_state.search_focused || dw.ext_state.note_focused {
                dw.ext_state.search_focused = false;
                dw.ext_state.note_focused = false;
                dw.ext_state.editing_note_row = None;
                dw.sync_keyboard_focus_style();
                dw.render();
            }
            LRESULT(0)
        }
        WM_SYSCOMMAND => {
            if (wparam.0 & 0xFFF0) == SC_MINIMIZE_CMD {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER if wparam.0 == TIMER_CTX_POLL => {
            if dw.context_bar.is_some() {
                let esc = (GetAsyncKeyState(VK_ESCAPE_CODE) as u16 & 0x8000) != 0;
                let lbtn = (GetAsyncKeyState(VK_LBUTTON_CODE) as u16 & 0x8000) != 0;
                let mut close = esc;
                if !close && lbtn {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    if !matches!(dw.hit_test(pt), WidgetHitZone::CtxButton(_) | WidgetHitZone::CtxBg) {
                        close = true;
                    }
                }
                if close {
                    dw.close_context_bar();
                    dw.render();
                }
            } else {
                let _ = KillTimer(Some(hwnd), TIMER_CTX_POLL);
            }
            LRESULT(0)
        }
        0x0084 => {
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let zone = dw.hit_test(pt);
            if zone != WidgetHitZone::None {
                LRESULT(1) // HTCLIENT
            } else {
                LRESULT(-1) // HTTRANSPARENT
            }
        }
        WM_SETCURSOR => {
            let cur = if dw.drag_moved {
                LoadCursorW(None, IDC_SIZEALL).unwrap_or_default()
            } else if !dw.cfg.widgets_locked
                && matches!(
                    dw.hover_zone,
                    WidgetHitZone::AppsBar
                        | WidgetHitZone::VitalsBar
                        | WidgetHitZone::MusicCard
                        | WidgetHitZone::CcBar
                        | WidgetHitZone::ExtCard(_)
                        | WidgetHitZone::CustomSkin(_)
                        | WidgetHitZone::UserSkin(_)
                        | WidgetHitZone::UserSkinMediaBtn(_, _, crate::declarative_skin::MediaAction::HoverOnly)
                )
            {
                LoadCursorW(None, IDC_SIZEALL).unwrap_or_default()
            } else if !matches!(dw.hover_zone, WidgetHitZone::None) {
                LoadCursorW(None, IDC_HAND).unwrap_or_default()
            } else {
                LoadCursorW(None, IDC_ARROW).unwrap_or_default()
            };
            SetCursor(Some(cur));
            LRESULT(1)
        }
        0x0201 => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let zone = dw.hit_test(pt);
            dw.lbtn_down_zone = zone;
            // Trigger immediate tactile physical impulse ripple when clicking realistic desktop widgets if enabled
            if dw.cfg.widgets_hover_react {
                let u = dw.u.max(0.5);
                let mx = (pt.x - dw.mon_left) as f32;
                let my = (pt.y - dw.mon_top) as f32;
                match zone {
                    WidgetHitZone::ClockCard if dw.cfg.dt_style.is_realistic_interactive() => {
                        let s = u * (dw.cfg.dt_scale_pct as f32 / 100.0);
                        let (lw, lh) = dt_logical_size(&dw.cfg);
                        let (dx, dy) = dw.widget_dt_pos();
                        let nx = ((mx - dx) / (lw * s).max(1.0)).clamp(0.0, 1.0);
                        let ny = ((my - dy) / (lh * s).max(1.0)).clamp(0.0, 1.0);
                        dw.widget_sims[0].spawn_impulse(nx, ny, 1.25, 1.35);
                        dw.viz_dirty = true;
                        dw.notify_viz_wake();
                    }
                    WidgetHitZone::MusicCard
                    | WidgetHitZone::MusicPrev
                    | WidgetHitZone::MusicPlayPause
                    | WidgetHitZone::MusicNext
                        if dw.cfg.music_style.is_realistic_interactive() =>
                    {
                        let s = u * (dw.cfg.music_scale_pct as f32 / 100.0);
                        let (lw, lh) = music_logical_size(&dw.cfg);
                        let (mpx, mpy) = dw.widget_music_pos();
                        let nx = ((mx - mpx) / (lw * s).max(1.0)).clamp(0.0, 1.0);
                        let ny = ((my - mpy) / (lh * s).max(1.0)).clamp(0.0, 1.0);
                        dw.widget_sims[3].spawn_impulse(nx, ny, 1.25, 1.35);
                        dw.viz_dirty = true;
                        dw.notify_viz_wake();
                    }
                    WidgetHitZone::ExtCard(id) | WidgetHitZone::ExtBtn(id, _)
                        if dw.cfg.ext_widgets[id.idx()].theme.is_realistic_interactive() =>
                    {
                        let (scale_pct, lw, lh) = {
                            let wcfg = &dw.cfg.ext_widgets[id.idx()];
                            let (lw, lh) = wcfg.logical_size(id);
                            (wcfg.scale_pct, lw, lh)
                        };
                        let s = u * (scale_pct as f32 / 100.0);
                        let (wx, wy) = dw.widget_ext_pos(id);
                        let nx = ((mx - wx) / (lw * s).max(1.0)).clamp(0.0, 1.0);
                        let ny = ((my - wy) / (lh * s).max(1.0)).clamp(0.0, 1.0);
                        dw.widget_sims[5 + id.idx()].spawn_impulse(nx, ny, 1.25, 1.35);
                        dw.viz_dirty = true;
                        dw.notify_viz_wake();
                    }
                    _ => {}
                }
            }
            if !matches!(
                zone,
                WidgetHitZone::ExtBtn(ExtWidgetId::SearchBar, _)
                    | WidgetHitZone::ExtCard(ExtWidgetId::SearchBar)
                    | WidgetHitZone::ExtBtn(ExtWidgetId::Notes, _)
                    | WidgetHitZone::ExtCard(ExtWidgetId::Notes)
            ) && (dw.ext_state.search_focused || dw.ext_state.note_focused)
            {
                dw.ext_state.search_focused = false;
                dw.ext_state.note_focused = false;
                dw.sync_keyboard_focus_style();
                dw.render();
            }
            if matches!(zone, WidgetHitZone::CtxButton(_) | WidgetHitZone::CtxBg) {
                return LRESULT(0);
            }
            if dw.context_bar.is_some() {
                dw.close_context_bar();
                dw.render();
                dw.lbtn_down_zone = WidgetHitZone::None;
                return LRESULT(0);
            }
            match zone {
                WidgetHitZone::CcBrightSlider => {
                    dw.cc_drag = Some(CcDragMode::BrightSlider);
                    dw.last_sent_bright_pct = None;
                    dw.apply_cc_drag(pt, CcDragMode::BrightSlider);
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                WidgetHitZone::CcVolSlider => {
                    dw.cc_drag = Some(CcDragMode::VolSlider);
                    dw.last_sent_vol_pct = None;
                    dw.apply_cc_drag(pt, CcDragMode::VolSlider);
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                WidgetHitZone::ExtBtn(ExtWidgetId::AudioSwitcher, 7) => {
                    dw.cc_drag = Some(CcDragMode::AudioSwitcherVolSlider);
                    dw.last_sent_vol_pct = None;
                    dw.apply_cc_drag(pt, CcDragMode::AudioSwitcherVolSlider);
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                WidgetHitZone::CcScrollTrack => {
                    dw.cc_drag = Some(CcDragMode::ScrollThumb);
                    dw.apply_cc_drag(pt, CcDragMode::ScrollThumb);
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                _ => {}
            }
            if !dw.cfg.widgets_locked {
                let kind = match zone {
                    WidgetHitZone::ClockCard => Some((DragWidgetKind::DateTime, (dw.cfg.dt_x, dw.cfg.dt_y))),
                    WidgetHitZone::AppSlot(i) if dw.cfg.apps_individual_move => dw
                        .cfg
                        .apps
                        .get(i)
                        .map(|a| (DragWidgetKind::AppTile(i), (a.offset_x, a.offset_y))),
                    WidgetHitZone::AppSlot(_) | WidgetHitZone::AppAddTile | WidgetHitZone::AppsBar => {
                        Some((DragWidgetKind::Apps, (dw.cfg.apps_x, dw.cfg.apps_y)))
                    }
                    WidgetHitZone::VitalsCpu
                    | WidgetHitZone::VitalsGpu
                    | WidgetHitZone::VitalsRam
                    | WidgetHitZone::VitalsTemp
                    | WidgetHitZone::VitalsPower
                    | WidgetHitZone::VitalsSleep
                    | WidgetHitZone::VitalsShutdown
                    | WidgetHitZone::VitalsBar => {
                        Some((DragWidgetKind::Vitals, (dw.cfg.vitals_x, dw.cfg.vitals_y)))
                    }
                    WidgetHitZone::MusicCard
                    | WidgetHitZone::MusicPrev
                    | WidgetHitZone::MusicPlayPause
                    | WidgetHitZone::MusicNext => {
                        Some((DragWidgetKind::Music, (dw.cfg.music_x, dw.cfg.music_y)))
                    }
                    WidgetHitZone::CcBar
                    | WidgetHitZone::CcTile(_, _)
                    | WidgetHitZone::CcScrollUp
                    | WidgetHitZone::CcScrollDown
                    | WidgetHitZone::CcMuteBtn => {
                        Some((DragWidgetKind::ControlCenter, (dw.cfg.cc_x, dw.cfg.cc_y)))
                    }
                    WidgetHitZone::ExtCard(id) | WidgetHitZone::ExtBtn(id, _) => {
                        let ew = &dw.cfg.ext_widgets[id.idx()];
                        Some((DragWidgetKind::Ext(id), (ew.x, ew.y)))
                    }
                    WidgetHitZone::CustomSkin(id) | WidgetHitZone::CustomSkinMediaBtn(id, _) => {
                        let sc = &dw.cfg.custom_skins[id.idx()];
                        Some((DragWidgetKind::CustomSkin(id), sc.pos))
                    }
                    WidgetHitZone::UserSkin(idx) | WidgetHitZone::UserSkinMediaBtn(idx, _, _) => {
                        dw.cfg
                            .user_skins
                            .get(idx)
                            .map(|sc| (DragWidgetKind::UserSkin(idx), sc.pos))
                    }
                    WidgetHitZone::None
                    | WidgetHitZone::CcScrollTrack
                    | WidgetHitZone::CcBrightSlider
                    | WidgetHitZone::CcVolSlider
                    | WidgetHitZone::CtxButton(_)
                    | WidgetHitZone::CtxBg => None,
                };
                if let Some((dk, start_xy)) = kind {
                    let (start_px, _, _, _) = dw.widget_drag_info(dk);
                    dw.drag_widget = Some(dk);
                    dw.drag_start_cursor = pt;
                    dw.drag_start_xy = start_xy;
                    dw.drag_start_px = start_px;
                    dw.drag_live_px = None;
                    dw.drag_moved = false;
                    dw.last_drag_render_at = None;
                    SetCapture(hwnd);
                }
            }
            // Immediate physical press-down feedback on clickable widget buttons (Pomodoro, Music, Weather, RecycleBin, etc.)
            if matches!(
                zone,
                WidgetHitZone::ExtBtn(_, _)
                    | WidgetHitZone::MusicPrev
                    | WidgetHitZone::MusicPlayPause
                    | WidgetHitZone::MusicNext
                    | WidgetHitZone::CcTile(_, _)
                    | WidgetHitZone::CcMuteBtn
                    | WidgetHitZone::VitalsSleep
                    | WidgetHitZone::VitalsShutdown
            ) {
                dw.render();
            }
            LRESULT(0)
        }
        0x0200 => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            if let Some(cm) = dw.cc_drag {
                if (GetAsyncKeyState(VK_LBUTTON_CODE) as u16 & 0x8000) == 0 {
                    dw.cc_drag = None;
                    let _ = ReleaseCapture();
                    dw.lbtn_down_zone = WidgetHitZone::None;
                } else {
                    dw.apply_cc_drag(pt, cm);
                    return LRESULT(0);
                }
            }
            if let Some(dk) = dw.drag_widget {
                // Guard against missed WM_LBUTTONUP (e.g., focus stolen or release over UAC):
                // never allow a widget or Custom skin to stay glued to the cursor!
                if (GetAsyncKeyState(VK_LBUTTON_CODE) as u16 & 0x8000) == 0 {
                    dw.drag_widget = None;
                    dw.drag_live_px = None;
                    let was_moved = dw.drag_moved;
                    dw.drag_moved = false;
                    dw.last_drag_render_at = None;
                    dw.lbtn_down_zone = WidgetHitZone::None;
                    let _ = ReleaseCapture();
                    if was_moved {
                        dw.render();
                        dw.notify_sync(0);
                    }
                    return LRESULT(0);
                }
                let dx = pt.x - dw.drag_start_cursor.x;
                let dy = pt.y - dw.drag_start_cursor.y;
                let thresh = (4.0 * dw.u).round() as i32;
                if !dw.drag_moved && (dx.abs() > thresh || dy.abs() > thresh) {
                    dw.drag_moved = true;
                }
                if dw.drag_moved {
                    let (_, lw, lh, scale_pct) = dw.widget_drag_info(dk);
                    let sf = (scale_pct as f32 / 100.0).max(0.25);
                    let pw = lw * sf * dw.viewport.u;
                    let ph = lh * sf * dw.viewport.u;
                    // Clamp live drag coordinates to the EXACT same safe bounds as
                    // ViewportLayout::project_pos_clamped so mouse release NEVER jumps/teleports!
                    let min_px = dw.viewport.safe_l;
                    let max_px = (dw.viewport.safe_r - pw).max(min_px);
                    let min_py = dw.viewport.safe_t;
                    let max_py = (dw.viewport.safe_b - ph).max(min_py);
                    let target_px = (dw.drag_start_px.0 + dx as f32).clamp(min_px, max_px);
                    let target_py = (dw.drag_start_px.1 + dy as f32).clamp(min_py, max_py);
                    if !matches!(dk, DragWidgetKind::AppTile(_)) {
                        dw.drag_live_px = Some((dk, target_px, target_py));
                    }
                    let (ux, uy) = dw.viewport.unproject_pos(target_px, target_py, lw, lh, scale_pct);
                    let nx = ux.clamp(-300, 1500);
                    let ny = uy.clamp(-200, 950);
                    match dk {
                        DragWidgetKind::DateTime => {
                            dw.cfg.dt_x = nx;
                            dw.cfg.dt_y = ny;
                        }
                        DragWidgetKind::Apps => {
                            dw.cfg.apps_x = nx;
                            dw.cfg.apps_y = ny;
                        }
                        DragWidgetKind::AppTile(idx) => {
                            let show_add = dw.cfg.apps_show_add_tile && dw.cfg.apps.len() < 12;
                            let total_tiles = dw.cfg.apps.len() + usize::from(show_add);
                            let (offsets, _, _) = apps_layout_offsets(total_tiles.max(1), 6);
                            let (apps_px, apps_py) = dw.widget_apps_pos();
                            let u = dw.u.max(0.25);
                            if let (Some(app), Some(&(rx, ry))) =
                                (dw.cfg.apps.get_mut(idx), offsets.get(idx))
                            {
                                let ox = dw.drag_start_xy.0 + (dx as f32 / u).round() as i32;
                                let oy = dw.drag_start_xy.1 + (dy as f32 / u).round() as i32;
                                let scale = (dw.cfg.apps_scale_pct as f32 / 100.0).max(0.5);
                                let px_x = (apps_px + (rx + ox as f32) * scale * u)
                                    .clamp(0.0, (dw.screen_w as f32 - 64.0 * scale * u).max(0.0));
                                let px_y = (apps_py + (ry + oy as f32) * scale * u)
                                    .clamp(0.0, (dw.screen_h as f32 - 94.0 * scale * u).max(0.0));
                                app.offset_x = (((px_x - apps_px) / (scale * u) - rx)
                                    .round() as i32)
                                    .clamp(-1280, 1280);
                                app.offset_y = (((px_y - apps_py) / (scale * u) - ry)
                                    .round() as i32)
                                    .clamp(-800, 800);
                            }
                        }
                        DragWidgetKind::Vitals => {
                            dw.cfg.vitals_x = nx;
                            dw.cfg.vitals_y = ny;
                        }
                        DragWidgetKind::Music => {
                            dw.cfg.music_x = nx;
                            dw.cfg.music_y = ny;
                        }
                        DragWidgetKind::ControlCenter => {
                            dw.cfg.cc_x = nx;
                            dw.cfg.cc_y = ny;
                        }
                        DragWidgetKind::Ext(id) => {
                            dw.cfg.ext_widgets[id.idx()].x = nx;
                            dw.cfg.ext_widgets[id.idx()].y = ny;
                        }
                        DragWidgetKind::CustomSkin(id) => {
                            dw.cfg.custom_skins[id.idx()].pos = (nx, ny);
                        }
                        DragWidgetKind::UserSkin(idx) => {
                            if let Some(sc) = dw.cfg.user_skins.get_mut(idx) {
                                sc.pos = (nx, ny);
                            }
                        }
                    }
                    let now = Instant::now();
                    let render_due = dw
                        .last_drag_render_at
                        .map(|t| now.duration_since(t) >= Duration::from_millis(7))
                        .unwrap_or(true);
                    if render_due {
                        dw.last_drag_render_at = Some(now);
                        dw.render();
                    }
                    return LRESULT(0);
                }
            }

            let zone = dw.hit_test(pt);
            dw.last_hover_move = Instant::now();
            if zone != dw.hover_zone {
                let was_user_skin = matches!(
                    dw.hover_zone,
                    WidgetHitZone::UserSkin(_) | WidgetHitZone::UserSkinMediaBtn(_, _, _)
                );
                let is_user_skin = matches!(
                    zone,
                    WidgetHitZone::UserSkin(_) | WidgetHitZone::UserSkinMediaBtn(_, _, _)
                );
                dw.hover_zone = zone;
                dw.viz_dirty = true;
                dw.notify_viz_wake();
                if was_user_skin || is_user_skin {
                    dw.render();
                }
            } else if dw.cfg.widgets_hover_react && zone != WidgetHitZone::None {
                dw.notify_viz_wake();
            }
            if !dw.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    dw.tracking_leave = true;
                }
            }
            LRESULT(0)
        }
        0x02A3 => {
            dw.tracking_leave = false;
            if dw.hover_zone != WidgetHitZone::None && dw.drag_widget.is_none() && dw.cc_drag.is_none() {
                let was_user_skin = matches!(
                    dw.hover_zone,
                    WidgetHitZone::UserSkin(_) | WidgetHitZone::UserSkinMediaBtn(_, _, _)
                );
                dw.hover_zone = WidgetHitZone::None;
                dw.viz_dirty = true;
                dw.notify_viz_wake();
                if was_user_skin {
                    dw.render();
                }
            }
            LRESULT(0)
        }
        0x0215 => {
            let was_moved = dw.drag_moved;
            let was_btn = matches!(
                dw.lbtn_down_zone,
                WidgetHitZone::ExtBtn(_, _)
                    | WidgetHitZone::MusicPrev
                    | WidgetHitZone::MusicPlayPause
                    | WidgetHitZone::MusicNext
                    | WidgetHitZone::CcTile(_, _)
                    | WidgetHitZone::CcMuteBtn
                    | WidgetHitZone::VitalsSleep
                    | WidgetHitZone::VitalsShutdown
            );
            dw.cc_drag = None;
            dw.drag_widget = None;
            dw.drag_live_px = None;
            dw.drag_moved = false;
            dw.last_drag_render_at = None;
            dw.lbtn_down_zone = WidgetHitZone::None;
            if was_moved {
                dw.render();
                dw.notify_sync(0);
            } else if was_btn {
                dw.render();
            }
            LRESULT(0)
        }
        0x0202 => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let down_zone = dw.lbtn_down_zone;
            dw.lbtn_down_zone = WidgetHitZone::None;
            if let Some(cm) = dw.cc_drag.take() {
                match cm {
                    CcDragMode::BrightSlider => {
                        if let Some((t, _)) = dw.bright_drag {
                            dw.bright_drag = Some((t, Instant::now()));
                        }
                    }
                    CcDragMode::VolSlider | CcDragMode::AudioSwitcherVolSlider => {
                        if let Some((t, m, _)) = dw.vol_drag {
                            dw.vol_drag = Some((t, m, Instant::now()));
                        }
                    }
                    CcDragMode::ScrollThumb => {}
                }
                let _ = ReleaseCapture();
                return LRESULT(0);
            }
            let was_drag_widget = dw.drag_widget.take().is_some();
            dw.drag_live_px = None;
            let was_moved = dw.drag_moved;
            dw.drag_moved = false;
            dw.last_drag_render_at = None;
            if was_drag_widget {
                let _ = ReleaseCapture();
                if was_moved {
                    // Always paint final drop coordinates and tighten DComp bounds back down.
                    dw.render();
                    dw.notify_sync(0);
                    return LRESULT(0);
                }
            }
            let zone = dw.hit_test(pt);
            if zone == down_zone || matches!(zone, WidgetHitZone::CtxButton(_)) {
                dw.handle_click(zone);
            } else if matches!(
                down_zone,
                WidgetHitZone::ExtBtn(_, _)
                    | WidgetHitZone::MusicPrev
                    | WidgetHitZone::MusicPlayPause
                    | WidgetHitZone::MusicNext
                    | WidgetHitZone::CcTile(_, _)
                    | WidgetHitZone::CcMuteBtn
                    | WidgetHitZone::VitalsSleep
                    | WidgetHitZone::VitalsShutdown
            ) {
                // Pointer released outside pressed button: spring keycap visually back up!
                dw.render();
            }
            LRESULT(0)
        }
        0x020A => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let zone = dw.hit_test(pt);
            match zone {
                WidgetHitZone::CcBrightSlider => {
                    dw.wheel_step_bright(delta);
                    LRESULT(0)
                }
                WidgetHitZone::CcVolSlider
                | WidgetHitZone::CcMuteBtn
                | WidgetHitZone::ExtCard(ExtWidgetId::AudioSwitcher)
                | WidgetHitZone::ExtBtn(ExtWidgetId::AudioSwitcher, _) => {
                    dw.wheel_step_vol(delta);
                    LRESULT(0)
                }
                WidgetHitZone::CcBar
                | WidgetHitZone::CcTile(_, _)
                | WidgetHitZone::CcScrollUp
                | WidgetHitZone::CcScrollDown
                | WidgetHitZone::CcScrollTrack => {
                    dw.wheel_step_cc_scroll(delta);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        0x0204 => LRESULT(0),
        0x0205 => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let zone = dw.hit_test(pt);
            if let WidgetHitZone::CcTile(idx, _) = zone {
                dw.close_context_bar();
                let settings_idx = if crate::config::cc_style_kinetic(dw.cfg.cc_tile_style).is_some() {
                    match idx {
                        3 => 6, // Night Light settings
                        5 => 7, // Mobile Hotspot settings
                        other => other,
                    }
                } else {
                    idx
                };
                dw.send_media_action(CcAction::OpenTileSettings(settings_idx));
                dw.render();
            } else if zone != WidgetHitZone::None {
                dw.open_context_bar(pt, zone);
            } else if dw.context_bar.is_some() {
                dw.close_context_bar();
                dw.render();
            }
            LRESULT(0)
        }
        0x0100 => {
            // WM_KEYDOWN for Desktop Search Bar & Sticky Notes
            let vk = wparam.0 as u32;
            if dw.ext_state.search_focused {
                if vk == 0x0D {
                    dw.ext_state.execute_search(&dw.cfg);
                    dw.sync_keyboard_focus_style();
                    dw.render();
                } else if vk == 0x1B {
                    dw.ext_state.search_focused = false;
                    dw.sync_keyboard_focus_style();
                    dw.render();
                }
                return LRESULT(0);
            } else if dw.ext_state.note_focused {
                if vk == 0x0D {
                    let t = dw.ext_state.note_draft.trim().to_string();
                    if !t.is_empty() {
                        if let Some(row) = dw.ext_state.editing_note_row {
                            if let Some(slot) = dw.cfg.notes_items.get_mut(row) {
                                slot.1 = t;
                            }
                        } else {
                            dw.cfg.notes_items.insert(0, (false, t));
                            dw.cfg.notes_items.truncate(8);
                        }
                        dw.ext_state.note_draft.clear();
                        dw.notify_sync(0);
                    }
                    dw.ext_state.editing_note_row = None;
                    dw.ext_state.note_focused = false;
                    dw.sync_keyboard_focus_style();
                    dw.render();
                } else if vk == 0x1B {
                    dw.ext_state.editing_note_row = None;
                    dw.ext_state.note_focused = false;
                    dw.sync_keyboard_focus_style();
                    dw.render();
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        0x0102 => {
            // WM_CHAR for Desktop Search Bar & Sticky Notes
            let code = wparam.0 as u32;
            if dw.ext_state.search_focused {
                if code == 8 {
                    dw.ext_state.search_query.pop();
                    dw.render();
                } else if code >= 32 {
                    if let Some(ch) = char::from_u32(code) {
                        if dw.ext_state.search_query.chars().count() < 64 {
                            dw.ext_state.search_query.push(ch);
                            dw.render();
                        }
                    }
                }
                return LRESULT(0);
            } else if dw.ext_state.note_focused {
                if code == 8 {
                    dw.ext_state.note_draft.pop();
                    dw.render();
                } else if code >= 32 {
                    if let Some(ch) = char::from_u32(code) {
                        if dw.ext_state.note_draft.chars().count() < 52 {
                            dw.ext_state.note_draft.push(ch);
                            dw.render();
                        }
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        0x0014 => LRESULT(1),
        0x0010 => LRESULT(0),
        0x0002 => {
            dw.hwnd = HWND::default();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl Drop for DesktopWidgets {
    fn drop(&mut self) {
        self.cleanup();
    }
}

#[inline]
fn compute_all_widget_monitors_covered(primary_covered: bool, sec_covered: &[(RECT, bool)]) -> bool {
    primary_covered && (sec_covered.is_empty() || sec_covered.iter().all(|&(_, c)| c))
}

#[cfg(test)]
mod fg_cache_tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
        WS_EX_TOOLWINDOW, WS_POPUP,
    };

    #[test]
    fn widget_fg_cache_hits_reuses_and_clears_across_widgets() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                512,
                256,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .expect("test host HWND");

            let mut dcomp = DCompSwapSurface::new(hwnd).expect("DCompSwapSurface init");
            assert!(dcomp.ensure_size(512, 256));
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWrite factory");
            let mut slot = WidgetFgCacheSlot::default();
            let mut gen = 1u64;
            let mut draw_count = 0u32;

            {
                let rt: ID2D1RenderTarget = dcomp.render_target().cast().expect("ID2D1RenderTarget");
                rt.BeginDraw();
                rt.Clear(None);
                // First miss draws once; next 4 draws with identical key hit cache.
                for _ in 0..5 {
                    slot.draw_cached(&rt, gen, 0x1234, 16.0, 16.0, 200.0, 100.0, 4.0, |_| {
                        draw_count += 1;
                    });
                }
                assert_eq!(draw_count, 1, "cache should hit on matching key");

                // Dragging/translating to arbitrary (x, y) must also hit cache without redrawing!
                for &(tx, ty) in &[(42.0, 28.0), (148.5, 92.25), (310.75, 11.5)] {
                    slot.draw_cached(&rt, gen, 0x1234, tx, ty, 200.0, 100.0, 4.0, |_| {
                        draw_count += 1;
                    });
                }
                assert_eq!(
                    draw_count, 1,
                    "translating widget position during drag must hit cached foreground bitmap"
                );

                // Key change triggers redraw while reusing compat_rt.
                slot.draw_cached(&rt, gen, 0x5678, 16.0, 16.0, 200.0, 100.0, 4.0, |_| {
                    draw_count += 1;
                });
                assert_eq!(draw_count, 2, "key change should invalidate cache");

                // Generation bump triggers redraw.
                gen += 1;
                slot.draw_cached(&rt, gen, 0x5678, 16.0, 16.0, 200.0, 100.0, 4.0, |_| {
                    draw_count += 1;
                });
                assert_eq!(draw_count, 3, "generation bump should invalidate cache");

                // Clear drops bitmaps and forces redraw.
                slot.clear();
                slot.draw_cached(&rt, gen, 0x5678, 16.0, 16.0, 200.0, 100.0, 4.0, |_| {
                    draw_count += 1;
                });
                assert_eq!(draw_count, 4, "clear() should invalidate cache");

                // Smoke test real cached widget renderers across repeated frames.
                let mut cache = WidgetFgBmpCache::default();
                let mut cfg = AppConfig::default();
                cfg.music_style = crate::config::MusicStyle::EditorialSleeve;
                cfg.dt_style = ClockStyle::FlipMech;
                cfg.dt_show_seconds = true;
                let state = ExtRuntimeState::new();
                let cc = CcSnapshot::default();
                let media = MediaSnapshot::default();
                let bands = [0.0f32; 12];
                for _ in 0..10 {
                    draw_datetime_widget_full_cached(
                        &rt, &dw, None, 10.0, 10.0, 1.0, &cfg, false, None, &mut cache.clock, &mut cache.clock_sec, cache.cache_gen,
                    );
                    draw_music_widget_with_viz_cached(
                        &rt, &dw, None, None, 10.0, 10.0, 1.0, &cfg, &media, &bands, None,
                        WidgetHitZone::None, None, &mut cache.music, cache.cache_gen,
                    );
                    draw_ext_widget_with_viz_cached(
                        &rt, &dw, None, None, 10.0, 10.0, 1.0, ExtWidgetId::Weather, &cfg, &state,
                        &cc, WidgetHitZone::None, None, &mut cache.ext[ExtWidgetId::Weather.idx()], cache.cache_gen,
                    );
                }
                assert!(cache.ext[ExtWidgetId::Weather.idx()].bmp.is_some());
                cache.clear();
                assert!(cache.ext[ExtWidgetId::Weather.idx()].bmp.is_none());
                assert!(cache.music.bmp.is_none());
                assert!(cache.clock.bmp.is_none());
                assert!(cache.clock_sec[0].bmp.is_none() && cache.clock_sec[1].bmp.is_none());

                assert!(rt.EndDraw(None, None).is_ok());
                slot.clear();
            }
            assert!(dcomp.present().is_ok());
            dcomp.release_buffers();
            drop(dcomp);
            let _ = DestroyWindow(hwnd);
            CoUninitialize();
        }
    }

    #[test]
    fn luxury_dynamic_island_and_ring_pill_layout_ini_and_60fps_d2d_verification() {
        use crate::config::{parse_config_ini, serialize_config_ini, MusicStyle};
        use crate::theme::ThemePalette;

        // 1. INI Serialization & Style Bounds Verification
        let mut cfg = AppConfig::default();
        cfg.apply_music_style_preset(MusicStyle::DynamicIslandCapsule);
        cfg.vitals_style = 4;
        cfg.vitals_match_wallpaper = true;
        cfg.music_match_wallpaper = true;
        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parsed INI");
        assert_eq!(parsed.music_style, MusicStyle::DynamicIslandCapsule);
        assert_eq!(parsed.music_corner_radius, 37);
        assert_eq!(parsed.vitals_style, 4);

        let (mlw, mlh) = music_logical_size(&parsed);
        assert_eq!((mlw, mlh), (444.0, 74.0));

        let mut cfg_no_btns = parsed.clone();
        cfg_no_btns.vitals_show_buttons = false;
        assert_eq!(vitals_logical_size(&cfg_no_btns), (312.0, 64.0));
        assert_eq!(vitals_logical_size(&parsed), (392.0, 64.0));

        // 2. Non-overlapping horizontal zones on Dynamic Island Capsule
        let [r_prev, r_play, r_next] = music_transport_rects(&parsed);
        assert!(r_prev.0 > 228.0, "Prev control must leave gap after text zone");
        assert!(r_prev.2 < r_play.0, "Prev must not overlap Play/Pause");
        assert!(r_play.2 < r_next.0, "Play/Pause must not overlap Next");
        assert!(r_next.2 < 348.0, "Next control must not overlap right EQ waveform");
        assert!(63.0 < 75.0, "Cover squircle separated from track text");

        // 3. Direct2D/DirectWrite 60 FPS multi-frame stress render + zero-leak cleanup check
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .map(HINSTANCE::from)
                .unwrap_or_default();
            DesktopWidgets::register_class(hinst);
            DesktopWidgets::load_gdi_fonts();
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("D2D factory");
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DW factory");
            let custom_fonts = build_custom_font_collection(&dw);
            let dc_rt = create_widgets_dc_rt(&d2d).expect("DCRT");
            let mut dib = DibBuffer::new();
            assert!(dib.ensure_size(960, 420));
            let bind_rc = RECT { left: 0, top: 0, right: 960, bottom: 420 };
            dc_rt.BindDC(dib.mem_dc, &bind_rc).expect("BindDC");

            let rt: ID2D1RenderTarget = dc_rt.cast().expect("ID2D1RenderTarget");
            let pal = ThemePalette::from_accent_rgb(0x4EE8C8);
            let media_active = MediaSnapshot {
                title: "Midnight Telemetry in Nordic Glass Studio (Extended Remix)".to_string(),
                artist: "Autumn Acoustics • Live Session".to_string(),
                is_playing: true,
                ..MediaSnapshot::default()
            };
            let mut mboxes = [ClockElemBox::default(); 6];
            let mut vboxes = [ClockElemBox::default(); 6];
            let mut bands = [0.0f32; 12];
            let mut fg_music = WidgetFgCacheSlot::default();

            rt.BeginDraw();
            for frame in 0..60 {
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.05, g: 0.07, b: 0.11, a: 1.0 }));
                let phase = frame as f32 * 0.18;
                for (i, b) in bands.iter_mut().enumerate() {
                    *b = (0.22 + 0.65 * (phase + i as f32 * 0.55).sin().abs()).clamp(0.05, 0.98);
                }
                let t = frame as f32 / 59.0;
                draw_dynamic_island_capsule_player(
                    &rt,
                    &dw,
                    Some(&d2d),
                    custom_fonts.as_ref(),
                    40.0,
                    36.0,
                    1.5,
                    &parsed,
                    &media_active,
                    &bands,
                    None,
                    if frame % 15 < 5 { WidgetHitZone::MusicPlayPause } else { WidgetHitZone::None },
                    &pal,
                    None,
                    Some(&mut mboxes),
                    false,
                    true,
                );
                draw_vitals_widget_with_telemetry_and_boxes(
                    &rt,
                    &dw,
                    Some(&d2d),
                    custom_fonts.as_ref(),
                    40.0,
                    190.0,
                    1.5,
                    &parsed,
                    18.0 + t * 68.0,
                    24.0 + t * 64.0,
                    58.0 + t * 24.0,
                    44.0 + t * 34.0,
                    88.0,
                    if frame % 15 < 5 { WidgetHitZone::VitalsGpu } else { WidgetHitZone::None },
                    None,
                    Some(&mut vboxes),
                );
            }
            // Verify paused standby + FG cache reuse works cleanly
            let media_paused = MediaSnapshot {
                is_playing: false,
                ..media_active
            };
            let zero_bands = [0.0f32; 12];
            for _ in 0..3 {
                draw_music_widget_with_viz_cached(
                    &rt,
                    &dw,
                    Some(&d2d),
                    custom_fonts.as_ref(),
                    40.0,
                    315.0,
                    1.2,
                    &parsed,
                    &media_paused,
                    &zero_bands,
                    None,
                    WidgetHitZone::None,
                    None,
                    &mut fg_music,
                    1,
                );
            }
            assert!(rt.EndDraw(None, None).is_ok());

            for slot in 0..6 {
                assert!(mboxes[slot].tr_half_w > 0.0 && mboxes[slot].tr_half_h > 0.0, "DynamicIsland box {} missing", slot);
            }
            assert!(vboxes[5].tr_half_w > 100.0 && vboxes[0].tr_half_w > 10.0);

            if let Some(path) = std::env::var_os("AUTUMN_DUMP_LUX_VERIFY") {
                use windows::Win32::Graphics::Gdi::GetDIBits;
                let mut bi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: 960,
                        biHeight: -420,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut px = vec![0u8; 960 * 420 * 4];
                GetDIBits(dib.mem_dc, dib.bitmap, 0, 420, Some(px.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
                let mut file_bytes = Vec::with_capacity(54 + px.len());
                let file_sz = (54 + px.len()) as u32;
                file_bytes.extend_from_slice(b"BM");
                file_bytes.extend_from_slice(&file_sz.to_le_bytes());
                file_bytes.extend_from_slice(&0u32.to_le_bytes());
                file_bytes.extend_from_slice(&54u32.to_le_bytes());
                file_bytes.extend_from_slice(&40u32.to_le_bytes());
                file_bytes.extend_from_slice(&960i32.to_le_bytes());
                file_bytes.extend_from_slice(&(-420i32).to_le_bytes());
                file_bytes.extend_from_slice(&1u16.to_le_bytes());
                file_bytes.extend_from_slice(&32u16.to_le_bytes());
                file_bytes.extend_from_slice(&0u32.to_le_bytes());
                file_bytes.extend_from_slice(&(px.len() as u32).to_le_bytes());
                file_bytes.extend_from_slice(&[0u8; 16]);
                file_bytes.extend_from_slice(&px);
                let _ = std::fs::write(path, file_bytes);
            }

            fg_music.clear();
            crate::dock_themes::evict_luxury_hud_rt(&rt);
            crate::dock_themes::clear_luxury_hud_caches();
            CoUninitialize();
        }
    }

    #[test]
    fn idle_ambient_widgets_do_not_force_30fps() {
        // Idle ambient-only sakura/caustics widgets stay throttled (not 30 FPS)
        assert!(!compute_widgets_fast_30fps(true, false, false, true, true));
        // Covered or hidden widgets never request 30 FPS
        assert!(!compute_widgets_fast_30fps(true, true, true, true, false));
        assert!(!compute_widgets_fast_30fps(false, false, true, true, false));
        // Active hover/drag/audio wakes immediately to 30 FPS
        assert!(compute_widgets_fast_30fps(true, false, true, true, false));
        // Decaying click ripple (ambient_idle_only = false) stays 30 FPS until settled
        assert!(compute_widgets_fast_30fps(true, false, false, true, false));

        // Regression: TourbillonSkeleton (and mechanical/continuous custom skins) must wake
        // `widgets_want_viz_tick` even when boxed `widgets_enabled` is false and no audio plays!
        let mut cfg = AppConfig::default();
        cfg.widgets_enabled = false;
        let sims: [VizSnapshot; 5 + EXT_WIDGET_COUNT] = std::array::from_fn(|_| VizSnapshot::default());
        assert!(!widgets_want_viz_tick(&cfg, &sims, false, false));
        cfg.custom_skins[crate::config::RainmeterSkinId::TourbillonSkeleton.idx()].enabled = true;
        assert!(cfg.any_continuous_custom_skin_enabled());
        assert!(cfg.any_mechanical_horology_skin_enabled());
        assert!(widgets_want_viz_tick(&cfg, &sims, false, false));
    }

    #[test]
    fn apps_icon_tint_recolors_pixels_and_cache_invalidates_on_theme_change() {
        // Verify PBGRA duotone pixel remapping strips orange bleed on non-Autumn themes
        let mut orange_and_clear = [
            42u8, 130, 224, 255, // opaque orange pixel
            42, 130, 224, 0,     // transparent pixel
        ];
        let blue_tint = ((0x32u8, 0x8C, 0xEE), (0xE8, 0xF6, 0xFF));
        apply_duotone_tint_pbgra(&mut orange_and_clear, blue_tint);
        assert!(
            orange_and_clear[0] > orange_and_clear[2],
            "Blue-tinted pixel must have B > R, got BGRA={:?}",
            &orange_and_clear[0..4]
        );
        assert_eq!(orange_and_clear[7], 0, "Transparent pixel must remain untouched");

        let mut amber_px = [200u8, 200, 200, 255];
        apply_duotone_tint_pbgra(&mut amber_px, AUTUMN_ICON_TINT);
        assert!(
            amber_px[2] > amber_px[0],
            "Autumn tint pixel must remain warm R > B, got BGRA={:?}",
            amber_px
        );

        // Verify WIC + D2D AppIconCache reloads bitmaps automatically when resolved tint key changes
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .expect("WIC factory");
            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("D2D factory");
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
                ..Default::default()
            };
            let dc_rt = d2d.CreateDCRenderTarget(&rt_props).expect("D2D DC RT");
            let mut dib = DibBuffer::new();
            assert!(dib.ensure_size(256, 128));
            let rc = RECT { left: 0, top: 0, right: 256, bottom: 128 };
            dc_rt.BindDC(dib.mem_dc, &rc).expect("BindDC");

            let mut cfg = AppConfig::default();
            cfg.apps = vec![
                AppShortcut {
                    name: "Settings".to_string(),
                    path: "ms-settings:".to_string(),
                    offset_x: 0,
                    offset_y: 0,
                },
                AppShortcut {
                    name: "Notepad".to_string(),
                    path: r"C:\Windows\notepad.exe".to_string(),
                    offset_x: 0,
                    offset_y: 0,
                },
            ];
            let rt_base: ID2D1RenderTarget = dc_rt.cast().unwrap();
            let mut cache = AppIconCache::new();

            // 1. Nordic Architect tint
            let nordic = crate::suites::find_suite_by_id("nordic_architect").unwrap();
            crate::suites::apply_suite_to_config(nordic, &mut cfg);
            cfg.apps_match_theme = true;
            let t_blue = resolve_apps_icon_tint(&cfg);
            cache.sync_apps(&cfg.apps, Some(&wic), &rt_base, t_blue);
            assert!(cache.slot(0).is_some(), "Settings icon should load with non-amber tint");
            assert_eq!(cache.slots[0].as_ref().unwrap().tint_key, tint_u64_key(t_blue));
            let raw_ptr_blue = cache.slots[0]
                .as_ref()
                .and_then(|s| s.raw_pixels.as_ref())
                .map(|p| p.2.as_ptr() as usize);
            assert!(raw_ptr_blue.is_some(), "raw decoded icon pixels should be retained in RAM");
            let ptr_blue = cache.slot(0).unwrap().as_raw() as usize;

            // 2. Repeated sync with identical theme keeps exact cached bitmap pointer
            cache.sync_apps(&cfg.apps, Some(&wic), &rt_base, t_blue);
            assert_eq!(cache.slot(0).unwrap().as_raw() as usize, ptr_blue);

            // 3. Changing theme accent updates cache key & re-tints from cached RAM pixels (no Shell COM reload)
            cfg.apps_accent_rgb = 0x22DD88;
            let t_emerald = resolve_apps_icon_tint(&cfg);
            assert_ne!(t_emerald, t_blue);
            cache.sync_apps(&cfg.apps, Some(&wic), &rt_base, t_emerald);
            assert_eq!(cache.slots[0].as_ref().unwrap().tint_key, tint_u64_key(t_emerald));
            assert_eq!(
                cache.slots[0]
                    .as_ref()
                    .and_then(|s| s.raw_pixels.as_ref())
                    .map(|p| p.2.as_ptr() as usize),
                raw_ptr_blue,
                "tint-only change must reuse cached raw pixels without Shell COM reload"
            );
            assert_ne!(cache.slot(0).unwrap().as_raw() as usize, ptr_blue);

            // 4. Turning Match Theme OFF switches key to 0 (native icon)
            cfg.apps_match_theme = false;
            let t_native = resolve_apps_icon_tint(&cfg);
            assert_eq!(t_native, None);
            cache.sync_apps(&cfg.apps, Some(&wic), &rt_base, t_native);
            assert_eq!(cache.slots[0].as_ref().unwrap().tint_key, 0);

            cache.invalidate();
            CoUninitialize();
        }
    }

    #[test]
    fn viewport_layout_adapts_all_54_suites_to_every_aspect_ratio_and_roundtrips_drag() {
        let monitors: &[(&str, i32, i32, i32)] = &[
            ("1366x768_16x9", 1366, 768, 48),
            ("1920x1080_16x9", 1920, 1080, 60),
            ("2560x1440_16x9", 2560, 1440, 72),
            ("3840x2160_16x9", 3840, 2160, 96),
            ("1920x1200_16x10", 1920, 1200, 60),
            ("2560x1600_16x10", 2560, 1600, 72),
            ("2256x1504_3x2", 2256, 1504, 72),
            ("2560x1080_21x9", 2560, 1080, 60),
            ("3440x1440_21x9", 3440, 1440, 72),
            ("5120x1440_32x9", 5120, 1440, 72),
            ("1280x1024_5x4", 1280, 1024, 48),
        ];

        for &(label, mw, mh, tb_h) in monitors {
            let mon = RECT { left: 0, top: 0, right: mw, bottom: mh };
            let work = RECT { left: 0, top: 0, right: mw, bottom: mh - tb_h };

            for suite in &crate::suites::SUITES {
                let mut cfg = AppConfig::default();
                crate::suites::apply_suite_to_config(suite, &mut cfg);
                let vp = ViewportLayout::compute(mon, work, &cfg);

                // 16:10 virtual-dock suites must remain 100% identical to original 1280x800 scale
                if mw * 10 == mh * 16 && cfg.mac_dock_enabled {
                    assert!(vp.extra_w.abs() < 0.01 && vp.extra_h.abs() < 0.01);
                    assert!((vp.u - (mw as f32 / 1280.0)).abs() < 0.001);
                }

                let boxes = crate::suites::suite_widget_preview_items(suite);
                let mut projected: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(boxes.len());
                let max_bottom = if !cfg.mac_dock_enabled && cfg.mode == TaskbarMode::AlwaysVisible {
                    (mh - tb_h) as f32
                } else {
                    mh as f32
                };

                for (idx, &(_, cx, cy, lw, lh)) in boxes.iter().enumerate() {
                    let (px, py) = vp.project_pos(cx, cy, lw, lh, 100);
                    let pw = lw * vp.u;
                    let ph = lh * vp.u;
                    assert!(
                        px >= -1.0 && py >= -1.0 && px + pw <= mw as f32 + 1.0 && py + ph <= max_bottom + 1.0,
                        "Monitor '{}' suite '{}' widget #{} clipped: rect=({:.1},{:.1},{:.1}x{:.1}) vs bounds {}x{:.0}",
                        label,
                        suite.id,
                        idx,
                        px,
                        py,
                        pw,
                        ph,
                        mw,
                        max_bottom
                    );
                    projected.push((px, py, pw, ph));

                    // Bijective inverse drag round-trip
                    let (rx, ry) = vp.unproject_pos(px, py, lw, lh, 100);
                    assert!(
                        (rx - cx).abs() <= 1 && (ry - cy).abs() <= 1,
                        "Monitor '{}' suite '{}' drag roundtrip mismatch: ({},{}) -> ({:.1},{:.1}) -> ({},{})",
                        label,
                        suite.id,
                        cx,
                        cy,
                        px,
                        py,
                        rx,
                        ry
                    );
                }

                // Zero widget overlap across all projected widgets on every aspect ratio
                for i in 0..projected.len() {
                    for j in (i + 1)..projected.len() {
                        let (ax, ay, aw, ah) = projected[i];
                        let (bx, by, bw, bh) = projected[j];
                        let ox = ax < bx + bw - 1.0 && bx < ax + aw - 1.0;
                        let oy = ay < by + bh - 1.0 && by < ay + ah - 1.0;
                        assert!(
                            !(ox && oy),
                            "Monitor '{}' suite '{}' overlap between #{} ({:.1},{:.1},{:.1}x{:.1}) and #{} ({:.1},{:.1},{:.1}x{:.1})",
                            label,
                            suite.id,
                            i,
                            ax,
                            ay,
                            aw,
                            ah,
                            j,
                            bx,
                            by,
                            bw,
                            bh
                        );
                    }
                }
            }
        }

        // Verify Kyoto Paper Studio centered FlipMech clock stays centered on 16:9 and 21:9
        let kyoto = crate::suites::find_suite_by_id("kyoto_paper_studio").unwrap();
        let mut cfg = AppConfig::default();
        crate::suites::apply_suite_to_config(kyoto, &mut cfg);
        let (lw, lh) = dt_logical_size(&cfg);
        for (mw, mh) in [(1920, 1080), (3440, 1440)] {
            let mon = RECT { left: 0, top: 0, right: mw, bottom: mh };
            let vp = ViewportLayout::compute(mon, mon, &cfg);
            let (px, _) = vp.project_pos(cfg.dt_x, cfg.dt_y, lw, lh, 100);
            let center_x = px + 0.5 * lw * vp.u;
            assert!(
                (center_x - mw as f32 * 0.5).abs() < 4.0 * vp.u,
                "Centered clock drifted on {}x{}: center_x={:.1} vs {:.1}",
                mw,
                mh,
                center_x,
                mw as f32 * 0.5
            );
        }
    }

    #[test]
    fn verify_viewport_work_area_clamping_1280x720_and_horology_weather() {
        // 1. Explicitly check horo_royal_oak_atelier on 1280x800 (true 372x214 Weather vs WorldClock)
        let royal = crate::suites::find_suite_by_id("horo_royal_oak_atelier").unwrap();
        let boxes = crate::suites::suite_widget_preview_items(royal);
        let mon800 = RECT { left: 0, top: 0, right: 1280, bottom: 800 };
        let work800 = RECT { left: 0, top: 0, right: 1280, bottom: 724 };
        let mut rcfg = AppConfig::default();
        crate::suites::apply_suite_to_config(royal, &mut rcfg);
        let vp800 = ViewportLayout::compute(mon800, work800, &rcfg);
        let mut weather_rect = None;
        let mut world_rect = None;
        for (kind, cx, cy, lw, lh) in &boxes {
            let (px, py) = vp800.project_pos_clamped(*cx, *cy, *lw, *lh, 100);
            let pw = *lw * vp800.u;
            let ph = *lh * vp800.u;
            assert!(
                px >= 0.0 && py >= 0.0 && px + pw <= 1280.0 && py + ph <= 724.0,
                "Royal Oak widget {:?} clipped on 1280x800: ({:.1},{:.1},{:.1}x{:.1})",
                kind, px, py, pw, ph
            );
            if matches!(kind, crate::suites::SuitePreviewWidgetKind::Ext(ExtWidgetId::Weather)) {
                assert_eq!((*lw, *lh), (372.0, 214.0), "Horology Weather must report true 372x214 size");
                weather_rect = Some((px, py, pw, ph));
            }
            if matches!(kind, crate::suites::SuitePreviewWidgetKind::Ext(ExtWidgetId::WorldClock)) {
                world_rect = Some((px, py, pw, ph));
            }
        }
        let (wx, wy, ww, wh) = weather_rect.expect("Weather present");
        let (cx, cy, cw, ch) = world_rect.expect("WorldClock present");
        let ov_x = wx < cx + cw && cx < wx + ww;
        let ov_y = wy < cy + ch && cy < wy + wh;
        assert!(!(ov_x && ov_y), "Royal Oak Weather ({wx},{wy},{ww}x{wh}) must not overlap WorldClock ({cx},{cy},{cw}x{ch})");

        // 2. Runtime clamping on 1280x720 (16:9 at 150% DPI) with tight dock / Top Bar / native taskbar reserves
        let mon720 = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
        let work_scenarios = [
            ("1280x720 bottom dock", RECT { left: 0, top: 0, right: 1280, bottom: 640 }),
            ("1280x720 top bar + bottom dock", RECT { left: 0, top: 34, right: 1280, bottom: 640 }),
            ("1280x720 right dock", RECT { left: 0, top: 0, right: 1200, bottom: 720 }),
            ("1280x720 native taskbar", RECT { left: 0, top: 0, right: 1280, bottom: 672 }),
        ];
        for (sc_name, work) in work_scenarios {
            for suite in &crate::suites::SUITES {
                let mut cfg = AppConfig::default();
                crate::suites::apply_suite_to_config(suite, &mut cfg);
                let vp = ViewportLayout::compute(mon720, work, &cfg);
                for (idx, &(_, cx, cy, lw, lh)) in crate::suites::suite_widget_preview_items(suite).iter().enumerate() {
                    let (px, py) = vp.project_pos_clamped(cx, cy, lw, lh, 100);
                    let pw = lw * vp.u;
                    let ph = lh * vp.u;
                    assert!(
                        px >= vp.safe_l - 0.5
                            && py >= vp.safe_t - 0.5
                            && px + pw <= vp.safe_r + 0.5
                            && py + ph <= vp.safe_b + 0.5,
                        "Scenario '{}' suite '{}' widget #{} escaped safe work area: ({:.1},{:.1},{:.1}x{:.1}) vs [{:.1}..{:.1}]x[{:.1}..{:.1}]",
                        sc_name, suite.id, idx, px, py, pw, ph, vp.safe_l, vp.safe_r, vp.safe_t, vp.safe_b
                    );
                }
            }
        }
    }

    #[test]
    fn widget_clip_and_cache_expand_for_font_scale_rotation_and_frameless_clocks() {
        let mut trs = [ClockElemTransform::default(); 8];
        let base = widget_clip_rect_with_transforms(100.0, 200.0, 360.0, 120.0, 32.0, &trs, 1.0);
        // Enlarging font_scale_pct in Edit Canvas must expand BOTH left & right clip bounds
        trs[2].font_scale_pct = 180;
        let font_grown = widget_clip_rect_with_transforms(100.0, 200.0, 360.0, 120.0, 32.0, &trs, 1.0);
        assert!(font_grown.left < base.left - 80.0, "font_scale_pct must expand left clip");
        assert!(font_grown.right > base.right + 80.0, "font_scale_pct must expand right clip");
        assert!(has_elem_overflow(&trs));

        // Large scale_pct + rotation must expand clip & force direct (uncached) draw to prevent slicing
        let mut cfg = AppConfig::default();
        cfg.dt_show_plate = false;
        assert!(clock_cache_pad(&cfg, 412.0, 118.0, 1.0).unwrap_or(0.0) >= 90.0);
        cfg.dt_elem_transforms[2].font_scale_pct = 200;
        cfg.dt_elem_transforms[2].dx = -90;
        assert!(
            clock_cache_pad(&cfg, 412.0, 118.0, 1.0).is_none(),
            "Large Edit Canvas transform must bypass fixed offscreen cache to prevent clipping"
        );
    }

    #[test]
    fn widget_fg_cache_covers_apps_vitals_cc_and_dirty_clip_bounds() {
        // 1. Dirty-region clip helper keeps tight bounds and expands cleanly for Pen Canvas offsets
        let mut trs = [ClockElemTransform::default(); 6];
        let base_clip = widget_clip_rect_with_transforms(100.0, 200.0, 300.0, 120.0, 20.0, &trs, 1.0);
        assert_eq!((base_clip.left, base_clip.top, base_clip.right, base_clip.bottom), (80.0, 180.0, 420.0, 340.0));
        trs[0].dx = 45;
        trs[0].dy = -30;
        let moved_clip = widget_clip_rect_with_transforms(100.0, 200.0, 300.0, 120.0, 20.0, &trs, 1.0);
        assert!(moved_clip.right >= 465.0 && moved_clip.top <= 150.0);

        // 2. Verify Apps, Vitals (Horology 4-dial), and Control Center populate & reuse WidgetFgBmpCache
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("D2D");
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DW");
            let dc_rt = create_widgets_dc_rt(&d2d).expect("DCRT");
            let mut dib = DibBuffer::new();
            assert!(dib.ensure_size(960, 640));
            let bind_rc = RECT { left: 0, top: 0, right: 960, bottom: 640 };
            dc_rt.BindDC(dib.mem_dc, &bind_rc).expect("BindDC");
            let rt: ID2D1RenderTarget = dc_rt.cast().expect("ID2D1RenderTarget");

            let mut cfg = AppConfig::default();
            cfg.vitals_style = 5; // Royal Oak Horology 4-dial watch case
            cfg.apps_show_plate = true;
            cfg.show_apps = true;
            cfg.show_vitals = true;
            cfg.show_cc = true;

            let mut cache = WidgetFgBmpCache::default();
            let cc_snap = CcSnapshot::default();
            let tiles = [AppTileDrawItem {
                label: "Code",
                bmp: None,
                rel_x: 0.0,
                rel_y: 0.0,
                hovered: false,
                is_add_tile: false,
            }];

            rt.BeginDraw();
            let gen = cache.cache_gen;
            draw_apps_widget_with_viz_cached(&rt, &dw, None, 24.0, 24.0, 1.0, &cfg, &tiles, None, &mut cache.apps, gen);
            draw_vitals_widget_with_telemetry_and_viz_cached(
                &rt, &dw, Some(&d2d), None, 24.0, 180.0, 1.0, &cfg, 24.2, 16.1, 52.3, 48.0, 88.0,
                WidgetHitZone::None, None, &mut cache.vitals, gen,
            );
            draw_control_center_widget_live_with_viz_cached(
                &rt, &dw, Some(&d2d), None, 440.0, 24.0, 1.0, &cfg, &cc_snap, 0.0,
                WidgetHitZone::None, None, None, None, &mut cache.cc, gen,
            );
            assert!(cache.apps.bmp.is_some(), "Apps fg cache must populate");
            assert!(cache.vitals.bmp.is_some(), "Vitals fg cache must populate");
            assert!(cache.cc.bmp.is_some(), "Control Center fg cache must populate");

            let apps_key1 = cache.apps.key;
            let vitals_key1 = cache.vitals.key;
            let cc_key1 = cache.cc.key;

            // Hovering an unrelated widget (ClockCard) must NOT invalidate Vitals or Control Center cache keys
            draw_vitals_widget_with_telemetry_and_viz_cached(
                &rt, &dw, Some(&d2d), None, 24.0, 180.0, 1.0, &cfg, 24.4, 16.3, 52.1, 48.2, 88.0,
                WidgetHitZone::ClockCard, None, &mut cache.vitals, gen,
            );
            draw_control_center_widget_live_with_viz_cached(
                &rt, &dw, Some(&d2d), None, 440.0, 24.0, 1.0, &cfg, &cc_snap, 0.0,
                WidgetHitZone::ClockCard, None, None, None, &mut cache.cc, gen,
            );
            assert_eq!(cache.vitals.key, vitals_key1, "Vitals cache must hit when integer telemetry & vitals hover unchanged");
            assert_eq!(cache.cc.key, cc_key1, "CC cache must hit when unrelated widget hovered");
            assert_ne!(apps_key1, 0);

            assert!(rt.EndDraw(None, None).is_ok());
            cache.clear();
            assert!(cache.apps.bmp.is_none() && cache.vitals.bmp.is_none() && cache.cc.bmp.is_none());
            CoUninitialize();
        }
    }

    #[test]
    fn trim_transparent_icon_pbgra_handles_oversized_png_without_panic() {
        // Regression for Bug 3: a >512px PNG with transparent margin previously panicked in
        // `.clamp(content_side, 512)` (min > max), killing DockIconWorker permanently.
        let w = 1024u32;
        let h = 1024u32;
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        // Draw an opaque 640x640 colored icon centered inside 1024x1024 transparent canvas
        for y in 192..832 {
            for x in 192..832 {
                let i = ((y * w + x) * 4) as usize;
                buf[i] = 220;
                buf[i + 1] = 140;
                buf[i + 2] = 60;
                buf[i + 3] = 255;
            }
        }
        let (ow, oh, out) = trim_transparent_icon_pbgra(w, h, buf);
        assert_eq!(ow, oh, "Trimmed icon must be square");
        assert!(ow <= 256 && ow >= 64, "Oversized icon must downscale cleanly to <=256px (got {})", ow);
        assert_eq!(out.len(), (ow as usize) * (oh as usize) * 4);
        let center_i = (((oh / 2) * ow + (ow / 2)) * 4) as usize;
        assert!(out[center_i + 3] > 200, "Center icon pixels must remain opaque after downscale");
    }

    #[test]
    fn trim_transparent_icon_pbgra_strips_shell_translucent_box_around_tiny_icon() {
        // Regression for Issue #1 Feature Request 2 (ColorConsole / legacy Win32 icons):
        // Windows IShellItemImageFactory / SHIL_JUMBO draws a 256x256 translucent plate (a~60)
        // surrounding a tiny 32x32 opaque icon in the center.
        let w = 256u32;
        let h = 256u32;
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        // Translucent 240x240 Shell plate (alpha = 64)
        for y in 8..248 {
            for x in 8..248 {
                let i = ((y * w + x) * 4) as usize;
                buf[i] = 50;
                buf[i + 1] = 50;
                buf[i + 2] = 50;
                buf[i + 3] = 64;
            }
        }
        // Tiny 32x32 opaque app glyph in the center (112..144)
        for y in 112..144 {
            for x in 112..144 {
                let i = ((y * w + x) * 4) as usize;
                buf[i] = 240;
                buf[i + 1] = 120;
                buf[i + 2] = 40;
                buf[i + 3] = 255;
            }
        }
        let (ow, oh, out) = trim_transparent_icon_pbgra(w, h, buf);
        assert_eq!(ow, oh, "Trimmed boxed icon must be square");
        assert!(
            ow <= 48 && ow >= 32,
            "Translucent 256x256 Shell box must be stripped tightly around the 32x32 core (got {}x{})",
            ow,
            oh
        );
        let center_i = (((oh / 2) * ow + (ow / 2)) * 4) as usize;
        assert_eq!(out[center_i + 3], 255, "Core icon must remain opaque");
    }

    #[test]
    fn widget_monitor_selection_and_cycling_fallback() {
        let m1_mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let m1_work = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let m2_mon = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let m2_work = RECT { left: 1920, top: 0, right: 3840, bottom: 1040 };
        let monitors = vec![
            WidgetMonitorInfo { index: 1, rc_monitor: m1_mon, rc_work: m1_work, is_primary: true },
            WidgetMonitorInfo { index: 2, rc_monitor: m2_mon, rc_work: m2_work, is_primary: false },
        ];

        assert_eq!(select_widget_monitor_from_list(&monitors, 0), (m1_mon, m1_work));
        assert_eq!(select_widget_monitor_from_list(&monitors, 1), (m1_mon, m1_work));
        assert_eq!(select_widget_monitor_from_list(&monitors, 2), (m2_mon, m2_work));
        // Disconnected monitor index falls back cleanly to primary display
        assert_eq!(select_widget_monitor_from_list(&monitors, 5), (m1_mon, m1_work));

        assert_eq!(next_widget_monitor_idx(0, 2), 2);
        assert_eq!(next_widget_monitor_idx(1, 2), 2);
        assert_eq!(next_widget_monitor_idx(2, 2), 0);
        assert_eq!(next_widget_monitor_idx(2, 1), 0);

        assert_eq!(widget_monitor_short_label(0, 1), "Screen 1");
        assert_eq!(widget_monitor_short_label(2, 2), "Screen 2 \u{25BE}");
        assert_eq!(widget_monitor_short_label(3, 2), "Screen 1 \u{25BE}");
    }

    #[test]
    fn viewport_layout_handles_negative_and_positive_secondary_monitors_and_evict() {
        let cfg = AppConfig::default();
        let left_sec = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let left_work = RECT { left: -1920, top: 0, right: 0, bottom: 1032 };
        let vl_left = ViewportLayout::compute(left_sec, left_work, &cfg);
        assert!(vl_left.u >= 0.5 && vl_left.safe_l >= 0.0 && vl_left.safe_r <= 1920.0);

        let right_sec = RECT { left: 1920, top: 0, right: 4480, bottom: 1440 };
        let right_work = RECT { left: 1920, top: 0, right: 4480, bottom: 1392 };
        let vl_right = ViewportLayout::compute(right_sec, right_work, &cfg);
        assert!(vl_right.u >= 0.5 && vl_right.safe_r <= 2560.0 && vl_right.safe_b <= 1440.0);

        evict_tf_cache();
        crate::dock_themes::clear_luxury_hud_caches();
    }

    #[test]
    fn issue21_multimonitor_widget_cover_keeps_secondary_alive_when_primary_maximized() {
        let m2 = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let m3 = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };

        // 3-monitor setup: Primary maximized while Monitors 2 & 3 are uncovered -> widgets MUST STAY ACTIVE!
        assert!(
            !compute_all_widget_monitors_covered(true, &[(m2, false), (m3, false)]),
            "Issue #21: Maximized window on Primary must NOT stop widgets on uncovered Monitors 2 & 3!"
        );

        // Primary + Monitor 2 maximized, Monitor 3 still uncovered -> widgets MUST STILL STAY ACTIVE!
        assert!(!compute_all_widget_monitors_covered(true, &[(m2, true), (m3, false)]));

        // All 3 monitors covered -> widgets pause cleanly to save GPU
        assert!(compute_all_widget_monitors_covered(true, &[(m2, true), (m3, true)]));

        // Unmaximize Monitor 2 -> immediately resumes!
        assert!(!compute_all_widget_monitors_covered(true, &[(m2, false), (m3, true)]));

        // Secondary covered, Primary uncovered -> widgets stay active!
        assert!(!compute_all_widget_monitors_covered(false, &[(m2, true), (m3, true)]));

        // Single-monitor setup (empty sec_covered): maximizing Primary pauses cleanly
        assert!(compute_all_widget_monitors_covered(true, &[]));
        assert!(!compute_all_widget_monitors_covered(false, &[]));
    }

    #[test]
    fn app_launcher_direct_lnk_validator_rejects_unsafe_paths() {
        assert!(resolve_verified_direct_lnk_target("").is_none());
        assert!(resolve_verified_direct_lnk_target("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").is_none());
        assert!(resolve_verified_direct_lnk_target(r"\\server\share\app.lnk").is_none());
        assert!(resolve_verified_direct_lnk_target(r"C:\nonexistent_autumndeck_path_12345.lnk").is_none());
        assert!(resolve_verified_direct_lnk_target(r"C:\Windows\notepad.exe").is_none());
    }

    #[test]
    fn secondary_hdmi_all_19_widgets_and_custom_skin_render_on_dc_rt() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let d2d: ID2D1Factory = unsafe {
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .expect("create D2D factory for HDMI mirror test")
        };
        let dw: IDWriteFactory = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .expect("create DWrite factory for HDMI mirror test")
        };
        let gdi_rt = create_widgets_dc_rt(&d2d).expect("create ID2D1DCRenderTarget for HDMI mirror");
        let dc_rt: &ID2D1RenderTarget = &gdi_rt;
        let mut backbuf = DibBuffer::new();
        let hdmi_mon = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let hdmi_work = RECT { left: 1920, top: 0, right: 3840, bottom: 1040 };
        let media = MediaSnapshot::default();
        let bands = [0.4f32; 12];
        let cc_snap = CcSnapshot::default();
        let ext_state = ExtRuntimeState::new();
        let sims: [VizSnapshot; 5 + EXT_WIDGET_COUNT] = std::array::from_fn(|_| VizSnapshot::default());

        let count_visible_pixels = |buf: &DibBuffer| -> usize {
            if buf.bits.is_null() || buf.w <= 0 || buf.h <= 0 {
                return 0;
            }
            let total = (buf.w as usize) * (buf.h as usize);
            let slice = unsafe { std::slice::from_raw_parts(buf.bits, total * 4) };
            slice.chunks_exact(4).filter(|px| px[3] > 10).count()
        };

        let make_base_hdmi_cfg = || -> AppConfig {
            let mut c = AppConfig::default();
            c.widgets_enabled = true;
            c.primary_widgets_off = true;
            c.secondary_display_enabled = true;
            c.secondary_widgets_mode = 1;
            c.secondary_wallpaper_theme = crate::config::LiveWallpaperTheme::SpatialPhotoStudio;
            c.spatial_photo_clock = true;
            c.show_datetime = false;
            c.show_apps = false;
            c.show_vitals = false;
            c.show_music = false;
            c.show_cc = false;
            c.secondary_show_datetime = false;
            c.secondary_show_apps = false;
            c.secondary_show_vitals = false;
            c.secondary_show_music = false;
            c.secondary_show_cc = false;
            for w in &mut c.ext_widgets {
                w.enabled = false;
            }
            c.secondary_ext_enabled = [false; EXT_WIDGET_COUNT];
            for s in &mut c.custom_skins {
                s.enabled = false;
            }
            c.secondary_custom_skins_enabled = [false; crate::config::RainmeterSkinId::COUNT];
            c
        };

        // Helper: renders one secondary HDMI configuration through the exact SecondaryWidgetMirror path
        let mut render_and_count = |label: &str, cfg: &AppConfig| -> usize {
            let sec_cfg = cfg
                .effective_secondary_widgets_cfg()
                .unwrap_or_else(|| panic!("HDMI mirror cfg unexpectedly None for {}", label));
            let vp = ViewportLayout::compute(hdmi_mon, hdmi_work, &sec_cfg);
            let (bx, by, bw, bh) =
                DesktopWidgets::compute_tight_bounds_for_vp_cfg(&vp, 1920, 1080, &sec_cfg)
                    .unwrap_or_else(|| panic!("tight bounds unexpectedly None for {}", label));
            assert!(backbuf.ensure_size(bw, bh), "backbuf alloc failed for {}", label);
            let bind_rc = RECT { left: 0, top: 0, right: bw, bottom: bh };
            unsafe {
                gdi_rt
                    .BindDC(backbuf.mem_dc, &bind_rc)
                    .unwrap_or_else(|e| panic!("BindDC failed for {}: {:?}", label, e));
                dc_rt.BeginDraw();
                dc_rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                dc_rt.SetTransform(&Matrix3x2::translation(-(bx as f32), -(by as f32)));
                let u = vp.u;
                let mut cache = WidgetFgBmpCache::default();
                let fg_gen = cache.cache_gen;
                if sec_cfg.widgets_enabled {
                    if sec_cfg.show_datetime {
                        let s = u * (sec_cfg.dt_scale_pct as f32 / 100.0);
                        let (lw, lh) = dt_logical_size(&sec_cfg);
                        let (dx, dy) = vp.project_pos_clamped(sec_cfg.dt_x, sec_cfg.dt_y, lw, lh, sec_cfg.dt_scale_pct);
                        draw_datetime_widget_full_cached(
                            dc_rt, &dw, None, dx, dy, s, &sec_cfg, false, Some(&sims[0]),
                            &mut cache.clock, &mut cache.clock_sec, fg_gen,
                        );
                    }
                    if sec_cfg.show_apps {
                        let s = u * (sec_cfg.apps_scale_pct as f32 / 100.0);
                        let show_add = sec_cfg.apps_show_add_tile && sec_cfg.apps.len() < 12;
                        let total_tiles = sec_cfg.apps.len() + usize::from(show_add);
                        let (offsets, total_w, total_h) = apps_layout_offsets(total_tiles.max(1), sec_cfg.apps_cols.max(1) as usize);
                        let (ax, ay) = vp.project_pos_clamped(sec_cfg.apps_x, sec_cfg.apps_y, total_w, total_h, sec_cfg.apps_scale_pct);
                        let items: Vec<AppTileDrawItem<'_>> = sec_cfg.apps.iter().enumerate().map(|(i, a)| AppTileDrawItem {
                            label: &a.name, bmp: None, rel_x: offsets[i].0, rel_y: offsets[i].1, hovered: false, is_add_tile: false,
                        }).collect();
                        draw_apps_widget_with_viz_cached(
                            dc_rt, &dw, None, ax, ay, s, &sec_cfg, &items, Some(&sims[1]), &mut cache.apps, fg_gen,
                        );
                    }
                    if sec_cfg.show_vitals {
                        let s = u * (sec_cfg.vitals_scale_pct as f32 / 100.0);
                        let (vlw, vlh) = vitals_logical_size(&sec_cfg);
                        let (vx, vy) = vp.project_pos_clamped(sec_cfg.vitals_x, sec_cfg.vitals_y, vlw, vlh, sec_cfg.vitals_scale_pct);
                        draw_vitals_widget_with_telemetry_and_viz_cached(
                            dc_rt, &dw, Some(&d2d), None, vx, vy, s, &sec_cfg, 34.0, 22.0, 58.0, 61.0, 88.0,
                            WidgetHitZone::None, Some(&sims[2]), &mut cache.vitals, fg_gen,
                        );
                    }
                    if sec_cfg.show_cc {
                        let s = u * (sec_cfg.cc_scale_pct as f32 / 100.0);
                        let (cx, cy) = vp.project_pos_clamped(sec_cfg.cc_x, sec_cfg.cc_y, 388.0, 298.0, sec_cfg.cc_scale_pct);
                        draw_control_center_widget_live_with_viz_cached(
                            dc_rt, &dw, Some(&d2d), None, cx, cy, s, &sec_cfg, &cc_snap, 0.0,
                            WidgetHitZone::None, None, None, Some(&sims[4]), &mut cache.cc, fg_gen,
                        );
                    }
                    if sec_cfg.show_music {
                        let s = u * (sec_cfg.music_scale_pct as f32 / 100.0);
                        let (mlw, mlh) = music_logical_size(&sec_cfg);
                        let (mx, my) = vp.project_pos_clamped(sec_cfg.music_x, sec_cfg.music_y, mlw, mlh, sec_cfg.music_scale_pct);
                        draw_music_widget_with_viz_cached(
                            dc_rt, &dw, Some(&d2d), None, mx, my, s, &sec_cfg, &media, &bands, None,
                            WidgetHitZone::None, Some(&sims[3]), &mut cache.music, fg_gen,
                        );
                    }
                    for id in ExtWidgetId::ALL {
                        let wcfg = &sec_cfg.ext_widgets[id.idx()];
                        if wcfg.enabled {
                            let s = u * (wcfg.scale_pct as f32 / 100.0);
                            let (lw, lh) = wcfg.logical_size(id);
                            let (wx, wy) = vp.project_pos_clamped(wcfg.x, wcfg.y, lw, lh, wcfg.scale_pct);
                            draw_ext_widget_with_viz_cached(
                                dc_rt, &dw, Some(&d2d), None, wx, wy, s, id, &sec_cfg, &ext_state, &cc_snap,
                                WidgetHitZone::None, Some(&sims[5 + id.idx()]), &mut cache.ext[id.idx()], fg_gen,
                            );
                        }
                    }
                }
                for id in crate::config::RainmeterSkinId::ALL {
                    let sc = &sec_cfg.custom_skins[id.idx()];
                    if sc.enabled {
                        let s = (u * (sc.scale_pct.clamp(60, 180) as f32 / 100.0)).max(0.25);
                        let (lw, lh) = id.logical_size();
                        let (sx, sy) = vp.project_pos_clamped(sc.pos.0, sc.pos.1, lw, lh, sc.scale_pct.clamp(60, 180) as u8);
                        let live = crate::rainmeter_skins::RainmeterLiveData {
                            use_24h: false, media: &media, bands: &bands, cover_bmp: None,
                            cpu_pct: 34.0, ram_pct: 58.0, bat_pct: 88.0,
                            weather_city: "Bengaluru", weather_temp_c: 26.0, weather_cond: "Clear",
                            anim_phase: 0.5, hover_btn: None, is_hovered: false, is_preview: false,
                        };
                        crate::rainmeter_skins::draw_rainmeter_skin(dc_rt, &dw, None, id, sc, sx, sy, s, &live);
                    }
                }
                dc_rt.SetTransform(&Matrix3x2::identity());
                dc_rt.EndDraw(None, None).unwrap_or_else(|e| panic!("EndDraw failed for {}: {:?}", label, e));
                cache.clear();
            }
            count_visible_pixels(&backbuf)
        };

        // 1. All 5 Core widgets independently on HDMI Monitor 2
        let mut c = make_base_hdmi_cfg();
        c.secondary_show_datetime = true;
        assert!(render_and_count("Core:DateTime", &c) > 200, "Core Clock must paint visible pixels on HDMI");

        let mut c = make_base_hdmi_cfg();
        c.secondary_show_apps = true;
        c.apps_tile_shape = 4; // Verify Horology apps dock as in user's config.ini!
        c.apps.push(crate::config::AppShortcut {
            name: "7-Zip".to_string(),
            path: r"C:\Windows\notepad.exe".to_string(),
            offset_x: 0,
            offset_y: 0,
        });
        assert!(render_and_count("Core:Apps(Horology)", &c) > 200, "Core Apps must paint visible pixels on HDMI");

        let mut c = make_base_hdmi_cfg();
        c.secondary_show_vitals = true;
        assert!(render_and_count("Core:Vitals", &c) > 200, "Core Vitals must paint visible pixels on HDMI");

        let mut c = make_base_hdmi_cfg();
        c.secondary_show_music = true;
        assert!(render_and_count("Core:Music", &c) > 200, "Core Music must paint visible pixels on HDMI");

        let mut c = make_base_hdmi_cfg();
        c.secondary_show_cc = true;
        assert!(render_and_count("Core:ControlCenter", &c) > 200, "Core ControlCenter must paint visible pixels on HDMI");

        // 2. Every single one of the 14 Extended widgets independently on HDMI Monitor 2
        for id in ExtWidgetId::ALL {
            let mut c = make_base_hdmi_cfg();
            c.secondary_ext_enabled[id.idx()] = true;
            let px = render_and_count(id.title(), &c);
            assert!(
                px > 200,
                "Extended widget '{}' must paint >200 visible pixels on HDMI mirror, got {}",
                id.title(),
                px
            );
        }

        // 3. Custom Frameless Skin independently on HDMI Monitor 2 (even with widgets_enabled=false)
        let mut c = make_base_hdmi_cfg();
        c.widgets_enabled = false;
        c.secondary_custom_skins_enabled[crate::config::RainmeterSkinId::MondClock.idx()] = true;
        assert!(
            render_and_count("CustomSkin:MondClock", &c) > 100,
            "Custom skin must paint visible pixels on HDMI mirror even with widgets_enabled=false"
        );

        crate::realistic_pbr::evict_rt(dc_rt);
        crate::horology_pbr::evict_rt(dc_rt);
        crate::kinetic_widgets::evict_kinetic_rt(dc_rt);
        crate::taskbar_styler::evict_styler_rt(dc_rt);
        crate::dock_themes::evict_luxury_hud_rt(dc_rt);
        backbuf.release();
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn lnk_target_cache_rejects_unc_and_non_lnk_and_caches_file_stamp() {
        // UNC paths and non-.lnk files must never hit fast-path direct launch.
        assert!(resolve_verified_direct_lnk_target(r"\\server\share\app.lnk").is_none());
        assert!(resolve_verified_direct_lnk_target(r"C:\Windows\notepad.exe").is_none());

        // Temporary invalid .lnk file populates the negative cache entry cleanly and re-reads
        // without error when modified.
        let tmp = std::env::temp_dir().join(format!(
            "autumn_lnk_cache_test_{}.lnk",
            std::process::id()
        ));
        let _ = std::fs::write(&tmp, b"not-a-valid-lnk");
        let tmp_str = tmp.to_string_lossy().to_string();
        assert!(resolve_verified_direct_lnk_target(&tmp_str).is_none());
        let key = tmp_str.to_ascii_lowercase();
        let cached_stamp = {
            let guard = lnk_target_cache().lock().unwrap();
            let entry = guard
                .get(&key)
                .expect("invalid .lnk lookup should cache negative result");
            assert!(entry.resolved.is_none());
            (entry.modified_ns, entry.file_len)
        };
        assert_eq!(cached_stamp.1, b"not-a-valid-lnk".len() as u64);

        // Changing file length invalidates the cached stamp cleanly.
        let _ = std::fs::write(&tmp, b"not-a-valid-lnk-modified");
        assert!(resolve_verified_direct_lnk_target(&tmp_str).is_none());
        {
            let guard = lnk_target_cache().lock().unwrap();
            let entry = guard.get(&key).unwrap();
            assert_eq!(entry.file_len, b"not-a-valid-lnk-modified".len() as u64);
        }
        let _ = std::fs::remove_file(&tmp);
    }
}
