//! Pure-Rust Zero-Crate Multi-Format File Converter for AutumnDeck Dynamic Notch.
//!
//! Architecture #1 (100% Built-In Offline, 0 MB bloat):
//! - Images (PNG, JPG, WebP*, BMP, TIFF, GIF, ICO, AVIF/HEIC input) via Windows WIC + PNG-in-ICO writer.
//! - Image -> PDF via pure-Rust PDF 1.4 writer (WIC JPEG stream + exact MediaBox).
//! - PDF -> PNG / JPG pages via built-in Windows 10/11 WinRT `Windows.Data.Pdf.PdfDocument`.
//! - Data & Markup: CSV <-> JSON <-> TSV (pure Rust RFC-4180), Markdown/HTML/TXT -> PDF via headless Edge.
//! - Archives: Compress to ZIP & Extract ZIP/TAR via built-in Windows `tar.exe`.
//!
//! Architecture #2 (Auto-Detected Local Power Engines + 1-Click Installer):
//! - Microsoft Office COM (Word `.docx`/`.doc`/`.rtf` <-> `.pdf`, Excel `.xlsx`/`.xls` -> `.pdf`/`.csv`,
//!   PowerPoint `.pptx`/`.ppt` -> `.pdf`, PDF -> `.docx` via Word COM) — zero UI flash, background thread.
//! - LibreOffice (`soffice.exe --headless --convert-to ...`) automatic fallback when Office is absent.
//! - FFmpeg auto-detect (`PATH`, WinGet, `%APPDATA%\AutumnDeck\tools\ffmpeg\`) for Video/Audio/GIF/WebP
//!   (MP4, Compress MP4, MKV, MOV, WebM, MP3, WAV, M4A, FLAC, OGG, GIF) + 1-click `winget` installer.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatBmp, GUID_ContainerFormatGif,
    GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_ContainerFormatTiff,
    GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, GetHGlobalFromStream, PROPBAG2,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OPENFILENAMEW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Optional external power tool that can be installed in 1 click via `winget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingTool {
    Ffmpeg,
    LibreOffice,
}

impl MissingTool {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Ffmpeg => "FFmpeg",
            Self::LibreOffice => "LibreOffice",
        }
    }

    pub fn winget_id(self) -> &'static str {
        match self {
            Self::Ffmpeg => "Gyan.FFmpeg",
            Self::LibreOffice => "TheDocumentFoundation.LibreOffice",
        }
    }
}

/// Detected local capabilities on this Windows PC (checked in <2ms without launching apps).
#[derive(Clone, Debug, Default)]
pub struct ConverterCaps {
    pub msedge: Option<PathBuf>,
    pub has_tar: bool,
    pub has_word: bool,
    pub has_excel: bool,
    pub has_powerpoint: bool,
    pub libreoffice: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    #[allow(dead_code)]
    pub has_winget: bool,
}

impl ConverterCaps {
    pub fn detect() -> Self {
        Self {
            msedge: find_msedge(),
            has_tar: Path::new(r"C:\Windows\System32\tar.exe").is_file(),
            has_word: reg_hkcr_exists("Word.Application"),
            has_excel: reg_hkcr_exists("Excel.Application"),
            has_powerpoint: reg_hkcr_exists("PowerPoint.Application"),
            libreoffice: find_libreoffice(),
            ffmpeg: find_ffmpeg(),
            has_winget: find_winget().is_some(),
        }
    }

    pub fn summary_badges(&self) -> String {
        let mut parts: Vec<&str> = vec!["WIC"];
        if self.msedge.is_some() {
            parts.push("PDF");
        }
        if self.has_word || self.has_excel || self.has_powerpoint {
            parts.push("Office");
        } else if self.libreoffice.is_some() {
            parts.push("LibreOffice");
        }
        if self.ffmpeg.is_some() {
            parts.push("FFmpeg");
        }
        parts.join(" · ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvertKind {
    // Built-in WIC / pure Rust images
    ImgPng,
    ImgJpg,
    ImgCompressJpg,
    ImgStripExif,
    ImgResize1080,
    ImgResizeHalf,
    ImgSquare512,
    ImgBmp,
    ImgTiff,
    ImgGif,
    ImgIco,
    ImgMultiIco,
    ImgPdf,
    ImgBase64Txt,
    ImgWebp,
    // SVG via headless Edge
    SvgToPng,
    SvgToPdf,
    // PDF -> Pages / OCR / Split / Rotate / Shrink / DOCX
    PdfToPng,
    PdfToJpg,
    PdfToOcrTxt,
    PdfSplitPages,
    PdfRotate90,
    PdfCompress,
    PdfToDocx,
    // Office -> PDF / formats
    OfficeToPdf,
    OfficeToDocx,
    OfficeToTxt,
    OfficeToHtml,
    ExcelToCsv,
    ExcelToXlsx,
    PptToPptx,
    // Data, Dev & Subtitles
    CsvToJson,
    CsvToTsv,
    TsvToCsv,
    TsvToJson,
    JsonToCsv,
    JsonToTsv,
    JsonPrettyTxt,
    JsonMinify,
    JsonToYaml,
    JsonToToml,
    YamlToJson,
    TomlToJson,
    XmlToJson,
    SrtToVtt,
    VttToSrt,
    SubsToTxt,
    MdToHtml,
    MdToPdf,
    HtmlToPdf,
    HtmlToTxt,
    TxtToPdf,
    TxtToHtml,
    DataToPdf,
    // FFmpeg Video / Audio
    VidToMp4,
    VidCompressMp4,
    VidDiscord10Mb,
    VidMuteAudio,
    VidExtractThumb,
    VidRotate90,
    VidToMkv,
    VidToMov,
    VidToWebm,
    VidToGif,
    MediaToMp3,
    MediaToWav,
    MediaToM4a,
    MediaToFlac,
    MediaToOgg,
    AudioNormalize,
    AudioRingtoneM4r,
    // Archives
    ArchiveZip,
    ArchiveExtract,
    // Multi-file Batch Operations
    BatchImagesToPdf,
    BatchMergePdf,
    BatchArchiveZip,
    BatchImgCompressJpg,
    BatchImgStripExif,
}

#[derive(Clone, Debug)]
pub struct ConvertTarget {
    pub kind: ConvertKind,
    pub label: &'static str,
    #[allow(dead_code)]
    pub out_ext: &'static str,
    pub needs_tool: Option<MissingTool>,
}

#[derive(Clone, Debug)]
pub enum ConvertJobState {
    Idle,
    Running { target_label: String },
    Installing {
        #[allow(dead_code)]
        tool: MissingTool,
        detail: String,
    },
    Done { output_path: PathBuf, summary: String },
    Error { message: String },
}

/// Thread-safe handle shared between the Dynamic Notch UI and background conversion threads.
pub struct ConverterRunner {
    pub caps: ConverterCaps,
    pub state: Arc<Mutex<ConvertJobState>>,
    pub picked_files: Arc<Mutex<Option<Vec<PathBuf>>>>,
    pub picker_open: Arc<std::sync::atomic::AtomicBool>,
}

impl ConverterRunner {
    pub fn new() -> Self {
        Self {
            caps: ConverterCaps::detect(),
            state: Arc::new(Mutex::new(ConvertJobState::Idle)),
            picked_files: Arc::new(Mutex::new(None)),
            picker_open: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn refresh_caps(&mut self) {
        self.caps = ConverterCaps::detect();
    }

    pub fn snapshot_state(&self) -> ConvertJobState {
        self.state.lock().map(|g| g.clone()).unwrap_or(ConvertJobState::Idle)
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.snapshot_state(),
            ConvertJobState::Running { .. } | ConvertJobState::Installing { .. }
        )
    }

    pub fn reset_state(&self) {
        if let Ok(mut g) = self.state.lock() {
            *g = ConvertJobState::Idle;
        }
    }

    #[allow(dead_code)]
    pub fn take_picked_file(&self) -> Option<PathBuf> {
        self.take_picked_files().and_then(|mut v| if v.is_empty() { None } else { Some(v.remove(0)) })
    }

    pub fn take_picked_files(&self) -> Option<Vec<PathBuf>> {
        self.picked_files.lock().ok().and_then(|mut g| g.take())
    }

    pub fn is_picker_open(&self) -> bool {
        self.picker_open.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Opens native Windows multi-file picker off-thread so the 60fps Notch never freezes.
    pub fn launch_file_picker(&self) {
        if self.is_picker_open() {
            return;
        }
        self.picker_open.store(true, std::sync::atomic::Ordering::Relaxed);
        let picked = self.picked_files.clone();
        let flag = self.picker_open.clone();
        let _ = std::thread::Builder::new()
            .name("notch-convert-pick".into())
            .spawn(move || {
                let res = open_windows_files_picker();
                if let Some(list) = res {
                    if !list.is_empty() {
                        if let Ok(mut g) = picked.lock() {
                            *g = Some(list);
                        }
                    }
                }
                flag.store(false, std::sync::atomic::Ordering::Relaxed);
            });
    }

    /// Starts converting `src_path` to `target` on a background thread.
    #[allow(dead_code)]
    pub fn start_convert(&self, src_path: PathBuf, target: ConvertTarget) {
        self.start_convert_batch(vec![src_path], target);
    }

    /// Starts converting 1 or more files to `target` on a background thread.
    pub fn start_convert_batch(&self, src_paths: Vec<PathBuf>, target: ConvertTarget) {
        if self.is_busy() || src_paths.is_empty() {
            return;
        }
        let label = target.label.to_string();
        if let Ok(mut g) = self.state.lock() {
            *g = ConvertJobState::Running { target_label: label.clone() };
        }
        let state = self.state.clone();
        let caps = self.caps.clone();
        let _ = std::thread::Builder::new()
            .name("notch-convert-job".into())
            .spawn(move || {
                let res = if src_paths.len() > 1
                    || matches!(
                        target.kind,
                        ConvertKind::BatchImagesToPdf
                            | ConvertKind::BatchMergePdf
                            | ConvertKind::BatchArchiveZip
                            | ConvertKind::BatchImgCompressJpg
                            | ConvertKind::BatchImgStripExif
                    )
                {
                    execute_batch_conversion(&src_paths, target.kind, &caps)
                } else {
                    execute_conversion(&src_paths[0], target.kind, &caps)
                };
                if let Ok(mut g) = state.lock() {
                    match res {
                        Ok(out_path) => {
                            let fname = out_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("Converted")
                                .to_string();
                            *g = ConvertJobState::Done {
                                output_path: out_path,
                                summary: format!("Saved {}", fname),
                            };
                        }
                        Err(err) => {
                            *g = ConvertJobState::Error { message: err };
                        }
                    }
                }
            });
    }

    /// 1-click installer for missing optional local tools (FFmpeg or LibreOffice) via built-in `winget`.
    pub fn start_install_tool(&self, tool: MissingTool) {
        if self.is_busy() {
            return;
        }
        if let Ok(mut g) = self.state.lock() {
            *g = ConvertJobState::Installing {
                tool,
                detail: format!("Installing {} via winget...", tool.display_name()),
            };
        }
        let state = self.state.clone();
        let _ = std::thread::Builder::new()
            .name("notch-install-tool".into())
            .spawn(move || {
                let Some(winget) = find_winget() else {
                    if let Ok(mut g) = state.lock() {
                        *g = ConvertJobState::Error {
                            message: "winget not found — install manually from web".into(),
                        };
                    }
                    return;
                };
                let out = Command::new(&winget)
                    .args([
                        "install",
                        "-e",
                        "--id",
                        tool.winget_id(),
                        "--accept-source-agreements",
                        "--accept-package-agreements",
                        "--silent",
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
                if let Ok(mut g) = state.lock() {
                    match out {
                        Ok(o) if o.status.success() => {
                            *g = ConvertJobState::Done {
                                output_path: converted_output_dir(),
                                summary: format!("{} installed! Click a format now.", tool.display_name()),
                            };
                        }
                        Ok(o) => {
                            let code = o.status.code().unwrap_or(-1);
                            *g = ConvertJobState::Error {
                                message: format!("{} install exited ({})", tool.display_name(), code),
                            };
                        }
                        Err(e) => {
                            *g = ConvertJobState::Error {
                                message: format!("Install failed: {}", e),
                            };
                        }
                    }
                }
            });
    }
}

/// Returns the valid conversion targets for `path` given local capabilities.
/// Never shows pointless conversions (e.g., PNG -> PNG), and marks optional tool needs cleanly.
pub fn available_targets_for(path: &Path, caps: &ConverterCaps) -> Vec<ConvertTarget> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut out = Vec::new();
    let has_ffmpeg = caps.ffmpeg.is_some();
    let ffmpeg_need = if has_ffmpeg { None } else { Some(MissingTool::Ffmpeg) };
    let has_office_doc = caps.has_word || caps.libreoffice.is_some();
    let office_doc_need = if has_office_doc { None } else { Some(MissingTool::LibreOffice) };
    let has_office_xls = caps.has_excel || caps.libreoffice.is_some();
    let office_xls_need = if has_office_xls { None } else { Some(MissingTool::LibreOffice) };
    let has_office_ppt = caps.has_powerpoint || caps.libreoffice.is_some();
    let office_ppt_need = if has_office_ppt { None } else { Some(MissingTool::LibreOffice) };

    let mut push = |kind: ConvertKind, label: &'static str, out_ext: &'static str, needs_tool: Option<MissingTool>| {
        out.push(ConvertTarget { kind, label, out_ext, needs_tool });
    };

    match ext.as_str() {
        // IMAGES (Built-in WIC + pure Rust ICO, Multi-ICO, PDF, Resize, EXIF Strip, Base64)
        "png" | "jpg" | "jpeg" | "jfif" | "webp" | "bmp" | "tif" | "tiff" | "gif" | "ico" | "heic" | "avif" => {
            if ext != "jpg" && ext != "jpeg" {
                push(ConvertKind::ImgJpg, "JPG", "jpg", None);
            }
            if ext != "png" {
                push(ConvertKind::ImgPng, "PNG", "png", None);
            }
            push(ConvertKind::ImgCompressJpg, "Web JPG", "jpg", None);
            push(ConvertKind::ImgStripExif, "Strip EXIF", if ext == "png" { "png" } else { "jpg" }, None);
            push(ConvertKind::ImgPdf, "PDF", "pdf", None);
            push(ConvertKind::ImgResize1080, "1080p", if ext == "png" { "png" } else { "jpg" }, None);
            push(ConvertKind::ImgResizeHalf, "50% Size", if ext == "png" { "png" } else { "jpg" }, None);
            push(ConvertKind::ImgSquare512, "512² Icon", "png", None);
            if ext != "ico" {
                push(ConvertKind::ImgMultiIco, "App ICO", "ico", None);
                push(ConvertKind::ImgIco, "ICO", "ico", None);
            }
            if ext != "webp" {
                push(ConvertKind::ImgWebp, "WebP", "webp", ffmpeg_need);
            }
            push(ConvertKind::ImgBase64Txt, "Base64", "txt", None);
            if ext != "bmp" {
                push(ConvertKind::ImgBmp, "BMP", "bmp", None);
            }
            if ext != "tif" && ext != "tiff" {
                push(ConvertKind::ImgTiff, "TIFF", "tif", None);
            }
            if ext != "gif" {
                push(ConvertKind::ImgGif, "GIF", "gif", None);
            }
        }

        // SVG (Headless Edge PNG & PDF)
        "svg" => {
            if caps.msedge.is_some() {
                push(ConvertKind::SvgToPng, "PNG", "png", None);
                push(ConvertKind::SvgToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::ImgBase64Txt, "Base64", "txt", None);
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }

        // PDF (Built-in WinRT PdfDocument + Windows.Media.Ocr + Pure Rust Multi-Page PDF)
        "pdf" => {
            push(ConvertKind::PdfToOcrTxt, "OCR Text", "txt", None);
            push(ConvertKind::PdfToPng, "PNG Pages", "png", None);
            push(ConvertKind::PdfToJpg, "JPG Pages", "jpg", None);
            push(ConvertKind::PdfSplitPages, "Split PDF", "pdf", None);
            push(ConvertKind::PdfRotate90, "Rotate 90°", "pdf", None);
            push(ConvertKind::PdfCompress, "Shrink PDF", "pdf", None);
            push(ConvertKind::PdfToDocx, "DOCX", "docx", office_doc_need);
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }

        // WORD / RICH TEXT
        "docx" | "doc" | "rtf" | "odt" => {
            push(ConvertKind::OfficeToPdf, "PDF", "pdf", office_doc_need);
            if ext != "docx" {
                push(ConvertKind::OfficeToDocx, "DOCX", "docx", office_doc_need);
            }
            push(ConvertKind::OfficeToTxt, "TXT", "txt", office_doc_need);
            push(ConvertKind::OfficeToHtml, "HTML", "html", office_doc_need);
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }

        // EXCEL / SPREADSHEETS
        "xlsx" | "xls" | "ods" => {
            push(ConvertKind::OfficeToPdf, "PDF", "pdf", office_xls_need);
            push(ConvertKind::ExcelToCsv, "CSV", "csv", office_xls_need);
            if ext != "xlsx" {
                push(ConvertKind::ExcelToXlsx, "XLSX", "xlsx", office_xls_need);
            }
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }

        // POWERPOINT / SLIDES
        "pptx" | "ppt" | "odp" => {
            push(ConvertKind::OfficeToPdf, "PDF", "pdf", office_ppt_need);
            if ext != "pptx" {
                push(ConvertKind::PptToPptx, "PPTX", "pptx", office_ppt_need);
            }
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }

        // DATA, DEV & SUBTITLES (Pure Rust + Built-in Edge Headless PDF)
        "csv" => {
            push(ConvertKind::CsvToJson, "JSON", "json", None);
            push(ConvertKind::CsvToTsv, "TSV", "tsv", None);
            if caps.msedge.is_some() {
                push(ConvertKind::DataToPdf, "PDF", "pdf", None);
            }
            if has_office_xls {
                push(ConvertKind::ExcelToXlsx, "XLSX", "xlsx", None);
            }
        }
        "tsv" => {
            push(ConvertKind::TsvToCsv, "CSV", "csv", None);
            push(ConvertKind::TsvToJson, "JSON", "json", None);
            if caps.msedge.is_some() {
                push(ConvertKind::DataToPdf, "PDF", "pdf", None);
            }
        }
        "json" => {
            push(ConvertKind::JsonToYaml, "YAML", "yaml", None);
            push(ConvertKind::JsonToToml, "TOML", "toml", None);
            push(ConvertKind::JsonMinify, "Minify", "json", None);
            push(ConvertKind::JsonToCsv, "CSV", "csv", None);
            push(ConvertKind::JsonToTsv, "TSV", "tsv", None);
            push(ConvertKind::JsonPrettyTxt, "Pretty TXT", "txt", None);
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
        }
        "yaml" | "yml" => {
            push(ConvertKind::YamlToJson, "JSON", "json", None);
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::TxtToHtml, "HTML", "html", None);
        }
        "toml" => {
            push(ConvertKind::TomlToJson, "JSON", "json", None);
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::TxtToHtml, "HTML", "html", None);
        }
        "xml" => {
            push(ConvertKind::XmlToJson, "JSON", "json", None);
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::TxtToHtml, "HTML", "html", None);
        }
        "srt" => {
            push(ConvertKind::SrtToVtt, "WebVTT", "vtt", None);
            push(ConvertKind::SubsToTxt, "Plain TXT", "txt", None);
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
        }
        "vtt" => {
            push(ConvertKind::VttToSrt, "SRT", "srt", None);
            push(ConvertKind::SubsToTxt, "Plain TXT", "txt", None);
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
        }
        "md" | "markdown" => {
            if caps.msedge.is_some() {
                push(ConvertKind::MdToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::MdToHtml, "HTML", "html", None);
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }
        "html" | "htm" => {
            if caps.msedge.is_some() {
                push(ConvertKind::HtmlToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::HtmlToTxt, "TXT", "txt", None);
        }
        "txt" | "log" | "ini" | "rs" | "py" | "js" | "ts" => {
            if caps.msedge.is_some() {
                push(ConvertKind::TxtToPdf, "PDF", "pdf", None);
            }
            push(ConvertKind::TxtToHtml, "HTML", "html", None);
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }

        // VIDEO (FFmpeg — auto-detected or 1-click install!)
        "mp4" | "mkv" | "mov" | "webm" | "avi" | "wmv" | "flv" | "m4v" => {
            push(ConvertKind::VidDiscord10Mb, "< 10 MB", "mp4", ffmpeg_need);
            push(ConvertKind::VidCompressMp4, "Shrink MP4", "mp4", ffmpeg_need);
            push(ConvertKind::VidMuteAudio, "Mute Audio", "mp4", ffmpeg_need);
            push(ConvertKind::VidExtractThumb, "Cover PNG", "png", ffmpeg_need);
            push(ConvertKind::MediaToMp3, "MP3 Audio", "mp3", ffmpeg_need);
            push(ConvertKind::VidToGif, "GIF", "gif", ffmpeg_need);
            push(ConvertKind::VidRotate90, "Rotate 90°", "mp4", ffmpeg_need);
            if ext != "mp4" {
                push(ConvertKind::VidToMp4, "MP4", "mp4", ffmpeg_need);
            }
            if ext != "mkv" {
                push(ConvertKind::VidToMkv, "MKV", "mkv", ffmpeg_need);
            }
            if ext != "webm" {
                push(ConvertKind::VidToWebm, "WebM", "webm", ffmpeg_need);
            }
            if ext != "mov" {
                push(ConvertKind::VidToMov, "MOV", "mov", ffmpeg_need);
            }
            push(ConvertKind::MediaToWav, "WAV", "wav", ffmpeg_need);
        }

        // AUDIO (FFmpeg — auto-detected or 1-click install!)
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" | "wma" | "opus" => {
            push(ConvertKind::AudioNormalize, "Loudnorm", "mp3", ffmpeg_need);
            push(ConvertKind::AudioRingtoneM4r, "iPhone M4R", "m4r", ffmpeg_need);
            if ext != "mp3" {
                push(ConvertKind::MediaToMp3, "MP3", "mp3", ffmpeg_need);
            }
            if ext != "wav" {
                push(ConvertKind::MediaToWav, "WAV", "wav", ffmpeg_need);
            }
            if ext != "m4a" {
                push(ConvertKind::MediaToM4a, "M4A", "m4a", ffmpeg_need);
            }
            if ext != "flac" {
                push(ConvertKind::MediaToFlac, "FLAC", "flac", ffmpeg_need);
            }
            if ext != "ogg" {
                push(ConvertKind::MediaToOgg, "OGG", "ogg", ffmpeg_need);
            }
        }

        // ARCHIVES
        "zip" | "tar" | "gz" | "tgz" => {
            if caps.has_tar {
                push(ConvertKind::ArchiveExtract, "Extract", "", None);
            }
        }

        // FALLBACK FOR ANY OTHER FILE
        _ => {
            if caps.has_tar {
                push(ConvertKind::ArchiveZip, "ZIP", "zip", None);
            }
        }
    }

    // Always offer ZIP as a handy final pill for non-archive files if not already added
    if caps.has_tar
        && !matches!(ext.as_str(), "zip" | "tar" | "gz" | "tgz")
        && !out.iter().any(|t| t.kind == ConvertKind::ArchiveZip)
    {
        out.push(ConvertTarget {
            kind: ConvertKind::ArchiveZip,
            label: "ZIP",
            out_ext: "zip",
            needs_tool: None,
        });
    }

    out
}

/// Returns valid multi-file batch targets when 2+ files are dropped or picked together!
pub fn available_targets_for_batch(paths: &[PathBuf], caps: &ConverterCaps) -> Vec<ConvertTarget> {
    if paths.len() <= 1 {
        return paths
            .first()
            .map(|p| available_targets_for(p, caps))
            .unwrap_or_default();
    }
    let is_img = |p: &Path| {
        matches!(
            p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "jfif" | "webp" | "bmp" | "tif" | "tiff" | "gif" | "heic" | "avif"
        )
    };
    let is_pdf = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false)
    };
    let all_imgs = paths.iter().all(|p| is_img(p));
    let all_pdfs = paths.iter().all(|p| is_pdf(p));
    let any_imgs = paths.iter().any(|p| is_img(p));
    let mut out = Vec::new();
    if all_imgs {
        out.push(ConvertTarget {
            kind: ConvertKind::BatchImagesToPdf,
            label: "Merge PDF",
            out_ext: "pdf",
            needs_tool: None,
        });
        out.push(ConvertTarget {
            kind: ConvertKind::BatchImgCompressJpg,
            label: "Web JPGs",
            out_ext: "jpg",
            needs_tool: None,
        });
        out.push(ConvertTarget {
            kind: ConvertKind::BatchImgStripExif,
            label: "Strip EXIF",
            out_ext: "jpg",
            needs_tool: None,
        });
    } else if all_pdfs {
        out.push(ConvertTarget {
            kind: ConvertKind::BatchMergePdf,
            label: "Merge PDFs",
            out_ext: "pdf",
            needs_tool: None,
        });
    } else if any_imgs {
        out.push(ConvertTarget {
            kind: ConvertKind::BatchImagesToPdf,
            label: "Imgs → PDF",
            out_ext: "pdf",
            needs_tool: None,
        });
    }
    if caps.has_tar {
        out.push(ConvertTarget {
            kind: ConvertKind::BatchArchiveZip,
            label: "Batch ZIP",
            out_ext: "zip",
            needs_tool: None,
        });
    }
    out
}

/// Output folder: `%USERPROFILE%\Downloads\AutumnDeck Converted` (falls back to `%TEMP%`).
pub fn converted_output_dir() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .map(|u| PathBuf::from(u).join("Downloads").join("AutumnDeck Converted"))
        .unwrap_or_else(|_| std::env::temp_dir().join("AutumnDeck Converted"));
    let _ = fs::create_dir_all(&base);
    base
}

fn unique_output_path(dir: &Path, stem: &str, suffix: &str, ext: &str) -> PathBuf {
    let clean_stem: String = stem
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let base = if clean_stem.is_empty() { "converted".to_string() } else { clean_stem };
    for n in 0..500u32 {
        let name = if n == 0 {
            if ext.is_empty() {
                format!("{}{}", base, suffix)
            } else {
                format!("{}{}.{}", base, suffix, ext)
            }
        } else if ext.is_empty() {
            format!("{}{} ({})", base, suffix, n + 1)
        } else {
            format!("{}{} ({}).{}", base, suffix, n + 1, ext)
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{}_{}.{}", base, std::process::id(), ext))
}

/// Runs the selected conversion synchronously (call from a background thread).
pub fn execute_conversion(src: &Path, kind: ConvertKind, caps: &ConverterCaps) -> Result<PathBuf, String> {
    if !src.exists() {
        return Err("Source file no longer exists".into());
    }
    let out_dir = converted_output_dir();
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("file");

    match kind {
        // ---- Built-in WIC Images ----
        ConvertKind::ImgPng => {
            let out = unique_output_path(&out_dir, stem, "", "png");
            convert_image_wic(src, &out, GUID_ContainerFormatPng, false)?;
            Ok(out)
        }
        ConvertKind::ImgJpg => {
            let out = unique_output_path(&out_dir, stem, "", "jpg");
            convert_image_wic(src, &out, GUID_ContainerFormatJpeg, true)?;
            Ok(out)
        }
        ConvertKind::ImgCompressJpg => {
            let out = unique_output_path(&out_dir, stem, "_web", "jpg");
            let (w, h, bgra) = decode_image_bgra_wic(src, Some(2048))?;
            let bytes = encode_bgra_jpeg_quality(w, h, &bgra, 0.78)?;
            fs::write(&out, bytes).map_err(|e| format!("Cannot save JPG: {}", e))?;
            Ok(out)
        }
        ConvertKind::ImgStripExif => {
            let is_png = src
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("png"))
                .unwrap_or(false);
            let (ext, guid, flat) = if is_png {
                ("png", GUID_ContainerFormatPng, false)
            } else {
                ("jpg", GUID_ContainerFormatJpeg, true)
            };
            let out = unique_output_path(&out_dir, stem, "_clean", ext);
            convert_image_wic(src, &out, guid, flat)?;
            Ok(out)
        }
        ConvertKind::ImgResize1080 => {
            let is_png = src
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("png"))
                .unwrap_or(false);
            let out = unique_output_path(&out_dir, stem, "_1080p", if is_png { "png" } else { "jpg" });
            let (w, h, bgra) = decode_image_bgra_wic(src, Some(1920))?;
            let bytes = if is_png {
                encode_bgra_wic(w, h, &bgra, GUID_ContainerFormatPng, false)?
            } else {
                encode_bgra_jpeg_quality(w, h, &bgra, 0.88)?
            };
            fs::write(&out, bytes).map_err(|e| format!("Cannot save resized image: {}", e))?;
            Ok(out)
        }
        ConvertKind::ImgResizeHalf => {
            let is_png = src
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("png"))
                .unwrap_or(false);
            let out = unique_output_path(&out_dir, stem, "_50pct", if is_png { "png" } else { "jpg" });
            let (w, h, bgra) = decode_image_bgra_wic(src, None)?;
            let tw = (w / 2).max(1);
            let th = (h / 2).max(1);
            let scaled = scale_bgra_box(w, h, &bgra, tw, th);
            let bytes = if is_png {
                encode_bgra_wic(tw, th, &scaled, GUID_ContainerFormatPng, false)?
            } else {
                encode_bgra_jpeg_quality(tw, th, &scaled, 0.86)?
            };
            fs::write(&out, bytes).map_err(|e| format!("Cannot save scaled image: {}", e))?;
            Ok(out)
        }
        ConvertKind::ImgSquare512 => {
            let out = unique_output_path(&out_dir, stem, "_512", "png");
            let (w, h, bgra) = decode_image_bgra_wic(src, None)?;
            let sq = center_crop_square_bgra(w, h, &bgra, 512);
            let bytes = encode_bgra_wic(512, 512, &sq, GUID_ContainerFormatPng, false)?;
            fs::write(&out, bytes).map_err(|e| format!("Cannot save 512px PNG: {}", e))?;
            Ok(out)
        }
        ConvertKind::ImgBmp => {
            let out = unique_output_path(&out_dir, stem, "", "bmp");
            convert_image_wic(src, &out, GUID_ContainerFormatBmp, true)?;
            Ok(out)
        }
        ConvertKind::ImgTiff => {
            let out = unique_output_path(&out_dir, stem, "", "tif");
            convert_image_wic(src, &out, GUID_ContainerFormatTiff, false)?;
            Ok(out)
        }
        ConvertKind::ImgGif => {
            let out = unique_output_path(&out_dir, stem, "", "gif");
            convert_image_wic(src, &out, GUID_ContainerFormatGif, false)?;
            Ok(out)
        }
        ConvertKind::ImgIco => {
            let out = unique_output_path(&out_dir, stem, "", "ico");
            convert_image_to_ico(src, &out)?;
            Ok(out)
        }
        ConvertKind::ImgMultiIco => {
            let out = unique_output_path(&out_dir, stem, "_app", "ico");
            convert_image_to_multi_ico(src, &out)?;
            Ok(out)
        }
        ConvertKind::ImgPdf => {
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            convert_image_to_pdf(src, &out)?;
            Ok(out)
        }
        ConvertKind::ImgBase64Txt => {
            let raw = fs::read(src).map_err(|e| format!("Read failed: {}", e))?;
            let ext_l = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
            let mime = match ext_l.as_str() {
                "jpg" | "jpeg" | "jfif" => "image/jpeg",
                "webp" => "image/webp",
                "gif" => "image/gif",
                "svg" => "image/svg+xml",
                "bmp" => "image/bmp",
                "ico" => "image/x-icon",
                _ => "image/png",
            };
            let uri = format!("data:{};base64,{}", mime, encode_base64(&raw));
            let out = unique_output_path(&out_dir, stem, "_base64", "txt");
            fs::write(&out, uri).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::ImgWebp => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg to export WebP")?;
            let out = unique_output_path(&out_dir, stem, "", "webp");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libwebp", "-quality", "88", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::SvgToPng => {
            let edge = caps.msedge.as_ref().ok_or("Microsoft Edge not found for SVG export")?;
            let out = unique_output_path(&out_dir, stem, "", "png");
            convert_svg_to_png_edge(edge, src, &out)?;
            Ok(out)
        }
        ConvertKind::SvgToPdf => {
            let edge = caps.msedge.as_ref().ok_or("Microsoft Edge not found for PDF printing")?;
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            print_file_to_pdf_edge(edge, src, &out)?;
            Ok(out)
        }

        // ---- PDF Power Tools via built-in WinRT Windows.Data.Pdf + Windows.Media.Ocr ----
        ConvertKind::PdfToPng => convert_pdf_to_images(src, &out_dir, stem, "png"),
        ConvertKind::PdfToJpg => convert_pdf_to_images(src, &out_dir, stem, "jpg"),
        ConvertKind::PdfToOcrTxt => convert_pdf_to_ocr_txt(src, &out_dir, stem),
        ConvertKind::PdfSplitPages => split_pdf_pages(src, &out_dir, stem),
        ConvertKind::PdfRotate90 => rotate_pdf_90(src, &out_dir, stem),
        ConvertKind::PdfCompress => compress_pdf_pages(src, &out_dir, stem),
        ConvertKind::PdfToDocx => {
            let out = unique_output_path(&out_dir, stem, "", "docx");
            if caps.has_word {
                convert_office_com(src, &out, OfficeComKind::WordToDocx)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "docx", Some("writer_pdf_import"))
            } else {
                Err("Requires Microsoft Word or LibreOffice".into())
            }
        }

        // ---- Office Documents (Word / Excel / PowerPoint COM + LibreOffice fallback) ----
        ConvertKind::OfficeToPdf => {
            let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            match ext.as_str() {
                "docx" | "doc" | "rtf" | "odt" if caps.has_word => {
                    convert_office_com(src, &out, OfficeComKind::WordToPdf)?;
                    Ok(out)
                }
                "xlsx" | "xls" | "ods" if caps.has_excel => {
                    convert_office_com(src, &out, OfficeComKind::ExcelToPdf)?;
                    Ok(out)
                }
                "pptx" | "ppt" | "odp" if caps.has_powerpoint => {
                    convert_office_com(src, &out, OfficeComKind::PptToPdf)?;
                    Ok(out)
                }
                _ => {
                    if let Some(ref lo) = caps.libreoffice {
                        convert_libreoffice(lo, src, &out_dir, "pdf", None)
                    } else {
                        Err("Requires Microsoft Office or LibreOffice".into())
                    }
                }
            }
        }
        ConvertKind::OfficeToDocx => {
            let out = unique_output_path(&out_dir, stem, "", "docx");
            if caps.has_word {
                convert_office_com(src, &out, OfficeComKind::WordToDocx)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "docx", None)
            } else {
                Err("Requires Microsoft Word or LibreOffice".into())
            }
        }
        ConvertKind::OfficeToTxt => {
            let out = unique_output_path(&out_dir, stem, "", "txt");
            if caps.has_word {
                convert_office_com(src, &out, OfficeComKind::WordToTxt)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "txt", None)
            } else {
                Err("Requires Microsoft Word or LibreOffice".into())
            }
        }
        ConvertKind::OfficeToHtml => {
            let out = unique_output_path(&out_dir, stem, "", "html");
            if caps.has_word {
                convert_office_com(src, &out, OfficeComKind::WordToHtml)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "html", None)
            } else {
                Err("Requires Microsoft Word or LibreOffice".into())
            }
        }
        ConvertKind::ExcelToCsv => {
            let out = unique_output_path(&out_dir, stem, "", "csv");
            if caps.has_excel {
                convert_office_com(src, &out, OfficeComKind::ExcelToCsv)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "csv", None)
            } else {
                Err("Requires Microsoft Excel or LibreOffice".into())
            }
        }
        ConvertKind::ExcelToXlsx => {
            let out = unique_output_path(&out_dir, stem, "", "xlsx");
            if caps.has_excel {
                convert_office_com(src, &out, OfficeComKind::ExcelToXlsx)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "xlsx", None)
            } else {
                Err("Requires Microsoft Excel or LibreOffice".into())
            }
        }
        ConvertKind::PptToPptx => {
            let out = unique_output_path(&out_dir, stem, "", "pptx");
            if caps.has_powerpoint {
                convert_office_com(src, &out, OfficeComKind::PptToPptx)?;
                Ok(out)
            } else if let Some(ref lo) = caps.libreoffice {
                convert_libreoffice(lo, src, &out_dir, "pptx", None)
            } else {
                Err("Requires Microsoft PowerPoint or LibreOffice".into())
            }
        }

        // ---- Pure-Rust Data & Markup ----
        ConvertKind::CsvToJson => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let json = delimited_to_json(&txt, ',')?;
            let out = unique_output_path(&out_dir, stem, "", "json");
            fs::write(&out, json).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::CsvToTsv => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let rows = parse_delimited(&txt, ',');
            let tsv = write_delimited(&rows, '\t');
            let out = unique_output_path(&out_dir, stem, "", "tsv");
            fs::write(&out, tsv).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::TsvToCsv => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let rows = parse_delimited(&txt, '\t');
            let csv = write_delimited(&rows, ',');
            let out = unique_output_path(&out_dir, stem, "", "csv");
            fs::write(&out, csv).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::TsvToJson => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let json = delimited_to_json(&txt, '\t')?;
            let out = unique_output_path(&out_dir, stem, "", "json");
            fs::write(&out, json).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::JsonToCsv => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let csv = json_array_to_delimited(&txt, ',')?;
            let out = unique_output_path(&out_dir, stem, "", "csv");
            fs::write(&out, csv).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::JsonToTsv => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let tsv = json_array_to_delimited(&txt, '\t')?;
            let out = unique_output_path(&out_dir, stem, "", "tsv");
            fs::write(&out, tsv).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::JsonPrettyTxt => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let pretty = pretty_print_json(&txt);
            let out = unique_output_path(&out_dir, stem, "", "txt");
            fs::write(&out, pretty).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::JsonMinify => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let min = minify_json(&txt);
            let out = unique_output_path(&out_dir, stem, "_min", "json");
            fs::write(&out, min).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::JsonToYaml => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let yaml = json_to_yaml(&txt)?;
            let out = unique_output_path(&out_dir, stem, "", "yaml");
            fs::write(&out, yaml).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::JsonToToml => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let toml = json_to_toml(&txt)?;
            let out = unique_output_path(&out_dir, stem, "", "toml");
            fs::write(&out, toml).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::YamlToJson => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let json = yaml_to_json(&txt)?;
            let out = unique_output_path(&out_dir, stem, "", "json");
            fs::write(&out, json).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::TomlToJson => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let json = toml_to_json(&txt)?;
            let out = unique_output_path(&out_dir, stem, "", "json");
            fs::write(&out, json).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::XmlToJson => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let json = xml_to_json(&txt)?;
            let out = unique_output_path(&out_dir, stem, "", "json");
            fs::write(&out, json).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::SrtToVtt => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let vtt = srt_to_vtt(&txt);
            let out = unique_output_path(&out_dir, stem, "", "vtt");
            fs::write(&out, vtt).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::VttToSrt => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let srt = vtt_to_srt(&txt);
            let out = unique_output_path(&out_dir, stem, "", "srt");
            fs::write(&out, srt).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::SubsToTxt => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let plain = subtitles_to_plain_txt(&txt);
            let out = unique_output_path(&out_dir, stem, "_transcript", "txt");
            fs::write(&out, plain).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::MdToHtml => {
            let md = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let html = markdown_to_styled_html(stem, &md);
            let out = unique_output_path(&out_dir, stem, "", "html");
            fs::write(&out, html).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::MdToPdf => {
            let edge = caps.msedge.as_ref().ok_or("Microsoft Edge not found for PDF printing")?;
            let md = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let html = markdown_to_styled_html(stem, &md);
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            print_html_to_pdf_edge(edge, &html, &out)?;
            Ok(out)
        }
        ConvertKind::HtmlToPdf => {
            let edge = caps.msedge.as_ref().ok_or("Microsoft Edge not found for PDF printing")?;
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            print_file_to_pdf_edge(edge, src, &out)?;
            Ok(out)
        }
        ConvertKind::HtmlToTxt => {
            let html = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let txt = strip_html_tags(&html);
            let out = unique_output_path(&out_dir, stem, "", "txt");
            fs::write(&out, txt).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::TxtToHtml => {
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let html = plaintext_to_styled_html(stem, &txt);
            let out = unique_output_path(&out_dir, stem, "", "html");
            fs::write(&out, html).map_err(|e| format!("Write failed: {}", e))?;
            Ok(out)
        }
        ConvertKind::TxtToPdf => {
            let edge = caps.msedge.as_ref().ok_or("Microsoft Edge not found for PDF printing")?;
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let html = plaintext_to_styled_html(stem, &txt);
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            print_html_to_pdf_edge(edge, &html, &out)?;
            Ok(out)
        }
        ConvertKind::DataToPdf => {
            let edge = caps.msedge.as_ref().ok_or("Microsoft Edge not found for PDF printing")?;
            let txt = fs::read_to_string(src).map_err(|e| format!("Read failed: {}", e))?;
            let delim = if src.extension().and_then(|e| e.to_str()).unwrap_or("").eq_ignore_ascii_case("tsv") { '\t' } else { ',' };
            let rows = parse_delimited(&txt, delim);
            let html = table_to_styled_html(stem, &rows);
            let out = unique_output_path(&out_dir, stem, "", "pdf");
            print_html_to_pdf_edge(edge, &html, &out)?;
            Ok(out)
        }

        // ---- FFmpeg Video & Audio ----
        ConvertKind::VidToMp4 => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "mp4");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libx264", "-preset", "fast", "-crf", "22", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::VidCompressMp4 => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_compact", "mp4");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libx264", "-preset", "veryfast", "-crf", "28", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::VidDiscord10Mb => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_under10mb", "mp4");
            let dur = probe_media_duration_secs(ff, src).unwrap_or(30.0).max(1.0);
            // Target ~9.2 MB total (leaves safe container headroom under 10 MB!)
            let total_kbps = (9.2 * 8192.0 / dur).clamp(160.0, 12000.0);
            let audio_kbps = if total_kbps < 420.0 { 64.0 } else { 96.0 };
            let video_kbps = (total_kbps - audio_kbps).max(100.0) as u32;
            let bv = format!("{}k", video_kbps);
            let maxrate = format!("{}k", ((video_kbps as f64) * 1.25) as u32);
            let bufsize = format!("{}k", video_kbps * 2);
            let ba = format!("{}k", audio_kbps as u32);
            run_ffmpeg(
                ff,
                &[
                    "-y",
                    "-i",
                    &src.to_string_lossy(),
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-b:v",
                    &bv,
                    "-maxrate",
                    &maxrate,
                    "-bufsize",
                    &bufsize,
                    "-vf",
                    "scale='min(1280,iw)':-2",
                    "-c:a",
                    "aac",
                    "-b:a",
                    &ba,
                    "-movflags",
                    "+faststart",
                    &out.to_string_lossy(),
                ],
            )?;
            Ok(out)
        }
        ConvertKind::VidMuteAudio => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_muted", "mp4");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "copy", "-an", &out.to_string_lossy()])
                .or_else(|_| run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libx264", "-preset", "fast", "-an", &out.to_string_lossy()]))?;
            Ok(out)
        }
        ConvertKind::VidExtractThumb => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_cover", "png");
            let dur = probe_media_duration_secs(ff, src).unwrap_or(5.0);
            let ss = format!("{:.2}", (dur * 0.15).clamp(0.0, 10.0));
            run_ffmpeg(ff, &["-y", "-ss", &ss, "-i", &src.to_string_lossy(), "-frames:v", "1", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::VidRotate90 => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_rot90", "mp4");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vf", "transpose=1", "-c:v", "libx264", "-preset", "fast", "-c:a", "copy", "-movflags", "+faststart", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::VidToMkv => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "mkv");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c", "copy", &out.to_string_lossy()])
                .or_else(|_| run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libx264", "-c:a", "aac", &out.to_string_lossy()]))?;
            Ok(out)
        }
        ConvertKind::VidToMov => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "mov");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libx264", "-preset", "fast", "-c:a", "aac", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::VidToWebm => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "webm");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::VidToGif => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "gif");
            run_ffmpeg(
                ff,
                &[
                    "-y",
                    "-i",
                    &src.to_string_lossy(),
                    "-vf",
                    "fps=12,scale=480:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
                    &out.to_string_lossy(),
                ],
            )?;
            Ok(out)
        }
        ConvertKind::MediaToMp3 => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "mp3");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-c:a", "libmp3lame", "-q:a", "2", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::MediaToWav => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "wav");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-c:a", "pcm_s16le", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::MediaToM4a => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "m4a");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-c:a", "aac", "-b:a", "192k", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::MediaToFlac => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "flac");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-c:a", "flac", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::MediaToOgg => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "", "ogg");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-c:a", "libvorbis", "-q:a", "5", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::AudioNormalize => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_norm", "mp3");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-af", "loudnorm=I=-14:TP=-1.5:LRA=11", "-c:a", "libmp3lame", "-q:a", "2", &out.to_string_lossy()])?;
            Ok(out)
        }
        ConvertKind::AudioRingtoneM4r => {
            let ff = caps.ffmpeg.as_ref().ok_or("Install FFmpeg first")?;
            let out = unique_output_path(&out_dir, stem, "_ringtone", "m4r");
            run_ffmpeg(ff, &["-y", "-i", &src.to_string_lossy(), "-vn", "-t", "30", "-c:a", "aac", "-b:a", "192k", "-f", "ipod", &out.to_string_lossy()])?;
            Ok(out)
        }

        // ---- Archives via Built-in Windows tar.exe ----
        ConvertKind::ArchiveZip => {
            let out = unique_output_path(&out_dir, stem, "", "zip");
            let parent = src.parent().unwrap_or_else(|| Path::new("."));
            let fname = src.file_name().ok_or("Invalid filename")?;
            let status = Command::new(r"C:\Windows\System32\tar.exe")
                .arg("-a")
                .arg("-c")
                .arg("-f")
                .arg(&out)
                .arg("-C")
                .arg(parent)
                .arg(fname)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("tar.exe failed: {}", e))?;
            if !status.success() || !out.exists() {
                return Err("ZIP compression failed".into());
            }
            Ok(out)
        }
        ConvertKind::ArchiveExtract => {
            let dest = unique_output_path(&out_dir, stem, "_extracted", "");
            fs::create_dir_all(&dest).map_err(|e| format!("Create folder failed: {}", e))?;
            let status = Command::new(r"C:\Windows\System32\tar.exe")
                .arg("-x")
                .arg("-f")
                .arg(src)
                .arg("-C")
                .arg(&dest)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("tar.exe failed: {}", e))?;
            if !status.success() {
                return Err("Archive extraction failed".into());
            }
            Ok(dest)
        }
        ConvertKind::BatchImagesToPdf
        | ConvertKind::BatchMergePdf
        | ConvertKind::BatchArchiveZip
        | ConvertKind::BatchImgCompressJpg
        | ConvertKind::BatchImgStripExif => execute_batch_conversion(&[src.to_path_buf()], kind, caps),
    }
}

/// Runs a multi-file batch conversion (Merge Images->PDF, Merge PDFs, Batch ZIP, Batch Web JPG / EXIF Strip).
pub fn execute_batch_conversion(
    srcs: &[PathBuf],
    kind: ConvertKind,
    caps: &ConverterCaps,
) -> Result<PathBuf, String> {
    let valid: Vec<&PathBuf> = srcs.iter().filter(|p| p.exists()).collect();
    if valid.is_empty() {
        return Err("No valid source files found".into());
    }
    let out_dir = converted_output_dir();
    let base_stem = valid[0]
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("batch");

    match kind {
        ConvertKind::BatchImagesToPdf => {
            let mut pages: Vec<(u32, u32, Vec<u8>)> = Vec::new();
            for p in &valid {
                if let Ok((w, h, bgra)) = decode_image_bgra_wic(p, Some(3200)) {
                    if let Ok(jpg) = encode_bgra_jpeg_quality(w, h, &bgra, 0.86) {
                        pages.push((w, h, jpg));
                    }
                }
            }
            if pages.is_empty() {
                return Err("No readable images to merge into PDF".into());
            }
            let out = unique_output_path(&out_dir, base_stem, "_merged", "pdf");
            let pdf = build_multi_jpeg_pdf(&pages);
            fs::write(&out, pdf).map_err(|e| format!("Cannot save merged PDF: {}", e))?;
            Ok(out)
        }
        ConvertKind::BatchMergePdf => {
            let mut pages: Vec<(u32, u32, Vec<u8>)> = Vec::new();
            for p in &valid {
                let mut rendered = render_pdf_pages_as_jpegs(p, 1800, 0.84)?;
                pages.append(&mut rendered);
            }
            if pages.is_empty() {
                return Err("No PDF pages found to merge".into());
            }
            let out = unique_output_path(&out_dir, base_stem, "_merged", "pdf");
            let pdf = build_multi_jpeg_pdf(&pages);
            fs::write(&out, pdf).map_err(|e| format!("Cannot save merged PDF: {}", e))?;
            Ok(out)
        }
        ConvertKind::BatchArchiveZip => {
            let out = unique_output_path(&out_dir, base_stem, "_bundle", "zip");
            let stage = std::env::temp_dir().join(format!("autumndeck_zip_stage_{}", std::process::id()));
            let _ = fs::remove_dir_all(&stage);
            fs::create_dir_all(&stage).map_err(|e| format!("Stage dir failed: {}", e))?;
            let mut names = Vec::new();
            for (idx, p) in valid.iter().enumerate() {
                let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                let mut dst = stage.join(fname);
                if dst.exists() {
                    dst = stage.join(format!("{}_{}", idx + 1, fname));
                }
                if fs::copy(p, &dst).is_ok() {
                    if let Some(n) = dst.file_name().and_then(|s| s.to_str()) {
                        names.push(n.to_string());
                    }
                }
            }
            if names.is_empty() {
                let _ = fs::remove_dir_all(&stage);
                return Err("Could not copy files for ZIP".into());
            }
            let mut cmd = Command::new(r"C:\Windows\System32\tar.exe");
            cmd.arg("-a").arg("-c").arg("-f").arg(&out).arg("-C").arg(&stage);
            for n in &names {
                cmd.arg(n);
            }
            let status = cmd
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("tar.exe failed: {}", e))?;
            let _ = fs::remove_dir_all(&stage);
            if !status.success() || !out.exists() {
                return Err("Batch ZIP failed".into());
            }
            Ok(out)
        }
        ConvertKind::BatchImgCompressJpg | ConvertKind::BatchImgStripExif => {
            let suffix = if kind == ConvertKind::BatchImgCompressJpg { "_web_jpgs" } else { "_clean_imgs" };
            let dest = unique_output_path(&out_dir, base_stem, suffix, "");
            fs::create_dir_all(&dest).map_err(|e| format!("Create folder failed: {}", e))?;
            let mut ok_count = 0usize;
            for p in &valid {
                let st = p.file_stem().and_then(|s| s.to_str()).unwrap_or("img");
                let max_d = if kind == ConvertKind::BatchImgCompressJpg { Some(2048) } else { None };
                if let Ok((w, h, bgra)) = decode_image_bgra_wic(p, max_d) {
                    let is_png = kind == ConvertKind::BatchImgStripExif
                        && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false);
                    let res = if is_png {
                        encode_bgra_wic(w, h, &bgra, GUID_ContainerFormatPng, false)
                            .and_then(|b| fs::write(unique_output_path(&dest, st, "", "png"), b).map_err(|e| e.to_string()))
                    } else {
                        let q = if kind == ConvertKind::BatchImgCompressJpg { 0.78 } else { 0.90 };
                        encode_bgra_jpeg_quality(w, h, &bgra, q)
                            .and_then(|b| fs::write(unique_output_path(&dest, st, "", "jpg"), b).map_err(|e| e.to_string()))
                    };
                    if res.is_ok() {
                        ok_count += 1;
                    }
                }
            }
            if ok_count == 0 {
                let _ = fs::remove_dir_all(&dest);
                return Err("No images could be converted".into());
            }
            Ok(dest)
        }
        other => execute_conversion(valid[0], other, caps),
    }
}

// =================================================================================================
// Architecture #1: Windows WIC Image Decoder / Encoder + Pure-Rust ICO & PDF 1.4 Writers
// =================================================================================================

fn with_com<T, F: FnOnce() -> Result<T, String>>(f: F) -> Result<T, String> {
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let res = f();
    if init {
        unsafe { CoUninitialize(); }
    }
    res
}

/// Decodes any WIC-supported image into top-down 32bpp BGRA (`(width, height, bgra)`).
fn decode_image_bgra_wic(src: &Path, max_dim: Option<u32>) -> Result<(u32, u32, Vec<u8>), String> {
    let bytes = fs::read(src).map_err(|e| format!("Cannot read image: {}", e))?;
    if bytes.is_empty() {
        return Err("Image file is empty".into());
    }
    with_com(|| unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| "WIC factory unavailable".to_string())?;
        let stream = wic.CreateStream().map_err(|_| "WIC stream failed".to_string())?;
        stream.InitializeFromMemory(&bytes).map_err(|_| "Unsupported image bytes".to_string())?;
        let dec = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|_| "Windows cannot decode this image format".to_string())?;
        let frame = dec.GetFrame(0).map_err(|_| "Missing image frame".to_string())?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).map_err(|_| "Invalid image dimensions".to_string())?;
        if w == 0 || h == 0 {
            return Err("Empty image dimensions".into());
        }
        let (tw, th, src_bmp): (u32, u32, IWICBitmapSource) = if let Some(lim) = max_dim {
            if w.max(h) > lim {
                let m = w.max(h) as f32;
                let sw = ((w as f32 * lim as f32 / m).round() as u32).clamp(1, lim);
                let sh = ((h as f32 * lim as f32 / m).round() as u32).clamp(1, lim);
                let scaler = wic.CreateBitmapScaler().map_err(|_| "Scaler failed".to_string())?;
                let raw: IWICBitmapSource = frame.into();
                scaler
                    .Initialize(&raw, sw, sh, WICBitmapInterpolationModeFant)
                    .map_err(|_| "Scale init failed".to_string())?;
                (sw, sh, scaler.into())
            } else {
                (w, h, frame.into())
            }
        } else {
            (w, h, frame.into())
        };

        let conv = wic.CreateFormatConverter().map_err(|_| "Format converter failed".to_string())?;
        conv.Initialize(
            &src_bmp,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .map_err(|_| "Pixel format conversion failed".to_string())?;
        let mut px = vec![0u8; (tw * th * 4) as usize];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut px)
            .map_err(|_| "CopyPixels failed".to_string())?;
        Ok((tw, th, px))
    })
}

/// Encodes 32bpp BGRA pixels into PNG/JPG/BMP/TIFF/GIF bytes using Windows WIC.
/// When `flatten_white` is true (JPG/BMP), composites alpha onto pure white `#FFFFFF` and writes 24bpp BGR!
fn encode_bgra_wic(w: u32, h: u32, bgra: &[u8], container: GUID, flatten_white: bool) -> Result<Vec<u8>, String> {
    with_com(|| unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| "WIC factory unavailable".to_string())?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)
            .map_err(|_| "Stream creation failed".to_string())?;
        let encoder = wic
            .CreateEncoder(&container, std::ptr::null())
            .map_err(|_| "WIC encoder unavailable".to_string())?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|_| "WIC encoder init failed".to_string())?;
        let mut frame_opt = None;
        encoder
            .CreateNewFrame(&mut frame_opt, std::ptr::null_mut())
            .map_err(|_| "WIC frame creation failed".to_string())?;
        let frame = frame_opt.ok_or("Missing WIC frame")?;
        frame.Initialize(None).map_err(|_| "Frame init failed".to_string())?;
        frame.SetSize(w, h).map_err(|_| "Frame SetSize failed".to_string())?;

        if flatten_white {
            let mut pf = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut pf).map_err(|_| "SetPixelFormat failed".to_string())?;
            let stride = ((w * 3) + 3) & !3;
            let mut bgr = vec![0u8; (stride * h) as usize];
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let s_off = (y * w as usize + x) * 4;
                    let d_off = y * stride as usize + x * 3;
                    let a = bgra[s_off + 3] as u32;
                    let inv = 255 - a;
                    bgr[d_off] = ((bgra[s_off] as u32 * a + 255 * inv) / 255) as u8;
                    bgr[d_off + 1] = ((bgra[s_off + 1] as u32 * a + 255 * inv) / 255) as u8;
                    bgr[d_off + 2] = ((bgra[s_off + 2] as u32 * a + 255 * inv) / 255) as u8;
                }
            }
            frame.WritePixels(h, stride, &bgr).map_err(|_| "WritePixels 24bpp failed".to_string())?;
        } else if container == GUID_ContainerFormatGif {
            // GIF requires an indexed format — feed WIC a memory bitmap and let `WriteSource` auto-dither!
            let mem_bmp = wic
                .CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, bgra)
                .map_err(|_| "CreateBitmapFromMemory failed".to_string())?;
            let src_if: IWICBitmapSource = mem_bmp.into();
            frame.WriteSource(&src_if, std::ptr::null()).map_err(|_| "GIF WriteSource failed".to_string())?;
        } else {
            let mut pf = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut pf).map_err(|_| "SetPixelFormat failed".to_string())?;
            frame.WritePixels(h, w * 4, bgra).map_err(|_| "WritePixels 32bpp failed".to_string())?;
        }
        frame.Commit().map_err(|_| "Frame commit failed".to_string())?;
        encoder.Commit().map_err(|_| "Encoder commit failed".to_string())?;

        let hglob = GetHGlobalFromStream(&stream).map_err(|_| "GetHGlobal failed".to_string())?;
        let sz = GlobalSize(hglob);
        if sz < 8 {
            return Err("Encoded image is empty".into());
        }
        let ptr = GlobalLock(hglob) as *const u8;
        if ptr.is_null() {
            return Err("GlobalLock failed".into());
        }
        let out = std::slice::from_raw_parts(ptr, sz).to_vec();
        let _ = GlobalUnlock(hglob);
        Ok(out)
    })
}

fn convert_image_wic(src: &Path, dst: &Path, container: GUID, flatten_white: bool) -> Result<(), String> {
    let (w, h, bgra) = decode_image_bgra_wic(src, None)?;
    let bytes = encode_bgra_wic(w, h, &bgra, container, flatten_white)?;
    fs::write(dst, bytes).map_err(|e| format!("Cannot save image: {}", e))
}

/// Encodes 32bpp BGRA into a clean EXIF-free JPEG with explicit `ImageQuality` (0.1..=1.0).
fn encode_bgra_jpeg_quality(w: u32, h: u32, bgra: &[u8], quality: f32) -> Result<Vec<u8>, String> {
    let q = quality.clamp(0.15, 0.98);
    with_com(|| unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| "WIC factory unavailable".to_string())?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)
            .map_err(|_| "Stream creation failed".to_string())?;
        let encoder = wic
            .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
            .map_err(|_| "WIC JPEG encoder unavailable".to_string())?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|_| "WIC encoder init failed".to_string())?;
        let mut frame_opt = None;
        let mut props_opt = None;
        encoder
            .CreateNewFrame(&mut frame_opt, &mut props_opt)
            .map_err(|_| "WIC frame creation failed".to_string())?;
        let frame = frame_opt.ok_or("Missing WIC frame")?;
        if let Some(ref props) = props_opt {
            let mut key_w: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let pb = PROPBAG2 {
                pstrName: PWSTR(key_w.as_mut_ptr()),
                ..Default::default()
            };
            let val = VARIANT::from(q);
            let _ = props.Write(1, &pb, &val);
        }
        frame.Initialize(props_opt.as_ref()).map_err(|_| "Frame init failed".to_string())?;
        frame.SetSize(w, h).map_err(|_| "Frame SetSize failed".to_string())?;
        let mut pf = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut pf).map_err(|_| "SetPixelFormat failed".to_string())?;
        let stride = ((w * 3) + 3) & !3;
        let mut bgr = vec![0u8; (stride * h) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let s_off = (y * w as usize + x) * 4;
                let d_off = y * stride as usize + x * 3;
                let a = bgra[s_off + 3] as u32;
                let inv = 255 - a;
                bgr[d_off] = ((bgra[s_off] as u32 * a + 255 * inv) / 255) as u8;
                bgr[d_off + 1] = ((bgra[s_off + 1] as u32 * a + 255 * inv) / 255) as u8;
                bgr[d_off + 2] = ((bgra[s_off + 2] as u32 * a + 255 * inv) / 255) as u8;
            }
        }
        frame.WritePixels(h, stride, &bgr).map_err(|_| "WritePixels 24bpp failed".to_string())?;
        frame.Commit().map_err(|_| "Frame commit failed".to_string())?;
        encoder.Commit().map_err(|_| "Encoder commit failed".to_string())?;

        let hglob = GetHGlobalFromStream(&stream).map_err(|_| "GetHGlobal failed".to_string())?;
        let sz = GlobalSize(hglob);
        if sz < 8 {
            return Err("Encoded JPEG is empty".into());
        }
        let ptr = GlobalLock(hglob) as *const u8;
        if ptr.is_null() {
            return Err("GlobalLock failed".into());
        }
        let out = std::slice::from_raw_parts(ptr, sz).to_vec();
        let _ = GlobalUnlock(hglob);
        Ok(out)
    })
}

fn scale_bgra_box(w: u32, h: u32, bgra: &[u8], tw: u32, th: u32) -> Vec<u8> {
    let tw = tw.max(1);
    let th = th.max(1);
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for dy in 0..th {
        let sy0 = ((dy as u64 * h as u64) / th as u64) as u32;
        let sy1 = (((dy + 1) as u64 * h as u64) / th as u64).max(sy0 as u64 + 1).min(h as u64) as u32;
        for dx in 0..tw {
            let sx0 = ((dx as u64 * w as u64) / tw as u64) as u32;
            let sx1 = (((dx + 1) as u64 * w as u64) / tw as u64).max(sx0 as u64 + 1).min(w as u64) as u32;
            let mut sum = [0u64; 4];
            let mut cnt = 0u64;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let off = ((sy * w + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += bgra[off + c] as u64;
                    }
                    cnt += 1;
                }
            }
            let doff = ((dy * tw + dx) * 4) as usize;
            let div = cnt.max(1);
            for c in 0..4 {
                out[doff + c] = (sum[c] / div) as u8;
            }
        }
    }
    out
}

fn center_crop_square_bgra(w: u32, h: u32, bgra: &[u8], target: u32) -> Vec<u8> {
    let side = w.min(h).max(1);
    let x0 = (w - side) / 2;
    let y0 = (h - side) / 2;
    let mut sq = vec![0u8; (side * side * 4) as usize];
    for y in 0..side {
        let src_off = (((y + y0) * w + x0) * 4) as usize;
        let dst_off = ((y * side) * 4) as usize;
        sq[dst_off..dst_off + (side * 4) as usize]
            .copy_from_slice(&bgra[src_off..src_off + (side * 4) as usize]);
    }
    if side == target {
        sq
    } else {
        scale_bgra_box(side, side, &sq, target, target)
    }
}

fn rotate_bgra_90_cw(w: u32, h: u32, bgra: &[u8]) -> (u32, u32, Vec<u8>) {
    let nw = h;
    let nh = w;
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let nx = h - 1 - y;
            let ny = x;
            let soff = ((y * w + x) * 4) as usize;
            let doff = ((ny * nw + nx) * 4) as usize;
            out[doff..doff + 4].copy_from_slice(&bgra[soff..soff + 4]);
        }
    }
    (nw, nh, out)
}

/// Converts any image into a multi-size Windows App `.ico` packing 16, 32, 48, and 256px PNGs!
fn convert_image_to_multi_ico(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h, bgra) = decode_image_bgra_wic(src, None)?;
    let sizes = [16u32, 32, 48, 256];
    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for &sz in &sizes {
        let sq = center_crop_square_bgra(w, h, &bgra, sz);
        let png = encode_bgra_wic(sz, sz, &sq, GUID_ContainerFormatPng, false)?;
        pngs.push((sz, png));
    }
    let count = pngs.len() as u16;
    let header_len = 6 + (pngs.len() * 16);
    let total_data: usize = pngs.iter().map(|(_, p)| p.len()).sum();
    let mut ico = Vec::with_capacity(header_len + total_data);
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());
    let mut offset = header_len as u32;
    for &(sz, ref png) in &pngs {
        let dim = if sz >= 256 { 0u8 } else { sz as u8 };
        ico.push(dim);
        ico.push(dim);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in pngs {
        ico.extend_from_slice(&png);
    }
    fs::write(dst, ico).map_err(|e| format!("Cannot save App ICO: {}", e))
}

pub fn encode_base64(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TBL[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TBL[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Converts any image into a crisp modern Windows `.ico` (PNG-in-ICO, scaled cleanly to fit <=256x256).
fn convert_image_to_ico(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h, bgra) = decode_image_bgra_wic(src, Some(256))?;
    let png = encode_bgra_wic(w, h, &bgra, GUID_ContainerFormatPng, false)?;
    let mut ico = Vec::with_capacity(22 + png.len());
    // ICONDIR (6 bytes): reserved=0, type=1 (ICO), count=1
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    // ICONDIRENTRY (16 bytes): width/height (0 means 256), colorCount=0, reserved=0, planes=1, bpp=32, size, offset=22
    ico.push(if w >= 256 { 0 } else { w as u8 });
    ico.push(if h >= 256 { 0 } else { h as u8 });
    ico.push(0);
    ico.push(0);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png);
    fs::write(dst, ico).map_err(|e| format!("Cannot save ICO: {}", e))
}

/// Converts any image to a valid standalone PDF 1.4 document (pure Rust, zero external libraries).
fn convert_image_to_pdf(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h, bgra) = decode_image_bgra_wic(src, Some(3840))?;
    let jpg = encode_bgra_wic(w, h, &bgra, GUID_ContainerFormatJpeg, true)?;
    let pdf = build_single_jpeg_pdf(w, h, &jpg);
    fs::write(dst, pdf).map_err(|e| format!("Cannot save PDF: {}", e))
}

/// Builds a strictly valid PDF 1.4 wrapping a single JPEG stream.
pub fn build_single_jpeg_pdf(img_w: u32, img_h: u32, jpeg_bytes: &[u8]) -> Vec<u8> {
    build_multi_jpeg_pdf(&[(img_w, img_h, jpeg_bytes.to_vec())])
}

/// Builds a strictly valid multi-page PDF 1.4 wrapping 1..N JPEG image pages with exact aspect ratios.
pub fn build_multi_jpeg_pdf(pages: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    if pages.is_empty() {
        return Vec::new();
    }
    let total_jpeg: usize = pages.iter().map(|(_, _, b)| b.len()).sum();
    let mut out: Vec<u8> = Vec::with_capacity(total_jpeg + pages.len() * 512 + 512);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = vec![0];

    // 1 0 obj: Catalog
    offsets.push(out.len());
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // 2 0 obj: Pages (kids are 3, 6, 9, ...)
    offsets.push(out.len());
    let mut kids = String::new();
    for idx in 0..pages.len() {
        if idx > 0 {
            kids.push(' ');
        }
        kids.push_str(&format!("{} 0 R", 3 + idx * 3));
    }
    let pages_obj = format!(
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
        kids,
        pages.len()
    );
    out.extend_from_slice(pages_obj.as_bytes());

    for (idx, (img_w, img_h, jpeg_bytes)) in pages.iter().enumerate() {
        let page_id = 3 + idx * 3;
        let img_id = page_id + 1;
        let cont_id = page_id + 2;
        let pt_w = 595.0f32;
        let pt_h = (pt_w * (*img_h as f32 / (*img_w).max(1) as f32)).clamp(64.0, 2400.0);
        let content = format!("q\n{:.2} 0 0 {:.2} 0 0 cm\n/Im0 Do\nQ\n", pt_w, pt_h);

        offsets.push(out.len());
        let page_obj = format!(
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>\nendobj\n",
            page_id, pt_w, pt_h, img_id, cont_id
        );
        out.extend_from_slice(page_obj.as_bytes());

        offsets.push(out.len());
        let img_hdr = format!(
            "{} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            img_id, img_w, img_h, jpeg_bytes.len()
        );
        out.extend_from_slice(img_hdr.as_bytes());
        out.extend_from_slice(jpeg_bytes);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        offsets.push(out.len());
        let cont_obj = format!(
            "{} 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            cont_id,
            content.len(),
            content
        );
        out.extend_from_slice(cont_obj.as_bytes());
    }

    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &off in &offsets[1..] {
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        offsets.len(),
        xref_pos
    );
    out.extend_from_slice(trailer.as_bytes());
    out
}

// =================================================================================================
// Architecture #1: PDF -> PNG/JPG via Built-In Windows 10/11 WinRT `Windows.Data.Pdf.PdfDocument`
// =================================================================================================

fn convert_pdf_to_images(src: &Path, out_dir: &Path, stem: &str, fmt: &str) -> Result<PathBuf, String> {
    let dest_folder = unique_output_path(out_dir, stem, "_pages", "");
    fs::create_dir_all(&dest_folder).map_err(|e| format!("Create folder failed: {}", e))?;
    let ps_src = ps_single_quote(&src.to_string_lossy());
    let ps_dst = ps_single_quote(&dest_folder.to_string_lossy());
    let ps_fmt = if fmt == "jpg" { "jpg" } else { "png" };
    let enc_guid = if fmt == "jpg" {
        "[Windows.Graphics.Imaging.BitmapEncoder]::JpegEncoderId"
    } else {
        "[Windows.Graphics.Imaging.BitmapEncoder]::PngEncoderId"
    };

    let script = format!(
        r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Data.Pdf.PdfDocument, Windows.Data.Pdf, ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Storage.Streams, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapEncoder, Windows.Graphics.Imaging, ContentType=WindowsRuntime]

$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
$asTaskAction  = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' }})[0]
function AwaitOp($op, $t) {{ $m = $asTaskGeneric.MakeGenericMethod($t); $task = $m.Invoke($null, @($op)); $task.Wait(); return $task.Result }}
function AwaitAct($act) {{ $task = $asTaskAction.Invoke($null, @($act)); $task.Wait() }}

$sf = AwaitOp ([Windows.Storage.StorageFile]::GetFileFromPathAsync({src})) ([Windows.Storage.StorageFile])
$pdf = AwaitOp ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($sf)) ([Windows.Data.Pdf.PdfDocument])
$count = [int]$pdf.PageCount
if ($count -lt 1) {{ throw 'PDF has no pages' }}
$maxPages = [Math]::Min($count, 50)
$outDir = {dst}
for ($i = 0; $i -lt $maxPages; $i++) {{
    $page = $pdf.GetPage([uint32]$i)
    $opts = New-Object Windows.Data.Pdf.PdfPageRenderOptions
    $opts.DestinationWidth = [uint32]([Math]::Min([Math]::Max($page.Size.Width * 2.0, 900), 2400))
    $opts.BitmapEncoderId = {enc}
    $mem = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
    AwaitAct ($page.RenderToStreamAsync($mem, $opts))
    $mem.Seek(0)
    $netStream = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($mem)
    $outFile = Join-Path $outDir ('page_' + ($i + 1).ToString('D3') + '.{ext}')
    $fs = [System.IO.File]::Create($outFile)
    $netStream.CopyTo($fs)
    $fs.Close()
    $netStream.Close()
    $mem.Dispose()
    $page.Dispose()
}}
"#,
        src = ps_src,
        dst = ps_dst,
        enc = enc_guid,
        ext = ps_fmt,
    );

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("PDF renderer error: {}", e))?;

    if !output.status.success() {
        let _ = fs::remove_dir_all(&dest_folder);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first_line = stderr.lines().next().unwrap_or("PDF render failed").trim();
        return Err(first_line.chars().take(72).collect());
    }

    // If it was a 1-page PDF, promote `page_001.ext` right to `<stem>.ext` for clean 1-file UX!
    let entries: Vec<PathBuf> = fs::read_dir(&dest_folder)
        .ok()
        .map(|rd| rd.filter_map(|e| e.ok().map(|x| x.path())).collect())
        .unwrap_or_default();
    if entries.len() == 1 {
        let single = unique_output_path(out_dir, stem, "", ps_fmt);
        if fs::rename(&entries[0], &single).is_ok() {
            let _ = fs::remove_dir_all(&dest_folder);
            return Ok(single);
        }
    }
    if entries.is_empty() {
        let _ = fs::remove_dir_all(&dest_folder);
        return Err("No pages rendered from PDF".into());
    }
    Ok(dest_folder)
}

/// Renders PDF pages to temp PNGs, then re-encodes as `(w, h, jpeg_bytes)` for pure-Rust PDF tools.
fn render_pdf_pages_as_jpegs(src: &Path, max_w: u32, quality: f32) -> Result<Vec<(u32, u32, Vec<u8>)>, String> {
    let tmp = std::env::temp_dir().join(format!(
        "autumndeck_pdf_tmp_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let _ = fs::create_dir_all(&tmp);
    let rendered = convert_pdf_to_images(src, &tmp, "pg", "png");
    let mut files: Vec<PathBuf> = match rendered {
        Ok(p) if p.is_file() => vec![p],
        Ok(dir) if dir.is_dir() => fs::read_dir(&dir)
            .ok()
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect())
            .unwrap_or_default(),
        Ok(_) => Vec::new(),
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    files.sort();
    let mut pages = Vec::new();
    for f in &files {
        if let Ok((w, h, bgra)) = decode_image_bgra_wic(f, Some(max_w)) {
            if let Ok(jpg) = encode_bgra_jpeg_quality(w, h, &bgra, quality) {
                pages.push((w, h, jpg));
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if pages.is_empty() {
        return Err("Failed to rasterize PDF pages".into());
    }
    Ok(pages)
}

/// Renders every PDF page via WinRT `PdfDocument` and runs built-in `Windows.Media.Ocr` -> `.txt`!
fn convert_pdf_to_ocr_txt(src: &Path, out_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    let tmp = std::env::temp_dir().join(format!("autumndeck_pdf_ocr_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::create_dir_all(&tmp);
    let rendered = convert_pdf_to_images(src, &tmp, "ocr_pg", "png");
    let mut files: Vec<PathBuf> = match rendered {
        Ok(p) if p.is_file() => vec![p],
        Ok(dir) if dir.is_dir() => fs::read_dir(&dir)
            .ok()
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect())
            .unwrap_or_default(),
        Ok(_) => Vec::new(),
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    files.sort();
    let mut all_text = String::new();
    for (idx, f) in files.iter().enumerate() {
        if let Ok((w, h, bgra)) = decode_image_bgra_wic(f, Some(2200)) {
            if let Some(txt) = crate::notch_pro::recognize_text_from_bgra(w, h, &bgra) {
                if !txt.trim().is_empty() {
                    if !all_text.is_empty() {
                        all_text.push_str("\n\n");
                    }
                    all_text.push_str(&format!("--- Page {} ---\n{}", idx + 1, txt.trim()));
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if all_text.is_empty() {
        return Err("No readable text detected by Windows OCR".into());
    }
    let out = unique_output_path(out_dir, stem, "_ocr", "txt");
    fs::write(&out, all_text).map_err(|e| format!("Write OCR TXT failed: {}", e))?;
    Ok(out)
}

fn split_pdf_pages(src: &Path, out_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    let pages = render_pdf_pages_as_jpegs(src, 2000, 0.88)?;
    let dest = unique_output_path(out_dir, stem, "_split", "");
    fs::create_dir_all(&dest).map_err(|e| format!("Create split folder failed: {}", e))?;
    for (idx, (w, h, jpg)) in pages.into_iter().enumerate() {
        let pdf = build_single_jpeg_pdf(w, h, &jpg);
        let p = dest.join(format!("{}_page_{:03}.pdf", stem, idx + 1));
        fs::write(&p, pdf).map_err(|e| format!("Write split page failed: {}", e))?;
    }
    Ok(dest)
}

fn rotate_pdf_90(src: &Path, out_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    let tmp = std::env::temp_dir().join(format!("autumndeck_pdf_rot_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::create_dir_all(&tmp);
    let rendered = convert_pdf_to_images(src, &tmp, "rot_pg", "png");
    let mut files: Vec<PathBuf> = match rendered {
        Ok(p) if p.is_file() => vec![p],
        Ok(dir) if dir.is_dir() => fs::read_dir(&dir)
            .ok()
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect())
            .unwrap_or_default(),
        Ok(_) => Vec::new(),
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    files.sort();
    let mut pages = Vec::new();
    for f in &files {
        if let Ok((w, h, bgra)) = decode_image_bgra_wic(f, Some(2000)) {
            let (rw, rh, rbgra) = rotate_bgra_90_cw(w, h, &bgra);
            if let Ok(jpg) = encode_bgra_jpeg_quality(rw, rh, &rbgra, 0.86) {
                pages.push((rw, rh, jpg));
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if pages.is_empty() {
        return Err("Failed to rotate PDF pages".into());
    }
    let out = unique_output_path(out_dir, stem, "_rot90", "pdf");
    fs::write(&out, build_multi_jpeg_pdf(&pages)).map_err(|e| format!("Save rotated PDF failed: {}", e))?;
    Ok(out)
}

fn compress_pdf_pages(src: &Path, out_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    let pages = render_pdf_pages_as_jpegs(src, 1150, 0.72)?;
    let out = unique_output_path(out_dir, stem, "_compact", "pdf");
    fs::write(&out, build_multi_jpeg_pdf(&pages)).map_err(|e| format!("Save compact PDF failed: {}", e))?;
    Ok(out)
}

// =================================================================================================
// Architecture #1: Pure-Rust Data & Markup Converters (CSV <-> JSON <-> TSV, MD/HTML/TXT -> PDF)
// =================================================================================================

pub fn parse_delimited(input: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut chars = input.trim_start_matches('\u{feff}').chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            in_quotes = true;
        } else if c == delim {
            row.push(std::mem::take(&mut cell));
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            if !(row.len() == 1 && row[0].is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else if c == '\n' {
            row.push(std::mem::take(&mut cell));
            if !(row.len() == 1 && row[0].is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

pub fn write_delimited(rows: &[Vec<String>], delim: char) -> String {
    let mut out = String::new();
    for (ri, r) in rows.iter().enumerate() {
        if ri > 0 {
            out.push('\n');
        }
        for (ci, c) in r.iter().enumerate() {
            if ci > 0 {
                out.push(delim);
            }
            let needs_q = c.contains(delim) || c.contains('"') || c.contains('\n') || c.contains('\r');
            if needs_q {
                out.push('"');
                for ch in c.chars() {
                    if ch == '"' {
                        out.push_str("\"\"");
                    } else {
                        out.push(ch);
                    }
                }
                out.push('"');
            } else {
                out.push_str(c);
            }
        }
    }
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn delimited_to_json(input: &str, delim: char) -> Result<String, String> {
    let rows = parse_delimited(input, delim);
    if rows.is_empty() {
        return Ok("[]\n".into());
    }
    let headers = &rows[0];
    let mut out = String::from("[\n");
    for (ri, r) in rows.iter().skip(1).enumerate() {
        if ri > 0 {
            out.push_str(",\n");
        }
        out.push_str("  {\n");
        for (ci, h) in headers.iter().enumerate() {
            if ci > 0 {
                out.push_str(",\n");
            }
            let key = if h.trim().is_empty() { format!("col_{}", ci + 1) } else { h.trim().to_string() };
            let val = r.get(ci).map(|s| s.as_str()).unwrap_or("");
            out.push_str("    ");
            out.push_str(&json_escape(&key));
            out.push_str(": ");
            out.push_str(&json_escape(val));
        }
        out.push_str("\n  }");
    }
    out.push_str("\n]\n");
    Ok(out)
}

/// Minimal pure-Rust flat JSON array-of-objects parser -> CSV/TSV (supports strings, numbers, bools, null).
pub fn json_array_to_delimited(input: &str, delim: char) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let skip_ws = |idx: &mut usize| {
        while *idx < bytes.len() && bytes[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
    };
    let parse_str = |idx: &mut usize| -> Result<String, String> {
        if *idx >= bytes.len() || bytes[*idx] != b'"' {
            return Err("Expected JSON string".into());
        }
        *idx += 1;
        let mut s = String::new();
        while *idx < bytes.len() {
            let b = bytes[*idx];
            *idx += 1;
            if b == b'"' {
                return Ok(s);
            } else if b == b'\\' && *idx < bytes.len() {
                let esc = bytes[*idx];
                *idx += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    _ => s.push(esc as char),
                }
            } else {
                s.push(b as char);
            }
        }
        Err("Unterminated JSON string".into())
    };
    let parse_val = |idx: &mut usize| -> Result<String, String> {
        skip_ws(idx);
        if *idx >= bytes.len() {
            return Err("Unexpected end of JSON".into());
        }
        if bytes[*idx] == b'"' {
            return parse_str(idx);
        }
        let start = *idx;
        let mut depth = 0i32;
        let mut in_s = false;
        while *idx < bytes.len() {
            let b = bytes[*idx];
            if in_s {
                if b == b'\\' {
                    *idx += 2;
                    continue;
                }
                if b == b'"' {
                    in_s = false;
                }
                *idx += 1;
                continue;
            }
            match b {
                b'"' => in_s = true,
                b'{' | b'[' => depth += 1,
                b'}' | b']' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                b',' if depth == 0 => break,
                _ => {}
            }
            *idx += 1;
        }
        Ok(input[start..*idx].trim().to_string())
    };

    skip_ws(&mut i);
    if i >= bytes.len() || bytes[i] != b'[' {
        return Err("JSON must start with an array `[ ... ]` of objects".into());
    }
    i += 1;

    let mut headers: Vec<String> = Vec::new();
    let mut records: Vec<Vec<(String, String)>> = Vec::new();
    loop {
        skip_ws(&mut i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b']' {
            break;
        }
        if bytes[i] == b',' {
            i += 1;
            continue;
        }
        if bytes[i] != b'{' {
            return Err("JSON array must contain `{ ... }` objects".into());
        }
        i += 1;
        let mut rec = Vec::new();
        loop {
            skip_ws(&mut i);
            if i >= bytes.len() {
                break;
            }
            if bytes[i] == b'}' {
                i += 1;
                break;
            }
            if bytes[i] == b',' {
                i += 1;
                continue;
            }
            let k = parse_str(&mut i)?;
            skip_ws(&mut i);
            if i >= bytes.len() || bytes[i] != b':' {
                return Err("Expected `:` after JSON key".into());
            }
            i += 1;
            let v = parse_val(&mut i)?;
            if !headers.contains(&k) {
                headers.push(k.clone());
            }
            rec.push((k, v));
        }
        records.push(rec);
    }

    let mut rows: Vec<Vec<String>> = Vec::with_capacity(records.len() + 1);
    rows.push(headers.clone());
    for rec in records {
        let mut r = vec![String::new(); headers.len()];
        for (k, v) in rec {
            if let Some(pos) = headers.iter().position(|h| h == &k) {
                r[pos] = v;
            }
        }
        rows.push(r);
    }
    Ok(write_delimited(&rows, delim))
}

fn pretty_print_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 64);
    let mut indent = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for ch in input.chars() {
        if in_str {
            out.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                out.push('"');
            }
            '{' | '[' => {
                out.push(ch);
                indent += 2;
                out.push('\n');
                for _ in 0..indent {
                    out.push(' ');
                }
            }
            '}' | ']' => {
                indent = indent.saturating_sub(2);
                out.push('\n');
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push(ch);
            }
            ',' => {
                out.push(',');
                out.push('\n');
                for _ in 0..indent {
                    out.push(' ');
                }
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out.push('\n');
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn markdown_to_styled_html(title: &str, md: &str) -> String {
    let mut body = String::new();
    let mut in_code = false;
    let mut in_ul = false;
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            if in_ul {
                body.push_str("</ul>\n");
                in_ul = false;
            }
            if in_code {
                body.push_str("</code></pre>\n");
                in_code = false;
            } else {
                body.push_str("<pre><code>");
                in_code = true;
            }
            continue;
        }
        if in_code {
            body.push_str(&html_escape(line));
            body.push('\n');
            continue;
        }
        let t = line.trim();
        if t.is_empty() {
            if in_ul {
                body.push_str("</ul>\n");
                in_ul = false;
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("### ") {
            if in_ul { body.push_str("</ul>\n"); in_ul = false; }
            body.push_str(&format!("<h3>{}</h3>\n", html_escape(rest)));
        } else if let Some(rest) = t.strip_prefix("## ") {
            if in_ul { body.push_str("</ul>\n"); in_ul = false; }
            body.push_str(&format!("<h2>{}</h2>\n", html_escape(rest)));
        } else if let Some(rest) = t.strip_prefix("# ") {
            if in_ul { body.push_str("</ul>\n"); in_ul = false; }
            body.push_str(&format!("<h1>{}</h1>\n", html_escape(rest)));
        } else if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            if !in_ul {
                body.push_str("<ul>\n");
                in_ul = true;
            }
            body.push_str(&format!("<li>{}</li>\n", html_escape(rest)));
        } else {
            if in_ul { body.push_str("</ul>\n"); in_ul = false; }
            body.push_str(&format!("<p>{}</p>\n", html_escape(t)));
        }
    }
    if in_ul {
        body.push_str("</ul>\n");
    }
    if in_code {
        body.push_str("</code></pre>\n");
    }
    format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{}</title><style>body{{font-family:-apple-system,Segoe UI,sans-serif;max-width:780px;margin:36px auto;padding:0 24px;line-height:1.65;color:#1a1d24}}h1,h2,h3{{color:#0f131a}}pre{{background:#f4f6f9;padding:14px;border-radius:8px;overflow:auto;font-family:Consolas,monospace;font-size:13px}}</style></head><body>{}</body></html>",
        html_escape(title),
        body
    )
}

fn plaintext_to_styled_html(title: &str, txt: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{}</title><style>body{{font-family:Consolas,monospace;font-size:12.5px;line-height:1.55;margin:28px;color:#14171d;white-space:pre-wrap;word-break:break-word}}</style></head><body>{}</body></html>",
        html_escape(title),
        html_escape(txt)
    )
}

fn table_to_styled_html(title: &str, rows: &[Vec<String>]) -> String {
    let mut tbl = String::from("<table>");
    for (ri, r) in rows.iter().enumerate() {
        tbl.push_str("<tr>");
        let tag = if ri == 0 { "th" } else { "td" };
        for c in r {
            tbl.push_str(&format!("<{0}>{1}</{0}>", tag, html_escape(c)));
        }
        tbl.push_str("</tr>");
    }
    tbl.push_str("</table>");
    format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{}</title><style>body{{font-family:Segoe UI,sans-serif;margin:24px;color:#14171d}}table{{border-collapse:collapse;width:100%;font-size:12px}}th,td{{border:1px solid #d5dbe4;padding:6px 8px;text-align:left}}th{{background:#eef2f7;font-weight:600}}</style></head><body><h2>{}</h2>{}</body></html>",
        html_escape(title),
        html_escape(title),
        tbl
    )
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
            out.push(' ');
        } else if !in_tag {
            out.push(ch);
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
}

fn print_html_to_pdf_edge(edge: &Path, html: &str, dst: &Path) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("autumndeck_conv_{}.html", std::process::id()));
    fs::write(&tmp, html).map_err(|e| format!("Temp HTML failed: {}", e))?;
    let res = print_file_to_pdf_edge(edge, &tmp, dst);
    let _ = fs::remove_file(&tmp);
    res
}

fn print_file_to_pdf_edge(edge: &Path, html_file: &Path, dst: &Path) -> Result<(), String> {
    let abs = fs::canonicalize(html_file).unwrap_or_else(|_| html_file.to_path_buf());
    let clean_path = abs.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    let url = format!("file:///{}", clean_path);
    let status = Command::new(edge)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-pdf-header-footer",
            &format!("--print-to-pdf={}", dst.to_string_lossy()),
            &url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Edge PDF print failed: {}", e))?;
    if !status.success() || !dst.exists() {
        return Err("Headless PDF export failed".into());
    }
    Ok(())
}

fn convert_svg_to_png_edge(edge: &Path, svg_file: &Path, dst: &Path) -> Result<(), String> {
    let svg_raw = fs::read_to_string(svg_file).map_err(|e| format!("Read SVG failed: {}", e))?;
    let html = format!(
        "<!doctype html><html><body style='margin:0;padding:16px;background:transparent;display:flex;align-items:center;justify-content:center;width:1024px;height:1024px;box-sizing:border-box'>{}</body></html>",
        svg_raw
    );
    let tmp = std::env::temp_dir().join(format!("autumndeck_svg_{}.html", std::process::id()));
    fs::write(&tmp, html).map_err(|e| format!("Temp SVG HTML failed: {}", e))?;
    let abs = fs::canonicalize(&tmp).unwrap_or_else(|_| tmp.clone());
    let clean_path = abs.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    let url = format!("file:///{}", clean_path);
    let status = Command::new(edge)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--window-size=1024,1024",
            "--default-background-color=00000000",
            &format!("--screenshot={}", dst.to_string_lossy()),
            &url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Edge SVG export failed: {}", e))?;
    let _ = fs::remove_file(&tmp);
    if !status.success() || !dst.exists() {
        return Err("SVG to PNG export failed".into());
    }
    Ok(())
}

// =================================================================================================
// Pure-Rust Developer & Subtitle Converters (JSON Minify, JSON<->YAML, JSON<->TOML, XML->JSON, SRT<->VTT)
// =================================================================================================

#[derive(Clone, Debug, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

fn parse_json_val(input: &str) -> Result<JsonVal, String> {
    let b = input.trim_start_matches('\u{feff}').as_bytes();
    let mut i = 0usize;
    fn skip_ws(b: &[u8], i: &mut usize) {
        while *i < b.len() && b[*i].is_ascii_whitespace() {
            *i += 1;
        }
    }
    fn parse_str(b: &[u8], i: &mut usize) -> Result<String, String> {
        if *i >= b.len() || b[*i] != b'"' {
            return Err("Expected JSON string".into());
        }
        *i += 1;
        let mut s = String::new();
        while *i < b.len() {
            let c = b[*i];
            *i += 1;
            if c == b'"' {
                return Ok(s);
            } else if c == b'\\' && *i < b.len() {
                let esc = b[*i];
                *i += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    b'u' if *i + 4 <= b.len() => {
                        if let Ok(hex) = std::str::from_utf8(&b[*i..*i + 4]) {
                            if let Ok(code) = u32::from_str_radix(hex, 16) {
                                if let Some(ch) = char::from_u32(code) {
                                    s.push(ch);
                                }
                            }
                        }
                        *i += 4;
                    }
                    other => s.push(other as char),
                }
            } else {
                // Preserve UTF-8 multi-byte sequences cleanly
                let start = *i - 1;
                let rest = &b[start..];
                if let Ok(st) = std::str::from_utf8(rest) {
                    if let Some(ch) = st.chars().next() {
                        s.push(ch);
                        *i = start + ch.len_utf8();
                        continue;
                    }
                }
                s.push(c as char);
            }
        }
        Err("Unterminated JSON string".into())
    }
    fn parse_any(b: &[u8], i: &mut usize, depth: usize) -> Result<JsonVal, String> {
        if depth > 64 {
            return Err("JSON nesting too deep".into());
        }
        skip_ws(b, i);
        if *i >= b.len() {
            return Err("Unexpected end of JSON".into());
        }
        match b[*i] {
            b'"' => Ok(JsonVal::Str(parse_str(b, i)?)),
            b'{' => {
                *i += 1;
                let mut pairs = Vec::new();
                loop {
                    skip_ws(b, i);
                    if *i >= b.len() {
                        return Err("Unterminated JSON object".into());
                    }
                    if b[*i] == b'}' {
                        *i += 1;
                        return Ok(JsonVal::Obj(pairs));
                    }
                    let k = parse_str(b, i)?;
                    skip_ws(b, i);
                    if *i >= b.len() || b[*i] != b':' {
                        return Err("Expected ':' in JSON object".into());
                    }
                    *i += 1;
                    let v = parse_any(b, i, depth + 1)?;
                    pairs.push((k, v));
                    skip_ws(b, i);
                    if *i < b.len() && b[*i] == b',' {
                        *i += 1;
                    }
                }
            }
            b'[' => {
                *i += 1;
                let mut items = Vec::new();
                loop {
                    skip_ws(b, i);
                    if *i >= b.len() {
                        return Err("Unterminated JSON array".into());
                    }
                    if b[*i] == b']' {
                        *i += 1;
                        return Ok(JsonVal::Arr(items));
                    }
                    items.push(parse_any(b, i, depth + 1)?);
                    skip_ws(b, i);
                    if *i < b.len() && b[*i] == b',' {
                        *i += 1;
                    }
                }
            }
            _ => {
                let start = *i;
                while *i < b.len() && !matches!(b[*i], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n') {
                    *i += 1;
                }
                let tok = std::str::from_utf8(&b[start..*i]).unwrap_or("").trim();
                match tok {
                    "null" => Ok(JsonVal::Null),
                    "true" => Ok(JsonVal::Bool(true)),
                    "false" => Ok(JsonVal::Bool(false)),
                    num if !num.is_empty() && num.parse::<f64>().is_ok() => Ok(JsonVal::Num(num.to_string())),
                    _ => Err(format!("Invalid JSON token '{}'", tok)),
                }
            }
        }
    }
    parse_any(b, &mut i, 0)
}

fn write_json_val(v: &JsonVal, out: &mut String, indent: usize, pretty: bool) {
    match v {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Num(n) => out.push_str(n),
        JsonVal::Str(s) => out.push_str(&json_escape(s)),
        JsonVal::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (idx, it) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    for _ in 0..(indent + 2) {
                        out.push(' ');
                    }
                }
                write_json_val(it, out, indent + 2, pretty);
            }
            if pretty {
                out.push('\n');
                for _ in 0..indent {
                    out.push(' ');
                }
            }
            out.push(']');
        }
        JsonVal::Obj(pairs) => {
            if pairs.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (idx, (k, val)) in pairs.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    for _ in 0..(indent + 2) {
                        out.push(' ');
                    }
                }
                out.push_str(&json_escape(k));
                out.push_str(if pretty { ": " } else { ":" });
                write_json_val(val, out, indent + 2, pretty);
            }
            if pretty {
                out.push('\n');
                for _ in 0..indent {
                    out.push(' ');
                }
            }
            out.push('}');
        }
    }
}

pub fn minify_json(input: &str) -> String {
    if let Ok(v) = parse_json_val(input) {
        let mut out = String::new();
        write_json_val(&v, &mut out, 0, false);
        return out;
    }
    let mut out = String::with_capacity(input.len());
    let mut in_s = false;
    let mut esc = false;
    for ch in input.chars() {
        if in_s {
            out.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_s = false;
            }
        } else if ch == '"' {
            in_s = true;
            out.push(ch);
        } else if !ch.is_ascii_whitespace() {
            out.push(ch);
        }
    }
    out
}

fn yaml_scalar(s: &str) -> String {
    let needs_q = s.is_empty()
        || s.contains(':')
        || s.contains('#')
        || s.contains('\n')
        || s.starts_with(' ')
        || s.ends_with(' ')
        || matches!(s, "true" | "false" | "null" | "yes" | "no")
        || s.parse::<f64>().is_ok();
    if needs_q {
        json_escape(s)
    } else {
        s.to_string()
    }
}

fn write_yaml_val(v: &JsonVal, out: &mut String, indent: usize) {
    match v {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Num(n) => out.push_str(n),
        JsonVal::Str(s) => out.push_str(&yaml_scalar(s)),
        JsonVal::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            for (idx, it) in items.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push_str("- ");
                match it {
                    JsonVal::Obj(ps) if !ps.is_empty() => {
                        for (pi, (k, pv)) in ps.iter().enumerate() {
                            if pi > 0 {
                                out.push('\n');
                                for _ in 0..(indent + 2) {
                                    out.push(' ');
                                }
                            }
                            out.push_str(&yaml_scalar(k));
                            out.push(':');
                            match pv {
                                JsonVal::Obj(m) if !m.is_empty() => {
                                    out.push('\n');
                                    write_yaml_val(pv, out, indent + 4);
                                }
                                JsonVal::Arr(a) if !a.is_empty() => {
                                    out.push('\n');
                                    write_yaml_val(pv, out, indent + 4);
                                }
                                _ => {
                                    out.push(' ');
                                    write_yaml_val(pv, out, indent + 4);
                                }
                            }
                        }
                    }
                    JsonVal::Arr(a) if !a.is_empty() => {
                        out.push('\n');
                        write_yaml_val(it, out, indent + 2);
                    }
                    _ => write_yaml_val(it, out, indent + 2),
                }
            }
        }
        JsonVal::Obj(pairs) => {
            if pairs.is_empty() {
                out.push_str("{}");
                return;
            }
            for (idx, (k, val)) in pairs.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push_str(&yaml_scalar(k));
                out.push(':');
                match val {
                    JsonVal::Obj(m) if !m.is_empty() => {
                        out.push('\n');
                        write_yaml_val(val, out, indent + 2);
                    }
                    JsonVal::Arr(a) if !a.is_empty() => {
                        out.push('\n');
                        write_yaml_val(val, out, indent + 2);
                    }
                    _ => {
                        out.push(' ');
                        write_yaml_val(val, out, indent + 2);
                    }
                }
            }
        }
    }
}

pub fn json_to_yaml(input: &str) -> Result<String, String> {
    let v = parse_json_val(input)?;
    let mut out = String::new();
    write_yaml_val(&v, &mut out, 0);
    out.push('\n');
    Ok(out)
}

fn toml_key(k: &str) -> String {
    if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        k.to_string()
    } else {
        json_escape(k)
    }
}

fn write_toml_inline(v: &JsonVal, out: &mut String) {
    match v {
        JsonVal::Null => out.push_str("\"\""),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Num(n) => out.push_str(n),
        JsonVal::Str(s) => out.push_str(&json_escape(s)),
        JsonVal::Arr(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_toml_inline(it, out);
            }
            out.push(']');
        }
        JsonVal::Obj(pairs) => {
            out.push_str("{ ");
            for (i, (k, val)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&toml_key(k));
                out.push_str(" = ");
                write_toml_inline(val, out);
            }
            out.push_str(" }");
        }
    }
}

fn write_toml_table(pairs: &[(String, JsonVal)], prefix: &str, out: &mut String) {
    for (k, v) in pairs {
        if !matches!(v, JsonVal::Obj(_)) {
            out.push_str(&toml_key(k));
            out.push_str(" = ");
            write_toml_inline(v, out);
            out.push('\n');
        }
    }
    for (k, v) in pairs {
        if let JsonVal::Obj(sub) = v {
            let sec = if prefix.is_empty() {
                toml_key(k)
            } else {
                format!("{}.{}", prefix, toml_key(k))
            };
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[{}]\n", sec));
            write_toml_table(sub, &sec, out);
        }
    }
}

pub fn json_to_toml(input: &str) -> Result<String, String> {
    let v = parse_json_val(input)?;
    let mut out = String::new();
    match v {
        JsonVal::Obj(pairs) => write_toml_table(&pairs, "", &mut out),
        other => {
            out.push_str("value = ");
            write_toml_inline(&other, &mut out);
            out.push('\n');
        }
    }
    Ok(out)
}

fn parse_simple_scalar(raw: &str) -> JsonVal {
    let t = raw.trim();
    if t.is_empty() || t == "null" || t == "~" {
        return JsonVal::Null;
    }
    if t == "true" {
        return JsonVal::Bool(true);
    }
    if t == "false" {
        return JsonVal::Bool(false);
    }
    if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        return JsonVal::Str(t[1..t.len() - 1].replace("\\\"", "\"").replace("\\n", "\n"));
    }
    if t.starts_with('[') && t.ends_with(']') {
        let inner = t[1..t.len() - 1].trim();
        if inner.is_empty() {
            return JsonVal::Arr(Vec::new());
        }
        return JsonVal::Arr(inner.split(',').map(parse_simple_scalar).collect());
    }
    if t.parse::<f64>().is_ok() {
        return JsonVal::Num(t.to_string());
    }
    JsonVal::Str(t.to_string())
}

pub fn yaml_to_json(input: &str) -> Result<String, String> {
    let lines: Vec<(usize, String)> = input
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" || trimmed == "..." {
                return None;
            }
            let ind = raw.bytes().take_while(|&b| b == b' ').count();
            Some((ind, trimmed.to_string()))
        })
        .collect();
    fn parse_block(lines: &[(usize, String)], idx: &mut usize, min_ind: usize) -> JsonVal {
        if *idx >= lines.len() {
            return JsonVal::Null;
        }
        let base_ind = lines[*idx].0;
        if lines[*idx].1.starts_with("- ") || lines[*idx].1 == "-" {
            let mut arr = Vec::new();
            while *idx < lines.len() && lines[*idx].0 == base_ind && (lines[*idx].1.starts_with("- ") || lines[*idx].1 == "-") {
                let rest = lines[*idx].1.strip_prefix("- ").unwrap_or("").trim().to_string();
                *idx += 1;
                if rest.is_empty() {
                    if *idx < lines.len() && lines[*idx].0 > base_ind {
                        arr.push(parse_block(lines, idx, base_ind + 1));
                    } else {
                        arr.push(JsonVal::Null);
                    }
                } else if let Some((k, v)) = rest.split_once(':') {
                    let mut pairs = Vec::new();
                    let kt = k.trim().trim_matches('"').trim_matches('\'').to_string();
                    let vt = v.trim();
                    if vt.is_empty() && *idx < lines.len() && lines[*idx].0 > base_ind {
                        pairs.push((kt, parse_block(lines, idx, base_ind + 1)));
                    } else {
                        pairs.push((kt, parse_simple_scalar(vt)));
                    }
                    while *idx < lines.len() && lines[*idx].0 > base_ind && !lines[*idx].1.starts_with("- ") {
                        if let Some((sk, sv)) = lines[*idx].1.split_once(':') {
                            let sk_s = sk.trim().trim_matches('"').trim_matches('\'').to_string();
                            let sv_s = sv.trim().to_string();
                            let sub_ind = lines[*idx].0;
                            *idx += 1;
                            if sv_s.is_empty() && *idx < lines.len() && lines[*idx].0 > sub_ind {
                                pairs.push((sk_s, parse_block(lines, idx, sub_ind + 1)));
                            } else {
                                pairs.push((sk_s, parse_simple_scalar(&sv_s)));
                            }
                        } else {
                            *idx += 1;
                        }
                    }
                    arr.push(JsonVal::Obj(pairs));
                } else {
                    arr.push(parse_simple_scalar(&rest));
                }
            }
            JsonVal::Arr(arr)
        } else {
            let mut pairs = Vec::new();
            while *idx < lines.len() && lines[*idx].0 >= min_ind && lines[*idx].0 == base_ind {
                if let Some((k, v)) = lines[*idx].1.split_once(':') {
                    let kt = k.trim().trim_matches('"').trim_matches('\'').to_string();
                    let vt = v.trim().to_string();
                    *idx += 1;
                    if vt.is_empty() && *idx < lines.len() && lines[*idx].0 > base_ind {
                        pairs.push((kt, parse_block(lines, idx, base_ind + 1)));
                    } else {
                        pairs.push((kt, parse_simple_scalar(&vt)));
                    }
                } else {
                    *idx += 1;
                }
            }
            JsonVal::Obj(pairs)
        }
    }
    let mut i = 0;
    let val = parse_block(&lines, &mut i, 0);
    let mut out = String::new();
    write_json_val(&val, &mut out, 0, true);
    out.push('\n');
    Ok(out)
}

pub fn toml_to_json(input: &str) -> Result<String, String> {
    let mut root: Vec<(String, JsonVal)> = Vec::new();
    let mut cur_sec: Vec<String> = Vec::new();
    fn insert_path(map: &mut Vec<(String, JsonVal)>, path: &[String], key: String, val: JsonVal) {
        if path.is_empty() {
            if let Some(p) = map.iter_mut().find(|(k, _)| k == &key) {
                p.1 = val;
            } else {
                map.push((key, val));
            }
            return;
        }
        let head = &path[0];
        if let Some((_, JsonVal::Obj(sub))) = map.iter_mut().find(|(k, _)| k == head) {
            insert_path(sub, &path[1..], key, val);
        } else {
            let mut sub = Vec::new();
            insert_path(&mut sub, &path[1..], key, val);
            map.push((head.clone(), JsonVal::Obj(sub)));
        }
    }
    for raw in input.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line.trim_matches(|c| c == '[' || c == ']').trim();
            cur_sec = sec
                .split('.')
                .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                .filter(|s| !s.is_empty())
                .collect();
        } else if let Some((k, v)) = line.split_once('=') {
            let kt = k.trim().trim_matches('"').trim_matches('\'').to_string();
            // Strip trailing inline comment outside quotes
            let mut clean_v = v.trim();
            if !clean_v.starts_with('"') && !clean_v.starts_with('\'') {
                if let Some(ci) = clean_v.find('#') {
                    clean_v = clean_v[..ci].trim();
                }
            }
            insert_path(&mut root, &cur_sec, kt, parse_simple_scalar(clean_v));
        }
    }
    let mut out = String::new();
    write_json_val(&JsonVal::Obj(root), &mut out, 0, true);
    out.push('\n');
    Ok(out)
}

pub fn xml_to_json(input: &str) -> Result<String, String> {
    let s = input.trim_start_matches('\u{feff}').trim();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    fn parse_elem(s: &str, b: &[u8], i: &mut usize, depth: usize) -> Option<(String, JsonVal)> {
        if depth > 48 {
            return None;
        }
        loop {
            while *i < b.len() && b[*i] != b'<' {
                *i += 1;
            }
            if *i >= b.len() {
                return None;
            }
            if s[*i..].starts_with("<!--") {
                if let Some(end) = s[*i + 4..].find("-->") {
                    *i += 4 + end + 3;
                    continue;
                }
                return None;
            }
            if s[*i..].starts_with("<?") {
                if let Some(end) = s[*i + 2..].find("?>") {
                    *i += 2 + end + 2;
                    continue;
                }
                return None;
            }
            if s[*i..].starts_with("</") {
                return None;
            }
            break;
        }
        *i += 1; // skip '<'
        let tag_start = *i;
        while *i < b.len() && !matches!(b[*i], b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n') {
            *i += 1;
        }
        let tag = s[tag_start..*i].to_string();
        let attr_start = *i;
        while *i < b.len() && b[*i] != b'>' {
            *i += 1;
        }
        let self_closing = *i > attr_start && b[*i - 1] == b'/';
        if *i < b.len() {
            *i += 1; // skip '>'
        }
        if self_closing {
            return Some((tag, JsonVal::Obj(Vec::new())));
        }
        let mut children: Vec<(String, JsonVal)> = Vec::new();
        let mut text_buf = String::new();
        while *i < b.len() {
            if s[*i..].starts_with("</") {
                if let Some(end) = s[*i..].find('>') {
                    *i += end + 1;
                }
                break;
            } else if b[*i] == b'<' {
                if let Some(ch) = parse_elem(s, b, i, depth + 1) {
                    children.push(ch);
                } else {
                    *i += 1;
                }
            } else {
                let start = *i;
                while *i < b.len() && b[*i] != b'<' {
                    *i += 1;
                }
                text_buf.push_str(&s[start..*i]);
            }
        }
        let txt = text_buf
            .trim()
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"");
        if children.is_empty() {
            return Some((tag, JsonVal::Str(txt)));
        }
        // Group repeated sibling tags into arrays cleanly
        let mut merged: Vec<(String, JsonVal)> = Vec::new();
        for (ck, cv) in children {
            if let Some((_, existing)) = merged.iter_mut().find(|(k, _)| k == &ck) {
                match existing {
                    JsonVal::Arr(arr) => arr.push(cv),
                    prev => {
                        let old = std::mem::replace(prev, JsonVal::Null);
                        *prev = JsonVal::Arr(vec![old, cv]);
                    }
                }
            } else {
                merged.push((ck, cv));
            }
        }
        if !txt.is_empty() {
            merged.push(("#text".to_string(), JsonVal::Str(txt)));
        }
        Some((tag, JsonVal::Obj(merged)))
    }
    let (root_k, root_v) = parse_elem(s, bytes, &mut i, 0).ok_or("Invalid XML structure")?;
    let mut out = String::new();
    write_json_val(&JsonVal::Obj(vec![(root_k, root_v)]), &mut out, 0, true);
    out.push('\n');
    Ok(out)
}

pub fn srt_to_vtt(input: &str) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for line in input.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.contains("-->") {
            out.push_str(&trimmed.replace(',', "."));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

pub fn vtt_to_srt(input: &str) -> String {
    let mut out = String::new();
    let mut cue_idx = 1u32;
    let mut in_cue = false;
    for raw in input.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if line.starts_with("WEBVTT") || line.starts_with("NOTE") || line.starts_with("STYLE") {
            continue;
        }
        if line.contains("-->") {
            if in_cue {
                out.push('\n');
            }
            out.push_str(&format!("{}\n", cue_idx));
            cue_idx += 1;
            let fixed = line
                .split("-->")
                .map(|part| {
                    let tok = part.trim().split_whitespace().next().unwrap_or("");
                    let mut p = tok.replace('.', ",");
                    if p.matches(':').count() == 1 {
                        p = format!("00:{}", p);
                    }
                    p
                })
                .collect::<Vec<_>>()
                .join(" --> ");
            out.push_str(&fixed);
            out.push('\n');
            in_cue = true;
        } else if line.is_empty() {
            if in_cue {
                out.push('\n');
                in_cue = false;
            }
        } else if in_cue {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub fn subtitles_to_plain_txt(input: &str) -> String {
    let mut out = String::new();
    for raw in input.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with("WEBVTT")
            || line.contains("-->")
            || line.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let cleaned = strip_html_tags(line);
        let t = cleaned.trim();
        if !t.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(t);
        }
    }
    out.push('\n');
    out
}

// =================================================================================================
// Architecture #2: Auto-Detected Microsoft Office COM, LibreOffice, and FFmpeg
// =================================================================================================

enum OfficeComKind {
    WordToPdf,
    WordToDocx,
    WordToTxt,
    WordToHtml,
    ExcelToPdf,
    ExcelToCsv,
    ExcelToXlsx,
    PptToPdf,
    PptToPptx,
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn convert_office_com(src: &Path, dst: &Path, mode: OfficeComKind) -> Result<(), String> {
    let s = ps_single_quote(&src.to_string_lossy());
    let d = ps_single_quote(&dst.to_string_lossy());
    let script = match mode {
        OfficeComKind::WordToPdf | OfficeComKind::WordToDocx | OfficeComKind::WordToTxt | OfficeComKind::WordToHtml => {
            let fmt_code = match mode {
                OfficeComKind::WordToPdf => 17,
                OfficeComKind::WordToDocx => 16,
                OfficeComKind::WordToTxt => 7,
                OfficeComKind::WordToHtml => 10,
                _ => 17,
            };
            format!(
                "$ErrorActionPreference='Stop'; $app=New-Object -ComObject Word.Application; $app.Visible=$false; $app.DisplayAlerts=0; try {{ $doc=$app.Documents.Open({s}, $false, $true); $doc.SaveAs2({d}, {fmt}); $doc.Close($false) }} finally {{ $app.Quit() }}",
                s = s, d = d, fmt = fmt_code
            )
        }
        OfficeComKind::ExcelToPdf => format!(
            "$ErrorActionPreference='Stop'; $app=New-Object -ComObject Excel.Application; $app.Visible=$false; $app.DisplayAlerts=$false; try {{ $wb=$app.Workbooks.Open({s}, $null, $true); $wb.ExportAsFixedFormat(0, {d}); $wb.Close($false) }} finally {{ $app.Quit() }}",
            s = s, d = d
        ),
        OfficeComKind::ExcelToCsv => format!(
            "$ErrorActionPreference='Stop'; $app=New-Object -ComObject Excel.Application; $app.Visible=$false; $app.DisplayAlerts=$false; try {{ $wb=$app.Workbooks.Open({s}, $null, $true); $wb.SaveAs({d}, 62); $wb.Close($false) }} finally {{ $app.Quit() }}",
            s = s, d = d
        ),
        OfficeComKind::ExcelToXlsx => format!(
            "$ErrorActionPreference='Stop'; $app=New-Object -ComObject Excel.Application; $app.Visible=$false; $app.DisplayAlerts=$false; try {{ $wb=$app.Workbooks.Open({s}, $null, $true); $wb.SaveAs({d}, 51); $wb.Close($false) }} finally {{ $app.Quit() }}",
            s = s, d = d
        ),
        OfficeComKind::PptToPdf => format!(
            "$ErrorActionPreference='Stop'; $app=New-Object -ComObject PowerPoint.Application; try {{ $pres=$app.Presentations.Open({s}, $true, $false, $false); $pres.SaveAs({d}, 32); $pres.Close() }} finally {{ $app.Quit() }}",
            s = s, d = d
        ),
        OfficeComKind::PptToPptx => format!(
            "$ErrorActionPreference='Stop'; $app=New-Object -ComObject PowerPoint.Application; try {{ $pres=$app.Presentations.Open({s}, $true, $false, $false); $pres.SaveAs({d}, 24); $pres.Close() }} finally {{ $app.Quit() }}",
            s = s, d = d
        ),
    };
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Office COM error: {}", e))?;
    if !output.status.success() || !dst.exists() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.lines().next().unwrap_or("Office conversion failed").trim();
        return Err(msg.chars().take(72).collect());
    }
    Ok(())
}

fn convert_libreoffice(
    soffice: &Path,
    src: &Path,
    out_dir: &Path,
    target_ext: &str,
    infilter: Option<&str>,
) -> Result<PathBuf, String> {
    let mut cmd = Command::new(soffice);
    cmd.arg("--headless");
    if let Some(f) = infilter {
        cmd.arg(format!("--infilter={}", f));
    }
    cmd.args(["--convert-to", target_ext, "--outdir"])
        .arg(out_dir)
        .arg(src)
        .creation_flags(CREATE_NO_WINDOW);
    let output = cmd.output().map_err(|e| format!("LibreOffice failed: {}", e))?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("converted");
    let expected = out_dir.join(format!("{}.{}", stem, target_ext));
    if !output.status.success() || !expected.exists() {
        return Err("LibreOffice conversion failed".into());
    }
    Ok(expected)
}

fn run_ffmpeg(ffmpeg: &Path, args: &[&str]) -> Result<(), String> {
    let output = Command::new(ffmpeg)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("FFmpeg launch failed: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("FFmpeg conversion failed")
            .trim();
        return Err(tail.chars().take(72).collect());
    }
    Ok(())
}

/// Probes media duration in seconds by parsing `Duration: HH:MM:SS.xx` from FFmpeg stderr.
fn probe_media_duration_secs(ffmpeg: &Path, src: &Path) -> Option<f64> {
    let output = Command::new(ffmpeg)
        .args(["-i", &src.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in stderr.lines() {
        if let Some(rest) = line.split("Duration:").nth(1) {
            let tok = rest.split(',').next()?.trim();
            let parts: Vec<&str> = tok.split(':').collect();
            if parts.len() == 3 {
                let h: f64 = parts[0].trim().parse().ok()?;
                let m: f64 = parts[1].trim().parse().ok()?;
                let s: f64 = parts[2].trim().parse().ok()?;
                return Some(h * 3600.0 + m * 60.0 + s);
            }
        }
    }
    None
}

// =================================================================================================
// Fast Capability & File Picker Helpers
// =================================================================================================

fn reg_hkcr_exists(subkey: &str) -> bool {
    let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    let ok = unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, PCWSTR(wide.as_ptr()), Some(0), KEY_READ, &mut hkey).is_ok() };
    if ok {
        unsafe { let _ = RegCloseKey(hkey); }
    }
    ok
}

fn find_on_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(exe_name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn find_msedge() -> Option<PathBuf> {
    let cands = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    for c in cands {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    find_on_path("msedge.exe")
}

fn find_libreoffice() -> Option<PathBuf> {
    for c in [
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
    ] {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    find_on_path("soffice.exe")
}

fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(app) = std::env::var("APPDATA") {
        let p = PathBuf::from(app).join("AutumnDeck").join("tools").join("ffmpeg").join("ffmpeg.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let link = PathBuf::from(&local).join("Microsoft").join("WinGet").join("Links").join("ffmpeg.exe");
        if link.is_file() {
            return Some(link);
        }
        // Also scan WinGet Packages directory in case PATH hasn't reloaded after 1-click install!
        let pkgs = PathBuf::from(&local).join("Microsoft").join("WinGet").join("Packages");
        if let Ok(rd) = fs::read_dir(&pkgs) {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("ffmpeg") {
                    if let Some(found) = find_file_recursive(&ent.path(), "ffmpeg.exe", 3) {
                        return Some(found);
                    }
                }
            }
        }
    }
    for c in [r"C:\ffmpeg\bin\ffmpeg.exe", r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"] {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    find_on_path("ffmpeg.exe")
}

fn find_file_recursive(dir: &Path, target: &str, depth: u8) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    for ent in fs::read_dir(dir).ok()?.flatten() {
        let p = ent.path();
        if p.is_file() {
            if p.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case(target)).unwrap_or(false) {
                return Some(p);
            }
        } else if p.is_dir() {
            if let Some(found) = find_file_recursive(&p, target, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn find_winget() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("Microsoft").join("WindowsApps").join("winget.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    find_on_path("winget.exe")
}

fn open_windows_files_picker() -> Option<Vec<PathBuf>> {
    let mut buf = vec![0u16; 16384];
    let filter: Vec<u16> = "All Files (*.*)\0*.*\0Images & SVG\0*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.tif;*.gif;*.ico;*.svg;*.heic;*.avif\0Documents & Dev\0*.pdf;*.docx;*.xlsx;*.pptx;*.csv;*.json;*.yaml;*.yml;*.toml;*.xml;*.srt;*.vtt;*.md;*.txt;*.html\0Video & Audio\0*.mp4;*.mkv;*.mov;*.webm;*.mp3;*.wav;*.m4a;*.flac\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Select file(s) to convert\0".encode_utf16().collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_ALLOWMULTISELECT,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0usize;
    while start < buf.len() {
        let end = buf[start..].iter().position(|&c| c == 0).map(|p| start + p).unwrap_or(buf.len());
        if end == start {
            break;
        }
        parts.push(String::from_utf16_lossy(&buf[start..end]));
        start = end + 1;
    }
    if parts.is_empty() {
        return None;
    }
    if parts.len() == 1 {
        return Some(vec![PathBuf::from(&parts[0])]);
    }
    let dir = PathBuf::from(&parts[0]);
    let out: Vec<PathBuf> = parts[1..].iter().map(|f| dir.join(f)).collect();
    if out.is_empty() { None } else { Some(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_targets_filter_and_tool_detection_work() {
        let caps_basic = ConverterCaps {
            msedge: Some(PathBuf::from("msedge.exe")),
            has_tar: true,
            has_word: false,
            has_excel: false,
            has_powerpoint: false,
            libreoffice: None,
            ffmpeg: None,
            has_winget: true,
        };
        let png_t = available_targets_for(Path::new("photo.png"), &caps_basic);
        assert!(png_t.iter().any(|t| t.kind == ConvertKind::ImgJpg && t.needs_tool.is_none()));
        assert!(png_t.iter().any(|t| t.kind == ConvertKind::ImgPdf && t.needs_tool.is_none()));
        assert!(png_t.iter().any(|t| t.kind == ConvertKind::ImgIco && t.needs_tool.is_none()));
        assert!(!png_t.iter().any(|t| t.kind == ConvertKind::ImgPng), "PNG must not offer PNG->PNG");
        assert!(png_t.iter().any(|t| t.kind == ConvertKind::ImgWebp && t.needs_tool == Some(MissingTool::Ffmpeg)));

        let vid_t = available_targets_for(Path::new("clip.mp4"), &caps_basic);
        assert!(vid_t.iter().any(|t| t.kind == ConvertKind::VidCompressMp4 && t.needs_tool == Some(MissingTool::Ffmpeg)));
        assert!(vid_t.iter().any(|t| t.kind == ConvertKind::MediaToMp3 && t.needs_tool == Some(MissingTool::Ffmpeg)));
    }

    #[test]
    fn convert_wic_images_ico_pdf_and_data_roundtrip_real_files() {
        let tmp_dir = std::env::temp_dir().join(format!("autumndeck_conv_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);

        // 1. Create a real 32x32 RGBA PNG via WIC
        let mut bgra = vec![0u8; 32 * 32 * 4];
        for y in 0..32usize {
            for x in 0..32usize {
                let off = (y * 32 + x) * 4;
                bgra[off] = (x * 8) as u8;
                bgra[off + 1] = (y * 8) as u8;
                bgra[off + 2] = 220;
                bgra[off + 3] = 255;
            }
        }
        let png_bytes = encode_bgra_wic(32, 32, &bgra, GUID_ContainerFormatPng, false).expect("encode png");
        assert_eq!(&png_bytes[..4], b"\x89PNG");
        let src_png = tmp_dir.join("sample.png");
        fs::write(&src_png, &png_bytes).unwrap();

        // 2. PNG -> JPG (real JPEG magic bytes FF D8 FF)
        let dst_jpg = tmp_dir.join("sample.jpg");
        convert_image_wic(&src_png, &dst_jpg, GUID_ContainerFormatJpeg, true).expect("png->jpg");
        let jpg_b = fs::read(&dst_jpg).unwrap();
        assert_eq!(&jpg_b[..2], &[0xFF, 0xD8]);

        // 3. PNG -> ICO (real ICO header 00 00 01 00 01 00 + embedded PNG!)
        let dst_ico = tmp_dir.join("sample.ico");
        convert_image_to_ico(&src_png, &dst_ico).expect("png->ico");
        let ico_b = fs::read(&dst_ico).unwrap();
        assert_eq!(&ico_b[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(&ico_b[22..26], b"\x89PNG");

        // 4. PNG -> PDF (real %PDF-1.4 header + /DCTDecode + %%EOF!)
        let dst_pdf = tmp_dir.join("sample.pdf");
        convert_image_to_pdf(&src_png, &dst_pdf).expect("png->pdf");
        let pdf_b = fs::read(&dst_pdf).unwrap();
        assert!(pdf_b.starts_with(b"%PDF-1.4"));
        assert!(pdf_b.ends_with(b"%%EOF\n"));

        // 5. CSV <-> JSON <-> TSV pure-Rust roundtrip
        let csv_in = "name,role,score\n\"Ada, Lovelace\",Engineer,99\nAlan,Mathematician,98\n";
        let json_out = delimited_to_json(csv_in, ',').expect("csv->json");
        assert!(json_out.contains("Ada, Lovelace") && json_out.contains("\"score\": \"99\""));
        let csv_back = json_array_to_delimited(&json_out, ',').expect("json->csv");
        let rows_back = parse_delimited(&csv_back, ',');
        assert_eq!(rows_back.len(), 3);
        assert_eq!(rows_back[1][0], "Ada, Lovelace");
        assert_eq!(rows_back[2][2], "98");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn convert_v229_new_formats_and_batch_work() {
        let tmp_dir = std::env::temp_dir().join(format!("autumndeck_conv_v229_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);

        // 1. Multi-size App ICO (4 sizes: 16, 32, 48, 256) + Web JPG quality + Multi-Page PDF!
        let mut bgra = vec![0u8; 64 * 48 * 4];
        for y in 0..48usize {
            for x in 0..64usize {
                let off = (y * 64 + x) * 4;
                bgra[off] = (x * 4) as u8;
                bgra[off + 1] = (y * 5) as u8;
                bgra[off + 2] = 210;
                bgra[off + 3] = 255;
            }
        }
        let png_bytes = encode_bgra_wic(64, 48, &bgra, GUID_ContainerFormatPng, false).unwrap();
        let img1 = tmp_dir.join("a.png");
        let img2 = tmp_dir.join("b.png");
        fs::write(&img1, &png_bytes).unwrap();
        fs::write(&img2, &png_bytes).unwrap();

        let ico_dst = tmp_dir.join("multi.ico");
        convert_image_to_multi_ico(&img1, &ico_dst).unwrap();
        let ico_b = fs::read(&ico_dst).unwrap();
        assert_eq!(&ico_b[..6], &[0, 0, 1, 0, 4, 0], "Multi-ICO must contain 4 entries");

        let jpg_q = encode_bgra_jpeg_quality(64, 48, &bgra, 0.72).unwrap();
        assert_eq!(&jpg_q[..2], &[0xFF, 0xD8]);

        let multi_pdf = build_multi_jpeg_pdf(&[(64, 48, jpg_q.clone()), (64, 48, jpg_q)]);
        let pdf_s = String::from_utf8_lossy(&multi_pdf);
        assert!(pdf_s.contains("/Count 2"));
        assert!(pdf_s.contains("%%EOF"));

        // 2. Base64
        assert_eq!(encode_base64(b"AutumnDeck"), "QXV0dW1uRGVjaw==");

        // 3. JSON Minify + JSON <-> YAML + JSON <-> TOML + XML -> JSON
        let j = "{\n  \"app\": \"AutumnDeck\",\n  \"ver\": 2.29,\n  \"ok\": true,\n  \"tags\": [\"notch\", \"dock\"]\n}";
        let min = minify_json(j);
        assert!(!min.contains('\n') && min.contains("\"app\":\"AutumnDeck\""));
        let yaml = json_to_yaml(j).unwrap();
        assert!(yaml.contains("app: AutumnDeck") && yaml.contains("- notch"));
        let y_back = yaml_to_json(&yaml).unwrap();
        assert!(y_back.contains("\"app\": \"AutumnDeck\"") && y_back.contains("\"notch\""));

        let toml = json_to_toml("{\"app\":\"AutumnDeck\",\"net\":{\"port\":47831}}").unwrap();
        assert!(toml.contains("[net]") && toml.contains("port = 47831"));
        let t_back = toml_to_json(&toml).unwrap();
        assert!(t_back.contains("47831"));

        let x_json = xml_to_json("<skin><name>Nixie</name><item>1</item><item>2</item></skin>").unwrap();
        assert!(x_json.contains("\"name\": \"Nixie\"") && x_json.contains("["));

        // 4. Subtitles SRT <-> VTT -> Plain TXT
        let srt = "1\n00:00:01,500 --> 00:00:03,000\nHello <i>world</i>\n\n2\n00:00:04,000 --> 00:00:05,250\nSecond line\n";
        let vtt = srt_to_vtt(srt);
        assert!(vtt.starts_with("WEBVTT") && vtt.contains("00:00:01.500 --> 00:00:03.000"));
        let srt_back = vtt_to_srt(&vtt);
        assert!(srt_back.contains("00:00:01,500 --> 00:00:03,000"));
        let txt = subtitles_to_plain_txt(srt);
        assert!(txt.contains("Hello") && txt.contains("Second line") && !txt.contains("-->"));

        // 5. Batch targets discovery
        let caps = ConverterCaps {
            msedge: Some(PathBuf::from("msedge.exe")),
            has_tar: true,
            has_word: false,
            has_excel: false,
            has_powerpoint: false,
            libreoffice: None,
            ffmpeg: None,
            has_winget: true,
        };
        let batch_t = available_targets_for_batch(&[img1, img2], &caps);
        assert!(batch_t.iter().any(|t| t.kind == ConvertKind::BatchImagesToPdf));
        assert!(batch_t.iter().any(|t| t.kind == ConvertKind::BatchArchiveZip));

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
