//! Pure-Rust Zero-Crate Power Utilities for AutumnDeck Dynamic Notch (100% Free).
//!
//! Includes:
//! - ISO/IEC 18004 Byte-Mode QR Code Matrix Encoder (v1..v4, Error Correction L, real GF(256)
//!   Reed-Solomon + BCH format info + mask scoring) for Wi-Fi Phone-to-PC Drop.
//! - Local LAN HTTP Phone-Drop server (`TcpListener`) receiving phone photos/files/notes straight
//!   into `%TEMP%\AutumnDeckNotchDrop\` and pushing them live to the Notch Drop Shelf.
//! - Inline Quick Calculator & Unit Converter (`eval_quick_calc`).
//! - Screen Pixel Eyedropper Sampler (`sample_screen_pixel`), Snip Launcher (`ms-screenclip:`),
//!   Clipboard Image Saver (`CF_DIB` -> `.bmp`), and Real Shell / WIC File Thumbnail Loader.

use std::ffi::c_void;
use std::io::{BufWriter, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, Once};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HGLOBAL, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1DCRenderTarget, D2D1_BITMAP_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect,
    GetDC, GetDIBits, GetObjectW, GetPixel, InvalidateRect, ReleaseDC, RoundRect, SelectObject,
    SetBkMode, SetTextColor, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    DT_CENTER, DT_SINGLELINE, DT_VCENTER, HBITMAP, HGDIOBJ, PAINTSTRUCT, PS_SOLID, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, LoadCursorW, PostQuitMessage, RegisterClassExW, SetCursor,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage, GWLP_USERDATA,
    IDC_CROSS, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOWNORMAL, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};

// =================================================================================================
// 1. Pure-Rust ISO/IEC 18004 QR Code Matrix Encoder (Byte Mode, EC Level L, Versions 1..4)
// =================================================================================================

#[derive(Clone, Debug)]
pub struct QrMatrix {
    pub size: usize,
    modules: Vec<bool>,
}

impl QrMatrix {
    pub fn get(&self, x: usize, y: usize) -> bool {
        if x < self.size && y < self.size {
            self.modules[y * self.size + x]
        } else {
            false
        }
    }

    pub fn encode_bytes(data: &[u8]) -> Option<Self> {
        // Version 1..4 capacities for Byte mode, EC Level L:
        // (version, size, total_codewords, ec_codewords, alignment_center)
        const VERSIONS: [(usize, usize, usize, usize, Option<usize>); 4] = [
            (1, 21, 26, 7, None),
            (2, 25, 44, 10, Some(18)),
            (3, 29, 70, 15, Some(22)),
            (4, 33, 100, 20, Some(26)),
        ];
        // Data capacity in bytes = (total - ec) - 2 (mode 4b + len 8b + term 4b)
        let &(ver, size, total_cw, ec_cw, align_c) = VERSIONS
            .iter()
            .find(|&&(_, _, tot, ec, _)| data.len() + 2 <= (tot - ec))?;
        let data_cw = total_cw - ec_cw;
        let _ = ver;

        // 1. Build data bit stream: Mode 0100 (Byte), 8-bit length, payload bytes, terminator, pad
        let mut bits = Vec::with_capacity(data_cw * 8);
        push_bits(&mut bits, 0b0100, 4);
        push_bits(&mut bits, data.len() as u32, 8);
        for &b in data {
            push_bits(&mut bits, b as u32, 8);
        }
        let max_bits = data_cw * 8;
        let term = (max_bits - bits.len()).min(4);
        push_bits(&mut bits, 0, term);
        while bits.len() % 8 != 0 {
            bits.push(false);
        }
        let mut codewords = Vec::with_capacity(total_cw);
        for chunk in bits.chunks_exact(8) {
            let mut v = 0u8;
            for &bit in chunk {
                v = (v << 1) | (bit as u8);
            }
            codewords.push(v);
        }
        let pad_bytes = [0xECu8, 0x11u8];
        let mut pad_i = 0;
        while codewords.len() < data_cw {
            codewords.push(pad_bytes[pad_i % 2]);
            pad_i += 1;
        }

        // 2. Append Reed-Solomon EC codewords over GF(256) (poly 0x11D)
        let ec = rs_compute_ec(&codewords, ec_cw);
        codewords.extend_from_slice(&ec);

        // 3. Place function patterns into grid
        let mut mods = vec![false; size * size];
        let mut is_func = vec![false; size * size];
        place_finder(&mut mods, &mut is_func, size, 0, 0);
        place_finder(&mut mods, &mut is_func, size, size - 7, 0);
        place_finder(&mut mods, &mut is_func, size, 0, size - 7);

        // Timing patterns
        for i in 8..(size - 8) {
            let dark = i % 2 == 0;
            set_func(&mut mods, &mut is_func, size, i, 6, dark);
            set_func(&mut mods, &mut is_func, size, 6, i, dark);
        }

        // Alignment pattern (Versions 2..4)
        if let Some(ac) = align_c {
            for dy in -2isize..=2 {
                for dx in -2isize..=2 {
                    let dark = dx.abs().max(dy.abs()) != 1;
                    set_func(
                        &mut mods,
                        &mut is_func,
                        size,
                        (ac as isize + dx) as usize,
                        (ac as isize + dy) as usize,
                        dark,
                    );
                }
            }
        }

        // Dark module & reserve format info strips
        set_func(&mut mods, &mut is_func, size, 8, size - 8, true);
        for i in 0..9 {
            if i != 6 {
                is_func[8 * size + i] = true;
                is_func[i * size + 8] = true;
            }
        }
        for i in 0..8 {
            is_func[8 * size + (size - 1 - i)] = true;
            is_func[(size - 1 - i) * size + 8] = true;
        }

        // 4. Zig-zag place all codeword bits
        let mut bit_idx = 0usize;
        let total_bits = codewords.len() * 8;
        let mut col = size as isize - 1;
        let mut upward = true;
        while col >= 1 {
            if col == 6 {
                col -= 1;
            }
            for step in 0..size {
                let row = if upward { size - 1 - step } else { step };
                for dc in 0..2 {
                    let x = (col - dc) as usize;
                    let idx = row * size + x;
                    if !is_func[idx] {
                        let bit = if bit_idx < total_bits {
                            let cw = codewords[bit_idx / 8];
                            ((cw >> (7 - (bit_idx % 8))) & 1) != 0
                        } else {
                            false
                        };
                        mods[idx] = bit;
                        bit_idx += 1;
                    }
                }
            }
            upward = !upward;
            col -= 2;
        }

        // 5. Evaluate masks 0..8 and pick lowest penalty mask
        let mut best_mods = mods.clone();
        let mut best_pen = u32::MAX;
        for mask in 0u8..8 {
            let mut cand = mods.clone();
            for y in 0..size {
                for x in 0..size {
                    let idx = y * size + x;
                    if !is_func[idx] && qr_mask_cond(mask, x, y) {
                        cand[idx] = !cand[idx];
                    }
                }
            }
            // Write 15-bit format info for EC level L (01) + 3-bit mask
            let fmt = qr_format_bits(0b01, mask);
            apply_format_bits(&mut cand, size, fmt);
            let pen = qr_penalty(&cand, size);
            if pen < best_pen {
                best_pen = pen;
                best_mods = cand;
            }
        }

        Some(Self {
            size,
            modules: best_mods,
        })
    }
}

fn push_bits(out: &mut Vec<bool>, val: u32, count: usize) {
    for i in (0..count).rev() {
        out.push(((val >> i) & 1) != 0);
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    res
}

fn rs_generator(deg: usize) -> Vec<u8> {
    let mut g = vec![1u8];
    let mut root = 1u8;
    for _ in 0..deg {
        let mut next = vec![0u8; g.len() + 1];
        for (i, &c) in g.iter().enumerate() {
            next[i] ^= c;
            next[i + 1] ^= gf_mul(c, root);
        }
        g = next;
        root = gf_mul(root, 2);
    }
    g
}

fn rs_compute_ec(data: &[u8], deg: usize) -> Vec<u8> {
    let gen = rs_generator(deg);
    let mut rem = vec![0u8; deg];
    for &b in data {
        let factor = b ^ rem[0];
        rem.remove(0);
        rem.push(0);
        for i in 0..deg {
            rem[i] ^= gf_mul(gen[i + 1], factor);
        }
    }
    rem
}

fn set_func(mods: &mut [bool], is_func: &mut [bool], size: usize, x: usize, y: usize, dark: bool) {
    if x < size && y < size {
        let idx = y * size + x;
        mods[idx] = dark;
        is_func[idx] = true;
    }
}

fn place_finder(mods: &mut [bool], is_func: &mut [bool], size: usize, x0: usize, y0: usize) {
    for dy in -1isize..=7 {
        for dx in -1isize..=7 {
            let x = x0 as isize + dx;
            let y = y0 as isize + dy;
            if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                let dark = if (0..=6).contains(&dx) && (0..=6).contains(&dy) {
                    let dist = (dx - 3).abs().max((dy - 3).abs());
                    dist != 2
                } else {
                    false
                };
                set_func(mods, is_func, size, x as usize, y as usize, dark);
            }
        }
    }
}

fn qr_mask_cond(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => ((y / 2) + (x / 3)) % 2 == 0,
        5 => ((x * y) % 2) + ((x * y) % 3) == 0,
        6 => (((x * y) % 2) + ((x * y) % 3)) % 2 == 0,
        _ => (((x + y) % 2) + ((x * y) % 3)) % 2 == 0,
    }
}

fn qr_format_bits(ec_bits: u16, mask: u8) -> u16 {
    let data = ((ec_bits & 0b11) << 3) | ((mask as u16) & 0b111);
    let mut rem = data << 10;
    for i in (0..5).rev() {
        if (rem >> (i + 10)) & 1 != 0 {
            rem ^= 0x537 << i;
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

fn apply_format_bits(mods: &mut [bool], size: usize, fmt: u16) {
    let bit = |i: usize| -> bool { ((fmt >> i) & 1) != 0 };
    // Top-left around finder
    let coords1 = [
        (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
        (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    ];
    for (i, &(x, y)) in coords1.iter().enumerate() {
        mods[y * size + x] = bit(i);
    }
    // Split along bottom-left and top-right
    for i in 0..7 {
        mods[(size - 1 - i) * size + 8] = bit(14 - i);
    }
    for i in 0..8 {
        mods[8 * size + (size - 8 + i)] = bit(7 - i);
    }
}

fn qr_penalty(mods: &[bool], size: usize) -> u32 {
    let mut pen = 0u32;
    // Rule 1: adjacent runs in rows & cols
    for y in 0..size {
        let mut run = 1u32;
        for x in 1..size {
            if mods[y * size + x] == mods[y * size + x - 1] {
                run += 1;
            } else {
                if run >= 5 {
                    pen += run - 2;
                }
                run = 1;
            }
        }
        if run >= 5 {
            pen += run - 2;
        }
    }
    for x in 0..size {
        let mut run = 1u32;
        for y in 1..size {
            if mods[y * size + x] == mods[(y - 1) * size + x] {
                run += 1;
            } else {
                if run >= 5 {
                    pen += run - 2;
                }
                run = 1;
            }
        }
        if run >= 5 {
            pen += run - 2;
        }
    }
    // Rule 2: 2x2 solid blocks
    for y in 0..(size - 1) {
        for x in 0..(size - 1) {
            let v = mods[y * size + x];
            if mods[y * size + x + 1] == v
                && mods[(y + 1) * size + x] == v
                && mods[(y + 1) * size + x + 1] == v
            {
                pen += 3;
            }
        }
    }
    pen
}

// =================================================================================================
// 2. Local LAN Wi-Fi Phone-to-PC Drop Server (Zero External Apps / Zero Accounts!)
// =================================================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneRemoteCmd {
    PlayPause,
    Next,
    Prev,
    VolDelta(i8),
    MuteToggle,
    LockPc,
    MouseMove(i32, i32),
    MouseClick(bool),
    MouseScroll(i32),
}

#[derive(Clone, Debug)]
pub enum PhoneDropEvent {
    FileReceived(String),
    TextReceived(String),
    Remote(PhoneRemoteCmd),
}

#[derive(Clone, Debug)]
pub struct SharedShelfFile {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

pub struct PhoneDropServer {
    pub url: String,
    pub qr: QrMatrix,
    pub save_dir: PathBuf,
    shared_files: Arc<Mutex<Vec<SharedShelfFile>>>,
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<PhoneDropEvent>,
    handle: Option<JoinHandle<()>>,
}

impl PhoneDropServer {
    pub fn start() -> Option<Self> {
        let listener = TcpListener::bind("0.0.0.0:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        listener.set_nonblocking(true).ok()?;

        let lan_ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".to_string());
        let url = format!("http://{}:{}/", lan_ip, port);
        let qr = QrMatrix::encode_bytes(url.as_bytes())?;
        let save_dir = phone_drop_save_dir();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let shared_files = Arc::new(Mutex::new(Vec::<SharedShelfFile>::new()));
        let shared_bg = Arc::clone(&shared_files);
        let save_bg = save_dir.clone();
        let (tx, rx) = mpsc::channel();

        let handle = thread::Builder::new()
            .name("autumn-phone-drop".to_string())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let tx_c = tx.clone();
                            let sh_c = Arc::clone(&shared_bg);
                            let dir_c = save_bg.clone();
                            let _ = thread::Builder::new()
                                .name("autumn-drop-conn".to_string())
                                .spawn(move || handle_phone_http(stream, tx_c, sh_c, &dir_c));
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            })
            .ok()?;

        Some(Self {
            url,
            qr,
            save_dir,
            shared_files,
            stop,
            rx,
            handle: Some(handle),
        })
    }

    pub fn set_shared_files(&self, files: Vec<SharedShelfFile>) {
        if let Ok(mut g) = self.shared_files.lock() {
            *g = files;
        }
    }

    pub fn shared_file_count(&self) -> usize {
        self.shared_files.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn poll_events(&self) -> Vec<PhoneDropEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn stop(&mut self) {
        // Non-blocking stop: never call JoinHandle::join() on the UI thread!
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.handle.take();
    }
}

impl Drop for PhoneDropServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn is_rfc1918_lan(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    (o[0] == 192 && o[1] == 168)
        || o[0] == 10
        || (o[0] == 172 && (16..=31).contains(&o[1]))
}

fn probe_udp_ipv4(target: &str) -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect(target).ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4)
            if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() =>
        {
            Some(v4)
        }
        _ => None,
    }
}

fn detect_local_ipv4() -> Option<String> {
    // 1. Prefer the active internet-facing Wi-Fi/Ethernet RFC1918 LAN IP (skipping CGNAT/VPN 100.64.x.x).
    let primary = probe_udp_ipv4("1.1.1.1:80");
    if let Some(ip) = primary {
        if is_rfc1918_lan(ip) {
            return Some(ip.to_string());
        }
    }
    // 2. Offline Wi-Fi / Mobile Hotspot / VPN-active fallback: probe common local router & Windows Hotspot subnets.
    for probe in [
        "192.168.1.1:80",
        "192.168.0.1:80",
        "192.168.137.1:80",
        "10.0.0.1:80",
        "172.16.0.1:80",
    ] {
        if let Some(ip) = probe_udp_ipv4(probe) {
            if is_rfc1918_lan(ip) {
                return Some(ip.to_string());
            }
        }
    }
    primary.map(|ip| ip.to_string())
}

const PHONE_DROP_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AutumnDeck Wi-Fi Share</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#0b0e16;color:#f5f7ff;font-family:-apple-system,Segoe UI,Roboto,sans-serif;display:flex;min-height:100vh;align-items:center;justify-content:center;padding:16px}
.card{width:100%;max-width:440px;background:#151a27;border:1px solid rgba(245,166,66,.32);border-radius:20px;padding:20px;box-shadow:0 20px 50px rgba(0,0,0,.55)}
h1{margin:0 0 4px;font-size:19px;color:#f5a642;letter-spacing:-.2px}
.sub{margin:0 0 14px;color:#99a5bf;font-size:12.5px}
.sec{margin-top:14px;padding-top:12px;border-top:1px solid rgba(255,255,255,.08)}
.lbl{font-size:11.5px;font-weight:700;text-transform:uppercase;letter-spacing:.6px;color:#8c98b3;margin-bottom:8px;display:flex;justify-content:space-between;align-items:center}
.btn{width:100%;padding:13px;border:0;border-radius:12px;background:#f5a642;color:#111;font-weight:700;font-size:14.5px;cursor:pointer;margin-top:10px}
.btn:disabled{opacity:.55;cursor:default}
.btn2{background:#5ecbff;color:#08121c}
input[type=file]{width:100%;padding:13px;border:1px dashed rgba(245,166,66,.5);border-radius:12px;background:#0e121c;color:#f5f7ff;font-size:13px}
textarea{width:100%;padding:11px;border-radius:12px;border:1px solid #2a3248;background:#0e121c;color:#f5f7ff;min-height:60px;font-size:14px;resize:vertical}
.prog{height:8px;background:#0c101a;border-radius:99px;overflow:hidden;margin-top:12px;display:none;border:1px solid rgba(255,255,255,.08)}
.bar{height:100%;width:0%;background:linear-gradient(90deg,#f5a642,#6be5a4);transition:width .08s linear}
#st{margin-top:10px;font-size:12.5px;color:#72e8a4;min-height:18px;word-break:break-word}
#st.err{color:#ff7b7b}
.flist{display:flex;flex-direction:column;gap:7px}
.frow{display:flex;align-items:center;justify-content:space-between;gap:10px;background:#0f1420;border:1px solid rgba(255,255,255,.08);border-radius:11px;padding:9px 11px}
.fname{font-size:13px;color:#eef2ff;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1}
.fsize{font-size:11px;color:#8e9bb6;white-space:nowrap}
.dl{padding:6px 11px;border-radius:8px;background:#222c42;color:#7dd8ff;text-decoration:none;font-size:12px;font-weight:700;white-space:nowrap}
.rf{background:none;border:1px solid rgba(255,255,255,.14);color:#b7c2da;border-radius:7px;padding:3px 8px;font-size:11px;cursor:pointer}
.empty{font-size:12px;color:#78849e;padding:6px 0}
.tabs{display:flex;gap:6px;margin-bottom:14px;background:#0e121c;padding:4px;border-radius:12px;border:1px solid rgba(255,255,255,.08)}
.tab{flex:1;padding:9px;border:0;border-radius:9px;background:transparent;color:#99a5bf;font-weight:700;font-size:13px;cursor:pointer}
.tab.on{background:#f5a642;color:#111}
.rgrid{display:grid;grid-template-columns:repeat(3,1fr);gap:8px;margin-top:8px}
.rbtn{padding:14px 8px;border:1px solid rgba(255,255,255,.10);border-radius:12px;background:#0f1420;color:#eef2ff;font-weight:700;font-size:14px;cursor:pointer}
.rbtn:active{background:#f5a642;color:#111}
.rbtn.danger{border-color:rgba(255,107,107,.45);color:#ff9494}
.pad{margin-top:12px;height:170px;border-radius:14px;background:linear-gradient(180deg,#0f1420,#0a0d16);border:1px dashed rgba(245,166,66,.45);display:flex;align-items:center;justify-content:center;color:#78849e;font-size:12.5px;touch-action:none;user-select:none}
</style></head><body><div class="card">
<h1>AutumnDeck Phone Bridge</h1>
<p class="sub">Direct LAN Transfer & PC Remote • Zero accounts, same Wi-Fi</p>
<div class="tabs">
  <button id="tDrop" class="tab on" onclick="setMode('drop')">Drop Files</button>
  <button id="tRem" class="tab" onclick="setMode('rem')">PC Remote</button>
</div>
<div id="viewDrop">
<input id="f" type="file" multiple>
<button id="sendBtn" class="btn" onclick="sendFiles()">Send Selected Files to PC</button>
<div id="prog" class="prog"><div id="bar" class="bar"></div></div>
<div id="st"></div>
<div class="sec">
<div class="lbl"><span>Send Link or Note</span></div>
<textarea id="t" placeholder="Paste a URL or note to send to your PC Notch..."></textarea>
<button class="btn btn2" onclick="sendText()">Send Text / Link</button>
</div>
<div class="sec">
<div class="lbl"><span>Download from PC Shelf</span><button class="rf" onclick="loadPcFiles()">Refresh</button></div>
<div id="pcFiles" class="flist"><div class="empty">Loading PC shelf...</div></div>
</div>
</div>
<div id="viewRem" style="display:none">
<div class="lbl"><span>Media & Volume</span></div>
<div class="rgrid">
  <button class="rbtn" onclick="rc('prev')">⏮ Prev</button>
  <button class="rbtn" onclick="rc('play')">⏯ Play</button>
  <button class="rbtn" onclick="rc('next')">⏭ Next</button>
  <button class="rbtn" onclick="rc('voldown')">🔉 Vol −</button>
  <button class="rbtn" onclick="rc('mute')">🔇 Mute</button>
  <button class="rbtn" onclick="rc('volup')">🔊 Vol +</button>
</div>
<div id="pad" class="pad">Touch & drag for Mouse • Tap to Click</div>
<div class="rgrid">
  <button class="rbtn" onclick="rc('lclick')">Left Click</button>
  <button class="rbtn" onclick="rc('rclick')">Right Click</button>
  <button class="rbtn danger" onclick="rc('lock')">🔒 Lock PC</button>
</div>
<div id="rst" style="margin-top:10px;font-size:12px;color:#72e8a4;min-height:16px"></div>
</div>
</div>
<script>
function setMode(m){
  document.getElementById('viewDrop').style.display=m==='drop'?'block':'none';
  document.getElementById('viewRem').style.display=m==='rem'?'block':'none';
  document.getElementById('tDrop').className='tab'+(m==='drop'?' on':'');
  document.getElementById('tRem').className='tab'+(m==='rem'?' on':'');
}
async function rc(cmd,extra){
  try{
    await fetch('/remote?cmd='+encodeURIComponent(cmd)+(extra||''),{method:'POST'});
    if(cmd!=='move')document.getElementById('rst').textContent='Sent: '+cmd;
  }catch(_){}
}
(function(){
  const pad=document.getElementById('pad');
  if(!pad)return;
  let lx=0,ly=0,moved=0,downAt=0,accX=0,accY=0,lastSend=0;
  pad.addEventListener('pointerdown',(e)=>{pad.setPointerCapture(e.pointerId);lx=e.clientX;ly=e.clientY;moved=0;downAt=performance.now();accX=0;accY=0;});
  pad.addEventListener('pointermove',(e)=>{
    if(!(e.buttons&1))return;
    const dx=(e.clientX-lx)*1.8,dy=(e.clientY-ly)*1.8;
    lx=e.clientX;ly=e.clientY;moved+=Math.abs(dx)+Math.abs(dy);accX+=dx;accY+=dy;
    const now=performance.now();
    if(now-lastSend>=32&&(Math.abs(accX)>=1||Math.abs(accY)>=1)){
      const sx=Math.round(accX),sy=Math.round(accY);accX=0;accY=0;lastSend=now;
      rc('move','&dx='+sx+'&dy='+sy);
    }
  });
  pad.addEventListener('pointerup',()=>{if(moved<10&&(performance.now()-downAt)<280)rc('lclick');});
})();
function fmtBytes(b){if(b<1024)return b+' B';if(b<1048576)return (b/1024).toFixed(1)+' KB';if(b<1073741824)return (b/1048576).toFixed(1)+' MB';return (b/1073741824).toFixed(2)+' GB';}
function setSt(msg,isErr){const st=document.getElementById('st');st.textContent=msg;st.className=isErr?'err':'';}
function uploadOne(file,onProg){
  return new Promise((resolve,reject)=>{
    const xhr=new XMLHttpRequest();
    xhr.open('POST','/upload?name='+encodeURIComponent(file.name),true);
    xhr.timeout=0;
    xhr.upload.onprogress=(e)=>{if(e.lengthComputable)onProg(e.loaded);};
    xhr.onload=()=>{
      if(xhr.status>=200&&xhr.status<300){onProg(file.size);resolve();}
      else reject(new Error(file.name+': HTTP '+xhr.status+(xhr.responseText?' '+xhr.responseText:'')));
    };
    xhr.onerror=()=>reject(new Error('Network error uploading '+file.name+' (check Wi-Fi)'));
    xhr.onabort=()=>reject(new Error('Upload cancelled'));
    xhr.send(file);
  });
}
async function sendFiles(){
  const inp=document.getElementById('f');
  const files=Array.from(inp.files||[]);
  if(!files.length){setSt('Pick at least one file first.',true);return;}
  const btn=document.getElementById('sendBtn');
  const prog=document.getElementById('prog');
  const bar=document.getElementById('bar');
  btn.disabled=true;prog.style.display='block';bar.style.width='0%';
  const total=files.reduce((a,f)=>a+f.size,0)||1;
  const loaded=new Array(files.length).fill(0);
  const t0=performance.now();
  let nextIdx=0,done=0,failed=null;
  function updateUI(){
    const sum=loaded.reduce((a,b)=>a+b,0);
    const pct=Math.min(100,Math.round((sum/total)*100));
    const sec=Math.max(0.05,(performance.now()-t0)/1000);
    const mbps=(sum/1048576)/sec;
    bar.style.width=pct+'%';
    setSt('Sending '+done+'/'+files.length+' • '+pct+'% ('+fmtBytes(sum)+' / '+fmtBytes(total)+') • '+mbps.toFixed(1)+' MB/s',false);
  }
  async function worker(){
    while(nextIdx<files.length&&!failed){
      const i=nextIdx++;
      try{
        await uploadOne(files[i],(n)=>{loaded[i]=n;updateUI();});
        done++;updateUI();
      }catch(e){failed=e;}
    }
  }
  const conc=Math.min(2,files.length);
  await Promise.all(Array.from({length:conc},()=>worker()));
  btn.disabled=false;
  if(failed){setSt(failed.message||'Upload failed',true);}
  else{
    const sec=Math.max(0.05,(performance.now()-t0)/1000);
    const mbps=(total/1048576)/sec;
    bar.style.width='100%';
    inp.value='';
    setSt('Sent '+files.length+' file(s) ('+fmtBytes(total)+') at '+mbps.toFixed(1)+' MB/s!',false);
    loadPcFiles();
  }
}
async function sendText(){
  const el=document.getElementById('t');
  const val=el.value.trim();
  if(!val){setSt('Type or paste text first.',true);return;}
  try{
    const res=await fetch('/text',{method:'POST',body:val});
    if(res.ok){el.value='';setSt('Sent text to PC Drop Shelf!',false);}
    else setSt('Failed to send text (HTTP '+res.status+')',true);
  }catch(e){setSt('Network error sending text',true);}
}
async function loadPcFiles(){
  const box=document.getElementById('pcFiles');
  try{
    const res=await fetch('/files',{cache:'no-store'});
    if(!res.ok)return;
    const list=await res.json();
    if(!list.length){box.innerHTML='<div class="empty">Drag any file onto the PC Notch Drop Shelf to download it here.</div>';return;}
    box.innerHTML='';
    for(const item of list){
      const row=document.createElement('div');row.className='frow';
      const nm=document.createElement('div');nm.className='fname';nm.textContent=item.name;
      const sz=document.createElement('div');sz.className='fsize';sz.textContent=fmtBytes(item.size||0);
      const a=document.createElement('a');a.className='dl';a.href='/download?i='+item.id;a.setAttribute('download',item.name);a.textContent='Download';
      row.appendChild(nm);row.appendChild(sz);row.appendChild(a);box.appendChild(row);
    }
  }catch(_){}
}
loadPcFiles();setInterval(loadPcFiles,4000);
</script></body></html>"#;

fn json_escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn handle_phone_http(
    mut stream: TcpStream,
    tx: mpsc::Sender<PhoneDropEvent>,
    shared_files: Arc<Mutex<Vec<SharedShelfFile>>>,
    save_dir: &Path,
) {
    // CRITICAL (Windows Winsock): accepted sockets inherit nonblocking=true from TcpListener!
    // Restore blocking mode so large uploads/downloads never truncate on WSAEWOULDBLOCK.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));

    // Read headers up to \r\n\r\n
    let mut buf = Vec::with_capacity(8192);
    let mut tmp = [0u8; 4096];
    let mut header_end = None;
    while buf.len() < 16_384 {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_crlfcrlf(&buf) {
                    header_end = Some(pos);
                    break;
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        }
    }
    let Some(hend) = header_end else { return };
    let head_str = String::from_utf8_lossy(&buf[..hend]);
    let mut lines = head_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path_q = parts.next().unwrap_or("/");
    let mut content_len = 0u64;
    let mut expect_continue = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kt = k.trim();
            if kt.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<u64>().unwrap_or(0);
            } else if kt.eq_ignore_ascii_case("expect")
                && v.trim().to_ascii_lowercase().contains("100-continue")
            {
                expect_continue = true;
            }
        }
    }

    if method == "OPTIONS" {
        let _ = stream.write_all(
            b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }

    if method == "GET" || method == "HEAD" {
        if path_q == "/favicon.ico" {
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
        if path_q.starts_with("/files") {
            let snap = shared_files
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let mut body = String::from("[");
            for (idx, item) in snap.iter().enumerate() {
                if idx > 0 {
                    body.push(',');
                }
                body.push_str(&format!(
                    "{{\"id\":{},\"name\":\"{}\",\"size\":{}}}",
                    idx,
                    json_escape_str(&item.name),
                    item.size_bytes
                ));
            }
            body.push(']');
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(hdr.as_bytes());
            if method == "GET" {
                let _ = stream.write_all(body.as_bytes());
            }
            return;
        }
        if path_q.starts_with("/download") {
            let idx = path_q
                .split_once("i=")
                .and_then(|(_, r)| r.split('&').next())
                .and_then(|s| s.parse::<usize>().ok());
            let target = idx.and_then(|i| {
                shared_files
                    .lock()
                    .ok()
                    .and_then(|g| g.get(i).cloned())
            });
            if let Some(item) = target {
                if let Ok(mut f) = std::fs::File::open(&item.path) {
                    let fsize = f.metadata().map(|m| m.len()).unwrap_or(item.size_bytes);
                    let safe = sanitize_upload_filename(&item.name);
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                        safe, fsize
                    );
                    if stream.write_all(hdr.as_bytes()).is_ok() && method == "GET" {
                        let mut chunk = vec![0u8; 128 * 1024];
                        loop {
                            match f.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => {
                                    if stream.write_all(&chunk[..n]).is_err() {
                                        break;
                                    }
                                }
                                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                Err(_) => break,
                            }
                        }
                        let _ = stream.flush();
                        let _ = stream.shutdown(std::net::Shutdown::Write);
                    }
                    return;
                }
            }
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            PHONE_DROP_HTML.len()
        );
        let _ = stream.write_all(hdr.as_bytes());
        if method == "GET" {
            let _ = stream.write_all(PHONE_DROP_HTML.as_bytes());
        }
        return;
    }

    if method == "POST" {
        if expect_continue {
            let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
            let _ = stream.flush();
        }
        let body_start = hend + 4;

        if path_q.starts_with("/text") {
            const MAX_TEXT: u64 = 2 * 1024 * 1024;
            if content_len == 0 || content_len > MAX_TEXT {
                let _ = stream.write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                return;
            }
            let target = content_len as usize;
            let mut body = Vec::with_capacity(target.min(65_536));
            if body_start < buf.len() {
                let take = (buf.len() - body_start).min(target);
                body.extend_from_slice(&buf[body_start..body_start + take]);
            }
            let mut chunk = [0u8; 8192];
            while body.len() < target {
                let want = (target - body.len()).min(chunk.len());
                match stream.read(&mut chunk[..want]) {
                    Ok(0) => break,
                    Ok(n) => body.extend_from_slice(&chunk[..n]),
                    Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            let txt = String::from_utf8_lossy(&body).trim().to_string();
            if !txt.is_empty() {
                let _ = tx.send(PhoneDropEvent::TextReceived(txt));
            }
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
            return;
        }

        if path_q.starts_with("/upload") {
            // Stream directly to disk in 128 KB chunks (256 KB BufWriter) — supports up to 1 GB cleanly!
            const MAX_UPLOAD: u64 = 1024 * 1024 * 1024;
            if content_len == 0 {
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 10\r\nConnection: close\r\n\r\nEmpty file");
                return;
            }
            if content_len > MAX_UPLOAD {
                let _ = stream.write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 12\r\nConnection: close\r\n\r\nMax 1 GB/file");
                return;
            }
            let raw_name = path_q
                .split_once("name=")
                .map(|(_, r)| percent_decode(r.split('&').next().unwrap_or("phone_file.bin")))
                .unwrap_or_else(|| "phone_file.bin".to_string());
            let safe_name = sanitize_upload_filename(&raw_name);
            let dest = unique_drop_dest(save_dir, &safe_name);
            let part = PathBuf::from(format!("{}.part", dest.display()));

            let file = match std::fs::File::create(&part) {
                Ok(f) => f,
                Err(_) => {
                    let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                }
            };
            let mut writer = BufWriter::with_capacity(256 * 1024, file);
            let mut written: u64 = 0;
            let mut io_ok = true;

            if body_start < buf.len() {
                let avail = (buf.len() - body_start) as u64;
                let take = avail.min(content_len) as usize;
                if writer.write_all(&buf[body_start..body_start + take]).is_err() {
                    io_ok = false;
                } else {
                    written += take as u64;
                }
            }

            let mut chunk = vec![0u8; 128 * 1024];
            while io_ok && written < content_len {
                let want = ((content_len - written) as usize).min(chunk.len());
                match stream.read(&mut chunk[..want]) {
                    Ok(0) => {
                        io_ok = false;
                        break;
                    }
                    Ok(n) => {
                        if writer.write_all(&chunk[..n]).is_err() {
                            io_ok = false;
                            break;
                        }
                        written += n as u64;
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        io_ok = false;
                        break;
                    }
                }
            }

            if io_ok && written == content_len && writer.flush().is_ok() {
                drop(writer);
                if std::fs::rename(&part, &dest).is_ok() {
                    let saved = dest.to_string_lossy().into_owned();
                    let _ = tx.send(PhoneDropEvent::FileReceived(saved));
                    let resp_body = format!(
                        "{{\"ok\":true,\"name\":\"{}\",\"bytes\":{}}}",
                        json_escape_str(&safe_name),
                        written
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    return;
                }
            } else {
                drop(writer);
            }
            let _ = std::fs::remove_file(&part);
            let _ = stream.write_all(b"HTTP/1.1 408 Request Timeout\r\nContent-Length: 17\r\nConnection: close\r\n\r\nUpload incomplete");
            return;
        }
        if path_q.starts_with("/remote") {
            let query = path_q.split_once('?').map(|(_, q)| q).unwrap_or("");
            let mut cmd_str = "";
            let mut dx = 0i32;
            let mut dy = 0i32;
            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    match k {
                        "cmd" => cmd_str = v,
                        "dx" => dx = v.parse().unwrap_or(0),
                        "dy" => dy = v.parse().unwrap_or(0),
                        _ => {}
                    }
                }
            }
            let ev = match cmd_str {
                "play" => Some(PhoneRemoteCmd::PlayPause),
                "next" => Some(PhoneRemoteCmd::Next),
                "prev" => Some(PhoneRemoteCmd::Prev),
                "volup" => Some(PhoneRemoteCmd::VolDelta(6)),
                "voldown" => Some(PhoneRemoteCmd::VolDelta(-6)),
                "mute" => Some(PhoneRemoteCmd::MuteToggle),
                "lock" => Some(PhoneRemoteCmd::LockPc),
                "lclick" => Some(PhoneRemoteCmd::MouseClick(false)),
                "rclick" => Some(PhoneRemoteCmd::MouseClick(true)),
                "move" => Some(PhoneRemoteCmd::MouseMove(dx, dy)),
                "scroll" => Some(PhoneRemoteCmd::MouseScroll(dy)),
                _ => None,
            };
            if let Some(c) = ev {
                let _ = tx.send(PhoneDropEvent::Remote(c));
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
                return;
            }
            let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
    }

    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}

fn find_crlfcrlf(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n")
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn sanitize_upload_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("drop_file.bin");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ') {
                c
            } else {
                '_'
            }
        })
        .take(96)
        .collect();
    let trimmed = clean.trim().trim_matches('.');
    if trimmed.is_empty() {
        "drop_file.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn phone_drop_save_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let dl = PathBuf::from(profile)
            .join("Downloads")
            .join("AutumnDeck Phone Share");
        if std::fs::create_dir_all(&dl).is_ok() {
            return dl;
        }
    }
    drop_temp_dir()
}

fn drop_temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("AutumnDeckNotchDrop");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn unique_drop_dest(dir: &Path, safe_name: &str) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let mut dest = dir.join(safe_name);
    if !dest.exists() {
        return dest;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = Path::new(safe_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(safe_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    for n in 0..1000u32 {
        let suffix = if n == 0 {
            format!("{}", ts)
        } else {
            format!("{}_{}", ts, n)
        };
        dest = if ext.is_empty() {
            dir.join(format!("{}_{}", stem, suffix))
        } else {
            dir.join(format!("{}_{}.{}", stem, suffix, ext))
        };
        if !dest.exists() {
            break;
        }
    }
    dest
}

fn save_drop_file(safe_name: &str, bytes: &[u8]) -> Option<String> {
    let dest = unique_drop_dest(&drop_temp_dir(), safe_name);
    std::fs::write(&dest, bytes).ok()?;
    Some(dest.to_string_lossy().into_owned())
}

// =================================================================================================
// 3. Inline Quick Calculator & Unit Converter (Safe Recursive-Descent Parser)
// =================================================================================================

pub fn eval_quick_calc(input: &str) -> Option<String> {
    let raw = input.trim();
    if raw.is_empty() {
        return None;
    }
    let low = raw.to_ascii_lowercase();

    // 1. Instant color format conversion: "#F5A642" -> "rgb(245,166,66) · hsl(34°,90%,61%)" or "rgb(245, 166, 66)" -> "#F5A642"
    if let Some(col) = eval_color_conversion(raw) {
        return Some(col);
    }

    // 2. Instant timezone conversion: "3pm EST to IST", "14:30 UTC to PST", "now in Tokyo"
    if let Some(tz) = eval_timezone_conversion(&low) {
        return Some(tz);
    }

    // 3. Instant currency or unit conversions: "$49 in INR", "100 usd to eur", "32c to f", "10km to mi", "2gb to mb"
    if let Some((lhs, rhs)) = low.split_once(" to ").or_else(|| low.split_once(" in ")) {
        if let Some(curr) = eval_currency_conversion(lhs.trim(), rhs.trim()) {
            return Some(curr);
        }
        if let Some(conv) = eval_unit_conversion(lhs.trim(), rhs.trim()) {
            return Some(conv);
        }
    }

    // 4. Percentage phrase: "15% of 840"
    if let Some((p_str, base_str)) = low.split_once("% of ") {
        let p = eval_math_expr(p_str.trim())?;
        let b = eval_math_expr(base_str.trim())?;
        return Some(format_calc_number((p / 100.0) * b));
    }

    // Require at least one operator or function or constant so plain notes don't show spurious "="
    let has_math_cue = low.chars().any(|c| matches!(c, '+' | '-' | '*' | '/' | '^' | '%' | '('))
        || low.contains("sqrt")
        || low.contains("sin")
        || low.contains("cos")
        || low.contains("pi");
    if !has_math_cue {
        return None;
    }

    let val = eval_math_expr(&low)?;
    if !val.is_finite() {
        return None;
    }
    Some(format_calc_number(val))
}

fn eval_color_conversion(raw: &str) -> Option<String> {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let h = hex.trim();
        let (r, g, b) = if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
            (
                u8::from_str_radix(&h[0..2], 16).ok()?,
                u8::from_str_radix(&h[2..4], 16).ok()?,
                u8::from_str_radix(&h[4..6], 16).ok()?,
            )
        } else if h.len() == 3 && h.chars().all(|c| c.is_ascii_hexdigit()) {
            let d = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v * 17);
            (d(&h[0..1])?, d(&h[1..2])?, d(&h[2..3])?)
        } else {
            return None;
        };
        let (hue, sat, lum) = rgb_to_hsl(r, g, b);
        return Some(format!("rgb({},{},{}) · hsl({}°,{:.0}%,{:.0}%)", r, g, b, hue, sat, lum));
    }
    let low = t.to_ascii_lowercase();
    if let Some(inner) = low.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<u8> = inner.split(',').filter_map(|p| p.trim().parse::<u8>().ok()).collect();
        if parts.len() == 3 {
            return Some(format!("#{:02X}{:02X}{:02X}", parts[0], parts[1], parts[2]));
        }
    }
    None
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-6 {
        return (0, 0.0, l * 100.0);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let mut h = if (max - rf).abs() < 1e-6 {
        ((gf - bf) / d) % 6.0
    } else if (max - gf).abs() < 1e-6 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    if h < 0.0 {
        h += 360.0;
    }
    (h.round() as u16 % 360, s * 100.0, l * 100.0)
}

fn tz_offset_mins(tok: &str) -> Option<(i32, &'static str)> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "utc" | "gmt" | "london" => Some((0, "UTC")),
        "bst" => Some((60, "BST")),
        "cet" | "paris" | "berlin" => Some((60, "CET")),
        "cest" => Some((120, "CEST")),
        "ist" | "india" | "bengaluru" | "mumbai" | "delhi" => Some((330, "IST")),
        "gst" | "dubai" => Some((240, "GST")),
        "sgt" | "singapore" | "hkt" | "cst_cn" | "beijing" => Some((480, "SGT")),
        "jst" | "tokyo" | "kst" | "seoul" => Some((540, "JST")),
        "aest" | "sydney" => Some((600, "AEST")),
        "aedt" => Some((660, "AEDT")),
        "est" | "nyc" | "new york" => Some((-300, "EST")),
        "edt" => Some((-240, "EDT")),
        "cst" | "chicago" => Some((-360, "CST")),
        "cdt" => Some((-300, "CDT")),
        "mst" | "denver" => Some((-420, "MST")),
        "mdt" => Some((-360, "MDT")),
        "pst" | "la" | "sf" | "seattle" => Some((-480, "PST")),
        "pdt" => Some((-420, "PDT")),
        _ => None,
    }
}

fn eval_timezone_conversion(low: &str) -> Option<String> {
    if let Some(target_tz) = low.strip_prefix("now in ") {
        let (off_m, label) = tz_offset_mins(target_tz)?;
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
        let mins = ((secs / 60) + off_m as i64).rem_euclid(1440);
        return Some(format!("{:02}:{:02} {}", mins / 60, mins % 60, label));
    }
    let (lhs, rhs) = low.split_once(" to ").or_else(|| low.split_once(" in "))?;
    let (dst_off, dst_lbl) = tz_offset_mins(rhs)?;
    let mut toks = lhs.split_whitespace();
    let time_tok = toks.next()?;
    let src_tz_str: String = toks.collect::<Vec<_>>().join(" ");
    let (src_off, _) = tz_offset_mins(&src_tz_str)?;

    let (is_pm, is_am, clean_t) = if let Some(s) = time_tok.strip_suffix("pm") {
        (true, false, s)
    } else if let Some(s) = time_tok.strip_suffix("am") {
        (false, true, s)
    } else {
        (false, false, time_tok)
    };
    let (mut h, m): (i32, i32) = if let Some((hs, ms)) = clean_t.split_once(':') {
        (hs.parse().ok()?, ms.parse().ok()?)
    } else {
        (clean_t.parse().ok()?, 0)
    };
    if h < 0 || h > 23 || m < 0 || m > 59 {
        return None;
    }
    if is_pm && h < 12 {
        h += 12;
    } else if is_am && h == 12 {
        h = 0;
    }
    let total = (h * 60 + m - src_off + dst_off).rem_euclid(1440);
    Some(format!("{:02}:{:02} {}", total / 60, total % 60, dst_lbl))
}

fn currency_usd_rate(code: &str) -> Option<(f64, &'static str)> {
    // Clean reference FX rates (1 USD = X currency; offline-instant & zero blocking UI!)
    match code.trim().to_ascii_lowercase().as_str() {
        "usd" | "$" | "dollar" | "dollars" => Some((1.0, "$")),
        "inr" | "₹" | "rs" | "rupee" | "rupees" => Some((84.5, "₹")),
        "eur" | "€" | "euro" | "euros" => Some((0.92, "€")),
        "gbp" | "£" | "pound" | "pounds" => Some((0.79, "£")),
        "jpy" | "¥" | "yen" => Some((154.0, "¥")),
        "cad" => Some((1.40, "CA$")),
        "aud" => Some((1.54, "A$")),
        "sgd" => Some((1.34, "S$")),
        "aed" => Some((3.67, "AED ")),
        "chf" => Some((0.88, "CHF ")),
        "cny" | "rmb" => Some((7.24, "¥")),
        "krw" => Some((1400.0, "₩")),
        "brl" => Some((5.80, "R$")),
        _ => None,
    }
}

fn eval_currency_conversion(lhs: &str, rhs: &str) -> Option<String> {
    let (to_rate, to_sym) = currency_usd_rate(rhs)?;
    let (val, from_code): (f64, &str) = if let Some(rest) = lhs.strip_prefix('$') {
        (rest.trim().parse().ok()?, "usd")
    } else if let Some(rest) = lhs.strip_prefix('₹') {
        (rest.trim().parse().ok()?, "inr")
    } else if let Some(rest) = lhs.strip_prefix('€') {
        (rest.trim().parse().ok()?, "eur")
    } else if let Some(rest) = lhs.strip_prefix('£') {
        (rest.trim().parse().ok()?, "gbp")
    } else if let Some(rest) = lhs.strip_prefix('¥') {
        (rest.trim().parse().ok()?, "jpy")
    } else {
        let split_idx = lhs.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == ' '))?;
        let v: f64 = lhs[..split_idx].trim().parse().ok()?;
        (v, lhs[split_idx..].trim())
    };
    let (from_rate, _) = currency_usd_rate(from_code)?;
    let converted = (val / from_rate) * to_rate;
    let formatted = if converted.abs() >= 100.0 {
        format!("{:.0}", converted.round())
    } else {
        format!("{:.2}", converted)
    };
    Some(format!("{}{}", to_sym, formatted))
}

fn eval_unit_conversion(lhs: &str, to_unit: &str) -> Option<String> {
    let split_idx = lhs.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == ' '))?;
    let val: f64 = lhs[..split_idx].trim().parse().ok()?;
    let from_u = lhs[split_idx..].trim();
    let (res, suffix) = match (from_u, to_unit) {
        ("c" | "°c" | "celsius", "f" | "°f" | "fahrenheit") => (val * 9.0 / 5.0 + 32.0, "°F"),
        ("f" | "°f" | "fahrenheit", "c" | "°c" | "celsius") => ((val - 32.0) * 5.0 / 9.0, "°C"),
        ("km", "mi" | "miles") => (val * 0.621371, " mi"),
        ("mi" | "miles", "km") => (val * 1.60934, " km"),
        ("kph" | "kmh", "mph") => (val * 0.621371, " mph"),
        ("mph", "kph" | "kmh") => (val * 1.60934, " kph"),
        ("kg", "lb" | "lbs") => (val * 2.20462, " lb"),
        ("lb" | "lbs", "kg") => (val / 2.20462, " kg"),
        ("px", "rem") => (val / 16.0, " rem"),
        ("rem", "px") => (val * 16.0, " px"),
        ("cm", "in" | "inch") => (val / 2.54, " in"),
        ("in" | "inch", "cm") => (val * 2.54, " cm"),
        ("ft" | "feet", "m" | "meters") => (val * 0.3048, " m"),
        ("m" | "meters", "ft" | "feet") => (val / 0.3048, " ft"),
        ("l" | "liters", "gal" | "gallons") => (val * 0.264172, " gal"),
        ("gal" | "gallons", "l" | "liters") => (val / 0.264172, " L"),
        ("gb", "mb") => (val * 1024.0, " MB"),
        ("mb", "gb") => (val / 1024.0, " GB"),
        ("tb", "gb") => (val * 1024.0, " GB"),
        ("gb", "tb") => (val / 1024.0, " TB"),
        _ => return None,
    };
    Some(format!("{}{}", format_calc_number(res), suffix))
}

fn format_calc_number(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e14 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{:.4}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

struct ExprParser<'a> {
    s: &'a [u8],
    i: usize,
}

fn eval_math_expr(expr: &str) -> Option<f64> {
    let mut p = ExprParser {
        s: expr.as_bytes(),
        i: 0,
    };
    let val = p.parse_add_sub()?;
    p.skip_ws();
    if p.i == p.s.len() { Some(val) } else { None }
}

impl<'a> ExprParser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.s.get(self.i).copied()
    }

    fn parse_add_sub(&mut self) -> Option<f64> {
        let mut v = self.parse_mul_div()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.i += 1;
                    v += self.parse_mul_div()?;
                }
                Some(b'-') => {
                    self.i += 1;
                    v -= self.parse_mul_div()?;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_mul_div(&mut self) -> Option<f64> {
        let mut v = self.parse_pow()?;
        loop {
            match self.peek() {
                Some(b'*') | Some(b'x') => {
                    self.i += 1;
                    v *= self.parse_pow()?;
                }
                Some(b'/') => {
                    self.i += 1;
                    let d = self.parse_pow()?;
                    if d.abs() < 1e-15 {
                        return None;
                    }
                    v /= d;
                }
                Some(b'%') => {
                    self.i += 1;
                    let d = self.parse_pow()?;
                    if d.abs() < 1e-15 {
                        return None;
                    }
                    v %= d;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_pow(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            let exp = self.parse_pow()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'-') => {
                self.i += 1;
                Some(-self.parse_unary()?)
            }
            Some(b'+') => {
                self.i += 1;
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        let ch = self.peek()?;
        if ch == b'(' {
            self.i += 1;
            let v = self.parse_add_sub()?;
            if self.peek() != Some(b')') {
                return None;
            }
            self.i += 1;
            return Some(v);
        }
        if ch.is_ascii_alphabetic() {
            let start = self.i;
            while self.i < self.s.len() && self.s[self.i].is_ascii_alphabetic() {
                self.i += 1;
            }
            let ident = std::str::from_utf8(&self.s[start..self.i]).ok()?;
            match ident {
                "pi" => return Some(std::f64::consts::PI),
                "e" => return Some(std::f64::consts::E),
                "sqrt" | "abs" | "sin" | "cos" | "round" => {
                    if self.peek() != Some(b'(') {
                        return None;
                    }
                    self.i += 1;
                    let arg = self.parse_add_sub()?;
                    if self.peek() != Some(b')') {
                        return None;
                    }
                    self.i += 1;
                    return Some(match ident {
                        "sqrt" => if arg < 0.0 { return None } else { arg.sqrt() },
                        "abs" => arg.abs(),
                        "sin" => arg.to_radians().sin(),
                        "cos" => arg.to_radians().cos(),
                        _ => arg.round(),
                    });
                }
                _ => return None,
            }
        }
        let start = self.i;
        let mut saw_dot = false;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !saw_dot {
                saw_dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i == start {
            return None;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }
}

// =================================================================================================
// 4. Screen Eyedropper, Snip Screenshot, Clipboard Image Paste & Real File Thumbnail Loader
// =================================================================================================

/// Reads the live RGB pixel directly under any screen coordinate `(sx, sy)` across all monitors.
pub fn sample_screen_pixel(sx: i32, sy: i32) -> (u8, u8, u8) {
    unsafe {
        let hdc = GetDC(None);
        if hdc.0.is_null() {
            return (245, 166, 66);
        }
        let cref = GetPixel(hdc, sx, sy);
        let _ = ReleaseDC(None, hdc);
        let raw = cref.0;
        ((raw & 0xFF) as u8, ((raw >> 8) & 0xFF) as u8, ((raw >> 16) & 0xFF) as u8)
    }
}

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(hwnd: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(uformat: u32) -> *mut c_void;
    fn SetClipboardData(uformat: u32, hmem: *mut c_void) -> *mut c_void;
}

const CF_DIB_FMT: u32 = 8;

/// If the Windows clipboard holds a screenshot/image (`CF_DIB`), writes it to a temp `.bmp`
/// inside `%TEMP%\AutumnDeckNotchDrop\` and returns its file path so it lands directly in Drop Shelf!
pub fn save_clipboard_image_to_temp() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_DIB_FMT);
        if h.is_null() {
            let _ = CloseClipboard();
            return None;
        }
        let sz = GlobalSize(HGLOBAL(h));
        if sz < 40 || sz > 48 * 1024 * 1024 {
            let _ = CloseClipboard();
            return None;
        }
        let ptr = GlobalLock(HGLOBAL(h)) as *const u8;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return None;
        }
        let dib = std::slice::from_raw_parts(ptr, sz).to_vec();
        let _ = GlobalUnlock(HGLOBAL(h));
        let _ = CloseClipboard();

        // Construct valid 14-byte BITMAPFILEHEADER + DIB bytes
        let hdr_sz = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
        let bpp = u16::from_le_bytes([dib[14], dib[15]]);
        let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
        let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);
        let palette_bytes = if clr_used > 0 {
            clr_used * 4
        } else if bpp <= 8 {
            (1u32 << bpp) * 4
        } else if compression == 3 && hdr_sz == 40 {
            12
        } else {
            0
        };
        let pixel_off = 14u32.saturating_add(hdr_sz).saturating_add(palette_bytes);
        let file_sz = 14u32.saturating_add(dib.len() as u32);

        let mut out = Vec::with_capacity(file_sz as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&file_sz.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&pixel_off.to_le_bytes());
        out.extend_from_slice(&dib);

        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        save_drop_file(&format!("Screenshot_{}.bmp", ts), &out)
    }
}

/// Non-blocking background thumbnail loader returning premultiplied BGRA pixels `(w, h, bytes)`.
/// Never stalls the UI thread on OneDrive/Shell/disk I/O!
pub fn spawn_shelf_thumbnail_bgra(path: String) -> mpsc::Receiver<Option<(u32, u32, Vec<u8>)>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("autumn-notch-thumb".to_string())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let res = load_shelf_thumbnail_bgra_blocking(&path);
            unsafe {
                CoUninitialize();
            }
            let _ = tx.send(res);
        });
    rx
}

fn load_shelf_thumbnail_bgra_blocking(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let p = Path::new(path);
    if !p.exists() {
        return None;
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif");
    if is_image {
        if let Some(res) = decode_image_file_bgra(path, 96) {
            return Some(res);
        }
    }
    load_shell_item_bgra(path, 64)
}

fn decode_image_file_bgra(path: &str, max_px: u32) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 24 * 1024 * 1024 {
        return None;
    }
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = wic.CreateStream().ok()?;
        stream.InitializeFromMemory(&bytes).ok()?;
        let dec = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let mut fw = 0u32;
        let mut fh = 0u32;
        frame.GetSize(&mut fw, &mut fh).ok()?;
        if fw == 0 || fh == 0 {
            return None;
        }
        let (tw, th, src): (u32, u32, IWICBitmapSource) = if fw.max(fh) > max_px {
            let m = fw.max(fh) as f32;
            let sw = ((fw as f32 * max_px as f32 / m).round() as u32).clamp(1, max_px);
            let sh = ((fh as f32 * max_px as f32 / m).round() as u32).clamp(1, max_px);
            if let Ok(scaler) = wic.CreateBitmapScaler() {
                let raw: IWICBitmapSource = frame.clone().into();
                if scaler.Initialize(&raw, sw, sh, WICBitmapInterpolationModeFant).is_ok() {
                    (sw, sh, scaler.into())
                } else {
                    (fw, fh, frame.into())
                }
            } else {
                (fw, fh, frame.into())
            }
        } else {
            (fw, fh, frame.into())
        };
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &src,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut px = vec![0u8; (tw * th * 4) as usize];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?;
        Some((tw, th, px))
    }
}

fn load_shell_item_bgra(path: &str, side: i32) -> Option<(u32, u32, Vec<u8>)> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbmp: HBITMAP = factory
            .GetImage(SIZE { cx: side, cy: side }, SIIGBF_RESIZETOFIT)
            .ok()?;
        let res = hbitmap_to_pbgra(hbmp);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        res
    }
}

unsafe fn hbitmap_to_pbgra(hbmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut bm = BITMAP::default();
    if GetObjectW(
        HGDIOBJ(hbmp.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut c_void),
    ) == 0
    {
        return None;
    }
    let w = bm.bmWidth.max(1) as u32;
    let h = bm.bmHeight.unsigned_abs().max(1);
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let got = GetDIBits(
        hdc,
        hbmp,
        0,
        h,
        Some(px.as_mut_ptr() as *mut c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = ReleaseDC(None, hdc);
    if got == 0 {
        return None;
    }
    let any_alpha = px.chunks_exact(4).any(|c| c[3] != 0);
    if !any_alpha {
        for c in px.chunks_exact_mut(4) {
            c[3] = 255;
        }
    } else {
        for c in px.chunks_exact_mut(4) {
            let a = c[3] as u16;
            c[0] = ((c[0] as u16 * a + 127) / 255) as u8;
            c[1] = ((c[1] as u16 * a + 127) / 255) as u8;
            c[2] = ((c[2] as u16 * a + 127) / 255) as u8;
        }
    }
    Some((w, h, px))
}

/// Uploads premultiplied BGRA pixels `(w, h, px)` to an `ID2D1Bitmap` in `<0.1ms` on the UI thread.
pub fn create_pbgra_d2d_bitmap(
    rt: &ID2D1DCRenderTarget,
    w: u32,
    h: u32,
    px: &[u8],
) -> Option<ID2D1Bitmap> {
    if w == 0 || h == 0 || px.len() < (w as usize * h as usize * 4) {
        return None;
    }
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    unsafe {
        rt.CreateBitmap(
            windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: w, height: h },
            Some(px.as_ptr() as *const c_void),
            w * 4,
            &props,
        )
        .ok()
    }
}

/// Non-blocking background check for actively downloading files in `%USERPROFILE%\Downloads`.
pub fn spawn_active_downloads_poll() -> mpsc::Receiver<Option<ActiveDownloadInfo>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("autumn-dl-poll".to_string())
        .spawn(move || {
            let _ = tx.send(poll_active_downloads());
        });
    rx
}

/// Fast pure-Rust downscaler producing a crisp square-fit premultiplied BGRA thumbnail for UI display.
pub fn downscale_bgra_preview(w: u32, h: u32, bgra: &[u8], max_side: u32) -> Option<(u32, u32, Vec<u8>)> {
    if w == 0 || h == 0 || bgra.len() < (w as usize * h as usize * 4) {
        return None;
    }
    let scale = (max_side as f32 / w.max(h) as f32).min(1.0);
    let tw = ((w as f32 * scale).round() as u32).clamp(1, max_side);
    let th = ((h as f32 * scale).round() as u32).clamp(1, max_side);
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for dy in 0..th {
        let sy0 = ((dy as f32 / th as f32) * h as f32) as u32;
        let sy1 = ((((dy + 1) as f32 / th as f32) * h as f32) as u32).max(sy0 + 1).min(h);
        for dx in 0..tw {
            let sx0 = ((dx as f32 / tw as f32) * w as f32) as u32;
            let sx1 = ((((dx + 1) as f32 / tw as f32) * w as f32) as u32).max(sx0 + 1).min(w);
            let mut sb = 0u32;
            let mut sg = 0u32;
            let mut sr = 0u32;
            let mut cnt = 0u32;
            let step_y = ((sy1 - sy0) / 4).max(1);
            let step_x = ((sx1 - sx0) / 4).max(1);
            let mut y = sy0;
            while y < sy1 {
                let mut x = sx0;
                while x < sx1 {
                    let off = ((y * w + x) * 4) as usize;
                    sb += bgra[off] as u32;
                    sg += bgra[off + 1] as u32;
                    sr += bgra[off + 2] as u32;
                    cnt += 1;
                    x += step_x;
                }
                y += step_y;
            }
            let doff = ((dy * tw + dx) * 4) as usize;
            let c = cnt.max(1);
            out[doff] = (sb / c) as u8;
            out[doff + 1] = (sg / c) as u8;
            out[doff + 2] = (sr / c) as u8;
            out[doff + 3] = 255;
        }
    }
    Some((tw, th, out))
}

/// Computes exact calendar days for `(year, month 1..=12)` using Sakamoto's algorithm:
/// returns `(first_weekday_0_sun, days_in_month)`.
pub fn calendar_month_layout(year: i32, month: u32) -> (u32, u32) {
    let m = month.clamp(1, 12);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => 30,
    };
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    if m < 3 {
        y -= 1;
    }
    let wd = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + 1).rem_euclid(7) as u32;
    (wd, days)
}

// =================================================================================================
// 6. Caffeinate / Keep Awake, Active Downloads Monitor & Webcam Privacy Indicator
// =================================================================================================

/// Enables or disables Windows sleep & display timeout prevention (`Caffeinate` / Keep Awake).
pub fn set_keep_awake(enabled: bool) {
    unsafe {
        if enabled {
            let _ = SetThreadExecutionState(
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
            );
        } else {
            let _ = SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveDownloadInfo {
    pub file_name: String,
    pub bytes: u64,
}

/// Cleans temporary browser download suffixes (`.crdownload`, `.part`, `.opdownload`, `.tmp`).
pub fn clean_download_display_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suf in [".crdownload", ".opdownload", ".part", ".download", ".tmp"] {
        if s.to_ascii_lowercase().ends_with(suf) && s.len() > suf.len() {
            let cut = s.len() - suf.len();
            if s.is_char_boundary(cut) {
                s.truncate(cut);
                break;
            }
        }
    }
    if s.is_empty() {
        raw.to_string()
    } else {
        s
    }
}

/// Scans `%USERPROFILE%\Downloads` non-recursively for an actively updating browser download
/// (modified within the last 12 seconds). Fast O(entries) metadata scan, zero file reads.
pub fn poll_active_downloads() -> Option<ActiveDownloadInfo> {
    let profile = std::env::var_os("USERPROFILE")?;
    let dl_dir = PathBuf::from(profile).join("Downloads");
    let rd = std::fs::read_dir(&dl_dir).ok()?;
    let now = SystemTime::now();
    let mut newest: Option<(SystemTime, ActiveDownloadInfo)> = None;
    for entry in rd.flatten().take(240) {
        let name_os = entry.file_name();
        let name = name_os.to_string_lossy();
        let low = name.to_ascii_lowercase();
        let is_partial = low.ends_with(".crdownload")
            || low.ends_with(".part")
            || low.ends_with(".opdownload")
            || low.ends_with(".download");
        if !is_partial {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(mtime) = meta.modified() else { continue };
        let age = now.duration_since(mtime).unwrap_or(Duration::from_secs(999));
        if age <= Duration::from_secs(12) {
            let info = ActiveDownloadInfo {
                file_name: clean_download_display_name(&name),
                bytes: meta.len(),
            };
            if newest.as_ref().is_none_or(|(t, _)| mtime > *t) {
                newest = Some((mtime, info));
            }
        }
    }
    newest.map(|(_, info)| info)
}

// =================================================================================================
// 7. Native Screen Drag Snip → Instant Phone Download QR Server (Zero External Crates)
// =================================================================================================

/// Local LAN HTTP server + instant Screen QR Scanner result for a freshly snipped screen area.
pub struct SnipQrServer {
    pub url: String,
    pub qr: QrMatrix,
    pub file_path: String,
    pub width: u32,
    pub height: u32,
    pub decoded_qr: Option<String>,
    pub ocr_text: Option<String>,
    pub preview_bgra: Option<(u32, u32, Vec<u8>)>,
    pub downloads: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl SnipQrServer {
    pub fn start(png_bytes: Vec<u8>, file_path: String, width: u32, height: u32) -> Option<Self> {
        let ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".to_string());
        let listener = TcpListener::bind("0.0.0.0:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        listener.set_nonblocking(true).ok()?;

        let url = format!("http://{}:{}/", ip, port);
        let qr = QrMatrix::encode_bytes(url.as_bytes())?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let downloads = Arc::new(AtomicU32::new(0));
        let dl_bg = Arc::clone(&downloads);
        let png_arc = Arc::new(png_bytes);
        let fname = Path::new(&file_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("AutumnDeck_Snip.png")
            .to_string();

        let handle = thread::Builder::new()
            .name("autumn-snip-qr".to_string())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let bytes = Arc::clone(&png_arc);
                            let dl = Arc::clone(&dl_bg);
                            let name = fname.clone();
                            let _ = thread::Builder::new()
                                .name("autumn-snip-http".to_string())
                                .spawn(move || {
                                    handle_snip_qr_http(stream, &bytes, &name, width, height, &dl);
                                });
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            })
            .ok()?;

        Some(Self {
            url,
            qr,
            file_path,
            width,
            height,
            decoded_qr: None,
            ocr_text: None,
            preview_bgra: None,
            downloads,
            stop,
            handle: Some(handle),
        })
    }

    pub fn download_count(&self) -> u32 {
        self.downloads.load(Ordering::Relaxed)
    }

    pub fn stop(&mut self) {
        // Instant non-blocking stop — never stalls the Notch UI thread!
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.handle.take();
    }
}

impl Drop for SnipQrServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_snip_qr_http(
    mut stream: TcpStream,
    png_bytes: &[u8],
    file_name: &str,
    width: u32,
    height: u32,
    downloads: &AtomicU32,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(12)));
    let mut buf = [0u8; 2048];
    let n = stream.read(&mut buf).unwrap_or(0);
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let req_line = req.lines().next().unwrap_or("");
    let path = req_line.split_whitespace().nth(1).unwrap_or("/");

    if path.starts_with("/download") {
        downloads.fetch_add(1, Ordering::Relaxed);
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            file_name,
            png_bytes.len()
        );
        let _ = stream.write_all(hdr.as_bytes());
        let _ = stream.write_all(png_bytes);
        return;
    }

    if path.starts_with("/snip.png") {
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            png_bytes.len()
        );
        let _ = stream.write_all(hdr.as_bytes());
        let _ = stream.write_all(png_bytes);
        return;
    }

    let kb = (png_bytes.len() as f64 / 1024.0).max(1.0);
    let html = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AutumnDeck Screen Snip</title>
<style>
body{{margin:0;background:#0b0d13;color:#f5f7ff;font-family:-apple-system,Segoe UI,Roboto,sans-serif;display:flex;min-height:100vh;align-items:center;justify-content:center;padding:18px;box-sizing:border-box}}
.card{{width:100%;max-width:520px;background:#151924;border:1px solid rgba(245,166,66,.35);border-radius:20px;padding:20px;box-shadow:0 20px 50px rgba(0,0,0,.55);text-align:center}}
h1{{margin:0 0 4px;font-size:19px;color:#f5a642}}
p{{margin:0 0 14px;color:#9aa6be;font-size:13px}}
img{{max-width:100%;max-height:60vh;border-radius:12px;border:1px solid rgba(255,255,255,.12);background:#000;display:block;margin:0 auto 14px}}
.btn{{display:block;width:100%;padding:14px;border-radius:12px;background:#f5a642;color:#111;font-weight:700;font-size:15px;text-decoration:none;box-sizing:border-box}}
</style></head><body><div class="card">
<h1>AutumnDeck Snip</h1>
<p>{} &times; {} px &bull; {:.0} KB PNG</p>
<img src="/snip.png" alt="Screen Snip">
<a class="btn" href="/download" download="{}">Save / Download Image</a>
</div></body></html>"#,
        width, height, kb, file_name
    );
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(resp.as_bytes());
}

/// Encodes a top-down 32-bit BGRA buffer into a compressed PNG using Windows WIC (`GUID_ContainerFormatPng`),
/// with a pure-Rust stored-DEFLATE PNG fallback so headless calls never fail.
pub fn encode_bgra_to_png(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || bgra.len() < (w as usize * h as usize * 4) {
        return None;
    }
    if let Some(bytes) = encode_bgra_to_png_wic(w, h, bgra) {
        return Some(bytes);
    }
    Some(encode_bgra_to_png_raw(w, h, bgra))
}

fn encode_bgra_to_png_wic(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).ok()?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
        let mut frame_opt = None;
        encoder.CreateNewFrame(&mut frame_opt, std::ptr::null_mut()).ok()?;
        let frame = frame_opt?;
        frame.Initialize(None).ok()?;
        frame.SetSize(w, h).ok()?;
        let mut pf = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut pf).ok()?;
        frame.WritePixels(h, w * 4, bgra).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        let hglob = GetHGlobalFromStream(&stream).ok()?;
        let sz = GlobalSize(hglob);
        if sz < 8 {
            return None;
        }
        let ptr = GlobalLock(hglob) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(ptr, sz).to_vec();
        let _ = GlobalUnlock(hglob);
        Some(out)
    }
}

fn encode_bgra_to_png_raw(w: u32, h: u32, bgra: &[u8]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if (c & 1) != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let mut crc_in = Vec::with_capacity(4 + body.len());
        crc_in.extend_from_slice(tag);
        crc_in.extend_from_slice(body);
        out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
    }

    let stride = w as usize * 4;
    let mut scan = Vec::with_capacity((1 + stride) * h as usize);
    for y in 0..h as usize {
        scan.push(0); // filter None
        let row = &bgra[y * stride..(y + 1) * stride];
        for px in row.chunks_exact(4) {
            scan.push(px[2]); // R
            scan.push(px[1]); // G
            scan.push(px[0]); // B
            scan.push(255);   // A
        }
    }
    // Wrap scanlines in valid stored zlib stream
    let mut z = Vec::with_capacity(scan.len() + 32);
    z.extend_from_slice(&[0x78, 0x01]);
    let mut a1: u32 = 1;
    let mut a2: u32 = 0;
    for &b in &scan {
        a1 = (a1 + b as u32) % 65521;
        a2 = (a2 + a1) % 65521;
    }
    let mut pos = 0usize;
    while pos < scan.len() {
        let len = (scan.len() - pos).min(65535);
        let last = if pos + len >= scan.len() { 1u8 } else { 0u8 };
        z.push(last);
        let l16 = len as u16;
        z.extend_from_slice(&l16.to_le_bytes());
        z.extend_from_slice(&(!l16).to_le_bytes());
        z.extend_from_slice(&scan[pos..pos + len]);
        pos += len;
    }
    z.extend_from_slice(&((a2 << 16) | a1).to_be_bytes());

    let mut out = Vec::with_capacity(z.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &z);
    push_chunk(&mut out, b"IEND", &[]);
    out
}

/// Copies a top-down 32-bit BGRA snip directly into the Windows clipboard (`CF_DIB`) for instant Ctrl+V.
pub fn copy_bgra_to_clipboard(w: u32, h: u32, bgra: &[u8]) -> bool {
    let row_bytes = w as usize * 4;
    if w == 0 || h == 0 || bgra.len() < row_bytes * h as usize {
        return false;
    }
    let hdr_sz = std::mem::size_of::<BITMAPINFOHEADER>();
    let total = hdr_sz + row_bytes * h as usize;
    unsafe {
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total) else {
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            return false;
        }
        let bmih = BITMAPINFOHEADER {
            biSize: hdr_sz as u32,
            biWidth: w as i32,
            biHeight: h as i32, // bottom-up DIB for maximum Windows app compatibility
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: (row_bytes * h as usize) as u32,
            ..Default::default()
        };
        std::ptr::copy_nonoverlapping(&bmih as *const _ as *const u8, ptr, hdr_sz);
        // Flip top-down -> bottom-up rows
        let dst_px = ptr.add(hdr_sz);
        for y in 0..h as usize {
            let src_row = &bgra[(h as usize - 1 - y) * row_bytes..(h as usize - y) * row_bytes];
            std::ptr::copy_nonoverlapping(src_row.as_ptr(), dst_px.add(y * row_bytes), row_bytes);
        }
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = !SetClipboardData(CF_DIB_FMT, hmem.0).is_null();
        let _ = CloseClipboard();
        ok
    }
}

static SNIP_OVERLAY_CLASS_ONCE: Once = Once::new();
const SNIP_OVERLAY_CLASS: PCWSTR = w!("AutumnDeckSnipQrOverlay");

struct SnipOverlayState {
    virt_w: i32,
    virt_h: i32,
    bright_dc: windows::Win32::Graphics::Gdi::HDC,
    dim_dc: windows::Win32::Graphics::Gdi::HDC,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    selection: Option<(i32, i32, i32, i32)>,
}

unsafe extern "system" fn snip_overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "notch_utils::snip_overlay_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || snip_overlay_wnd_proc_inner(hwnd, msg, wparam, lparam),
    )
}

unsafe fn snip_overlay_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SnipOverlayState;
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETCURSOR => {
            if let Ok(cur) = LoadCursorW(None, IDC_CROSS) {
                SetCursor(Some(cur));
            }
            return LRESULT(1);
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = ReleaseCapture();
                let _ = DestroyWindow(hwnd);
                PostQuitMessage(0);
                return LRESULT(0);
            }
        }
        WM_RBUTTONDOWN => {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                st.dragging = true;
                st.start_x = x;
                st.start_y = y;
                st.cur_x = x;
                st.cur_y = y;
                SetCapture(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                if st.dragging {
                    st.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    st.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                if st.dragging {
                    st.dragging = false;
                    let _ = ReleaseCapture();
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let x0 = st.start_x.min(x).clamp(0, st.virt_w);
                    let y0 = st.start_y.min(y).clamp(0, st.virt_h);
                    let x1 = st.start_x.max(x).clamp(0, st.virt_w);
                    let y1 = st.start_y.max(y).clamp(0, st.virt_h);
                    if x1 - x0 >= 12 && y1 - y0 >= 12 {
                        st.selection = Some((x0, y0, x1, y1));
                    }
                    let _ = DestroyWindow(hwnd);
                    PostQuitMessage(0);
                }
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let st = &*ptr;
                // Double-buffer into back DC to prevent any flicker while dragging
                let back_dc = CreateCompatibleDC(Some(hdc));
                let back_bmp = CreateCompatibleBitmap(hdc, st.virt_w, st.virt_h);
                let old_b = SelectObject(back_dc, HGDIOBJ(back_bmp.0));

                // 1. Dimmed frozen screen
                let _ = BitBlt(back_dc, 0, 0, st.virt_w, st.virt_h, Some(st.dim_dc), 0, 0, SRCCOPY);

                // 2. Bright crystal-clear cutout + crisp amber selection border + dimensions badge
                let font = CreateFontW(
                    -15,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    windows::Win32::Graphics::Gdi::FONT_CHARSET(0),
                    windows::Win32::Graphics::Gdi::FONT_OUTPUT_PRECISION(0),
                    windows::Win32::Graphics::Gdi::FONT_CLIP_PRECISION(0),
                    windows::Win32::Graphics::Gdi::FONT_QUALITY(5),
                    0,
                    w!("Segoe UI"),
                );
                let old_f = SelectObject(back_dc, HGDIOBJ(font.0));
                SetBkMode(back_dc, TRANSPARENT);

                if st.dragging {
                    let x0 = st.start_x.min(st.cur_x).clamp(0, st.virt_w);
                    let y0 = st.start_y.min(st.cur_y).clamp(0, st.virt_h);
                    let x1 = st.start_x.max(st.cur_x).clamp(0, st.virt_w);
                    let y1 = st.start_y.max(st.cur_y).clamp(0, st.virt_h);
                    let sw = x1 - x0;
                    let sh = y1 - y0;
                    if sw > 1 && sh > 1 {
                        let _ = BitBlt(back_dc, x0, y0, sw, sh, Some(st.bright_dc), x0, y0, SRCCOPY);
                        let br_gold = CreateSolidBrush(COLORREF(0x0042A6F5)); // BGR for #F5A642
                        let rc1 = RECT { left: x0, top: y0, right: x1, bottom: y1 };
                        let rc2 = RECT { left: x0 + 1, top: y0 + 1, right: x1 - 1, bottom: y1 - 1 };
                        let _ = FrameRect(back_dc, &rc1, br_gold);
                        let _ = FrameRect(back_dc, &rc2, br_gold);
                        let _ = DeleteObject(HGDIOBJ(br_gold.0));

                        // Dimensions pill above/inside top-left corner of selection
                        let mut dim_rc = RECT {
                            left: x0,
                            top: if y0 >= 30 { y0 - 28 } else { y0 + 6 },
                            right: x0 + 114,
                            bottom: if y0 >= 30 { y0 - 4 } else { y0 + 30 },
                        };
                        let br_pill = CreateSolidBrush(COLORREF(0x00181410));
                        let _ = FillRect(back_dc, &dim_rc, br_pill);
                        let _ = DeleteObject(HGDIOBJ(br_pill.0));
                        SetTextColor(back_dc, COLORREF(0x00FFFFFF));
                        let mut dim_w: Vec<u16> = format!("{} × {}", sw, sh).encode_utf16().collect();
                        let _ = DrawTextW(back_dc, &mut dim_w, &mut dim_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }
                } else {
                    // Clean top-center instruction pill before user starts dragging
                    let bw = 340;
                    let bx = (st.virt_w - bw) / 2;
                    let mut pill_rc = RECT { left: bx, top: 26, right: bx + bw, bottom: 60 };
                    let br_bg = CreateSolidBrush(COLORREF(0x001A1512));
                    let pen_g = CreatePen(PS_SOLID, 1, COLORREF(0x0042A6F5));
                    let old_br = SelectObject(back_dc, HGDIOBJ(br_bg.0));
                    let old_p = SelectObject(back_dc, HGDIOBJ(pen_g.0));
                    let _ = RoundRect(back_dc, pill_rc.left, pill_rc.top, pill_rc.right, pill_rc.bottom, 16, 16);
                    let _ = SelectObject(back_dc, old_br);
                    let _ = SelectObject(back_dc, old_p);
                    let _ = DeleteObject(HGDIOBJ(br_bg.0));
                    let _ = DeleteObject(HGDIOBJ(pen_g.0));
                    SetTextColor(back_dc, COLORREF(0x00F6F2EE));
                    let mut hint_w: Vec<u16> = "Drag over any QR code or screen area  •  Esc to cancel"
                        .encode_utf16()
                        .collect();
                    let _ = DrawTextW(back_dc, &mut hint_w, &mut pill_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }

                let _ = SelectObject(back_dc, old_f);
                let _ = DeleteObject(HGDIOBJ(font.0));

                let _ = BitBlt(hdc, 0, 0, st.virt_w, st.virt_h, Some(back_dc), 0, 0, SRCCOPY);
                let _ = SelectObject(back_dc, old_b);
                let _ = DeleteObject(HGDIOBJ(back_bmp.0));
                let _ = DeleteDC(back_dc);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Launches a non-blocking full-screen drag-snip overlay on a dedicated thread.
/// Once the user drags a box and releases, encodes the cropped screenshot to PNG, copies it to
/// clipboard, saves to Drop Shelf temp dir, starts `SnipQrServer`, and sends `Some(server)`.
pub fn spawn_screen_drag_snip_to_qr() -> mpsc::Receiver<Option<SnipQrServer>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("autumn-screen-snip".to_string())
        .spawn(move || {
            // Brief settle after SW_HIDE so DWM composites the hidden Notch off-screen before BitBlt
            thread::sleep(Duration::from_millis(120));
            let res = run_screen_drag_snip_blocking();
            let _ = tx.send(res);
        });
    rx
}

fn run_screen_drag_snip_blocking() -> Option<SnipQrServer> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hinst = GetModuleHandleW(None).ok()?;
        SNIP_OVERLAY_CLASS_ONCE.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(snip_overlay_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: SNIP_OVERLAY_CLASS,
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
        });

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            CoUninitialize();
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw,
                biHeight: -vh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let bright_dc = CreateCompatibleDC(Some(screen_dc));
        let mut bright_bits: *mut c_void = std::ptr::null_mut();
        let Ok(bright_bmp) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bright_bits, None, 0) else {
            let _ = DeleteDC(bright_dc);
            let _ = ReleaseDC(None, screen_dc);
            CoUninitialize();
            return None;
        };
        let old_bright = SelectObject(bright_dc, HGDIOBJ(bright_bmp.0));
        let _ = BitBlt(bright_dc, 0, 0, vw, vh, Some(screen_dc), vx, vy, SRCCOPY);

        // Pre-dimmed copy (48% brightness) for instant zero-flicker drag cutout rendering
        let dim_dc = CreateCompatibleDC(Some(screen_dc));
        let mut dim_bits: *mut c_void = std::ptr::null_mut();
        let Ok(dim_bmp) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut dim_bits, None, 0) else {
            let _ = SelectObject(bright_dc, old_bright);
            let _ = DeleteObject(HGDIOBJ(bright_bmp.0));
            let _ = DeleteDC(bright_dc);
            let _ = DeleteDC(dim_dc);
            let _ = ReleaseDC(None, screen_dc);
            CoUninitialize();
            return None;
        };
        let old_dim = SelectObject(dim_dc, HGDIOBJ(dim_bmp.0));
        let _ = ReleaseDC(None, screen_dc);

        let px_len = (vw as usize) * (vh as usize) * 4;
        let bright_slice = std::slice::from_raw_parts(bright_bits as *const u8, px_len);
        let dim_slice = std::slice::from_raw_parts_mut(dim_bits as *mut u8, px_len);
        for (src, dst) in bright_slice.chunks_exact(4).zip(dim_slice.chunks_exact_mut(4)) {
            dst[0] = ((src[0] as u16 * 118) >> 8) as u8;
            dst[1] = ((src[1] as u16 * 118) >> 8) as u8;
            dst[2] = ((src[2] as u16 * 118) >> 8) as u8;
            dst[3] = 255;
        }

        let mut state = Box::new(SnipOverlayState {
            virt_w: vw,
            virt_h: vh,
            bright_dc,
            dim_dc,
            dragging: false,
            start_x: 0,
            start_y: 0,
            cur_x: 0,
            cur_y: 0,
            selection: None,
        });

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            SNIP_OVERLAY_CLASS,
            w!("AutumnDeck Snip"),
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            Some(hinst.into()),
            None,
        );
        let selection = if let Ok(hw) = hwnd {
            SetWindowLongPtrW(hw, GWLP_USERDATA, &mut *state as *mut SnipOverlayState as isize);
            let _ = ShowWindow(hw, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(hw);
            let _ = InvalidateRect(Some(hw), None, false);

            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            state.selection
        } else {
            None
        };

        let result = if let Some((x0, y0, x1, y1)) = selection {
            let cw = (x1 - x0) as u32;
            let ch = (y1 - y0) as u32;
            let mut crop = vec![0u8; (cw as usize) * (ch as usize) * 4];
            let full_stride = (vw as usize) * 4;
            let crop_stride = (cw as usize) * 4;
            for row in 0..ch as usize {
                let src_off = (y0 as usize + row) * full_stride + (x0 as usize) * 4;
                let dst_off = row * crop_stride;
                crop[dst_off..dst_off + crop_stride]
                    .copy_from_slice(&bright_slice[src_off..src_off + crop_stride]);
                // Force opaque alpha so PNGs & clipboard viewers always show solid pixels
                for px in crop[dst_off..dst_off + crop_stride].chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
            let _ = copy_bgra_to_clipboard(cw, ch, &crop);
            let decoded_qr = decode_qr_from_bgra(cw, ch, &crop);
            let ocr_text = if decoded_qr.is_none() {
                crate::notch_pro::recognize_text_from_bgra(cw, ch, &crop)
            } else {
                None
            };
            let preview_bgra = downscale_bgra_preview(cw, ch, &crop, 96);
            encode_bgra_to_png(cw, ch, &crop).and_then(|png| {
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let path = save_drop_file(&format!("Snip_{}.png", ts), &png)?;
                let mut srv = SnipQrServer::start(png, path, cw, ch)?;
                srv.decoded_qr = decoded_qr;
                srv.ocr_text = ocr_text;
                srv.preview_bgra = preview_bgra;
                Some(srv)
            })
        } else {
            None
        };

        let _ = SelectObject(bright_dc, old_bright);
        let _ = SelectObject(dim_dc, old_dim);
        let _ = DeleteObject(HGDIOBJ(bright_bmp.0));
        let _ = DeleteObject(HGDIOBJ(dim_bmp.0));
        let _ = DeleteDC(bright_dc);
        let _ = DeleteDC(dim_dc);
        CoUninitialize();
        result
    }
}

/// Spawns the zero-flicker dim/bright desktop drag overlay and returns the selected screen-space
/// `RECT` (in virtual desktop coordinates) for `Rec Area` native H.264 MP4 recording.
pub fn spawn_screen_region_picker() -> mpsc::Receiver<Option<windows::Win32::Foundation::RECT>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("autumn-rec-region".to_string())
        .spawn(move || {
            // Brief settle after SW_HIDE so DWM composites the hidden Notch off-screen before BitBlt
            thread::sleep(Duration::from_millis(120));
            let res = run_screen_region_pick_blocking();
            let _ = tx.send(res);
        });
    rx
}

fn run_screen_region_pick_blocking() -> Option<windows::Win32::Foundation::RECT> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hinst = GetModuleHandleW(None).ok()?;
        SNIP_OVERLAY_CLASS_ONCE.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(snip_overlay_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: SNIP_OVERLAY_CLASS,
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
        });

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            CoUninitialize();
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw,
                biHeight: -vh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let bright_dc = CreateCompatibleDC(Some(screen_dc));
        let mut bright_bits: *mut c_void = std::ptr::null_mut();
        let Ok(bright_bmp) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bright_bits, None, 0) else {
            let _ = DeleteDC(bright_dc);
            let _ = ReleaseDC(None, screen_dc);
            CoUninitialize();
            return None;
        };
        let old_bright = SelectObject(bright_dc, HGDIOBJ(bright_bmp.0));
        let _ = BitBlt(bright_dc, 0, 0, vw, vh, Some(screen_dc), vx, vy, SRCCOPY);

        let dim_dc = CreateCompatibleDC(Some(screen_dc));
        let mut dim_bits: *mut c_void = std::ptr::null_mut();
        let Ok(dim_bmp) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut dim_bits, None, 0) else {
            let _ = SelectObject(bright_dc, old_bright);
            let _ = DeleteObject(HGDIOBJ(bright_bmp.0));
            let _ = DeleteDC(bright_dc);
            let _ = DeleteDC(dim_dc);
            let _ = ReleaseDC(None, screen_dc);
            CoUninitialize();
            return None;
        };
        let old_dim = SelectObject(dim_dc, HGDIOBJ(dim_bmp.0));
        let _ = ReleaseDC(None, screen_dc);

        let px_len = (vw as usize) * (vh as usize) * 4;
        let bright_slice = std::slice::from_raw_parts(bright_bits as *const u8, px_len);
        let dim_slice = std::slice::from_raw_parts_mut(dim_bits as *mut u8, px_len);
        for (src, dst) in bright_slice.chunks_exact(4).zip(dim_slice.chunks_exact_mut(4)) {
            dst[0] = ((src[0] as u16 * 118) >> 8) as u8;
            dst[1] = ((src[1] as u16 * 118) >> 8) as u8;
            dst[2] = ((src[2] as u16 * 118) >> 8) as u8;
            dst[3] = 255;
        }

        let mut state = Box::new(SnipOverlayState {
            virt_w: vw,
            virt_h: vh,
            bright_dc,
            dim_dc,
            dragging: false,
            start_x: 0,
            start_y: 0,
            cur_x: 0,
            cur_y: 0,
            selection: None,
        });

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            SNIP_OVERLAY_CLASS,
            w!("AutumnDeck Record Region"),
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            Some(hinst.into()),
            None,
        );
        let selection = if let Ok(hw) = hwnd {
            SetWindowLongPtrW(hw, GWLP_USERDATA, &mut *state as *mut SnipOverlayState as isize);
            let _ = ShowWindow(hw, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(hw);
            let _ = InvalidateRect(Some(hw), None, false);

            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            state.selection
        } else {
            None
        };

        let _ = SelectObject(bright_dc, old_bright);
        let _ = SelectObject(dim_dc, old_dim);
        let _ = DeleteObject(HGDIOBJ(bright_bmp.0));
        let _ = DeleteObject(HGDIOBJ(dim_bmp.0));
        let _ = DeleteDC(bright_dc);
        let _ = DeleteDC(dim_dc);
        CoUninitialize();

        selection.map(|(x0, y0, x1, y1)| windows::Win32::Foundation::RECT {
            left: vx + x0,
            top: vy + y0,
            right: vx + x1,
            bottom: vy + y1,
        })
    }
}

// =================================================================================================
// 8. Pure-Rust ISO/IEC 18004 Screen QR Code Scanner & Decoder (Versions 1..=10, L/M/Q/H, RS EC)
// =================================================================================================

/// Decodes a QR code directly from a cropped 32-bit BGRA screen snip (`w × h`).
/// Supports Versions 1..=10 (21×21 to 57×57), EC levels L/M/Q/H, all 8 masks, Numeric/Alphanumeric/
/// Byte/UTF-8/ECI payloads, any 90° orientation, inverted dark-mode QR codes, and full GF(256)
/// Berlekamp-Massey + Chien + Forney Reed-Solomon error correction.
pub fn decode_qr_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Option<String> {
    let wi = w as usize;
    let hi = h as usize;
    if wi < 21 || hi < 21 || bgra.len() < wi * hi * 4 {
        return None;
    }
    let mut gray = Vec::with_capacity(wi * hi);
    for px in bgra[..wi * hi * 4].chunks_exact(4) {
        let lum = ((77u32 * px[2] as u32 + 150u32 * px[1] as u32 + 29u32 * px[0] as u32) >> 8) as u8;
        gray.push(lum);
    }
    let otsu = compute_otsu_threshold(&gray);

    // Pass 0: Standard Otsu binarization (dark modules < otsu)
    let bin_otsu: Vec<bool> = gray.iter().map(|&g| g < otsu).collect();
    if let Some(s) = decode_qr_from_binary(wi, hi, &bin_otsu) {
        return Some(s);
    }

    // Pass 1: Scale-adaptive local box-mean threshold (handles shadows, gradients, 4K scales & tinted cards)
    let adapt_r = (wi.min(hi) / 8).clamp(15, 64);
    let bin_adapt = adaptive_binarize(wi, hi, &gray, adapt_r, 10);
    if let Some(s) = decode_qr_from_binary(wi, hi, &bin_adapt) {
        return Some(s);
    }

    // Pass 2: Neutral mid-luminance threshold (fast rescue when a dark browser surround skews Otsu)
    if otsu.abs_diff(128) > 18 {
        let bin_mid: Vec<bool> = gray.iter().map(|&g| g < 128).collect();
        if let Some(s) = decode_qr_from_binary(wi, hi, &bin_mid) {
            return Some(s);
        }
    }

    // Pass 3: Inverted Otsu (handles white-on-black dark-mode QR codes)
    let bin_inv: Vec<bool> = gray.iter().map(|&g| g > otsu).collect();
    if let Some(s) = decode_qr_from_binary(wi, hi, &bin_inv) {
        return Some(s);
    }
    None
}

fn compute_otsu_threshold(gray: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &g in gray {
        hist[g as usize] += 1;
    }
    let total = gray.len() as f64;
    let mut sum_all = 0.0f64;
    for (i, &c) in hist.iter().enumerate() {
        sum_all += (i as f64) * (c as f64);
    }
    let mut sum_b = 0.0f64;
    let mut w_b = 0.0f64;
    let mut best_var = -1.0f64;
    let mut best_t = 128u8;
    for t in 0..256 {
        w_b += hist[t] as f64;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += (t as f64) * (hist[t] as f64);
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let diff = m_b - m_f;
        let var = w_b * w_f * diff * diff;
        if var > best_var {
            best_var = var;
            best_t = t as u8;
        }
    }
    best_t.clamp(24, 232)
}

fn adaptive_binarize(w: usize, h: usize, gray: &[u8], radius: usize, bias: i32) -> Vec<bool> {
    let mut integ = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row_sum = 0u64;
        for x in 0..w {
            row_sum += gray[y * w + x] as u64;
            integ[(y + 1) * (w + 1) + (x + 1)] = integ[y * (w + 1) + (x + 1)] + row_sum;
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius + 1).min(h);
        for x in 0..w {
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius + 1).min(w);
            let sum = integ[y1 * (w + 1) + x1] + integ[y0 * (w + 1) + x0]
                - integ[y0 * (w + 1) + x1]
                - integ[y1 * (w + 1) + x0];
            let area = ((x1 - x0) * (y1 - y0)) as u64;
            let mean = (sum / area.max(1)) as i32;
            out[y * w + x] = (gray[y * w + x] as i32) + bias < mean;
        }
    }
    out
}

#[derive(Clone, Debug)]
struct FinderCluster {
    x: f32,
    y: f32,
    unit: f32,
    count: u32,
}

fn check_finder_ratio(runs: &[u32; 5]) -> Option<f32> {
    let total: u32 = runs.iter().sum();
    if total < 7 {
        return None;
    }
    let u = total as f32 / 7.0;
    let tol = u * 0.65 + 0.5;
    if (runs[0] as f32 - u).abs() <= tol
        && (runs[1] as f32 - u).abs() <= tol
        && (runs[2] as f32 - 3.0 * u).abs() <= tol * 2.2
        && (runs[3] as f32 - u).abs() <= tol
        && (runs[4] as f32 - u).abs() <= tol
    {
        Some(u)
    } else {
        None
    }
}

fn cross_check_vertical(w: usize, h: usize, bin: &[bool], cx: usize, start_y: usize, max_count: u32, orig_total: u32) -> Option<(f32, f32)> {
    let mut runs = [0u32; 5];
    let mut y = start_y as isize;
    while y >= 0 && bin[y as usize * w + cx] {
        runs[2] += 1;
        y -= 1;
    }
    if y < 0 || runs[2] == 0 {
        return None;
    }
    while y >= 0 && !bin[y as usize * w + cx] && runs[1] <= max_count {
        runs[1] += 1;
        y -= 1;
    }
    if y < 0 || runs[1] == 0 || runs[1] > max_count {
        return None;
    }
    while y >= 0 && bin[y as usize * w + cx] && runs[0] <= max_count {
        runs[0] += 1;
        y -= 1;
    }
    if runs[0] == 0 || runs[0] > max_count {
        return None;
    }
    let mut y2 = start_y + 1;
    while y2 < h && bin[y2 * w + cx] {
        runs[2] += 1;
        y2 += 1;
    }
    if y2 >= h {
        return None;
    }
    while y2 < h && !bin[y2 * w + cx] && runs[3] <= max_count {
        runs[3] += 1;
        y2 += 1;
    }
    if y2 >= h || runs[3] == 0 || runs[3] > max_count {
        return None;
    }
    while y2 < h && bin[y2 * w + cx] && runs[4] <= max_count {
        runs[4] += 1;
        y2 += 1;
    }
    if runs[4] == 0 || runs[4] > max_count {
        return None;
    }
    let v_total: u32 = runs.iter().sum();
    if 5 * v_total.abs_diff(orig_total) >= 2 * orig_total {
        return None;
    }
    let u = check_finder_ratio(&runs)?;
    let cy = y2 as f32 - runs[4] as f32 - runs[3] as f32 - (runs[2] as f32) * 0.5;
    Some((cy, u))
}

fn cross_check_horizontal(w: usize, bin: &[bool], start_x: usize, cy: usize, max_count: u32, orig_total: u32) -> Option<(f32, f32)> {
    let row = &bin[cy * w..(cy + 1) * w];
    let mut runs = [0u32; 5];
    let mut x = start_x as isize;
    while x >= 0 && row[x as usize] {
        runs[2] += 1;
        x -= 1;
    }
    if x < 0 || runs[2] == 0 {
        return None;
    }
    while x >= 0 && !row[x as usize] && runs[1] <= max_count {
        runs[1] += 1;
        x -= 1;
    }
    if x < 0 || runs[1] == 0 || runs[1] > max_count {
        return None;
    }
    while x >= 0 && row[x as usize] && runs[0] <= max_count {
        runs[0] += 1;
        x -= 1;
    }
    if runs[0] == 0 || runs[0] > max_count {
        return None;
    }
    let mut x2 = start_x + 1;
    while x2 < w && row[x2] {
        runs[2] += 1;
        x2 += 1;
    }
    if x2 >= w {
        return None;
    }
    while x2 < w && !row[x2] && runs[3] <= max_count {
        runs[3] += 1;
        x2 += 1;
    }
    if x2 >= w || runs[3] == 0 || runs[3] > max_count {
        return None;
    }
    while x2 < w && row[x2] && runs[4] <= max_count {
        runs[4] += 1;
        x2 += 1;
    }
    if runs[4] == 0 || runs[4] > max_count {
        return None;
    }
    let h_total: u32 = runs.iter().sum();
    if 5 * h_total.abs_diff(orig_total) >= 2 * orig_total {
        return None;
    }
    let u = check_finder_ratio(&runs)?;
    let cx = x2 as f32 - runs[4] as f32 - runs[3] as f32 - (runs[2] as f32) * 0.5;
    Some((cx, u))
}

fn find_finder_clusters(w: usize, h: usize, bin: &[bool]) -> Vec<FinderCluster> {
    let mut clusters: Vec<FinderCluster> = Vec::new();
    let step = if h > 520 { 2 } else { 1 };
    let mut y = 0usize;
    while y < h {
        let row = &bin[y * w..(y + 1) * w];
        let mut runs = [0u32; 5];
        let mut state = 0usize; // 0=D, 1=L, 2=D, 3=L, 4=D
        for x in 0..=w {
            let dark = if x < w { row[x] } else { false };
            if dark {
                if state % 2 == 1 {
                    state += 1;
                }
                runs[state] += 1;
            } else {
                if state % 2 == 0 {
                    if state == 4 {
                        if let Some(u_h) = check_finder_ratio(&runs) {
                            let total: u32 = runs.iter().sum();
                            let cx_est = x as f32 - runs[4] as f32 - runs[3] as f32 - runs[2] as f32 * 0.5;
                            let cx_i = (cx_est.round() as isize).clamp(0, w as isize - 1) as usize;
                            if let Some((cy, u_v)) = cross_check_vertical(w, h, bin, cx_i, y, runs[2], total) {
                                let cy_i = (cy.round() as isize).clamp(0, h as isize - 1) as usize;
                                if let Some((cx, u_h2)) = cross_check_horizontal(w, bin, cx_i, cy_i, runs[2], total) {
                                    let unit = (u_h + u_v + u_h2) / 3.0;
                                    // Merge into existing nearby cluster
                                    let mut merged = false;
                                    for c in &mut clusters {
                                        let tol = (c.unit.max(unit) * 2.4).max(4.0);
                                        if (c.x - cx).abs() <= tol && (c.y - cy).abs() <= tol && (c.unit - unit).abs() <= c.unit.max(unit) * 0.55 {
                                            let n = c.count as f32;
                                            c.x = (c.x * n + cx) / (n + 1.0);
                                            c.y = (c.y * n + cy) / (n + 1.0);
                                            c.unit = (c.unit * n + unit) / (n + 1.0);
                                            c.count += 1;
                                            merged = true;
                                            break;
                                        }
                                    }
                                    if !merged {
                                        clusters.push(FinderCluster { x: cx, y: cy, unit, count: 1 });
                                    }
                                }
                            }
                        }
                        runs[0] = runs[2];
                        runs[1] = runs[3];
                        runs[2] = runs[4];
                        runs[3] = 1;
                        runs[4] = 0;
                        state = 3;
                    } else {
                        state += 1;
                        runs[state] += 1;
                    }
                } else {
                    runs[state] += 1;
                }
            }
        }
        y += step;
    }
    clusters.sort_by(|a, b| b.count.cmp(&a.count));
    clusters.truncate(8);
    clusters
}

fn decode_qr_from_binary(w: usize, h: usize, bin: &[bool]) -> Option<String> {
    let clusters = find_finder_clusters(w, h, bin);
    if clusters.len() < 3 {
        return None;
    }
    let n_c = clusters.len();
    for i in 0..n_c {
        for j in (i + 1)..n_c {
            for k in (j + 1)..n_c {
                let pts = [&clusters[i], &clusters[j], &clusters[k]];
                let d01 = ((pts[0].x - pts[1].x).powi(2) + (pts[0].y - pts[1].y).powi(2)).sqrt();
                let d12 = ((pts[1].x - pts[2].x).powi(2) + (pts[1].y - pts[2].y).powi(2)).sqrt();
                let d20 = ((pts[2].x - pts[0].x).powi(2) + (pts[2].y - pts[0].y).powi(2)).sqrt();
                // Longest edge is the hypotenuse opposite TL!
                let (tl, a, b) = if d12 >= d01 && d12 >= d20 {
                    (pts[0], pts[1], pts[2])
                } else if d20 >= d01 && d20 >= d12 {
                    (pts[1], pts[0], pts[2])
                } else {
                    (pts[2], pts[0], pts[1])
                };
                let vx1 = a.x - tl.x;
                let vy1 = a.y - tl.y;
                let vx2 = b.x - tl.x;
                let vy2 = b.y - tl.y;
                let len1 = (vx1 * vx1 + vy1 * vy1).sqrt();
                let len2 = (vx2 * vx2 + vy2 * vy2).sqrt();
                if len1 < 10.0 || len2 < 10.0 {
                    continue;
                }
                let ratio = len1.max(len2) / len1.min(len2);
                if ratio > 1.28 {
                    continue;
                }
                let cos_ang = (vx1 * vx2 + vy1 * vy2) / (len1 * len2);
                if cos_ang.abs() > 0.30 {
                    continue;
                }
                // Cross product (TR - TL) x (BL - TL) > 0 in screen coords (+X right, +Y down)
                let cross = vx1 * vy2 - vy1 * vx2;
                let (tr, bl) = if cross > 0.0 { (a, b) } else { (b, a) };
                let unit = (tl.unit + tr.unit + bl.unit) / 3.0;
                if unit < 0.8 {
                    continue;
                }
                let avg_span = (len1 + len2) * 0.5;
                let dim_est = (avg_span / unit).round() as isize + 7;
                // Try nearest valid QR versions 1..=10 (dimensions 21, 25, ..., 57)
                let mut cand_vers: Vec<usize> = (1..=10)
                    .filter(|&v| {
                        let dim = (21 + 4 * (v - 1)) as isize;
                        (dim - dim_est).abs() <= 5
                    })
                    .collect();
                cand_vers.sort_by_key(|&v| ((21 + 4 * (v - 1)) as isize - dim_est).abs());

                for ver in cand_vers {
                    let dim = 21 + 4 * (ver - 1);
                    let grid = sample_qr_grid(w, h, bin, dim, (tl.x, tl.y), (tr.x, tr.y), (bl.x, bl.y), unit);
                    if let Some(txt) = decode_qr_grid(ver, &grid) {
                        return Some(txt);
                    }
                }
            }
        }
    }
    None
}

fn sample_qr_grid(
    w: usize,
    h: usize,
    bin: &[bool],
    dim: usize,
    tl: (f32, f32),
    tr: (f32, f32),
    bl: (f32, f32),
    unit: f32,
) -> Vec<bool> {
    let span = (dim - 7) as f32;
    let ux = (tr.0 - tl.0) / span;
    let uy = (tr.1 - tl.1) / span;
    let vx = (bl.0 - tl.0) / span;
    let vy = (bl.1 - tl.1) / span;
    let sub = (unit * 0.18).min(1.5);
    let offsets: [(f32, f32); 5] = [(0.0, 0.0), (-sub, 0.0), (sub, 0.0), (0.0, -sub), (0.0, sub)];
    let mut grid = vec![false; dim * dim];
    for my in 0..dim {
        let fy = my as f32 - 3.0;
        for mx in 0..dim {
            let fx = mx as f32 - 3.0;
            let px = tl.0 + fx * ux + fy * vx;
            let py = tl.1 + fx * uy + fy * vy;
            let mut votes = 0u32;
            for &(ox, oy) in &offsets {
                let ix = ((px + ox).round() as isize).clamp(0, w as isize - 1) as usize;
                let iy = ((py + oy).round() as isize).clamp(0, h as isize - 1) as usize;
                if bin[iy * w + ix] {
                    votes += 1;
                }
            }
            grid[my * dim + mx] = votes >= 3;
        }
    }
    grid
}

fn read_format_info(grid: &[bool], dim: usize) -> Option<(u8, u8)> {
    let coords1 = [
        (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
        (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    ];
    let mut f1 = 0u16;
    for (i, &(x, y)) in coords1.iter().enumerate() {
        if grid[y * dim + x] {
            f1 |= 1u16 << i;
        }
    }
    let mut f2 = 0u16;
    for i in 0..7 {
        if grid[(dim - 1 - i) * dim + 8] {
            f2 |= 1u16 << (14 - i);
        }
    }
    for i in 0..8 {
        if grid[8 * dim + (dim - 8 + i)] {
            f2 |= 1u16 << (7 - i);
        }
    }

    let mut best: Option<(u32, u8, u8)> = None;
    for ec_bits in 0u8..4 {
        for mask in 0u8..8 {
            let valid = qr_format_bits(ec_bits as u16, mask);
            let d1 = (f1 ^ valid).count_ones();
            let d2 = (f2 ^ valid).count_ones();
            let d = d1.min(d2);
            if d <= 3 && best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, ec_bits, mask));
            }
        }
    }
    best.map(|(_, ec, m)| (ec, m))
}

fn qr_alignment_centers(ver: usize) -> &'static [usize] {
    match ver {
        2 => &[6, 18],
        3 => &[6, 22],
        4 => &[6, 26],
        5 => &[6, 30],
        6 => &[6, 34],
        7 => &[6, 22, 38],
        8 => &[6, 24, 42],
        9 => &[6, 26, 46],
        10 => &[6, 28, 50],
        _ => &[],
    }
}

/// Returns `(ec_per_block, g1_blocks, g1_data_cw, g2_blocks, g2_data_cw)` for Version `1..=10` & `ec_bits` (`1=L, 0=M, 3=Q, 2=H`).
fn qr_rs_spec(ver: usize, ec_bits: u8) -> Option<(usize, usize, usize, usize, usize)> {
    // Index: 0=L, 1=M, 2=Q, 3=H
    let ec_i = match ec_bits {
        0b01 => 0,
        0b00 => 1,
        0b11 => 2,
        0b10 => 3,
        _ => return None,
    };
    const TABLE: [[(usize, usize, usize, usize, usize); 4]; 10] = [
        [(7, 1, 19, 0, 0), (10, 1, 16, 0, 0), (13, 1, 13, 0, 0), (17, 1, 9, 0, 0)],   // V1
        [(10, 1, 34, 0, 0), (16, 1, 28, 0, 0), (22, 1, 22, 0, 0), (28, 1, 16, 0, 0)], // V2
        [(15, 1, 55, 0, 0), (26, 1, 44, 0, 0), (18, 2, 17, 0, 0), (22, 2, 13, 0, 0)], // V3
        [(20, 1, 80, 0, 0), (18, 2, 32, 0, 0), (26, 2, 24, 0, 0), (16, 4, 9, 0, 0)],  // V4
        [(26, 1, 108, 0, 0), (24, 2, 43, 0, 0), (18, 2, 15, 2, 16), (22, 2, 11, 2, 12)], // V5
        [(18, 2, 68, 0, 0), (16, 4, 27, 0, 0), (24, 4, 19, 0, 0), (28, 4, 15, 0, 0)], // V6
        [(20, 2, 78, 0, 0), (18, 4, 31, 0, 0), (18, 2, 14, 4, 15), (26, 4, 13, 1, 14)], // V7
        [(24, 2, 97, 0, 0), (22, 2, 38, 2, 39), (22, 4, 18, 2, 19), (26, 4, 14, 2, 15)], // V8
        [(30, 2, 116, 0, 0), (22, 3, 36, 2, 37), (20, 4, 16, 4, 17), (24, 4, 12, 4, 13)], // V9
        [(18, 2, 68, 2, 69), (26, 4, 43, 1, 44), (24, 6, 19, 2, 20), (28, 6, 15, 2, 16)], // V10
    ];
    TABLE.get(ver.checked_sub(1)?).map(|row| row[ec_i])
}

fn build_function_mask(ver: usize, dim: usize) -> Vec<bool> {
    let mut is_func = vec![false; dim * dim];
    let mut mark_box = |x0: isize, y0: isize, x1: isize, y1: isize| {
        for y in y0.max(0)..=y1.min(dim as isize - 1) {
            for x in x0.max(0)..=x1.min(dim as isize - 1) {
                is_func[y as usize * dim + x as usize] = true;
            }
        }
    };
    // 3 finders + separators
    mark_box(0, 0, 8, 8);
    mark_box(dim as isize - 8, 0, dim as isize - 1, 8);
    mark_box(0, dim as isize - 8, 8, dim as isize - 1);
    // Timing strips
    mark_box(0, 6, dim as isize - 1, 6);
    mark_box(6, 0, 6, dim as isize - 1);
    // Alignment patterns
    let centers = qr_alignment_centers(ver);
    for &cy in centers {
        for &cx in centers {
            let overlaps_finder = (cx <= 8 && cy <= 8)
                || (cx >= dim - 9 && cy <= 8)
                || (cx <= 8 && cy >= dim - 9);
            if !overlaps_finder {
                mark_box(cx as isize - 2, cy as isize - 2, cx as isize + 2, cy as isize + 2);
            }
        }
    }
    // Version information blocks (V7+)
    if ver >= 7 {
        mark_box(0, dim as isize - 11, 5, dim as isize - 9);
        mark_box(dim as isize - 11, 0, dim as isize - 9, 5);
    }
    is_func
}

fn rs_correct_block(block: &mut [u8], ec_len: usize) -> bool {
    let n = block.len();
    if ec_len == 0 || ec_len >= n {
        return false;
    }
    // Build GF(256) exp/log tables for poly 0x11D
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut v = 1u8;
    for i in 0..255 {
        exp[i] = v;
        exp[i + 255] = v;
        log[v as usize] = i as u8;
        v = gf_mul(v, 2);
    }
    let gmul = |a: u8, b: u8| -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            exp[log[a as usize] as usize + log[b as usize] as usize]
        }
    };
    let ginv = |a: u8| -> u8 { exp[255 - log[a as usize] as usize] };

    // 1. Syndromes S_i = C(alpha^i)
    let mut syn = vec![0u8; ec_len];
    let mut has_err = false;
    for i in 0..ec_len {
        let root = exp[i];
        let mut s = 0u8;
        for &c in block.iter() {
            s = gmul(s, root) ^ c;
        }
        syn[i] = s;
        if s != 0 {
            has_err = true;
        }
    }
    if !has_err {
        return true;
    }

    // 2. Berlekamp-Massey for error locator Lambda(x)
    let mut c_poly = vec![0u8; ec_len + 1];
    let mut b_poly = vec![0u8; ec_len + 1];
    c_poly[0] = 1;
    b_poly[0] = 1;
    let mut l_deg = 0usize;
    let mut m_shift = 1usize;
    let mut b_disc = 1u8;

    for n_step in 0..ec_len {
        let mut d = syn[n_step];
        for i in 1..=l_deg {
            d ^= gmul(c_poly[i], syn[n_step - i]);
        }
        if d == 0 {
            m_shift += 1;
        } else {
            let t_poly = c_poly.clone();
            let coef = gmul(d, ginv(b_disc));
            for i in 0..=(ec_len - m_shift) {
                c_poly[i + m_shift] ^= gmul(coef, b_poly[i]);
            }
            if 2 * l_deg <= n_step {
                l_deg = n_step + 1 - l_deg;
                b_poly = t_poly;
                b_disc = d;
                m_shift = 1;
            } else {
                m_shift += 1;
            }
        }
    }
    if l_deg == 0 || 2 * l_deg > ec_len {
        return false;
    }

    // 3. Chien search for error positions
    let mut err_pos = Vec::with_capacity(l_deg);
    for p in 0..n {
        let pow = n - 1 - p;
        let x_inv = exp[(255 - (pow % 255)) % 255];
        let mut val = c_poly[0];
        let mut x_pow = x_inv;
        for i in 1..=l_deg {
            val ^= gmul(c_poly[i], x_pow);
            x_pow = gmul(x_pow, x_inv);
        }
        if val == 0 {
            err_pos.push((p, pow));
        }
    }
    if err_pos.len() != l_deg {
        return false;
    }

    // 4. Error evaluator Omega(x) = (S(x) * Lambda(x)) mod x^ec_len
    let mut omega = vec![0u8; ec_len];
    for i in 0..ec_len {
        let mut acc = 0u8;
        for j in 0..=l_deg.min(i) {
            acc ^= gmul(syn[i - j], c_poly[j]);
        }
        omega[i] = acc;
    }

    // 5. Forney magnitudes & apply corrections
    for (p, pow) in err_pos {
        let x_k = exp[pow % 255];
        let x_inv = exp[(255 - (pow % 255)) % 255];
        let mut num = 0u8;
        let mut xp = 1u8;
        for &o in &omega {
            num ^= gmul(o, xp);
            xp = gmul(xp, x_inv);
        }
        // Formal derivative Lambda'(x_inv) (only odd terms survive in GF(2^m))
        let mut den = 0u8;
        let mut xp2 = 1u8;
        let x_inv2 = gmul(x_inv, x_inv);
        let mut idx = 1usize;
        while idx <= l_deg {
            den ^= gmul(c_poly[idx], xp2);
            xp2 = gmul(xp2, x_inv2);
            idx += 2;
        }
        if den == 0 {
            return false;
        }
        let mag = gmul(x_k, gmul(num, ginv(den)));
        block[p] ^= mag;
    }

    // 6. Final syndrome re-verification
    for i in 0..ec_len {
        let root = exp[i];
        let mut s = 0u8;
        for &c in block.iter() {
            s = gmul(s, root) ^ c;
        }
        if s != 0 {
            return false;
        }
    }
    true
}

fn decode_qr_grid(ver: usize, grid: &[bool]) -> Option<String> {
    let dim = 21 + 4 * (ver - 1);
    if grid.len() != dim * dim {
        return None;
    }
    let (ec_bits, mask) = read_format_info(grid, dim)?;
    let (ec_per_blk, g1_cnt, g1_data, g2_cnt, g2_data) = qr_rs_spec(ver, ec_bits)?;
    let total_cw = g1_cnt * (g1_data + ec_per_blk) + g2_cnt * (g2_data + ec_per_blk);
    let is_func = build_function_mask(ver, dim);

    // Read raw unmasked codewords in standard zig-zag order
    let mut raw_cw = Vec::with_capacity(total_cw);
    let mut cur_byte = 0u8;
    let mut bits_in_byte = 0u8;
    let mut col = dim as isize - 1;
    let mut upward = true;
    while col >= 1 && raw_cw.len() < total_cw {
        if col == 6 {
            col -= 1;
        }
        for step in 0..dim {
            let row = if upward { dim - 1 - step } else { step };
            for dc in 0..2 {
                let x = (col - dc) as usize;
                let idx = row * dim + x;
                if !is_func[idx] {
                    let mut bit = grid[idx];
                    if qr_mask_cond(mask, x, row) {
                        bit = !bit;
                    }
                    cur_byte = (cur_byte << 1) | (bit as u8);
                    bits_in_byte += 1;
                    if bits_in_byte == 8 {
                        raw_cw.push(cur_byte);
                        cur_byte = 0;
                        bits_in_byte = 0;
                        if raw_cw.len() == total_cw {
                            break;
                        }
                    }
                }
            }
            if raw_cw.len() == total_cw {
                break;
            }
        }
        upward = !upward;
        col -= 2;
    }
    if raw_cw.len() < total_cw {
        return None;
    }

    // De-interleave RS blocks
    let total_blocks = g1_cnt + g2_cnt;
    let mut blocks: Vec<(usize, Vec<u8>)> = Vec::with_capacity(total_blocks);
    for _ in 0..g1_cnt {
        blocks.push((g1_data, Vec::with_capacity(g1_data + ec_per_blk)));
    }
    for _ in 0..g2_cnt {
        blocks.push((g2_data, Vec::with_capacity(g2_data + ec_per_blk)));
    }
    let max_data = g1_data.max(g2_data);
    let mut pos = 0usize;
    for d in 0..max_data {
        for (dlen, buf) in &mut blocks {
            if d < *dlen {
                buf.push(raw_cw[pos]);
                pos += 1;
            }
        }
    }
    for _ in 0..ec_per_blk {
        for (_, buf) in &mut blocks {
            buf.push(raw_cw[pos]);
            pos += 1;
        }
    }

    // Correct every block via Reed-Solomon and concatenate data bytes
    let mut data_bytes = Vec::new();
    for (dlen, mut blk) in blocks {
        if !rs_correct_block(&mut blk, ec_per_blk) {
            return None;
        }
        data_bytes.extend_from_slice(&blk[..dlen]);
    }
    decode_qr_bitstream(ver, &data_bytes)
}

fn decode_qr_bitstream(ver: usize, data: &[u8]) -> Option<String> {
    let total_bits = data.len() * 8;
    let mut bit_pos = 0usize;
    let read_bits = |pos: &mut usize, n: usize| -> Option<u32> {
        if *pos + n > total_bits {
            return None;
        }
        let mut val = 0u32;
        for _ in 0..n {
            let b = (data[*pos / 8] >> (7 - (*pos % 8))) & 1;
            val = (val << 1) | (b as u32);
            *pos += 1;
        }
        Some(val)
    };

    let mut out_bytes: Vec<u8> = Vec::new();
    let mut out_str = String::new();
    const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

    while bit_pos + 4 <= total_bits {
        let mode = read_bits(&mut bit_pos, 4)?;
        match mode {
            0b0000 => break, // Terminator
            0b0001 => {
                // Numeric mode
                if !out_bytes.is_empty() {
                    out_str.push_str(&String::from_utf8_lossy(&out_bytes));
                    out_bytes.clear();
                }
                let cc_bits = if ver <= 9 { 10 } else { 12 };
                let mut rem = read_bits(&mut bit_pos, cc_bits)? as usize;
                while rem >= 3 {
                    let v = read_bits(&mut bit_pos, 10)?;
                    if v > 999 {
                        return None;
                    }
                    out_str.push_str(&format!("{:03}", v));
                    rem -= 3;
                }
                if rem == 2 {
                    let v = read_bits(&mut bit_pos, 7)?;
                    if v > 99 {
                        return None;
                    }
                    out_str.push_str(&format!("{:02}", v));
                } else if rem == 1 {
                    let v = read_bits(&mut bit_pos, 4)?;
                    if v > 9 {
                        return None;
                    }
                    out_str.push_str(&format!("{}", v));
                }
            }
            0b0010 => {
                // Alphanumeric mode
                if !out_bytes.is_empty() {
                    out_str.push_str(&String::from_utf8_lossy(&out_bytes));
                    out_bytes.clear();
                }
                let cc_bits = if ver <= 9 { 9 } else { 11 };
                let mut rem = read_bits(&mut bit_pos, cc_bits)? as usize;
                while rem >= 2 {
                    let v = read_bits(&mut bit_pos, 11)? as usize;
                    let a = v / 45;
                    let b = v % 45;
                    out_str.push(*ALNUM.get(a)? as char);
                    out_str.push(*ALNUM.get(b)? as char);
                    rem -= 2;
                }
                if rem == 1 {
                    let v = read_bits(&mut bit_pos, 6)? as usize;
                    out_str.push(*ALNUM.get(v)? as char);
                }
            }
            0b0100 => {
                // Byte mode
                let cc_bits = if ver <= 9 { 8 } else { 16 };
                let count = read_bits(&mut bit_pos, cc_bits)? as usize;
                for _ in 0..count {
                    out_bytes.push(read_bits(&mut bit_pos, 8)? as u8);
                }
            }
            0b0111 => {
                // ECI header
                let first = read_bits(&mut bit_pos, 8)?;
                if (first & 0x80) != 0 {
                    if (first & 0x40) == 0 {
                        let _ = read_bits(&mut bit_pos, 8)?;
                    } else {
                        let _ = read_bits(&mut bit_pos, 16)?;
                    }
                }
            }
            _ => return None,
        }
    }
    if !out_bytes.is_empty() {
        out_str.push_str(&String::from_utf8_lossy(&out_bytes));
    }
    let trimmed = out_str.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_encoder_generates_valid_finder_and_sizes() {
        let qr = QrMatrix::encode_bytes(b"http://192.168.1.42:54321/").expect("qr v2");
        assert!(qr.size == 25 || qr.size == 29);
        // Verify top-left 7x7 finder outer border is solid dark
        for i in 0..7 {
            assert!(qr.get(i, 0));
            assert!(qr.get(0, i));
            assert!(qr.get(i, 6));
            assert!(qr.get(6, i));
        }
        // Center 3x3 of finder is solid dark
        assert!(qr.get(3, 3));
        // Separator around finder is light
        assert!(!qr.get(7, 0));
        assert!(!qr.get(0, 7));
    }

    #[test]
    fn quick_calc_handles_math_percent_functions_and_units() {
        assert_eq!(eval_quick_calc("245 * 18").as_deref(), Some("4410"));
        assert_eq!(eval_quick_calc("(1920 / 16) * 9").as_deref(), Some("1080"));
        assert_eq!(eval_quick_calc("15% of 840").as_deref(), Some("126"));
        assert_eq!(eval_quick_calc("sqrt(144) + 2^5").as_deref(), Some("44"));
        assert_eq!(eval_quick_calc("100c to f").as_deref(), Some("212°F"));
        assert_eq!(eval_quick_calc("32px to rem").as_deref(), Some("2 rem"));
        // v2.2.9 Smart Calc: currency, timezones, colors, data/length/speed units
        let inr = eval_quick_calc("$49 in INR").expect("currency $49 in INR");
        assert!(inr.contains("INR") || inr.contains('₹'), "got {}", inr);
        let tz = eval_quick_calc("3pm EST to IST").expect("timezone conversion");
        assert!(tz.contains("IST"), "got {}", tz);
        let col = eval_quick_calc("#F5A642").expect("hex to rgb/hsl");
        assert!(col.contains("245") && col.contains("166"), "got {}", col);
        let gb = eval_quick_calc("2gb to mb").expect("gb to mb");
        assert!(gb.contains("2048"), "got {}", gb);
        // Plain text notes should return None (not accidental calc)
        assert_eq!(eval_quick_calc("buy groceries tonight"), None);
    }

    #[test]
    fn calendar_month_layout_is_exact_including_leap_years() {
        assert_eq!(calendar_month_layout(2024, 2), (4, 29)); // Feb 2024 leap year starts Thu
        assert_eq!(calendar_month_layout(2026, 12), (2, 31)); // Dec 2026 starts Tue
    }

    #[test]
    fn phone_drop_server_binds_and_shuts_down_cleanly() {
        let mut srv = PhoneDropServer::start().expect("phone drop server start");
        assert!(srv.url.starts_with("http://"));
        assert!(srv.qr.size >= 21);
        srv.stop();
    }

    #[test]
    fn clean_download_name_and_keep_awake_work() {
        assert_eq!(clean_download_display_name("AutumnDeck_v2.2.7.exe.crdownload"), "AutumnDeck_v2.2.7.exe");
        assert_eq!(clean_download_display_name("video_clip.mp4.part"), "video_clip.mp4");
        set_keep_awake(true);
        set_keep_awake(false);
    }

    #[test]
    fn snip_qr_server_encodes_png_and_generates_scannable_qr() {
        let mut bgra = vec![0u8; 32 * 24 * 4];
        for px in bgra.chunks_exact_mut(4) {
            px[0] = 66;
            px[1] = 166;
            px[2] = 245;
            px[3] = 255;
        }
        let png = encode_bgra_to_png(32, 24, &bgra).expect("encode png");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "Must produce valid PNG header");
        let mut srv = SnipQrServer::start(png.clone(), "Snip_test.png".to_string(), 32, 24)
            .expect("snip qr server start");
        assert!(srv.url.starts_with("http://"));
        assert!(srv.qr.size >= 21);
        assert_eq!(srv.width, 32);
        assert_eq!(srv.height, 24);
        // Verify HTTP GET /snip.png serves exact PNG bytes (give server thread a brief spin-up retry under load)
        let port = srv.url.trim_end_matches('/').rsplit(':').next().unwrap();
        let mut resp = Vec::new();
        for _ in 0..5 {
            resp.clear();
            if let Ok(mut conn) = TcpStream::connect(format!("127.0.0.1:{}", port)) {
                let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = conn.write_all(b"GET /snip.png HTTP/1.1\r\nHost: localhost\r\n\r\n");
                let _ = conn.shutdown(std::net::Shutdown::Write);
                let _ = conn.read_to_end(&mut resp);
                if find_crlfcrlf(&resp).is_some() {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(35));
        }
        let hend = find_crlfcrlf(&resp).expect("http headers");
        assert!(String::from_utf8_lossy(&resp[..hend]).contains("image/png"));
        assert_eq!(&resp[hend + 4..], png.as_slice());
        srv.stop();
    }

    #[test]
    fn qr_screen_decoder_roundtrips_versions_scales_inverted_and_rs_errors() {
        let payloads = [
            "https://autumndeck.app",                                // V2
            "http://192.168.1.42:54321/",                            // V2
            "Hello World",                                           // V1
            "https://github.com/Shreyas123g/AutumnDeck/releases/v2", // V3/V4
        ];
        for (idx, payload) in payloads.iter().enumerate() {
            let qr = QrMatrix::encode_bytes(payload.as_bytes()).expect("encode qr");
            let scale = 6usize + (idx % 3) * 2;
            let quiet = 18usize;
            let w = qr.size * scale + quiet * 2;
            let h = qr.size * scale + quiet * 2;
            let inverted = idx == 2;
            let mut bgra = vec![if inverted { 16u8 } else { 250u8 }; w * h * 4];
            for px in bgra.chunks_exact_mut(4) {
                px[3] = 255;
            }
            for my in 0..qr.size {
                for mx in 0..qr.size {
                    if qr.get(mx, my) {
                        let col = if inverted { 244u8 } else { 12u8 };
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let x = quiet + mx * scale + sx;
                                let y = quiet + my * scale + sy;
                                let off = (y * w + x) * 4;
                                bgra[off] = col;
                                bgra[off + 1] = col;
                                bgra[off + 2] = col;
                                bgra[off + 3] = 255;
                            }
                        }
                    }
                }
            }
            let decoded = decode_qr_from_bgra(w as u32, h as u32, &bgra);
            assert_eq!(
                decoded.as_deref(),
                Some(*payload),
                "Screen QR decoder failed on payload {:?} (size={}, inverted={})",
                payload,
                qr.size,
                inverted
            );
        }

        // Dark-mode browser surround + uneven lighting gradient (matches real Bing/Edge dark-mode snips!)
        {
            let payload = "https://autumndeck.app/notch";
            let qr = QrMatrix::encode_bytes(payload.as_bytes()).expect("encode qr");
            let scale = 12usize;
            let quiet = 16usize;
            let border = 48usize;
            let card_w = qr.size * scale + quiet * 2;
            let card_h = qr.size * scale + quiet * 2;
            let w = card_w + border * 2;
            let h = card_h + border * 2;
            let mut bgra = vec![30u8; w * h * 4];
            for px in bgra.chunks_exact_mut(4) {
                px[3] = 255;
            }
            for y in 0..card_h {
                for x in 0..card_w {
                    // Subtle diagonal lighting gradient across the card (245 -> 165)
                    let light = (245.0 - 80.0 * ((x + y) as f32 / (card_w + card_h) as f32)) as u8;
                    let off = ((border + y) * w + (border + x)) * 4;
                    bgra[off] = light;
                    bgra[off + 1] = light;
                    bgra[off + 2] = light;
                    bgra[off + 3] = 255;
                }
            }
            for my in 0..qr.size {
                for mx in 0..qr.size {
                    if qr.get(mx, my) {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let x = border + quiet + mx * scale + sx;
                                let y = border + quiet + my * scale + sy;
                                let off = (y * w + x) * 4;
                                bgra[off] = 14;
                                bgra[off + 1] = 14;
                                bgra[off + 2] = 14;
                                bgra[off + 3] = 255;
                            }
                        }
                    }
                }
            }
            assert_eq!(
                decode_qr_from_bgra(w as u32, h as u32, &bgra).as_deref(),
                Some(payload),
                "Screen QR decoder must decode QR inside dark browser surround with uneven gradient!"
            );
        }

        // Also test Reed-Solomon byte-error correction (corrupt 3 bytes in a V2 EC-L block!)
        let mut data = vec![0x40u8, 0x54, 0x86, 0x56, 0xC6, 0xC6, 0xF0, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11];
        let ec = rs_compute_ec(&data, 7);
        data.extend_from_slice(&ec);
        let orig = data.clone();
        data[2] ^= 0x5A;
        data[14] ^= 0xC3;
        data[21] ^= 0x1F; // 3 byte errors in 7 EC bytes (max t = 3!)
        assert!(rs_correct_block(&mut data, 7), "RS decoder must correct 3 errors in 7 EC bytes!");
        assert_eq!(data, orig, "RS decoder must restore exact original bytes!");
    }

    #[test]
    fn phone_drop_server_streamed_upload_and_two_way_download() {
        let mut srv = PhoneDropServer::start().expect("start phone drop server");
        let port: u16 = srv
            .url
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .and_then(|s| s.parse().ok())
            .expect("extract port");

        // 1. Streamed upload with Expect: 100-continue (320 KB payload across multiple chunks)
        let payload: Vec<u8> = (0..(320 * 1024)).map(|i| ((i * 31 + 7) & 0xFF) as u8).collect();
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect upload");
        let hdr = format!(
            "POST /upload?name=fast_test.bin HTTP/1.1\r\nHost: 127.0.0.1\r\nExpect: 100-continue\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        s.write_all(hdr.as_bytes()).expect("write hdr");
        let mut cont = [0u8; 64];
        let cn = s.read(&mut cont).expect("read 100-continue");
        assert!(
            String::from_utf8_lossy(&cont[..cn]).contains("100 Continue"),
            "server must reply HTTP/1.1 100 Continue"
        );
        s.write_all(&payload).expect("write body");
        let mut resp = String::new();
        s.read_to_string(&mut resp).expect("read upload resp");
        assert!(resp.contains("200 OK"), "upload failed: {}", resp);

        // Drain event and verify exact byte-for-byte integrity on disk
        let mut saved_path = None;
        for _ in 0..30 {
            for ev in srv.poll_events() {
                if let PhoneDropEvent::FileReceived(p) = ev {
                    saved_path = Some(p);
                }
            }
            if saved_path.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        let saved_path = saved_path.expect("PhoneDropEvent::FileReceived");
        let disk_bytes = std::fs::read(&saved_path).expect("read saved file");
        assert_eq!(disk_bytes, payload, "streamed upload bytes must match exactly!");

        // 2. Expose saved file back to phone (PC -> Phone 2-way share) and verify /files + /download?i=0
        srv.set_shared_files(vec![SharedShelfFile {
            name: "fast_test.bin".to_string(),
            path: saved_path.clone(),
            size_bytes: payload.len() as u64,
        }]);
        let mut s2 = TcpStream::connect(("127.0.0.1", port)).expect("connect files");
        s2.write_all(b"GET /files HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("req files");
        let mut files_resp = String::new();
        s2.read_to_string(&mut files_resp).expect("read files");
        assert!(files_resp.contains("\"fast_test.bin\""), "files json missing entry: {}", files_resp);

        let mut s3 = TcpStream::connect(("127.0.0.1", port)).expect("connect dl");
        s3.write_all(b"GET /download?i=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("req dl");
        let mut dl_raw = Vec::new();
        s3.read_to_end(&mut dl_raw).expect("read dl");
        let dl_hend = find_crlfcrlf(&dl_raw).expect("dl headers");
        let dl_head = String::from_utf8_lossy(&dl_raw[..dl_hend]);
        assert!(dl_head.contains("200 OK"), "download status failed: {}", dl_head);
        assert_eq!(&dl_raw[dl_hend + 4..], payload.as_slice(), "PC->Phone download bytes must match!");

        srv.stop();
        let _ = std::fs::remove_file(&saved_path);
    }
}
