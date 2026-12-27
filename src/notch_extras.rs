//! Pure-Rust Zero-Crate v2.2.9 Notch Utility Engines:
//! 1. Live Camera & Microphone Privacy Sensor (Windows CapabilityAccessManager registry — 0% CPU)
//! 2. Global Microphone Mute Toggle (Win32 Core Audio `IMMDeviceEnumerator` + `IAudioEndpointVolume`)
//! 3. Bluetooth Device Battery Monitor (Win32 SetupAPI `DEVPKEY_Bluetooth_Battery` — AirPods/Mouse/Headsets)
//! 4. 1-Click "Always On Top" Active Window Pin (`HWND_TOPMOST` / `HWND_NOTOPMOST`)
//! 5. Quick Voice Memo Recorder (Pure Win32 WASAPI `eCapture` -> crisp 16-bit PCM `.wav`)
//! 6. Persistent Quick Snippets Store (`%APPDATA%\AutumnDeck\notch_snippets.ini`)
//! 7. Background Image-File OCR Indexer (WIC decode + `Windows.Media.Ocr` for Shelf Search!)
//! 8. Phone Wi-Fi Remote Cursor / Scroll / Lock PC Executor (`SendInput` + `LockWorkStation`)

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_FriendlyName, DEVPROPTYPE, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
    DEVPROP_TYPE_UINT32,
};
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HWND};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, AudioSessionStateActive, IAudioCaptureClient,
    IAudioClient, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE_ACTIVE, WAVEFORMATEXTENSIBLE,
    WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_QWORD,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK,
    VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetWindowPos, GWL_EXSTYLE,
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_TOPMOST,
};

use crate::notch_utils::PhoneRemoteCmd;

// =================================================================================================
// 1. Live Camera & Microphone Privacy Sensor (CapabilityAccessManager Registry)
// =================================================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivacySensorState {
    pub cam_active: bool,
    pub cam_app: Option<String>,
    pub mic_active: bool,
    pub mic_app: Option<String>,
    pub mic_muted: bool,
}

fn clean_consent_subkey_app_name(subkey: &str) -> String {
    // NonPackaged keys encode paths with `#`, e.g. `C:#Program Files#OBS#obs64.exe`
    let raw = if subkey.contains('#') {
        subkey.rsplit('#').next().unwrap_or(subkey)
    } else if let Some((pkg, _)) = subkey.split_once('_') {
        pkg.rsplit('.').next().unwrap_or(pkg)
    } else {
        subkey
    };
    let stem = raw
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .trim();
    if stem.is_empty() {
        "App".to_string()
    } else {
        let mut chars = stem.chars();
        match chars.next() {
            Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
            None => "App".to_string(),
        }
    }
}

fn reg_read_qword(hkey: HKEY, name: &str) -> Option<u64> {
    let wname: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ty = windows::Win32::System::Registry::REG_VALUE_TYPE(0);
    let mut val = 0u64;
    let mut cb = std::mem::size_of::<u64>() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut ty),
            Some(&mut val as *mut u64 as *mut u8),
            Some(&mut cb),
        )
        .is_ok()
    };
    if ok && ty == REG_QWORD && cb == 8 {
        Some(val)
    } else {
        None
    }
}

fn is_consent_timestamps_active(start: u64, stop: u64) -> bool {
    start > 0 && (stop == 0 || start > stop)
}

fn scan_consent_store_key_in_hive(root_hive: HKEY, subpath: &str) -> Option<String> {
    let wpath: Vec<u16> = subpath.encode_utf16().chain(std::iter::once(0)).collect();
    let mut root = HKEY::default();
    if unsafe { RegOpenKeyExW(root_hive, PCWSTR(wpath.as_ptr()), Some(0), KEY_READ, &mut root).is_err() } {
        return None;
    }
    let mut found: Option<String> = None;
    let mut idx = 0u32;
    let mut name_buf = [0u16; 260];
    loop {
        let mut name_len = name_buf.len() as u32;
        let res = unsafe {
            RegEnumKeyExW(
                root,
                idx,
                Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        };
        if res.is_err() {
            break;
        }
        idx += 1;
        let sub = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        if sub.eq_ignore_ascii_case("NonPackaged") {
            let nested = format!(r"{}\NonPackaged", subpath);
            if let Some(app) = scan_consent_store_key_in_hive(root_hive, &nested) {
                found = Some(app);
                break;
            }
            continue;
        }
        let wsub: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
        let mut child = HKEY::default();
        if unsafe { RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), Some(0), KEY_READ, &mut child).is_ok() } {
            let start = reg_read_qword(child, "LastUsedTimeStart").unwrap_or(0);
            let stop = reg_read_qword(child, "LastUsedTimeStop").unwrap_or(1);
            unsafe {
                let _ = RegCloseKey(child);
            }
            // Ignore AutumnDeck itself so our Voice Memo doesn't false-trigger a third-party mic dot
            if is_consent_timestamps_active(start, stop) && !sub.to_ascii_lowercase().contains("autumndeck") {
                found = Some(clean_consent_subkey_app_name(&sub));
                break;
            }
        }
    }
    unsafe {
        let _ = RegCloseKey(root);
    }
    found
}

fn scan_consent_store_key(subpath: &str) -> Option<String> {
    scan_consent_store_key_in_hive(HKEY_CURRENT_USER, subpath)
        .or_else(|| scan_consent_store_key_in_hive(HKEY_LOCAL_MACHINE, subpath))
}

fn process_name_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = full.rsplit(['\\', '/']).next().unwrap_or(&full);
        Some(clean_consent_subkey_app_name(exe))
    }
}

/// Detects active microphone capture sessions across ALL enabled capture endpoints via WASAPI
/// (`IAudioSessionManager2` on `eCapture`), which works reliably on Windows 11 24H2/26H2 even when
/// `ConsentStore\microphone` omits `LastUsedTimeStart` / `LastUsedTimeStop` (e.g. Sound Recorder).
fn poll_wasapi_mic_and_mute() -> (Option<String>, bool) {
    let self_pid = std::process::id();
    with_mta(|| unsafe {
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;

        // 1. Default capture endpoint mute status (console fallback to communications)
        let mic_muted = en
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .or_else(|_| en.GetDefaultAudioEndpoint(eCapture, eCommunications))
            .ok()
            .and_then(|dev| dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok())
            .and_then(|vol| vol.GetMute().ok())
            .map(|b| b.as_bool())
            .unwrap_or(false);

        // 2. Enumerate active capture audio sessions across all active microphones
        let mut active_app: Option<String> = None;
        if let Ok(col) = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
            let dev_count = col.GetCount().unwrap_or(0).min(16);
            'devices: for di in 0..dev_count {
                let Ok(dev) = col.Item(di) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sess_enum) = mgr.GetSessionEnumerator() else { continue };
                let scount = sess_enum.GetCount().unwrap_or(0).min(64);
                for si in 0..scount {
                    let Ok(ctrl) = sess_enum.GetSession(si) else { continue };
                    let Ok(state) = ctrl.GetState() else { continue };
                    if state != AudioSessionStateActive {
                        continue;
                    }
                    let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
                    let pid = ctrl2.GetProcessId().unwrap_or(0);
                    if pid == 0 || pid == self_pid {
                        continue;
                    }
                    let name = process_name_for_pid(pid).unwrap_or_else(|| "Microphone".to_string());
                    if name.to_ascii_lowercase().contains("autumndeck") {
                        continue;
                    }
                    active_app = Some(name);
                    break 'devices;
                }
            }
        }
        Some((active_app, mic_muted))
    })
    .unwrap_or((None, false))
}

pub fn poll_privacy_sensors() -> PrivacySensorState {
    let cam_app = scan_consent_store_key(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam",
    );
    let (wasapi_mic, mic_muted) = poll_wasapi_mic_and_mute();
    let mic_app = wasapi_mic.or_else(|| {
        scan_consent_store_key(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone",
        )
    });
    PrivacySensorState {
        cam_active: cam_app.is_some(),
        cam_app,
        mic_active: mic_app.is_some(),
        mic_app,
        mic_muted,
    }
}

// =================================================================================================
// 2. Global Microphone Mute Toggle (Win32 Core Audio eCapture)
// =================================================================================================

fn with_mta<T, F: FnOnce() -> Option<T>>(f: F) -> Option<T> {
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let res = f();
    if init {
        unsafe {
            CoUninitialize();
        }
    }
    res
}

pub fn toggle_default_mic_mute() -> Option<bool> {
    with_mta(|| unsafe {
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .or_else(|_| en.GetDefaultAudioEndpoint(eCapture, eCommunications))
            .ok()?;
        let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        let cur = vol.GetMute().ok()?.as_bool();
        let next = !cur;
        vol.SetMute(next, std::ptr::null()).ok()?;
        // Also mirror mute state onto Communications capture endpoint (e.g. headset mic for calls)
        if let Ok(comm_dev) = en.GetDefaultAudioEndpoint(eCapture, eCommunications) {
            if let Ok(comm_vol) = comm_dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                let _ = comm_vol.SetMute(next, std::ptr::null());
            }
        }
        Some(next)
    })
}

// =================================================================================================
// 3. Bluetooth Device Battery Monitor (SetupAPI DEVPKEY_Bluetooth_Battery)
// =================================================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtBatteryDevice {
    pub name: String,
    pub battery_pct: u8,
}

const DEVPKEY_BT_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};

pub fn poll_bluetooth_batteries() -> Vec<BtBatteryDevice> {
    let mut out: Vec<BtBatteryDevice> = Vec::new();
    let Ok(hdev) = (unsafe { SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT) })
    else {
        return out;
    };
    let mut idx = 0u32;
    let mut seen = std::collections::HashSet::<String>::new();
    loop {
        let mut info = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(hdev, idx, &mut info).is_err() } {
            break;
        }
        idx += 1;

        // Read Bluetooth Hands-Free / LE battery percentage property
        let mut prop_type = DEVPROPTYPE(0);
        let mut bat_buf = [0u8; 8];
        let mut req_sz = 0u32;
        let ok = unsafe {
            SetupDiGetDevicePropertyW(
                hdev,
                &info,
                &DEVPKEY_BT_BATTERY,
                &mut prop_type,
                Some(&mut bat_buf),
                Some(&mut req_sz),
                0,
            )
            .is_ok()
        };
        if !ok {
            continue;
        }
        let pct_opt = if prop_type == DEVPROP_TYPE_BYTE && req_sz >= 1 {
            Some(bat_buf[0])
        } else if prop_type == DEVPROP_TYPE_UINT32 && req_sz >= 4 {
            let v = u32::from_le_bytes([bat_buf[0], bat_buf[1], bat_buf[2], bat_buf[3]]);
            if v <= 100 { Some(v as u8) } else { None }
        } else {
            None
        };
        let Some(pct) = pct_opt else { continue };
        if pct > 100 {
            continue;
        }

        // Read friendly name
        let mut name_buf = [0u8; 512];
        let mut name_type = DEVPROPTYPE(0);
        let mut name_sz = 0u32;
        let name_ok = unsafe {
            SetupDiGetDevicePropertyW(
                hdev,
                &info,
                &DEVPKEY_Device_FriendlyName,
                &mut name_type,
                Some(&mut name_buf),
                Some(&mut name_sz),
                0,
            )
            .is_ok()
        };
        let raw_name = if name_ok && name_type == DEVPROP_TYPE_STRING && name_sz >= 2 {
            let u16_cnt = (name_sz as usize / 2).min(256);
            let words: Vec<u16> = (0..u16_cnt)
                .map(|i| u16::from_le_bytes([name_buf[i * 2], name_buf[i * 2 + 1]]))
                .take_while(|&w| w != 0)
                .collect();
            String::from_utf16_lossy(&words)
        } else {
            "Bluetooth Device".to_string()
        };
        // Strip verbose Windows suffixes like " Hands-Free AG Audio"
        let clean = raw_name
            .replace(" Hands-Free AG Audio", "")
            .replace(" Hands-Free", "")
            .replace(" Stereo", "")
            .replace(" Avrcp Transport", "")
            .trim()
            .to_string();
        let display = if clean.is_empty() { "Bluetooth".to_string() } else { clean };
        let key = display.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(BtBatteryDevice {
                name: display,
                battery_pct: pct,
            });
        }
        if out.len() >= 6 {
            break;
        }
    }
    unsafe {
        let _ = SetupDiDestroyDeviceInfoList(hdev);
    }
    out
}

pub fn spawn_bt_battery_poll() -> mpsc::Receiver<Vec<BtBatteryDevice>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("autumn-bt-battery".into())
        .spawn(move || {
            let _ = tx.send(poll_bluetooth_batteries());
        });
    rx
}

// =================================================================================================
// 4. 1-Click "Always On Top" Window Pin
// =================================================================================================

fn read_hwnd_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
    } else {
        String::new()
    }
}

fn read_hwnd_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 96];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        String::new()
    }
}

pub fn capture_external_foreground(self_pid: u32) -> Option<(isize, String)> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() || unsafe { !IsWindowVisible(fg).as_bool() } {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(fg, Some(&mut pid));
    }
    if pid == 0 || pid == self_pid {
        return None;
    }
    let cls = read_hwnd_class(fg);
    if matches!(
        cls.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow"
    ) {
        return None;
    }
    let title = read_hwnd_title(fg);
    if title.is_empty() {
        return None;
    }
    Some((fg.0 as isize, title))
}

pub fn is_window_topmost(raw_hwnd: isize) -> bool {
    if raw_hwnd == 0 {
        return false;
    }
    let hwnd = HWND(raw_hwnd as *mut c_void);
    if unsafe { !IsWindow(Some(hwnd)).as_bool() } {
        return false;
    }
    let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    (ex & WS_EX_TOPMOST.0) != 0
}

pub fn toggle_window_always_on_top(raw_hwnd: isize) -> Option<(bool, String)> {
    if raw_hwnd == 0 {
        return None;
    }
    let hwnd = HWND(raw_hwnd as *mut c_void);
    if unsafe { !IsWindow(Some(hwnd)).as_bool() } {
        return None;
    }
    let currently_top = is_window_topmost(raw_hwnd);
    let next = !currently_top;
    let insert_after = if next { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
        .is_ok()
    };
    if ok {
        Some((next, read_hwnd_title(hwnd)))
    } else {
        None
    }
}

// =================================================================================================
// 5. Quick Voice Memo Recorder (Pure Win32 WASAPI eCapture -> 16-bit PCM WAV)
// =================================================================================================

#[derive(Clone, Debug)]
pub struct SavedVoiceMemo {
    pub path: PathBuf,
    pub duration_secs: u64,
    #[allow(dead_code)]
    pub bytes: u64,
}

pub struct VoiceMemoRecorder {
    recording: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    started_at: Option<Instant>,
    elapsed_atomic: Arc<AtomicU64>,
    result_rx: Option<mpsc::Receiver<Result<SavedVoiceMemo, String>>>,
    worker: Option<JoinHandle<()>>,
    pub last_saved: Option<SavedVoiceMemo>,
    pub last_error: Option<String>,
}

impl VoiceMemoRecorder {
    pub fn new() -> Self {
        Self {
            recording: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            started_at: None,
            elapsed_atomic: Arc::new(AtomicU64::new(0)),
            result_rx: None,
            worker: None,
            last_saved: None,
            last_error: None,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Relaxed)
    }

    pub fn elapsed_secs(&self) -> u64 {
        if let Some(st) = self.started_at {
            if self.is_recording() {
                return st.elapsed().as_secs();
            }
        }
        self.elapsed_atomic.load(Ordering::Relaxed)
    }

    pub fn start(&mut self) -> Result<PathBuf, String> {
        if self.is_recording() {
            return Err("Voice memo already recording".into());
        }
        let dir = default_voice_memos_dir();
        let _ = fs::create_dir_all(&dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let out_path = dir.join(format!("VoiceMemo_{}.wav", ts));
        let path_bg = out_path.clone();

        self.last_error = None;
        self.stop_flag.store(false, Ordering::SeqCst);
        self.recording.store(true, Ordering::SeqCst);
        self.elapsed_atomic.store(0, Ordering::Relaxed);
        self.started_at = Some(Instant::now());

        let stop_bg = Arc::clone(&self.stop_flag);
        let rec_bg = Arc::clone(&self.recording);
        let el_bg = Arc::clone(&self.elapsed_atomic);
        let (tx, rx) = mpsc::channel();
        self.result_rx = Some(rx);

        let handle = thread::Builder::new()
            .name("autumn-voice-memo".into())
            .spawn(move || {
                let res = record_wasapi_mic_to_wav(&path_bg, &stop_bg, &el_bg);
                rec_bg.store(false, Ordering::SeqCst);
                let _ = tx.send(res);
            })
            .map_err(|e| format!("Voice memo thread error: {}", e))?;
        self.worker = Some(handle);
        Ok(out_path)
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(ref rx) = self.result_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(saved) => {
                        self.last_saved = Some(saved);
                        self.last_error = None;
                    }
                    Err(e) => {
                        self.last_error = Some(e);
                    }
                }
                self.recording.store(false, Ordering::SeqCst);
                self.started_at = None;
                self.result_rx = None;
                self.worker = None;
                changed = true;
            }
        }
        changed
    }
}

impl Drop for VoiceMemoRecorder {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

pub fn default_voice_memos_dir() -> PathBuf {
    std::env::var("USERPROFILE")
        .map(|u| PathBuf::from(u).join("Music").join("AutumnDeck Voice Memos"))
        .unwrap_or_else(|_| std::env::temp_dir().join("AutumnDeck Voice Memos"))
}

pub fn write_pcm16_wav(path: &Path, sample_rate: u32, channels: u16, pcm: &[i16]) -> Result<u64, String> {
    let data_bytes = (pcm.len() * 2) as u32;
    let byte_rate = sample_rate * channels as u32 * 2;
    let block_align = channels * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36u32 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in pcm {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, &buf).map_err(|e| format!("Save WAV failed: {}", e))?;
    Ok(buf.len() as u64)
}

fn record_wasapi_mic_to_wav(
    out_path: &Path,
    stop: &AtomicBool,
    elapsed_out: &AtomicU64,
) -> Result<SavedVoiceMemo, String> {
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let res = (|| -> Result<SavedVoiceMemo, String> {
        let started = Instant::now();
        let en: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|_| "Audio device enumerator unavailable".to_string())?;
        let dev = unsafe { en.GetDefaultAudioEndpoint(eCapture, eConsole) }
            .map_err(|_| "No default microphone found".to_string())?;
        let client: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None) }
            .map_err(|_| "Cannot open microphone stream".to_string())?;
        let mix_ptr = unsafe { client.GetMixFormat() }
            .map_err(|_| "Cannot query microphone format".to_string())?;
        if mix_ptr.is_null() {
            return Err("Empty microphone mix format".into());
        }
        let wf = unsafe { *mix_ptr };
        let sample_rate = wf.nSamplesPerSec.max(8000);
        let channels = wf.nChannels.clamp(1, 2);
        let orig_channels = wf.nChannels.max(1) as usize;
        let bits = wf.wBitsPerSample;
        let is_float = if wf.wFormatTag == 3 {
            true
        } else if wf.wFormatTag == 0xFFFE && wf.cbSize >= 22 {
            // WAVE_FORMAT_EXTENSIBLE: check SubFormat GUID == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
            let ext = unsafe { *(mix_ptr as *const WAVEFORMATEXTENSIBLE) };
            let float_guid = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
            let sub_fmt = { ext.SubFormat };
            sub_fmt == float_guid
        } else {
            false
        };

        let init_res = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                0,
                10_000_000, // 1s buffer in 100ns units
                0,
                mix_ptr,
                None,
            )
        };
        unsafe {
            CoTaskMemFree(Some(mix_ptr as *const c_void));
        }
        init_res.map_err(|_| "Microphone initialize failed".to_string())?;

        let capture: IAudioCaptureClient = unsafe { client.GetService() }
            .map_err(|_| "Capture service unavailable".to_string())?;
        unsafe { client.Start() }.map_err(|_| "Microphone start failed".to_string())?;

        let mut pcm: Vec<i16> = Vec::with_capacity((sample_rate as usize) * channels as usize * 15);
        let max_samples = (sample_rate as usize) * (channels as usize) * 600; // cap at 10 min

        while !stop.load(Ordering::Relaxed) && pcm.len() < max_samples {
            elapsed_out.store(started.elapsed().as_secs(), Ordering::Relaxed);
            let mut pkt_frames = unsafe { capture.GetNextPacketSize().unwrap_or(0) };
            while pkt_frames > 0 && pcm.len() < max_samples {
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if unsafe {
                    capture
                        .GetBuffer(&mut data_ptr, &mut frames, &mut flags, None, None)
                        .is_err()
                } {
                    break;
                }
                let fcnt = frames as usize;
                let silent = (flags & 0x2) != 0 || data_ptr.is_null();
                if silent {
                    pcm.resize(pcm.len() + fcnt * channels as usize, 0);
                } else if is_float && bits == 32 {
                    let slice = unsafe {
                        std::slice::from_raw_parts(data_ptr as *const f32, fcnt * orig_channels)
                    };
                    for f in 0..fcnt {
                        for c in 0..channels as usize {
                            let v = slice[f * orig_channels + c.min(orig_channels - 1)].clamp(-1.0, 1.0);
                            pcm.push((v * 32767.0) as i16);
                        }
                    }
                } else if wf.wFormatTag == WAVE_FORMAT_PCM as u16 && bits == 16 {
                    let slice = unsafe {
                        std::slice::from_raw_parts(data_ptr as *const i16, fcnt * orig_channels)
                    };
                    for f in 0..fcnt {
                        for c in 0..channels as usize {
                            pcm.push(slice[f * orig_channels + c.min(orig_channels - 1)]);
                        }
                    }
                } else {
                    pcm.resize(pcm.len() + fcnt * channels as usize, 0);
                }
                let _ = unsafe { capture.ReleaseBuffer(frames) };
                pkt_frames = unsafe { capture.GetNextPacketSize().unwrap_or(0) };
            }
            thread::sleep(Duration::from_millis(12));
        }

        let _ = unsafe { client.Stop() };
        let dur = started.elapsed().as_secs().max(1);
        elapsed_out.store(dur, Ordering::Relaxed);
        let bytes = write_pcm16_wav(out_path, sample_rate, channels, &pcm)?;
        Ok(SavedVoiceMemo {
            path: out_path.to_path_buf(),
            duration_secs: dur,
            bytes,
        })
    })();
    if init {
        unsafe {
            CoUninitialize();
        }
    }
    res
}

// =================================================================================================
// 6. Persistent Quick Snippets Store (%APPDATA%\AutumnDeck\notch_snippets.ini)
// =================================================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickSnippet {
    pub title: String,
    pub body: String,
}

pub fn snippets_file_path() -> PathBuf {
    std::env::var("APPDATA")
        .map(|a| PathBuf::from(a).join("AutumnDeck").join("notch_snippets.ini"))
        .unwrap_or_else(|_| std::env::temp_dir().join("autumndeck_snippets.ini"))
}

pub fn default_quick_snippets() -> Vec<QuickSnippet> {
    vec![
        QuickSnippet {
            title: "Email Sign-Off".into(),
            body: "Best regards,\n".into(),
        },
        QuickSnippet {
            title: "Meeting Link".into(),
            body: "Joining in 2 mins — please feel free to start!".into(),
        },
        QuickSnippet {
            title: "Code Review".into(),
            body: "Looks clean overall — left two small inline suggestions.".into(),
        },
    ]
}

pub fn load_quick_snippets() -> Vec<QuickSnippet> {
    let p = snippets_file_path();
    let Ok(txt) = fs::read_to_string(&p) else {
        return default_quick_snippets();
    };
    let mut out = Vec::new();
    for line in txt.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((title, raw_body)) = t.split_once('\t') {
            let body = raw_body.replace("\\n", "\n").replace("\\t", "\t");
            if !body.trim().is_empty() {
                out.push(QuickSnippet {
                    title: title.trim().to_string(),
                    body,
                });
            }
        }
    }
    if out.is_empty() {
        default_quick_snippets()
    } else {
        out
    }
}

pub fn save_quick_snippets(list: &[QuickSnippet]) {
    let p = snippets_file_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = String::from("# AutumnDeck Notch Quick Snippets (title<TAB>body)\n");
    for s in list.iter().take(16) {
        let clean_t = s.title.replace(['\t', '\r', '\n'], " ");
        let clean_b = s.body.replace('\r', "").replace('\n', "\\n").replace('\t', "\\t");
        out.push_str(&format!("{}\t{}\n", clean_t.trim(), clean_b));
    }
    let _ = fs::write(&p, out);
}

// =================================================================================================
// 7. Background Image-File OCR Indexer (WIC decode + Windows.Media.Ocr)
// =================================================================================================

pub fn spawn_image_file_ocr(path: String) -> mpsc::Receiver<Option<String>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("autumn-shelf-ocr".into())
        .spawn(move || {
            let text = decode_image_and_ocr(&path);
            let _ = tx.send(text);
        });
    rx
}

fn decode_image_and_ocr(path: &str) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 24 * 1024 * 1024 {
        return None;
    }
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let decoded = (|| -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let stream = wic.CreateStream().ok()?;
            stream.InitializeFromMemory(&bytes).ok()?;
            let dec = wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let frame = dec.GetFrame(0).ok()?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h).ok()?;
            if w < 12 || h < 12 {
                return None;
            }
            let (tw, th, src): (u32, u32, IWICBitmapSource) = if w.max(h) > 1600 {
                let m = w.max(h) as f32;
                let sw = ((w as f32 * 1600.0 / m).round() as u32).clamp(16, 1600);
                let sh = ((h as f32 * 1600.0 / m).round() as u32).clamp(16, 1600);
                let scaler = wic.CreateBitmapScaler().ok()?;
                let raw: IWICBitmapSource = frame.into();
                scaler.Initialize(&raw, sw, sh, WICBitmapInterpolationModeFant).ok()?;
                (sw, sh, scaler.into())
            } else {
                (w, h, frame.into())
            };
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &src,
                &GUID_WICPixelFormat32bppBGRA,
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
    })();
    if init {
        unsafe {
            CoUninitialize();
        }
    }
    let (w, h, px) = decoded?;
    let txt = crate::notch_pro::recognize_text_from_bgra(w, h, &px)?;
    let clean = txt.trim().to_string();
    if clean.is_empty() { None } else { Some(clean) }
}

// =================================================================================================
// 8. Phone Wi-Fi Remote Cursor / Click / Scroll / Lock PC Executor
// =================================================================================================

#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> i32;
}

fn tap_virtual_key(vk: VIRTUAL_KEY) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn execute_phone_mouse_or_lock(cmd: PhoneRemoteCmd) {
    match cmd {
        PhoneRemoteCmd::PlayPause => tap_virtual_key(VK_MEDIA_PLAY_PAUSE),
        PhoneRemoteCmd::Next => tap_virtual_key(VK_MEDIA_NEXT_TRACK),
        PhoneRemoteCmd::Prev => tap_virtual_key(VK_MEDIA_PREV_TRACK),
        PhoneRemoteCmd::MuteToggle => tap_virtual_key(VK_VOLUME_MUTE),
        PhoneRemoteCmd::VolDelta(delta) => {
            let vk = if delta >= 0 { VK_VOLUME_UP } else { VK_VOLUME_DOWN };
            let steps = (delta.unsigned_abs() / 2).clamp(1, 5);
            for _ in 0..steps {
                tap_virtual_key(vk);
            }
        }
        PhoneRemoteCmd::MouseMove(dx, dy) => {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: dx.clamp(-240, 240),
                        dy: dy.clamp(-240, 240),
                        mouseData: 0,
                        dwFlags: MOUSEEVENTF_MOVE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
        }
        PhoneRemoteCmd::MouseClick(right) => {
            let (down, up) = if right {
                (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
            } else {
                (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
            };
            let inputs = [
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: down,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: up,
                            ..Default::default()
                        },
                    },
                },
            ];
            unsafe {
                let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
        }
        PhoneRemoteCmd::MouseScroll(delta) => {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        mouseData: (delta.clamp(-6, 6) * 120) as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        ..Default::default()
                    },
                },
            };
            unsafe {
                let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
        }
        PhoneRemoteCmd::LockPc => unsafe {
            let _ = LockWorkStation();
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_extras_privacy_wav_and_snippets_work() {
        assert_eq!(
            clean_consent_subkey_app_name("C:#Program Files#obs-studio#bin#64bit#obs64.exe"),
            "Obs64"
        );
        assert_eq!(
            clean_consent_subkey_app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"),
            "WindowsCamera"
        );
        assert!(is_consent_timestamps_active(134369817992229600, 0));
        assert!(is_consent_timestamps_active(134369818200000000, 134369818179780532));
        assert!(!is_consent_timestamps_active(134369817992229600, 134369818179780532));
        assert!(!is_consent_timestamps_active(0, 0));

        // Privacy sensor (WASAPI capture sessions + HKCU/HKLM ConsentStore) + Bluetooth battery
        // queries must never panic even on headless/desktop PCs
        let _priv_s = poll_privacy_sensors();
        let _bt = poll_bluetooth_batteries();

        // Pure-Rust WAV writer check (valid RIFF/WAVE/PCM header + exact byte length)
        let tmp = std::env::temp_dir().join(format!("autumndeck_memo_test_{}.wav", std::process::id()));
        let pcm = vec![0i16, 1200, -1200, 3200, -3200, 0];
        let written = write_pcm16_wav(&tmp, 48000, 1, &pcm).expect("write wav");
        assert_eq!(written, 44 + (pcm.len() * 2) as u64);
        let raw = fs::read(&tmp).unwrap();
        assert_eq!(&raw[0..4], b"RIFF");
        assert_eq!(&raw[8..12], b"WAVE");
        let _ = fs::remove_file(&tmp);

        // Quick Snippets defaults non-empty
        assert!(default_quick_snippets().len() >= 3);
    }
}
