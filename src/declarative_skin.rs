//! Native Rust + Direct2D Declarative Skin Engine for AutumnDeck (`Custom → Online` & `.rmskin` / `.ini` Import).
//!
//! Renders real downloadable skins (`.ini` + PNGs + custom `.ttf`/`.otf` fonts) and compatible
//! minimalist Rainmeter `.rmskin` / `.ini` skins directly on the Windows desktop with full live
//! Scale, Opacity, Text Ink, Accent Color, Shadow, and Drag customization.
//!
//! Security & Microsoft Store guarantees:
//! - Pure-Rust zero-crate ZIP / `.rmskin` extractor (RFC 1951 Stored + DEFLATE) with zip-slip,
//!   file-count, and uncompressed-size caps.
//! - NEVER loads third-party `.dll` plugins, `.exe` binaries, Lua scripts, or arbitrary shell commands.
//! - Provides safe native Rust shims for `NowPlaying` / `WebNowPlaying`, `AudioLevel`, `PowerPlugin`,
//!   and `Weather` wired straight into AutumnDeck's existing live telemetry & media pipelines.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1Geometry, ID2D1LinearGradientBrush, ID2D1RadialGradientBrush,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_BRUSH_PROPERTIES,
    D2D1_CAP_STYLE_ROUND, D2D1_COMBINE_MODE, D2D1_COMBINE_MODE_EXCLUDE,
    D2D1_COMBINE_MODE_INTERSECT, D2D1_COMBINE_MODE_UNION, D2D1_COMBINE_MODE_XOR,
    D2D1_DASH_STYLE_CUSTOM, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_EXTEND_MODE_WRAP,
    D2D1_GAMMA_2_2, D2D1_LINE_JOIN_ROUND, D2D1_QUADRATIC_BEZIER_SEGMENT,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFactory5, IDWriteFontCollection, IDWriteFontSetBuilder1,
    IDWriteTextLayout1, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BLACK, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_EXTRA_BOLD,
    DWRITE_FONT_WEIGHT_EXTRA_LIGHT, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_WEIGHT_THIN,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_FAR,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{app_data_dir, UserSkinConfig};
use crate::desktop_widgets::rgba_u8;
use crate::rainmeter_skins::RainmeterLiveData;

const MAX_ZIP_FILES: usize = 384;
const MAX_ZIP_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const MAX_SINGLE_FILE_BYTES: usize = 6 * 1024 * 1024;
const MAX_INCLUDE_DEPTH: usize = 8;

pub fn user_skins_root_dir() -> PathBuf {
    app_data_dir().join("UserSkins")
}

pub fn user_skin_dir(skin_id: &str) -> Option<PathBuf> {
    if !is_safe_skin_id(skin_id) {
        return None;
    }
    Some(user_skins_root_dir().join(skin_id))
}

pub fn is_safe_skin_id(id: &str) -> bool {
    let n = id.len();
    n > 0
        && n <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn sanitize_skin_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(48));
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "imported-skin".to_string()
    } else {
        trimmed
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// =================================================================================================
// Declarative Skin AST & Compatibility Report
// =================================================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinCompatTier {
    Full,
    Partial,
    Limited,
}

#[derive(Clone, Debug, Default)]
pub struct SkinCompatReport {
    pub meters_loaded: usize,
    pub measures_loaded: usize,
    pub fonts_loaded: usize,
    pub skipped_items: Vec<String>,
}

impl SkinCompatReport {
    pub fn has_unsafe_skip(&self) -> bool {
        self.skipped_items.iter().any(|s| {
            let l = s.to_ascii_lowercase();
            l.starts_with("lua:")
                || l.starts_with("plugin:")
                || l.contains(".dll")
                || l.contains(".lua")
        })
    }

    pub fn tier(&self) -> SkinCompatTier {
        if self.skipped_items.is_empty() {
            return SkinCompatTier::Full;
        }
        let native_unsafe = self
            .skipped_items
            .iter()
            .filter(|s| {
                let l = s.to_ascii_lowercase();
                l.starts_with("lua:")
                    || l.starts_with("plugin:")
                    || l.contains(".dll")
                    || l.contains(".lua")
            })
            .count();
        if self.meters_loaded == 0
            || self.skipped_items.len() > self.meters_loaded
            || native_unsafe >= 3
        {
            SkinCompatTier::Limited
        } else {
            SkinCompatTier::Partial
        }
    }

    pub fn badge_label(&self) -> &'static str {
        match self.tier() {
            SkinCompatTier::Full => "Full ✓",
            SkinCompatTier::Partial => "Partial",
            SkinCompatTier::Limited => {
                if self.has_unsafe_skip() {
                    "Partial · Lua/DLL"
                } else {
                    "Partial"
                }
            }
        }
    }

    pub fn detail_note(&self) -> Option<String> {
        if self.skipped_items.is_empty() {
            return None;
        }
        let mut uniq: Vec<String> = Vec::new();
        for item in &self.skipped_items {
            if !uniq.iter().any(|u| u.eq_ignore_ascii_case(item)) {
                uniq.push(item.clone());
            }
        }
        if uniq.len() <= 3 {
            Some(format!("skips {}", uniq.join(", ")))
        } else {
            Some(format!(
                "skips {}, {} +{} more",
                uniq[0],
                uniq[1],
                uniq.len() - 2
            ))
        }
    }

    #[allow(dead_code)]
    pub fn summary(&self, name: &str) -> String {
        match self.detail_note() {
            None => format!("✓ Full support: {} ({} meters)", name, self.meters_loaded),
            Some(note) => format!("⚠ Partial: {} ({})", name, note),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinColorRole {
    Fixed(u8, u8, u8, u8),
    TextInk(u8),
    Accent(u8),
}

impl SkinColorRole {
    fn resolve(self, cfg: &UserSkinConfig, default_text: u32, default_accent: u32) -> (u8, u8, u8, f32) {
        let op = (cfg.opacity_pct.clamp(25, 100) as f32) / 100.0;
        match self {
            Self::Fixed(r, g, b, a) => (r, g, b, (a as f32 / 255.0) * op),
            Self::TextInk(a) => {
                let rgb = cfg.color_rgb.unwrap_or(default_text);
                (
                    ((rgb >> 16) & 0xFF) as u8,
                    ((rgb >> 8) & 0xFF) as u8,
                    (rgb & 0xFF) as u8,
                    (a as f32 / 255.0) * op,
                )
            }
            Self::Accent(a) => {
                let rgb = cfg.accent_rgb.unwrap_or(default_accent);
                (
                    ((rgb >> 16) & 0xFF) as u8,
                    ((rgb >> 8) & 0xFF) as u8,
                    (rgb & 0xFF) as u8,
                    (a as f32 / 255.0) * op,
                )
            }
        }
    }
}

/// Safe, strictly allowlisted interactive actions supported on imported Rainmeter skins.
/// Never executes arbitrary commands, scripts, or third-party executables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaAction {
    Prev,
    PlayPause,
    Next,
    OpenMyComputer,
    OpenRecycleBin,
    OpenSettings,
    OpenMusic,
    OpenDocuments,
    OpenDownloads,
    OpenBrowserChrome,
    OpenBrowserDefault,
    OpenWhatsApp,
    SystemSleep,
    SystemShutdown,
    SystemLock,
    SkinBangs,
    HoverOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SafeBang {
    ShowMeter(String),
    HideMeter(String),
    ToggleMeter(String),
    ShowMeterGroup(String),
    HideMeterGroup(String),
    ToggleMeterGroup(String),
    SetVariable(String, String),
    SetOptionText(String, String),
    SetOptionColor(String, SkinColorRole),
}

#[derive(Clone, Debug)]
pub enum MeasureCondition {
    Expr {
        cond_expr: String,
        true_bangs: Vec<SafeBang>,
        false_bangs: Vec<SafeBang>,
    },
    Above {
        threshold: f32,
        bangs: Vec<SafeBang>,
    },
    Below {
        threshold: f32,
        bangs: Vec<SafeBang>,
    },
    Equal {
        threshold: f32,
        bangs: Vec<SafeBang>,
    },
    Match {
        pattern: String,
        match_bangs: Vec<SafeBang>,
        not_match_bangs: Vec<SafeBang>,
    },
}

#[derive(Clone, Debug)]
pub struct GradientSpec {
    pub angle_deg: f32,
    pub stops: Vec<(SkinColorRole, f32)>,
}

#[derive(Clone, Debug)]
pub struct RadialGradSpec {
    pub center: Option<(f32, f32)>,
    pub origin_offset: (f32, f32),
    pub rx: Option<f32>,
    pub ry: Option<f32>,
    pub stops: Vec<(SkinColorRole, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombineOpKind {
    Union,
    Intersect,
    Exclude,
    Xor,
}

#[derive(Clone, Debug)]
pub enum MeasureKind {
    Time { format: String },
    Cpu,
    Memory { invert: bool },
    Battery,
    Uptime,
    FreeDiskSpace { drive: String, invert: bool },
    NetIn,
    NetOut,
    Calc {
        formula: String,
        min_val: f32,
        max_val: f32,
        explicit_range: bool,
    },
    StaticString { text: String },
    Weather { field: WeatherField },
    NowPlaying { field: NowPlayingField },
    AudioLevel { band_pos: Option<f32> },
    SysInfo { info_type: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherField {
    TempC,
    TempF,
    TempNumC,
    TempNumF,
    TempHighC,
    TempHighF,
    TempLowC,
    TempLowF,
    UnitC,
    UnitF,
    City,
    Condition,
    IconCode,
    WindKph,
    WindMph,
    Humidity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NowPlayingField {
    Title,
    Artist,
    Album,
    State,
    Progress,
    Position,
    Duration,
    Cover,
    Spin,
}

#[derive(Clone, Debug)]
pub struct SkinMeasure {
    pub name: String,
    pub kind: MeasureKind,
    pub substitute: Vec<(String, String)>,
    pub regexp_substitute: bool,
    pub disabled: bool,
    pub conditions: Vec<MeasureCondition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignH {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignV {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringCase {
    None,
    Upper,
    Lower,
    Proper,
}

#[derive(Clone, Copy, Debug)]
pub struct ShapeTransform {
    pub rotate_deg: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub anchor: Option<(f32, f32)>,
}

impl Default for ShapeTransform {
    fn default() -> Self {
        Self {
            rotate_deg: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            anchor: None,
        }
    }
}

impl ShapeTransform {
    fn is_identity(&self) -> bool {
        self.rotate_deg.abs() < 0.01
            && (self.scale_x - 1.0).abs() < 0.001
            && (self.scale_y - 1.0).abs() < 0.001
            && self.offset_x.abs() < 0.01
            && self.offset_y.abs() < 0.01
    }
}

#[derive(Clone, Debug)]
pub enum PathSeg {
    LineTo(f32, f32),
    QuadTo { x: f32, y: f32, cx: f32, cy: f32 },
    CubicTo { x: f32, y: f32, c1x: f32, c1y: f32, c2x: f32, c2y: f32 },
    ArcTo { x: f32, y: f32, rx: f32, ry: f32, rot_deg: f32, sweep_cw: bool, large_arc: bool },
}

#[derive(Clone, Debug)]
pub enum ShapePrimitive {
    Rectangle {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        ry: f32,
        fill: Option<SkinColorRole>,
        fill_grad: Option<GradientSpec>,
        fill_rad: Option<RadialGradSpec>,
        stroke: Option<SkinColorRole>,
        stroke_w: f32,
        stroke_dashes: Vec<f32>,
        transform: Option<ShapeTransform>,
    },
    DynamicRect {
        x_expr: String,
        y_expr: String,
        w_expr: String,
        h_expr: String,
        rx_expr: String,
        ry_expr: String,
        fill: Option<SkinColorRole>,
        stroke: Option<SkinColorRole>,
        stroke_w: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill: Option<SkinColorRole>,
        fill_grad: Option<GradientSpec>,
        fill_rad: Option<RadialGradSpec>,
        stroke: Option<SkinColorRole>,
        stroke_w: f32,
        stroke_dashes: Vec<f32>,
        transform: Option<ShapeTransform>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke: SkinColorRole,
        stroke_w: f32,
        stroke_dashes: Vec<f32>,
        transform: Option<ShapeTransform>,
    },
    Arc {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        rx: f32,
        ry: f32,
        rot_deg: f32,
        sweep_cw: bool,
        large_arc: bool,
        stroke: SkinColorRole,
        stroke_w: f32,
        stroke_dashes: Vec<f32>,
        transform: Option<ShapeTransform>,
    },
    Path {
        start: (f32, f32),
        segments: Vec<PathSeg>,
        closed: bool,
        fill: Option<SkinColorRole>,
        fill_grad: Option<GradientSpec>,
        fill_rad: Option<RadialGradSpec>,
        stroke: Option<SkinColorRole>,
        stroke_w: f32,
        stroke_dashes: Vec<f32>,
        transform: Option<ShapeTransform>,
    },
    Combine {
        base_idx: usize,
        ops: Vec<(CombineOpKind, usize)>,
        fill: Option<SkinColorRole>,
        fill_grad: Option<GradientSpec>,
        fill_rad: Option<RadialGradSpec>,
        stroke: Option<SkinColorRole>,
        stroke_w: f32,
        stroke_dashes: Vec<f32>,
        transform: Option<ShapeTransform>,
    },
}

#[derive(Clone, Debug)]
pub enum MeterKind {
    String {
        text: String,
        raw_text: Option<String>,
        measure_names: Vec<String>,
        font_face: String,
        font_size: f32,
        font_weight: u16,
        explicit_weight: bool,
        italic: bool,
        color: SkinColorRole,
        align_h: AlignH,
        align_v: AlignV,
        case_mode: StringCase,
        clip_wrap: bool,
        explicit_w: bool,
        prefix: String,
        postfix: String,
        solid_bg: Option<SkinColorRole>,
        padding: (f32, f32, f32, f32),
        corner_radius: f32,
        percentual: bool,
        auto_scale: bool,
        num_decimals: Option<usize>,
        string_effect: u8,
        effect_color: Option<SkinColorRole>,
        angle_rad: f32,
        char_spacing: f32,
        inline_grad: Option<GradientSpec>,
        inline_color_pats: Vec<(String, SkinColorRole)>,
    },
    Image {
        image_path: Option<PathBuf>,
        image_dir: Option<PathBuf>,
        image_template: Option<String>,
        measure_name: Option<String>,
        alpha: u8,
        corner_radius: f32,
        solid_bg: Option<SkinColorRole>,
        tint: Option<SkinColorRole>,
        crop: Option<(f32, f32, f32, f32, u8)>,
        preserve_aspect: u8,
        tile: bool,
        rotate_deg: f32,
    },
    Shape {
        shapes: Vec<ShapePrimitive>,
        consumed_by_combine: Vec<usize>,
    },
    Bar {
        measure_name: String,
        vertical: bool,
        bar_color: SkinColorRole,
        bg_color: Option<SkinColorRole>,
        corner_radius: f32,
    },
    Roundline {
        measure_name: String,
        start_angle: f32,
        rotation_angle: f32,
        line_length: f32,
        line_start: f32,
        line_width: f32,
        line_color: SkinColorRole,
        bg_color: Option<SkinColorRole>,
        solid: bool,
        value_remainder: f32,
        center_anchored: bool,
    },
    Rotator {
        measure_name: String,
        image_path: Option<PathBuf>,
        start_angle: f32,
        rotation_angle: f32,
        line_color: SkinColorRole,
    },
    LineGraph {
        measure_names: Vec<String>,
        line_colors: Vec<SkinColorRole>,
        line_width: f32,
        bg_color: Option<SkinColorRole>,
        flip: bool,
    },
    Histogram {
        primary_measure: String,
        secondary_measure: Option<String>,
        primary_color: SkinColorRole,
        secondary_color: SkinColorRole,
        bg_color: Option<SkinColorRole>,
        flip: bool,
    },
    Bitmap {
        measure_name: String,
        image_path: Option<PathBuf>,
        frames: u32,
        extend: bool,
        digits: u32,
        zero_frame: bool,
        align_h: AlignH,
        separation: f32,
        alpha: u8,
        tint: Option<SkinColorRole>,
    },
    Button {
        image_path: Option<PathBuf>,
        alpha: u8,
        tint: Option<SkinColorRole>,
    },
}

#[derive(Clone, Debug)]
pub struct SkinMeter {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub x_expr: Option<String>,
    pub y_expr: Option<String>,
    pub w: f32,
    pub h: f32,
    pub hidden: bool,
    pub action: Option<MediaAction>,
    pub click_bangs: Vec<SafeBang>,
    pub hover_show: Vec<String>,
    pub hover_hide: Vec<String>,
    pub groups: Vec<String>,
    pub container: Option<String>,
    pub is_container_mask: bool,
    pub kind: MeterKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SkinOptionKind {
    Toggle,
    /// `(display_label, raw_var_value)` pairs
    Select(Vec<(String, String)>),
    Slider { min: f32, max: f32, step: f32 },
    Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkinOptionDef {
    pub key: String,
    pub label: String,
    pub kind: SkinOptionKind,
    pub default_val: String,
}

#[derive(Clone, Debug)]
pub struct ParsedSkin {
    pub id: String,
    pub name: String,
    pub author: String,
    #[allow(dead_code)]
    pub description: String,
    #[allow(dead_code)]
    pub root_dir: PathBuf,
    #[allow(dead_code)]
    pub ini_path: PathBuf,
    pub width: f32,
    pub height: f32,
    pub origin_offset_x: f32,
    pub origin_offset_y: f32,
    pub default_text_rgb: u32,
    pub default_accent_rgb: u32,
    pub font_files: Vec<PathBuf>,
    pub hover_groups: Vec<String>,
    pub base_vars: HashMap<String, String>,
    pub options: Vec<SkinOptionDef>,
    pub measures: Vec<SkinMeasure>,
    pub meters: Vec<SkinMeter>,
    pub uses_audio: bool,
    pub uses_media: bool,
    pub uses_cover: bool,
    pub uses_telemetry: bool,
    pub has_continuous_motion: bool,
    pub compat: SkinCompatReport,
}

// =================================================================================================
// Rainmeter-Compatible `.ini` Parser & Expression Evaluator
// =================================================================================================

#[derive(Clone, Debug)]
struct RawSection {
    name: String,
    kv: Vec<(String, String)>,
}

fn parse_raw_ini_sections(text: &str) -> Vec<RawSection> {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut sections: Vec<RawSection> = Vec::new();
    let mut cur_idx: Option<usize> = None;

    for raw in cleaned.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 3 {
            let name = line[1..line.len() - 1].trim().to_string();
            if let Some(pos) = sections
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(&name))
            {
                cur_idx = Some(pos);
            } else {
                sections.push(RawSection {
                    name,
                    kv: Vec::new(),
                });
                cur_idx = Some(sections.len() - 1);
            }
            continue;
        }
        if let Some(ci) = cur_idx {
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_string();
                let val = v.trim().to_string();
                if let Some(existing) = sections[ci]
                    .kv
                    .iter_mut()
                    .find(|(ek, _)| ek.eq_ignore_ascii_case(&key))
                {
                    existing.1 = val;
                } else {
                    sections[ci].kv.push((key, val));
                }
            }
        }
    }
    sections
}

fn find_resources_dir(skin_dir: &Path, ini_dir: &Path) -> PathBuf {
    let mut cur = Some(ini_dir);
    for _ in 0..4 {
        if let Some(d) = cur {
            let cand = d.join("@Resources");
            if cand.is_dir() {
                return cand;
            }
            if d == skin_dir {
                break;
            }
            cur = d.parent();
        }
    }
    skin_dir.join("@Resources")
}

fn read_ini_text_any_encoding(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if let Ok(s) = String::from_utf8(bytes.clone()) {
        Ok(s)
    } else {
        Ok(bytes.iter().map(|&b| b as char).collect())
    }
}

fn unquote_rainmeter(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 6 && t.starts_with("\"\"\"") && t.ends_with("\"\"\"") {
        t[3..t.len() - 3].to_string()
    } else if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut in_quote = false;
    for ch in s.chars() {
        match ch {
            '"' => {
                in_quote = !in_quote;
                cur.push(ch);
            }
            '(' if !in_quote => {
                paren += 1;
                cur.push(ch);
            }
            ')' if !in_quote => {
                paren = (paren - 1).max(0);
                cur.push(ch);
            }
            '[' if !in_quote => {
                bracket += 1;
                cur.push(ch);
            }
            ']' if !in_quote => {
                bracket = (bracket - 1).max(0);
                cur.push(ch);
            }
            ',' if !in_quote && paren == 0 && bracket == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

fn parse_substitute_pairs(sub_str: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut parts = Vec::new();
    for ch in sub_str.chars() {
        if ch == '"' {
            in_q = !in_q;
            cur.push(ch);
        } else if ch == ',' && !in_q {
            parts.push(cur.clone());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    for pair in parts {
        // Split on the first ':' that is outside quotes
        let mut q = false;
        let mut split_at = None;
        for (i, ch) in pair.char_indices() {
            if ch == '"' {
                q = !q;
            } else if ch == ':' && !q {
                split_at = Some(i);
                break;
            }
        }
        if let Some(idx) = split_at {
            let a = unquote_rainmeter(&pair[..idx]);
            let b = unquote_rainmeter(&pair[idx + 1..]);
            out.push((a, b));
        }
    }
    out
}

fn merge_section_into(out: &mut Vec<RawSection>, sec: RawSection) {
    if let Some(existing) = out
        .iter_mut()
        .find(|s| s.name.eq_ignore_ascii_case(&sec.name))
    {
        for (k, v) in sec.kv {
            if let Some(ek) = existing
                .kv
                .iter_mut()
                .find(|(ek, _)| ek.eq_ignore_ascii_case(&k))
            {
                ek.1 = v;
            } else {
                existing.kv.push((k, v));
            }
        }
    } else {
        out.push(sec);
    }
}

fn load_sections_with_includes(
    ini_path: &Path,
    skin_root: &Path,
    resources_dir: &Path,
    depth: usize,
    vars: &mut HashMap<String, String>,
    out: &mut Vec<RawSection>,
) -> Result<(), String> {
    if depth > MAX_INCLUDE_DEPTH {
        return Ok(());
    }
    let text = read_ini_text_any_encoding(ini_path)?;
    let local = parse_raw_ini_sections(&text);
    let ini_dir = ini_path.parent().unwrap_or(skin_root);

    // Seed any [Variables] from this file before expanding subsequent @Include lines in this file
    // while letting included files override earlier defaults and local keys win afterward.
    let mut local_vars: Vec<(String, String)> = Vec::new();
    for sec in &local {
        if sec.name.eq_ignore_ascii_case("variables") {
            for (k, v) in &sec.kv {
                if !k.starts_with('@') {
                    let lk = k.to_ascii_lowercase();
                    vars.entry(lk.clone()).or_insert_with(|| v.clone());
                    local_vars.push((lk, v.clone()));
                }
            }
        }
    }

    // Load @Include* entries in exact declaration order, expanding variables freshly after each include
    let mut local_includes: Vec<String> = Vec::new();
    for sec in &local {
        for (k, v) in &sec.kv {
            if k.to_ascii_lowercase().starts_with("@include") && !v.trim().is_empty() {
                local_includes.push(v.clone());
            }
        }
    }

    let prev_cur_path = vars.get("currentpath").cloned();
    vars.insert(
        "currentpath".to_string(),
        format!("{}\\", ini_dir.to_string_lossy()),
    );

    for raw_inc in local_includes {
        let exp = unquote_rainmeter(&expand_vars(&raw_inc, vars));
        let rel = exp
            .replace("#@#", &format!("{}\\", resources_dir.to_string_lossy()))
            .replace("#CURRENTPATH#", &format!("{}\\", ini_dir.to_string_lossy()))
            .replace("#currentpath#", &format!("{}\\", ini_dir.to_string_lossy()))
            .replace('/', "\\");
        let cand = if Path::new(&rel).is_absolute() {
            PathBuf::from(&rel)
        } else {
            let p1 = ini_dir.join(&rel);
            if p1.is_file() {
                p1
            } else {
                resources_dir.join(&rel)
            }
        };
        if let (Ok(canon_root), Ok(canon_cand)) =
            (fs::canonicalize(skin_root), fs::canonicalize(&cand))
        {
            if canon_cand.starts_with(&canon_root) && canon_cand.is_file() {
                let _ = load_sections_with_includes(
                    &canon_cand,
                    skin_root,
                    resources_dir,
                    depth + 1,
                    vars,
                    out,
                );
            }
        }
    }

    if let Some(prev) = prev_cur_path {
        vars.insert("currentpath".to_string(), prev);
    }

    // Apply this file's own [Variables] on top of included files (Rainmeter precedence)
    for (lk, v) in local_vars {
        vars.insert(lk, v);
    }
    for sec in local {
        merge_section_into(out, sec);
    }
    Ok(())
}

fn resolve_meter_section(
    sec: &RawSection,
    all_sections: &[RawSection],
    vars: &HashMap<String, String>,
) -> RawSection {
    fn collect_style_kv(
        style_name: &str,
        all_sections: &[RawSection],
        vars: &HashMap<String, String>,
        depth: usize,
        merged: &mut Vec<(String, String)>,
    ) {
        if depth > 4 || style_name.is_empty() {
            return;
        }
        let Some(st_sec) = all_sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(style_name))
        else {
            return;
        };
        if let Some(parent_styles) = sec_get(st_sec, "MeterStyle", vars) {
            for p in parent_styles.split('|') {
                collect_style_kv(p.trim(), all_sections, vars, depth + 1, merged);
            }
        }
        for (k, v) in &st_sec.kv {
            if k.eq_ignore_ascii_case("meterstyle") || k.eq_ignore_ascii_case("meter") {
                continue;
            }
            if let Some(ex) = merged.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(k)) {
                ex.1 = v.clone();
            } else {
                merged.push((k.clone(), v.clone()));
            }
        }
    }

    let Some(ms_val) = sec_get(sec, "MeterStyle", vars) else {
        return sec.clone();
    };
    let mut merged: Vec<(String, String)> = Vec::new();
    for st in ms_val.split('|') {
        collect_style_kv(st.trim(), all_sections, vars, 0, &mut merged);
    }
    for (k, v) in &sec.kv {
        if let Some(ex) = merged.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(k)) {
            ex.1 = v.clone();
        } else {
            merged.push((k.clone(), v.clone()));
        }
    }
    RawSection {
        name: sec.name.clone(),
        kv: merged,
    }
}

fn expand_vars(input: &str, vars: &HashMap<String, String>) -> String {
    let mut cur = input.to_string();
    for _ in 0..6 {
        if !cur.contains('#') {
            break;
        }
        let mut next = String::with_capacity(cur.len());
        let bytes = cur.as_bytes();
        let mut i = 0;
        let mut replaced_any = false;
        while i < bytes.len() {
            if bytes[i] == b'#' {
                if let Some(rel_end) = cur[i + 1..].find('#') {
                    let raw_key = &cur[i + 1..i + 1 + rel_end];
                    let key = raw_key
                        .strip_prefix('*')
                        .and_then(|s| s.strip_suffix('*'))
                        .unwrap_or(raw_key);
                    if !key.is_empty() && key.len() <= 64 {
                        let low = key.to_ascii_lowercase();
                        if let Some(val) = vars.get(&low) {
                            next.push_str(val);
                            i += rel_end + 2;
                            replaced_any = true;
                            continue;
                        }
                    }
                }
            }
            let ch = cur[i..].chars().next().unwrap_or(' ');
            next.push(ch);
            i += ch.len_utf8();
        }
        cur = next;
        if !replaced_any {
            break;
        }
    }
    cur
}

fn sec_get(sec: &RawSection, key: &str, vars: &HashMap<String, String>) -> Option<String> {
    sec.kv
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| expand_vars(v, vars))
}

fn sec_get_raw<'a>(sec: &'a RawSection, key: &str) -> Option<&'a str> {
    sec.kv
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn parse_bool_str(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Parses Rainmeter colors (`R,G,B`, `R,G,B,A`, `RRGGBB`, `RRGGBBAA`, `#RRGGBB`) plus role tags
/// (`#TextColor#` / `#AccentColor#` with optional `,alpha`) so live Theme Ink & Accent overrides work.
fn parse_color_role(raw_unexpanded: &str, vars: &HashMap<String, String>) -> Option<SkinColorRole> {
    let raw_t = raw_unexpanded.trim();
    let low_raw = raw_t.to_ascii_lowercase();
    let var_alpha = |vname: &str| -> u8 {
        if let Some(v) = vars.get(vname) {
            let exp = expand_vars(v, vars);
            let parts: Vec<&str> = exp.split(',').collect();
            if parts.len() >= 4 {
                return eval_simple_f32(parts[3]).clamp(0.0, 255.0) as u8;
            }
        }
        255
    };
    for tv in [
        "#textcolor#",
        "#color#",
        "#color1#",
        "#color_opaque#",
        "#fontcolor#",
        "#font_color#",
        "#dkcolor#",
        "#dktextcolor#",
        "#cdatefontcolor#",
        "#mfontcolor#",
        "#bcolor#",
        "#cdayfontcolor#",
    ] {
        if low_raw.starts_with(tv) {
            let key = &tv[1..tv.len() - 1];
            let alpha = raw_t
                .split(',')
                .nth(1)
                .and_then(|a| a.trim().parse::<u8>().ok())
                .unwrap_or_else(|| var_alpha(key));
            return Some(SkinColorRole::TextInk(alpha));
        }
    }
    for av in [
        "#accentcolor#",
        "#color2#",
        "#highlight#",
        "#color_over#",
        "#barcolor#",
        "#themecolor#",
        "#ctimefontcolor#",
    ] {
        if low_raw.starts_with(av) {
            let key = &av[1..av.len() - 1];
            let alpha = raw_t
                .split(',')
                .nth(1)
                .and_then(|a| a.trim().parse::<u8>().ok())
                .unwrap_or_else(|| var_alpha(key));
            return Some(SkinColorRole::Accent(alpha));
        }
    }
    // Recover from common skin author typos omitting `#...#` around a color variable (e.g. `FontColor=MFontColor`)
    if !raw_t.contains(',') && !raw_t.contains('#') && vars.contains_key(&low_raw) {
        let wrapped = format!("#{}#", low_raw);
        return parse_color_role(&wrapped, vars);
    }

    let expanded = expand_vars(raw_t, vars);
    let s = expanded.trim();
    if s.is_empty() {
        return None;
    }
    if s.contains(',') {
        let parts: Vec<&str> = s.split(',').collect();
        if parts.len() >= 3 {
            let r = eval_simple_f32(parts[0]).clamp(0.0, 255.0) as u8;
            let g = eval_simple_f32(parts[1]).clamp(0.0, 255.0) as u8;
            let b = eval_simple_f32(parts[2]).clamp(0.0, 255.0) as u8;
            let a = parts
                .get(3)
                .map(|v| eval_simple_f32(v).clamp(0.0, 255.0) as u8)
                .unwrap_or(255);
            return Some(SkinColorRole::Fixed(r, g, b, a));
        }
    }
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .or_else(|| s.strip_prefix('#'))
        .unwrap_or(s);
    if hex.len() == 6 {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            return Some(SkinColorRole::Fixed(
                ((v >> 16) & 0xFF) as u8,
                ((v >> 8) & 0xFF) as u8,
                (v & 0xFF) as u8,
                255,
            ));
        }
    } else if hex.len() == 8 {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            return Some(SkinColorRole::Fixed(
                ((v >> 24) & 0xFF) as u8,
                ((v >> 16) & 0xFF) as u8,
                ((v >> 8) & 0xFF) as u8,
                (v & 0xFF) as u8,
            ));
        }
    }
    None
}

fn parse_rgb_u32(s: &str) -> Option<u32> {
    let vars = HashMap::new();
    match parse_color_role(s, &vars)? {
        SkinColorRole::Fixed(r, g, b, _) => Some(((r as u32) << 16) | ((g as u32) << 8) | (b as u32)),
        _ => None,
    }
}

/// Recursive-descent Rainmeter expression evaluator supporting `+ - * / %`, comparisons
/// (`< <= > >= = == != <>`), boolean (`&& || !`), ternary (`cond ? a : b`), `[Measure]`,
/// bare identifiers, and standard Rainmeter math functions.
pub fn eval_math_expr(expr: &str, lookup: &dyn Fn(&str) -> f32) -> f32 {
    struct Eval<'a, 'b> {
        s: &'a [u8],
        p: usize,
        lookup: &'b dyn Fn(&str) -> f32,
    }
    impl<'a, 'b> Eval<'a, 'b> {
        fn ws(&mut self) {
            while self.p < self.s.len() && self.s[self.p].is_ascii_whitespace() {
                self.p += 1;
            }
        }
        fn peek(&mut self) -> Option<u8> {
            self.ws();
            self.s.get(self.p).copied()
        }
        fn peek2(&mut self) -> (Option<u8>, Option<u8>) {
            self.ws();
            (self.s.get(self.p).copied(), self.s.get(self.p + 1).copied())
        }
        fn parse_ternary(&mut self) -> f32 {
            let cond = self.parse_or();
            if self.peek() == Some(b'?') {
                self.p += 1;
                let t_val = self.parse_ternary();
                let f_val = if self.peek() == Some(b':') {
                    self.p += 1;
                    self.parse_ternary()
                } else {
                    0.0
                };
                if cond.abs() > 1e-6 { t_val } else { f_val }
            } else {
                cond
            }
        }
        fn parse_or(&mut self) -> f32 {
            let mut v = self.parse_and();
            loop {
                if self.peek2() == (Some(b'|'), Some(b'|')) {
                    self.p += 2;
                    let r = self.parse_and();
                    v = if v.abs() > 1e-6 || r.abs() > 1e-6 { 1.0 } else { 0.0 };
                } else {
                    break;
                }
            }
            v
        }
        fn parse_and(&mut self) -> f32 {
            let mut v = self.parse_cmp();
            loop {
                if self.peek2() == (Some(b'&'), Some(b'&')) {
                    self.p += 2;
                    let r = self.parse_cmp();
                    v = if v.abs() > 1e-6 && r.abs() > 1e-6 { 1.0 } else { 0.0 };
                } else {
                    break;
                }
            }
            v
        }
        fn parse_cmp(&mut self) -> f32 {
            let mut v = self.parse_add();
            loop {
                match self.peek2() {
                    (Some(b'<'), Some(b'=')) => {
                        self.p += 2;
                        let r = self.parse_add();
                        v = if v <= r + 1e-5 { 1.0 } else { 0.0 };
                    }
                    (Some(b'>'), Some(b'=')) => {
                        self.p += 2;
                        let r = self.parse_add();
                        v = if v + 1e-5 >= r { 1.0 } else { 0.0 };
                    }
                    (Some(b'<'), Some(b'>')) | (Some(b'!'), Some(b'=')) => {
                        self.p += 2;
                        let r = self.parse_add();
                        v = if (v - r).abs() > 1e-5 { 1.0 } else { 0.0 };
                    }
                    (Some(b'='), Some(b'=')) => {
                        self.p += 2;
                        let r = self.parse_add();
                        v = if (v - r).abs() <= 1e-5 { 1.0 } else { 0.0 };
                    }
                    (Some(b'='), _) => {
                        self.p += 1;
                        let r = self.parse_add();
                        v = if (v - r).abs() <= 1e-5 { 1.0 } else { 0.0 };
                    }
                    (Some(b'<'), _) => {
                        self.p += 1;
                        let r = self.parse_add();
                        v = if v < r { 1.0 } else { 0.0 };
                    }
                    (Some(b'>'), _) => {
                        self.p += 1;
                        let r = self.parse_add();
                        v = if v > r { 1.0 } else { 0.0 };
                    }
                    _ => break,
                }
            }
            v
        }
        fn parse_add(&mut self) -> f32 {
            let mut v = self.parse_mul();
            loop {
                match self.peek() {
                    Some(b'+') => {
                        self.p += 1;
                        v += self.parse_mul();
                    }
                    Some(b'-') => {
                        self.p += 1;
                        v -= self.parse_mul();
                    }
                    _ => break,
                }
            }
            v
        }
        fn parse_mul(&mut self) -> f32 {
            let mut v = self.parse_unary();
            loop {
                match self.peek() {
                    Some(b'*') => {
                        self.p += 1;
                        v *= self.parse_unary();
                    }
                    Some(b'/') => {
                        self.p += 1;
                        let d = self.parse_unary();
                        v = if d.abs() > 1e-6 { v / d } else { 0.0 };
                    }
                    Some(b'%') => {
                        self.p += 1;
                        let d = self.parse_unary();
                        v = if d.abs() > 1e-6 { v % d } else { 0.0 };
                    }
                    _ => break,
                }
            }
            v
        }
        fn parse_unary(&mut self) -> f32 {
            match self.peek() {
                Some(b'-') => {
                    self.p += 1;
                    -self.parse_unary()
                }
                Some(b'+') => {
                    self.p += 1;
                    self.parse_unary()
                }
                Some(b'!') => {
                    self.p += 1;
                    let v = self.parse_unary();
                    if v.abs() <= 1e-6 { 1.0 } else { 0.0 }
                }
                _ => self.parse_atom(),
            }
        }
        fn parse_atom(&mut self) -> f32 {
            self.ws();
            if self.p >= self.s.len() {
                return 0.0;
            }
            if self.s[self.p] == b'(' {
                self.p += 1;
                let v = self.parse_ternary();
                if self.peek() == Some(b')') {
                    self.p += 1;
                }
                return v;
            }
            if self.s[self.p] == b'[' {
                self.p += 1;
                let start = self.p;
                while self.p < self.s.len() && self.s[self.p] != b']' {
                    self.p += 1;
                }
                let name = std::str::from_utf8(&self.s[start..self.p]).unwrap_or("");
                if self.p < self.s.len() && self.s[self.p] == b']' {
                    self.p += 1;
                }
                let clean = name.trim().trim_start_matches('&').to_ascii_lowercase();
                return (self.lookup)(&clean);
            }
            if self.s[self.p].is_ascii_digit() || self.s[self.p] == b'.' {
                let start = self.p;
                while self.p < self.s.len()
                    && (self.s[self.p].is_ascii_digit() || self.s[self.p] == b'.')
                {
                    self.p += 1;
                }
                return std::str::from_utf8(&self.s[start..self.p])
                    .ok()
                    .and_then(|x| x.parse::<f32>().ok())
                    .unwrap_or(0.0);
            }
            if self.s[self.p].is_ascii_alphabetic() || self.s[self.p] == b'_' {
                let start = self.p;
                while self.p < self.s.len()
                    && (self.s[self.p].is_ascii_alphanumeric() || self.s[self.p] == b'_')
                {
                    self.p += 1;
                }
                let ident = std::str::from_utf8(&self.s[start..self.p])
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if self.peek() == Some(b'(') {
                    self.p += 1;
                    let mut args = Vec::new();
                    if self.peek() != Some(b')') {
                        loop {
                            args.push(self.parse_ternary());
                            if self.peek() == Some(b',') {
                                self.p += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if self.peek() == Some(b')') {
                        self.p += 1;
                    }
                    let a0 = args.first().copied().unwrap_or(0.0);
                    let a1 = args.get(1).copied().unwrap_or(0.0);
                    let a2 = args.get(2).copied().unwrap_or(1.0);
                    return match ident.as_str() {
                        "sin" => a0.sin(),
                        "cos" => a0.cos(),
                        "tan" => a0.tan(),
                        "abs" => a0.abs(),
                        "round" => a0.round(),
                        "floor" => a0.floor(),
                        "ceil" => a0.ceil(),
                        "trunc" => a0.trunc(),
                        "frac" => a0.fract(),
                        "sqrt" => a0.max(0.0).sqrt(),
                        "min" => a0.min(a1),
                        "max" => a0.max(a1),
                        "clamp" => {
                if a0.is_finite() && a1.is_finite() && a2.is_finite() {
                    let (lo, hi) = if a1 <= a2 { (a1, a2) } else { (a2, a1) };
                    a0.clamp(lo, hi)
                } else {
                    0.0
                }
            }
                        "pow" => a0.powf(a1),
                        "exp" => a0.exp(),
                        "log" => a0.max(1e-6).ln(),
                        "rad" => a0.to_radians(),
                        "deg" => a0.to_degrees(),
                        _ => a0,
                    };
                }
                return match ident.as_str() {
                    "pi" => PI,
                    "tau" => TAU,
                    _ => (self.lookup)(&ident),
                };
            }
            0.0
        }
    }
    let mut e = Eval {
        s: expr.as_bytes(),
        p: 0,
        lookup,
    };
    let val = e.parse_ternary();
    if val.is_finite() {
        val
    } else {
        0.0
    }
}

fn eval_simple_f32(s: &str) -> f32 {
    eval_math_expr(s.trim(), &|_| 0.0)
}

fn parse_coord(raw: &str, prev_pos: f32, prev_end: f32) -> f32 {
    let t = raw.trim();
    if t.is_empty() {
        return 0.0;
    }
    if let Some(sub) = t.strip_suffix('r') {
        prev_pos + eval_simple_f32(sub)
    } else if let Some(sub) = t.strip_suffix('R') {
        prev_end + eval_simple_f32(sub)
    } else {
        eval_simple_f32(t)
    }
}

fn parse_media_action(raw: &str) -> Option<MediaAction> {
    let low = unquote_rainmeter(raw).to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    if low.contains("playpause") || (low.contains("commandmeasure") && low.contains("play")) {
        Some(MediaAction::PlayPause)
    } else if low.contains("commandmeasure") && low.contains("next") {
        Some(MediaAction::Next)
    } else if low.contains("commandmeasure") && (low.contains("previous") || low.contains("prev")) {
        Some(MediaAction::Prev)
    } else if low.contains("20d04fe0-3aea-1069-a2d8-08002b30309d")
        || low.contains("mycomputer")
        || low.contains("my computer")
        || low.contains("explorer.exe")
        || low.starts_with("explorer ")
        || low == "explorer"
    {
        Some(MediaAction::OpenMyComputer)
    } else if low.contains("recyclebin") || low.contains("645ff040-5081-101b-9f08-00aa002f954e") {
        Some(MediaAction::OpenRecycleBin)
    } else if low.contains("ms-settings:") {
        Some(MediaAction::OpenSettings)
    } else if low.contains("setsuspendstate") {
        Some(MediaAction::SystemSleep)
    } else if low.contains("shutdown.exe") || low.contains("shutdown /s") || low.contains("shutdown -s") {
        Some(MediaAction::SystemShutdown)
    } else if low.contains("lockworkstation") {
        Some(MediaAction::SystemLock)
    } else if low.contains("chrome.exe")
        || low.contains("google chrome")
        || low.contains("\\chrome")
        || low.contains("/chrome")
        || low.contains("chrome]")
        || low.ends_with("chrome")
    {
        Some(MediaAction::OpenBrowserChrome)
    } else if low.contains("msedge")
        || low.contains("firefox")
        || low.contains("brave")
        || low.contains("opera")
    {
        Some(MediaAction::OpenBrowserDefault)
    } else if low.contains("whatsapp") {
        Some(MediaAction::OpenWhatsApp)
    } else if low.contains("\\music")
        || low.contains("/music")
        || low.contains("youtube music")
        || low.contains("spotify")
        || low.ends_with("music")
    {
        Some(MediaAction::OpenMusic)
    } else if low.contains("documents") || low.contains("mydocuments") {
        Some(MediaAction::OpenDocuments)
    } else if low.contains("downloads") {
        Some(MediaAction::OpenDownloads)
    } else if low.contains("next") && !low.contains("http") && !low.contains("activateconfig") {
        Some(MediaAction::Next)
    } else if (low.contains("previous") || low.contains("prev"))
        && !low.contains("http")
        && !low.contains("activateconfig")
    {
        Some(MediaAction::Prev)
    } else {
        None
    }
}

fn parse_gradient_spec(raw_spec: &str, vars: &HashMap<String, String>) -> Option<GradientSpec> {
    let parts: Vec<&str> = raw_spec.split('|').map(|p| p.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    let angle_deg = eval_simple_f32(&expand_vars(parts[0], vars));
    let mut stops = Vec::new();
    for seg in parts.iter().skip(1) {
        let (col_part, pos_part) = if let Some((c, p)) = seg.split_once(';') {
            (c.trim(), Some(p.trim()))
        } else {
            (seg.trim(), None)
        };
        if let Some(role) = parse_color_role(col_part, vars) {
            let pos = pos_part
                .map(|p| eval_simple_f32(&expand_vars(p, vars)).clamp(0.0, 1.0))
                .unwrap_or(if stops.is_empty() { 0.0 } else { 1.0 });
            stops.push((role, pos));
        }
    }
    if stops.len() >= 2 {
        Some(GradientSpec { angle_deg, stops })
    } else {
        None
    }
}

fn parse_hover_meter_actions(action: &str) -> (Vec<String>, Vec<String>) {
    let mut show = Vec::new();
    let mut hide = Vec::new();
    let low = action.to_ascii_lowercase();
    for (kw, dst) in [("!showmeter ", &mut show), ("!hidemeter ", &mut hide)] {
        let mut rest = low.as_str();
        while let Some(pos) = rest.find(kw) {
            let after = &rest[pos + kw.len()..];
            let end = after.find(']').unwrap_or(after.len());
            let name = after[..end].trim().trim_matches('"').trim();
            if !name.is_empty() && !dst.iter().any(|x| x == name) {
                dst.push(name.to_string());
            }
            rest = &after[end..];
        }
    }
    (show, hide)
}

fn parse_shape_path_def(raw: &str, vars: &HashMap<String, String>) -> Option<((f32, f32), Vec<PathSeg>, bool)> {
    let parts: Vec<&str> = raw.split('|').map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    let start_exp = expand_vars(parts.first()?, vars);
    let s_nums: Vec<f32> = split_top_level_commas(&start_exp)
        .iter()
        .map(|a| eval_simple_f32(a))
        .collect();
    if s_nums.len() < 2 {
        return None;
    }
    let start = (s_nums[0], s_nums[1]);
    let mut segments = Vec::new();
    let mut closed = false;
    for seg in parts.iter().skip(1) {
        let exp = expand_vars(seg, vars);
        let Some((cmd, args)) = exp.trim().split_once(char::is_whitespace) else {
            if exp.trim().eq_ignore_ascii_case("closepath") {
                closed = true;
            }
            continue;
        };
        let nums: Vec<f32> = split_top_level_commas(args)
            .iter()
            .map(|a| eval_simple_f32(a))
            .collect();
        match cmd.to_ascii_lowercase().as_str() {
            "lineto" if nums.len() >= 2 => {
                segments.push(PathSeg::LineTo(nums[0], nums[1]));
            }
            "curveto" if nums.len() >= 6 => {
                segments.push(PathSeg::CubicTo {
                    x: nums[0],
                    y: nums[1],
                    c1x: nums[2],
                    c1y: nums[3],
                    c2x: nums[4],
                    c2y: nums[5],
                });
            }
            "curveto" if nums.len() >= 4 => {
                segments.push(PathSeg::QuadTo {
                    x: nums[0],
                    y: nums[1],
                    cx: nums[2],
                    cy: nums[3],
                });
            }
            "arcto" if nums.len() >= 2 => {
                let rx = nums.get(2).copied().unwrap_or(20.0).abs().max(1.0);
                let ry = nums.get(3).copied().unwrap_or(rx).abs().max(1.0);
                let rot_deg = nums.get(4).copied().unwrap_or(0.0);
                let sweep_cw = nums.get(5).copied().unwrap_or(0.0) < 0.5;
                let large_arc = nums.get(6).copied().unwrap_or(0.0) >= 0.5;
                segments.push(PathSeg::ArcTo {
                    x: nums[0],
                    y: nums[1],
                    rx,
                    ry,
                    rot_deg,
                    sweep_cw,
                    large_arc,
                });
            }
            "closepath" => {
                closed = nums.first().copied().unwrap_or(1.0) >= 0.5;
            }
            _ => {}
        }
    }
    if segments.is_empty() {
        None
    } else {
        Some((start, segments, closed))
    }
}

fn parse_radial_gradient_spec(raw_spec: &str, vars: &HashMap<String, String>) -> Option<RadialGradSpec> {
    let parts: Vec<&str> = raw_spec.split('|').map(|p| p.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    let geom_exp = expand_vars(parts[0], vars);
    let nums: Vec<f32> = split_top_level_commas(&geom_exp)
        .iter()
        .map(|a| eval_simple_f32(a))
        .collect();
    let center = if nums.len() >= 2 { Some((nums[0], nums[1])) } else { None };
    let origin_offset = if nums.len() >= 4 {
        (nums[2], nums[3])
    } else {
        (0.0, 0.0)
    };
    let rx = nums.get(4).copied().filter(|&v| v > 0.5);
    let ry = nums.get(5).copied().filter(|&v| v > 0.5).or(rx);

    let mut stops = Vec::new();
    for seg in parts.iter().skip(1) {
        let (col_part, pos_part) = if let Some((c, p)) = seg.split_once(';') {
            (c.trim(), Some(p.trim()))
        } else {
            (seg.trim(), None)
        };
        if let Some(role) = parse_color_role(col_part, vars) {
            let pos = pos_part
                .map(|p| eval_simple_f32(&expand_vars(p, vars)).clamp(0.0, 1.0))
                .unwrap_or(if stops.is_empty() { 0.0 } else { 1.0 });
            stops.push((role, pos));
        }
    }
    if stops.len() >= 2 {
        Some(RadialGradSpec {
            center,
            origin_offset,
            rx,
            ry,
            stops,
        })
    } else {
        None
    }
}

fn split_rainmeter_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for ch in s.chars() {
        if ch == '"' {
            in_q = !in_q;
        } else if ch.is_whitespace() && !in_q {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Parses safe declarative Rainmeter bangs (`[!ToggleMeter]`, `[!ShowMeter]`, `[!HideMeter]`,
/// `[!ShowMeterGroup]`, `[!HideMeterGroup]`, `[!ToggleMeterGroup]`, `[!SetVariable]`, `[!SetOption]`).
fn parse_safe_bangs(raw_action: &str, vars: &HashMap<String, String>) -> Vec<SafeBang> {
    let mut out = Vec::new();
    let mut rest = raw_action;
    while let Some(pos) = rest.find('!') {
        let after = &rest[pos + 1..];
        let end = after.find(']').unwrap_or(after.len());
        let chunk = after[..end].trim();
        let args = split_rainmeter_args(chunk);
        if let Some(cmd) = args.first() {
            match cmd.to_ascii_lowercase().as_str() {
                "showmeter" if args.len() >= 2 => {
                    out.push(SafeBang::ShowMeter(args[1].to_ascii_lowercase()));
                }
                "hidemeter" if args.len() >= 2 => {
                    out.push(SafeBang::HideMeter(args[1].to_ascii_lowercase()));
                }
                "togglemeter" if args.len() >= 2 => {
                    out.push(SafeBang::ToggleMeter(args[1].to_ascii_lowercase()));
                }
                "showmetergroup" if args.len() >= 2 => {
                    out.push(SafeBang::ShowMeterGroup(args[1].to_ascii_lowercase()));
                }
                "hidemetergroup" if args.len() >= 2 => {
                    out.push(SafeBang::HideMeterGroup(args[1].to_ascii_lowercase()));
                }
                "togglemetergroup" if args.len() >= 2 => {
                    out.push(SafeBang::ToggleMeterGroup(args[1].to_ascii_lowercase()));
                }
                "setvariable" if args.len() >= 3 => {
                    out.push(SafeBang::SetVariable(
                        args[1].to_ascii_lowercase(),
                        args[2].clone(),
                    ));
                }
                "setoption" if args.len() >= 4 => {
                    let target = args[1].to_ascii_lowercase();
                    let opt = args[2].to_ascii_lowercase();
                    let val = args[3].as_str();
                    if opt == "text" {
                        out.push(SafeBang::SetOptionText(target, val.to_string()));
                    } else if matches!(
                        opt.as_str(),
                        "fontcolor" | "barcolor" | "linecolor" | "imagetint" | "solidcolor"
                    ) {
                        if let Some(role) = parse_color_role(val, vars) {
                            out.push(SafeBang::SetOptionColor(target, role));
                        }
                    }
                }
                _ => {}
            }
        }
        if end >= after.len() {
            break;
        }
        rest = &after[end + 1..];
    }
    out
}

fn match_simple_pattern(text: &str, pat: &str) -> bool {
    let tl = text.to_ascii_lowercase();
    for branch in pat.split('|') {
        let b = branch.trim().to_ascii_lowercase();
        if b.is_empty() {
            continue;
        }
        let anchor_s = b.starts_with('^');
        let anchor_e = b.ends_with('$');
        let core = b.trim_start_matches('^').trim_end_matches('$');
        let hit = if anchor_s && anchor_e {
            tl == core
        } else if anchor_s {
            tl.starts_with(core)
        } else if anchor_e {
            tl.ends_with(core)
        } else {
            tl.contains(core)
        };
        if hit {
            return true;
        }
    }
    false
}

fn parse_shape_line(
    raw_unexpanded: &str,
    sec: &RawSection,
    vars: &HashMap<String, String>,
    shape_index_map: &HashMap<String, usize>,
) -> Option<ShapePrimitive> {
    let raw_parts: Vec<String> = raw_unexpanded
        .split('|')
        .map(|p| p.trim().to_string())
        .collect();
    let geom_raw = raw_parts.first()?.clone();
    let geom_exp = expand_vars(&geom_raw, vars);

    // Flatten `| Extend <ModKey>` modifiers (up to 8 expansions)
    let mut mod_parts: Vec<String> = raw_parts.into_iter().skip(1).collect();
    let mut expand_steps = 0usize;
    let mut idx = 0usize;
    while idx < mod_parts.len() && expand_steps < 8 {
        let low = mod_parts[idx].to_ascii_lowercase();
        if low.starts_with("extend ") {
            let key = mod_parts[idx]["extend ".len()..].trim().to_string();
            mod_parts.remove(idx);
            if let Some(ext_raw) = sec_get_raw(sec, &key) {
                for (j, ep) in ext_raw.split('|').map(|p| p.trim()).filter(|p| !p.is_empty()).enumerate() {
                    mod_parts.insert(idx + j, ep.to_string());
                }
            }
            expand_steps += 1;
        } else {
            idx += 1;
        }
    }

    let mut fill: Option<SkinColorRole> = None;
    let mut fill_grad: Option<GradientSpec> = None;
    let mut fill_rad: Option<RadialGradSpec> = None;
    let mut stroke: Option<SkinColorRole> = None;
    let mut stroke_w = 0.0f32;
    let mut explicit_stroke_w = false;
    let mut stroke_dashes: Vec<f32> = Vec::new();
    let mut xf = ShapeTransform::default();
    let mut combine_ops: Vec<(CombineOpKind, usize)> = Vec::new();

    for mod_part in &mod_parts {
        let low = mod_part.to_ascii_lowercase();
        if low.starts_with("fill color ") {
            let col_raw = mod_part["fill color ".len()..].trim();
            fill = parse_color_role(col_raw, vars);
        } else if low.starts_with("fill lineargradient ") {
            let gname = mod_part["fill lineargradient ".len()..].trim();
            if let Some(graw) = sec_get_raw(sec, gname) {
                fill_grad = parse_gradient_spec(graw, vars);
            }
        } else if low.starts_with("fill radialgradient ") {
            let gname = mod_part["fill radialgradient ".len()..].trim();
            if let Some(graw) = sec_get_raw(sec, gname) {
                fill_rad = parse_radial_gradient_spec(graw, vars);
            }
        } else if low.starts_with("stroke color ") {
            let col_raw = mod_part["stroke color ".len()..].trim();
            stroke = parse_color_role(col_raw, vars);
        } else if low.starts_with("strokewidth ") {
            let sw = expand_vars(mod_part["strokewidth ".len()..].trim(), vars);
            stroke_w = eval_simple_f32(&sw).clamp(0.0, 24.0);
            explicit_stroke_w = true;
        } else if low.starts_with("strokedashes ") {
            let dargs = expand_vars(mod_part["strokedashes ".len()..].trim(), vars);
            stroke_dashes = split_top_level_commas(&dargs)
                .iter()
                .map(|a| eval_simple_f32(a).max(0.2))
                .collect();
        } else if low.starts_with("rotate ") {
            let args = expand_vars(mod_part["rotate ".len()..].trim(), vars);
            let ns: Vec<f32> = split_top_level_commas(&args).iter().map(|a| eval_simple_f32(a)).collect();
            if let Some(&deg) = ns.first() {
                xf.rotate_deg += deg;
            }
            if ns.len() >= 3 {
                xf.anchor = Some((ns[1], ns[2]));
            }
        } else if low.starts_with("scale ") {
            let args = expand_vars(mod_part["scale ".len()..].trim(), vars);
            let ns: Vec<f32> = split_top_level_commas(&args).iter().map(|a| eval_simple_f32(a)).collect();
            if let Some(&sx) = ns.first() {
                xf.scale_x *= sx;
                xf.scale_y *= ns.get(1).copied().unwrap_or(sx);
            }
            if ns.len() >= 4 {
                xf.anchor = Some((ns[2], ns[3]));
            }
        } else if low.starts_with("offset ") {
            let args = expand_vars(mod_part["offset ".len()..].trim(), vars);
            let ns: Vec<f32> = split_top_level_commas(&args).iter().map(|a| eval_simple_f32(a)).collect();
            if ns.len() >= 2 {
                xf.offset_x += ns[0];
                xf.offset_y += ns[1];
            }
        } else {
            for (kw, kind) in [
                ("union ", CombineOpKind::Union),
                ("intersect ", CombineOpKind::Intersect),
                ("exclude ", CombineOpKind::Exclude),
                ("xor ", CombineOpKind::Xor),
            ] {
                if low.starts_with(kw) {
                    let target = mod_part[kw.len()..].trim().to_ascii_lowercase();
                    if let Some(&ti) = shape_index_map.get(&target) {
                        combine_ops.push((kind, ti));
                    }
                    break;
                }
            }
        }
    }
    let transform = (!xf.is_identity()).then_some(xf);

    let (kind_str, args_str) = geom_exp.trim().split_once(char::is_whitespace)?;
    let arg_strs = split_top_level_commas(args_str);
    let has_live_measure = arg_strs.iter().any(|a| a.contains('[') && a.contains(']'));
    let eff_stroke_w = if stroke.is_some() && !explicit_stroke_w {
        1.0
    } else {
        stroke_w
    };

    if kind_str.eq_ignore_ascii_case("combine") {
        let base_key = args_str.trim().to_ascii_lowercase();
        let &base_idx = shape_index_map.get(&base_key)?;
        return Some(ShapePrimitive::Combine {
            base_idx,
            ops: combine_ops,
            fill,
            fill_grad,
            fill_rad,
            stroke,
            stroke_w: eff_stroke_w,
            stroke_dashes,
            transform,
        });
    }

    if kind_str.eq_ignore_ascii_case("path") {
        let path_key = args_str.trim();
        let raw_path = sec_get_raw(sec, path_key)?;
        let (start, segments, closed) = parse_shape_path_def(raw_path, vars)?;
        return Some(ShapePrimitive::Path {
            start,
            segments,
            closed,
            fill,
            fill_grad,
            fill_rad,
            stroke,
            stroke_w: eff_stroke_w,
            stroke_dashes,
            transform,
        });
    }

    if kind_str.eq_ignore_ascii_case("rectangle") && has_live_measure && arg_strs.len() >= 4 {
        let rx_expr = arg_strs.get(4).cloned().unwrap_or_else(|| "0".to_string());
        let ry_expr = arg_strs.get(5).cloned().unwrap_or_else(|| rx_expr.clone());
        return Some(ShapePrimitive::DynamicRect {
            x_expr: arg_strs[0].clone(),
            y_expr: arg_strs[1].clone(),
            w_expr: arg_strs[2].clone(),
            h_expr: arg_strs[3].clone(),
            rx_expr,
            ry_expr,
            fill,
            stroke,
            stroke_w: eff_stroke_w,
        });
    }

    let nums: Vec<f32> = arg_strs.iter().map(|a| eval_simple_f32(a)).collect();

    match kind_str.to_ascii_lowercase().as_str() {
        "rectangle" if nums.len() >= 4 => {
            let mut sx = nums[0];
            let mut sy = nums[1];
            let mut rw = nums[2];
            let mut rh = nums[3];
            if rw < 0.0 {
                sx += rw;
                rw = -rw;
            }
            if rh < 0.0 {
                sy += rh;
                rh = -rh;
            }
            let rx = nums.get(4).copied().unwrap_or(0.0).max(0.0);
            let ry = nums.get(5).copied().unwrap_or(rx).max(0.0);
            Some(ShapePrimitive::Rectangle {
                x: sx,
                y: sy,
                w: rw,
                h: rh,
                rx,
                ry,
                fill,
                fill_grad,
                fill_rad,
                stroke,
                stroke_w: eff_stroke_w,
                stroke_dashes,
                transform,
            })
        }
        "ellipse" if nums.len() >= 3 => {
            let rx = nums[2].abs().max(0.5);
            let ry = nums.get(3).copied().unwrap_or(rx).abs().max(0.5);
            Some(ShapePrimitive::Ellipse {
                cx: nums[0],
                cy: nums[1],
                rx,
                ry,
                fill,
                fill_grad,
                fill_rad,
                stroke,
                stroke_w: eff_stroke_w,
                stroke_dashes,
                transform,
            })
        }
        "line" if nums.len() >= 4 => Some(ShapePrimitive::Line {
            x1: nums[0],
            y1: nums[1],
            x2: nums[2],
            y2: nums[3],
            stroke: stroke.or(fill).unwrap_or(SkinColorRole::Accent(220)),
            stroke_w: stroke_w.max(1.0),
            stroke_dashes,
            transform,
        }),
        "arc" if nums.len() >= 4 => {
            let dist = ((nums[2] - nums[0]).hypot(nums[3] - nums[1]) * 0.5).max(2.0);
            let rx = nums.get(4).copied().unwrap_or(dist).abs().max(1.0);
            let ry = nums.get(5).copied().unwrap_or(rx).abs().max(1.0);
            let rot_deg = nums.get(6).copied().unwrap_or(0.0);
            let sweep_cw = nums.get(7).copied().unwrap_or(0.0) < 0.5;
            let large_arc = nums.get(8).copied().unwrap_or(0.0) >= 0.5;
            Some(ShapePrimitive::Arc {
                x1: nums[0],
                y1: nums[1],
                x2: nums[2],
                y2: nums[3],
                rx,
                ry,
                rot_deg,
                sweep_cw,
                large_arc,
                stroke: stroke.or(fill).unwrap_or(SkinColorRole::Accent(220)),
                stroke_w: eff_stroke_w.max(1.5),
                stroke_dashes,
                transform,
            })
        }
        _ => None,
    }
}

/// Fast zero-overhead header dimension probe for PNG, BMP, and JPEG files so `Meter=Image`
/// without explicit `W`/`H` renders at its true native pixel aspect ratio.
fn probe_image_dimensions(path: &Path) -> Option<(f32, f32)> {
    let bytes = fs::read(path).ok()?;
    // PNG: 8-byte sig + 4-byte len + "IHDR" + 4-byte BE width + 4-byte BE height
    if bytes.len() >= 24 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if w > 0 && h > 0 && w <= 4096 && h <= 4096 {
            return Some((w as f32, h as f32));
        }
    }
    // BMP: "BM" + header
    if bytes.len() >= 26 && &bytes[..2] == b"BM" {
        let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]).unsigned_abs();
        let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).unsigned_abs();
        if w > 0 && h > 0 && w <= 4096 && h <= 4096 {
            return Some((w as f32, h as f32));
        }
    }
    // JPEG: scan SOF0/SOF2 markers
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            i += 2;
            if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
                let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as f32;
                let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as f32;
                if w > 0.0 && h > 0.0 {
                    return Some((w, h));
                }
                break;
            }
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 {
                break;
            }
            i += seg_len;
        }
    }
    None
}

fn parse_hover_groups_from_action(action: &str) -> Vec<String> {
    let mut out = Vec::new();
    let low = action.to_ascii_lowercase();
    let mut rest = low.as_str();
    while let Some(pos) = rest.find("!showmetergroup") {
        let after = &rest[pos + "!showmetergroup".len()..];
        let end = after.find(']').unwrap_or(after.len());
        let grp = after[..end].trim().trim_matches('"').trim();
        if !grp.is_empty() && grp != "null" && !out.iter().any(|g| g == grp) {
            out.push(grp.to_string());
        }
        rest = &after[end..];
    }
    out
}

fn estimate_string_auto_width(
    text: &str,
    measure_names: &[String],
    measures: &[SkinMeasure],
    font_face: &str,
    font_size: f32,
    pad_lr: f32,
) -> f32 {
    let mut sample = text.to_string();
    let sample_for = |m: &SkinMeasure| -> &'static str {
        match &m.kind {
            MeasureKind::Time { format } => {
                let f = format.trim();
                if f == "%#d" || f == "%d" || f == "%e" || f == "%S" || f == "%M" || f == "%H" || f == "%I" || f == "%#m" || f == "%m" || f == "%w" {
                    "25"
                } else if f == "%Y" {
                    "2026"
                } else if f == "%A" || f == "%A," {
                    "Wednesday,"
                } else if f == "%B" {
                    "December"
                } else if f == "%a" || f == "%b" {
                    "Dec"
                } else if f.contains("%H") && f.contains("%M") {
                    "12:34"
                } else {
                    "12:34"
                }
            }
            MeasureKind::Cpu | MeasureKind::Memory { .. } | MeasureKind::Battery | MeasureKind::FreeDiskSpace { .. } => "88",
            MeasureKind::NetIn | MeasureKind::NetOut => "128 KB",
            MeasureKind::Uptime => "14h 32m",
            MeasureKind::Calc { .. } => "52",
            MeasureKind::StaticString { text } => {
                if text.len() <= 4 { "0000" } else { "Sample Text" }
            }
            MeasureKind::Weather { field } => match field {
                WeatherField::TempC | WeatherField::TempF => "21°C",
                WeatherField::TempNumC
                | WeatherField::TempNumF
                | WeatherField::TempHighC
                | WeatherField::TempHighF
                | WeatherField::TempLowC
                | WeatherField::TempLowF
                | WeatherField::IconCode
                | WeatherField::Humidity
                | WeatherField::WindKph
                | WeatherField::WindMph => "29",
                WeatherField::UnitC | WeatherField::UnitF => "C",
                WeatherField::City => "Bengaluru",
                WeatherField::Condition => "Mainly Clear",
            },
            MeasureKind::NowPlaying { field } => match field {
                NowPlayingField::Title | NowPlayingField::Artist | NowPlayingField::Album => "Midnight Reverie",
                NowPlayingField::Position | NowPlayingField::Duration => "3:44",
                NowPlayingField::Progress => "64%",
                NowPlayingField::State => "pause",
                NowPlayingField::Cover | NowPlayingField::Spin => "",
            },
            MeasureKind::AudioLevel { .. } => "80",
            MeasureKind::SysInfo { .. } => "Windows 11",
        }
    };
    for (i, mn) in measure_names.iter().enumerate() {
        let rep = measures
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(mn))
            .map(sample_for)
            .unwrap_or("Sample");
        sample = sample.replace(&format!("%{}", i + 1), rep);
    }
    // Also expand inline [MeasureName] references for width estimation
    let mut expanded = String::with_capacity(sample.len());
    let mut cur = sample.as_str();
    while let Some(open) = cur.find('[') {
        expanded.push_str(&cur[..open]);
        if let Some(close_rel) = cur[open + 1..].find(']') {
            let mname = cur[open + 1..open + 1 + close_rel].trim().trim_start_matches('&');
            if let Some(m) = measures.iter().find(|m| m.name.eq_ignore_ascii_case(mname)) {
                expanded.push_str(sample_for(m));
            } else {
                expanded.push_str("Sample");
            }
            cur = &cur[open + 2 + close_rel..];
        } else {
            expanded.push_str(&cur[open..]);
            cur = "";
            break;
        }
    }
    expanded.push_str(cur);
    let fl = font_face.to_ascii_lowercase();
    let ch_factor = if fl.contains("fixed")
        || fl.contains("mono")
        || fl.contains("futurist")
        || fl.contains("consolas")
        || fl.contains("courier")
    {
        1.08
    } else {
        0.68
    };
    let mut max_line_units = 0.0f32;
    for line in expanded.split('\n') {
        let mut units = 0.0f32;
        for ch in line.chars() {
            if ch == ' ' {
                units += 0.34;
            } else if ch != '\r' {
                units += ch_factor;
            }
        }
        if units > max_line_units {
            max_line_units = units;
        }
    }
    let width_units = max_line_units.max(1.4);
    (width_units * font_size + pad_lr + 12.0).clamp(24.0, 1240.0)
}

fn classify_weather_token(hint: &str, use_f: bool) -> Option<WeatherField> {
    let l = hint.to_ascii_lowercase();
    if l.contains("<ut>") || l.contains("tempunit") || l.contains("temp_unit") || l.ends_with("unit") || l.contains("unit\"") {
        return Some(if use_f { WeatherField::UnitF } else { WeatherField::UnitC });
    }
    if l.contains("<icon>") || l.contains("skycode") || l.contains("weathercode") || l.contains("icon") {
        return Some(WeatherField::IconCode);
    }
    if l.contains("<hi>") || l.contains("maxtemp") || l.contains("temp_max") || l.contains("high") {
        return Some(if use_f { WeatherField::TempHighF } else { WeatherField::TempHighC });
    }
    if l.contains("<low>") || l.contains("mintemp") || l.contains("temp_min") || l.contains("low") {
        return Some(if use_f { WeatherField::TempLowF } else { WeatherField::TempLowC });
    }
    if l.contains("<tmp>")
        || l.contains("<temp")
        || l.contains("temp_c")
        || l.contains("temp_f")
        || l.contains("\"temp\"")
        || l.contains("<flik>")
        || l.contains("feels")
        || l.contains("temp")
    {
        return Some(if use_f { WeatherField::TempNumF } else { WeatherField::TempNumC });
    }
    if l.contains("<dnam>") || l.contains("city") || l.contains("location") || l.contains("place") || l.contains("obs_loc") {
        return Some(WeatherField::City);
    }
    if l.contains("<wind>") || l.contains("wind") || l.ends_with("<s>") || l.contains("<s>") {
        return Some(if use_f { WeatherField::WindMph } else { WeatherField::WindKph });
    }
    if l.contains("<hmid>") || l.contains("humid") {
        return Some(WeatherField::Humidity);
    }
    if l.contains("<t>")
        || l.contains("skytext")
        || l.contains("cond")
        || l.contains("desc")
        || l.contains("weathertext")
        || l.contains("status")
        || l.contains("text")
    {
        return Some(WeatherField::Condition);
    }
    None
}

/// Extracts per-capture-group weather field guesses (1-based `StringIndex` -> `Option<WeatherField>`)
/// from a standard Rainmeter `WebParser` weather `RegExp`.
fn extract_weather_regexp_fields(regexp: &str, use_f: bool) -> Vec<Option<WeatherField>> {
    let mut out = Vec::new();
    let bytes = regexp.as_bytes();
    let mut i = 0usize;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            i += 1;
            continue;
        }
        if b == b'(' {
            let next = bytes.get(i + 1).copied();
            if next == Some(b'?') {
                // Skip non-capturing/flag groups like `(?siU)` or `(?:...)`,
                // unless it's a named capture `(?<name>...)` or `(?P<name>...)`.
                let named_start = if bytes.get(i + 2) == Some(&b'<')
                    && !matches!(bytes.get(i + 3), Some(b'=') | Some(b'!'))
                {
                    Some(i + 3)
                } else if bytes.get(i + 2) == Some(&b'P') && bytes.get(i + 3) == Some(&b'<') {
                    Some(i + 4)
                } else {
                    None
                };
                if let Some(ns) = named_start {
                    if let Some(end_rel) = regexp[ns..].find('>') {
                        let name = &regexp[ns..ns + end_rel];
                        out.push(classify_weather_token(name, use_f));
                    }
                }
            } else {
                // Inspect the ~40 bytes immediately preceding this capturing group
                let mut start = i.saturating_sub(40);
                while start > 0 && !regexp.is_char_boundary(start) {
                    start += 1;
                }
                let ctx = &regexp[start..i];
                // Narrow to text after the previous `)` if present so earlier tags don't bleed in
                let narrow = ctx.rsplit(')').next().unwrap_or(ctx);
                out.push(classify_weather_token(narrow, use_f));
            }
        }
        i += 1;
    }
    out
}

fn is_weather_webparser_parent(url: &str, regexp: &str, sec_name: &str) -> bool {
    let ul = url.to_ascii_lowercase();
    let rl = regexp.to_ascii_lowercase();
    let sl = sec_name.to_ascii_lowercase();
    let url_hit = ul.contains("weather")
        || ul.contains("wxdata")
        || ul.contains("open-meteo")
        || ul.contains("wunderground")
        || ul.contains("accuweather")
        || ul.contains("wttr.in")
        || ul.contains("foreca")
        || ul.contains("met.no")
        || ul.contains("pirateweather")
        || ul.contains("visualcrossing")
        || ul.contains("darksky")
        || ul.contains("yr.no")
        || (ul.contains("yahooapis") && (ul.contains("forecast") || ul.contains("yql")));
    let re_hit = rl.contains("<tmp>")
        || rl.contains("<dnam>")
        || rl.contains("<ut>")
        || rl.contains("skytext")
        || rl.contains("weathercode")
        || rl.contains("temp_c")
        || rl.contains("temp_f");
    let name_hit = sl.contains("weather") && !ul.is_empty();
    url_hit || re_hit || name_hit
}

fn weather_icon_codes(cond: &str, is_night: bool) -> (&'static str, &'static str, &'static str) {
    let l = cond.to_ascii_lowercase();
    if l.contains("thunder") || l.contains("storm") || l.contains("lightning") {
        ("4", if is_night { "11n" } else { "11d" }, "storm")
    } else if l.contains("snow") || l.contains("sleet") || l.contains("hail") || l.contains("flurr") {
        ("16", if is_night { "13n" } else { "13d" }, "snow")
    } else if l.contains("heavy rain") || l.contains("downpour") {
        ("12", if is_night { "10n" } else { "10d" }, "rain")
    } else if l.contains("drizzle") || l.contains("rain") || l.contains("shower") {
        ("11", if is_night { "09n" } else { "09d" }, "rain")
    } else if l.contains("fog") || l.contains("mist") || l.contains("haze") || l.contains("smoke") || l.contains("dust") {
        ("20", if is_night { "50n" } else { "50d" }, "fog")
    } else if l.contains("wind") || l.contains("breeze") {
        ("24", if is_night { "50n" } else { "50d" }, "wind")
    } else if l.contains("overcast") {
        ("26", if is_night { "04n" } else { "04d" }, "cloudy")
    } else if l.contains("mostly cloudy") {
        if is_night { ("27", "03n", "cloudy") } else { ("28", "03d", "cloudy") }
    } else if l.contains("partly") || l.contains("scattered") || l.contains("few cloud") {
        if is_night { ("29", "02n", "partlycloudy") } else { ("30", "02d", "partlycloudy") }
    } else if l.contains("cloud") {
        ("26", if is_night { "03n" } else { "03d" }, "cloudy")
    } else if is_night {
        ("31", "01n", "clear")
    } else {
        ("32", "01d", "sunny")
    }
}

fn collect_skin_fonts(skin_root: &Path, resources_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let dirs = [
        resources_dir.join("Fonts"),
        skin_root.join("Fonts"),
        skin_root.join("assets"),
        skin_root.to_path_buf(),
    ];
    for dir in dirs {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                            if !out.contains(&p) {
                                out.push(p);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn parse_skin_option_def(raw_key: &str, raw_spec: &str) -> Option<SkinOptionDef> {
    let key = raw_key.trim().to_ascii_lowercase();
    if key.is_empty() || key.starts_with('@') {
        return None;
    }
    let parts: Vec<&str> = raw_spec.split('|').map(|s| s.trim()).collect();
    let kind_str = parts.first()?.to_ascii_lowercase();
    match kind_str.as_str() {
        "toggle" => {
            let def = if matches!(
                parts
                    .get(1)
                    .copied()
                    .unwrap_or("0")
                    .to_ascii_lowercase()
                    .as_str(),
                "1" | "true" | "yes" | "on"
            ) {
                "1".to_string()
            } else {
                "0".to_string()
            };
            let label = parts
                .get(2)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| raw_key.trim().to_string());
            Some(SkinOptionDef {
                key,
                label,
                kind: SkinOptionKind::Toggle,
                default_val: def,
            })
        }
        "select" => {
            let raw_choices = parts.get(1).copied().unwrap_or("");
            let mut choices = Vec::new();
            for item in raw_choices.split(',') {
                let t = item.trim();
                if t.is_empty() {
                    continue;
                }
                if let Some((lbl, val)) = t.split_once(':') {
                    let lbl = lbl.trim();
                    let val = val.trim();
                    if !lbl.is_empty() && !val.is_empty() {
                        choices.push((lbl.to_string(), val.to_string()));
                    }
                } else {
                    choices.push((t.to_string(), t.to_string()));
                }
            }
            if choices.len() < 2 {
                return None;
            }
            let def = parts
                .get(2)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| choices[0].1.clone());
            let label = parts
                .get(3)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| raw_key.trim().to_string());
            Some(SkinOptionDef {
                key,
                label,
                kind: SkinOptionKind::Select(choices),
                default_val: def,
            })
        }
        "slider" => {
            let nums: Vec<f32> = parts
                .get(1)
                .copied()
                .unwrap_or("")
                .split(',')
                .filter_map(|n| n.trim().parse::<f32>().ok())
                .collect();
            if nums.len() < 2 {
                return None;
            }
            let (lo, hi) = if nums[0] <= nums[1] {
                (nums[0], nums[1])
            } else {
                (nums[1], nums[0])
            };
            if (hi - lo).abs() < 0.001 {
                return None;
            }
            let def_n = nums.get(2).copied().unwrap_or(lo).clamp(lo, hi);
            let step = nums.get(3).copied().unwrap_or(1.0).max(0.1);
            let label = parts
                .get(2)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| raw_key.trim().to_string());
            Some(SkinOptionDef {
                key,
                label,
                kind: SkinOptionKind::Slider {
                    min: lo,
                    max: hi,
                    step,
                },
                default_val: if def_n.fract().abs() < 0.01 {
                    format!("{}", def_n.round() as i32)
                } else {
                    format!("{:.1}", def_n)
                },
            })
        }
        "color" => {
            let def = parts
                .get(1)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "245,166,66".to_string());
            let label = parts
                .get(2)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| raw_key.trim().to_string());
            Some(SkinOptionDef {
                key,
                label,
                kind: SkinOptionKind::Color,
                default_val: def,
            })
        }
        _ => None,
    }
}

/// Parses a skin `.ini` file from disk into a renderable `ParsedSkin` + honest `SkinCompatReport`.
pub fn parse_skin_file(skin_id: &str, skin_root: &Path, ini_path: &Path) -> Result<ParsedSkin, String> {
    parse_skin_file_with_options(skin_id, skin_root, ini_path, &[])
}

pub fn parse_skin_file_with_options(
    skin_id: &str,
    skin_root: &Path,
    ini_path: &Path,
    option_overrides: &[(String, String)],
) -> Result<ParsedSkin, String> {
    let ini_dir = ini_path.parent().unwrap_or(skin_root);
    let resources_dir = find_resources_dir(skin_root, ini_dir);

    // Seed built-in Rainmeter variables BEFORE loading @Include chain so dynamic includes
    // like `@include2=#@#include\Measure#MPMode#.inc` and `@IncludeLang=#@#Languages\#language#.txt` resolve.
    let mut vars: HashMap<String, String> = HashMap::new();
    vars.insert("@".to_string(), format!("{}\\", resources_dir.to_string_lossy()));
    vars.insert(
        "currentpath".to_string(),
        format!("{}\\", ini_dir.to_string_lossy()),
    );
    vars.insert(
        "rootconfigpath".to_string(),
        format!("{}\\", skin_root.to_string_lossy()),
    );
    vars.insert("workareawidth".to_string(), "1920".to_string());
    vars.insert("workareaheight".to_string(), "1080".to_string());
    vars.insert("screenareawidth".to_string(), "1920".to_string());
    vars.insert("screenareaheight".to_string(), "1080".to_string());
    vars.insert("programdrive".to_string(), "C:".to_string());
    vars.insert("crlf".to_string(), "\n".to_string());

    let mut sections = Vec::new();
    load_sections_with_includes(ini_path, skin_root, &resources_dir, 0, &mut vars, &mut sections)?;

    // Re-sync final merged [Variables] into vars (ensuring final overrides win)
    for sec in &sections {
        if sec.name.eq_ignore_ascii_case("variables") {
            for (k, v) in &sec.kv {
                if !k.starts_with('@') {
                    vars.insert(k.to_ascii_lowercase(), v.clone());
                }
            }
        }
    }

    // Parse creator-declared `[AutumnDeckOptions]` and apply user overrides into `vars`
    let mut options: Vec<SkinOptionDef> = Vec::new();
    for sec in &sections {
        if sec.name.eq_ignore_ascii_case("autumndeckoptions") {
            for (k, v) in &sec.kv {
                if options.len() >= 12 {
                    break;
                }
                if let Some(opt) = parse_skin_option_def(k, v) {
                    vars.entry(opt.key.clone())
                        .or_insert_with(|| opt.default_val.clone());
                    options.push(opt);
                }
            }
        }
    }
    for (k, v) in option_overrides {
        let kl = k.trim().to_ascii_lowercase();
        if !kl.is_empty() {
            vars.insert(kl, v.clone());
        }
    }

    let resolve_var_rgb = |keys: &[&str], fallback: u32| -> u32 {
        for &k in keys {
            if let Some(v) = vars.get(k) {
                let exp = expand_vars(v, &vars);
                if let Some(rgb) = parse_rgb_u32(&exp) {
                    return rgb;
                }
            }
        }
        fallback
    };
    let default_text_rgb = resolve_var_rgb(
        &[
            "textcolor",
            "color1",
            "color",
            "color_opaque",
            "fontcolor",
            "font_color",
            "cdatefontcolor",
            "cdayfontcolor",
            "dkcolor",
            "dktextcolor",
            "dkiconcolor",
            "mfontcolor",
            "bcolor",
        ],
        0xF5F7FA,
    );
    let default_accent_rgb = resolve_var_rgb(
        &[
            "accentcolor",
            "color2",
            "themecolor",
            "ctimefontcolor",
            "highlight",
            "color_over",
            "barcolor",
        ],
        0xF5A642,
    );

    // Extract [Metadata] & [Rainmeter]
    let mut meta_name = skin_id.replace(['-', '_'], " ");
    let mut meta_author = "Community".to_string();
    let mut meta_desc = String::new();
    let mut explicit_w: Option<f32> = None;
    let mut explicit_h: Option<f32> = None;
    let mut hover_groups: Vec<String> = Vec::new();

    for sec in &sections {
        if sec.name.eq_ignore_ascii_case("metadata") {
            if let Some(n) = sec_get(sec, "Name", &vars) {
                let n = unquote_rainmeter(&n);
                if !n.is_empty() {
                    meta_name = n;
                }
            }
            if let Some(a) = sec_get(sec, "Author", &vars) {
                let a = unquote_rainmeter(&a);
                if !a.is_empty() {
                    meta_author = a;
                }
            }
            if let Some(d) = sec_get(sec, "Information", &vars)
                .or_else(|| sec_get(sec, "Description", &vars))
            {
                meta_desc = unquote_rainmeter(&d);
            }
        } else if sec.name.eq_ignore_ascii_case("rainmeter") {
            if meta_author == "Community" {
                if let Some(a) = sec_get(sec, "Author", &vars) {
                    let a = unquote_rainmeter(&a).trim().to_string();
                    if !a.is_empty() {
                        meta_author = a;
                    }
                }
            }
            if let Some(sw) = sec_get(sec, "SkinWidth", &vars) {
                let v = eval_simple_f32(&sw);
                if v >= 40.0 {
                    explicit_w = Some(v.min(1440.0));
                }
            }
            if let Some(sh) = sec_get(sec, "SkinHeight", &vars) {
                let v = eval_simple_f32(&sh);
                if v >= 30.0 {
                    explicit_h = Some(v.min(900.0));
                }
            }
            if let Some(mo) = sec_get(sec, "MouseOverAction", &vars) {
                for g in parse_hover_groups_from_action(&mo) {
                    if !hover_groups.contains(&g) {
                        hover_groups.push(g);
                    }
                }
            }
        }
    }

    let mut compat = SkinCompatReport::default();
    let mut measures = Vec::new();
    let mut meters = Vec::new();
    let mut uses_audio = false;
    let mut uses_media = false;
    let mut uses_cover = false;
    let mut uses_telemetry = false;
    let mut has_continuous_motion = false;

    // Pre-scan AudioLevel parent `Bands=` counts & total child band counts so multi-band
    // visualizers (12, 40, 60, or 80 bars) interpolate smoothly across the full spectrum!
    let mut audio_parent_bands: HashMap<String, usize> = HashMap::new();
    let mut total_audio_band_children = 0usize;
    for sec in &sections {
        if let Some(mt) = sec_get(sec, "Measure", &vars) {
            if mt.trim().eq_ignore_ascii_case("plugin") {
                let pl = sec_get(sec, "Plugin", &vars)
                    .unwrap_or_default()
                    .trim()
                    .trim_end_matches(".dll")
                    .to_ascii_lowercase();
                if pl == "audiolevel" || pl == "audiolevelbeta" {
                    if let Some(b) = sec_get(sec, "Bands", &vars) {
                        let n = eval_simple_f32(&b).round().clamp(1.0, 128.0) as usize;
                        audio_parent_bands.insert(sec.name.to_ascii_lowercase(), n);
                    }
                    let is_child = sec_get(sec, "Parent", &vars).is_some()
                        || sec_get(sec, "BandIdx", &vars).is_some()
                        || sec_get(sec, "Type", &vars)
                            .map(|t| t.trim().eq_ignore_ascii_case("band"))
                            .unwrap_or(false);
                    if is_child {
                        total_audio_band_children += 1;
                    }
                }
            }
        }
    }
    let mut audio_band_seq = 0usize;

    // Pre-scan WebParser weather parent measures so real Rainmeter weather skins
    // (Weather.com / Yahoo / OpenWeatherMap / Open-Meteo / WeatherAPI) automatically
    // bind to AutumnDeck's built-in live weather feed without needing external scraping or DLLs.
    let skin_unit_f = vars
        .get("unit")
        .or_else(|| vars.get("units"))
        .or_else(|| vars.get("tempunit"))
        .map(|v| {
            let l = expand_vars(v, &vars).trim().to_ascii_lowercase();
            matches!(l.as_str(), "f" | "s" | "imperial" | "fahrenheit")
        })
        .unwrap_or(false);
    let mut weather_wp_parents: HashMap<String, (bool, Vec<Option<WeatherField>>)> = HashMap::new();
    for sec in &sections {
        if let Some(mt) = sec_get(sec, "Measure", &vars) {
            let mt_l = mt.trim().to_ascii_lowercase();
            let is_wp = mt_l == "webparser"
                || (mt_l == "plugin"
                    && sec_get(sec, "Plugin", &vars)
                        .unwrap_or_default()
                        .trim()
                        .trim_end_matches(".dll")
                        .eq_ignore_ascii_case("webparser"));
            if is_wp {
                let url = sec_get(sec, "Url", &vars)
                    .map(|u| unquote_rainmeter(&u).trim().to_string())
                    .unwrap_or_default();
                let is_child_ref = url.starts_with('[') && url.ends_with(']');
                if !is_child_ref {
                    let re = sec_get(sec, "RegExp", &vars)
                        .map(|r| unquote_rainmeter(&r))
                        .unwrap_or_default();
                    if is_weather_webparser_parent(&url, &re, &sec.name) {
                        let ul = url.to_ascii_lowercase();
                        let use_f = if ul.contains("unit=f")
                            || ul.contains("unit=s")
                            || ul.contains("units=imperial")
                            || ul.contains("temperature_unit=fahrenheit")
                        {
                            true
                        } else if ul.contains("unit=m")
                            || ul.contains("unit=c")
                            || ul.contains("units=metric")
                        {
                            false
                        } else {
                            skin_unit_f
                        };
                        let fields = extract_weather_regexp_fields(&re, use_f);
                        weather_wp_parents.insert(sec.name.to_ascii_lowercase(), (use_f, fields));
                    }
                }
            }
        }
    }

    let resolve_webparser_measure = |sec: &RawSection| -> Option<MeasureKind> {
        let name_low = sec.name.to_ascii_lowercase();
        if weather_wp_parents.contains_key(&name_low) {
            return Some(MeasureKind::Weather {
                field: WeatherField::Condition,
            });
        }
        let url = sec_get(sec, "Url", &vars)
            .map(|u| unquote_rainmeter(&u).trim().to_string())
            .unwrap_or_default();
        if url.starts_with('[') && url.ends_with(']') {
            let parent_key = url[1..url.len() - 1].trim().to_ascii_lowercase();
            if let Some((use_f, re_fields)) = weather_wp_parents.get(&parent_key) {
                let sidx = sec_get(sec, "StringIndex", &vars)
                    .map(|v| eval_simple_f32(&v).round().max(0.0) as usize)
                    .unwrap_or(0);
                let from_re = sidx
                    .checked_sub(1)
                    .and_then(|i| re_fields.get(i).copied().flatten());
                let from_name = classify_weather_token(&sec.name, *use_f);
                let field = from_name
                    .or(from_re)
                    .unwrap_or(WeatherField::Condition);
                return Some(MeasureKind::Weather { field });
            }
        }
        None
    };

    // Pass 1: Measures
    for sec in &sections {
        let Some(mtype_raw) = sec_get(sec, "Measure", &vars) else {
            continue;
        };
        let mtype = mtype_raw.trim().to_ascii_lowercase();
        let disabled = sec_get(sec, "Disabled", &vars)
            .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
            .unwrap_or(false);
        let regexp_substitute = sec_get(sec, "RegExpSubstitute", &vars)
            .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
            .unwrap_or(false);
        let substitute = sec_get(sec, "Substitute", &vars)
            .map(|s| parse_substitute_pairs(&s))
            .unwrap_or_default();

        let parse_np_field = |sec: &RawSection| -> (NowPlayingField, bool) {
            let pt = sec_get(sec, "PlayerType", &vars)
                .or_else(|| sec_get(sec, "PlayerInfo", &vars))
                .or_else(|| sec_get(sec, "Type", &vars))
                .unwrap_or_else(|| "Title".to_string())
                .trim()
                .to_ascii_lowercase();
            match pt.as_str() {
                "artist" | "artistname" => (NowPlayingField::Artist, false),
                "album" | "albumname" => (NowPlayingField::Album, false),
                "state" | "status" | "playing" => (NowPlayingField::State, false),
                "progress" => (NowPlayingField::Progress, false),
                "position" => (NowPlayingField::Position, false),
                "duration" | "length" => (NowPlayingField::Duration, false),
                "cover" | "albumart" => (NowPlayingField::Cover, true),
                "spin" | "turntable" => (NowPlayingField::Spin, false),
                _ => (NowPlayingField::Title, false),
            }
        };

        let kind = match mtype.as_str() {
            "time" => {
                let fmt = sec_get(sec, "Format", &vars)
                    .map(|f| unquote_rainmeter(&f))
                    .unwrap_or_default();
                if fmt.is_empty() || fmt.contains("%S") || fmt.contains("%T") {
                    has_continuous_motion = true;
                }
                Some(MeasureKind::Time { format: fmt })
            }
            "cpu" => {
                uses_telemetry = true;
                Some(MeasureKind::Cpu)
            }
            "physicalmemory" | "memory" => {
                uses_telemetry = true;
                let invert = sec_get(sec, "InvertMeasure", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                Some(MeasureKind::Memory { invert })
            }
            "battery" => {
                uses_telemetry = true;
                Some(MeasureKind::Battery)
            }
            "uptime" => Some(MeasureKind::Uptime),
            "freediskspace" => {
                let drive = sec_get(sec, "Drive", &vars)
                    .map(|d| unquote_rainmeter(&d))
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| "C:".to_string());
                let invert = sec_get(sec, "InvertMeasure", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                Some(MeasureKind::FreeDiskSpace { drive, invert })
            }
            "netin" => Some(MeasureKind::NetIn),
            "netout" => Some(MeasureKind::NetOut),
            "calc" => {
                let formula = sec_get(sec, "Formula", &vars).unwrap_or_else(|| "0".to_string());
                let has_min = sec_get(sec, "MinValue", &vars);
                let has_max = sec_get(sec, "MaxValue", &vars);
                let explicit_range = has_min.is_some() || has_max.is_some();
                let min_val = has_min.map(|v| eval_simple_f32(&v)).unwrap_or(0.0);
                let max_val = has_max.map(|v| eval_simple_f32(&v)).unwrap_or(100.0);
                Some(MeasureKind::Calc {
                    formula,
                    min_val,
                    max_val,
                    explicit_range,
                })
            }
            "string" => Some(MeasureKind::StaticString {
                text: unquote_rainmeter(&sec_get(sec, "String", &vars).unwrap_or_default()),
            }),
            "weather" | "autumnweather" => {
                let f = sec_get(sec, "WeatherType", &vars)
                    .unwrap_or_else(|| "TempC".to_string())
                    .to_ascii_lowercase();
                let field = match f.as_str() {
                    "tempf" | "fahrenheit" => WeatherField::TempF,
                    "city" | "location" => WeatherField::City,
                    "condition" | "desc" | "sky" => WeatherField::Condition,
                    _ => WeatherField::TempC,
                };
                Some(MeasureKind::Weather { field })
            }
            "nowplaying" | "webnowplaying" => {
                uses_media = true;
                let (field, cov) = parse_np_field(sec);
                if cov {
                    uses_cover = true;
                }
                if field == NowPlayingField::Spin {
                    has_continuous_motion = true;
                }
                Some(MeasureKind::NowPlaying { field })
            }
            "sysinfo" => {
                let info_type = sec_get(sec, "SysInfoType", &vars)
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                Some(MeasureKind::SysInfo { info_type })
            }
            "webparser" => {
                if let Some(mk) = resolve_webparser_measure(sec) {
                    Some(mk)
                } else {
                    if !disabled {
                        compat.skipped_items.push(format!("WebParser:{}", sec.name));
                    }
                    None
                }
            }
            "plugin" => {
                let plugin = sec_get(sec, "Plugin", &vars)
                    .unwrap_or_default()
                    .trim()
                    .trim_end_matches(".dll")
                    .to_ascii_lowercase();
                match plugin.as_str() {
                    "nowplaying" | "webnowplaying" | "gpmdpplugin" | "spotifyplugin" => {
                        uses_media = true;
                        let (field, cov) = parse_np_field(sec);
                        if cov {
                            uses_cover = true;
                        }
                        if field == NowPlayingField::Spin {
                            has_continuous_motion = true;
                        }
                        Some(MeasureKind::NowPlaying { field })
                    }
                    "sysinfo" => {
                        let info_type = sec_get(sec, "SysInfoType", &vars)
                            .unwrap_or_default()
                            .trim()
                            .to_ascii_lowercase();
                        Some(MeasureKind::SysInfo { info_type })
                    }
                    "webparser" => {
                        if let Some(mk) = resolve_webparser_measure(sec) {
                            Some(mk)
                        } else {
                            if !disabled {
                                compat.skipped_items.push(format!("WebParser:{}", sec.name));
                            }
                            None
                        }
                    }
                    "audiolevel" | "audiolevelbeta" => {
                        uses_audio = true;
                        has_continuous_motion = true;
                        let parent_name = sec_get(sec, "Parent", &vars)
                            .map(|p| p.trim().to_ascii_lowercase());
                        let mtype_sub = sec_get(sec, "Type", &vars)
                            .unwrap_or_default()
                            .trim()
                            .to_ascii_lowercase();
                        let explicit_idx = sec_get(sec, "BandIdx", &vars)
                            .map(|v| eval_simple_f32(&v).round().max(0.0) as usize);
                        let is_band = explicit_idx.is_some()
                            || mtype_sub == "band"
                            || parent_name.is_some();
                        let band_pos = if is_band {
                            let idx = explicit_idx.unwrap_or(audio_band_seq);
                            audio_band_seq += 1;
                            let denom_parent = parent_name
                                .as_deref()
                                .and_then(|pn| audio_parent_bands.get(pn).copied())
                                .unwrap_or(total_audio_band_children.max(12));
                            let denom = denom_parent.max(idx + 1).max(2) as f32;
                            Some((idx as f32 / (denom - 1.0)).clamp(0.0, 1.0))
                        } else {
                            None
                        };
                        Some(MeasureKind::AudioLevel { band_pos })
                    }
                    "powerplugin" => {
                        uses_telemetry = true;
                        Some(MeasureKind::Battery)
                    }
                    other => {
                        if !disabled {
                            compat.skipped_items.push(format!(
                                "Plugin:{}",
                                if other.is_empty() { &sec.name } else { other }
                            ));
                        }
                        None
                    }
                }
            }
            "script" => {
                if !disabled {
                    compat.skipped_items.push(format!("Lua:{}", sec.name));
                }
                None
            }
            other => {
                if !disabled {
                    compat.skipped_items.push(format!("Measure:{}", other));
                }
                None
            }
        };

        if let Some(kind) = kind {
            let mut conditions = Vec::new();
            for suf in ["", "2", "3", "4"] {
                if let Some(cond_raw) = sec_get(sec, &format!("IfCondition{}", suf), &vars) {
                    let true_bangs = sec_get(sec, &format!("IfTrueAction{}", suf), &vars)
                        .map(|v| parse_safe_bangs(&v, &vars))
                        .unwrap_or_default();
                    let false_bangs = sec_get(sec, &format!("IfFalseAction{}", suf), &vars)
                        .map(|v| parse_safe_bangs(&v, &vars))
                        .unwrap_or_default();
                    if !true_bangs.is_empty() || !false_bangs.is_empty() {
                        conditions.push(MeasureCondition::Expr {
                            cond_expr: cond_raw,
                            true_bangs,
                            false_bangs,
                        });
                    }
                }
            }
            if let Some(v) = sec_get(sec, "IfAboveValue", &vars) {
                let bangs = sec_get(sec, "IfAboveAction", &vars)
                    .map(|a| parse_safe_bangs(&a, &vars))
                    .unwrap_or_default();
                if !bangs.is_empty() {
                    conditions.push(MeasureCondition::Above {
                        threshold: eval_simple_f32(&v),
                        bangs,
                    });
                }
            }
            if let Some(v) = sec_get(sec, "IfBelowValue", &vars) {
                let bangs = sec_get(sec, "IfBelowAction", &vars)
                    .map(|a| parse_safe_bangs(&a, &vars))
                    .unwrap_or_default();
                if !bangs.is_empty() {
                    conditions.push(MeasureCondition::Below {
                        threshold: eval_simple_f32(&v),
                        bangs,
                    });
                }
            }
            if let Some(v) = sec_get(sec, "IfEqualValue", &vars) {
                let bangs = sec_get(sec, "IfEqualAction", &vars)
                    .map(|a| parse_safe_bangs(&a, &vars))
                    .unwrap_or_default();
                if !bangs.is_empty() {
                    conditions.push(MeasureCondition::Equal {
                        threshold: eval_simple_f32(&v),
                        bangs,
                    });
                }
            }
            if let Some(pat) = sec_get(sec, "IfMatch", &vars) {
                let match_bangs = sec_get(sec, "IfMatchAction", &vars)
                    .map(|a| parse_safe_bangs(&a, &vars))
                    .unwrap_or_default();
                let not_match_bangs = sec_get(sec, "IfNotMatchAction", &vars)
                    .map(|a| parse_safe_bangs(&a, &vars))
                    .unwrap_or_default();
                if !match_bangs.is_empty() || !not_match_bangs.is_empty() {
                    conditions.push(MeasureCondition::Match {
                        pattern: unquote_rainmeter(&pat),
                        match_bangs,
                        not_match_bangs,
                    });
                }
            }
            measures.push(SkinMeasure {
                name: sec.name.clone(),
                kind,
                substitute,
                regexp_substitute,
                disabled,
                conditions,
            });
            compat.measures_loaded += 1;
        }
    }

    // Pass 2: Meters (with MeterStyle inheritance, Container clipping, Group hover, relative r/R, auto-bounds)
    let mut prev_x = 0.0f32;
    let mut prev_y = 0.0f32;
    let mut prev_r = 0.0f32;
    let mut prev_b = 0.0f32;

    for raw_sec in &sections {
        let sec = resolve_meter_section(raw_sec, &sections, &vars);
        let Some(meter_type_raw) = sec_get(&sec, "Meter", &vars) else {
            continue;
        };
        let mtype = meter_type_raw.trim().to_ascii_lowercase();
        let x_raw = sec_get(&sec, "X", &vars);
        let y_raw = sec_get(&sec, "Y", &vars);
        let build_dyn_coord = |raw: &Option<String>, prev_pos: f32, prev_end: f32| -> (f32, Option<String>) {
            let Some(r) = raw else {
                return (0.0, None);
            };
            let t = r.trim();
            if t.contains('[') && t.contains(']') {
                let expr = if let Some(sub) = t.strip_suffix('r') {
                    format!("({})+({})", prev_pos, sub)
                } else if let Some(sub) = t.strip_suffix('R') {
                    format!("({})+({})", prev_end, sub)
                } else {
                    t.to_string()
                };
                let fallback = eval_simple_f32(&expr);
                (fallback, Some(expr))
            } else {
                (parse_coord(t, prev_pos, prev_end), None)
            }
        };
        let (x, x_expr) = build_dyn_coord(&x_raw, prev_x, prev_r);
        let (y, y_expr) = build_dyn_coord(&y_raw, prev_y, prev_b);
        let mut w = sec_get(&sec, "W", &vars)
            .map(|v| eval_simple_f32(&v).max(0.0))
            .unwrap_or(0.0);
        let mut h = sec_get(&sec, "H", &vars)
            .map(|v| eval_simple_f32(&v).max(0.0))
            .unwrap_or(0.0);
        let hidden = sec_get(&sec, "Hidden", &vars)
            .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
            .unwrap_or(false);
        let click_raw = sec_get(&sec, "LeftMouseUpAction", &vars)
            .or_else(|| sec_get(&sec, "ButtonCommand", &vars));
        let click_bangs = click_raw
            .as_deref()
            .map(|v| parse_safe_bangs(v, &vars))
            .unwrap_or_default();
        let mut action = click_raw.as_deref().and_then(parse_media_action);
        if action.is_none() && !click_bangs.is_empty() {
            action = Some(MediaAction::SkinBangs);
        }
        let (hover_show, hover_hide) = sec_get(&sec, "MouseOverAction", &vars)
            .map(|v| parse_hover_meter_actions(&v))
            .unwrap_or_default();
        let groups: Vec<String> = sec_get(&sec, "Group", &vars)
            .map(|g| {
                g.split('|')
                    .map(|p| p.trim().to_ascii_lowercase())
                    .filter(|p| !p.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let container = sec_get(&sec, "Container", &vars)
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty());

        let kind = match mtype.as_str() {
            "string" => {
                let mut measure_names = Vec::new();
                if let Some(m1) = sec_get(&sec, "MeasureName", &vars) {
                    if !m1.trim().is_empty() {
                        measure_names.push(m1.trim().to_string());
                    }
                }
                for n in 2..=6 {
                    if let Some(mn) = sec_get(&sec, &format!("MeasureName{}", n), &vars) {
                        if !mn.trim().is_empty() {
                            measure_names.push(mn.trim().to_string());
                        }
                    }
                }
                let raw_text_opt = sec_get_raw(&sec, "Text")
                    .map(|t| unquote_rainmeter(t))
                    .filter(|t| t.contains('#'));
                let text = sec_get(&sec, "Text", &vars)
                    .map(|t| unquote_rainmeter(&t))
                    .unwrap_or_else(|| {
                        if !measure_names.is_empty() {
                            "%1".to_string()
                        } else {
                            String::new()
                        }
                    });
                let font_face = sec_get(&sec, "FontFace", &vars)
                    .map(|s| unquote_rainmeter(&s).trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Segoe UI".to_string());
                // Rainmeter specifies `FontSize` in points (1 pt = 4/3 DIP at 96 DPI), whereas
                // AutumnDeck's built-in catalog skins (`Author=AutumnDeck...`) author sizes directly in DIPs.
                let pt_to_dip = if meta_author.to_ascii_lowercase().starts_with("autumndeck") {
                    1.0
                } else {
                    4.0 / 3.0
                };
                let font_size = sec_get(&sec, "FontSize", &vars)
                    .map(|v| (eval_simple_f32(&v) * pt_to_dip).clamp(6.0, 420.0))
                    .unwrap_or(18.0);
                let style_s = sec_get(&sec, "StringStyle", &vars)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let italic = style_s.contains("italic");
                let explicit_weight_opt = sec_get(&sec, "FontWeight", &vars);
                let explicit_weight = explicit_weight_opt.is_some() || style_s.contains("bold");
                let font_weight = explicit_weight_opt
                    .map(|v| eval_simple_f32(&v).clamp(100.0, 900.0) as u16)
                    .unwrap_or_else(|| if style_s.contains("bold") { 700 } else { 400 });
                let mut color = sec_get_raw(&sec, "FontColor")
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::TextInk(255));
                let align_s = sec_get(&sec, "StringAlign", &vars)
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                let align_h = if align_s.contains("right") {
                    AlignH::Right
                } else if align_s.starts_with("center")
                    || align_s == "center"
                    || align_s.contains("centercenter")
                    || align_s.contains("centertop")
                    || align_s.contains("centerbottom")
                {
                    AlignH::Center
                } else {
                    AlignH::Left
                };
                let align_v = if align_s.contains("bottom") {
                    AlignV::Bottom
                } else if align_s.ends_with("center") && align_s != "center" {
                    AlignV::Center
                } else {
                    AlignV::Top
                };
                let case_mode = match sec_get(&sec, "StringCase", &vars)
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "upper" => StringCase::Upper,
                    "lower" => StringCase::Lower,
                    "proper" => StringCase::Proper,
                    _ => StringCase::None,
                };
                let explicit_w = w > 1.0;
                let clip_wrap = sec_get(&sec, "ClipString", &vars)
                    .map(|v| eval_simple_f32(&v) >= 1.0)
                    .unwrap_or(false);
                let angle_rad = sec_get(&sec, "Angle", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(0.0);
                let mut char_spacing = 0.0f32;
                let mut inline_grad: Option<GradientSpec> = None;
                let mut inline_color_pats: Vec<(String, SkinColorRole)> = Vec::new();
                let mut inline_pats: HashMap<String, String> = HashMap::new();
                for (k, v) in &sec.kv {
                    let lk = k.to_ascii_lowercase();
                    if let Some(suf) = lk.strip_prefix("inlinepattern") {
                        if suf.is_empty() || suf.bytes().all(|b| b.is_ascii_digit()) {
                            let pat = unquote_rainmeter(&expand_vars(v, &vars));
                            if !pat.is_empty() {
                                inline_pats.insert(suf.to_string(), pat);
                            }
                        }
                    }
                }
                for (k, v) in &sec.kv {
                    let lk = k.to_ascii_lowercase();
                    if let Some(suf) = lk.strip_prefix("inlinesetting") {
                        if suf.is_empty() || suf.bytes().all(|b| b.is_ascii_digit()) {
                            if let Some((stype, rest)) = v.split_once('|') {
                                match stype.trim().to_ascii_lowercase().as_str() {
                                    "gradientcolor" => {
                                        if let Some(gs) = parse_gradient_spec(rest, &vars) {
                                            inline_grad = Some(gs);
                                        }
                                    }
                                    "characterspacing" => {
                                        let parts: Vec<&str> = rest.split('|').collect();
                                        let p0 = eval_simple_f32(&expand_vars(parts[0], &vars));
                                        let p1 = parts
                                            .get(1)
                                            .map(|p| eval_simple_f32(&expand_vars(p, &vars)))
                                            .unwrap_or(p0);
                                        char_spacing = ((p0 + p1) * 0.5).clamp(-12.0, 48.0);
                                    }
                                    "color" => {
                                        if let Some(role) = parse_color_role(rest.trim(), &vars) {
                                            if let Some(pat) = inline_pats.get(suf) {
                                                inline_color_pats.push((pat.clone(), role));
                                            } else {
                                                color = role;
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                let prefix = sec_get(&sec, "Prefix", &vars)
                    .map(|s| unquote_rainmeter(&s))
                    .unwrap_or_default();
                let postfix = sec_get(&sec, "Postfix", &vars)
                    .map(|s| unquote_rainmeter(&s))
                    .unwrap_or_default();
                let solid_bg = sec_get_raw(&sec, "SolidColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let corner_radius = sec_get(&sec, "CornerRadius", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 48.0))
                    .unwrap_or(6.0);
                let percentual = sec_get(&sec, "Percentual", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                let auto_scale = sec_get(&sec, "AutoScale", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                let num_decimals = sec_get(&sec, "NumOfDecimals", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 4.0) as usize);
                let string_effect = match sec_get(&sec, "StringEffect", &vars)
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "shadow" => 1,
                    "border" => 2,
                    "none" => 3,
                    _ => 0,
                };
                let effect_color = sec_get_raw(&sec, "FontEffectColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let padding = sec_get(&sec, "Padding", &vars)
                    .map(|p| {
                        let ps: Vec<f32> = p.split(',').map(eval_simple_f32).collect();
                        (
                            ps.first().copied().unwrap_or(0.0),
                            ps.get(1).copied().unwrap_or(0.0),
                            ps.get(2).copied().unwrap_or(0.0),
                            ps.get(3).copied().unwrap_or(0.0),
                        )
                    })
                    .unwrap_or((0.0, 0.0, 0.0, 0.0));

                let est_w = estimate_string_auto_width(
                    &format!("{}{}{}", prefix, text, postfix),
                    &measure_names,
                    &measures,
                    &font_face,
                    font_size,
                    padding.0 + padding.2,
                );
                let lines = text.matches('\n').count().max(0) as f32 + 1.0;
                let est_h = (font_size * 1.32 * lines + padding.1 + padding.3).max(18.0);
                if w <= 1.0 || (!clip_wrap && est_w > w) {
                    w = est_w;
                }
                if h <= 1.0 || (!clip_wrap && est_h > h) {
                    h = est_h;
                }
                Some(MeterKind::String {
                    text,
                    raw_text: raw_text_opt,
                    measure_names,
                    font_face,
                    font_size,
                    font_weight,
                    explicit_weight,
                    italic,
                    color,
                    align_h,
                    align_v,
                    case_mode,
                    clip_wrap,
                    explicit_w,
                    prefix,
                    postfix,
                    solid_bg,
                    padding,
                    corner_radius,
                    percentual,
                    auto_scale,
                    num_decimals,
                    string_effect,
                    effect_color,
                    angle_rad,
                    char_spacing,
                    inline_grad,
                    inline_color_pats,
                })
            }
            "image" => {
                let measure_name = sec_get(&sec, "MeasureName", &vars)
                    .filter(|s| !s.trim().is_empty());
                let raw_img_name = sec_get(&sec, "ImageName", &vars)
                    .map(|raw| unquote_rainmeter(&raw).replace('/', "\\"))
                    .filter(|s| !s.is_empty());
                let image_template = raw_img_name
                    .as_ref()
                    .filter(|s| s.contains('[') && s.contains(']'))
                    .cloned();
                let image_path = if image_template.is_none() {
                    raw_img_name.and_then(|clean| {
                        let cand = if Path::new(&clean).is_absolute() {
                            PathBuf::from(&clean)
                        } else {
                            ini_dir.join(&clean)
                        };
                        if cand.is_file() {
                            Some(cand)
                        } else {
                            let alt = resources_dir.join(&clean);
                            alt.is_file().then_some(alt)
                        }
                    })
                } else {
                    None
                };
                let image_dir = sec_get(&sec, "Path", &vars)
                    .or_else(|| sec_get(&sec, "ImagePath", &vars))
                    .and_then(|raw| {
                    let clean = unquote_rainmeter(&raw).replace('/', "\\");
                    if clean.is_empty() {
                        return None;
                    }
                    let cand = if Path::new(&clean).is_absolute() {
                        PathBuf::from(&clean)
                    } else {
                        ini_dir.join(&clean)
                    };
                    if cand.is_dir() {
                        Some(cand)
                    } else {
                        let alt = resources_dir.join(&clean);
                        alt.is_dir().then_some(alt)
                    }
                });
                let alpha = sec_get(&sec, "ImageAlpha", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 255.0) as u8)
                    .unwrap_or(255);
                let is_cover_img = measure_name.as_deref().map(|mn| {
                    measures.iter().any(|m| {
                        m.name.eq_ignore_ascii_case(mn)
                            && matches!(
                                m.kind,
                                MeasureKind::NowPlaying {
                                    field: NowPlayingField::Cover
                                }
                            )
                    })
                }).unwrap_or(false);
                let corner_radius = sec_get(&sec, "CornerRadius", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 64.0))
                    .unwrap_or(if is_cover_img { 8.0 } else { 0.0 });
                let solid_bg = sec_get_raw(&sec, "SolidColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let tint = sec_get_raw(&sec, "ImageTint")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let probe_dir = image_dir.clone().or_else(|| {
                    let tmpl = image_template.as_deref()?;
                    let before_bracket = tmpl.split('[').next().unwrap_or("");
                    let p = Path::new(before_bracket);
                    let d = if before_bracket.ends_with('\\') { p } else { p.parent()? };
                    if d.is_dir() {
                        Some(d.to_path_buf())
                    } else {
                        let alt = ini_dir.join(d);
                        alt.is_dir().then_some(alt)
                    }
                });
                let probe_src: Option<PathBuf> = image_path.clone().or_else(|| {
                    let dir = probe_dir.as_ref()?;
                    let rd = fs::read_dir(dir).ok()?;
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.is_file() {
                            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                                if ext.eq_ignore_ascii_case("png")
                                    || ext.eq_ignore_ascii_case("jpg")
                                    || ext.eq_ignore_ascii_case("bmp")
                                {
                                    return Some(p);
                                }
                            }
                        }
                    }
                    None
                });
                if (w <= 1.0 || h <= 1.0) && probe_src.is_some() {
                    if let Some((nw, nh)) = probe_src.as_deref().and_then(probe_image_dimensions) {
                        if w <= 1.0 && h <= 1.0 {
                            w = nw;
                            h = nh;
                        } else if w <= 1.0 {
                            w = (h * (nw / nh.max(1.0))).max(8.0);
                        } else {
                            h = (w * (nh / nw.max(1.0))).max(8.0);
                        }
                    }
                }
                if w <= 1.0 {
                    w = 64.0;
                }
                if h <= 1.0 {
                    h = 64.0;
                }
                let crop = sec_get(&sec, "ImageCrop", &vars).and_then(|raw| {
                    let ns: Vec<f32> = split_top_level_commas(&raw)
                        .iter()
                        .map(|a| eval_simple_f32(a))
                        .collect();
                    if ns.len() >= 4 && ns[2] > 0.5 && ns[3] > 0.5 {
                        let origin = ns.get(4).copied().unwrap_or(1.0).round().clamp(1.0, 5.0) as u8;
                        Some((ns[0], ns[1], ns[2], ns[3], origin))
                    } else {
                        None
                    }
                });
                let preserve_aspect = sec_get(&sec, "PreserveAspectRatio", &vars)
                    .map(|v| eval_simple_f32(&v).round().clamp(0.0, 2.0) as u8)
                    .unwrap_or(0);
                let tile = sec_get(&sec, "Tile", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                let rotate_deg = sec_get(&sec, "ImageRotate", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(0.0);
                Some(MeterKind::Image {
                    image_path,
                    image_dir,
                    image_template,
                    measure_name,
                    alpha,
                    corner_radius,
                    solid_bg,
                    tint,
                    crop,
                    preserve_aspect,
                    tile,
                    rotate_deg,
                })
            }
            "shape" => {
                let mut shapes = Vec::new();
                let mut shape_index_map: HashMap<String, usize> = HashMap::new();
                let mut consumed_by_combine: Vec<usize> = Vec::new();
                for (k, v) in &sec.kv {
                    let lk = k.to_ascii_lowercase();
                    if lk == "shape"
                        || (lk.starts_with("shape")
                            && lk[5..].bytes().all(|b| b.is_ascii_digit()))
                    {
                        if let Some(sh) = parse_shape_line(v, &sec, &vars, &shape_index_map) {
                            let idx = shapes.len();
                            if let ShapePrimitive::Combine { base_idx, ref ops, .. } = sh {
                                if !consumed_by_combine.contains(&base_idx) {
                                    consumed_by_combine.push(base_idx);
                                }
                                for &(_, oi) in ops {
                                    if !consumed_by_combine.contains(&oi) {
                                        consumed_by_combine.push(oi);
                                    }
                                }
                            }
                            shape_index_map.insert(lk, idx);
                            shapes.push(sh);
                        }
                    }
                }
                if w <= 1.0 || h <= 1.0 {
                    let mut sw = w;
                    let mut sh = h;
                    for s in &shapes {
                        match s {
                            ShapePrimitive::Rectangle {
                                x: sx,
                                y: sy,
                                w: rw,
                                h: rh,
                                ..
                            } => {
                                sw = sw.max(*sx + *rw);
                                sh = sh.max(*sy + *rh);
                            }
                            ShapePrimitive::DynamicRect {
                                x_expr,
                                y_expr,
                                w_expr,
                                h_expr,
                                ..
                            } => {
                                let rx0 = eval_math_expr(x_expr, &|_| 0.0);
                                let ry0 = eval_math_expr(y_expr, &|_| 0.0);
                                let rw = eval_math_expr(w_expr, &|_| 1.0).abs();
                                let rh = eval_math_expr(h_expr, &|_| 1.0).abs();
                                sw = sw.max((rx0 + rw).abs());
                                sh = sh.max((ry0 + rh).abs());
                            }
                            ShapePrimitive::Ellipse { cx, cy, rx, ry, .. } => {
                                sw = sw.max(*cx + *rx);
                                sh = sh.max(*cy + *ry);
                            }
                            ShapePrimitive::Line { x1, y1, x2, y2, .. } => {
                                sw = sw.max(x1.max(*x2));
                                sh = sh.max(y1.max(*y2));
                            }
                            ShapePrimitive::Arc { x1, y1, x2, y2, rx, ry, .. } => {
                                sw = sw.max(x1.max(*x2) + *rx * 0.25);
                                sh = sh.max(y1.max(*y2) + *ry * 0.25);
                            }
                            ShapePrimitive::Path { start, segments, .. } => {
                                sw = sw.max(start.0);
                                sh = sh.max(start.1);
                                for seg in segments {
                                    let (px, py) = match *seg {
                                        PathSeg::LineTo(x, y)
                                        | PathSeg::QuadTo { x, y, .. }
                                        | PathSeg::CubicTo { x, y, .. }
                                        | PathSeg::ArcTo { x, y, .. } => (x, y),
                                    };
                                    sw = sw.max(px);
                                    sh = sh.max(py);
                                }
                            }
                            ShapePrimitive::Combine { .. } => {}
                        }
                    }
                    if w <= 1.0 {
                        w = sw.max(8.0);
                    }
                    if h <= 1.0 {
                        h = sh.max(8.0);
                    }
                }
                Some(MeterKind::Shape {
                    shapes,
                    consumed_by_combine,
                })
            }
            "bar" => {
                let measure_name = sec_get(&sec, "MeasureName", &vars).unwrap_or_default();
                let vertical = sec_get(&sec, "BarOrientation", &vars)
                    .map(|v| v.trim().eq_ignore_ascii_case("vertical"))
                    .unwrap_or(false);
                let bar_color = sec_get_raw(&sec, "BarColor")
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::Accent(255));
                let bg_color = sec_get_raw(&sec, "SolidColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let corner_radius = sec_get(&sec, "CornerRadius", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 24.0))
                    .unwrap_or(3.0);
                if w <= 1.0 {
                    w = if vertical { 10.0 } else { 180.0 };
                }
                if h <= 1.0 {
                    h = if vertical { 80.0 } else { 8.0 };
                }
                Some(MeterKind::Bar {
                    measure_name,
                    vertical,
                    bar_color,
                    bg_color,
                    corner_radius,
                })
            }
            "roundline" => {
                let measure_name = sec_get(&sec, "MeasureName", &vars).unwrap_or_default();
                let start_angle = sec_get(&sec, "StartAngle", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(-FRAC_PI_2);
                let rotation_angle = sec_get(&sec, "RotationAngle", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(TAU);
                let center_anchored = w <= 1.0 && h <= 1.0;
                let line_length = sec_get(&sec, "LineLength", &vars)
                    .map(|v| eval_simple_f32(&v).max(4.0))
                    .unwrap_or_else(|| {
                        if center_anchored {
                            45.0
                        } else {
                            (w.min(h) * 0.45).max(8.0)
                        }
                    });
                if center_anchored {
                    w = line_length * 2.0;
                    h = line_length * 2.0;
                } else {
                    if w <= 1.0 {
                        w = (line_length * 2.0).max(40.0);
                    }
                    if h <= 1.0 {
                        h = w;
                    }
                }
                let line_start = sec_get(&sec, "LineStart", &vars)
                    .map(|v| eval_simple_f32(&v).max(0.0))
                    .unwrap_or((line_length - 6.0).max(0.0));
                let line_width = sec_get(&sec, "LineWidth", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(1.0, 28.0))
                    .unwrap_or((line_length - line_start).max(2.0));
                let line_color = sec_get_raw(&sec, "LineColor")
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::Accent(255));
                let bg_color = sec_get_raw(&sec, "SolidColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let solid = sec_get(&sec, "Solid", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(true);
                let value_remainder = sec_get(&sec, "ValueRemainder", &vars)
                    .map(|v| eval_simple_f32(&v).max(0.0))
                    .unwrap_or(0.0);
                Some(MeterKind::Roundline {
                    measure_name,
                    start_angle,
                    rotation_angle,
                    line_length,
                    line_start,
                    line_width,
                    line_color,
                    bg_color,
                    solid,
                    value_remainder,
                    center_anchored,
                })
            }
            "rotator" => {
                let measure_name = sec_get(&sec, "MeasureName", &vars).unwrap_or_default();
                let image_path = sec_get(&sec, "ImageName", &vars).and_then(|raw| {
                    let clean = unquote_rainmeter(&raw).replace('/', "\\");
                    let cand = ini_dir.join(&clean);
                    if cand.is_file() {
                        Some(cand)
                    } else {
                        let alt = resources_dir.join(&clean);
                        alt.is_file().then_some(alt)
                    }
                });
                let start_angle = sec_get(&sec, "StartAngle", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(0.0);
                let rotation_angle = sec_get(&sec, "RotationAngle", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(TAU);
                let line_color = sec_get_raw(&sec, "LineColor")
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::Accent(255));
                if (w <= 1.0 || h <= 1.0) && image_path.is_some() {
                    if let Some((nw, nh)) = image_path.as_deref().and_then(probe_image_dimensions) {
                        w = nw;
                        h = nh;
                    }
                }
                if w <= 1.0 {
                    w = 100.0;
                }
                if h <= 1.0 {
                    h = 100.0;
                }
                Some(MeterKind::Rotator {
                    measure_name,
                    image_path,
                    start_angle,
                    rotation_angle,
                    line_color,
                })
            }
            "line" => {
                uses_telemetry = true;
                let mut measure_names = Vec::new();
                let mut line_colors = Vec::new();
                let def_col = sec_get_raw(&sec, "LineColor")
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::Accent(245));
                if let Some(m1) = sec_get(&sec, "MeasureName", &vars) {
                    if !m1.trim().is_empty() {
                        measure_names.push(m1.trim().to_string());
                        line_colors.push(def_col);
                    }
                }
                for n in 2..=4 {
                    if let Some(mn) = sec_get(&sec, &format!("MeasureName{}", n), &vars) {
                        if !mn.trim().is_empty() {
                            measure_names.push(mn.trim().to_string());
                            let col = sec_get_raw(&sec, &format!("LineColor{}", n))
                                .and_then(|raw| parse_color_role(raw, &vars))
                                .unwrap_or(if n == 2 { SkinColorRole::TextInk(210) } else { def_col });
                            line_colors.push(col);
                        }
                    }
                }
                let line_width = sec_get(&sec, "LineWidth", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(1.0, 12.0))
                    .unwrap_or(2.0);
                let bg_color = sec_get_raw(&sec, "SolidColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let flip = sec_get(&sec, "Flip", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                if w <= 1.0 {
                    w = 220.0;
                }
                if h <= 1.0 {
                    h = 56.0;
                }
                Some(MeterKind::LineGraph {
                    measure_names,
                    line_colors,
                    line_width,
                    bg_color,
                    flip,
                })
            }
            "histogram" => {
                uses_telemetry = true;
                let primary_measure = sec_get(&sec, "MeasureName", &vars).unwrap_or_default();
                let secondary_measure = sec_get(&sec, "MeasureName2", &vars)
                    .or_else(|| sec_get(&sec, "SecondaryMeasureName", &vars))
                    .filter(|s| !s.trim().is_empty());
                let primary_color = sec_get_raw(&sec, "PrimaryColor")
                    .or_else(|| sec_get_raw(&sec, "BarColor"))
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::Accent(220));
                let secondary_color = sec_get_raw(&sec, "SecondaryColor")
                    .and_then(|raw| parse_color_role(raw, &vars))
                    .unwrap_or(SkinColorRole::TextInk(180));
                let bg_color = sec_get_raw(&sec, "SolidColor")
                    .and_then(|raw| parse_color_role(raw, &vars));
                let flip = sec_get(&sec, "Flip", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                if w <= 1.0 {
                    w = 220.0;
                }
                if h <= 1.0 {
                    h = 56.0;
                }
                Some(MeterKind::Histogram {
                    primary_measure,
                    secondary_measure,
                    primary_color,
                    secondary_color,
                    bg_color,
                    flip,
                })
            }
            "bitmap" => {
                let measure_name = sec_get(&sec, "MeasureName", &vars).unwrap_or_default();
                let image_path = sec_get(&sec, "BitmapImage", &vars).and_then(|raw| {
                    let clean = unquote_rainmeter(&raw).replace('/', "\\");
                    if clean.is_empty() {
                        return None;
                    }
                    let cand = if Path::new(&clean).is_absolute() {
                        PathBuf::from(&clean)
                    } else {
                        ini_dir.join(&clean)
                    };
                    if cand.is_file() {
                        Some(cand)
                    } else {
                        let alt = resources_dir.join(&clean);
                        alt.is_file().then_some(alt)
                    }
                });
                let frames = sec_get(&sec, "BitmapFrames", &vars)
                    .map(|v| eval_simple_f32(&v).round().clamp(1.0, 256.0) as u32)
                    .unwrap_or(1);
                let extend = sec_get(&sec, "BitmapExtend", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                let digits = sec_get(&sec, "BitmapDigits", &vars)
                    .map(|v| eval_simple_f32(&v).round().clamp(1.0, 12.0) as u32)
                    .unwrap_or(2);
                let zero_frame = sec_get(&sec, "BitmapZeroFrame", &vars)
                    .map(|v| parse_bool_str(&v) || eval_simple_f32(&v) >= 0.5)
                    .unwrap_or(false);
                let align_h = match sec_get(&sec, "BitmapAlign", &vars)
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "center" => AlignH::Center,
                    "right" => AlignH::Right,
                    _ => AlignH::Left,
                };
                let separation = sec_get(&sec, "BitmapSeparation", &vars)
                    .map(|v| eval_simple_f32(&v))
                    .unwrap_or(0.0);
                let alpha = sec_get(&sec, "ImageAlpha", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 255.0) as u8)
                    .unwrap_or(255);
                let tint = sec_get_raw(&sec, "ImageTint")
                    .and_then(|raw| parse_color_role(raw, &vars));
                if let Some((nw, nh)) = image_path.as_deref().and_then(probe_image_dimensions) {
                    let horiz = nw >= nh;
                    let cw = if horiz { nw / frames as f32 } else { nw };
                    let ch = if horiz { nh } else { nh / frames as f32 };
                    if w <= 1.0 {
                        w = if extend {
                            cw * (digits as f32) + separation * (digits.saturating_sub(1) as f32)
                        } else {
                            cw
                        };
                    }
                    if h <= 1.0 {
                        h = ch;
                    }
                }
                if w <= 1.0 {
                    w = 64.0;
                }
                if h <= 1.0 {
                    h = 32.0;
                }
                Some(MeterKind::Bitmap {
                    measure_name,
                    image_path,
                    frames,
                    extend,
                    digits,
                    zero_frame,
                    align_h,
                    separation,
                    alpha,
                    tint,
                })
            }
            "button" => {
                let image_path = sec_get(&sec, "ButtonImage", &vars).and_then(|raw| {
                    let clean = unquote_rainmeter(&raw).replace('/', "\\");
                    if clean.is_empty() {
                        return None;
                    }
                    let cand = if Path::new(&clean).is_absolute() {
                        PathBuf::from(&clean)
                    } else {
                        ini_dir.join(&clean)
                    };
                    if cand.is_file() {
                        Some(cand)
                    } else {
                        let alt = resources_dir.join(&clean);
                        alt.is_file().then_some(alt)
                    }
                });
                let alpha = sec_get(&sec, "ImageAlpha", &vars)
                    .map(|v| eval_simple_f32(&v).clamp(0.0, 255.0) as u8)
                    .unwrap_or(255);
                let tint = sec_get_raw(&sec, "ImageTint")
                    .and_then(|raw| parse_color_role(raw, &vars));
                if (w <= 1.0 || h <= 1.0) && image_path.is_some() {
                    if let Some((nw, nh)) = image_path.as_deref().and_then(probe_image_dimensions) {
                        let cw = (nw / 3.0).max(8.0);
                        if w <= 1.0 {
                            w = cw;
                        }
                        if h <= 1.0 {
                            h = nh;
                        }
                    }
                }
                if w <= 1.0 {
                    w = 32.0;
                }
                if h <= 1.0 {
                    h = 32.0;
                }
                if action.is_none() {
                    action = Some(MediaAction::HoverOnly);
                }
                Some(MeterKind::Button {
                    image_path,
                    alpha,
                    tint,
                })
            }
            other => {
                compat.skipped_items.push(format!("Meter:{}", other));
                None
            }
        };

        if let Some(kind) = kind {
            // Track Rainmeter previous-meter geometry (`r` = prev top-left, `R` = prev right/bottom)
            let (bound_r, bound_b) = match &kind {
                MeterKind::String { align_h, align_v, .. } => {
                    let r = match align_h {
                        AlignH::Center => x + w * 0.5,
                        AlignH::Right => x,
                        AlignH::Left => x + w,
                    };
                    let b = match align_v {
                        AlignV::Center => y + h * 0.5,
                        AlignV::Bottom => y,
                        AlignV::Top => y + h,
                    };
                    (r, b)
                }
                MeterKind::Roundline {
                    center_anchored: true,
                    line_length,
                    ..
                } => (x + line_length, y + line_length),
                _ => (x + w, y + h),
            };
            prev_x = x;
            prev_y = y;
            prev_r = bound_r;
            prev_b = bound_b;

            meters.push(SkinMeter {
                name: sec.name.clone(),
                x,
                y,
                x_expr,
                y_expr,
                w,
                h,
                hidden,
                action,
                click_bangs,
                hover_show,
                hover_hide,
                groups,
                container,
                is_container_mask: false,
                kind,
            });
            compat.meters_loaded += 1;
        }
    }

    if meters.is_empty() {
        return Err("No supported Rainmeter meters found in .ini".to_string());
    }

    // Auto-layout Lua-generated bare vertical bar visualizers (e.g. Fountain of Colors before
    // Lua runs) when >= 8 `Meter=Bar` meters sit stacked at (0,0) and `[Variables]` defines
    // `BarWidth`/`BarHeight`/`BarGap`.
    let stacked_bars = meters
        .iter()
        .filter(|m| {
            matches!(m.kind, MeterKind::Bar { vertical: false, .. })
                && m.x == 0.0
                && m.y == 0.0
                && (m.w - 180.0).abs() < 0.1
                && (m.h - 8.0).abs() < 0.1
        })
        .count();
    if stacked_bars >= 8 && vars.contains_key("barwidth") && vars.contains_key("barheight") {
        let bw = vars
            .get("barwidth")
            .map(|v| eval_simple_f32(&expand_vars(v, &vars)).clamp(3.0, 48.0))
            .unwrap_or(10.0);
        let bgap = vars
            .get("bargap")
            .map(|v| eval_simple_f32(&expand_vars(v, &vars)).clamp(1.0, 32.0))
            .unwrap_or(4.0);
        let bh = vars
            .get("barheight")
            .map(|v| eval_simple_f32(&expand_vars(v, &vars)).clamp(40.0, 420.0))
            .unwrap_or(200.0);
        let pal_col = vars
            .get("palettecolor1")
            .and_then(|v| parse_color_role(v, &vars))
            .unwrap_or(SkinColorRole::Accent(255));
        let mut bi = 0usize;
        for m in &mut meters {
            if let MeterKind::Bar {
                ref mut vertical,
                ref mut bar_color,
                ref mut corner_radius,
                ..
            } = m.kind
            {
                m.x = (bi as f32) * (bw + bgap);
                m.y = 0.0;
                m.w = bw;
                m.h = bh;
                *vertical = true;
                *bar_color = pal_col;
                *corner_radius = (bw * 0.4).clamp(1.0, 8.0);
                bi += 1;
            }
        }
    }

    // Mark any meter referenced via `Container=<Name>` as a non-drawn clip mask
    let container_names: Vec<String> = meters
        .iter()
        .filter_map(|m| m.container.as_ref().map(|c| c.to_ascii_lowercase()))
        .collect();
    for m in &mut meters {
        if container_names.iter().any(|c| c == &m.name.to_ascii_lowercase()) {
            m.is_container_mask = true;
        }
    }

    // Propagate safe click actions from hidden hover twins (e.g. `MeterIcon1` -> `MeterIcon1Hover`)
    let meter_actions: HashMap<String, MediaAction> = meters
        .iter()
        .filter_map(|m| m.action.map(|a| (m.name.to_ascii_lowercase(), a)))
        .collect();
    let mut hover_targeted: Vec<String> = Vec::new();
    for m in &mut meters {
        if !m.hover_show.is_empty() {
            for target in &m.hover_show {
                if !hover_targeted.contains(target) {
                    hover_targeted.push(target.clone());
                }
                if m.action.is_none() {
                    if let Some(&act) = meter_actions.get(target) {
                        m.action = Some(act);
                    }
                }
            }
            if m.action.is_none() {
                m.action = Some(MediaAction::HoverOnly);
            }
        }
    }

    // Compute tight bounding box across all active/hover/mask meters (handling rotation, negative heights & alignments)
    let mut min_x = 0.0f32;
    let mut min_y = 0.0f32;
    let mut max_r = 0.0f32;
    let mut max_b = 0.0f32;
    let container_rects: HashMap<String, (f32, f32, f32, f32)> = meters
        .iter()
        .filter(|m| m.is_container_mask)
        .map(|m| (m.name.to_ascii_lowercase(), (m.x, m.y, m.w, m.h)))
        .collect();

    for m in &meters {
        let (off_x, off_y) = m
            .container
            .as_ref()
            .and_then(|c| container_rects.get(&c.to_ascii_lowercase()).copied())
            .map(|(cx, cy, _, _)| (cx, cy))
            .unwrap_or((0.0, 0.0));
        let mx = m.x + off_x;
        let my = m.y + off_y;
        let (x0, y0, x1, y1) = match &m.kind {
            MeterKind::String {
                align_h,
                align_v,
                angle_rad,
                ..
            } => {
                let l = match align_h {
                    AlignH::Left => mx,
                    AlignH::Center => mx - m.w * 0.5,
                    AlignH::Right => mx - m.w,
                };
                let t = match align_v {
                    AlignV::Top => my,
                    AlignV::Center => my - m.h * 0.5,
                    AlignV::Bottom => my - m.h,
                };
                let r = l + m.w;
                let b = t + m.h;
                if angle_rad.abs() > 0.001 {
                    let (s, c) = angle_rad.sin_cos();
                    let corners = [(l, t), (r, t), (l, b), (r, b)];
                    let mut rx0 = f32::INFINITY;
                    let mut ry0 = f32::INFINITY;
                    let mut rx1 = f32::NEG_INFINITY;
                    let mut ry1 = f32::NEG_INFINITY;
                    for (px, py) in corners {
                        let dx = px - mx;
                        let dy = py - my;
                        let nx = mx + dx * c - dy * s;
                        let ny = my + dx * s + dy * c;
                        rx0 = rx0.min(nx);
                        ry0 = ry0.min(ny);
                        rx1 = rx1.max(nx);
                        ry1 = ry1.max(ny);
                    }
                    (rx0, ry0, rx1, ry1)
                } else {
                    (l, t, r, b)
                }
            }
            MeterKind::Roundline {
                center_anchored: true,
                line_length,
                ..
            } => (mx - line_length, my - line_length, mx + line_length, my + line_length),
            MeterKind::Shape { shapes, .. } if !shapes.is_empty() => {
                let mut sx0 = f32::INFINITY;
                let mut sy0 = f32::INFINITY;
                let mut sx1 = f32::NEG_INFINITY;
                let mut sy1 = f32::NEG_INFINITY;
                for sh in shapes {
                    match sh {
                        ShapePrimitive::Rectangle { x: rx, y: ry, w: rw, h: rh, .. } => {
                            sx0 = sx0.min(mx + *rx);
                            sy0 = sy0.min(my + *ry);
                            sx1 = sx1.max(mx + *rx + *rw);
                            sy1 = sy1.max(my + *ry + *rh);
                        }
                        ShapePrimitive::DynamicRect { x_expr, y_expr, w_expr, h_expr, .. } => {
                            for sample in [0.0f32, 1.0f32] {
                                let rx = eval_math_expr(x_expr, &|_| sample);
                                let ry = eval_math_expr(y_expr, &|_| sample);
                                let rw = eval_math_expr(w_expr, &|_| sample);
                                let rh = eval_math_expr(h_expr, &|_| sample);
                                let (ax0, ax1) = if rw < 0.0 { (rx + rw, rx) } else { (rx, rx + rw) };
                                let (ay0, ay1) = if rh < 0.0 { (ry + rh, ry) } else { (ry, ry + rh) };
                                sx0 = sx0.min(mx + ax0);
                                sy0 = sy0.min(my + ay0);
                                sx1 = sx1.max(mx + ax1);
                                sy1 = sy1.max(my + ay1);
                            }
                        }
                        ShapePrimitive::Ellipse { cx, cy, rx, ry, .. } => {
                            sx0 = sx0.min(mx + *cx - *rx);
                            sy0 = sy0.min(my + *cy - *ry);
                            sx1 = sx1.max(mx + *cx + *rx);
                            sy1 = sy1.max(my + *cy + *ry);
                        }
                        ShapePrimitive::Line { x1, y1, x2, y2, .. } => {
                            sx0 = sx0.min(mx + x1.min(*x2));
                            sy0 = sy0.min(my + y1.min(*y2));
                            sx1 = sx1.max(mx + x1.max(*x2));
                            sy1 = sy1.max(my + y1.max(*y2));
                        }
                        ShapePrimitive::Arc { x1, y1, x2, y2, rx, ry, .. } => {
                            sx0 = sx0.min(mx + x1.min(*x2) - *rx * 0.25);
                            sy0 = sy0.min(my + y1.min(*y2) - *ry * 0.25);
                            sx1 = sx1.max(mx + x1.max(*x2) + *rx * 0.25);
                            sy1 = sy1.max(my + y1.max(*y2) + *ry * 0.25);
                        }
                        ShapePrimitive::Path { start, segments, .. } => {
                            sx0 = sx0.min(mx + start.0);
                            sy0 = sy0.min(my + start.1);
                            sx1 = sx1.max(mx + start.0);
                            sy1 = sy1.max(my + start.1);
                            for seg in segments {
                                let (px, py) = match *seg {
                                    PathSeg::LineTo(x, y)
                                    | PathSeg::QuadTo { x, y, .. }
                                    | PathSeg::CubicTo { x, y, .. }
                                    | PathSeg::ArcTo { x, y, .. } => (x, y),
                                };
                                sx0 = sx0.min(mx + px);
                                sy0 = sy0.min(my + py);
                                sx1 = sx1.max(mx + px);
                                sy1 = sy1.max(my + py);
                            }
                        }
                        ShapePrimitive::Combine { .. } => {}
                    }
                }
                if sx0.is_finite() { (sx0, sy0, sx1, sy1) } else { (mx, my, mx + m.w, my + m.h) }
            }
            _ => (mx, my, mx + m.w, my + m.h),
        };
        let is_hover_visible = hover_targeted
            .iter()
            .any(|t| t == &m.name.to_ascii_lowercase())
            || m.groups.iter().any(|g| hover_groups.contains(g));
        if !m.hidden || m.is_container_mask || is_hover_visible {
            min_x = min_x.min(x0);
            min_y = min_y.min(y0);
            max_r = max_r.max(x1);
            max_b = max_b.max(y1);
        }
    }

    let origin_offset_x = if explicit_w.is_some() { 0.0 } else { (-min_x).max(0.0) };
    let origin_offset_y = if explicit_h.is_some() { 0.0 } else { (-min_y).max(0.0) };

    let font_files = collect_skin_fonts(skin_root, &resources_dir);
    compat.fonts_loaded = font_files.len();

    let width = explicit_w
        .unwrap_or_else(|| (max_r + origin_offset_x + 14.0).clamp(120.0, 1280.0));
    let height = explicit_h
        .unwrap_or_else(|| (max_b + origin_offset_y + 14.0).clamp(44.0, 880.0));

    Ok(ParsedSkin {
        id: skin_id.to_string(),
        name: meta_name,
        author: meta_author,
        description: meta_desc,
        root_dir: skin_root.to_path_buf(),
        ini_path: ini_path.to_path_buf(),
        width,
        height,
        origin_offset_x,
        origin_offset_y,
        default_text_rgb,
        default_accent_rgb,
        font_files,
        hover_groups,
        base_vars: vars,
        options,
        measures,
        meters,
        uses_audio,
        uses_media,
        uses_cover,
        uses_telemetry,
        has_continuous_motion,
        compat,
    })
}

// =================================================================================================
// Live Measure Evaluation
// =================================================================================================

fn day_of_year(year: u16, month: u16, day: u16) -> u32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let mdays = [
        31u32,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut sum = 0u32;
    for &d in mdays.iter().take(month.saturating_sub(1).min(11) as usize) {
        sum += d;
    }
    sum + day as u32
}

fn format_strftime(fmt: &str, use_24h: bool) -> String {
    let st = unsafe { GetLocalTime() };
    let h24 = st.wHour as u32;
    let h12 = match h24 % 12 {
        0 => 12,
        n => n,
    };
    let ampm = if h24 >= 12 { "PM" } else { "AM" };
    let weekdays = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let weekdays_s = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let months_s = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let wd = (st.wDayOfWeek as usize).min(6);
    let mo = (st.wMonth as usize).saturating_sub(1).min(11);
    let doy = day_of_year(st.wYear, st.wMonth, st.wDay);

    let mut out = String::with_capacity(fmt.len() + 12);
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let mut no_pad = false;
            if chars.peek() == Some(&'#') || chars.peek() == Some(&'-') {
                no_pad = true;
                chars.next();
            }
            if let Some(code) = chars.next() {
                match code {
                    'H' => {
                        let v = if use_24h { h24 } else { h12 };
                        if no_pad { out.push_str(&format!("{}", v)); } else { out.push_str(&format!("{:02}", v)); }
                    }
                    'k' => out.push_str(&format!("{}", if use_24h { h24 } else { h12 })),
                    'I' => {
                        if no_pad { out.push_str(&format!("{}", h12)); } else { out.push_str(&format!("{:02}", h12)); }
                    }
                    'l' => out.push_str(&format!("{}", h12)),
                    'M' => {
                        if no_pad { out.push_str(&format!("{}", st.wMinute)); } else { out.push_str(&format!("{:02}", st.wMinute)); }
                    }
                    'S' => {
                        if no_pad { out.push_str(&format!("{}", st.wSecond)); } else { out.push_str(&format!("{:02}", st.wSecond)); }
                    }
                    'p' => out.push_str(ampm),
                    'P' => out.push_str(&ampm.to_ascii_lowercase()),
                    'A' => out.push_str(weekdays[wd]),
                    'a' => out.push_str(weekdays_s[wd]),
                    'B' => out.push_str(months[mo]),
                    'b' | 'h' => out.push_str(months_s[mo]),
                    'd' => {
                        if no_pad { out.push_str(&format!("{}", st.wDay)); } else { out.push_str(&format!("{:02}", st.wDay)); }
                    }
                    'e' => out.push_str(&format!("{}", st.wDay)),
                    'm' => {
                        if no_pad { out.push_str(&format!("{}", st.wMonth)); } else { out.push_str(&format!("{:02}", st.wMonth)); }
                    }
                    'j' => {
                        if no_pad { out.push_str(&format!("{}", doy)); } else { out.push_str(&format!("{:03}", doy)); }
                    }
                    'w' => out.push_str(&format!("{}", st.wDayOfWeek)),
                    'u' => out.push_str(&format!("{}", if st.wDayOfWeek == 0 { 7 } else { st.wDayOfWeek })),
                    'U' | 'W' => {
                        let wk = (doy + 6 - (st.wDayOfWeek as u32)) / 7;
                        if no_pad { out.push_str(&format!("{}", wk)); } else { out.push_str(&format!("{:02}", wk)); }
                    }
                    'Y' => out.push_str(&format!("{:04}", st.wYear)),
                    'y' => out.push_str(&format!("{:02}", st.wYear % 100)),
                    'T' => out.push_str(&format!("{:02}:{:02}:{:02}", h24, st.wMinute, st.wSecond)),
                    'R' => out.push_str(&format!("{:02}:{:02}", h24, st.wMinute)),
                    'x' => out.push_str(&format!("{:02}/{:02}/{:04}", st.wMonth, st.wDay, st.wYear)),
                    'X' => {
                        if use_24h {
                            out.push_str(&format!("{:02}:{:02}", h24, st.wMinute));
                        } else {
                            out.push_str(&format!("{:02}:{:02}", h12, st.wMinute));
                        }
                    }
                    '%' => out.push('%'),
                    other => {
                        out.push('%');
                        out.push(other);
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn query_disk_used_pct(drive: &str) -> f32 {
    static DISK_CACHE: OnceLock<Mutex<(u64, f32)>> = OnceLock::new();
    let now_ms = unsafe { GetTickCount64() };
    let cache = DISK_CACHE.get_or_init(|| Mutex::new((0, 50.0)));
    if let Ok(g) = cache.lock() {
        if now_ms.saturating_sub(g.0) < 15_000 && g.0 != 0 {
            return g.1;
        }
    }
    let root = if drive.ends_with('\\') {
        drive.to_string()
    } else {
        format!("{}\\", drive)
    };
    let w = to_wide(&root);
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let pct = unsafe {
        if GetDiskFreeSpaceExW(
            PCWSTR(w.as_ptr()),
            Some(&mut avail),
            Some(&mut total),
            Some(&mut free),
        )
        .is_ok()
            && total > 0
        {
            ((total.saturating_sub(free)) as f64 / total as f64 * 100.0) as f32
        } else {
            50.0
        }
    };
    if let Ok(mut g) = cache.lock() {
        *g = (now_ms, pct);
    }
    pct
}

struct EvaluatedMeasure {
    num: f32,
    pct: f32, // 0.0..=1.0
    text: String,
}

fn evaluate_measures(skin: &ParsedSkin, live: &RainmeterLiveData<'_>) -> HashMap<String, EvaluatedMeasure> {
    let mut map: HashMap<String, EvaluatedMeasure> = HashMap::with_capacity(skin.measures.len());
    let st = unsafe { GetLocalTime() };
    let secs_of_day =
        (st.wHour as f32) * 3600.0 + (st.wMinute as f32) * 60.0 + (st.wSecond as f32);

    let skin_controls_hour = skin.options.iter().any(|o| {
        o.key.eq_ignore_ascii_case("hourformat") || o.key.eq_ignore_ascii_case("clockformat")
    });
    let eff_use_24h = if skin_controls_hour { true } else { live.use_24h };

    for m in &skin.measures {
        if m.disabled {
            continue;
        }
        let mut ev = match &m.kind {
            MeasureKind::Time { format } => {
                if format.is_empty() {
                    EvaluatedMeasure {
                        num: secs_of_day,
                        pct: ((st.wSecond as f32) / 60.0).clamp(0.0, 1.0),
                        text: format!("{:02}:{:02}", st.wHour, st.wMinute),
                    }
                } else {
                    let txt = format_strftime(format, eff_use_24h);
                    let num = txt.trim().parse::<f32>().unwrap_or(secs_of_day);
                    let pct = if format == "%S" || format == "%#S" {
                        st.wSecond as f32 / 60.0
                    } else if format == "%M" || format == "%#M" {
                        st.wMinute as f32 / 60.0
                    } else if format == "%H" || format == "%#H" {
                        st.wHour as f32 / 24.0
                    } else if format == "%I" || format == "%#I" {
                        (st.wHour % 12) as f32 / 12.0
                    } else {
                        (st.wSecond as f32) / 60.0
                    };
                    EvaluatedMeasure {
                        num,
                        pct: pct.clamp(0.0, 1.0),
                        text: txt,
                    }
                }
            }
            MeasureKind::Cpu => {
                let v = live.cpu_pct.clamp(0.0, 100.0);
                EvaluatedMeasure {
                    num: v,
                    pct: v / 100.0,
                    text: format!("{:.0}", v),
                }
            }
            MeasureKind::Memory { invert } => {
                let raw = live.ram_pct.clamp(0.0, 100.0);
                let v = if *invert { 100.0 - raw } else { raw };
                EvaluatedMeasure {
                    num: v,
                    pct: v / 100.0,
                    text: format!("{:.0}", v),
                }
            }
            MeasureKind::Battery => {
                let v = live.bat_pct.clamp(0.0, 100.0);
                EvaluatedMeasure {
                    num: v,
                    pct: v / 100.0,
                    text: format!("{:.0}", v),
                }
            }
            MeasureKind::Uptime => {
                let secs = unsafe { GetTickCount64() } / 1000;
                let hrs = secs / 3600;
                let mins = (secs % 3600) / 60;
                EvaluatedMeasure {
                    num: secs as f32,
                    pct: ((mins as f32) / 60.0).clamp(0.0, 1.0),
                    text: format!("{}h {:02}m", hrs, mins),
                }
            }
            MeasureKind::FreeDiskSpace { drive, invert } => {
                let used = query_disk_used_pct(drive);
                let v = if *invert { used } else { 100.0 - used }.clamp(0.0, 100.0);
                EvaluatedMeasure {
                    num: v,
                    pct: v / 100.0,
                    text: format!("{:.0}", v),
                }
            }
            MeasureKind::NetIn => {
                let bytes = if live.is_preview { 184_000.0 } else { 0.0 };
                EvaluatedMeasure {
                    num: bytes,
                    pct: if live.is_preview { 0.38 } else { 0.0 },
                    text: if live.is_preview { "184 KB".to_string() } else { "0 B".to_string() },
                }
            }
            MeasureKind::NetOut => {
                let bytes = if live.is_preview { 42_000.0 } else { 0.0 };
                EvaluatedMeasure {
                    num: bytes,
                    pct: if live.is_preview { 0.16 } else { 0.0 },
                    text: if live.is_preview { "42 KB".to_string() } else { "0 B".to_string() },
                }
            }
            MeasureKind::Calc {
                formula,
                min_val,
                max_val,
                explicit_range,
            } => {
                let num = eval_math_expr(formula, &|name| {
                    map.get(&name.to_ascii_lowercase())
                        .map(|e| e.num)
                        .unwrap_or(0.0)
                });
                let pct = if *explicit_range {
                    let span = (max_val - min_val).abs().max(1e-5);
                    ((num - min_val) / span).clamp(0.0, 1.0)
                } else if (0.0..=1.0).contains(&num) {
                    num
                } else {
                    (num / 100.0).clamp(0.0, 1.0)
                };
                EvaluatedMeasure {
                    num,
                    pct,
                    text: format!("{:.0}", num),
                }
            }
            MeasureKind::StaticString { text } => EvaluatedMeasure {
                num: text.trim().parse::<f32>().unwrap_or(0.0),
                pct: 0.0,
                text: text.clone(),
            },
            MeasureKind::Weather { field } => {
                let tc = live.weather_temp_c;
                let tf = tc * 1.8 + 32.0;
                let cond_str = if live.weather_cond.is_empty() {
                    "Clear"
                } else {
                    live.weather_cond
                };
                let is_night = st.wHour >= 19 || st.wHour < 6;
                match field {
                    WeatherField::TempC => EvaluatedMeasure {
                        num: tc,
                        pct: ((tc + 10.0) / 55.0).clamp(0.0, 1.0),
                        text: format!("{:.0}°C", tc),
                    },
                    WeatherField::TempF => EvaluatedMeasure {
                        num: tf,
                        pct: ((tf - 10.0) / 100.0).clamp(0.0, 1.0),
                        text: format!("{:.0}°F", tf),
                    },
                    WeatherField::TempNumC => EvaluatedMeasure {
                        num: tc,
                        pct: ((tc + 10.0) / 55.0).clamp(0.0, 1.0),
                        text: format!("{:.0}", tc),
                    },
                    WeatherField::TempNumF => EvaluatedMeasure {
                        num: tf,
                        pct: ((tf - 10.0) / 100.0).clamp(0.0, 1.0),
                        text: format!("{:.0}", tf),
                    },
                    WeatherField::TempHighC => {
                        let hi = tc + 3.0;
                        EvaluatedMeasure {
                            num: hi,
                            pct: ((hi + 10.0) / 55.0).clamp(0.0, 1.0),
                            text: format!("{:.0}", hi),
                        }
                    }
                    WeatherField::TempHighF => {
                        let hi = tf + 5.0;
                        EvaluatedMeasure {
                            num: hi,
                            pct: ((hi - 10.0) / 100.0).clamp(0.0, 1.0),
                            text: format!("{:.0}", hi),
                        }
                    }
                    WeatherField::TempLowC => {
                        let lo = tc - 4.0;
                        EvaluatedMeasure {
                            num: lo,
                            pct: ((lo + 10.0) / 55.0).clamp(0.0, 1.0),
                            text: format!("{:.0}", lo),
                        }
                    }
                    WeatherField::TempLowF => {
                        let lo = tf - 7.0;
                        EvaluatedMeasure {
                            num: lo,
                            pct: ((lo - 10.0) / 100.0).clamp(0.0, 1.0),
                            text: format!("{:.0}", lo),
                        }
                    }
                    WeatherField::UnitC => EvaluatedMeasure {
                        num: 0.0,
                        pct: 0.0,
                        text: "C".to_string(),
                    },
                    WeatherField::UnitF => EvaluatedMeasure {
                        num: 0.0,
                        pct: 0.0,
                        text: "F".to_string(),
                    },
                    WeatherField::City => EvaluatedMeasure {
                        num: 0.0,
                        pct: 0.0,
                        text: if live.weather_city.is_empty() {
                            "Local Sky".to_string()
                        } else {
                            live.weather_city.to_string()
                        },
                    },
                    WeatherField::Condition => EvaluatedMeasure {
                        num: 0.0,
                        pct: 0.0,
                        text: cond_str.to_string(),
                    },
                    WeatherField::IconCode => {
                        let (wcode, _, _) = weather_icon_codes(cond_str, is_night);
                        EvaluatedMeasure {
                            num: wcode.parse::<f32>().unwrap_or(32.0),
                            pct: 0.0,
                            text: wcode.to_string(),
                        }
                    }
                    WeatherField::WindKph => EvaluatedMeasure {
                        num: 11.0,
                        pct: 0.18,
                        text: "11".to_string(),
                    },
                    WeatherField::WindMph => EvaluatedMeasure {
                        num: 7.0,
                        pct: 0.18,
                        text: "7".to_string(),
                    },
                    WeatherField::Humidity => EvaluatedMeasure {
                        num: 54.0,
                        pct: 0.54,
                        text: "54".to_string(),
                    },
                }
            }
            MeasureKind::SysInfo { info_type } => match info_type.as_str() {
                "internet_connectivity" | "lan_connectivity" => EvaluatedMeasure {
                    num: 1.0,
                    pct: 1.0,
                    text: "1".to_string(),
                },
                "os_version" => EvaluatedMeasure {
                    num: 11.0,
                    pct: 1.0,
                    text: "Windows 11".to_string(),
                },
                "os_bits" => EvaluatedMeasure {
                    num: 64.0,
                    pct: 1.0,
                    text: "64".to_string(),
                },
                "computer_name" | "host_name" => EvaluatedMeasure {
                    num: 0.0,
                    pct: 0.0,
                    text: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".to_string()),
                },
                "user_name" => EvaluatedMeasure {
                    num: 0.0,
                    pct: 0.0,
                    text: std::env::var("USERNAME").unwrap_or_else(|_| "User".to_string()),
                },
                "work_area_width" | "screen_size_width" => EvaluatedMeasure {
                    num: 1920.0,
                    pct: 1.0,
                    text: "1920".to_string(),
                },
                "work_area_height" | "screen_size_height" => EvaluatedMeasure {
                    num: 1080.0,
                    pct: 1.0,
                    text: "1080".to_string(),
                },
                "num_monitors" => EvaluatedMeasure {
                    num: 1.0,
                    pct: 1.0,
                    text: "1".to_string(),
                },
                "timezone_standard_name" | "timezone_daylight_name" => EvaluatedMeasure {
                    num: 0.0,
                    pct: 0.0,
                    text: "Local".to_string(),
                },
                _ => EvaluatedMeasure {
                    num: 0.0,
                    pct: 0.0,
                    text: String::new(),
                },
            },
            MeasureKind::NowPlaying { field } => {
                let title = if live.media.title.trim().is_empty() {
                    if live.is_preview {
                        "Midnight Reverie"
                    } else {
                        "Nothing Playing"
                    }
                } else {
                    live.media.title.trim()
                };
                let artist = if live.media.artist.trim().is_empty() {
                    if live.is_preview {
                        "Autumn Sessions"
                    } else {
                        "Play any music or video"
                    }
                } else {
                    live.media.artist.trim()
                };
                let prog = if live.is_preview {
                    0.52
                } else if live.media.is_playing {
                    (0.18 + 0.72 * ((live.anim_phase * 0.06).fract())).clamp(0.05, 0.98)
                } else {
                    0.0
                };
                match field {
                    NowPlayingField::Title => EvaluatedMeasure {
                        num: 0.0,
                        pct: prog,
                        text: title.to_string(),
                    },
                    NowPlayingField::Artist => EvaluatedMeasure {
                        num: 0.0,
                        pct: prog,
                        text: artist.to_string(),
                    },
                    NowPlayingField::Album => EvaluatedMeasure {
                        num: 0.0,
                        pct: prog,
                        text: artist.to_string(),
                    },
                    NowPlayingField::State => {
                        let playing = live.media.is_playing || live.is_preview;
                        let text = if !m.substitute.is_empty() {
                            if playing { "1" } else { "2" }.to_string()
                        } else {
                            if playing { "⏸" } else { "▶" }.to_string()
                        };
                        EvaluatedMeasure {
                            num: if playing { 1.0 } else { 2.0 },
                            pct: if playing { 1.0 } else { 0.0 },
                            text,
                        }
                    }
                    NowPlayingField::Progress => EvaluatedMeasure {
                        num: prog * 100.0,
                        pct: prog,
                        text: format!("{:.0}", prog * 100.0),
                    },
                    NowPlayingField::Position => EvaluatedMeasure {
                        num: prog * 224.0,
                        pct: prog,
                        text: if live.is_preview {
                            "1:42".to_string()
                        } else if live.media.is_playing {
                            "LIVE".to_string()
                        } else {
                            "0:00".to_string()
                        },
                    },
                    NowPlayingField::Duration => EvaluatedMeasure {
                        num: 224.0,
                        pct: 1.0,
                        text: if live.is_preview {
                            "3:44".to_string()
                        } else if live.media.is_playing {
                            "NOW".to_string()
                        } else {
                            "0:00".to_string()
                        },
                    },
                    NowPlayingField::Cover => EvaluatedMeasure {
                        num: 0.0,
                        pct: 1.0,
                        text: String::new(),
                    },
                    NowPlayingField::Spin => {
                        let p = if live.is_preview {
                            0.08
                        } else if live.media.is_playing {
                            (live.anim_phase * 0.22).rem_euclid(1.0)
                        } else {
                            0.0
                        };
                        EvaluatedMeasure {
                            num: p * 360.0,
                            pct: p,
                            text: String::new(),
                        }
                    }
                }
            }
            MeasureKind::AudioLevel { band_pos } => {
                let v = if let Some(bp) = band_pos {
                    let n = live.bands.len();
                    if n == 0 {
                        0.0
                    } else if n == 1 {
                        live.bands[0]
                    } else {
                        let f = bp.clamp(0.0, 1.0) * ((n - 1) as f32);
                        let i0 = (f.floor() as usize).min(n - 1);
                        let i1 = (i0 + 1).min(n - 1);
                        let frac = f - (i0 as f32);
                        live.bands[i0] * (1.0 - frac) + live.bands[i1] * frac
                    }
                } else {
                    let sum: f32 = live.bands.iter().sum();
                    sum / (live.bands.len().max(1) as f32)
                }
                .clamp(0.0, 1.0);
                // Real Rainmeter AudioLevel returns 0.0..=1.0 numerically so Calc formulas work identically!
                EvaluatedMeasure {
                    num: v,
                    pct: v,
                    text: format!("{:.0}", v * 100.0),
                }
            }
        };

        for (from, to) in &m.substitute {
            if from.is_empty() {
                if ev.text.is_empty() {
                    ev.text = to.clone();
                }
                continue;
            }
            if m.regexp_substitute
                && (from.starts_with('^') || from.contains("(?") || from.contains(".*") || from.contains("\\"))
            {
                continue;
            }
            ev.text = ev.text.replace(from, to);
        }
        map.insert(m.name.to_ascii_lowercase(), ev);
    }

    map
}

// =================================================================================================
// Per-RT Image & Per-Skin Font Caches
// =================================================================================================

#[derive(Default, Clone)]
struct SkinInteractiveState {
    meter_vis: HashMap<String, bool>,
    group_vis: HashMap<String, bool>,
    vars: HashMap<String, String>,
    option_text: HashMap<String, String>,
    option_color: HashMap<String, SkinColorRole>,
}

static SKIN_CACHE_GEN: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static THREAD_SKIN_CACHE_GEN: Cell<u64> = const { Cell::new(0) };
    static SKIN_IMAGE_CACHE: RefCell<HashMap<(usize, String), ID2D1Bitmap>> =
        RefCell::new(HashMap::new());
    static SKIN_FONT_CACHE: RefCell<HashMap<String, Option<(IDWriteFontCollection, Vec<String>)>>> =
        RefCell::new(HashMap::new());
    static SKIN_GRAPH_HISTORY: RefCell<HashMap<String, (u64, Vec<f32>)>> =
        RefCell::new(HashMap::new());
    static SKIN_INTERACTIVE_STATE: RefCell<HashMap<String, SkinInteractiveState>> =
        RefCell::new(HashMap::new());
}

const DELETED_TOMBSTONE_FILE: &str = ".autumn-deleted";

fn bump_skin_cache_gen() {
    SKIN_CACHE_GEN.fetch_add(1, Ordering::Release);
}

fn sync_thread_skin_caches() {
    let cur = SKIN_CACHE_GEN.load(Ordering::Acquire);
    let seen = THREAD_SKIN_CACHE_GEN.with(|g| g.get());
    if seen != cur {
        SKIN_IMAGE_CACHE.with(|c| c.borrow_mut().clear());
        SKIN_FONT_CACHE.with(|c| c.borrow_mut().clear());
        SKIN_INTERACTIVE_STATE.with(|c| c.borrow_mut().clear());
        THREAD_SKIN_CACHE_GEN.with(|g| g.set(cur));
    }
}

fn clear_readonly_recursive(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if let Ok(meta) = fs::metadata(&p) {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(&p, perms);
                }
                if meta.is_dir() {
                    clear_readonly_recursive(&p);
                }
            }
        }
    }
}

fn reap_deleted_user_skins() {
    let root = user_skins_root_dir();
    if let Ok(rd) = fs::read_dir(&root) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() && p.join(DELETED_TOMBSTONE_FILE).exists() {
                clear_readonly_recursive(&p);
                let _ = fs::remove_dir_all(&p);
            }
        }
    }
}

fn apply_safe_bangs_to_state(
    skin: &ParsedSkin,
    bangs: &[SafeBang],
    state: &mut SkinInteractiveState,
) {
    for b in bangs {
        match b {
            SafeBang::ShowMeter(m) => {
                state.meter_vis.insert(m.clone(), true);
            }
            SafeBang::HideMeter(m) => {
                state.meter_vis.insert(m.clone(), false);
            }
            SafeBang::ToggleMeter(m) => {
                let default_vis = skin
                    .meters
                    .iter()
                    .find(|x| x.name.eq_ignore_ascii_case(m))
                    .map(|x| !x.hidden)
                    .unwrap_or(true);
                let cur = state.meter_vis.get(m).copied().unwrap_or(default_vis);
                state.meter_vis.insert(m.clone(), !cur);
            }
            SafeBang::ShowMeterGroup(g) => {
                state.group_vis.insert(g.clone(), true);
            }
            SafeBang::HideMeterGroup(g) => {
                state.group_vis.insert(g.clone(), false);
            }
            SafeBang::ToggleMeterGroup(g) => {
                let default_vis = skin
                    .meters
                    .iter()
                    .find(|x| x.groups.iter().any(|mg| mg == g))
                    .map(|x| !x.hidden)
                    .unwrap_or(true);
                let cur = state.group_vis.get(g).copied().unwrap_or(default_vis);
                state.group_vis.insert(g.clone(), !cur);
            }
            SafeBang::SetVariable(k, v) => {
                state.vars.insert(k.clone(), v.clone());
            }
            SafeBang::SetOptionText(m, txt) => {
                state.option_text.insert(m.clone(), txt.clone());
            }
            SafeBang::SetOptionColor(m, col) => {
                state.option_color.insert(m.clone(), *col);
            }
        }
    }
}

/// Executes safe declarative click bangs (`[!ToggleMeter]`, `[!ShowMeterGroup]`, `[!SetVariable]`, `[!SetOption]`)
/// for a clicked meter inside a parsed skin.
pub fn execute_skin_meter_bangs_for_parsed(skin: &ParsedSkin, meter_idx: u8) -> bool {
    let Some(meter) = skin.meters.get(meter_idx as usize) else {
        return false;
    };
    if meter.click_bangs.is_empty() {
        return false;
    }
    let key = skin.id.to_ascii_lowercase();
    SKIN_INTERACTIVE_STATE.with(|cell| {
        let mut map = cell.borrow_mut();
        let st = map.entry(key).or_default();
        apply_safe_bangs_to_state(skin, &meter.click_bangs, st);
    });
    true
}

/// Executes safe declarative click bangs for a clicked meter inside a loaded user skin.
pub fn execute_skin_meter_bangs(skin_id: &str, meter_idx: u8) -> bool {
    let Some(skin) = load_or_get_parsed_skin(skin_id) else {
        return false;
    };
    execute_skin_meter_bangs_for_parsed(&skin, meter_idx)
}

fn eval_measure_conditions(
    skin: &ParsedSkin,
    vals: &HashMap<String, EvaluatedMeasure>,
    base_state: &SkinInteractiveState,
) -> SkinInteractiveState {
    let mut out = base_state.clone();
    let lookup = |name: &str| -> f32 {
        vals.get(&name.to_ascii_lowercase())
            .map(|e| e.num)
            .unwrap_or(0.0)
    };
    for m in &skin.measures {
        if m.disabled || m.conditions.is_empty() {
            continue;
        }
        let mkey = m.name.to_ascii_lowercase();
        let ev_num = vals.get(&mkey).map(|e| e.num).unwrap_or(0.0);
        let ev_txt = vals.get(&mkey).map(|e| e.text.as_str()).unwrap_or("");
        for cond in &m.conditions {
            match cond {
                MeasureCondition::Expr {
                    cond_expr,
                    true_bangs,
                    false_bangs,
                } => {
                    let res = eval_math_expr(cond_expr, &lookup);
                    if res.abs() > 1e-6 {
                        apply_safe_bangs_to_state(skin, true_bangs, &mut out);
                    } else {
                        apply_safe_bangs_to_state(skin, false_bangs, &mut out);
                    }
                }
                MeasureCondition::Above { threshold, bangs } => {
                    if ev_num > *threshold {
                        apply_safe_bangs_to_state(skin, bangs, &mut out);
                    }
                }
                MeasureCondition::Below { threshold, bangs } => {
                    if ev_num < *threshold {
                        apply_safe_bangs_to_state(skin, bangs, &mut out);
                    }
                }
                MeasureCondition::Equal { threshold, bangs } => {
                    if (ev_num - *threshold).abs() <= 1e-4 {
                        apply_safe_bangs_to_state(skin, bangs, &mut out);
                    }
                }
                MeasureCondition::Match {
                    pattern,
                    match_bangs,
                    not_match_bangs,
                } => {
                    if match_simple_pattern(ev_txt, pattern) {
                        apply_safe_bangs_to_state(skin, match_bangs, &mut out);
                    } else {
                        apply_safe_bangs_to_state(skin, not_match_bangs, &mut out);
                    }
                }
            }
        }
    }
    out
}

fn push_and_read_graph_series(key: &str, cur_pct: f32, is_preview: bool) -> Vec<f32> {
    let cur = cur_pct.clamp(0.0, 1.0);
    if is_preview {
        // Deterministic rich wave anchored near `cur` for clean preview thumbnails
        let mut h = 2166136261u32;
        for b in key.bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(16777619);
        }
        let ph = (h % 1000) as f32 * 0.01;
        return (0..48)
            .map(|i| {
                let t = i as f32 / 47.0;
                let wave = (t * 8.5 + ph).sin() * 0.16 + (t * 19.0 + ph * 1.7).cos() * 0.08;
                let base = cur * (0.65 + 0.35 * t);
                (base + wave).clamp(0.06, 0.96)
            })
            .collect();
    }
    let now_ms = unsafe { GetTickCount64() };
    SKIN_GRAPH_HISTORY.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() > 64 {
            map.clear();
        }
        let entry = map.entry(key.to_string()).or_insert_with(|| {
            let mut seed = Vec::with_capacity(48);
            for i in 0..24 {
                let f = i as f32 / 23.0;
                let jitter = ((i as f32 * 0.7).sin() * 0.04) * (1.0 - f);
                seed.push((cur * (0.75 + 0.25 * f) + jitter).clamp(0.02, 0.98));
            }
            (now_ms, seed)
        });
        if now_ms.saturating_sub(entry.0) >= 250 {
            entry.0 = now_ms;
            entry.1.push(cur);
            if entry.1.len() > 64 {
                let drop_n = entry.1.len() - 64;
                entry.1.drain(0..drop_n);
            }
        } else if let Some(last) = entry.1.last_mut() {
            *last = *last * 0.65 + cur * 0.35;
        }
        entry.1.clone()
    })
}

fn compute_shape_transform_matrix(
    mx: f32,
    my: f32,
    scale: f32,
    default_anchor: (f32, f32),
    xf: Option<ShapeTransform>,
) -> Option<Matrix3x2> {
    let xf = xf?;
    if xf.is_identity() {
        return None;
    }
    let (ax, ay) = match xf.anchor {
        Some((x, y)) => (mx + x * scale, my + y * scale),
        None => default_anchor,
    };
    let (s, c) = xf.rotate_deg.to_radians().sin_cos();
    let sx = xf.scale_x;
    let sy = xf.scale_y;
    let ox = xf.offset_x * scale;
    let oy = xf.offset_y * scale;
    // Scale around (ax, ay) -> Rotate around (ax, ay) -> Translate by (ox, oy)
    let m11 = sx * c;
    let m12 = sx * s;
    let m21 = -sy * s;
    let m22 = sy * c;
    let m31 = ax + ox - ax * m11 - ay * m21;
    let m32 = ay + oy - ax * m12 - ay * m22;
    Some(Matrix3x2 {
        M11: m11,
        M12: m12,
        M21: m21,
        M22: m22,
        M31: m31,
        M32: m32,
    })
}

unsafe fn push_shape_transform(
    rt: &ID2D1RenderTarget,
    mx: f32,
    my: f32,
    scale: f32,
    default_anchor: (f32, f32),
    xf: Option<ShapeTransform>,
) -> Option<Matrix3x2> {
    let mat = compute_shape_transform_matrix(mx, my, scale, default_anchor, xf)?;
    let mut prev = Matrix3x2::identity();
    rt.GetTransform(&mut prev);
    rt.SetTransform(&(mat * prev));
    Some(prev)
}

pub fn evict_user_skin_rt(rt: &ID2D1RenderTarget) {
    let rt_ptr = rt.as_raw() as usize;
    SKIN_IMAGE_CACHE.with(|c| {
        c.borrow_mut().retain(|(ptr, _), _| *ptr != rt_ptr);
    });
}

pub fn clear_user_skin_render_caches() {
    bump_skin_cache_gen();
    SKIN_IMAGE_CACHE.with(|c| c.borrow_mut().clear());
    SKIN_FONT_CACHE.with(|c| c.borrow_mut().clear());
    SKIN_INTERACTIVE_STATE.with(|c| c.borrow_mut().clear());
    let cur = SKIN_CACHE_GEN.load(Ordering::Acquire);
    THREAD_SKIN_CACHE_GEN.with(|g| g.set(cur));
}

unsafe fn load_skin_image_bitmap(
    rt: &ID2D1RenderTarget,
    path: &Path,
    tint_rgb: Option<(u8, u8, u8)>,
) -> Option<ID2D1Bitmap> {
    let rt_ptr = rt.as_raw() as usize;
    let tint_tag = match tint_rgb {
        Some((r, g, b)) => format!("#{:02x}{:02x}{:02x}", r, g, b),
        None => String::new(),
    };
    let key = (
        rt_ptr,
        format!("{}{}", path.to_string_lossy().to_ascii_lowercase(), tint_tag),
    );
    if let Some(bmp) = SKIN_IMAGE_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(bmp);
    }
    let wic: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let wpath = to_wide(&path.to_string_lossy());
    let dec = wic
        .CreateDecoderFromFilename(
            PCWSTR(wpath.as_ptr()),
            None,
            windows::Win32::Foundation::GENERIC_READ,
            WICDecodeMetadataCacheOnLoad,
        )
        .ok()?;
    let frame = dec.GetFrame(0).ok()?;
    let conv = wic.CreateFormatConverter().ok()?;
    conv.Initialize(
        &frame,
        &GUID_WICPixelFormat32bppPBGRA,
        WICBitmapDitherTypeNone,
        None,
        0.0,
        WICBitmapPaletteTypeCustom,
    )
    .ok()?;
    let bmp = if let Some((tr, tg, tb)) = tint_rgb {
        let mut bw = 0u32;
        let mut bh = 0u32;
        if conv.GetSize(&mut bw, &mut bh).is_ok() && bw > 0 && bh > 0 && bw <= 4096 && bh <= 4096 {
            let stride = bw * 4;
            let mut buf = vec![0u8; (stride * bh) as usize];
            if conv.CopyPixels(std::ptr::null(), stride, &mut buf).is_ok() {
                for px in buf.chunks_exact_mut(4) {
                    // Premultiplied BGRA: multiply RGB by tint/255 cleanly
                    px[0] = ((px[0] as u16 * tb as u16) / 255) as u8;
                    px[1] = ((px[1] as u16 * tg as u16) / 255) as u8;
                    px[2] = ((px[2] as u16 * tr as u16) / 255) as u8;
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
                    D2D_SIZE_U { width: bw, height: bh },
                    Some(buf.as_ptr() as *const std::ffi::c_void),
                    stride,
                    &props,
                )
                .ok()?
            } else {
                rt.CreateBitmapFromWicBitmap(&conv, None).ok()?
            }
        } else {
            rt.CreateBitmapFromWicBitmap(&conv, None).ok()?
        }
    } else {
        rt.CreateBitmapFromWicBitmap(&conv, None).ok()?
    };
    SKIN_IMAGE_CACHE.with(|c| {
        let mut m = c.borrow_mut();
        if m.len() > 96 {
            m.clear();
        }
        m.insert(key, bmp.clone());
    });
    Some(bmp)
}

fn strip_font_weight_suffix(face: &str) -> (&str, Option<u16>, bool) {
    let mut base = face.trim();
    let mut inferred_w: Option<u16> = None;
    let mut inferred_italic = false;
    let suffixes: &[(&str, Option<u16>, bool)] = &[
        (" extralight", Some(200), false),
        (" extra light", Some(200), false),
        (" ultralight", Some(200), false),
        (" ultra light", Some(200), false),
        (" semibold", Some(600), false),
        (" semi bold", Some(600), false),
        (" demibold", Some(600), false),
        (" extrabold", Some(800), false),
        (" extra bold", Some(800), false),
        (" ultrabold", Some(800), false),
        (" heavy", Some(900), false),
        (" black", Some(900), false),
        (" bold", Some(700), false),
        (" medium", Some(500), false),
        (" regular", Some(400), false),
        (" normal", Some(400), false),
        (" book", Some(400), false),
        (" light", Some(300), false),
        (" thin", Some(100), false),
        (" hairline", Some(100), false),
        (" italic", None, true),
        (" oblique", None, true),
    ];
    loop {
        let low = base.to_ascii_lowercase();
        let mut matched = false;
        for &(suf, w, it) in suffixes {
            if low.ends_with(suf) && base.len() > suf.len() {
                base = base[..base.len() - suf.len()]
                    .trim_end_matches(|c: char| c == ' ' || c == '-' || c == '_');
                if inferred_w.is_none() {
                    inferred_w = w;
                }
                if it {
                    inferred_italic = true;
                }
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }
    (base, inferred_w, inferred_italic)
}

fn alnum_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn match_bundled_font_family<'a>(
    families: &'a [String],
    req: &str,
    stripped: &str,
) -> Option<&'a str> {
    if families.is_empty() {
        return None;
    }
    // 1. Exact case-insensitive match on full requested face
    if let Some(f) = families.iter().find(|f| f.eq_ignore_ascii_case(req)) {
        return Some(f.as_str());
    }
    // 2. Exact case-insensitive match on weight-stripped base name (e.g. "Montserrat Light" -> "Montserrat")
    if let Some(f) = families.iter().find(|f| f.eq_ignore_ascii_case(stripped)) {
        return Some(f.as_str());
    }
    // 3. Space/punctuation-insensitive match (e.g. "avita.outline" vs "avita outline")
    let k_req = alnum_key(req);
    let k_str = alnum_key(stripped);
    if !k_req.is_empty() {
        if let Some(f) = families.iter().find(|f| {
            let kf = alnum_key(f);
            kf == k_req || kf == k_str
        }) {
            return Some(f.as_str());
        }
    }
    // 4. Shortest bundled family starting with `stripped` (e.g. "Avita Outline Outline" for
    //    "avita outline black", or "Atyan Dsegh regular" for "Atyan Dsegh")
    if !k_str.is_empty() {
        if let Some(best) = families
            .iter()
            .filter(|f| alnum_key(f).starts_with(&k_str))
            .min_by_key(|f| f.len())
        {
            return Some(best.as_str());
        }
    }
    // 5. Longest bundled family that prefixes `req` (e.g. "Tall Films" for "Tall Films Expanded")
    if let Some(best) = families
        .iter()
        .filter(|f| {
            let kf = alnum_key(f);
            !kf.is_empty() && k_req.starts_with(&kf)
        })
        .max_by_key(|f| f.len())
    {
        return Some(best.as_str());
    }
    None
}

unsafe fn get_skin_font_collection(
    dw: &IDWriteFactory,
    skin: &ParsedSkin,
) -> Option<(IDWriteFontCollection, Vec<String>)> {
    if skin.font_files.is_empty() {
        return None;
    }
    let key = skin.id.to_ascii_lowercase();
    if let Some(existing) = SKIN_FONT_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return existing;
    }
    let built = (|| -> Option<(IDWriteFontCollection, Vec<String>)> {
        let f5: IDWriteFactory5 = dw.cast().ok()?;
        let base = f5.CreateFontSetBuilder().ok()?;
        let builder1: IDWriteFontSetBuilder1 = base.cast().ok()?;
        let mut added = 0usize;
        for fpath in &skin.font_files {
            let wide = to_wide(&fpath.to_string_lossy());
            if let Ok(ff) = f5.CreateFontFileReference(PCWSTR(wide.as_ptr()), None) {
                if builder1.AddFontFile(&ff).is_ok() {
                    added += 1;
                }
            }
        }
        if added == 0 {
            return None;
        }
        let set = builder1.CreateFontSet().ok()?;
        let coll1 = f5.CreateFontCollectionFromFontSet(&set).ok()?;
        let coll: IDWriteFontCollection = coll1.cast().ok()?;
        let mut families = Vec::new();
        let fcount = coll.GetFontFamilyCount();
        let en_us = to_wide("en-us");
        for i in 0..fcount {
            if let Ok(fam) = coll.GetFontFamily(i) {
                if let Ok(names) = fam.GetFamilyNames() {
                    let mut idx = 0u32;
                    let mut exists = windows_core::BOOL(0);
                    let _ = names.FindLocaleName(PCWSTR(en_us.as_ptr()), &mut idx, &mut exists);
                    if !exists.as_bool() {
                        idx = 0;
                    }
                    if let Ok(len) = names.GetStringLength(idx) {
                        let mut buf = vec![0u16; (len as usize) + 1];
                        if names.GetString(idx, &mut buf).is_ok() {
                            let s = String::from_utf16_lossy(&buf[..len as usize]);
                            let trimmed = s.trim();
                            if !trimmed.is_empty() && !families.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
                                families.push(trimmed.to_string());
                            }
                        }
                    }
                }
            }
        }
        Some((coll, families))
    })();
    SKIN_FONT_CACHE.with(|c| {
        c.borrow_mut().insert(key, built.clone());
    });
    built
}

fn dwrite_weight_from_u16(w: u16) -> DWRITE_FONT_WEIGHT {
    match w {
        0..=149 => DWRITE_FONT_WEIGHT_THIN,
        150..=249 => DWRITE_FONT_WEIGHT_EXTRA_LIGHT,
        250..=349 => DWRITE_FONT_WEIGHT_LIGHT,
        350..=449 => DWRITE_FONT_WEIGHT_NORMAL,
        450..=549 => DWRITE_FONT_WEIGHT_MEDIUM,
        550..=649 => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        650..=749 => DWRITE_FONT_WEIGHT_BOLD,
        750..=849 => DWRITE_FONT_WEIGHT_EXTRA_BOLD,
        _ => DWRITE_FONT_WEIGHT_BLACK,
    }
}

unsafe fn resolve_skin_font_family_and_weight<'a>(
    dw: &IDWriteFactory,
    skin_fonts: Option<&'a (IDWriteFontCollection, Vec<String>)>,
    app_fonts: Option<&'a IDWriteFontCollection>,
    font_face: &str,
    font_weight: u16,
    explicit_weight: bool,
    italic: bool,
) -> (String, Option<&'a IDWriteFontCollection>, DWRITE_FONT_WEIGHT, bool) {
    let req = font_face.trim();
    let (stripped, inf_w, inf_it) = strip_font_weight_suffix(req);
    let eff_w_num = if explicit_weight {
        font_weight
    } else {
        inf_w.unwrap_or(font_weight)
    };
    let eff_it = italic || inf_it;
    let eff_dw = dwrite_weight_from_u16(eff_w_num);

    if let Some((sc, fams)) = skin_fonts {
        if let Some(matched) = match_bundled_font_family(fams, req, stripped) {
            return (matched.to_string(), Some(sc), eff_dw, eff_it);
        }
    }
    if let Some(ac) = app_fonts {
        for cand in [req, stripped] {
            if cand.is_empty() {
                continue;
            }
            let w = to_wide(cand);
            let mut idx = 0u32;
            let mut exists = windows_core::BOOL(0);
            if ac.FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut exists).is_ok()
                && exists.as_bool()
            {
                return (cand.to_string(), Some(ac), eff_dw, eff_it);
            }
        }
    }
    let mut sys_coll: Option<IDWriteFontCollection> = None;
    if dw.GetSystemFontCollection(&mut sys_coll, false).is_ok() {
        if let Some(sc) = sys_coll {
            for cand in [req, stripped] {
                if cand.is_empty() {
                    continue;
                }
                let w = to_wide(cand);
                let mut idx = 0u32;
                let mut exists = windows_core::BOOL(0);
                if sc.FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut exists).is_ok()
                    && exists.as_bool()
                {
                    return (cand.to_string(), None, eff_dw, eff_it);
                }
            }
        }
    }
    (req.to_string(), None, eff_dw, eff_it)
}

unsafe fn create_rect_gradient_brush(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    spec: &GradientSpec,
    cfg: &UserSkinConfig,
    def_txt: u32,
    def_acc: u32,
) -> Option<ID2D1LinearGradientBrush> {
    if spec.stops.len() < 2 {
        return None;
    }
    let cx = (rc.left + rc.right) * 0.5;
    let cy = (rc.top + rc.bottom) * 0.5;
    let half_w = ((rc.right - rc.left) * 0.5).max(1.0);
    let half_h = ((rc.bottom - rc.top) * 0.5).max(1.0);
    let rad = spec.angle_deg.to_radians();
    let (s, c) = rad.sin_cos();
    let ext = half_w * c.abs() + half_h * s.abs();
    let p0 = (cx - c * ext, cy - s * ext);
    let p1 = (cx + c * ext, cy + s * ext);
    let mut pairs: Vec<(f32, D2D1_GRADIENT_STOP)> = spec
        .stops
        .iter()
        .map(|(role, pos)| {
            let (r, g, b, a) = role.resolve(cfg, def_txt, def_acc);
            (
                *pos,
                D2D1_GRADIENT_STOP {
                    position: *pos,
                    color: rgba_u8(r, g, b, a),
                },
            )
        })
        .collect();
    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let stops: Vec<D2D1_GRADIENT_STOP> = pairs.into_iter().map(|(_, st)| st).collect();
    crate::desktop_widgets::create_linear_grad(rt, p0, p1, &stops)
}

unsafe fn create_rect_radial_brush(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    mx: f32,
    my: f32,
    scale: f32,
    spec: &RadialGradSpec,
    cfg: &UserSkinConfig,
    def_txt: u32,
    def_acc: u32,
) -> Option<ID2D1RadialGradientBrush> {
    if spec.stops.len() < 2 {
        return None;
    }
    let (cx, cy) = match spec.center {
        Some((x, y)) => (mx + x * scale, my + y * scale),
        None => ((rc.left + rc.right) * 0.5, (rc.top + rc.bottom) * 0.5),
    };
    let rx = spec
        .rx
        .map(|v| v * scale)
        .unwrap_or_else(|| ((rc.right - rc.left) * 0.5).max(2.0));
    let ry = spec
        .ry
        .map(|v| v * scale)
        .unwrap_or_else(|| ((rc.bottom - rc.top) * 0.5).max(2.0));
    let mut pairs: Vec<(f32, D2D1_GRADIENT_STOP)> = spec
        .stops
        .iter()
        .map(|(role, pos)| {
            let (r, g, b, a) = role.resolve(cfg, def_txt, def_acc);
            (
                *pos,
                D2D1_GRADIENT_STOP {
                    position: *pos,
                    color: rgba_u8(r, g, b, a),
                },
            )
        })
        .collect();
    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let stops: Vec<D2D1_GRADIENT_STOP> = pairs.into_iter().map(|(_, st)| st).collect();
    let stop_coll = rt
        .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: Vector2 { X: cx, Y: cy },
        gradientOriginOffset: Vector2 {
            X: spec.origin_offset.0 * scale,
            Y: spec.origin_offset.1 * scale,
        },
        radiusX: rx.max(1.0),
        radiusY: ry.max(1.0),
    };
    rt.CreateRadialGradientBrush(&props, None, &stop_coll).ok()
}

unsafe fn make_shape_stroke_style(
    rt: &ID2D1RenderTarget,
    dashes: &[f32],
    round_caps: bool,
) -> Option<ID2D1StrokeStyle> {
    if dashes.is_empty() && !round_caps {
        return None;
    }
    let factory = rt.GetFactory().ok()?;
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: if round_caps {
            D2D1_CAP_STYLE_ROUND
        } else {
            Default::default()
        },
        endCap: if round_caps {
            D2D1_CAP_STYLE_ROUND
        } else {
            Default::default()
        },
        lineJoin: D2D1_LINE_JOIN_ROUND,
        dashStyle: if !dashes.is_empty() {
            D2D1_DASH_STYLE_CUSTOM
        } else {
            D2D1_DASH_STYLE_SOLID
        },
        ..Default::default()
    };
    let slice = (!dashes.is_empty()).then_some(dashes);
    factory.CreateStrokeStyle(&props, slice).ok()
}

unsafe fn build_shape_geometry(
    factory: &windows::Win32::Graphics::Direct2D::ID2D1Factory,
    sh: &ShapePrimitive,
    mx: f32,
    my: f32,
    scale: f32,
    apply_transform: bool,
) -> Option<(ID2D1Geometry, D2D_RECT_F)> {
    let (raw_geo, rc, xf) = match sh {
        ShapePrimitive::Rectangle {
            x: sx,
            y: sy,
            w: rw,
            h: rh,
            rx,
            ry,
            transform,
            ..
        } => {
            let rc = D2D_RECT_F {
                left: mx + *sx * scale,
                top: my + *sy * scale,
                right: mx + (*sx + *rw) * scale,
                bottom: my + (*sy + *rh) * scale,
            };
            let crx = (*rx).min(*rw * 0.5).max(0.0) * scale;
            let cry = (*ry).min(*rh * 0.5).max(0.0) * scale;
            let g: ID2D1Geometry = if crx > 0.1 || cry > 0.1 {
                factory
                    .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                        rect: rc,
                        radiusX: crx,
                        radiusY: cry,
                    })
                    .ok()?
                    .cast()
                    .ok()?
            } else {
                factory.CreateRectangleGeometry(&rc).ok()?.cast().ok()?
            };
            (g, rc, *transform)
        }
        ShapePrimitive::Ellipse {
            cx,
            cy,
            rx,
            ry,
            transform,
            ..
        } => {
            let ecx = mx + *cx * scale;
            let ecy = my + *cy * scale;
            let erx = *rx * scale;
            let ery = *ry * scale;
            let rc = D2D_RECT_F {
                left: ecx - erx,
                top: ecy - ery,
                right: ecx + erx,
                bottom: ecy + ery,
            };
            let g: ID2D1Geometry = factory
                .CreateEllipseGeometry(&D2D1_ELLIPSE {
                    point: Vector2 { X: ecx, Y: ecy },
                    radiusX: erx,
                    radiusY: ery,
                })
                .ok()?
                .cast()
                .ok()?;
            (g, rc, *transform)
        }
        ShapePrimitive::Path {
            start,
            segments,
            closed,
            transform,
            ..
        } => {
            let geo = factory.CreatePathGeometry().ok()?;
            let sink = geo.Open().ok()?;
            let sx0 = mx + start.0 * scale;
            let sy0 = my + start.1 * scale;
            let (mut x0, mut y0, mut x1, mut y1) = (sx0, sy0, sx0, sy0);
            sink.BeginFigure(Vector2 { X: sx0, Y: sy0 }, D2D1_FIGURE_BEGIN_FILLED);
            for seg in segments {
                match *seg {
                    PathSeg::LineTo(x, y) => {
                        let (px, py) = (mx + x * scale, my + y * scale);
                        x0 = x0.min(px);
                        y0 = y0.min(py);
                        x1 = x1.max(px);
                        y1 = y1.max(py);
                        sink.AddLine(Vector2 { X: px, Y: py });
                    }
                    PathSeg::QuadTo { x, y, cx, cy } => {
                        let (px, py) = (mx + x * scale, my + y * scale);
                        x0 = x0.min(px);
                        y0 = y0.min(py);
                        x1 = x1.max(px);
                        y1 = y1.max(py);
                        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: Vector2 {
                                X: mx + cx * scale,
                                Y: my + cy * scale,
                            },
                            point2: Vector2 { X: px, Y: py },
                        });
                    }
                    PathSeg::CubicTo {
                        x,
                        y,
                        c1x,
                        c1y,
                        c2x,
                        c2y,
                    } => {
                        let (px, py) = (mx + x * scale, my + y * scale);
                        x0 = x0.min(px);
                        y0 = y0.min(py);
                        x1 = x1.max(px);
                        y1 = y1.max(py);
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 {
                                X: mx + c1x * scale,
                                Y: my + c1y * scale,
                            },
                            point2: Vector2 {
                                X: mx + c2x * scale,
                                Y: my + c2y * scale,
                            },
                            point3: Vector2 { X: px, Y: py },
                        });
                    }
                    PathSeg::ArcTo {
                        x,
                        y,
                        rx,
                        ry,
                        rot_deg,
                        sweep_cw,
                        large_arc,
                    } => {
                        let (px, py) = (mx + x * scale, my + y * scale);
                        x0 = x0.min(px);
                        y0 = y0.min(py);
                        x1 = x1.max(px);
                        y1 = y1.max(py);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2 { X: px, Y: py },
                            size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
                                width: rx * scale,
                                height: ry * scale,
                            },
                            rotationAngle: rot_deg,
                            sweepDirection: if sweep_cw {
                                D2D1_SWEEP_DIRECTION_CLOCKWISE
                            } else {
                                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                            },
                            arcSize: if large_arc {
                                D2D1_ARC_SIZE_LARGE
                            } else {
                                D2D1_ARC_SIZE_SMALL
                            },
                        });
                    }
                }
            }
            sink.EndFigure(if *closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close().ok()?;
            let rc = D2D_RECT_F {
                left: x0,
                top: y0,
                right: x1.max(x0 + 2.0),
                bottom: y1.max(y0 + 2.0),
            };
            (geo.cast().ok()?, rc, *transform)
        }
        _ => return None,
    };
    if apply_transform {
        if let Some(mat) = compute_shape_transform_matrix(
            mx,
            my,
            scale,
            ((rc.left + rc.right) * 0.5, (rc.top + rc.bottom) * 0.5),
            xf,
        ) {
            if let Ok(tg) = factory.CreateTransformedGeometry(&raw_geo, &mat) {
                if let Ok(g) = tg.cast::<ID2D1Geometry>() {
                    return Some((g, rc));
                }
            }
        }
    }
    Some((raw_geo, rc))
}

// =================================================================================================
// Native Direct2D Renderer + Hit-Testing for Safe Media Actions
// =================================================================================================

#[inline]
unsafe fn solid(rt: &ID2D1RenderTarget, r: u8, g: u8, b: u8, a: f32) -> Option<ID2D1SolidColorBrush> {
    rt.CreateSolidColorBrush(&rgba_u8(r, g, b, a.clamp(0.0, 1.0)), None).ok()
}

fn apply_case(s: &str, mode: StringCase) -> String {
    match mode {
        StringCase::None => s.to_string(),
        StringCase::Upper => s.to_uppercase(),
        StringCase::Lower => s.to_lowercase(),
        StringCase::Proper => {
            let mut out = String::with_capacity(s.len());
            let mut cap_next = true;
            for ch in s.chars() {
                if ch.is_whitespace() || ch == '-' {
                    out.push(ch);
                    cap_next = true;
                } else if cap_next {
                    for uc in ch.to_uppercase() {
                        out.push(uc);
                    }
                    cap_next = false;
                } else {
                    for lc in ch.to_lowercase() {
                        out.push(lc);
                    }
                }
            }
            out
        }
    }
}

unsafe fn draw_arc_ring(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    start_angle: f32,
    sweep: f32,
    stroke_w: f32,
    brush: &ID2D1SolidColorBrush,
) {
    let clamped = sweep.clamp(0.0, TAU - 0.001);
    if clamped < 0.01 || radius <= 1.0 {
        return;
    }
    if clamped >= TAU - 0.02 {
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: radius,
                radiusY: radius,
            },
            brush,
            stroke_w,
            None,
        );
        return;
    }
    let Ok(factory) = rt.GetFactory() else {
        return;
    };
    let Ok(geo) = factory.CreatePathGeometry() else {
        return;
    };
    let Ok(sink) = geo.Open() else {
        return;
    };
    let x0 = cx + radius * start_angle.cos();
    let y0 = cy + radius * start_angle.sin();
    let end_a = start_angle + clamped;
    let x1 = cx + radius * end_a.cos();
    let y1 = cy + radius * end_a.sin();
    sink.BeginFigure(Vector2 { X: x0, Y: y0 }, D2D1_FIGURE_BEGIN_HOLLOW);
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: Vector2 { X: x1, Y: y1 },
        size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
            width: radius,
            height: radius,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: if clamped > PI {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    });
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    if sink.Close().is_ok() {
        let ss_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            ..Default::default()
        };
        let ss = factory.CreateStrokeStyle(&ss_props, None).ok();
        rt.DrawGeometry(&geo, brush, stroke_w, ss.as_ref());
    }
}

unsafe fn draw_rounded_bitmap(
    rt: &ID2D1RenderTarget,
    bmp: &ID2D1Bitmap,
    rect: D2D_RECT_F,
    radius: f32,
    opacity: f32,
) {
    let sz = bmp.GetSize();
    let bw = sz.width.max(1.0);
    let bh = sz.height.max(1.0);
    let dw = (rect.right - rect.left).max(1.0);
    let dh = (rect.bottom - rect.top).max(1.0);
    let sc = (dw / bw).max(dh / bh);
    let ox = rect.left + (dw - bw * sc) * 0.5;
    let oy = rect.top + (dh - bh * sc) * 0.5;
    let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
        extendModeX: D2D1_EXTEND_MODE_CLAMP,
        extendModeY: D2D1_EXTEND_MODE_CLAMP,
        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    };
    let br_props = D2D1_BRUSH_PROPERTIES {
        opacity: opacity.clamp(0.0, 1.0),
        transform: Matrix3x2 {
            M11: sc,
            M12: 0.0,
            M21: 0.0,
            M22: sc,
            M31: ox,
            M32: oy,
        },
    };
    if let Ok(brush) = rt.CreateBitmapBrush(bmp, Some(&bb_props), Some(&br_props)) {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        rt.FillRoundedRectangle(&rr, &brush);
    }
}

fn format_autoscale(val: f32, decimals: usize) -> String {
    let av = val.abs();
    if av >= 1_000_000_000.0 {
        format!("{:.*} G", decimals, val / 1_000_000_000.0)
    } else if av >= 1_000_000.0 {
        format!("{:.*} M", decimals, val / 1_000_000.0)
    } else if av >= 1_000.0 {
        format!("{:.*} k", decimals, val / 1_000.0)
    } else {
        format!("{:.*} B", decimals, val)
    }
}

fn expand_inline_measures(text: &str, vals: &HashMap<String, EvaluatedMeasure>) -> String {
    if !text.contains('[') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        if let Some(close_rel) = rest[open + 1..].find(']') {
            let raw_name = rest[open + 1..open + 1 + close_rel].trim();
            let clean = raw_name.trim_start_matches('&').to_ascii_lowercase();
            if let Some(ev) = vals.get(&clean) {
                out.push_str(&ev.text);
            } else {
                // Keep literal brackets only if it doesn't look like a measure identifier
                if !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    out.push('[');
                    out.push_str(raw_name);
                    out.push(']');
                }
            }
            rest = &rest[open + 2 + close_rel..];
        } else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_declarative_skin(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    app_fonts: Option<&IDWriteFontCollection>,
    skin: &ParsedSkin,
    cfg: &UserSkinConfig,
    x: f32,
    y: f32,
    scale: f32,
    live: &RainmeterLiveData<'_>,
) {
    sync_thread_skin_caches();
    let vals = evaluate_measures(skin, live);
    let skin_fonts = get_skin_font_collection(dw, skin);
    let op = (cfg.opacity_pct.clamp(25, 100) as f32) / 100.0;
    let def_txt = skin.default_text_rgb;
    let def_acc = skin.default_accent_rgb;
    let base_x = x + skin.origin_offset_x * scale;
    let base_y = y + skin.origin_offset_y * scale;

    // Pre-collect container clip masks (`Container=<Name>`)
    let container_rects: HashMap<String, (f32, f32, f32, f32)> = skin
        .meters
        .iter()
        .filter(|m| m.is_container_mask)
        .map(|m| (m.name.to_ascii_lowercase(), (m.x, m.y, m.w, m.h)))
        .collect();

    // Per-meter hover show/hide overrides (e.g. dock hover icon enlargement & label reveal)
    let mut hover_show_set: Vec<&str> = Vec::new();
    let mut hover_hide_set: Vec<&str> = Vec::new();
    if let Some(hi) = live.hover_btn {
        if let Some(hm) = skin.meters.get(hi as usize) {
            for s in &hm.hover_show {
                hover_show_set.push(s.as_str());
            }
            for h in &hm.hover_hide {
                hover_hide_set.push(h.as_str());
            }
        }
    }
    let val_lookup = |name: &str| -> f32 {
        vals.get(&name.to_ascii_lowercase())
            .map(|e| e.num)
            .unwrap_or(0.0)
    };
    let skin_key = skin.id.to_ascii_lowercase();
    let click_state = SKIN_INTERACTIVE_STATE
        .with(|c| c.borrow().get(&skin_key).cloned())
        .unwrap_or_default();
    let frame_state = eval_measure_conditions(skin, &vals, &click_state);

    for (meter_idx, meter) in skin.meters.iter().enumerate() {
        if meter.is_container_mask {
            continue;
        }
        let mname_low = meter.name.to_ascii_lowercase();
        let explicitly_shown = hover_show_set.iter().any(|s| *s == mname_low);
        let explicitly_hidden = hover_hide_set.iter().any(|s| *s == mname_low);
        let hover_revealed = explicitly_shown
            || (live.is_hovered
                && meter
                    .groups
                    .iter()
                    .any(|g| skin.hover_groups.iter().any(|hg| hg == g)));
        let base_visible = if let Some(&v) = frame_state.meter_vis.get(&mname_low) {
            v
        } else if let Some(&gv) = meter
            .groups
            .iter()
            .find_map(|g| frame_state.group_vis.get(g))
        {
            gv
        } else {
            !meter.hidden
        };
        if (!base_visible && !hover_revealed) || explicitly_hidden {
            continue;
        }
        let opt_color_override = frame_state.option_color.get(&mname_low).copied();
        let opt_text_override = frame_state.option_text.get(&mname_low);

        let cont_rect = meter
            .container
            .as_ref()
            .and_then(|c| container_rects.get(&c.to_ascii_lowercase()).copied());
        let (off_x, off_y) = cont_rect.map(|(cx, cy, _, _)| (cx, cy)).unwrap_or((0.0, 0.0));
        if let Some((cx, cy, cw, ch)) = cont_rect {
            let clip_rc = D2D_RECT_F {
                left: base_x + cx * scale,
                top: base_y + cy * scale,
                right: base_x + (cx + cw) * scale,
                bottom: base_y + (cy + ch) * scale,
            };
            rt.PushAxisAlignedClip(&clip_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }

        let live_x = meter
            .x_expr
            .as_deref()
            .map(|ex| eval_math_expr(ex, &val_lookup))
            .unwrap_or(meter.x);
        let live_y = meter
            .y_expr
            .as_deref()
            .map(|ex| eval_math_expr(ex, &val_lookup))
            .unwrap_or(meter.y);
        let mx = base_x + (live_x + off_x) * scale;
        let my = base_y + (live_y + off_y) * scale;
        let mw = meter.w * scale;
        let mh = meter.h * scale;

        match &meter.kind {
            MeterKind::Shape {
                shapes,
                consumed_by_combine,
            } => {
                for (si, sh) in shapes.iter().enumerate() {
                    if consumed_by_combine.contains(&si) {
                        continue;
                    }
                    match sh {
                        ShapePrimitive::Rectangle {
                            x: sx,
                            y: sy,
                            w: rw,
                            h: rh,
                            rx,
                            ry,
                            fill,
                            fill_grad,
                            fill_rad,
                            stroke,
                            stroke_w,
                            stroke_dashes,
                            transform,
                        } => {
                            let rc = D2D_RECT_F {
                                left: mx + *sx * scale,
                                top: my + *sy * scale,
                                right: mx + (*sx + *rw) * scale,
                                bottom: my + (*sy + *rh) * scale,
                            };
                            let saved_xf = push_shape_transform(
                                rt,
                                mx,
                                my,
                                scale,
                                ((rc.left + rc.right) * 0.5, (rc.top + rc.bottom) * 0.5),
                                *transform,
                            );
                            let crx = (*rx).min(*rw * 0.5).max(0.0) * scale;
                            let cry = (*ry).min(*rh * 0.5).max(0.0) * scale;
                            let rr = D2D1_ROUNDED_RECT {
                                rect: rc,
                                radiusX: crx,
                                radiusY: cry,
                            };
                            if let Some(ref rs) = fill_rad {
                                if let Some(rbr) = create_rect_radial_brush(
                                    rt, rc, mx, my, scale, rs, cfg, def_txt, def_acc,
                                ) {
                                    rt.FillRoundedRectangle(&rr, &rbr);
                                }
                            } else if let Some(ref gs) = fill_grad {
                                if let Some(gbr) = create_rect_gradient_brush(
                                    rt, rc, gs, cfg, def_txt, def_acc,
                                ) {
                                    rt.FillRoundedRectangle(&rr, &gbr);
                                }
                            } else if let Some(frole) = *fill {
                                let (r, g, b, a) = frole.resolve(cfg, def_txt, def_acc);
                                if a > 0.01 {
                                    if cfg.use_shadow && a > 0.25 && *rw > 24.0 && *rh > 24.0 {
                                        let sh_rr = D2D1_ROUNDED_RECT {
                                            rect: D2D_RECT_F {
                                                left: rc.left,
                                                top: rc.top + 3.0 * scale,
                                                right: rc.right,
                                                bottom: rc.bottom + 3.0 * scale,
                                            },
                                            radiusX: crx,
                                            radiusY: cry,
                                        };
                                        if let Some(sh_br) = solid(rt, 0, 0, 0, 0.28 * op) {
                                            rt.FillRoundedRectangle(&sh_rr, &sh_br);
                                        }
                                    }
                                    if let Some(br) = solid(rt, r, g, b, a) {
                                        rt.FillRoundedRectangle(&rr, &br);
                                    }
                                }
                            }
                            if let Some(srole) = *stroke {
                                if *stroke_w > 0.01 {
                                    let (r, g, b, a) = srole.resolve(cfg, def_txt, def_acc);
                                    if a > 0.01 {
                                        if let Some(br) = solid(rt, r, g, b, a) {
                                            let ss = make_shape_stroke_style(rt, stroke_dashes, false);
                                            rt.DrawRoundedRectangle(
                                                &rr,
                                                &br,
                                                (*stroke_w * scale).max(0.75),
                                                ss.as_ref(),
                                            );
                                        }
                                    }
                                }
                            }
                            if let Some(prev) = saved_xf {
                                rt.SetTransform(&prev);
                            }
                        }
                        ShapePrimitive::DynamicRect {
                            x_expr,
                            y_expr,
                            w_expr,
                            h_expr,
                            rx_expr,
                            ry_expr,
                            fill,
                            stroke,
                            stroke_w,
                        } => {
                            let lookup = |name: &str| -> f32 {
                                vals.get(&name.to_ascii_lowercase())
                                    .map(|e| e.num)
                                    .unwrap_or(0.0)
                            };
                            let mut sx = eval_math_expr(x_expr, &lookup);
                            let mut sy = eval_math_expr(y_expr, &lookup);
                            let mut rw = eval_math_expr(w_expr, &lookup);
                            let mut rh = eval_math_expr(h_expr, &lookup);
                            if rw < 0.0 {
                                sx += rw;
                                rw = -rw;
                            }
                            if rh < 0.0 {
                                sy += rh;
                                rh = -rh;
                            }
                            // Keep upward-growing audio bars cleanly inside skin top edge
                            let top_px = (my + sy * scale).max(y);
                            let bot_px = my + (sy + rh) * scale;
                            let eff_h_px = (bot_px - top_px).max(0.0);
                            if rw > 0.2 && eff_h_px > 0.2 {
                                let rx = eval_math_expr(rx_expr, &lookup)
                                    .max(0.0)
                                    .min(rw * 0.5)
                                    .min((eff_h_px / scale.max(0.1)) * 0.5);
                                let ry = eval_math_expr(ry_expr, &lookup)
                                    .max(0.0)
                                    .min(rw * 0.5)
                                    .min((eff_h_px / scale.max(0.1)) * 0.5);
                                let rr = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: mx + sx * scale,
                                        top: top_px,
                                        right: mx + (sx + rw) * scale,
                                        bottom: bot_px,
                                    },
                                    radiusX: rx * scale,
                                    radiusY: ry * scale,
                                };
                                if let Some(frole) = *fill {
                                    let (r, g, b, a) = frole.resolve(cfg, def_txt, def_acc);
                                    if a > 0.01 {
                                        if let Some(br) = solid(rt, r, g, b, a) {
                                            rt.FillRoundedRectangle(&rr, &br);
                                        }
                                    }
                                }
                                if let Some(srole) = *stroke {
                                    if *stroke_w > 0.01 {
                                        let (r, g, b, a) = srole.resolve(cfg, def_txt, def_acc);
                                        if a > 0.01 {
                                            if let Some(br) = solid(rt, r, g, b, a) {
                                                rt.DrawRoundedRectangle(
                                                    &rr,
                                                    &br,
                                                    (*stroke_w * scale).max(0.75),
                                                    None,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        ShapePrimitive::Ellipse {
                            cx,
                            cy,
                            rx,
                            ry,
                            fill,
                            fill_grad,
                            fill_rad,
                            stroke,
                            stroke_w,
                            stroke_dashes,
                            transform,
                        } => {
                            let ecx = mx + *cx * scale;
                            let ecy = my + *cy * scale;
                            let erx = *rx * scale;
                            let ery = *ry * scale;
                            let saved_xf =
                                push_shape_transform(rt, mx, my, scale, (ecx, ecy), *transform);
                            let el = D2D1_ELLIPSE {
                                point: Vector2 { X: ecx, Y: ecy },
                                radiusX: erx,
                                radiusY: ery,
                            };
                            let erc = D2D_RECT_F {
                                left: ecx - erx,
                                top: ecy - ery,
                                right: ecx + erx,
                                bottom: ecy + ery,
                            };
                            if let Some(ref rs) = fill_rad {
                                if let Some(rbr) = create_rect_radial_brush(
                                    rt, erc, mx, my, scale, rs, cfg, def_txt, def_acc,
                                ) {
                                    rt.FillEllipse(&el, &rbr);
                                }
                            } else if let Some(ref gs) = fill_grad {
                                if let Some(gbr) = create_rect_gradient_brush(
                                    rt, erc, gs, cfg, def_txt, def_acc,
                                ) {
                                    rt.FillEllipse(&el, &gbr);
                                }
                            } else if let Some(frole) = *fill {
                                let (r, g, b, a) = frole.resolve(cfg, def_txt, def_acc);
                                if a > 0.01 {
                                    if let Some(br) = solid(rt, r, g, b, a) {
                                        rt.FillEllipse(&el, &br);
                                    }
                                }
                            }
                            if let Some(srole) = *stroke {
                                if *stroke_w > 0.01 {
                                    let (r, g, b, a) = srole.resolve(cfg, def_txt, def_acc);
                                    if a > 0.01 {
                                        if let Some(br) = solid(rt, r, g, b, a) {
                                            let ss = make_shape_stroke_style(rt, stroke_dashes, false);
                                            rt.DrawEllipse(
                                                &el,
                                                &br,
                                                (*stroke_w * scale).max(0.75),
                                                ss.as_ref(),
                                            );
                                        }
                                    }
                                }
                            }
                            if let Some(prev) = saved_xf {
                                rt.SetTransform(&prev);
                            }
                        }
                        ShapePrimitive::Line {
                            x1,
                            y1,
                            x2,
                            y2,
                            stroke,
                            stroke_w,
                            stroke_dashes,
                            transform,
                        } => {
                            let p1x = mx + *x1 * scale;
                            let p1y = my + *y1 * scale;
                            let p2x = mx + *x2 * scale;
                            let p2y = my + *y2 * scale;
                            let saved_xf = push_shape_transform(
                                rt,
                                mx,
                                my,
                                scale,
                                ((p1x + p2x) * 0.5, (p1y + p2y) * 0.5),
                                *transform,
                            );
                            let (r, g, b, a) = stroke.resolve(cfg, def_txt, def_acc);
                            if a > 0.01 {
                                if let Some(br) = solid(rt, r, g, b, a) {
                                    let ss = make_shape_stroke_style(rt, stroke_dashes, false);
                                    rt.DrawLine(
                                        Vector2 { X: p1x, Y: p1y },
                                        Vector2 { X: p2x, Y: p2y },
                                        &br,
                                        (*stroke_w * scale).max(0.8),
                                        ss.as_ref(),
                                    );
                                }
                            }
                            if let Some(prev) = saved_xf {
                                rt.SetTransform(&prev);
                            }
                        }
                        ShapePrimitive::Arc {
                            x1,
                            y1,
                            x2,
                            y2,
                            rx,
                            ry,
                            rot_deg,
                            sweep_cw,
                            large_arc,
                            stroke,
                            stroke_w,
                            stroke_dashes,
                            transform,
                        } => {
                            let p1x = mx + *x1 * scale;
                            let p1y = my + *y1 * scale;
                            let p2x = mx + *x2 * scale;
                            let p2y = my + *y2 * scale;
                            let saved_xf = push_shape_transform(
                                rt,
                                mx,
                                my,
                                scale,
                                ((p1x + p2x) * 0.5, (p1y + p2y) * 0.5),
                                *transform,
                            );
                            if let Ok(factory) = rt.GetFactory() {
                                if let Ok(geo) = factory.CreatePathGeometry() {
                                    if let Ok(sink) = geo.Open() {
                                        sink.BeginFigure(
                                            Vector2 { X: p1x, Y: p1y },
                                            D2D1_FIGURE_BEGIN_HOLLOW,
                                        );
                                        sink.AddArc(&D2D1_ARC_SEGMENT {
                                            point: Vector2 { X: p2x, Y: p2y },
                                            size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
                                                width: *rx * scale,
                                                height: *ry * scale,
                                            },
                                            rotationAngle: *rot_deg,
                                            sweepDirection: if *sweep_cw {
                                                D2D1_SWEEP_DIRECTION_CLOCKWISE
                                            } else {
                                                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                                            },
                                            arcSize: if *large_arc {
                                                D2D1_ARC_SIZE_LARGE
                                            } else {
                                                D2D1_ARC_SIZE_SMALL
                                            },
                                        });
                                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                        if sink.Close().is_ok() {
                                            let (r, g, b, a) = stroke.resolve(cfg, def_txt, def_acc);
                                            if a > 0.01 {
                                                if let Some(br) = solid(rt, r, g, b, a) {
                                                    let ss = make_shape_stroke_style(rt, stroke_dashes, true);
                                                    rt.DrawGeometry(
                                                        &geo,
                                                        &br,
                                                        (*stroke_w * scale).max(1.0),
                                                        ss.as_ref(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(prev) = saved_xf {
                                rt.SetTransform(&prev);
                            }
                        }
                        ShapePrimitive::Path {
                            start,
                            segments,
                            closed,
                            fill,
                            fill_grad,
                            fill_rad,
                            stroke,
                            stroke_w,
                            stroke_dashes,
                            transform,
                        } => {
                            if let Ok(factory) = rt.GetFactory() {
                                if let Some((geo, brc)) =
                                    build_shape_geometry(&factory, sh, mx, my, scale, false)
                                {
                                    let _ = (start, segments, closed);
                                    let saved_xf = push_shape_transform(
                                        rt,
                                        mx,
                                        my,
                                        scale,
                                        ((brc.left + brc.right) * 0.5, (brc.top + brc.bottom) * 0.5),
                                        *transform,
                                    );
                                    if let Some(ref rs) = fill_rad {
                                        if let Some(rbr) = create_rect_radial_brush(
                                            rt, brc, mx, my, scale, rs, cfg, def_txt, def_acc,
                                        ) {
                                            rt.FillGeometry(&geo, &rbr, None);
                                        }
                                    } else if let Some(ref gs) = fill_grad {
                                        if let Some(gbr) = create_rect_gradient_brush(
                                            rt, brc, gs, cfg, def_txt, def_acc,
                                        ) {
                                            rt.FillGeometry(&geo, &gbr, None);
                                        }
                                    } else if let Some(frole) = *fill {
                                        let (r, g, b, a) = frole.resolve(cfg, def_txt, def_acc);
                                        if a > 0.01 {
                                            if let Some(br) = solid(rt, r, g, b, a) {
                                                rt.FillGeometry(&geo, &br, None);
                                            }
                                        }
                                    }
                                    if let Some(srole) = *stroke {
                                        if *stroke_w > 0.01 {
                                            let (r, g, b, a) = srole.resolve(cfg, def_txt, def_acc);
                                            if a > 0.01 {
                                                if let Some(br) = solid(rt, r, g, b, a) {
                                                    let ss = make_shape_stroke_style(rt, stroke_dashes, true);
                                                    rt.DrawGeometry(
                                                        &geo,
                                                        &br,
                                                        (*stroke_w * scale).max(0.8),
                                                        ss.as_ref(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    if let Some(prev) = saved_xf {
                                        rt.SetTransform(&prev);
                                    }
                                }
                            }
                        }
                        ShapePrimitive::Combine {
                            base_idx,
                            ops,
                            fill,
                            fill_grad,
                            fill_rad,
                            stroke,
                            stroke_w,
                            stroke_dashes,
                            transform,
                        } => {
                            if let Ok(factory) = rt.GetFactory() {
                                if let Some(base_sh) = shapes.get(*base_idx) {
                                    if let Some((mut cur_geo, mut brc)) =
                                        build_shape_geometry(&factory, base_sh, mx, my, scale, true)
                                    {
                                        for &(op_kind, other_idx) in ops {
                                            if let Some(other_sh) = shapes.get(other_idx) {
                                                if let Some((ogeo, orc)) = build_shape_geometry(
                                                    &factory, other_sh, mx, my, scale, true,
                                                ) {
                                                    brc.left = brc.left.min(orc.left);
                                                    brc.top = brc.top.min(orc.top);
                                                    brc.right = brc.right.max(orc.right);
                                                    brc.bottom = brc.bottom.max(orc.bottom);
                                                    if let Ok(out_pg) = factory.CreatePathGeometry() {
                                                        if let Ok(sink) = out_pg.Open() {
                                                            let mode: D2D1_COMBINE_MODE = match op_kind {
                                                                CombineOpKind::Union => D2D1_COMBINE_MODE_UNION,
                                                                CombineOpKind::Intersect => D2D1_COMBINE_MODE_INTERSECT,
                                                                CombineOpKind::Exclude => D2D1_COMBINE_MODE_EXCLUDE,
                                                                CombineOpKind::Xor => D2D1_COMBINE_MODE_XOR,
                                                            };
                                                            if cur_geo
                                                                .CombineWithGeometry(
                                                                    &ogeo, mode, None, 0.25, &sink,
                                                                )
                                                                .is_ok()
                                                                && sink.Close().is_ok()
                                                            {
                                                                if let Ok(next_g) =
                                                                    out_pg.cast::<ID2D1Geometry>()
                                                                {
                                                                    cur_geo = next_g;
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        // Inherit fill/stroke from base shape if Combine line omitted them
                                        let (base_fill, base_grad, base_rad, base_stroke, base_sw) =
                                            match base_sh {
                                                ShapePrimitive::Rectangle {
                                                    fill,
                                                    fill_grad,
                                                    fill_rad,
                                                    stroke,
                                                    stroke_w,
                                                    ..
                                                }
                                                | ShapePrimitive::Ellipse {
                                                    fill,
                                                    fill_grad,
                                                    fill_rad,
                                                    stroke,
                                                    stroke_w,
                                                    ..
                                                }
                                                | ShapePrimitive::Path {
                                                    fill,
                                                    fill_grad,
                                                    fill_rad,
                                                    stroke,
                                                    stroke_w,
                                                    ..
                                                } => (*fill, fill_grad.as_ref(), fill_rad.as_ref(), *stroke, *stroke_w),
                                                _ => (None, None, None, None, 0.0),
                                            };
                                        let eff_fill = (*fill).or(base_fill);
                                        let eff_grad = fill_grad.as_ref().or(base_grad);
                                        let eff_rad = fill_rad.as_ref().or(base_rad);
                                        let eff_stroke = (*stroke).or(base_stroke);
                                        let eff_sw = if *stroke_w > 0.01 { *stroke_w } else { base_sw };
                                        let saved_xf = push_shape_transform(
                                            rt,
                                            mx,
                                            my,
                                            scale,
                                            ((brc.left + brc.right) * 0.5, (brc.top + brc.bottom) * 0.5),
                                            *transform,
                                        );
                                        if let Some(rs) = eff_rad {
                                            if let Some(rbr) = create_rect_radial_brush(
                                                rt, brc, mx, my, scale, rs, cfg, def_txt, def_acc,
                                            ) {
                                                rt.FillGeometry(&cur_geo, &rbr, None);
                                            }
                                        } else if let Some(gs) = eff_grad {
                                            if let Some(gbr) = create_rect_gradient_brush(
                                                rt, brc, gs, cfg, def_txt, def_acc,
                                            ) {
                                                rt.FillGeometry(&cur_geo, &gbr, None);
                                            }
                                        } else if let Some(frole) = eff_fill {
                                            let (r, g, b, a) = frole.resolve(cfg, def_txt, def_acc);
                                            if a > 0.01 {
                                                if let Some(br) = solid(rt, r, g, b, a) {
                                                    rt.FillGeometry(&cur_geo, &br, None);
                                                }
                                            }
                                        }
                                        if let Some(srole) = eff_stroke {
                                            if eff_sw > 0.01 {
                                                let (r, g, b, a) = srole.resolve(cfg, def_txt, def_acc);
                                                if a > 0.01 {
                                                    if let Some(br) = solid(rt, r, g, b, a) {
                                                        let ss = make_shape_stroke_style(rt, stroke_dashes, true);
                                                        rt.DrawGeometry(
                                                            &cur_geo,
                                                            &br,
                                                            (eff_sw * scale).max(0.8),
                                                            ss.as_ref(),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                        if let Some(prev) = saved_xf {
                                            rt.SetTransform(&prev);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            MeterKind::Bar {
                measure_name,
                vertical,
                bar_color,
                bg_color,
                corner_radius,
            } => {
                let pct = vals
                    .get(&measure_name.to_ascii_lowercase())
                    .map(|e| e.pct)
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                let bg_rc = D2D_RECT_F {
                    left: mx,
                    top: my,
                    right: mx + mw,
                    bottom: my + mh,
                };
                if let Some(bg_role) = bg_color {
                    let (r, g, b, a) = bg_role.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: bg_rc,
                                radiusX: corner_radius * scale,
                                radiusY: corner_radius * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    }
                }
                if pct > 0.005 {
                    let fill_rc = if *vertical {
                        let fh = (mh * pct).max(2.0 * scale);
                        D2D_RECT_F {
                            left: mx,
                            top: my + mh - fh,
                            right: mx + mw,
                            bottom: my + mh,
                        }
                    } else {
                        let fw = (mw * pct).max(2.0 * scale);
                        D2D_RECT_F {
                            left: mx,
                            top: my,
                            right: mx + fw,
                            bottom: my + mh,
                        }
                    };
                    let eff_bar_col = opt_color_override.unwrap_or(*bar_color);
                    let (r, g, b, a) = eff_bar_col.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: fill_rc,
                                radiusX: corner_radius * scale,
                                radiusY: corner_radius * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    }
                }
            }
            MeterKind::Roundline {
                measure_name,
                start_angle,
                rotation_angle,
                line_length,
                line_start,
                line_width,
                line_color,
                bg_color,
                solid: is_solid,
                value_remainder,
                center_anchored,
            } => {
                let pct = if measure_name.is_empty() {
                    1.0
                } else if let Some(ev) = vals.get(&measure_name.to_ascii_lowercase()) {
                    if *value_remainder > 0.0 {
                        (ev.num.rem_euclid(*value_remainder) / *value_remainder).clamp(0.0, 1.0)
                    } else {
                        ev.pct.clamp(0.0, 1.0)
                    }
                } else {
                    0.0
                };
                let (cx, cy) = if *center_anchored {
                    (mx, my)
                } else {
                    (mx + mw * 0.5, my + mh * 0.5)
                };
                let outer_r = if *center_anchored {
                    (*line_length * scale).max(2.0)
                } else {
                    (*line_length * scale).min(mw.min(mh) * 0.5)
                };
                let inner_r = (*line_start * scale).min(outer_r - 1.0 * scale).max(0.0);
                let eff_line_col = opt_color_override.unwrap_or(*line_color);
                let (r, g, b, a) = eff_line_col.resolve(cfg, def_txt, def_acc);
                if *is_solid {
                    let mid_r = (outer_r + inner_r) * 0.5;
                    let sw = (outer_r - inner_r).max(*line_width * scale).max(2.0 * scale);
                    if let Some(bg_role) = bg_color {
                        let (br_r, br_g, br_b, br_a) = bg_role.resolve(cfg, def_txt, def_acc);
                        if br_a > 0.01 {
                            if let Some(br) = solid(rt, br_r, br_g, br_b, br_a) {
                                draw_arc_ring(
                                    rt,
                                    cx,
                                    cy,
                                    mid_r,
                                    *start_angle,
                                    rotation_angle.abs(),
                                    sw,
                                    &br,
                                );
                            }
                        }
                    }
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            draw_arc_ring(
                                rt,
                                cx,
                                cy,
                                mid_r,
                                *start_angle,
                                rotation_angle.abs() * pct,
                                sw,
                                &br,
                            );
                        }
                    }
                } else {
                    // `Solid=0` draws a single radial line (analog clock hand / dial tick)
                    let ang = *start_angle + (*rotation_angle) * pct;
                    let sw = (*line_width * scale).max(1.25 * scale);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let stroke_style = rt.GetFactory().ok().and_then(|fac| {
                                let props = D2D1_STROKE_STYLE_PROPERTIES {
                                    startCap: D2D1_CAP_STYLE_ROUND,
                                    endCap: D2D1_CAP_STYLE_ROUND,
                                    ..Default::default()
                                };
                                fac.CreateStrokeStyle(&props, None).ok()
                            });
                            rt.DrawLine(
                                Vector2 {
                                    X: cx + inner_r * ang.cos(),
                                    Y: cy + inner_r * ang.sin(),
                                },
                                Vector2 {
                                    X: cx + outer_r * ang.cos(),
                                    Y: cy + outer_r * ang.sin(),
                                },
                                &br,
                                sw,
                                stroke_style.as_ref(),
                            );
                        }
                    }
                }
            }
            MeterKind::Image {
                image_path,
                image_dir,
                image_template,
                measure_name,
                alpha,
                corner_radius,
                solid_bg,
                tint,
                crop,
                preserve_aspect,
                tile,
                rotate_deg,
            } => {
                let rc = D2D_RECT_F {
                    left: mx,
                    top: my,
                    right: mx + mw,
                    bottom: my + mh,
                };
                if let Some(bg_role) = solid_bg {
                    let (r, g, b, a) = bg_role.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: rc,
                                radiusX: corner_radius * scale,
                                radiusY: corner_radius * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    }
                }
                let img_op = (*alpha as f32 / 255.0) * op;
                let eff_tint = opt_color_override.or(*tint);
                let tint_rgb = eff_tint.map(|trole| {
                    let (tr, tg, tb, _) = trole.resolve(cfg, def_txt, def_acc);
                    (tr, tg, tb)
                });
                let draw_img_bmp = |bmp: &ID2D1Bitmap| {
                    let mut prev_xf = Matrix3x2::identity();
                    let rotated = rotate_deg.abs() > 0.01;
                    if rotated {
                        rt.GetTransform(&mut prev_xf);
                        let (s, c) = rotate_deg.to_radians().sin_cos();
                        let cx = (rc.left + rc.right) * 0.5;
                        let cy = (rc.top + rc.bottom) * 0.5;
                        let rot = Matrix3x2 {
                            M11: c,
                            M12: s,
                            M21: -s,
                            M22: c,
                            M31: cx - cx * c + cy * s,
                            M32: cy - cx * s - cy * c,
                        };
                        rt.SetTransform(&(rot * prev_xf));
                    }
                    let bsz = bmp.GetSize();
                    let bw = bsz.width.max(1.0);
                    let bh = bsz.height.max(1.0);
                    let src_opt: Option<D2D_RECT_F> = crop.map(|(cx, cy, cw, ch, orig)| {
                        let (sx, sy) = match orig {
                            2 => (bw - cx - cw, cy),
                            3 => (cx, bh - cy - ch),
                            4 => (bw - cx - cw, bh - cy - ch),
                            5 => (bw * 0.5 + cx - cw * 0.5, bh * 0.5 + cy - ch * 0.5),
                            _ => (cx, cy),
                        };
                        D2D_RECT_F {
                            left: sx.clamp(0.0, bw),
                            top: sy.clamp(0.0, bh),
                            right: (sx + cw).clamp(0.0, bw),
                            bottom: (sy + ch).clamp(0.0, bh),
                        }
                    });
                    if *tile {
                        let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                            extendModeX: D2D1_EXTEND_MODE_WRAP,
                            extendModeY: D2D1_EXTEND_MODE_WRAP,
                            interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        };
                        let br_props = D2D1_BRUSH_PROPERTIES {
                            opacity: img_op.clamp(0.0, 1.0),
                            transform: Matrix3x2 {
                                M11: scale,
                                M12: 0.0,
                                M21: 0.0,
                                M22: scale,
                                M31: rc.left,
                                M32: rc.top,
                            },
                        };
                        if let Ok(br) = rt.CreateBitmapBrush(bmp, Some(&bb_props), Some(&br_props)) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: rc,
                                radiusX: corner_radius * scale,
                                radiusY: corner_radius * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    } else if *preserve_aspect == 2 && src_opt.is_some() {
                        let s = src_opt.unwrap();
                        let sw = (s.right - s.left).max(1.0);
                        let sh = (s.bottom - s.top).max(1.0);
                        let dst_ar = (mw / mh.max(1.0)).max(0.01);
                        let src_ar = sw / sh;
                        let crop_src = if src_ar > dst_ar {
                            let nw = sh * dst_ar;
                            let ox = (sw - nw) * 0.5;
                            D2D_RECT_F { left: s.left + ox, top: s.top, right: s.left + ox + nw, bottom: s.bottom }
                        } else {
                            let nh = sw / dst_ar;
                            let oy = (sh - nh) * 0.5;
                            D2D_RECT_F { left: s.left, top: s.top + oy, right: s.right, bottom: s.top + oy + nh }
                        };
                        rt.DrawBitmap(
                            bmp,
                            Some(&rc),
                            img_op.clamp(0.0, 1.0),
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            Some(&crop_src),
                        );
                    } else if *preserve_aspect == 2 || (*corner_radius > 0.5 && src_opt.is_none()) {
                        draw_rounded_bitmap(rt, bmp, rc, corner_radius * scale, img_op);
                    } else if *preserve_aspect == 1 {
                        let sw = src_opt.map(|s| (s.right - s.left).max(1.0)).unwrap_or(bw);
                        let sh = src_opt.map(|s| (s.bottom - s.top).max(1.0)).unwrap_or(bh);
                        let sc = (mw / sw).min(mh / sh);
                        let dw = sw * sc;
                        let dh = sh * sc;
                        let fit_rc = D2D_RECT_F {
                            left: rc.left + (mw - dw) * 0.5,
                            top: rc.top + (mh - dh) * 0.5,
                            right: rc.left + (mw + dw) * 0.5,
                            bottom: rc.top + (mh + dh) * 0.5,
                        };
                        rt.DrawBitmap(
                            bmp,
                            Some(&fit_rc),
                            img_op.clamp(0.0, 1.0),
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            src_opt.as_ref().map(|r| r as *const D2D_RECT_F),
                        );
                    } else {
                        rt.DrawBitmap(
                            bmp,
                            Some(&rc),
                            img_op.clamp(0.0, 1.0),
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            src_opt.as_ref().map(|r| r as *const D2D_RECT_F),
                        );
                    }
                    if rotated {
                        rt.SetTransform(&prev_xf);
                    }
                };
                let mut drew = false;
                if let Some(mn) = measure_name {
                    let is_cover = skin.measures.iter().any(|m| {
                        m.name.eq_ignore_ascii_case(mn)
                            && matches!(
                                m.kind,
                                MeasureKind::NowPlaying {
                                    field: NowPlayingField::Cover
                                }
                            )
                    });
                    if is_cover {
                        if let Some(cbmp) = live.cover_bmp {
                            draw_rounded_bitmap(rt, cbmp, rc, corner_radius * scale, img_op);
                            drew = true;
                        } else if matches!(solid_bg, Some(SkinColorRole::Fixed(_, _, _, 0))) {
                            drew = true;
                        } else {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: rc,
                                radiusX: corner_radius * scale,
                                radiusY: corner_radius * scale,
                            };
                            if let Some(bg) = solid(rt, 24, 28, 38, 0.84 * img_op) {
                                rt.FillRoundedRectangle(&rr, &bg);
                            }
                            let (ar, ag, ab, aa) =
                                SkinColorRole::Accent(180).resolve(cfg, def_txt, def_acc);
                            if let Some(ring) = solid(rt, ar, ag, ab, aa) {
                                rt.DrawEllipse(
                                    &D2D1_ELLIPSE {
                                        point: Vector2 {
                                            X: (rc.left + rc.right) * 0.5,
                                            Y: (rc.top + rc.bottom) * 0.5,
                                        },
                                        radiusX: mw.min(mh) * 0.28,
                                        radiusY: mw.min(mh) * 0.28,
                                    },
                                    &ring,
                                    2.0 * scale,
                                    None,
                                );
                            }
                            drew = true;
                        }
                    } else if let Some(dir) = image_dir {
                        if let Some(ev) = vals.get(&mn.to_ascii_lowercase()) {
                            let stem = ev.text.trim();
                            if !stem.is_empty() {
                                let is_w_icon = skin.measures.iter().any(|m| {
                                    m.name.eq_ignore_ascii_case(mn)
                                        && matches!(
                                            m.kind,
                                            MeasureKind::Weather {
                                                field: WeatherField::IconCode
                                            }
                                        )
                                });
                                let mut stems: Vec<&str> = vec![stem];
                                if is_w_icon {
                                    let st_now = GetLocalTime();
                                    let is_night = st_now.wHour >= 19 || st_now.wHour < 6;
                                    let (_, owm, word) = weather_icon_codes(live.weather_cond, is_night);
                                    stems.push(owm);
                                    stems.push(word);
                                    stems.push("32");
                                    stems.push("na");
                                }
                                'find_img: for cand_stem in stems {
                                    for ext in [".png", ".jpg", ".bmp", ""] {
                                        let cand = dir.join(format!("{}{}", cand_stem, ext));
                                        if cand.is_file() {
                                            if let Some(bmp) = load_skin_image_bitmap(rt, &cand, tint_rgb) {
                                                draw_img_bmp(&bmp);
                                                drew = true;
                                            }
                                            break 'find_img;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !drew {
                    if let Some(tmpl) = image_template {
                        let resolved = expand_inline_measures(tmpl, &vals);
                        let p = PathBuf::from(&resolved);
                        let cand = if p.is_file() {
                            Some(p)
                        } else {
                            let alt1 = skin.ini_path.parent().unwrap_or(&skin.root_dir).join(&resolved);
                            if alt1.is_file() {
                                Some(alt1)
                            } else {
                                let alt2 = skin.root_dir.join(&resolved);
                                alt2.is_file().then_some(alt2)
                            }
                        };
                        if let Some(cp) = cand {
                            if let Some(bmp) = load_skin_image_bitmap(rt, &cp, tint_rgb) {
                                draw_img_bmp(&bmp);
                                drew = true;
                            }
                        }
                    }
                }
                if !drew {
                    if let Some(p) = image_path {
                        if let Some(bmp) = load_skin_image_bitmap(rt, p, tint_rgb) {
                            draw_img_bmp(&bmp);
                        }
                    }
                }
            }
            MeterKind::Rotator {
                measure_name,
                image_path,
                start_angle,
                rotation_angle,
                line_color,
            } => {
                let pct = vals
                    .get(&measure_name.to_ascii_lowercase())
                    .map(|e| e.pct)
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                let ang = start_angle + rotation_angle * pct;
                let cx = mx + mw * 0.5;
                let cy = my + mh * 0.5;
                let mut drew_img = false;
                if let Some(p) = image_path {
                    if let Some(bmp) = load_skin_image_bitmap(rt, p, None) {
                        let mut prev = Matrix3x2::identity();
                        rt.GetTransform(&mut prev);
                        let (s, c) = ang.sin_cos();
                        let rot = Matrix3x2 {
                            M11: c,
                            M12: s,
                            M21: -s,
                            M22: c,
                            M31: cx - cx * c + cy * s,
                            M32: cy - cx * s - cy * c,
                        };
                        rt.SetTransform(&(rot * prev));
                        let rc = D2D_RECT_F {
                            left: mx,
                            top: my,
                            right: mx + mw,
                            bottom: my + mh,
                        };
                        rt.DrawBitmap(
                            &bmp,
                            Some(&rc),
                            op,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                        rt.SetTransform(&prev);
                        drew_img = true;
                    }
                }
                if !drew_img {
                    let r_len = mw.min(mh) * 0.44;
                    let eff_line_col = opt_color_override.unwrap_or(*line_color);
                let (r, g, b, a) = eff_line_col.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            rt.DrawLine(
                                Vector2 { X: cx, Y: cy },
                                Vector2 {
                                    X: cx + r_len * ang.cos(),
                                    Y: cy + r_len * ang.sin(),
                                },
                                &br,
                                (2.2 * scale).max(1.0),
                                None,
                            );
                        }
                    }
                }
            }
            MeterKind::LineGraph {
                measure_names,
                line_colors,
                line_width,
                bg_color,
                flip,
            } => {
                let bg_rc = D2D_RECT_F {
                    left: mx,
                    top: my,
                    right: mx + mw,
                    bottom: my + mh,
                };
                if let Some(bg_role) = bg_color {
                    let (r, g, b, a) = bg_role.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: bg_rc,
                                radiusX: 4.0 * scale,
                                radiusY: 4.0 * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    }
                }
                if let Ok(factory) = rt.GetFactory() {
                    let ss = factory
                        .CreateStrokeStyle(
                            &D2D1_STROKE_STYLE_PROPERTIES {
                                startCap: D2D1_CAP_STYLE_ROUND,
                                endCap: D2D1_CAP_STYLE_ROUND,
                                lineJoin: D2D1_LINE_JOIN_ROUND,
                                ..Default::default()
                            },
                            None,
                        )
                        .ok();
                    for (si, mn) in measure_names.iter().enumerate() {
                        let pct = vals
                            .get(&mn.to_ascii_lowercase())
                            .map(|e| e.pct)
                            .unwrap_or(0.0);
                        let key = format!("{}::{}::L{}", skin.id, meter.name, si);
                        let pts = push_and_read_graph_series(&key, pct, live.is_preview);
                        if pts.len() < 2 {
                            continue;
                        }
                        let col_role = line_colors
                            .get(si)
                            .copied()
                            .unwrap_or(SkinColorRole::Accent(245));
                        let (r, g, b, a) = col_role.resolve(cfg, def_txt, def_acc);
                        if a <= 0.01 {
                            continue;
                        }
                        let step_x = mw / ((pts.len() - 1) as f32).max(1.0);
                        let y_of = |v: f32| {
                            let c = v.clamp(0.0, 1.0);
                            if *flip {
                                my + mh * c
                            } else {
                                my + mh * (1.0 - c)
                            }
                        };
                        let base_y_edge = if *flip { my } else { my + mh };
                        // Translucent area wash under the first series
                        if si == 0 {
                            if let Ok(area) = factory.CreatePathGeometry() {
                                if let Ok(sink) = area.Open() {
                                    sink.BeginFigure(
                                        Vector2 { X: mx, Y: base_y_edge },
                                        D2D1_FIGURE_BEGIN_FILLED,
                                    );
                                    for (pi, &v) in pts.iter().enumerate() {
                                        sink.AddLine(Vector2 {
                                            X: mx + (pi as f32) * step_x,
                                            Y: y_of(v),
                                        });
                                    }
                                    sink.AddLine(Vector2 {
                                        X: mx + mw,
                                        Y: base_y_edge,
                                    });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    if sink.Close().is_ok() {
                                        if let Some(abr) = solid(rt, r, g, b, a * 0.20) {
                                            rt.FillGeometry(&area, &abr, None);
                                        }
                                    }
                                }
                            }
                        }
                        if let Ok(geo) = factory.CreatePathGeometry() {
                            if let Ok(sink) = geo.Open() {
                                sink.BeginFigure(
                                    Vector2 { X: mx, Y: y_of(pts[0]) },
                                    D2D1_FIGURE_BEGIN_HOLLOW,
                                );
                                for (pi, &v) in pts.iter().enumerate().skip(1) {
                                    sink.AddLine(Vector2 {
                                        X: mx + (pi as f32) * step_x,
                                        Y: y_of(v),
                                    });
                                }
                                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                if sink.Close().is_ok() {
                                    if let Some(lbr) = solid(rt, r, g, b, a) {
                                        rt.DrawGeometry(
                                            &geo,
                                            &lbr,
                                            (*line_width * scale).max(1.0),
                                            ss.as_ref(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            MeterKind::Histogram {
                primary_measure,
                secondary_measure,
                primary_color,
                secondary_color,
                bg_color,
                flip,
            } => {
                let bg_rc = D2D_RECT_F {
                    left: mx,
                    top: my,
                    right: mx + mw,
                    bottom: my + mh,
                };
                if let Some(bg_role) = bg_color {
                    let (r, g, b, a) = bg_role.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: bg_rc,
                                radiusX: 4.0 * scale,
                                radiusY: 4.0 * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    }
                }
                if let Ok(factory) = rt.GetFactory() {
                    let mut series: Vec<(&str, SkinColorRole, usize)> = Vec::new();
                    if !primary_measure.is_empty() {
                        series.push((primary_measure.as_str(), *primary_color, 0));
                    }
                    if let Some(ref sm) = secondary_measure {
                        series.push((sm.as_str(), *secondary_color, 1));
                    }
                    let base_y_edge = if *flip { my } else { my + mh };
                    for (mn, role, si) in series {
                        let pct = vals
                            .get(&mn.to_ascii_lowercase())
                            .map(|e| e.pct)
                            .unwrap_or(0.0);
                        let key = format!("{}::{}::H{}", skin.id, meter.name, si);
                        let pts = push_and_read_graph_series(&key, pct, live.is_preview);
                        if pts.len() < 2 {
                            continue;
                        }
                        let (r, g, b, a) = role.resolve(cfg, def_txt, def_acc);
                        if a <= 0.01 {
                            continue;
                        }
                        let step_x = mw / ((pts.len() - 1) as f32).max(1.0);
                        let y_of = |v: f32| {
                            let c = v.clamp(0.0, 1.0);
                            if *flip {
                                my + mh * c
                            } else {
                                my + mh * (1.0 - c)
                            }
                        };
                        if let Ok(geo) = factory.CreatePathGeometry() {
                            if let Ok(sink) = geo.Open() {
                                sink.BeginFigure(
                                    Vector2 { X: mx, Y: base_y_edge },
                                    D2D1_FIGURE_BEGIN_FILLED,
                                );
                                for (pi, &v) in pts.iter().enumerate() {
                                    sink.AddLine(Vector2 {
                                        X: mx + (pi as f32) * step_x,
                                        Y: y_of(v),
                                    });
                                }
                                sink.AddLine(Vector2 {
                                    X: mx + mw,
                                    Y: base_y_edge,
                                });
                                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                if sink.Close().is_ok() {
                                    if let Some(fbr) = solid(rt, r, g, b, a) {
                                        rt.FillGeometry(&geo, &fbr, None);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            MeterKind::Bitmap {
                measure_name,
                image_path,
                frames,
                extend,
                digits,
                zero_frame,
                align_h,
                separation,
                alpha,
                tint,
            } => {
                if let Some(p) = image_path {
                    let img_op = (*alpha as f32 / 255.0) * op;
                    let eff_tint = opt_color_override.or(*tint);
                    let tint_rgb = eff_tint.map(|trole| {
                        let (tr, tg, tb, _) = trole.resolve(cfg, def_txt, def_acc);
                        (tr, tg, tb)
                    });
                    if let Some(bmp) = load_skin_image_bitmap(rt, p, tint_rgb) {
                        let bsz = bmp.GetSize();
                        let bw = bsz.width.max(1.0);
                        let bh = bsz.height.max(1.0);
                        let n_frames = (*frames).max(1);
                        let horiz = bw >= bh;
                        let cw = if horiz { bw / n_frames as f32 } else { bw };
                        let ch = if horiz { bh } else { bh / n_frames as f32 };
                        let frame_src = |fi: u32| -> D2D_RECT_F {
                            let idx = fi.min(n_frames - 1) as f32;
                            if horiz {
                                D2D_RECT_F {
                                    left: idx * cw,
                                    top: 0.0,
                                    right: (idx + 1.0) * cw,
                                    bottom: ch,
                                }
                            } else {
                                D2D_RECT_F {
                                    left: 0.0,
                                    top: idx * ch,
                                    right: cw,
                                    bottom: (idx + 1.0) * ch,
                                }
                            }
                        };
                        let ev = vals.get(&measure_name.to_ascii_lowercase());
                        if *extend {
                            let val_i = ev.map(|e| e.num.round().max(0.0) as u64).unwrap_or(0);
                            let s = format!("{:0width$}", val_i, width = (*digits).max(1) as usize);
                            let step_h = mh.max(8.0);
                            let step_w = (step_h * (cw / ch.max(1.0))).max(4.0);
                            let sep = *separation * scale;
                            let total_w = (s.len() as f32) * step_w
                                + (s.len().saturating_sub(1) as f32) * sep;
                            let start_x = match align_h {
                                AlignH::Left => mx,
                                AlignH::Center => mx - total_w * 0.5,
                                AlignH::Right => mx - total_w,
                            };
                            for (di, ch_dig) in s.chars().enumerate() {
                                let fi = ch_dig.to_digit(10).unwrap_or(0);
                                let src = frame_src(fi);
                                let dst = D2D_RECT_F {
                                    left: start_x + (di as f32) * (step_w + sep),
                                    top: my,
                                    right: start_x + (di as f32) * (step_w + sep) + step_w,
                                    bottom: my + step_h,
                                };
                                rt.DrawBitmap(
                                    &bmp,
                                    Some(&dst),
                                    img_op.clamp(0.0, 1.0),
                                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                    Some(&src),
                                );
                            }
                        } else {
                            let pct = ev.map(|e| e.pct).unwrap_or(0.0).clamp(0.0, 1.0);
                            let fi = if *zero_frame && n_frames >= 2 {
                                if pct <= 0.001 {
                                    0
                                } else {
                                    1 + ((pct * (n_frames - 2) as f32).round() as u32)
                                }
                            } else {
                                (pct * (n_frames - 1) as f32).round() as u32
                            };
                            let src = frame_src(fi);
                            let dst = D2D_RECT_F {
                                left: mx,
                                top: my,
                                right: mx + mw,
                                bottom: my + mh,
                            };
                            rt.DrawBitmap(
                                &bmp,
                                Some(&dst),
                                img_op.clamp(0.0, 1.0),
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                Some(&src),
                            );
                        }
                    }
                }
            }
            MeterKind::Button {
                image_path,
                alpha,
                tint,
            } => {
                if let Some(p) = image_path {
                    let img_op = (*alpha as f32 / 255.0) * op;
                    let eff_tint = opt_color_override.or(*tint);
                    let tint_rgb = eff_tint.map(|trole| {
                        let (tr, tg, tb, _) = trole.resolve(cfg, def_txt, def_acc);
                        (tr, tg, tb)
                    });
                    if let Some(bmp) = load_skin_image_bitmap(rt, p, tint_rgb) {
                        let bsz = bmp.GetSize();
                        let bw = bsz.width.max(3.0);
                        let bh = bsz.height.max(1.0);
                        let cw = bw / 3.0;
                        let is_btn_hov = live.hover_btn == Some(meter_idx as u8);
                        let fi = if is_btn_hov { 2.0 } else { 0.0 };
                        let src = D2D_RECT_F {
                            left: fi * cw,
                            top: 0.0,
                            right: (fi + 1.0) * cw,
                            bottom: bh,
                        };
                        let dst = D2D_RECT_F {
                            left: mx,
                            top: my,
                            right: mx + mw,
                            bottom: my + mh,
                        };
                        rt.DrawBitmap(
                            &bmp,
                            Some(&dst),
                            img_op.clamp(0.0, 1.0),
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            Some(&src),
                        );
                    }
                }
            }
            MeterKind::String {
                text,
                raw_text,
                measure_names,
                font_face,
                font_size,
                font_weight,
                explicit_weight,
                italic,
                color,
                align_h,
                align_v,
                case_mode,
                clip_wrap,
                explicit_w,
                prefix,
                postfix,
                solid_bg,
                padding,
                corner_radius,
                percentual,
                auto_scale,
                num_decimals,
                string_effect,
                effect_color,
                angle_rad,
                char_spacing,
                inline_grad,
                inline_color_pats,
            } => {
                let mut rendered = if let Some(ov) = opt_text_override {
                    if !frame_state.vars.is_empty() && ov.contains('#') {
                        let mut merged = skin.base_vars.clone();
                        merged.extend(frame_state.vars.iter().map(|(k, v)| (k.clone(), v.clone())));
                        expand_vars(ov, &merged)
                    } else {
                        ov.clone()
                    }
                } else if !frame_state.vars.is_empty() {
                    if let Some(ref rt_raw) = raw_text {
                        let mut merged = skin.base_vars.clone();
                        merged.extend(frame_state.vars.iter().map(|(k, v)| (k.clone(), v.clone())));
                        expand_vars(rt_raw, &merged)
                    } else {
                        text.clone()
                    }
                } else {
                    text.clone()
                };
                if measure_names.is_empty() && rendered.is_empty() {
                    if cont_rect.is_some() {
                        rt.PopAxisAlignedClip();
                    }
                    continue;
                }
                for (i, mn) in measure_names.iter().enumerate() {
                    let rep = if let Some(ev) = vals.get(&mn.to_ascii_lowercase()) {
                        if *percentual {
                            let dec = num_decimals.unwrap_or(0);
                            format!("{:.*}", dec, ev.pct * 100.0)
                        } else if *auto_scale {
                            format_autoscale(ev.num, num_decimals.unwrap_or(1))
                        } else if let Some(dec) = *num_decimals {
                            if ev.text.trim().parse::<f32>().is_ok() {
                                format!("{:.*}", dec, ev.num)
                            } else {
                                ev.text.clone()
                            }
                        } else {
                            ev.text.clone()
                        }
                    } else {
                        String::new()
                    };
                    rendered = rendered.replace(&format!("%{}", i + 1), &rep);
                }
                rendered = expand_inline_measures(&rendered, &vals);
                let full = apply_case(&format!("{}{}{}", prefix, rendered, postfix), *case_mode);
                if full.is_empty() {
                    if cont_rect.is_some() {
                        rt.PopAxisAlignedClip();
                    }
                    continue;
                }

                let left = match align_h {
                    AlignH::Left => mx,
                    AlignH::Center => mx - mw * 0.5,
                    AlignH::Right => mx - mw,
                };
                let top = match align_v {
                    AlignV::Top => my,
                    AlignV::Center => my - mh * 0.5,
                    AlignV::Bottom => my - mh,
                };
                let rc = D2D_RECT_F {
                    left,
                    top,
                    right: left + mw,
                    bottom: top + mh,
                };

                let mut prev_xf = Matrix3x2::identity();
                let rotated = angle_rad.abs() > 0.001;
                if rotated {
                    rt.GetTransform(&mut prev_xf);
                    let (s, c) = angle_rad.sin_cos();
                    let rot = Matrix3x2 {
                        M11: c,
                        M12: s,
                        M21: -s,
                        M22: c,
                        M31: mx - mx * c + my * s,
                        M32: my - mx * s - my * c,
                    };
                    rt.SetTransform(&(rot * prev_xf));
                }

                if let Some(bg_role) = solid_bg {
                    let (r, g, b, a) = bg_role.resolve(cfg, def_txt, def_acc);
                    if a > 0.01 {
                        if let Some(br) = solid(rt, r, g, b, a) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: rc,
                                radiusX: corner_radius * scale,
                                radiusY: corner_radius * scale,
                            };
                            rt.FillRoundedRectangle(&rr, &br);
                        }
                    }
                }

                let fsize = (font_size * scale).max(6.0);
                let (resolved_face, chosen_coll, dw_weight, eff_italic) =
                    resolve_skin_font_family_and_weight(
                        dw,
                        skin_fonts.as_ref(),
                        app_fonts,
                        font_face,
                        *font_weight,
                        *explicit_weight,
                        *italic,
                    );
                let style = if eff_italic {
                    DWRITE_FONT_STYLE_ITALIC
                } else {
                    DWRITE_FONT_STYLE_NORMAL
                };
                let face_w = to_wide(&resolved_face);
                let locale_w = to_wide("en-us");

                let tf = dw
                    .CreateTextFormat(
                        PCWSTR(face_w.as_ptr()),
                        chosen_coll,
                        dw_weight,
                        style,
                        windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                        fsize,
                        PCWSTR(locale_w.as_ptr()),
                    )
                    .ok();

                if let Some(tf) = tf {
                    let _ = tf.SetTextAlignment(match align_h {
                        AlignH::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                        AlignH::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                        AlignH::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                    });
                    let _ = tf.SetParagraphAlignment(match align_v {
                        AlignV::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                        AlignV::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                        AlignV::Bottom => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
                    });
                    let multi_wrap = *clip_wrap && *explicit_w && meter.h >= *font_size * 2.1;
                    let _ = tf.SetWordWrapping(if multi_wrap {
                        DWRITE_WORD_WRAPPING_WRAP
                    } else {
                        DWRITE_WORD_WRAPPING_NO_WRAP
                    });
                    let txt_w: Vec<u16> = full.encode_utf16().collect();
                    let pad_l = padding.0 * scale;
                    let pad_t = padding.1 * scale;
                    let pad_r = padding.2 * scale;
                    let pad_b = padding.3 * scale;
                    let lay_w = if *clip_wrap && *explicit_w {
                        (mw - pad_l - pad_r).max(4.0)
                    } else {
                        (mw - pad_l - pad_r)
                            .max(fsize * (full.chars().count().max(4) as f32) * 1.4)
                            .max(800.0)
                    };
                    let lay_h = (mh - pad_t - pad_b).max(fsize * 1.35);
                    let orig_x = match align_h {
                        AlignH::Left => mx + pad_l,
                        AlignH::Center => mx - lay_w * 0.5,
                        AlignH::Right => mx - lay_w - pad_r,
                    };
                    let orig_y = match align_v {
                        AlignV::Top => my + pad_t,
                        AlignV::Center => my - lay_h * 0.5,
                        AlignV::Bottom => my - lay_h - pad_b,
                    };
                    let draw_opts = if *clip_wrap && *explicit_w {
                        D2D1_DRAW_TEXT_OPTIONS_CLIP
                    } else {
                        D2D1_DRAW_TEXT_OPTIONS_NONE
                    };

                    if let Ok(layout) = dw.CreateTextLayout(&txt_w, &tf, lay_w, lay_h) {
                        if char_spacing.abs() > 0.01 {
                            if let Ok(l1) = layout.cast::<IDWriteTextLayout1>() {
                                let sp = *char_spacing * scale;
                                let _ = l1.SetCharacterSpacing(
                                    0.0,
                                    sp,
                                    0.0,
                                    DWRITE_TEXT_RANGE {
                                        startPosition: 0,
                                        length: txt_w.len() as u32,
                                    },
                                );
                            }
                        }

                        // Shadow / Border pass (skip automatic shadow on alpha-masked gradients so transparent halves stay invisible!)
                        if *string_effect == 2 {
                            let (er, eg, eb, ea) = effect_color
                                .map(|c| c.resolve(cfg, def_txt, def_acc))
                                .unwrap_or((0, 0, 0, 0.72 * op));
                            if let Some(ef_br) = solid(rt, er, eg, eb, ea) {
                                let d = (1.1 * scale).max(0.8);
                                for (ox, oy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] {
                                    rt.DrawTextLayout(
                                        Vector2 {
                                            X: orig_x + ox,
                                            Y: orig_y + oy,
                                        },
                                        &layout,
                                        &ef_br,
                                        draw_opts,
                                    );
                                }
                            }
                        } else if (cfg.use_shadow && inline_grad.is_none() && *string_effect != 3) || *string_effect == 1 {
                            let (er, eg, eb, ea) = effect_color
                                .map(|c| c.resolve(cfg, def_txt, def_acc))
                                .unwrap_or((0, 0, 0, 0.52 * op));
                            if let Some(sh_br) = solid(rt, er, eg, eb, ea) {
                                rt.DrawTextLayout(
                                    Vector2 {
                                        X: orig_x + 1.2 * scale,
                                        Y: orig_y + 1.8 * scale,
                                    },
                                    &layout,
                                    &sh_br,
                                    draw_opts,
                                );
                            }
                        }

                        // Apply per-pattern inline color highlights (e.g. `InlinePattern="[MeasureDate]"` -> `#ThemeColor#`)
                        let mut pat_brushes: Vec<ID2D1SolidColorBrush> = Vec::new();
                        for (pat_raw, col_role) in inline_color_pats {
                            let pat_exp =
                                apply_case(&expand_inline_measures(pat_raw, &vals), *case_mode);
                            if pat_exp.is_empty() {
                                continue;
                            }
                            let (pr, pg, pb, pa) = col_role.resolve(cfg, def_txt, def_acc);
                            if pa <= 0.01 {
                                continue;
                            }
                            if let Some(pbr) = solid(rt, pr, pg, pb, pa) {
                                let mut search_from = 0usize;
                                while let Some(rel) = full[search_from..].find(&pat_exp) {
                                    let b_start = search_from + rel;
                                    let u16_start = full[..b_start].encode_utf16().count() as u32;
                                    let u16_len = pat_exp.encode_utf16().count() as u32;
                                    let _ = layout.SetDrawingEffect(
                                        &pbr,
                                        DWRITE_TEXT_RANGE {
                                            startPosition: u16_start,
                                            length: u16_len,
                                        },
                                    );
                                    search_from = b_start + pat_exp.len();
                                    if search_from >= full.len() {
                                        break;
                                    }
                                }
                                pat_brushes.push(pbr);
                            }
                        }

                        // Main text pass: either linear gradient brush over exact glyph metrics or solid ink
                        let main_brush: Option<ID2D1Brush> = if let Some(ref gs) = inline_grad {
                            let mut tm = DWRITE_TEXT_METRICS::default();
                            let glyph_rc = if layout.GetMetrics(&mut tm).is_ok() {
                                D2D_RECT_F {
                                    left: orig_x + tm.left,
                                    top: orig_y + tm.top,
                                    right: orig_x + tm.left + tm.width.max(4.0),
                                    bottom: orig_y + tm.top + tm.height.max(4.0),
                                }
                            } else {
                                rc
                            };
                            create_rect_gradient_brush(rt, glyph_rc, gs, cfg, def_txt, def_acc)
                                .and_then(|gb| gb.cast::<ID2D1Brush>().ok())
                        } else {
                            let eff_col = opt_color_override.unwrap_or(*color);
                            let (r, g, b, a) = eff_col.resolve(cfg, def_txt, def_acc);
                            if a > 0.01 {
                                solid(rt, r, g, b, a).and_then(|sb| sb.cast::<ID2D1Brush>().ok())
                            } else {
                                None
                            }
                        };

                        if let Some(br) = main_brush {
                            rt.DrawTextLayout(
                                Vector2 {
                                    X: orig_x,
                                    Y: orig_y,
                                },
                                &layout,
                                &br,
                                draw_opts,
                            );
                        }
                        drop(pat_brushes);
                    }
                }

                if rotated {
                    rt.SetTransform(&prev_xf);
                }
            }
        }

        if cont_rect.is_some() {
            rt.PopAxisAlignedClip();
        }
    }
}

/// Hit-tests interactive meters (safe media/dock actions and per-meter hover swaps) in skin-local coordinates.
/// Returns `(meter_index, action)`.
pub fn hit_declarative_skin_interactive(
    skin: &ParsedSkin,
    lx: f32,
    ly: f32,
) -> Option<(u8, MediaAction)> {
    let container_rects: HashMap<String, (f32, f32)> = skin
        .meters
        .iter()
        .filter(|m| m.is_container_mask)
        .map(|m| (m.name.to_ascii_lowercase(), (m.x, m.y)))
        .collect();
    let ax = lx - skin.origin_offset_x;
    let ay = ly - skin.origin_offset_y;

    let skin_key = skin.id.to_ascii_lowercase();
    let click_state = SKIN_INTERACTIVE_STATE
        .with(|c| c.borrow().get(&skin_key).cloned())
        .unwrap_or_default();

    for (idx, meter) in skin.meters.iter().enumerate().rev() {
        let Some(act) = meter.action else {
            continue;
        };
        if meter.is_container_mask || idx > u8::MAX as usize {
            continue;
        }
        let mname_low = meter.name.to_ascii_lowercase();
        let hover_group = meter
            .groups
            .iter()
            .any(|g| skin.hover_groups.iter().any(|hg| hg == g));
        let vis = if let Some(&v) = click_state.meter_vis.get(&mname_low) {
            v
        } else if let Some(&gv) = meter
            .groups
            .iter()
            .find_map(|g| click_state.group_vis.get(g))
        {
            gv
        } else {
            !meter.hidden
        };
        if !vis && !hover_group {
            continue;
        }
        let (off_x, off_y) = meter
            .container
            .as_ref()
            .and_then(|c| container_rects.get(&c.to_ascii_lowercase()).copied())
            .unwrap_or((0.0, 0.0));
        let mx = meter.x + off_x;
        let my = meter.y + off_y;
        let (x0, y0) = match &meter.kind {
            MeterKind::String { align_h, align_v, .. } => {
                let l = match align_h {
                    AlignH::Left => mx,
                    AlignH::Center => mx - meter.w * 0.5,
                    AlignH::Right => mx - meter.w,
                };
                let t = match align_v {
                    AlignV::Top => my,
                    AlignV::Center => my - meter.h * 0.5,
                    AlignV::Bottom => my - meter.h,
                };
                (l, t)
            }
            _ => (mx, my),
        };
        if ax >= x0 - 4.0 && ax <= x0 + meter.w + 4.0 && ay >= y0 - 4.0 && ay <= y0 + meter.h + 4.0
        {
            return Some((idx as u8, act));
        }
    }
    None
}

/// Hit-tests clickable safe actions in skin-local coordinates.
#[allow(dead_code)]
pub fn hit_declarative_skin_action(skin: &ParsedSkin, lx: f32, ly: f32) -> Option<MediaAction> {
    hit_declarative_skin_interactive(skin, lx, ly)
        .map(|(_, act)| act)
        .filter(|a| *a != MediaAction::HoverOnly)
}

// =================================================================================================
// Runtime Skin Registry Cache (`ParsedSkin` loaded lazily from `%APPDATA%\AutumnDeck\UserSkins\`)
// =================================================================================================

fn skin_registry() -> &'static Mutex<HashMap<String, Option<ParsedSkin>>> {
    static REG: OnceLock<Mutex<HashMap<String, Option<ParsedSkin>>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

pub const SUBMIT_TEST_SKIN_ID: &str = "submit-preview-test";

pub fn invalidate_loaded_skin(skin_id: &str) {
    let low = skin_id.to_ascii_lowercase();
    let prefix = format!("{}::", low);
    if let Ok(mut g) = skin_registry().lock() {
        g.retain(|k, _| k != &low && !k.starts_with(&prefix));
    }
    clear_user_skin_render_caches();
}

fn is_helper_or_settings_ini_path(rel_low: &str, fname_low: &str) -> bool {
    if fname_low == "rmskin.ini"
        || fname_low == "variables.ini"
        || fname_low == "base.ini"
        || fname_low == "rainmeter.ini"
        || fname_low == "intro.ini"
        || fname_low == "about.ini"
        || fname_low == "welcome.ini"
        || fname_low == "setup.ini"
        || fname_low == "help.ini"
        || fname_low == "changelog.ini"
        || fname_low == "updater.ini"
        || fname_low == "getaudiodevices.ini"
        || fname_low.starts_with("settings")
        || fname_low.starts_with("config")
        || fname_low.starts_with("language")
        || fname_low.starts_with("generate")
        || fname_low.starts_with("prompt_")
        || fname_low.starts_with("colorpicker")
        || fname_low.starts_with("tooltip")
    {
        return true;
    }
    for seg in rel_low.split(['/', '\\']) {
        if matches!(
            seg,
            "@resources"
                | "@backup"
                | "settings"
                | "options"
                | "language"
                | "languages"
                | "lang"
                | "about"
                | "welcome"
                | "setup"
                | "help"
                | "menu"
                | "initialize"
                | "submodules"
                | "dev"
                | "layouts"
                | "misc"
                | "clone"
                | "clone_2"
                | "addons"
                | "plugins"
        ) {
            return true;
        }
    }
    false
}

/// Discovers real desktop skin `.ini` files inside `dir`, excluding `@Resources`, Settings,
/// Options, and helper configs, ordered with top-level primary skins first.
pub fn discover_skin_inis_in_dir(dir: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, d: &Path, depth: usize, out: &mut Vec<(usize, usize, PathBuf)>) {
        if depth > 6 {
            return;
        }
        if let Ok(rd) = fs::read_dir(d) {
            for ent in rd.flatten() {
                let p = ent.path();
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let rel = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if p.is_dir() {
                    if !is_helper_or_settings_ini_path(&rel, "") {
                        walk(root, &p, depth + 1, out);
                    }
                } else if p.is_file()
                    && name.ends_with(".ini")
                    && !is_helper_or_settings_ini_path(&rel, &name)
                {
                    let meter_score = read_ini_text_any_encoding(&p)
                        .map(|t| {
                            let low = t.to_ascii_lowercase();
                            low.matches("meter=").count() + low.matches("@include").count()
                        })
                        .unwrap_or(0);
                    out.push((depth, meter_score, p));
                }
            }
        }
    }
    let mut cands = Vec::new();
    walk(dir, dir, 0, &mut cands);
    cands.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    cands.into_iter().map(|(_, _, p)| p).collect()
}

pub fn find_primary_ini_in_dir(dir: &Path) -> Option<PathBuf> {
    // 1. Direct `skin.ini` at root (AutumnDeck catalog format)
    let direct = dir.join("skin.ini");
    if direct.is_file() {
        return Some(direct);
    }
    // 2. Smart discovery excluding Settings/Options/@Resources/helper configs
    if let Some(best) = discover_skin_inis_in_dir(dir).into_iter().next() {
        return Some(best);
    }
    // 3. Fallback: any non-RMSKIN `.ini` outside `@Resources`
    fn walk_any(d: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 5 {
            return;
        }
        if let Ok(rd) = fs::read_dir(d) {
            for ent in rd.flatten() {
                let p = ent.path();
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if p.is_dir() {
                    if name != "@resources" {
                        walk_any(&p, depth + 1, out);
                    }
                } else if p.is_file() && name.ends_with(".ini") && name != "rmskin.ini" {
                    out.push(p);
                }
            }
        }
    }
    let mut fallback = Vec::new();
    walk_any(dir, 0, &mut fallback);
    fallback.sort_by(|a, b| {
        let sa = read_ini_text_any_encoding(a)
            .map(|t| t.to_ascii_lowercase().matches("meter=").count())
            .unwrap_or(0);
        let sb = read_ini_text_any_encoding(b)
            .map(|t| t.to_ascii_lowercase().matches("meter=").count())
            .unwrap_or(0);
        sb.cmp(&sa)
    });
    fallback.into_iter().next()
}

pub fn load_or_get_parsed_skin(skin_id: &str) -> Option<ParsedSkin> {
    load_or_get_parsed_skin_with_options(skin_id, &[])
}

pub fn load_or_get_parsed_skin_with_options(
    skin_id: &str,
    option_overrides: &[(String, String)],
) -> Option<ParsedSkin> {
    if !is_safe_skin_id(skin_id) {
        return None;
    }
    let key = if option_overrides.is_empty() {
        skin_id.to_ascii_lowercase()
    } else {
        let mut pairs: Vec<String> = option_overrides
            .iter()
            .map(|(k, v)| format!("{}={}", k.to_ascii_lowercase(), v))
            .collect();
        pairs.sort();
        format!("{}::{}", skin_id.to_ascii_lowercase(), pairs.join(";"))
    };
    if let Ok(g) = skin_registry().lock() {
        if let Some(cached) = g.get(&key) {
            return cached.clone();
        }
    }
    let loaded = (|| {
        let dir = user_skin_dir(skin_id)?;
        if dir.join(DELETED_TOMBSTONE_FILE).exists() {
            return None;
        }
        let ini = find_primary_ini_in_dir(&dir)?;
        parse_skin_file_with_options(skin_id, &dir, &ini, option_overrides).ok()
    })();
    if let Ok(mut g) = skin_registry().lock() {
        g.insert(key, loaded.clone());
    }
    loaded
}

/// Copies a validated submission bundle into the temporary local test slot (`SUBMIT_TEST_SKIN_ID`)
/// so creators can test their skin live on the real Windows desktop before submitting to GitHub.
pub fn install_local_test_skin_from_bundle(
    bundle: &crate::catalog_submit::ValidatedSubmissionBundle,
) -> Result<ParsedSkin, String> {
    let _ = remove_installed_user_skin(SUBMIT_TEST_SKIN_ID);
    let dest_dir = user_skin_dir(SUBMIT_TEST_SKIN_ID)
        .ok_or_else(|| "Cannot resolve test skin directory".to_string())?;
    let _ = fs::remove_file(dest_dir.join(DELETED_TOMBSTONE_FILE));
    fs::create_dir_all(&dest_dir).map_err(|e| format!("Cannot create test folder: {}", e))?;
    let ini_path = dest_dir.join("skin.ini");
    fs::write(&ini_path, &bundle.ini_bytes_lf)
        .map_err(|e| format!("Cannot write test skin.ini: {}", e))?;
    for a in &bundle.assets {
        let mut out_path = dest_dir.clone();
        for seg in a.rel_path.replace('\\', "/").split('/') {
            out_path.push(seg);
        }
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&out_path, &a.bytes)
            .map_err(|e| format!("Cannot copy test asset {}: {}", a.rel_path, e))?;
    }
    invalidate_loaded_skin(SUBMIT_TEST_SKIN_ID);
    parse_skin_file(SUBMIT_TEST_SKIN_ID, &dest_dir, &ini_path)
}

/// Lists all valid installed user skin IDs found on disk under `%APPDATA%\AutumnDeck\UserSkins\`.
pub fn list_installed_user_skin_ids() -> Vec<String> {
    reap_deleted_user_skins();
    let root = user_skins_root_dir();
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() && !p.join(DELETED_TOMBSTONE_FILE).exists() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    if !name.eq_ignore_ascii_case(SUBMIT_TEST_SKIN_ID)
                        && is_safe_skin_id(name)
                        && find_primary_ini_in_dir(&p).is_some()
                    {
                        out.push(name.to_string());
                    }
                }
            }
        }
    }
    out.sort();
    out
}

pub fn remove_installed_user_skin(skin_id: &str) -> Result<(), String> {
    let dir = user_skin_dir(skin_id).ok_or_else(|| "Invalid skin ID".to_string())?;
    // Clear caches & notify every render thread BEFORE removing files so DirectWrite/WIC release locks
    invalidate_loaded_skin(skin_id);
    if !dir.exists() {
        return Ok(());
    }
    clear_readonly_recursive(&dir);
    let mut last_err = None;
    for attempt in 0..6 {
        match fs::remove_dir_all(&dir) {
            Ok(()) => {
                invalidate_loaded_skin(skin_id);
                return Ok(());
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < 5 {
                    std::thread::sleep(std::time::Duration::from_millis(45));
                }
            }
        }
    }
    // If another thread momentarily holds a font/file handle, tombstone it so the UI hides it immediately
    // and `reap_deleted_user_skins()` removes the directory as soon as the handle closes.
    if fs::write(dir.join(DELETED_TOMBSTONE_FILE), b"1").is_ok() {
        if let Ok(mut g) = skin_registry().lock() {
            g.insert(skin_id.to_ascii_lowercase(), None);
        }
        return Ok(());
    }
    Err(format!(
        "Failed to delete skin folder: {}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

// =================================================================================================
// Pure-Rust Safe `.rmskin` (ZIP + RFC 1951 DEFLATE) & Standalone `.ini` Importer
// =================================================================================================

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }
    fn fill(&mut self, n: u32) {
        while self.bit_cnt < n && self.pos < self.data.len() {
            self.bit_buf |= (self.data[self.pos] as u32) << self.bit_cnt;
            self.bit_cnt += 8;
            self.pos += 1;
        }
    }
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.fill(n);
        if self.bit_cnt < n {
            return Err("Unexpected EOF in deflate stream".to_string());
        }
        let val = self.bit_buf & ((1u32 << n) - 1);
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }
    fn align_byte(&mut self) {
        let drop = self.bit_cnt & 7;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }
    fn read_u16_aligned(&mut self) -> Result<u16, String> {
        self.align_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }
}

struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len as usize >= 16 {
                return Err("Invalid Huffman code length".to_string());
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..16 {
            offsets[bits] = total;
            total += counts[bits];
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let idx = offsets[len as usize] as usize;
                symbols[idx] = sym as u16;
                offsets[len as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for bits in 1..16 {
            code |= br.read_bits(1)? as i32;
            let cnt = self.counts[bits] as i32;
            if code - cnt < first {
                let idx = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(idx)
                    .copied()
                    .ok_or_else(|| "Huffman decode out of range".to_string());
            }
            index += cnt;
            first = (first + cnt) << 1;
            code <<= 1;
        }
        Err("Invalid Huffman symbol".to_string())
    }
}

fn inflate_deflate(src: &[u8], max_out: usize) -> Result<Vec<u8>, String> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = BitReader::new(src);
    let mut out = Vec::new();

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                let len = br.read_u16_aligned()? as usize;
                let nlen = br.read_u16_aligned()?;
                if (len as u16) != !nlen {
                    return Err("Corrupt stored deflate block".to_string());
                }
                if out.len() + len > max_out {
                    return Err("Decompressed file exceeds safety limit".to_string());
                }
                for _ in 0..len {
                    out.push(br.read_bits(8)? as u8);
                }
            }
            1 | 2 => {
                let (lit_tbl, dist_tbl) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    for i in 0..=143 {
                        ll[i] = 8;
                    }
                    for i in 144..=255 {
                        ll[i] = 9;
                    }
                    for i in 256..=279 {
                        ll[i] = 7;
                    }
                    for i in 280..=287 {
                        ll[i] = 8;
                    }
                    let dl = [5u8; 32];
                    (HuffTable::build(&ll)?, HuffTable::build(&dl)?)
                } else {
                    let hlit = (br.read_bits(5)? + 257) as usize;
                    let hdist = (br.read_bits(5)? + 1) as usize;
                    let hclen = (br.read_bits(4)? + 4) as usize;
                    let mut cl = [0u8; 19];
                    for i in 0..hclen {
                        cl[CL_ORDER[i]] = br.read_bits(3)? as u8;
                    }
                    let cl_tbl = HuffTable::build(&cl)?;
                    let total = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total);
                    while lengths.len() < total {
                        let sym = cl_tbl.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let rep = br.read_bits(2)? as usize + 3;
                                let prev = *lengths
                                    .last()
                                    .ok_or_else(|| "Invalid repeat in Huffman table".to_string())?;
                                for _ in 0..rep {
                                    lengths.push(prev);
                                }
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                for _ in 0..rep {
                                    lengths.push(0);
                                }
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                for _ in 0..rep {
                                    lengths.push(0);
                                }
                            }
                            _ => return Err("Invalid code-length symbol".to_string()),
                        }
                    }
                    if lengths.len() != total {
                        return Err("Huffman length table overrun".to_string());
                    }
                    (
                        HuffTable::build(&lengths[..hlit])?,
                        HuffTable::build(&lengths[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_tbl.decode(&mut br)?;
                    if sym < 256 {
                        if out.len() >= max_out {
                            return Err("Decompressed file exceeds safety limit".to_string());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let li = (sym as usize).saturating_sub(257);
                        if li >= LEN_BASE.len() {
                            return Err("Invalid deflate length code".to_string());
                        }
                        let length = LEN_BASE[li] as usize + br.read_bits(LEN_EXTRA[li])? as usize;
                        let di = dist_tbl.decode(&mut br)? as usize;
                        if di >= DIST_BASE.len() {
                            return Err("Invalid deflate distance code".to_string());
                        }
                        let dist = DIST_BASE[di] as usize + br.read_bits(DIST_EXTRA[di])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("Invalid deflate back-reference".to_string());
                        }
                        if out.len() + length > max_out {
                            return Err("Decompressed file exceeds safety limit".to_string());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err("Invalid deflate block type".to_string()),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}

fn read_u16_le(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(off)?, *b.get(off + 1)?]))
}

fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

fn is_allowed_skin_asset_ext(name_low: &str) -> bool {
    name_low.ends_with(".ini")
        || name_low.ends_with(".inc")
        || name_low.ends_with(".txt")
        || name_low.ends_with(".png")
        || name_low.ends_with(".jpg")
        || name_low.ends_with(".jpeg")
        || name_low.ends_with(".bmp")
        || name_low.ends_with(".ttf")
        || name_low.ends_with(".otf")
}

fn is_extensionless_text_candidate(name_low: &str) -> bool {
    let fname = name_low.rsplit(['/', '\\']).next().unwrap_or(name_low);
    !fname.is_empty() && !fname.contains('.') && !fname.starts_with('.')
}

fn is_safe_plain_text_include(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > 512 * 1024 {
        return false;
    }
    if bytes.starts_with(b"MZ") || bytes.starts_with(b"\x7fELF") || bytes.starts_with(b"PK") {
        return false;
    }
    // Allow UTF-16LE/BE BOM text files
    if bytes.len() >= 2 && ((bytes[0] == 0xFF && bytes[1] == 0xFE) || (bytes[0] == 0xFE && bytes[1] == 0xFF)) {
        return true;
    }
    // Reject binary files containing NUL bytes
    !bytes.iter().take(4096).any(|&b| b == 0)
}

/// Safely extracts a `.rmskin` / `.zip` archive into `dest_dir` with strict security guards.
/// Skips `.dll`/`.exe`/`.lua`/scripts cleanly and records them in `skipped_files`.
pub fn extract_rmskin_bytes_safely(
    zip: &[u8],
    dest_dir: &Path,
) -> Result<(usize, Vec<String>), String> {
    if zip.len() < 22 {
        return Err("Archive is too small to be a valid .rmskin/.zip".to_string());
    }
    // Locate End of Central Directory (0x06054b50)
    let search_start = zip.len().saturating_sub(65_557);
    let mut eocd_off = None;
    for i in (search_start..=zip.len() - 22).rev() {
        if read_u32_le(zip, i) == Some(0x0605_4b50) {
            eocd_off = Some(i);
            break;
        }
    }
    let eocd = eocd_off.ok_or_else(|| "Not a valid .rmskin / ZIP archive".to_string())?;
    let entry_count = read_u16_le(zip, eocd + 10).ok_or("Corrupt ZIP entry count")? as usize;
    let cd_offset = read_u32_le(zip, eocd + 16).ok_or("Corrupt ZIP CD offset")? as usize;

    let _ = fs::create_dir_all(dest_dir);
    let mut cursor = cd_offset;
    let mut extracted = 0usize;
    let mut total_bytes = 0usize;
    let mut skipped = Vec::new();

    for _ in 0..entry_count.min(MAX_ZIP_FILES * 2) {
        if read_u32_le(zip, cursor) != Some(0x0201_4b50) {
            break;
        }
        let method = read_u16_le(zip, cursor + 10).ok_or("Corrupt ZIP method")?;
        let comp_sz = read_u32_le(zip, cursor + 20).ok_or("Corrupt ZIP comp_sz")? as usize;
        let uncomp_sz = read_u32_le(zip, cursor + 24).ok_or("Corrupt ZIP uncomp_sz")? as usize;
        let name_len = read_u16_le(zip, cursor + 28).ok_or("Corrupt ZIP name_len")? as usize;
        let extra_len = read_u16_le(zip, cursor + 30).ok_or("Corrupt ZIP extra_len")? as usize;
        let comm_len = read_u16_le(zip, cursor + 32).ok_or("Corrupt ZIP comm_len")? as usize;
        let local_off = read_u32_le(zip, cursor + 42).ok_or("Corrupt ZIP local_off")? as usize;

        let name_bytes = zip
            .get(cursor + 46..cursor + 46 + name_len)
            .ok_or("Corrupt ZIP filename")?;
        let raw_name = String::from_utf8_lossy(name_bytes).replace('\\', "/");
        cursor += 46 + name_len + extra_len + comm_len;

        if raw_name.ends_with('/') {
            continue;
        }
        // Reject zip-slip traversal or absolute paths
        if raw_name.starts_with('/')
            || raw_name.contains(':')
            || raw_name.split('/').any(|seg| seg == ".." || seg.is_empty())
        {
            skipped.push(format!("Unsafe path: {}", raw_name));
            continue;
        }
        let low = raw_name.to_ascii_lowercase();
        // Skip Rainmeter plugin binaries & scripts cleanly for Microsoft Store safety
        if low.starts_with("plugins/")
            || low.ends_with(".dll")
            || low.ends_with(".exe")
            || low.ends_with(".lua")
            || low.ends_with(".ps1")
            || low.ends_with(".bat")
            || low.ends_with(".cmd")
            || low.ends_with(".vbs")
            || low.ends_with(".js")
            || low.ends_with(".py")
            || low.ends_with(".msi")
            || low.ends_with(".reg")
        {
            let fname = raw_name.rsplit('/').next().unwrap_or(&raw_name);
            skipped.push(format!("Blocked: {}", fname));
            continue;
        }
        let ext_ok = is_allowed_skin_asset_ext(&low);
        let extless_ok = !ext_ok && is_extensionless_text_candidate(&low);
        if !ext_ok && !extless_ok {
            continue;
        }
        if extracted >= MAX_ZIP_FILES
            || uncomp_sz > MAX_SINGLE_FILE_BYTES
            || total_bytes + uncomp_sz > MAX_ZIP_TOTAL_BYTES
        {
            skipped.push(format!("Too large: {}", raw_name));
            continue;
        }

        // Read local file header to locate compressed payload
        if read_u32_le(zip, local_off) != Some(0x0403_4b50) {
            continue;
        }
        let l_name_len = read_u16_le(zip, local_off + 26).ok_or("Corrupt local header")? as usize;
        let l_extra_len = read_u16_le(zip, local_off + 28).ok_or("Corrupt local header")? as usize;
        let data_start = local_off + 30 + l_name_len + l_extra_len;
        let payload = zip
            .get(data_start..data_start + comp_sz)
            .ok_or("Truncated ZIP payload")?;

        let content = match method {
            0 => payload.to_vec(),
            8 => inflate_deflate(payload, MAX_SINGLE_FILE_BYTES)?,
            other => {
                skipped.push(format!("Unsupported zip method {}: {}", other, raw_name));
                continue;
            }
        };
        if extless_ok && !is_safe_plain_text_include(&content) {
            continue;
        }

        let mut rel_path = PathBuf::new();
        for seg in raw_name.split('/') {
            rel_path.push(seg);
        }
        let out_path = dest_dir.join(&rel_path);
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&out_path, &content).map_err(|e| format!("Extract write failed: {}", e))?;
        extracted += 1;
        total_bytes += content.len();
    }

    if extracted == 0 {
        return Err("Archive contained no supported skin files (.ini/.png/.ttf)".to_string());
    }
    Ok((extracted, skipped))
}

fn copy_safe_skin_tree(src: &Path, dst: &Path, budget: &mut usize, depth: usize) {
    if depth > 6 || *budget == 0 || !src.is_dir() {
        return;
    }
    let _ = fs::create_dir_all(dst);
    let Ok(rd) = fs::read_dir(src) else {
        return;
    };
    for ent in rd.flatten() {
        if *budget == 0 {
            break;
        }
        let p = ent.path();
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if p.is_dir() {
            if !matches!(name.as_str(), "plugins" | "addons" | ".git") {
                copy_safe_skin_tree(&p, &dst.join(ent.file_name()), budget, depth + 1);
            }
        } else if p.is_file() {
            if name.ends_with(".dll")
                || name.ends_with(".exe")
                || name.ends_with(".lua")
                || name.ends_with(".ps1")
                || name.ends_with(".bat")
                || name.ends_with(".cmd")
                || name.ends_with(".vbs")
            {
                continue;
            }
            let ok = is_allowed_skin_asset_ext(&name)
                || (is_extensionless_text_candidate(&name)
                    && fs::read(&p)
                        .map(|b| is_safe_plain_text_include(&b))
                        .unwrap_or(false));
            if ok {
                if let Ok(meta) = fs::metadata(&p) {
                    if meta.len() <= MAX_SINGLE_FILE_BYTES as u64 {
                        if fs::copy(&p, dst.join(ent.file_name())).is_ok() {
                            *budget = budget.saturating_sub(1);
                        }
                    }
                }
            }
        }
    }
}

fn find_ancestor_resources_dir(start_dir: &Path) -> Option<PathBuf> {
    let mut cur = Some(start_dir);
    for _ in 0..4 {
        if let Some(d) = cur {
            let cand = d.join("@Resources");
            if cand.is_dir() {
                return Some(cand);
            }
            cur = d.parent();
        }
    }
    None
}

/// Imports either a multi-skin `.rmskin` / `.zip` package OR a standalone `.ini` skin
/// (including sibling `.inc`/assets and ancestor `@Resources/`) into `%APPDATA%\AutumnDeck\UserSkins\`.
/// Returns every valid renderable `(ParsedSkin, SkinCompatReport)` found in the package (up to 8).
pub fn import_local_skin_package(
    src_path: &Path,
) -> Result<Vec<(ParsedSkin, SkinCompatReport)>, String> {
    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported-skin");
    let base_id = sanitize_skin_id(stem);
    let ext = src_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "ini" {
        let dest_dir = user_skin_dir(&base_id).ok_or_else(|| "Invalid skin ID".to_string())?;
        if dest_dir.exists() {
            let _ = fs::remove_dir_all(&dest_dir);
        }
        fs::create_dir_all(&dest_dir).map_err(|e| format!("Cannot create UserSkins dir: {}", e))?;

        let content = fs::read(src_path).map_err(|e| format!("Cannot read .ini: {}", e))?;
        if content.len() > MAX_SINGLE_FILE_BYTES {
            let _ = fs::remove_dir_all(&dest_dir);
            return Err("Skin .ini exceeds size limit".to_string());
        }
        let target_ini = dest_dir.join("skin.ini");
        fs::write(&target_ini, &content)
            .map_err(|e| format!("Failed to save skin.ini: {}", e))?;

        if let Some(src_dir) = src_path.parent() {
            // Copy safe sibling assets (.inc, .txt, images, fonts, extensionless text includes)
            let mut budget = 64usize;
            if let Ok(rd) = fs::read_dir(src_dir) {
                for ent in rd.flatten() {
                    if budget == 0 {
                        break;
                    }
                    let p = ent.path();
                    if p.is_file() && p != src_path {
                        let low = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let ok = (is_allowed_skin_asset_ext(&low) && !low.ends_with(".ini"))
                            || (is_extensionless_text_candidate(&low)
                                && fs::read(&p)
                                    .map(|b| is_safe_plain_text_include(&b))
                                    .unwrap_or(false));
                        if ok {
                            if let Ok(meta) = fs::metadata(&p) {
                                if meta.len() <= MAX_SINGLE_FILE_BYTES as u64
                                    && fs::copy(&p, dest_dir.join(ent.file_name())).is_ok()
                                {
                                    budget = budget.saturating_sub(1);
                                }
                            }
                        }
                    }
                }
            }
            // Also copy ancestor `@Resources/` so `#@#shared.inc`, `#@#Fonts\`, `#@#Languages\` work!
            if let Some(res_src) = find_ancestor_resources_dir(src_dir) {
                let mut res_budget = 160usize;
                copy_safe_skin_tree(&res_src, &dest_dir.join("@Resources"), &mut res_budget, 0);
            }
        }

        match parse_skin_file(&base_id, &dest_dir, &target_ini) {
            Ok(parsed) => {
                let report = parsed.compat.clone();
                invalidate_loaded_skin(&base_id);
                return Ok(vec![(parsed, report)]);
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&dest_dir);
                return Err(e);
            }
        }
    }

    if ext != "rmskin" && ext != "zip" {
        return Err("Select a .rmskin, .zip, or .ini Rainmeter skin file".to_string());
    }

    let bytes = fs::read(src_path).map_err(|e| format!("Cannot read archive: {}", e))?;
    let stage_dir = user_skins_root_dir().join(format!(".stage-{}", unsafe { GetTickCount64() }));
    let _ = fs::remove_dir_all(&stage_dir);
    let (_, extra_skipped) = match extract_rmskin_bytes_safely(&bytes, &stage_dir) {
        Ok(res) => res,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
    };

    let all_inis = discover_skin_inis_in_dir(&stage_dir);
    if all_inis.is_empty() {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("No valid skin .ini found inside package".to_string());
    }

    // Select up to 8 distinct skins, preferring 1 primary .ini per subfolder first (so suites like
    // Elementary import Analog + Chronophage + Date + Media + System instead of 3 Media variants!)
    let mut selected_inis: Vec<PathBuf> = Vec::new();
    let mut seen_dirs: Vec<PathBuf> = Vec::new();
    for ini in &all_inis {
        if selected_inis.len() >= 8 {
            break;
        }
        let parent = ini.parent().unwrap_or(&stage_dir).to_path_buf();
        if !seen_dirs.contains(&parent) {
            seen_dirs.push(parent);
            selected_inis.push(ini.clone());
        }
    }
    // If single folder has multiple distinct top-level skins (e.g. Cleartext.ini + Cleartext Pure.ini), include up to 4
    if selected_inis.len() == 1 && all_inis.len() > 1 {
        for ini in all_inis.iter().skip(1).take(3) {
            selected_inis.push(ini.clone());
        }
    }

    let mut imported: Vec<(ParsedSkin, SkinCompatReport)> = Vec::new();
    let multi = selected_inis.len() > 1;

    for (idx, stage_ini) in selected_inis.iter().enumerate() {
        let ini_stem = stage_ini
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("skin");
        let sub_id = if !multi {
            base_id.clone()
        } else {
            let folder_hint = stage_ini
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let suffix = if !folder_hint.is_empty()
                && !folder_hint.eq_ignore_ascii_case("skins")
                && !sanitize_skin_id(folder_hint).eq_ignore_ascii_case(&base_id)
                && !ini_stem.to_ascii_lowercase().contains(&folder_hint.to_ascii_lowercase())
            {
                format!("{}-{}", folder_hint, ini_stem)
            } else {
                ini_stem.to_string()
            };
            let cand = sanitize_skin_id(&format!("{}-{}", base_id, suffix));
            if imported.iter().any(|(p, _)| p.id == cand) {
                sanitize_skin_id(&format!("{}-{}", cand, idx + 1))
            } else {
                cand
            }
        };
        let Some(dest_dir) = user_skin_dir(&sub_id) else {
            continue;
        };
        if dest_dir.exists() {
            let _ = fs::remove_dir_all(&dest_dir);
        }
        if fs::create_dir_all(&dest_dir).is_err() {
            continue;
        }

        let target_ini = dest_dir.join("skin.ini");
        if fs::copy(stage_ini, &target_ini).is_err() {
            let _ = fs::remove_dir_all(&dest_dir);
            continue;
        }
        if let Some(src_dir) = stage_ini.parent() {
            let mut sib_budget = 64usize;
            if let Ok(rd) = fs::read_dir(src_dir) {
                for ent in rd.flatten() {
                    if sib_budget == 0 {
                        break;
                    }
                    let p = ent.path();
                    if p.is_file() && p != *stage_ini {
                        let low = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if !low.ends_with(".ini") {
                            let _ = fs::copy(&p, dest_dir.join(ent.file_name()));
                            sib_budget = sib_budget.saturating_sub(1);
                        }
                    }
                }
            }
            if let Some(res_src) = find_ancestor_resources_dir(src_dir) {
                let mut res_budget = 192usize;
                copy_safe_skin_tree(&res_src, &dest_dir.join("@Resources"), &mut res_budget, 0);
            }
        }

        match parse_skin_file(&sub_id, &dest_dir, &target_ini) {
            Ok(mut parsed) => {
                parsed.compat.skipped_items.extend(extra_skipped.clone());
                let report = parsed.compat.clone();
                invalidate_loaded_skin(&sub_id);
                imported.push((parsed, report));
            }
            Err(_) => {
                let _ = fs::remove_dir_all(&dest_dir);
            }
        }
    }

    let _ = fs::remove_dir_all(&stage_dir);
    if imported.is_empty() {
        return Err("No supported Rainmeter meters found in package".to_string());
    }
    Ok(imported)
}

/// Imports a `.rmskin` / `.zip` / `.ini` and returns the primary `(ParsedSkin, SkinCompatReport)`.
#[allow(dead_code)]
pub fn import_local_skin_file(src_path: &Path) -> Result<(ParsedSkin, SkinCompatReport), String> {
    let all = import_local_skin_package(src_path)?;
    all.into_iter()
        .next()
        .ok_or_else(|| "No valid skin imported".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in entries {
            let local_off = zip.len() as u32;
            let nb = name.as_bytes();
            // Local file header
            zip.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            zip.extend_from_slice(&20u16.to_le_bytes()); // version
            zip.extend_from_slice(&0u16.to_le_bytes()); // flags
            zip.extend_from_slice(&0u16.to_le_bytes()); // method = stored
            zip.extend_from_slice(&0u16.to_le_bytes()); // time
            zip.extend_from_slice(&0u16.to_le_bytes()); // date
            zip.extend_from_slice(&0u32.to_le_bytes()); // crc (unchecked)
            zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(nb);
            zip.extend_from_slice(data);

            // Central directory entry
            cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&local_off.to_le_bytes());
            cd.extend_from_slice(nb);
        }
        let cd_off = zip.len() as u32;
        let cd_sz = cd.len() as u32;
        zip.extend_from_slice(&cd);
        // EOCD
        zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        zip.extend_from_slice(&cd_sz.to_le_bytes());
        zip.extend_from_slice(&cd_off.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    #[test]
    fn rmskin_extractor_blocks_dlls_lua_and_zip_slip() {
        let tmp = std::env::temp_dir().join("autumndeck_test_rmskin_extract");
        let _ = fs::remove_dir_all(&tmp);
        let skin_ini = b"[Metadata]\nName=Safe Clock\n[MeasureTime]\nMeasure=Time\nFormat=%H:%M\n[MeterClock]\nMeter=String\nMeasureName=MeasureTime\nFontSize=36\n";
        let zip = build_minimal_stored_zip(&[
            ("Skins/SafeClock/Clock.ini", skin_ini),
            ("Plugins/AudioLevel.dll", b"MZFAKE"),
            ("Skins/SafeClock/helper.lua", b"function Update() end"),
            ("../evil.ini", b"nope"),
        ]);
        let (count, skipped) = extract_rmskin_bytes_safely(&zip, &tmp).expect("extract must succeed");
        assert_eq!(count, 1);
        assert!(skipped.iter().any(|s| s.contains("AudioLevel.dll")));
        assert!(skipped.iter().any(|s| s.contains("helper.lua")));
        assert!(skipped.iter().any(|s| s.contains("Unsafe path")));
        assert!(!tmp.join("Plugins").exists());

        let ini = find_primary_ini_in_dir(&tmp).expect("must find Clock.ini");
        let parsed = parse_skin_file("safe-clock", &tmp, &ini).expect("must parse Clock.ini");
        assert_eq!(parsed.name, "Safe Clock");
        assert_eq!(parsed.measures.len(), 1);
        assert_eq!(parsed.meters.len(), 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parser_supports_variables_math_shims_and_color_roles() {
        let tmp = std::env::temp_dir().join("autumndeck_test_parse_full");
        let _ = fs::create_dir_all(&tmp);
        let ini_path = tmp.join("skin.ini");
        let ini = r#"
[Rainmeter]
SkinWidth=320
SkinHeight=140

[Metadata]
Name=Orbital Test
Author=AutumnDeck

[Variables]
TextColor=245,247,250
AccentColor=82,230,255
Pad=16

[MeasureCPU]
Measure=CPU

[MeasureTitle]
Measure=Plugin
Plugin=NowPlaying
PlayerType=Title

[MeasureBand0]
Measure=Plugin
Plugin=AudioLevel
BandIdx=0

[MeasureHalf]
Measure=Calc
Formula=([MeasureCPU] + 10) / 2

[MeterBg]
Meter=Shape
X=0
Y=0
Shape=Rectangle 0,0,320,140,14 | Fill Color 16,20,28,200 | StrokeWidth 1.2 | Stroke Color #AccentColor#,140

[MeterRing]
Meter=Roundline
MeasureName=MeasureCPU
X=#Pad#
Y=#Pad#
W=80
H=80
LineColor=#AccentColor#
SolidColor=255,255,255,30

[MeterTitle]
Meter=String
MeasureName=MeasureTitle
X=112
Y=24
W=190
H=28
FontSize=18
FontColor=#TextColor#
LeftMouseUpAction=[!CommandMeasure MeasureTitle "PlayPause"]

[MeterBar]
Meter=Bar
MeasureName=MeasureBand0
X=112
Y=64
W=180
H=10
BarColor=#AccentColor#
"#;
        fs::write(&ini_path, ini).unwrap();
        let parsed = parse_skin_file("orbital-test", &tmp, &ini_path).unwrap();
        assert_eq!(parsed.width, 320.0);
        assert_eq!(parsed.height, 140.0);
        assert!(parsed.uses_audio);
        assert!(parsed.uses_media);
        assert!(parsed.uses_telemetry);
        assert_eq!(parsed.measures.len(), 4);
        assert_eq!(parsed.meters.len(), 4);
        assert_eq!(hit_declarative_skin_action(&parsed, 150.0, 35.0), Some(MediaAction::PlayPause));

        let mut media = crate::system_media::MediaSnapshot::default();
        media.title = "Starlight".to_string();
        let bands = [0.75; 12];
        let live = RainmeterLiveData {
            use_24h: true,
            media: &media,
            bands: &bands,
            cover_bmp: None,
            cpu_pct: 40.0,
            ram_pct: 55.0,
            bat_pct: 88.0,
            weather_city: "Tokyo",
            weather_temp_c: 19.0,
            weather_cond: "Clear",
            anim_phase: 0.5,
            hover_btn: None,
            is_hovered: false,
            is_preview: false,
        };
        let vals = evaluate_measures(&parsed, &live);
        assert_eq!(vals.get("measuretitle").unwrap().text, "Starlight");
        assert!((vals.get("measurehalf").unwrap().num - 25.0).abs() < 0.01);
        assert!((vals.get("measureband0").unwrap().pct - 0.75).abs() < 0.01);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bake_catalog_skin_previews_if_requested() {
        let Ok(root_str) = std::env::var("AUTUMN_BAKE_CATALOG_DIR") else {
            return;
        };
        let skins_root = PathBuf::from(root_str).join("skins");
        if !skins_root.is_dir() {
            return;
        }
        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
            ID2D1Factory,
        };
        use windows::Win32::Graphics::Direct2D::Common::{
            D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let app_fonts = crate::desktop_widgets::build_custom_font_collection(&dw);

            let w = 696i32;
            let h = 246i32;
            let hdc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(hdc, hbmp.into());

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d.CreateDCRenderTarget(&props).unwrap();
            let bind_rc = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            rt.BindDC(hdc, &bind_rc).unwrap();
            let rt_base: &ID2D1RenderTarget = &rt;

            let mut media = crate::system_media::MediaSnapshot::default();
            media.title = "Midnight Reverie".to_string();
            media.artist = "Autumn Sessions".to_string();
            media.is_playing = true;
            let bands = [0.42, 0.68, 0.86, 0.72, 0.94, 0.64, 0.80, 0.58, 0.74, 0.50, 0.36, 0.24];
            let live = RainmeterLiveData {
                use_24h: true,
                media: &media,
                bands: &bands,
                cover_bmp: None,
                cpu_pct: 34.0,
                ram_pct: 62.0,
                bat_pct: 88.0,
                weather_city: "Kyoto",
                weather_temp_c: 21.0,
                weather_cond: "Clear Mist",
                anim_phase: 1.8,
                hover_btn: None,
                is_hovered: true,
                is_preview: true,
            };

            let mut dirs: Vec<PathBuf> = fs::read_dir(&skins_root)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();

            for (idx, sdir) in dirs.iter().enumerate() {
                let id = sdir.file_name().unwrap().to_str().unwrap();
                let ini_path = sdir.join("skin.ini");
                if !ini_path.is_file() {
                    continue;
                }
                let parsed = parse_skin_file(id, sdir, &ini_path).expect("catalog skin must parse");
                let uc = UserSkinConfig::default_for(id, &parsed.name);

                rt.BeginDraw();
                rt.Clear(Some(&rgba_u8(12, 16, 24, 1.0)));
                crate::rainmeter_skins::draw_scenic_preview_backdrop(
                    rt_base,
                    0.0,
                    0.0,
                    w as f32,
                    h as f32,
                    0.0,
                    idx + 1,
                );
                let fit = (((w as f32 - 44.0) / parsed.width.max(40.0))
                    .min((h as f32 - 32.0) / parsed.height.max(30.0)))
                .clamp(0.20, 1.9);
                let sx = (w as f32 - parsed.width * fit) * 0.5;
                let sy = (h as f32 - parsed.height * fit) * 0.50;
                draw_declarative_skin(
                    rt_base,
                    &dw,
                    app_fonts.as_ref(),
                    &parsed,
                    &uc,
                    sx,
                    sy,
                    fit,
                    &live,
                );
                rt.EndDraw(None, None).unwrap();

                // Write uncompressed 24-bit/32-bit BMP for PowerShell JPEG conversion
                let pixel_bytes = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let row_bytes = (w * 4) as usize;
                let img_sz = (w * h * 4) as u32;
                let file_sz = 54 + img_sz;
                let mut bmp = Vec::with_capacity(file_sz as usize);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&file_sz.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&w.to_le_bytes());
                bmp.extend_from_slice(&(-h).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&32u16.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&img_sz.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                for row in 0..(h as usize) {
                    bmp.extend_from_slice(&pixel_bytes[row * row_bytes..(row + 1) * row_bytes]);
                }
                fs::write(sdir.join("preview.bmp"), &bmp).unwrap();
            }

            evict_user_skin_rt(rt_base);
            drop(rt);
            drop(app_fonts);
            drop(dw);
            drop(d2d);
            SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            CoUninitialize();
        }
    }

    #[test]
    fn rainmeter_hardening_meterstyle_utf16_ternary_container_and_roundline() {
        // 1. Ternary + comparison operators in eval_math_expr
        let v1 = eval_math_expr("(5 < 10 ? (2 + 3) : 99)", &|_| 0.0);
        assert!((v1 - 5.0).abs() < 1e-4);
        let v2 = eval_math_expr("([mWidth] <= 100 ? 0 : ([mWidth] + 12))", &|k| {
            if k == "mwidth" { 140.0 } else { 0.0 }
        });
        assert!((v2 - 152.0).abs() < 1e-4);
        let v3 = eval_math_expr("(1 = 1 && 2 <> 3 ? 42 : 0)", &|_| 0.0);
        assert!((v3 - 42.0).abs() < 1e-4);

        // 2. UTF-16LE BOM .ini + MeterStyle pipe inheritance + Container mask + Roundline ValueRemainder + DynamicRect
        let tmp = std::env::temp_dir().join("autumn_decl_hardening_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("@Resources")).unwrap();
        fs::write(
            tmp.join("@Resources\\shared.inc"),
            "[Variables]\ncolor=250,240,230,200\nhighlight=255,140,80\n\n[styleBase]\nFontFace=Segoe UI\nFontColor=#color#\n\n[styleSub]\nFontSize=22\nStringCase=UPPER\n",
        )
        .unwrap();

        let ini_text = concat!(
            "[Rainmeter]\n",
            "MouseOverAction=[!ShowMeterGroup Hover]\n",
            "@Include=\"#@#shared.inc\"\n",
            "[Metadata]\nName=Hardening Check\n",
            "[msrTime]\nMeasure=Time\n",
            "[msrBand]\nMeasure=Plugin\nPlugin=AudioLevelBeta\nType=Band\nBandIdx=0\n",
            "[msrTitle]\nMeasure=NowPlaying\nPlayerType=Title\n",
            "[MaskBox]\nMeter=Shape\nX=10\nY=10\nShape=Rectangle 0,0,220,36 | Fill Color 128,128,128,255\n",
            "[TitleLabel]\nMeter=String\nMeterStyle=styleBase | styleSub\nContainer=MaskBox\nX=0\nY=0\nText=\"[msrTitle]\"\n",
            "[HandSec]\nMeter=Roundline\nMeasureName=msrTime\nX=120\nY=120\nLineLength=48\nLineStart=0\nLineWidth=2\nSolid=0\nValueRemainder=60\nLineColor=#highlight#\n",
            "[BarDyn]\nMeter=Shape\nX=10\nY=200\nShape=Rectangle 0,0,12,(-120*[msrBand]-12),6 | Fill Color #highlight# | StrokeWidth 0\n",
            "[HoverBtn]\nMeter=String\nX=10\nY=210\nText=\"play\"\nHidden=1\nGroup=Hover\nLeftMouseUpAction=!CommandMeasure msrTitle \"PlayPause\"\n",
        );
        // Write as UTF-16LE with BOM
        let mut utf16_bytes = vec![0xFFu8, 0xFEu8];
        for cu in ini_text.encode_utf16() {
            utf16_bytes.extend_from_slice(&cu.to_le_bytes());
        }
        let ini_path = tmp.join("skin.ini");
        fs::write(&ini_path, &utf16_bytes).unwrap();

        let parsed = parse_skin_file("hardening-check", &tmp, &ini_path).expect("UTF-16LE skin must parse");
        assert_eq!(parsed.name, "Hardening Check");
        assert!(parsed.hover_groups.contains(&"hover".to_string()));
        assert!(parsed.meters.iter().any(|m| m.name == "MaskBox" && m.is_container_mask));

        let title_m = parsed.meters.iter().find(|m| m.name == "TitleLabel").unwrap();
        assert_eq!(title_m.container.as_deref(), Some("MaskBox"));
        if let MeterKind::String { font_size, case_mode, text, color, .. } = &title_m.kind {
            assert!(
                (font_size - 22.0 * (4.0 / 3.0)).abs() < 0.05,
                "MeterStyle pipe inheritance + Rainmeter pt->DIP conversion failed: got {}",
                font_size
            );
            assert_eq!(*case_mode, StringCase::Upper);
            assert_eq!(text, "[msrTitle]");
            assert_eq!(*color, SkinColorRole::TextInk(200));
        } else {
            panic!("Expected String meter");
        }

        let hand_m = parsed.meters.iter().find(|m| m.name == "HandSec").unwrap();
        if let MeterKind::Roundline { solid, value_remainder, center_anchored, .. } = &hand_m.kind {
            assert!(!solid);
            assert!((value_remainder - 60.0).abs() < 0.01);
            assert!(*center_anchored);
        } else {
            panic!("Expected Roundline meter");
        }

        let bar_m = parsed.meters.iter().find(|m| m.name == "BarDyn").unwrap();
        if let MeterKind::Shape { shapes, .. } = &bar_m.kind {
            assert!(matches!(shapes.first(), Some(ShapePrimitive::DynamicRect { .. })));
        } else {
            panic!("Expected Shape meter with DynamicRect");
        }

        // Verify AudioLevel numeric range is 0..=1 (Rainmeter spec)
        let mut media = crate::system_media::MediaSnapshot::default();
        media.title = "Starlight".to_string();
        let bands = [0.75; 12];
        let live = RainmeterLiveData {
            use_24h: true,
            media: &media,
            bands: &bands,
            cover_bmp: None,
            cpu_pct: 25.0,
            ram_pct: 50.0,
            bat_pct: 80.0,
            weather_city: "Tokyo",
            weather_temp_c: 20.0,
            weather_cond: "Clear",
            anim_phase: 0.0,
            hover_btn: None,
            is_hovered: true,
            is_preview: false,
        };
        let vals = evaluate_measures(&parsed, &live);
        assert!((vals.get("msrband").unwrap().num - 0.75).abs() < 0.01);

        // Verify hover-group clickable button hit-testing
        assert_eq!(hit_declarative_skin_action(&parsed, 18.0, 218.0), Some(MediaAction::PlayPause));

        // Verify discover_skin_inis_in_dir skips RMSKIN.ini, @Resources, and Settings
        fs::write(tmp.join("RMSKIN.ini"), "[rmskin]\nName=Test\n").unwrap();
        fs::create_dir_all(tmp.join("Settings")).unwrap();
        fs::write(tmp.join("Settings\\general.ini"), "[M]\nMeter=String\nText=Settings\n").unwrap();
        let disc = discover_skin_inis_in_dir(&tmp);
        assert_eq!(disc.len(), 1);
        assert_eq!(disc[0].file_name().unwrap().to_str().unwrap(), "skin.ini");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn multi_skin_rmskin_package_discovers_variants_shares_resources_and_blocks_plugins() {
        let shared_inc = b"[Variables]\ncolor=240,248,255\n[sText]\nFontFace=Segoe UI\nFontSize=20\nFontColor=#color#\n";
        let clock_ini = b"[Rainmeter]\n@Include=#@#shared.inc\n[Metadata]\nName=Suite Clock\n[mT]\nMeasure=Time\nFormat=%H:%M\n[MeterT]\nMeter=String\nMeterStyle=sText\nMeasureName=mT\n";
        let cpu_ini = b"[Rainmeter]\n@Include=#@#shared.inc\n[Metadata]\nName=Suite CPU\n[mC]\nMeasure=CPU\n[MeterC]\nMeter=String\nMeterStyle=sText\nMeasureName=mC\nText=\"CPU %1%\"\n";
        let settings_ini = b"[Rainmeter]\n[MeterSet]\nMeter=String\nText=Settings UI\n";
        let rmskin_ini = b"[rmskin]\nName=TestSuite\n";
        let zip = build_minimal_stored_zip(&[
            ("RMSKIN.ini", rmskin_ini),
            ("Skins/TestSuite/@Resources/shared.inc", shared_inc),
            ("Skins/TestSuite/Clock/Clock.ini", clock_ini),
            ("Skins/TestSuite/CPU/CPU.ini", cpu_ini),
            ("Skins/TestSuite/Settings/Settings.ini", settings_ini),
            ("Plugins/64bit/Evil.dll", b"MZ\x90\x00"),
        ]);
        let stage = std::env::temp_dir().join("autumn_decl_multiskin_stage");
        let _ = fs::remove_dir_all(&stage);
        let (extracted, skipped) = extract_rmskin_bytes_safely(&zip, &stage).unwrap();
        assert_eq!(extracted, 5);
        assert!(skipped.iter().any(|s| s.contains("Evil.dll")));

        let discovered = discover_skin_inis_in_dir(&stage);
        assert_eq!(discovered.len(), 2, "Must discover Clock & CPU while excluding RMSKIN.ini & Settings");
        for ini in &discovered {
            let parsed = parse_skin_file("suite-item", &stage, ini).expect("Each subskin must parse with shared @Resources");
            assert_eq!(parsed.compat.meters_loaded, 1);
            assert!(parsed.name.starts_with("Suite "));
        }
        let _ = fs::remove_dir_all(&stage);
    }

    #[test]
    fn benchmark_real_rmskin_repos_if_requested() {
        let Ok(bench_str) = std::env::var("AUTUMN_RMSKIN_BENCH_DIR") else {
            return;
        };
        let bench = PathBuf::from(bench_str);
        if !bench.is_dir() {
            return;
        }
        let out_dir = bench.join("renders");
        let _ = fs::create_dir_all(&out_dir);

        let targets = [
            ("cleartext_regular", "cleartext", "Cleartext.ini", true),
            ("cleartext_pure", "cleartext", "Cleartext Pure.ini", false),
            ("lano_visualizer", "lano", "visualizer.ini", false),
            ("lano_songinfo", "lano", "Song Information\\Left.ini", false),
            ("elementary_analog", "elementary", "Analog\\analog.ini", false),
            ("elementary_date", "elementary", "Date\\date-wdm.ini", false),
            ("elementary_chrono", "elementary", "Chronophage\\chrono.ini", false),
            ("elementary_system", "elementary", "System\\system-h.ini", false),
            ("fountain_colors", "fountain\\Skins\\Fountain of Colors", "Fountain of Colors.ini", false),
        ];

        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
            D2D1_RENDER_TARGET_TYPE_DEFAULT, ID2D1Factory,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let app_fonts = crate::desktop_widgets::build_custom_font_collection(&dw);

            let w = 840i32;
            let h = 380i32;
            let hdc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(hdc, hbmp.into());
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d.CreateDCRenderTarget(&props).unwrap();
            let bind_rc = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            rt.BindDC(hdc, &bind_rc).unwrap();
            let rt_base: &ID2D1RenderTarget = &rt;

            let mut media = crate::system_media::MediaSnapshot::default();
            media.title = "Midnight Reverie".to_string();
            media.artist = "Autumn Sessions".to_string();
            media.is_playing = true;
            let bands = [0.38, 0.64, 0.88, 0.72, 0.96, 0.68, 0.82, 0.60, 0.76, 0.52, 0.34, 0.22];

            for (idx, (tag, root_rel, ini_rel, hovered)) in targets.iter().enumerate() {
                let sroot = bench.join(root_rel);
                let ini_p = sroot.join(ini_rel);
                if !ini_p.is_file() {
                    println!("BENCH SKIP {} (missing {:?})", tag, ini_p);
                    continue;
                }
                match parse_skin_file(tag, &sroot, &ini_p) {
                    Ok(parsed) => {
                        println!(
                            "BENCH OK {}: name={:?} size={:.0}x{:.0} off=({:.0},{:.0}) meters={} measures={} fonts={} skipped={:?}",
                            tag,
                            parsed.name,
                            parsed.width,
                            parsed.height,
                            parsed.origin_offset_x,
                            parsed.origin_offset_y,
                            parsed.compat.meters_loaded,
                            parsed.compat.measures_loaded,
                            parsed.compat.fonts_loaded,
                            parsed.compat.skipped_items
                        );
                        let uc = UserSkinConfig::default_for(tag, &parsed.name);
                        let live = RainmeterLiveData {
                            use_24h: true,
                            media: &media,
                            bands: &bands,
                            cover_bmp: None,
                            cpu_pct: 34.0,
                            ram_pct: 62.0,
                            bat_pct: 88.0,
                            weather_city: "Kyoto",
                            weather_temp_c: 21.0,
                            weather_cond: "Clear Mist",
                            anim_phase: 1.8,
                            hover_btn: None,
                            is_hovered: *hovered,
                            is_preview: true,
                        };
                        rt.BeginDraw();
                        rt.Clear(Some(&rgba_u8(14, 18, 28, 1.0)));
                        crate::rainmeter_skins::draw_scenic_preview_backdrop(
                            rt_base,
                            0.0,
                            0.0,
                            w as f32,
                            h as f32,
                            0.0,
                            idx + 1,
                        );
                        let fit = (((w as f32 - 64.0) / parsed.width.max(40.0))
                            .min((h as f32 - 64.0) / parsed.height.max(30.0)))
                        .clamp(0.35, 1.8);
                        let sx = (w as f32 - parsed.width * fit) * 0.5;
                        let sy = (h as f32 - parsed.height * fit) * 0.5;
                        draw_declarative_skin(rt_base, &dw, app_fonts.as_ref(), &parsed, &uc, sx, sy, fit, &live);
                        rt.EndDraw(None, None).unwrap();

                        let pixel_bytes = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                        let img_sz = (w * h * 4) as u32;
                        let file_sz = 54 + img_sz;
                        let mut bmp = Vec::with_capacity(file_sz as usize);
                        bmp.extend_from_slice(b"BM");
                        bmp.extend_from_slice(&file_sz.to_le_bytes());
                        bmp.extend_from_slice(&0u32.to_le_bytes());
                        bmp.extend_from_slice(&54u32.to_le_bytes());
                        bmp.extend_from_slice(&40u32.to_le_bytes());
                        bmp.extend_from_slice(&w.to_le_bytes());
                        bmp.extend_from_slice(&(-h).to_le_bytes());
                        bmp.extend_from_slice(&1u16.to_le_bytes());
                        bmp.extend_from_slice(&32u16.to_le_bytes());
                        bmp.extend_from_slice(&0u32.to_le_bytes());
                        bmp.extend_from_slice(&img_sz.to_le_bytes());
                        bmp.extend_from_slice(&0i32.to_le_bytes());
                        bmp.extend_from_slice(&0i32.to_le_bytes());
                        bmp.extend_from_slice(&0u32.to_le_bytes());
                        bmp.extend_from_slice(&0u32.to_le_bytes());
                        bmp.extend_from_slice(pixel_bytes);
                        fs::write(out_dir.join(format!("{}.bmp", tag)), &bmp).unwrap();
                    }
                    Err(e) => {
                        println!("BENCH ERR {}: {}", tag, e);
                    }
                }
            }

            evict_user_skin_rt(rt_base);
            drop(rt);
            drop(app_fonts);
            drop(dw);
            drop(d2d);
            SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            CoUninitialize();
        }
    }

    #[test]
    fn pass2_fonts_gradients_rotation_dynamic_image_and_hover_dock_actions() {
        // 1. Font suffix stripping & bundled family matching
        assert_eq!(strip_font_weight_suffix("Montserrat Light"), ("Montserrat", Some(300), false));
        assert_eq!(strip_font_weight_suffix("Metropolis Thin"), ("Metropolis", Some(100), false));
        assert_eq!(strip_font_weight_suffix("avita outline black"), ("avita outline", Some(900), false));
        assert_eq!(strip_font_weight_suffix("Atyan Dsegh "), ("Atyan Dsegh", None, false));
        let fams = vec![
            "Avita".to_string(),
            "Avita Outline Outline".to_string(),
            "Roboto Slab".to_string(),
            "Atyan Dsegh regular".to_string(),
            "Tuesday Night".to_string(),
            "Tall Films".to_string(),
        ];
        assert_eq!(
            match_bundled_font_family(&fams, "avita outline black", "avita outline"),
            Some("Avita Outline Outline")
        );
        assert_eq!(
            match_bundled_font_family(&fams, "avita black", "avita"),
            Some("Avita")
        );
        assert_eq!(
            match_bundled_font_family(&fams, "Tall Films Expanded", "Tall Films Expanded"),
            Some("Tall Films")
        );
        assert_eq!(
            match_bundled_font_family(&fams, "Roboto Slab Light", "Roboto Slab"),
            Some("Roboto Slab")
        );
        assert_eq!(
            match_bundled_font_family(&fams, "Atyan Dsegh", "Atyan Dsegh"),
            Some("Atyan Dsegh regular")
        );
        assert_eq!(
            match_bundled_font_family(&fams, "Tuesday night", "Tuesday night"),
            Some("Tuesday Night")
        );

        // 2. Safe allowlisted dock actions
        assert_eq!(
            parse_media_action("Explorer Shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
            Some(MediaAction::OpenMyComputer)
        );
        assert_eq!(parse_media_action("shell:RecycleBinFolder"), Some(MediaAction::OpenRecycleBin));
        assert_eq!(parse_media_action("ms-settings:"), Some(MediaAction::OpenSettings));
        assert_eq!(parse_media_action("!Execute [chrome.exe]"), Some(MediaAction::OpenBrowserChrome));
        assert_eq!(parse_media_action(r##"["#@#\Application\Google Chrome"]"##), Some(MediaAction::OpenBrowserChrome));
        assert_eq!(parse_media_action(r##"["#@#\Application\YouTube Music"]"##), Some(MediaAction::OpenMusic));
        assert_eq!(parse_media_action(r##"["#@#\Application\WhatsApp"]"##), Some(MediaAction::OpenWhatsApp));
        assert_eq!(parse_media_action("rundll32.exe powrprof.dll,SetSuspendState 0,1,0"), Some(MediaAction::SystemSleep));
        assert_eq!(parse_media_action("shutdown.exe /s /t 0"), Some(MediaAction::SystemShutdown));
        // Arbitrary shell commands MUST remain blocked!
        assert_eq!(parse_media_action("powershell.exe -c whoami"), None);
        assert_eq!(parse_media_action("cmd.exe /c del *"), None);

        // 3. Rotation, Shape LinearGradient, InlineSetting Gradient/Spacing/Color, Dynamic Coord, Hover Swap
        let tmp = std::env::temp_dir().join("autumn_decl_pass2_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("@Resources\\Dates")).unwrap();
        let ini_text = r##"
[Variables]
Scale=2
ThemeColor=B87333
Color1=245,245,235
LocationPath1=ms-settings:

[MeasureDay]
Measure=Time
Format=%A

[MeasureWD]
Measure=Time
Format=%#w

[CalcY]
Measure=Calc
Formula=MeasureWD*20+40

[MeterTri]
Meter=Shape
X=20
Y=10
Shape=Rectangle 0,0,40,40 | Fill LinearGradient MyGrad | StrokeWidth 0
MyGrad=45 | 0,0,0,0 ; 0.5 | #ThemeColor# ; 0.5

[MeterRot]
Meter=String
MeasureName=MeasureDay
StringAlign=Center
FontFace=Atyan Dsegh 
FontSize=(60*#Scale#)
X=180
Y=200
W=30
H=80
Angle=(Rad(90))
Text=%1
InlineSetting=GradientColor | 90 | #ThemeColor# ; 0.95 | 255,255,255,0 ; 0.05
InlineSetting2=CharacterSpacing | (1.5*#Scale#)

[MeterPat]
Meter=String
MeasureName=MeasureDay
X=20
Y=120
Text="Today is %1!"
Inlinepattern="[MeasureDay]"
InlineSetting=Color | #ThemeColor#

[MeterDot]
Meter=Shape
X=210
Y=[CalcY]
Shape=Ellipse 0,0,8,8 | Fill Color 255,255,255,0 | StrokeWidth 1 | Stroke Color 255,255,255

[MeterImg]
Meter=Image
MeasureName=MeasureWD
Path=#@#Dates
X=20
Y=20
W=40

[MeterIcon1]
Meter=Image
X=20
Y=300
W=32
H=32
MouseOverAction=[!ShowMeter MeterIcon1Hover][!ShowMeter MeterText1][!HideMeter MeterIcon1]

[MeterIcon1Hover]
Meter=Image
X=18
Y=298
W=36
H=36
LeftMouseUpAction="#LocationPath1#"
Hidden=1

[MeterText1]
Meter=String
X=10
Y=306
Text="Settings"
Hidden=1
"##;
        let ini_path = tmp.join("skin.ini");
        fs::write(&ini_path, ini_text).unwrap();
        let parsed = parse_skin_file("pass2-test", &tmp, &ini_path).expect("pass2 skin must parse");
        assert_eq!(parsed.default_accent_rgb, 0xB87333);

        let tri = parsed.meters.iter().find(|m| m.name == "MeterTri").unwrap();
        if let MeterKind::Shape { shapes, .. } = &tri.kind {
            if let ShapePrimitive::Rectangle { fill_grad, .. } = &shapes[0] {
                let g = fill_grad.as_ref().expect("Shape Fill LinearGradient must parse");
                assert!((g.angle_deg - 45.0).abs() < 0.01);
                assert_eq!(g.stops.len(), 2);
            } else {
                panic!("Expected Rectangle shape");
            }
        }
        let rot = parsed.meters.iter().find(|m| m.name == "MeterRot").unwrap();
        if let MeterKind::String { font_face, font_size, angle_rad, char_spacing, inline_grad, .. } = &rot.kind {
            assert_eq!(font_face, "Atyan Dsegh");
            assert!((font_size - 120.0 * (4.0 / 3.0)).abs() < 0.05);
            assert!((angle_rad - FRAC_PI_2).abs() < 0.01);
            assert!((char_spacing - 3.0).abs() < 0.01);
            assert!(inline_grad.is_some());
        }
        let pat = parsed.meters.iter().find(|m| m.name == "MeterPat").unwrap();
        if let MeterKind::String { inline_color_pats, .. } = &pat.kind {
            assert_eq!(inline_color_pats.len(), 1);
            assert_eq!(inline_color_pats[0].0, "[MeasureDay]");
        }
        let dot = parsed.meters.iter().find(|m| m.name == "MeterDot").unwrap();
        assert_eq!(dot.y_expr.as_deref(), Some("[CalcY]"));

        let img = parsed.meters.iter().find(|m| m.name == "MeterImg").unwrap();
        if let MeterKind::Image { image_dir, .. } = &img.kind {
            assert!(image_dir.is_some());
        }

        let icon1_idx = parsed.meters.iter().position(|m| m.name == "MeterIcon1").unwrap();
        assert_eq!(parsed.meters[icon1_idx].action, Some(MediaAction::OpenSettings));
        let hit = hit_declarative_skin_interactive(
            &parsed,
            20.0 + parsed.origin_offset_x + 12.0,
            300.0 + parsed.origin_offset_y + 12.0,
        );
        assert_eq!(hit, Some((icon1_idx as u8, MediaAction::OpenSettings)));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn render_user_skins_visual_qa_if_requested() {
        let Ok(out_str) = std::env::var("AUTUMN_USERSKINS_QA_OUT") else {
            return;
        };
        let out_dir = PathBuf::from(out_str);
        let _ = fs::create_dir_all(&out_dir);
        let root = user_skins_root_dir();

        let jobs: &[(&str, &str, Option<u8>, i32, i32)] = &[
            ("quiet_shore_clock", "quiet-shore-by-aohiocawhda-clock", None, 480, 680),
            ("blackout_clock", "blackout-by-aohiocawhda-clock", None, 560, 520),
            ("blackout_dock_idle", "blackout-by-aohiocawhda-dock", None, 320, 560),
            ("blackout_dock_hover0", "blackout-by-aohiocawhda-dock", Some(0), 320, 560),
            ("blackout_music_idle", "blackout-by-aohiocawhda-music", None, 420, 220),
            ("blackout_music_hover0", "blackout-by-aohiocawhda-music", Some(0), 420, 220),
            ("blackout_battery", "blackout-by-aohiocawhda-battery", None, 320, 120),
        ];

        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
            D2D1_RENDER_TARGET_TYPE_DEFAULT, ID2D1Factory,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let app_fonts = crate::desktop_widgets::build_custom_font_collection(&dw);

            let mut media = crate::system_media::MediaSnapshot::default();
            media.title = "Midnight Reverie".to_string();
            media.artist = "Autumn Sessions".to_string();
            media.is_playing = true;
            let bands = [0.42, 0.68, 0.86, 0.72, 0.94, 0.64, 0.80, 0.58, 0.74, 0.50, 0.36, 0.24];

            for (idx, (tag, sid, hover_btn, w, h)) in jobs.iter().enumerate() {
                let sdir = root.join(sid);
                let Some(ini_p) = find_primary_ini_in_dir(&sdir) else {
                    println!("QA SKIP {} (missing {:?})", tag, sdir);
                    continue;
                };
                let parsed = parse_skin_file(sid, &sdir, &ini_p).expect("user skin must parse");
                let fams = get_skin_font_collection(&dw, &parsed)
                    .map(|(_, f)| f)
                    .unwrap_or_default();
                println!(
                    "QA OK {}: size={:.0}x{:.0} off=({:.0},{:.0}) meters={} fonts={:?} hover_btn={:?}",
                    tag,
                    parsed.width,
                    parsed.height,
                    parsed.origin_offset_x,
                    parsed.origin_offset_y,
                    parsed.meters.len(),
                    fams,
                    hover_btn
                );
                let w = *w;
                let h = *h;
                let hdc = CreateCompatibleDC(None);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(hdc, hbmp.into());
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let rt = d2d.CreateDCRenderTarget(&props).unwrap();
                let bind_rc = windows::Win32::Foundation::RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                rt.BindDC(hdc, &bind_rc).unwrap();
                let rt_base: &ID2D1RenderTarget = &rt;
                let uc = UserSkinConfig::default_for(sid, &parsed.name);
                let live = RainmeterLiveData {
                    use_24h: false,
                    media: &media,
                    bands: &bands,
                    cover_bmp: None,
                    cpu_pct: 34.0,
                    ram_pct: 62.0,
                    bat_pct: 88.0,
                    weather_city: "Kyoto",
                    weather_temp_c: 21.0,
                    weather_cond: "Clear Mist",
                    anim_phase: 1.2,
                    hover_btn: *hover_btn,
                    is_hovered: hover_btn.is_some(),
                    is_preview: false,
                };
                rt.BeginDraw();
                rt.Clear(Some(&rgba_u8(14, 24, 26, 1.0)));
                crate::rainmeter_skins::draw_scenic_preview_backdrop(
                    rt_base,
                    0.0,
                    0.0,
                    w as f32,
                    h as f32,
                    0.0,
                    idx + 1,
                );
                let fit = (((w as f32 - 36.0) / parsed.width.max(40.0))
                    .min((h as f32 - 36.0) / parsed.height.max(30.0)))
                .clamp(0.35, 1.4);
                let sx = (w as f32 - parsed.width * fit) * 0.5;
                let sy = (h as f32 - parsed.height * fit) * 0.5;
                draw_declarative_skin(rt_base, &dw, app_fonts.as_ref(), &parsed, &uc, sx, sy, fit, &live);
                rt.EndDraw(None, None).unwrap();

                let pixel_bytes = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let img_sz = (w * h * 4) as u32;
                let file_sz = 54 + img_sz;
                let mut bmp = Vec::with_capacity(file_sz as usize);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&file_sz.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&w.to_le_bytes());
                bmp.extend_from_slice(&(-h).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&32u16.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&img_sz.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(pixel_bytes);
                fs::write(out_dir.join(format!("{}.bmp", tag)), &bmp).unwrap();

                evict_user_skin_rt(rt_base);
                SelectObject(hdc, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
            }
            CoUninitialize();
        }
    }

    #[test]
    fn pass3_line_histogram_shape_arc_path_transform_dynamic_imagename_and_compat_tier() {
        let tmp = std::env::temp_dir().join("autumn_decl_pass3_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("@Resources\\Icons")).unwrap();
        let ini_text = r##"
[Metadata]
Name=Universal Spec Test
Author=AutumnDeck Studio

[Variables]
TextColor=240,245,250
AccentColor=82,230,255

[mCpu]
Measure=CPU

[mRam]
Measure=PhysicalMemory

[mSky]
Measure=Weather
WeatherType=Condition

[mLua]
Measure=Script
ScriptFile=missing.lua

[MeterGraph]
Meter=Line
MeasureName=mCpu
MeasureName2=mRam
X=10
Y=10
W=200
H=60
LineColor=#AccentColor#
LineColor2=#TextColor#,180
LineWidth=2

[MeterHist]
Meter=Histogram
MeasureName=mCpu
MeasureName2=mRam
X=10
Y=80
W=200
H=48
PrimaryColor=#AccentColor#
SecondaryColor=#TextColor#,140

[MeterVec]
Meter=Shape
X=220
Y=10
Shape=Arc 10,50,90,50,40,40,0,0,0 | StrokeWidth 3 | Stroke Color #AccentColor#
Shape2=Path Hex | Extend StyleHex | Rotate 15,50,50
Hex=50,10 | LineTo 85,30 | LineTo 85,70 | LineTo 50,90 | LineTo 15,70 | LineTo 15,30 | ClosePath 1
StyleHex=Fill Color #AccentColor#,80 | StrokeWidth 1.5 | Stroke Color #TextColor#

[MeterDynIcon]
Meter=Image
ImageName=#@#Icons\[mSky].png
X=220
Y=120
W=32
H=32
"##;
        let ini_path = tmp.join("skin.ini");
        fs::write(&ini_path, ini_text).unwrap();
        let parsed = parse_skin_file("pass3-spec", &tmp, &ini_path).expect("pass3 skin must parse");
        assert!(parsed.uses_telemetry);
        assert_eq!(parsed.compat.tier(), SkinCompatTier::Partial);
        assert_eq!(parsed.compat.badge_label(), "Partial");
        assert!(parsed.compat.detail_note().unwrap().contains("Lua:mLua"));

        let g = parsed.meters.iter().find(|m| m.name == "MeterGraph").unwrap();
        assert!(matches!(g.kind, MeterKind::LineGraph { ref measure_names, .. } if measure_names.len() == 2));

        let h = parsed.meters.iter().find(|m| m.name == "MeterHist").unwrap();
        assert!(matches!(h.kind, MeterKind::Histogram { ref secondary_measure, .. } if secondary_measure.is_some()));

        let v = parsed.meters.iter().find(|m| m.name == "MeterVec").unwrap();
        if let MeterKind::Shape { shapes, .. } = &v.kind {
            assert_eq!(shapes.len(), 2);
            assert!(matches!(shapes[0], ShapePrimitive::Arc { .. }));
            assert!(matches!(shapes[1], ShapePrimitive::Path { closed: true, transform: Some(_), .. }));
        } else {
            panic!("Expected Shape meter");
        }

        let di = parsed.meters.iter().find(|m| m.name == "MeterDynIcon").unwrap();
        assert!(matches!(di.kind, MeterKind::Image { image_template: Some(_), .. }));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn pass4_ifcondition_safe_bangs_combine_radial_dashes_bitmap_and_button() {
        use windows::Win32::Graphics::Direct2D::Common::{
            D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
        };
        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        fn write_bgra_bmp(path: &Path, w: i32, h: i32, px: &[u8]) {
            let img_sz = (w * h * 4) as u32;
            let file_sz = 54 + img_sz;
            let mut bmp = Vec::with_capacity(file_sz as usize);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&file_sz.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&w.to_le_bytes());
            bmp.extend_from_slice(&(-h).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&img_sz.to_le_bytes());
            bmp.extend_from_slice(&0i32.to_le_bytes());
            bmp.extend_from_slice(&0i32.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(px);
            fs::write(path, &bmp).unwrap();
        }

        let tmp = std::env::temp_dir().join("autumn_decl_pass4_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1) 4-quadrant 64x64 sprite for ImageCrop / PreserveAspectRatio / Tile / ImageRotate
        let mut quad = vec![0u8; (64 * 64 * 4) as usize];
        for y in 0..64i32 {
            for x in 0..64i32 {
                let (r, g, b) = match (x >= 32, y >= 32) {
                    (false, false) => (240u8, 175u8, 70u8), // TL gold
                    (true, false) => (80u8, 210u8, 255u8),  // TR cyan
                    (false, true) => (255u8, 96u8, 120u8),  // BL coral
                    (true, true) => (110u8, 230u8, 150u8),  // BR mint
                };
                let edge = x == 0 || y == 0 || x == 31 || y == 31 || x == 32 || y == 32 || x == 63 || y == 63;
                let off = ((y * 64 + x) * 4) as usize;
                quad[off] = if edge { 20 } else { b };
                quad[off + 1] = if edge { 20 } else { g };
                quad[off + 2] = if edge { 20 } else { r };
                quad[off + 3] = 255;
            }
        }
        write_bgra_bmp(&tmp.join("quad.bmp"), 64, 64, &quad);

        // 2) 10-frame horizontal sprite strip (200x28 -> 20x28 per frame) for Meter=Bitmap
        let mut strip = vec![0u8; (200 * 28 * 4) as usize];
        for fi in 0..10i32 {
            for y in 0..28i32 {
                for x in 0..20i32 {
                    let gx = fi * 20 + x;
                    let off = ((y * 200 + gx) * 4) as usize;
                    let fill_h = 4 + fi * 2;
                    let border = x <= 1 || x >= 18 || y <= 1 || y >= 26;
                    let inside_bar = x >= 4 && x <= 15 && y >= (25 - fill_h) && y <= 24;
                    let (r, g, b, a) = if border {
                        (55, 65, 80, 255)
                    } else if inside_bar {
                        (
                            (80 + fi * 18).min(255) as u8,
                            (220 - fi * 12).max(60) as u8,
                            245,
                            255,
                        )
                    } else {
                        (20, 24, 32, 230)
                    };
                    strip[off] = b;
                    strip[off + 1] = g;
                    strip[off + 2] = r;
                    strip[off + 3] = a;
                }
            }
        }
        write_bgra_bmp(&tmp.join("digits10.bmp"), 200, 28, &strip);

        // 3) 3-frame horizontal Button sprite (270x34 -> 90x34 Normal / Pressed / Hover)
        let mut btn = vec![0u8; (270 * 34 * 4) as usize];
        for fi in 0..3i32 {
            let (r, g, b) = match fi {
                0 => (42u8, 48u8, 62u8),    // Normal slate
                1 => (220u8, 120u8, 50u8),  // Pressed amber
                _ => (246u8, 190u8, 86u8),  // Hover gold
            };
            for y in 0..34i32 {
                for x in 0..90i32 {
                    let gx = fi * 90 + x;
                    let off = ((y * 270 + gx) * 4) as usize;
                    let rim = x <= 1 || x >= 88 || y <= 1 || y >= 32;
                    let dot = (x - 45).pow(2) + (y - 17).pow(2) <= 36;
                    let (cr, cg, cb) = if rim {
                        (255, 255, 255)
                    } else if dot {
                        if fi == 2 { (22, 24, 30) } else { (246, 190, 86) }
                    } else {
                        (r, g, b)
                    };
                    btn[off] = cb;
                    btn[off + 1] = cg;
                    btn[off + 2] = cr;
                    btn[off + 3] = 255;
                }
            }
        }
        write_bgra_bmp(&tmp.join("btn3.bmp"), 270, 34, &btn);

        let ini_text = r##"
[Metadata]
Name=Pass 4 Universal Engine Showcase
Author=AutumnDeck Studio

[Variables]
PanelLabel=IDLE

[mCpu]
Measure=CPU
IfAboveValue=75
IfAboveAction=[!SetOption MeterStatus Text "HIGH CPU"][!SetOption MeterStatus FontColor "255,96,96,255"][!SetOption MeterCpuBar BarColor "255,96,96,255"]
IfBelowValue=76
IfBelowAction=[!SetOption MeterStatus Text "NORMAL CPU"][!SetOption MeterStatus FontColor "110,235,160,255"]

[mCond]
Measure=Weather
WeatherType=Condition
IfMatch=Clear|Sunny
IfMatchAction=[!ShowMeter MeterSunBadge]
IfNotMatchAction=[!HideMeter MeterSunBadge]

[mBat]
Measure=Battery
IfCondition=(mBat >= 80)
IfTrueAction=[!SetOption MeterBatNote Text "CHARGED"]
IfFalseAction=[!SetOption MeterBatNote Text "ON BATTERY"]

[MeterCard]
Meter=Shape
X=0
Y=0
Shape=Rectangle 0,0,500,240,18 | Fill RadialGradient CardGlow | StrokeWidth 2 | Stroke Color 246,190,86,180 | StrokeDashes 8,4
CardGlow=250,120,0,0,260,160 | 32,40,56,235 ; 0.0 | 14,18,26,245 ; 1.0

[MeterDonut]
Meter=Shape
X=20
Y=24
Shape=Ellipse 52,52,46,46 | Fill RadialGradient OrbGrad | StrokeWidth 2 | Stroke Color 255,255,255,190
Shape2=Ellipse 52,52,22,22
Shape3=Rectangle 44,2,16,32,4 | Rotate 30,52,52
Shape4=Combine Shape | Exclude Shape2 | Union Shape3 | StrokeWidth 2 | Stroke Color 246,190,86,230 | StrokeDashes 5,3
OrbGrad=52,52,-14,-14,48,48 | 110,235,255,255 ; 0.0 | 48,100,230,255 ; 1.0

[MeterStatus]
Meter=String
X=140
Y=24
W=180
H=26
FontFace=Segoe UI
FontSize=15
FontWeight=700
FontColor=240,245,250
Text=WAITING

[MeterBatNote]
Meter=String
X=140
Y=52
W=140
H=20
FontFace=Segoe UI
FontSize=11
FontColor=200,210,225
Text=INIT

[MeterSunBadge]
Meter=String
X=290
Y=52
W=90
H=20
Hidden=1
FontFace=Segoe UI
FontSize=11
FontWeight=700
FontColor=246,190,86
Text=CLEAR SKY

[MeterCpuBar]
Meter=Bar
MeasureName=mCpu
X=140
Y=80
W=190
H=10
BarColor=82,230,255
SolidColor=255,255,255,35

[MeterTogglePanel]
Meter=String
Group=ExtraGroup
X=140
Y=102
W=200
H=22
Hidden=1
FontFace=Segoe UI
FontSize=12
FontWeight=700
FontColor=246,190,86
Text=MODE: #PanelLabel#

[MeterActionBtn]
Meter=Button
ButtonImage=btn3.bmp
X=388
Y=24
ButtonCommand=[!ToggleMeterGroup ExtraGroup][!SetVariable PanelLabel "ACTIVE"]

[MeterCropImg]
Meter=Image
ImageName=quad.bmp
ImageCrop=32,0,32,32
PreserveAspectRatio=1
X=20
Y=148
W=56
H=44

[MeterRotImg]
Meter=Image
ImageName=quad.bmp
ImageRotate=22
PreserveAspectRatio=2
X=92
Y=148
W=48
H=48

[MeterTileImg]
Meter=Image
ImageName=quad.bmp
Tile=1
X=156
Y=148
W=112
H=48

[MeterBmpGauge]
Meter=Bitmap
MeasureName=mCpu
BitmapImage=digits10.bmp
BitmapFrames=10
X=288
Y=156
W=32
H=38

[MeterBmpDigits]
Meter=Bitmap
MeasureName=mBat
BitmapImage=digits10.bmp
BitmapFrames=10
BitmapExtend=1
BitmapDigits=3
BitmapSeparation=3
X=336
Y=158
"##;
        let ini_path = tmp.join("pass4.ini");
        fs::write(&ini_path, ini_text).unwrap();
        let parsed = parse_skin_file("pass4-showcase", &tmp, &ini_path).expect("pass4 skin must parse");
        assert_eq!(parsed.compat.tier(), SkinCompatTier::Full, "skipped={:?}", parsed.compat.skipped_items);

        // Verify Combine + RadialGradient + StrokeDashes parsed cleanly
        let donut = parsed.meters.iter().find(|m| m.name == "MeterDonut").unwrap();
        if let MeterKind::Shape { shapes, consumed_by_combine } = &donut.kind {
            assert_eq!(shapes.len(), 4);
            assert!(consumed_by_combine.contains(&0));
            assert!(consumed_by_combine.contains(&1));
            assert!(consumed_by_combine.contains(&2));
            assert!(matches!(
                &shapes[3],
                ShapePrimitive::Combine { base_idx: 0, ops, stroke_dashes, .. }
                    if ops.len() == 2 && stroke_dashes.len() == 2
            ));
        } else {
            panic!("Expected MeterDonut Shape");
        }

        // Verify Button + Bitmap + Image modes parsed cleanly
        let btn_idx = parsed.meters.iter().position(|m| m.name == "MeterActionBtn").unwrap();
        assert_eq!(parsed.meters[btn_idx].action, Some(MediaAction::SkinBangs));
        assert_eq!(parsed.meters[btn_idx].click_bangs.len(), 2);
        assert!(matches!(parsed.meters[btn_idx].kind, MeterKind::Button { image_path: Some(_), .. }));
        assert!((parsed.meters[btn_idx].w - 90.0).abs() < 0.5);

        let bmp_d = parsed.meters.iter().find(|m| m.name == "MeterBmpDigits").unwrap();
        assert!(matches!(bmp_d.kind, MeterKind::Bitmap { frames: 10, extend: true, digits: 3, .. }));

        let toggle_m = parsed.meters.iter().find(|m| m.name == "MeterTogglePanel").unwrap();
        assert!(matches!(
            &toggle_m.kind,
            MeterKind::String { raw_text: Some(rt), .. } if rt.contains("#PanelLabel#")
        ));
        let crop_m = parsed.meters.iter().find(|m| m.name == "MeterCropImg").unwrap();
        assert!(matches!(crop_m.kind, MeterKind::Image { crop: Some(_), preserve_aspect: 1, .. }));

        // Verify Measure conditions evaluate accurately (high CPU vs normal CPU + IfMatch + IfCondition)
        let media = crate::system_media::MediaSnapshot::default();
        let bands = [0.25; 12];
        let live_hi = RainmeterLiveData {
            use_24h: true,
            media: &media,
            bands: &bands,
            cover_bmp: None,
            cpu_pct: 84.0,
            ram_pct: 48.0,
            bat_pct: 92.0,
            weather_city: "Bengaluru",
            weather_temp_c: 26.0,
            weather_cond: "Mainly Clear",
            anim_phase: 0.5,
            hover_btn: None,
            is_hovered: false,
            is_preview: false,
        };
        let vals_hi = evaluate_measures(&parsed, &live_hi);
        let st_hi = eval_measure_conditions(&parsed, &vals_hi, &SkinInteractiveState::default());
        assert_eq!(st_hi.option_text.get("meterstatus").map(String::as_str), Some("HIGH CPU"));
        assert_eq!(st_hi.option_text.get("meterbatnote").map(String::as_str), Some("CHARGED"));
        assert_eq!(st_hi.meter_vis.get("metersunbadge"), Some(&true));

        let live_lo = RainmeterLiveData {
            cpu_pct: 32.0,
            bat_pct: 45.0,
            weather_cond: "Heavy Rain",
            ..live_hi
        };
        let vals_lo = evaluate_measures(&parsed, &live_lo);
        let st_lo = eval_measure_conditions(&parsed, &vals_lo, &SkinInteractiveState::default());
        assert_eq!(st_lo.option_text.get("meterstatus").map(String::as_str), Some("NORMAL CPU"));
        assert_eq!(st_lo.option_text.get("meterbatnote").map(String::as_str), Some("ON BATTERY"));
        assert_eq!(st_lo.meter_vis.get("metersunbadge"), Some(&false));

        // Verify interactive click bangs toggle ExtraGroup & set #PanelLabel#
        SKIN_INTERACTIVE_STATE.with(|c| c.borrow_mut().remove("pass4-showcase"));
        let hit = hit_declarative_skin_interactive(&parsed, 420.0, 40.0);
        assert_eq!(hit, Some((btn_idx as u8, MediaAction::SkinBangs)));
        assert!(execute_skin_meter_bangs_for_parsed(&parsed, btn_idx as u8));
        let after_click = SKIN_INTERACTIVE_STATE
            .with(|c| c.borrow().get("pass4-showcase").cloned())
            .unwrap();
        assert_eq!(after_click.group_vis.get("extragroup"), Some(&true));
        assert_eq!(after_click.vars.get("panellabel").map(String::as_str), Some("ACTIVE"));

        // Direct2D headless render check (and optional visual QA dump via AUTUMN_PASS4_QA_DIR)
        let qa_dir = std::env::var("AUTUMN_PASS4_QA_DIR").ok().map(PathBuf::from);
        if let Some(ref d) = qa_dir {
            let _ = fs::create_dir_all(d);
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let (w, h) = (540i32, 280i32);
            let hdc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(hdc, hbmp.into());
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d.CreateDCRenderTarget(&props).unwrap();
            let bind_rc = windows::Win32::Foundation::RECT { left: 0, top: 0, right: w, bottom: h };
            rt.BindDC(hdc, &bind_rc).unwrap();
            let rt_base: &ID2D1RenderTarget = &rt;
            let uc = UserSkinConfig::default_for(&parsed.id, &parsed.name);

            let live_hover = RainmeterLiveData {
                hover_btn: Some(btn_idx as u8),
                is_hovered: true,
                ..live_hi
            };
            rt.BeginDraw();
            rt.Clear(Some(&rgba_u8(12, 16, 24, 1.0)));
            draw_declarative_skin(rt_base, &dw, None, &parsed, &uc, 20.0, 20.0, 1.0, &live_hover);
            rt.EndDraw(None, None).unwrap();

            let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let non_bg = px.chunks_exact(4).filter(|p| p[0] > 28 || p[1] > 28 || p[2] > 28).count();
            assert!(non_bg > 15_000, "Pass 4 showcase must paint rich shapes, images, bitmap & button (got {} px)", non_bg);
            if let Some(ref d) = qa_dir {
                write_bgra_bmp(&d.join("pass4_showcase.bmp"), w, h, px);
            }

            evict_user_skin_rt(rt_base);
            drop(rt);
            drop(dw);
            drop(d2d);
            SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            CoUninitialize();
        }
        SKIN_INTERACTIVE_STATE.with(|c| c.borrow_mut().remove("pass4-showcase"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn pass5_sysinfo_weather_webparser_bridge_and_melly_qa() {
        let tmp = std::env::temp_dir().join("autumn_decl_pass5_weather_wp");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("@Resources\\WeatherIcons")).unwrap();

        let ini_text = r##"
[Rainmeter]
Update=1000
Author=Connect-R

[Variables]
Scale=0.25
Location=SPXX0050
Unit=m
Color1=255,255,255
Color2=239,197,58
Today will be=Today will be

[MeasureCheckNetwork]
Measure=Plugin
Plugin=SysInfo
SysInfoType=INTERNET_CONNECTIVITY

[MeasureCurrent]
Measure=Plugin
Plugin=WebParser.dll
Url=http://wxdata.weather.com/wxdata/weather/local/#Location#?cc=*&unit=#Unit#
RegExp="(?siU)<head>.*<ut>(.*)</ut>.*<dnam>(.*),.*</dnam>.*<tmp>(.*)</tmp>.*<t>(.*)</t>.*<icon>(.*)</icon>.*<wind>.*<s>(.*)</s>"

[MeasureTempUnit]
Measure=Plugin
Plugin=WebParser.dll
Url=[MeasureCurrent]
StringIndex=1

[MeasureWeatherTemp]
Measure=Plugin
Plugin=WebParser.dll
Url=[MeasureCurrent]
StringIndex=3

[MeasureWeatherCond]
Measure=Plugin
Plugin=WebParser.dll
Url=[MeasureCurrent]
StringIndex=4

[MeasureWeatherIcons]
Measure=Plugin
Plugin=WebParser.dll
Url=[MeasureCurrent]
StringIndex=5

[MeterCurrentIcon]
Meter=Image
MeasureName=MeasureWeatherIcons
Path=#@#WeatherIcons
X=(0*#Scale#)
Y=(0*#Scale#)
W=(300*#Scale#)
ImageTint=#Color2#

[MeterWeatherInfo]
Meter=String
MeasureName=MeasureWeatherTemp
MeasureName2=MeasureTempUnit
MeasureName3=MeasureWeatherCond
FontColor=#Color1#
FontFace=Segoe UI
FontSize=(38*#Scale#)
X=(0*#Scale#)R
Y=(100*#Scale#)
Text="#Today will be#/#CRLF#%1°%2, %3."
"##;
        let ini_path = tmp.join("skin.ini");
        fs::write(&ini_path, ini_text).unwrap();
        let parsed = parse_skin_file("melly-weather-test", &tmp, &ini_path).expect("weather skin parses");
        assert_eq!(parsed.author, "Connect-R");
        assert_eq!(parsed.default_accent_rgb, 0xEFC53A);
        assert_eq!(parsed.compat.tier(), SkinCompatTier::Full, "skipped={:?}", parsed.compat.skipped_items);

        let media = crate::system_media::MediaSnapshot::default();
        let bands = [0.2; 12];
        let live = RainmeterLiveData {
            use_24h: true,
            media: &media,
            bands: &bands,
            cover_bmp: None,
            cpu_pct: 20.0,
            ram_pct: 50.0,
            bat_pct: 90.0,
            weather_city: "Bengaluru",
            weather_temp_c: 29.0,
            weather_cond: "Mainly Clear",
            anim_phase: 0.0,
            hover_btn: None,
            is_hovered: false,
            is_preview: false,
        };
        let vals = evaluate_measures(&parsed, &live);
        assert_eq!(vals.get("measurechecknetwork").map(|v| v.text.as_str()), Some("1"));
        assert_eq!(vals.get("measuretempunit").map(|v| v.text.as_str()), Some("C"));
        assert_eq!(vals.get("measureweathertemp").map(|v| v.text.as_str()), Some("29"));
        assert_eq!(vals.get("measureweathercond").map(|v| v.text.as_str()), Some("Mainly Clear"));
        let icon_txt = vals.get("measureweathericons").map(|v| v.text.as_str()).unwrap_or("");
        assert!(icon_txt == "32" || icon_txt == "31", "expected 32/31, got {}", icon_txt);

        // Verify non-weather WebParser does NOT falsely trigger "Partial · Lua/DLL"
        let rss_ini = r##"
[MeasureFeed]
Measure=Plugin
Plugin=WebParser
Url=https://news.ycombinator.com/rss
RegExp=(.*)

[MeterTitle]
Meter=String
Text=Feed
"##;
        let rss_path = tmp.join("rss.ini");
        fs::write(&rss_path, rss_ini).unwrap();
        let parsed_rss = parse_skin_file("rss-test", &tmp, &rss_path).expect("rss parses");
        assert_eq!(parsed_rss.compat.tier(), SkinCompatTier::Partial);
        assert_eq!(parsed_rss.compat.badge_label(), "Partial");
        assert!(!parsed_rss.compat.has_unsafe_skip());
        let _ = fs::remove_dir_all(&tmp);

        // Optional visual QA render of real installed Melly skins when AUTUMN_MELLY_QA_DIR is set
        let Ok(out_dir_str) = std::env::var("AUTUMN_MELLY_QA_DIR") else {
            return;
        };
        use windows::Win32::Graphics::Direct2D::Common::{
            D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
        };
        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        let out_dir = PathBuf::from(out_dir_str);
        let _ = fs::create_dir_all(&out_dir);
        let root = user_skins_root_dir();
        let ids = [
            ("melly_time", "melly-by-apexxx-sensei-1-time-and-date", 560i32, 300i32),
            ("melly_music", "melly-by-apexxx-sensei-1-music-info", 460i32, 220i32),
            ("melly_weather", "melly-by-apexxx-sensei-1-weather-info", 440i32, 180i32),
        ];
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let app_fonts = crate::desktop_widgets::build_custom_font_collection(&dw);
            let mut m = crate::system_media::MediaSnapshot::default();
            m.title = "Midnight Reverie".to_string();
            m.artist = "Autumn Sessions".to_string();
            m.is_playing = true;
            let b = [0.35, 0.72, 0.88, 0.64, 0.92, 0.56, 0.78, 0.48, 0.68, 0.42, 0.30, 0.22];
            for (idx, (tag, sid, w, h)) in ids.iter().enumerate() {
                let sdir = root.join(sid);
                let Some(ini_p) = find_primary_ini_in_dir(&sdir) else {
                    continue;
                };
                let p = parse_skin_file(sid, &sdir, &ini_p).expect("melly skin parses");
                println!(
                    "MELLY {}: author={} size={:.0}x{:.0} tier={:?} skipped={:?}",
                    tag, p.author, p.width, p.height, p.compat.tier(), p.compat.skipped_items
                );
                assert_eq!(p.compat.tier(), SkinCompatTier::Full, "Melly {} should be Full!", tag);
                let (w, h) = (*w, *h);
                let hdc = CreateCompatibleDC(None);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(hdc, hbmp.into());
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let rt = d2d.CreateDCRenderTarget(&props).unwrap();
                let bind_rc = windows::Win32::Foundation::RECT { left: 0, top: 0, right: w, bottom: h };
                rt.BindDC(hdc, &bind_rc).unwrap();
                let rt_base: &ID2D1RenderTarget = &rt;
                let uc = UserSkinConfig::default_for(sid, &p.name);
                let live_q = RainmeterLiveData {
                    use_24h: true,
                    media: &m,
                    bands: &b,
                    cover_bmp: None,
                    cpu_pct: 32.0,
                    ram_pct: 58.0,
                    bat_pct: 90.0,
                    weather_city: "Bengaluru",
                    weather_temp_c: 29.0,
                    weather_cond: "Mainly Clear",
                    anim_phase: 0.4,
                    hover_btn: None,
                    is_hovered: false,
                    is_preview: false,
                };
                rt.BeginDraw();
                rt.Clear(Some(&rgba_u8(16, 20, 30, 1.0)));
                crate::rainmeter_skins::draw_scenic_preview_backdrop(rt_base, 0.0, 0.0, w as f32, h as f32, 0.0, idx + 1);
                let fit = (((w as f32 - 28.0) / p.width.max(40.0)).min((h as f32 - 28.0) / p.height.max(30.0))).clamp(0.3, 1.5);
                let sx = (w as f32 - p.width * fit) * 0.5;
                let sy = (h as f32 - p.height * fit) * 0.5;
                draw_declarative_skin(rt_base, &dw, app_fonts.as_ref(), &p, &uc, sx, sy, fit, &live_q);
                rt.EndDraw(None, None).unwrap();

                let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let img_sz = (w * h * 4) as u32;
                let file_sz = 54 + img_sz;
                let mut bmp = Vec::with_capacity(file_sz as usize);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&file_sz.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&w.to_le_bytes());
                bmp.extend_from_slice(&(-h).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&32u16.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&img_sz.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(px);
                fs::write(out_dir.join(format!("{}.bmp", tag)), &bmp).unwrap();

                evict_user_skin_rt(rt_base);
                SelectObject(hdc, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
            }
            CoUninitialize();
        }
    }
}
