use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{implement, w, BOOL, GUID, HRESULT, HSTRING, Interface, PCWSTR, PCSTR, PWSTR};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::{IPropertyValue, PropertyType, PropertyValue};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager, TetheringOperationalState, TetheringOperationStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
    BluetoothFindNextDevice, BluetoothFindRadioClose, BluetoothSetServiceState,
    BLUETOOTH_ADDRESS, BLUETOOTH_ADDRESS_0, BLUETOOTH_DEVICE_INFO,
    BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Display::{
    GetDisplayConfigBufferSizes, QueryDisplayConfig, SetDisplayConfig, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TOPOLOGY_CLONE, DISPLAYCONFIG_TOPOLOGY_EXTEND,
    DISPLAYCONFIG_TOPOLOGY_EXTERNAL, DISPLAYCONFIG_TOPOLOGY_ID, DISPLAYCONFIG_TOPOLOGY_INTERNAL,
    QDC_DATABASE_CURRENT, SDC_APPLY, SDC_TOPOLOGY_CLONE, SDC_TOPOLOGY_EXTEND,
    SDC_TOPOLOGY_EXTERNAL, SDC_TOPOLOGY_INTERNAL,
};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HWND, LPARAM, POINT, PROPERTYKEY, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, EnumDisplayMonitors, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HMONITOR,
};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive, ERole,
    IAudioCaptureClient, IAudioClient, IAudioSessionControl2, IAudioSessionManager2,
    IDeviceTopology, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIO_VOLUME_NOTIFICATION_DATA,
    DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0,
};
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_infrastructure, dot11_radio_state_off, dot11_radio_state_on,
    wlan_connection_mode_profile, wlan_intf_opcode_current_connection, WlanCloseHandle,
    WlanConnect, WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanOpenHandle, WlanQueryInterface, WlanScan, WlanSetInterface, WlanSetProfile,
    WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_HAS_PROFILE,
    WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_ADHOC_PROFILES,
    WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_MANUAL_HIDDEN_PROFILES, WLAN_AVAILABLE_NETWORK_LIST,
    WLAN_CONNECTION_ATTRIBUTES, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
    WLAN_PHY_RADIO_STATE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, OpenProcess, QueryFullProcessImageNameW,
    SetThreadPriority, TerminateProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationScrollItemPattern, IUIAutomationTogglePattern, TreeScope_Descendants,
    UIA_InvokePatternId, UIA_ScrollItemPatternId, UIA_TogglePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, mouse_event, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, VIRTUAL_KEY, VK_K, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, ShellExecuteW, SIIGBF_BIGGERSIZEOK,
    SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowW, GetClassNameW, GetCursorPos, GetSystemMetrics,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
    SendMessageTimeoutW, SendNotifyMessageW, SetCursorPos, SetForegroundWindow, ShowWindow,
    SystemParametersInfoW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SM_CMONITORS, SPIF_SENDCHANGE,
    SPIF_UPDATEINIFILE, SPI_SETSTICKYKEYS, SW_RESTORE, SW_SHOWNORMAL, WM_SETTINGCHANGE,
};

#[derive(Clone)]
pub struct MediaSnapshot {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub cover_bytes: Option<Arc<Vec<u8>>>,
    pub cover_seq: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct MediaTimeline {
    pub position_secs: f32,
    pub duration_secs: f32,
    pub can_seek: bool,
    pub updated_at: Instant,
}

impl Default for MediaTimeline {
    fn default() -> Self {
        Self {
            position_secs: 0.0,
            duration_secs: 0.0,
            can_seek: false,
            updated_at: Instant::now(),
        }
    }
}

impl MediaTimeline {
    pub fn live_position_secs_at(&self, is_playing: bool, now: Instant) -> f32 {
        if self.duration_secs <= 0.1 {
            return 0.0;
        }
        let extra = if is_playing {
            now.saturating_duration_since(self.updated_at)
                .as_secs_f32()
                .max(0.0)
        } else {
            0.0
        };
        (self.position_secs + extra).clamp(0.0, self.duration_secs)
    }

    pub fn live_position_secs(&self, is_playing: bool) -> f32 {
        self.live_position_secs_at(is_playing, Instant::now())
    }
}

/// Returns current UTC timestamp in Windows FILETIME 100-nanosecond ticks since 1601-01-01 UTC
/// (exact same epoch and units as WinRT `Windows::Foundation::DateTime::UniversalTime`).
fn utc_now_filetime_100ns() -> i64 {
    const UNIX_TO_FILETIME_100NS: i64 = 116_444_736_000_000_000;
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UNIX_TO_FILETIME_100NS
        .saturating_add((d.as_secs() as i64).saturating_mul(10_000_000))
        .saturating_add((d.subsec_nanos() as i64) / 100)
}

/// Reconciles WinRT SMTC `GetTimelineProperties()` polls into a smooth, drift-free `MediaTimeline`.
///
/// Media players (Spotify, Chrome/YouTube Music, Edge, Apple Music, etc.) do NOT bump
/// `TimelineProperties.Position()` every second while playing; they only stamp `Position()` and
/// `LastUpdatedTime()` on play/pause/seek/track-change. Resetting `updated_at = Instant::now()` on
/// every 500ms poll caused the display to oscillate `+1s / -1s` forever (GitHub Issue #35).
#[derive(Clone, Debug, Default)]
pub(crate) struct SmtcTimelineTracker {
    has_prev: bool,
    prev_title: String,
    prev_artist: String,
    prev_dur: f32,
    prev_playing: bool,
    prev_raw_pos: f32,
    prev_last_updated_100ns: i64,
    prev_timeline: MediaTimeline,
    pending_seek: Option<(f32, Instant)>,
}

impl SmtcTimelineTracker {
    pub(crate) fn reset(&mut self) {
        self.has_prev = false;
        self.prev_title.clear();
        self.prev_artist.clear();
        self.prev_dur = 0.0;
        self.prev_playing = false;
        self.prev_raw_pos = 0.0;
        self.prev_last_updated_100ns = 0;
        self.prev_timeline = MediaTimeline::default();
        self.pending_seek = None;
    }

    pub(crate) fn note_user_seek(&mut self, target_secs: f32, now: Instant) {
        let clamped = if self.prev_timeline.duration_secs > 0.5 {
            target_secs.clamp(0.0, self.prev_timeline.duration_secs)
        } else {
            target_secs.max(0.0)
        };
        self.pending_seek = Some((clamped, now));
        if self.has_prev && self.prev_timeline.duration_secs > 0.5 {
            self.prev_timeline.position_secs = clamped;
            self.prev_timeline.updated_at = now;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reconcile(
        &mut self,
        title: &str,
        artist: &str,
        is_playing: bool,
        raw_pos: f32,
        dur: f32,
        last_updated_100ns: i64,
        now_utc_100ns: i64,
        now: Instant,
    ) -> MediaTimeline {
        if !(1.0..=86_400.0).contains(&dur) {
            self.reset();
            return MediaTimeline::default();
        }
        let raw_pos = raw_pos.clamp(0.0, dur);
        let smtc_projected = if is_playing && last_updated_100ns > 0 {
            let age = ((now_utc_100ns.saturating_sub(last_updated_100ns)) as f64 / 10_000_000.0)
                as f32;
            if (-2.0..=(dur + 30.0)).contains(&age) {
                Some((raw_pos + age.max(0.0)).clamp(0.0, dur))
            } else {
                None
            }
        } else {
            None
        };

        let same_track = self.has_prev
            && self.prev_title == title
            && self.prev_artist == artist
            && (self.prev_dur - dur).abs() <= 1.5;

        if !same_track {
            self.pending_seek = None;
            let anchor = smtc_projected.unwrap_or(raw_pos).clamp(0.0, dur);
            let tl = MediaTimeline {
                position_secs: anchor,
                duration_secs: dur,
                can_seek: true,
                updated_at: now,
            };
            self.has_prev = true;
            self.prev_title = title.to_string();
            self.prev_artist = artist.to_string();
            self.prev_dur = dur;
            self.prev_playing = is_playing;
            self.prev_raw_pos = raw_pos;
            self.prev_last_updated_100ns = last_updated_100ns;
            self.prev_timeline = tl;
            return tl;
        }

        let raw_changed = (raw_pos - self.prev_raw_pos).abs() > 0.25;
        let ts_changed =
            last_updated_100ns > 0 && last_updated_100ns != self.prev_last_updated_100ns;

        // Protect an active user seek from a stale pre-seek SMTC poll for up to 2.5s.
        if let Some((seek_target, seek_at)) = self.pending_seek {
            if now.saturating_duration_since(seek_at) <= Duration::from_millis(2500) {
                let player_acked = (raw_pos - seek_target).abs() <= 2.5
                    || smtc_projected.is_some_and(|p| (p - seek_target).abs() <= 2.5);
                if !player_acked && !raw_changed && !ts_changed {
                    self.prev_playing = is_playing;
                    return self.prev_timeline;
                }
            }
            self.pending_seek = None;
        }

        let next_tl = if is_playing != self.prev_playing {
            if !is_playing {
                // Playing -> Paused: freeze at fresh SMTC position if updated, otherwise at running clock.
                let frozen = if raw_changed || ts_changed {
                    raw_pos
                } else {
                    self.prev_timeline.live_position_secs_at(true, now)
                };
                MediaTimeline {
                    position_secs: frozen.clamp(0.0, dur),
                    duration_secs: dur,
                    can_seek: true,
                    updated_at: now,
                }
            } else {
                // Paused -> Playing: resume smoothly from fresh SMTC projection/position or frozen clock.
                let resumed = smtc_projected.unwrap_or_else(|| {
                    if raw_changed || ts_changed {
                        raw_pos
                    } else {
                        self.prev_timeline.position_secs
                    }
                });
                MediaTimeline {
                    position_secs: resumed.clamp(0.0, dur),
                    duration_secs: dur,
                    can_seek: true,
                    updated_at: now,
                }
            }
        } else if is_playing {
            let running = self.prev_timeline.live_position_secs_at(true, now);
            if raw_changed || ts_changed {
                let cand = smtc_projected.unwrap_or(raw_pos).clamp(0.0, dur);
                if (cand - running).abs() > 1.6 {
                    MediaTimeline {
                        position_secs: cand,
                        duration_secs: dur,
                        can_seek: true,
                        updated_at: now,
                    }
                } else {
                    // Already tracking smoothly within ~1.6s — do NOT reset `updated_at` (zero jitter).
                    MediaTimeline {
                        duration_secs: dur,
                        ..self.prev_timeline
                    }
                }
            } else if let Some(proj) = smtc_projected {
                // Self-heal large drift (e.g. after system sleep/wake) while avoiding micro-jitter.
                if (proj - running).abs() > 2.5 {
                    MediaTimeline {
                        position_secs: proj,
                        duration_secs: dur,
                        can_seek: true,
                        updated_at: now,
                    }
                } else {
                    MediaTimeline {
                        duration_secs: dur,
                        ..self.prev_timeline
                    }
                }
            } else {
                // Frozen SMTC `Position` with unchanged/zero `LastUpdatedTime` -> keep smooth running clock!
                MediaTimeline {
                    duration_secs: dur,
                    ..self.prev_timeline
                }
            }
        } else if raw_changed || ts_changed {
            // External seek while paused
            MediaTimeline {
                position_secs: raw_pos,
                duration_secs: dur,
                can_seek: true,
                updated_at: now,
            }
        } else {
            MediaTimeline {
                duration_secs: dur,
                ..self.prev_timeline
            }
        };

        self.prev_dur = dur;
        self.prev_playing = is_playing;
        self.prev_raw_pos = raw_pos;
        self.prev_last_updated_100ns = last_updated_100ns;
        self.prev_timeline = next_tl;
        next_tl
    }
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            title: "Autumn Sanctuary".to_string(),
            artist: "Play any audio or music track".to_string(),
            is_playing: false,
            cover_bytes: None,
            cover_seq: 0,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PerAppAudioSession {
    pub pid: u32,
    pub name: String,
    pub vol_pct: u8,
    pub muted: bool,
    pub active_sound: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WifiNetworkItem {
    pub ssid: String,
    pub profile_name: String,
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    pub has_profile: bool,
    /// `0` = Open, `1` = WPA2-Personal (AES), `2` = WPA3-Personal (SAE), `3` = WPA-Personal
    pub auth_kind: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BtDeviceKind {
    Audio,
    Mouse,
    Keyboard,
    Phone,
    Gamepad,
    Other,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BtDeviceItem {
    pub name: String,
    pub address: u64,
    pub connected: bool,
    pub kind: BtDeviceKind,
    pub battery_pct: Option<u8>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VpnProfileItem {
    pub name: String,
    pub connected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AccessibilityState {
    pub live_captions: bool,
    pub magnifier: bool,
    pub color_filters: bool,
    pub narrator: bool,
    pub mono_audio: bool,
    pub sticky_keys: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ProjectTopology {
    #[default]
    PcOnly,
    Duplicate,
    Extend,
    SecondOnly,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CcSnapshot {
    pub wifi_on: bool,
    pub wifi_name: String,
    pub wifi_signal: u8,
    pub bt_on: bool,
    pub bt_sub: String,
    pub air_on: bool,
    pub acc_on: bool,
    pub saver_on: bool,
    pub cap_on: bool,
    pub night_on: bool,
    pub hot_on: bool,
    pub near_on: bool,
    pub dnd_on: bool,
    pub disp_on: bool,
    pub bright_pct: u8,
    pub vol_pct: u8,
    pub vol_muted: bool,
    pub mic_muted: bool,
    pub mic_name: String,
    pub audio_outputs: Vec<AudioOutputDevice>,
    pub wifi_networks: Vec<WifiNetworkItem>,
    pub bt_devices: Vec<BtDeviceItem>,
    pub vpn_profiles: Vec<VpnProfileItem>,
    pub acc_state: AccessibilityState,
    pub project_topology: ProjectTopology,
    pub wifi_status_msg: String,
    pub bt_status_msg: String,
}

impl Default for CcSnapshot {
    fn default() -> Self {
        Self {
            wifi_on: true,
            wifi_name: "Wi-Fi".to_string(),
            wifi_signal: 85,
            bt_on: false,
            bt_sub: "Off".to_string(),
            air_on: false,
            acc_on: false,
            saver_on: false,
            cap_on: false,
            night_on: false,
            hot_on: false,
            near_on: false,
            dnd_on: false,
            disp_on: false,
            bright_pct: 65,
            vol_pct: 50,
            vol_muted: false,
            mic_muted: false,
            mic_name: "Microphone".to_string(),
            audio_outputs: Vec::new(),
            wifi_networks: Vec::new(),
            bt_devices: Vec::new(),
            vpn_profiles: Vec::new(),
            acc_state: AccessibilityState::default(),
            project_topology: ProjectTopology::PcOnly,
            wifi_status_msg: String::new(),
            bt_status_msg: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum CcAction {
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeek(u32),
    FocusMediaWindow,
    SetAppVolume {
        pid: u32,
        pct: u8,
    },
    ToggleAppMute(u32),
    ToggleWifi,
    OpenWifiList,
    RefreshWifiList,
    ConnectWifi {
        ssid: String,
        profile_name: String,
        password: Option<String>,
        auth_kind: u8,
    },
    DisconnectWifi,
    ToggleBt,
    OpenBtList,
    RefreshBtList,
    ToggleBtDevice {
        name: String,
        address: u64,
        connect: bool,
    },
    ToggleAirplane,
    OpenAccessibility,
    ToggleAccessibilityItem(u8),
    ToggleEnergySaver,
    ToggleCaptions,
    ToggleNightLight,
    ToggleHotspot,
    ToggleNearby,
    ToggleDnd,
    ToggleMicMute,
    RefreshVpnList,
    ToggleVpn {
        name: String,
        connect: bool,
    },
    OpenCast,
    OpenProject,
    SetProjectTopology(ProjectTopology),
    SetBrightness(u8),
    SetVolume(u8),
    ToggleMute,
    SetAudioOutput(String),
    OpenTileSettings(usize),
}

struct SharedState {
    media: MediaSnapshot,
    timeline: MediaTimeline,
    cc: CcSnapshot,
    cc_optimistic_until: Option<Instant>,
    bands: [f32; 12],
    app_sessions: Vec<PerAppAudioSession>,
}

#[derive(Default)]
struct ActionSignal {
    stop: bool,
    pending: bool,
}

struct LiveVolumeAtomics {
    vol_pct: AtomicU8,
    vol_muted: AtomicBool,
    vol_seq: AtomicU32,
    ready: AtomicBool,
}

impl LiveVolumeAtomics {
    fn new() -> Self {
        Self {
            vol_pct: AtomicU8::new(50),
            vol_muted: AtomicBool::new(false),
            vol_seq: AtomicU32::new(0),
            ready: AtomicBool::new(false),
        }
    }

    fn publish(&self, pct: u8, muted: bool) {
        let clamped = pct.min(100);
        let prev_ready = self.ready.swap(true, Ordering::Relaxed);
        let prev_pct = self.vol_pct.swap(clamped, Ordering::Relaxed);
        let prev_muted = self.vol_muted.swap(muted, Ordering::Relaxed);
        if !prev_ready || prev_pct != clamped || prev_muted != muted {
            self.vol_seq.fetch_add(1, Ordering::Release);
        }
    }
}

struct LiveBrightnessAtomics {
    bright_pct: AtomicU8,
    bright_seq: AtomicU32,
    ready: AtomicBool,
}

impl LiveBrightnessAtomics {
    fn new() -> Self {
        Self {
            bright_pct: AtomicU8::new(65),
            bright_seq: AtomicU32::new(0),
            ready: AtomicBool::new(false),
        }
    }

    fn publish(&self, pct: u8) -> bool {
        let clamped = pct.min(100);
        let prev_ready = self.ready.swap(true, Ordering::Relaxed);
        let prev_pct = self.bright_pct.swap(clamped, Ordering::Relaxed);
        if !prev_ready || prev_pct != clamped {
            self.bright_seq.fetch_add(1, Ordering::Release);
            prev_ready && prev_pct != clamped
        } else {
            false
        }
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct EndpointVolumeCallback {
    live: Arc<LiveVolumeAtomics>,
    shared: Arc<Mutex<SharedState>>,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeCallback_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if !pnotify.is_null() {
            let data = unsafe { &*pnotify };
            let pct = (data.fMasterVolume * 100.0).round().clamp(0.0, 100.0) as u8;
            let muted = data.bMuted.as_bool();
            self.live.publish(pct, muted);
            if let Ok(mut g) = self.shared.try_lock() {
                g.cc.vol_pct = pct;
                g.cc.vol_muted = muted;
            }
        }
        Ok(())
    }
}

pub struct SystemMediaEngine {
    shared: Arc<Mutex<SharedState>>,
    live_vol: Arc<LiveVolumeAtomics>,
    live_bright: Arc<LiveBrightnessAtomics>,
    tx: Sender<CcAction>,
    fast_tx: Sender<CcAction>,
    stop: Arc<AtomicBool>,
    stop_wake: Arc<(Mutex<bool>, Condvar)>,
    action_wake: Arc<(Mutex<ActionSignal>, Condvar)>,
    fast_wake: Arc<(Mutex<ActionSignal>, Condvar)>,
    cc_active: Arc<AtomicBool>,
    audio_outputs_active: Arc<AtomicBool>,
    audio_action_seq: Arc<AtomicU64>,
    cc_action_seq: Arc<AtomicU64>,
    viz_frame_ms: Arc<AtomicU32>,
    viz_needed: Arc<AtomicBool>,
    media_thread: Option<JoinHandle<()>>,
    fast_thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
    bright_thread: Option<JoinHandle<()>>,
}

fn sleep_or_stop(wake: &(Mutex<bool>, Condvar), dur: Duration) -> bool {
    let Ok(guard) = wake.0.lock() else {
        return false;
    };
    if *guard {
        return false;
    }
    let res = wake.1.wait_timeout_while(guard, dur, |stopped| !*stopped);
    match res {
        Ok((g, _)) => !*g,
        Err(_) => false,
    }
}

fn wait_for_action_or_timeout(wake: &(Mutex<ActionSignal>, Condvar), dur: Duration) -> bool {
    let Ok(mut guard) = wake.0.lock() else {
        return false;
    };
    if guard.stop {
        return false;
    }
    if guard.pending {
        guard.pending = false;
        return true;
    }
    let res = wake
        .1
        .wait_timeout_while(guard, dur, |s| !s.stop && !s.pending);
    match res {
        Ok((mut g, _)) => {
            if g.stop {
                false
            } else {
                g.pending = false;
                true
            }
        }
        Err(_) => false,
    }
}

impl SystemMediaEngine {
    pub fn new(notify_hwnd: HWND, notify_msg: u32) -> Self {
        let shared = Arc::new(Mutex::new(SharedState {
            media: MediaSnapshot::default(),
            timeline: MediaTimeline::default(),
            cc: CcSnapshot::default(),
            cc_optimistic_until: None,
            bands: [0.0; 12],
            app_sessions: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_wake = Arc::new((Mutex::new(false), Condvar::new()));
        let action_wake = Arc::new((Mutex::new(ActionSignal::default()), Condvar::new()));
        let fast_wake = Arc::new((Mutex::new(ActionSignal::default()), Condvar::new()));
        let cc_active = Arc::new(AtomicBool::new(false));
        let audio_outputs_active = Arc::new(AtomicBool::new(false));
        let audio_action_seq = Arc::new(AtomicU64::new(0));
        let cc_action_seq = Arc::new(AtomicU64::new(0));
        let viz_frame_ms = Arc::new(AtomicU32::new(crate::config::AppConfig::anim_frame_ms_for(
            crate::config::AppConfig::DEFAULT_ANIM_FPS,
        )));
        let viz_needed = Arc::new(AtomicBool::new(true));
        let live_vol = Arc::new(LiveVolumeAtomics::new());
        let live_bright = Arc::new(LiveBrightnessAtomics::new());
        let (tx, rx) = mpsc::channel();
        let (fast_tx, fast_rx) = mpsc::channel();
        let hwnd_raw = notify_hwnd.0 as isize;

        let sh1 = Arc::clone(&shared);
        let lv1 = Arc::clone(&live_vol);
        let st1 = Arc::clone(&stop);
        let awk1 = Arc::clone(&action_wake);
        let cca1 = Arc::clone(&cc_active);
        let aoa1 = Arc::clone(&audio_outputs_active);
        let aseq1 = Arc::clone(&audio_action_seq);
        let cseq1 = Arc::clone(&cc_action_seq);
        let media_thread = thread::Builder::new()
            .name("autumn-media-cc".to_string())
            .spawn(move || {
                run_smtc_and_cc_worker(sh1, lv1, rx, st1, awk1, cca1, aoa1, aseq1, cseq1, hwnd_raw, notify_msg);
            })
            .ok();

        // Dedicated NORMAL-priority Quick Settings command thread so user clicks execute in <1ms
        // without ever queueing behind SMTC, Bluetooth, Wi-Fi, or process scans!
        let shf = Arc::clone(&shared);
        let stf = Arc::clone(&stop);
        let fwk = Arc::clone(&fast_wake);
        let awk_notify = Arc::clone(&action_wake);
        let fast_thread = thread::Builder::new()
            .name("autumn-cc-fast".to_string())
            .spawn(move || {
                run_fast_cc_action_worker(shf, fast_rx, stf, fwk, awk_notify, hwnd_raw, notify_msg);
            })
            .ok();

        let sh2 = Arc::clone(&shared);
        let st2 = Arc::clone(&stop);
        let wk2 = Arc::clone(&stop_wake);
        let fms2 = Arc::clone(&viz_frame_ms);
        let need2 = Arc::clone(&viz_needed);
        let audio_thread = thread::Builder::new()
            .name("autumn-wasapi-viz".to_string())
            .spawn(move || {
                run_wasapi_loopback_worker(sh2, st2, wk2, fms2, need2, hwnd_raw, notify_msg);
            })
            .ok();

        let sh3 = Arc::clone(&shared);
        let lb3 = Arc::clone(&live_bright);
        let st3 = Arc::clone(&stop);
        let wk3 = Arc::clone(&stop_wake);
        let bright_thread = thread::Builder::new()
            .name("autumn-bright-watch".to_string())
            .spawn(move || {
                run_fast_brightness_watcher(sh3, lb3, st3, wk3, hwnd_raw, notify_msg);
            })
            .ok();

        Self {
            shared,
            live_vol,
            live_bright,
            tx,
            fast_tx,
            stop,
            stop_wake,
            action_wake,
            fast_wake,
            cc_active,
            audio_outputs_active,
            audio_action_seq,
            cc_action_seq,
            viz_frame_ms,
            viz_needed,
            media_thread,
            fast_thread,
            audio_thread,
            bright_thread,
        }
    }

    pub fn set_anim_fps(&self, fps: u32) {
        let ms = crate::config::AppConfig::anim_frame_ms_for(fps);
        self.viz_frame_ms.store(ms, Ordering::Relaxed);
    }

    pub fn set_viz_needed(&self, needed: bool) {
        self.viz_needed.store(needed, Ordering::Relaxed);
    }

    pub fn set_cc_active(&self, active: bool) {
        let prev = self.cc_active.swap(active, Ordering::Relaxed);
        if active && !prev {
            if let Ok(mut g) = self.action_wake.0.lock() {
                g.pending = true;
                self.action_wake.1.notify_one();
            }
        }
    }

    pub fn set_audio_outputs_active(&self, active: bool) {
        let prev = self.audio_outputs_active.swap(active, Ordering::Relaxed);
        if active && !prev {
            if let Ok(mut g) = self.action_wake.0.lock() {
                g.pending = true;
                self.action_wake.1.notify_one();
            }
        }
    }

    pub fn media_snapshot(&self) -> MediaSnapshot {
        self.shared
            .lock()
            .map(|g| g.media.clone())
            .unwrap_or_default()
    }

    pub fn media_timeline(&self) -> MediaTimeline {
        self.shared
            .lock()
            .map(|g| g.timeline)
            .unwrap_or_default()
    }

    pub fn cc_snapshot(&self) -> CcSnapshot {
        self.shared
            .lock()
            .map(|g| g.cc.clone())
            .unwrap_or_default()
    }

    /// Lock-free 0ms-latency master volume snapshot updated directly by WASAPI
    /// `IAudioEndpointVolumeCallback::OnNotify`. Returns `Some((vol_pct, muted, seq))`.
    pub fn live_volume_fast(&self) -> Option<(u8, bool, u32)> {
        if !self.live_vol.ready.load(Ordering::Relaxed) {
            return None;
        }
        let seq = self.live_vol.vol_seq.load(Ordering::Acquire);
        let pct = self.live_vol.vol_pct.load(Ordering::Relaxed);
        let muted = self.live_vol.vol_muted.load(Ordering::Relaxed);
        Some((pct, muted, seq))
    }

    /// Lock-free ~35ms-latency hardware display brightness snapshot fed directly by persistent
    /// `\\.\LCD` IOCTL watcher (or DDC/CI fallback). Returns `Some((bright_pct, seq))`.
    pub fn live_brightness_fast(&self) -> Option<(u8, u32)> {
        if !self.live_bright.ready.load(Ordering::Relaxed) {
            return None;
        }
        let seq = self.live_bright.bright_seq.load(Ordering::Acquire);
        let pct = self.live_bright.bright_pct.load(Ordering::Relaxed);
        Some((pct, seq))
    }

    pub fn bands(&self) -> [f32; 12] {
        self.shared
            .lock()
            .map(|g| g.bands)
            .unwrap_or([0.0; 12])
    }

    pub fn app_audio_sessions(&self) -> Vec<PerAppAudioSession> {
        self.shared
            .lock()
            .map(|g| g.app_sessions.clone())
            .unwrap_or_default()
    }

    pub fn is_audio_active(&self) -> bool {
        if let Ok(g) = self.shared.lock() {
            let muted_or_zero = g.cc.vol_muted || g.cc.vol_pct == 0;
            let has_bands = g.bands.iter().any(|&b| b > 0.005);
            return has_bands || (g.media.is_playing && !muted_or_zero);
        }
        false
    }

    pub fn send_action(&self, act: CcAction) {
        let is_fast_cc = matches!(
            act,
            CcAction::ToggleWifi
                | CcAction::ToggleBt
                | CcAction::ToggleAirplane
                | CcAction::ToggleEnergySaver
                | CcAction::ToggleCaptions
                | CcAction::ToggleNightLight
                | CcAction::ToggleHotspot
                | CcAction::ToggleNearby
                | CcAction::ToggleDnd
                | CcAction::ToggleMicMute
                | CcAction::ToggleAccessibilityItem(_)
                | CcAction::ToggleVpn { .. }
                | CcAction::SetBrightness(_)
                | CcAction::SetProjectTopology(_)
        );
        if matches!(
            act,
            CcAction::SetVolume(_) | CcAction::ToggleMute | CcAction::SetAudioOutput(_)
        ) {
            self.audio_action_seq.fetch_add(1, Ordering::AcqRel);
        }
        if is_fast_cc {
            self.cc_action_seq.fetch_add(1, Ordering::AcqRel);
        }
        // Optimistic UI update so toggles, audio outputs, and sliders respond at 0ms latency
        // with a 1.3s optimistic hold preventing stale background scans from flickering them back!
        if let Ok(mut g) = self.shared.lock() {
            if is_fast_cc {
                g.cc_optimistic_until = Some(Instant::now() + Duration::from_millis(1300));
            }
            match &act {
                CcAction::ToggleWifi => {
                    g.cc.wifi_on = !g.cc.wifi_on;
                    if !g.cc.wifi_on {
                        g.cc.wifi_name = "Off".to_string();
                    } else {
                        g.cc.wifi_name = "Wi-Fi".to_string();
                    }
                }
                CcAction::ToggleBt => {
                    g.cc.bt_on = !g.cc.bt_on;
                    g.cc.bt_sub = if g.cc.bt_on { "On" } else { "Off" }.to_string();
                }
                CcAction::ToggleBtDevice {
                    name, connect, ..
                } => {
                    g.cc.bt_status_msg = if *connect {
                        format!("Connecting {}...", name)
                    } else {
                        format!("Disconnecting {}...", name)
                    };
                }
                CcAction::ToggleAirplane => g.cc.air_on = !g.cc.air_on,
                CcAction::ToggleEnergySaver => g.cc.saver_on = !g.cc.saver_on,
                CcAction::ToggleCaptions => {
                    g.cc.cap_on = !g.cc.cap_on;
                    g.cc.acc_state.live_captions = g.cc.cap_on;
                }
                CcAction::ToggleNightLight => g.cc.night_on = !g.cc.night_on,
                CcAction::ToggleHotspot => g.cc.hot_on = !g.cc.hot_on,
                CcAction::ToggleNearby => g.cc.near_on = !g.cc.near_on,
                CcAction::ToggleDnd => g.cc.dnd_on = !g.cc.dnd_on,
                CcAction::ToggleMicMute => g.cc.mic_muted = !g.cc.mic_muted,
                CcAction::ToggleAccessibilityItem(idx) => {
                    match *idx {
                        0 => {
                            g.cc.acc_state.live_captions = !g.cc.acc_state.live_captions;
                            g.cc.cap_on = g.cc.acc_state.live_captions;
                        }
                        1 => g.cc.acc_state.magnifier = !g.cc.acc_state.magnifier,
                        2 => g.cc.acc_state.color_filters = !g.cc.acc_state.color_filters,
                        3 => g.cc.acc_state.narrator = !g.cc.acc_state.narrator,
                        4 => g.cc.acc_state.mono_audio = !g.cc.acc_state.mono_audio,
                        5 => g.cc.acc_state.sticky_keys = !g.cc.acc_state.sticky_keys,
                        _ => {}
                    }
                    g.cc.acc_on = g.cc.acc_state.live_captions
                        || g.cc.acc_state.magnifier
                        || g.cc.acc_state.color_filters
                        || g.cc.acc_state.narrator
                        || g.cc.acc_state.mono_audio
                        || g.cc.acc_state.sticky_keys;
                }
                CcAction::ToggleVpn { name, connect } => {
                    for p in &mut g.cc.vpn_profiles {
                        if p.name.eq_ignore_ascii_case(name) {
                            p.connected = *connect;
                        }
                    }
                }
                CcAction::SetBrightness(b) => {
                    let cl = (*b).min(100);
                    g.cc.bright_pct = cl;
                    self.live_bright.publish(cl);
                }
                CcAction::SetVolume(v) => {
                    g.cc.vol_pct = (*v).min(100);
                    g.cc.vol_muted = false;
                }
                CcAction::ToggleMute => g.cc.vol_muted = !g.cc.vol_muted,
                CcAction::SetAudioOutput(target_id) => {
                    for dev in &mut g.cc.audio_outputs {
                        dev.is_default = dev.id == *target_id;
                    }
                }
                CcAction::MediaPlayPause => g.media.is_playing = !g.media.is_playing,
                CcAction::MediaSeek(secs) => {
                    g.timeline.position_secs = (*secs as f32).min(g.timeline.duration_secs.max(*secs as f32));
                    g.timeline.updated_at = Instant::now();
                }
                CcAction::SetAppVolume { pid, pct } => {
                    let clamped = (*pct).min(100);
                    for s in &mut g.app_sessions {
                        if s.pid == *pid {
                            s.vol_pct = clamped;
                            if clamped > 0 {
                                s.muted = false;
                            }
                        }
                    }
                }
                CcAction::ToggleAppMute(pid) => {
                    for s in &mut g.app_sessions {
                        if s.pid == *pid {
                            s.muted = !s.muted;
                        }
                    }
                }
                _ => {}
            }
        }
        if is_fast_cc {
            let _ = self.fast_tx.send(act);
            if let Ok(mut g) = self.fast_wake.0.lock() {
                g.pending = true;
                self.fast_wake.1.notify_one();
            }
        } else {
            let _ = self.tx.send(act);
            if let Ok(mut g) = self.action_wake.0.lock() {
                g.pending = true;
                self.action_wake.1.notify_one();
            }
        }
    }

    fn signal_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.stop_wake.0.lock() {
            *g = true;
            self.stop_wake.1.notify_all();
        }
        if let Ok(mut g) = self.action_wake.0.lock() {
            g.stop = true;
            self.action_wake.1.notify_all();
        }
        if let Ok(mut g) = self.fast_wake.0.lock() {
            g.stop = true;
            self.fast_wake.1.notify_all();
        }
    }

    /// Signals background media/audio workers to stop without blocking on `.join()`.
    /// Used on OS session shutdown (`WM_ENDSESSION`) so stuck WinRT/WASAPI COM calls
    /// never cause `AppHangTransient`.
    pub fn request_stop_no_block(&mut self) {
        self.signal_stop();
        let _ = self.media_thread.take();
        let _ = self.fast_thread.take();
        let _ = self.audio_thread.take();
        let _ = self.bright_thread.take();
    }

    pub fn shutdown(&mut self) {
        self.signal_stop();
        let deadline = Instant::now() + Duration::from_millis(250);
        for maybe_h in [
            self.media_thread.take(),
            self.fast_thread.take(),
            self.audio_thread.take(),
            self.bright_thread.take(),
        ] {
            if let Some(h) = maybe_h {
                while !h.is_finished() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if h.is_finished() {
                    let _ = h.join();
                }
            }
        }
    }
}

impl Drop for SystemMediaEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Gently defers non-essential WinRT/WASAPI worker initialization during the first 90s of Windows
/// boot so AutumnDeck never contends with Explorer, Audio Service, or logon startup tasks.
fn defer_on_fresh_boot(stop: &AtomicBool) {
    if unsafe { GetTickCount64() } >= 90_000 {
        return;
    }
    for _ in 0..15 {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Dedicated NORMAL-priority Quick Settings command worker so clicks & brightness drags execute
/// immediately without waiting behind slow SMTC/Bluetooth/Wi-Fi background scans.
fn run_fast_cc_action_worker(
    shared: Arc<Mutex<SharedState>>,
    rx: Receiver<CcAction>,
    stop: Arc<AtomicBool>,
    fast_wake: Arc<(Mutex<ActionSignal>, Condvar)>,
    media_wake: Arc<(Mutex<ActionSignal>, Condvar)>,
    hwnd_raw: isize,
    notify_msg: u32,
) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let mut local_heavy = CcHeavyCache::default();
    while !stop.load(Ordering::Relaxed) {
        let mut latest_bright: Option<u8> = None;
        let mut cmds: Vec<CcAction> = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            if let CcAction::SetBrightness(b) = cmd {
                latest_bright = Some(b);
            } else {
                cmds.push(cmd);
            }
        }
        let mut did_any = false;
        if let Some(b) = latest_bright {
            set_lcd_brightness(b);
            if let Ok(mut g) = shared.lock() {
                g.cc.bright_pct = b.min(100);
            }
            did_any = true;
        }
        let mut should_resync = false;
        for cmd in cmds {
            match cmd {
                CcAction::ToggleMicMute => {
                    let next_m = toggle_mic_mute();
                    if let Ok(mut g) = shared.lock() {
                        g.cc.mic_muted = next_m;
                    }
                    did_any = true;
                }
                CcAction::ToggleDnd => {
                    let next_d = toggle_dnd_state();
                    if let Ok(mut g) = shared.lock() {
                        g.cc.dnd_on = next_d;
                    }
                    did_any = true;
                }
                CcAction::ToggleAccessibilityItem(idx) => {
                    toggle_accessibility_item(idx);
                    let st = read_accessibility_state();
                    if let Ok(mut g) = shared.lock() {
                        g.cc.acc_state = st;
                        g.cc.cap_on = st.live_captions;
                        g.cc.acc_on = st.live_captions
                            || st.magnifier
                            || st.color_filters
                            || st.narrator
                            || st.mono_audio
                            || st.sticky_keys;
                    }
                    did_any = true;
                }
                CcAction::ToggleVpn { name, connect } => {
                    let _ = toggle_vpn_connection(&name, connect);
                    let vpns = enumerate_vpn_profiles();
                    if let Ok(mut g) = shared.lock() {
                        g.cc.vpn_profiles = vpns;
                    }
                    did_any = true;
                }
                other => {
                    execute_single_action(other, None, 0, &mut local_heavy);
                    did_any = true;
                    should_resync = true;
                }
            }
        }
        if did_any && hwnd_raw != 0 && notify_msg != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut c_void)),
                    notify_msg,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if should_resync {
            if let Ok(mut g) = media_wake.0.lock() {
                g.pending = true;
                media_wake.1.notify_one();
            }
        }
        if !wait_for_action_or_timeout(&fast_wake, Duration::from_secs(2)) {
            break;
        }
    }
    unsafe {
        RoUninitialize();
    }
}

fn run_smtc_and_cc_worker(
    shared: Arc<Mutex<SharedState>>,
    live_vol: Arc<LiveVolumeAtomics>,
    rx: Receiver<CcAction>,
    stop: Arc<AtomicBool>,
    action_wake: Arc<(Mutex<ActionSignal>, Condvar)>,
    cc_active: Arc<AtomicBool>,
    audio_outputs_active: Arc<AtomicBool>,
    audio_action_seq: Arc<AtomicU64>,
    cc_action_seq: Arc<AtomicU64>,
    hwnd_raw: isize,
    notify_msg: u32,
) {
    defer_on_fresh_boot(&stop);
    if stop.load(Ordering::Relaxed) {
        return;
    }
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }

    let mut manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()
        .and_then(|op| op.join().ok());
    let mut last_smtc_retry = Instant::now();
    let mut smtc_retry_count: u8 = 0;

    let mut cached_vol = CachedAudioVolume::new(Arc::clone(&live_vol), Arc::clone(&shared));
    // Immediately attach event-driven WASAPI volume callback so keyboard volume keys update at 0ms latency!
    let _ = cached_vol.read_volume();
    let mut cached_sess_mgr: Option<IAudioSessionManager2> = None;
    let active_desktop_hwnd = Arc::new(AtomicIsize::new(0));
    let mut prefer_desktop = false;
    let mut prev_media_key = (String::new(), String::new(), false, 0u64);
    let mut timeline_tracker = SmtcTimelineTracker::default();
    let mut thumb_retry_count: u8 = 0;
    let mut last_thumb_retry = Instant::now() - Duration::from_secs(10);
    let mut last_univ_audio: Option<(UniversalAudioMatch, Instant)> = None;
    let mut self_echo_guard = SelfEchoGuard::default();
    let mut prev_app_sessions: Vec<PerAppAudioSession> = Vec::new();
    let mut cached_pid_exe_names: HashMap<u32, (String, String)> = HashMap::new();

    let mut last_cc_sync = Instant::now() - Duration::from_secs(20);
    let mut last_audio_enum = Instant::now() - Duration::from_secs(10);
    let mut last_media_sync = Instant::now() - Duration::from_secs(10);
    let mut cached_player_pids: HashMap<u32, DesktopPlayerKind> = HashMap::new();
    let mut cached_pid_classes: HashMap<u32, Option<DesktopPlayerKind>> = HashMap::new();
    let mut last_player_pid_scan = Instant::now() - Duration::from_secs(20);
    let mut cc_heavy_cache = CcHeavyCache::default();
    let mut last_thumb_key = String::new();
    let mut last_cover_seq = 0u64;
    let mut cached_cover: Option<Arc<Vec<u8>>> = None;
    let mut prev_cc: Option<CcSnapshot> = None;

    while !stop.load(Ordering::Relaxed) {
        // Drain queued commands: coalesce rapid brightness/volume drags, preserve relative
        // order of fast audio actions (SetAudioOutput / ToggleMute / SetVolume) so switching
        // devices and muting execute in <5ms without triggering a slow Control Center scan.
        let mut latest_bright: Option<u8> = None;
        let mut fast_audio_cmds: Vec<CcAction> = Vec::new();
        let mut other_cmds: Vec<CcAction> = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                CcAction::SetBrightness(b) => latest_bright = Some(b),
                CcAction::SetVolume(v) => {
                    if let Some(CcAction::SetVolume(prev_v)) = fast_audio_cmds.last_mut() {
                        *prev_v = v;
                    } else {
                        fast_audio_cmds.push(CcAction::SetVolume(v));
                    }
                }
                CcAction::SetAppVolume { pid, pct } => {
                    if let Some(CcAction::SetAppVolume { pid: pp, pct: pv }) = fast_audio_cmds.last_mut() {
                        if *pp == pid {
                            *pv = pct;
                        } else {
                            fast_audio_cmds.push(CcAction::SetAppVolume { pid, pct });
                        }
                    } else {
                        fast_audio_cmds.push(CcAction::SetAppVolume { pid, pct });
                    }
                }
                CcAction::ToggleAppMute(pid) => fast_audio_cmds.push(CcAction::ToggleAppMute(pid)),
                CcAction::ToggleMute => fast_audio_cmds.push(CcAction::ToggleMute),
                CcAction::SetAudioOutput(id) => {
                    if let Some(CcAction::SetAudioOutput(prev_id)) = fast_audio_cmds.last_mut() {
                        *prev_id = id;
                    } else {
                        fast_audio_cmds.push(CcAction::SetAudioOutput(id));
                    }
                }
                other => other_cmds.push(other),
            }
        }

        let mut slider_dragged = false;
        let mut audio_fast_changed = false;
        if let Some(b) = latest_bright {
            set_lcd_brightness(b);
            if let Ok(mut g) = shared.lock() {
                g.cc.bright_pct = b.min(100);
            }
            slider_dragged = true;
        }
        if !fast_audio_cmds.is_empty() {
            let seq_at_drain = audio_action_seq.load(Ordering::Acquire);
            let mut switched_endpoint = false;
            for acmd in fast_audio_cmds {
                match acmd {
                    CcAction::SetVolume(v) => {
                        cached_vol.set_volume(v, Some(false));
                        slider_dragged = true;
                    }
                    CcAction::ToggleMute => {
                        cached_vol.toggle_mute();
                    }
                    CcAction::SetAudioOutput(target_id) => {
                        let _ = set_default_audio_endpoint(&target_id);
                        cached_vol.invalidate();
                        let _ = cached_sess_mgr.take();
                        switched_endpoint = true;
                    }
                    CcAction::SetAppVolume { pid, pct } => {
                        unsafe {
                            let _ = set_app_session_volume(&mut cached_sess_mgr, pid, pct);
                        }
                    }
                    CcAction::ToggleAppMute(pid) => {
                        unsafe {
                            let _ = toggle_app_session_mute(&mut cached_sess_mgr, pid);
                        }
                    }
                    _ => {}
                }
            }
            let (vol_pct, vol_muted, ep_changed) = cached_vol.read_volume();
            let refreshed_outputs = if switched_endpoint || ep_changed {
                last_audio_enum = Instant::now();
                Some(cached_vol.enumerate_outputs())
            } else {
                None
            };
            // Only overwrite shared audio state if no newer UI click arrived while COM ran
            if audio_action_seq.load(Ordering::Acquire) == seq_at_drain {
                if let Ok(mut g) = shared.lock() {
                    g.cc.vol_pct = vol_pct;
                    g.cc.vol_muted = vol_muted;
                    if let Some(ref outs) = refreshed_outputs {
                        g.cc.audio_outputs = outs.clone();
                    }
                }
                if let Some(ref mut prev) = prev_cc {
                    prev.vol_pct = vol_pct;
                    prev.vol_muted = vol_muted;
                    if let Some(outs) = refreshed_outputs {
                        prev.audio_outputs = outs;
                    }
                }
            }
            audio_fast_changed = true;
        }

        let mut had_action = false;
        let mut had_media_cmd = false;
        for cmd in other_cmds {
            if let CcAction::MediaSeek(secs) = cmd {
                timeline_tracker.note_user_seek(secs as f32, Instant::now());
            }
            if matches!(
                cmd,
                CcAction::MediaPrev | CcAction::MediaPlayPause | CcAction::MediaNext | CcAction::MediaSeek(_)
            ) {
                had_media_cmd = true;
            }
            execute_single_action(
                cmd,
                manager.as_ref(),
                active_desktop_hwnd.load(Ordering::Relaxed),
                &mut cc_heavy_cache,
            );
            had_action = true;
        }
        if had_action {
            if had_media_cmd && active_desktop_hwnd.load(Ordering::Relaxed) != 0 {
                thread::sleep(Duration::from_millis(75));
            }
            last_cc_sync = Instant::now() - Duration::from_secs(10);
            last_media_sync = Instant::now() - Duration::from_secs(10);
        } else if slider_dragged {
            // Confirm hardware state calmly after dragging stops instead of blocking drag frames
            last_cc_sync = Instant::now() - Duration::from_millis(850);
        }
        if audio_fast_changed && hwnd_raw != 0 && notify_msg != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut c_void)),
                    notify_msg,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }

        // Poll SMTC + Desktop Media Players calmly (500ms while playing, 1000ms while idle)
        // so background media monitoring uses ~0% CPU instead of hammering Win32 snapshots.
        let media_poll_ms = if prev_media_key.2 || active_desktop_hwnd.load(Ordering::Relaxed) != 0 {
            500
        } else {
            1000
        };
        if last_media_sync.elapsed() >= Duration::from_millis(media_poll_ms) {
            last_media_sync = Instant::now();

            // 1. Read best SMTC session across ALL active sessions (prefer Playing over stale Paused!)
            // On Windows 10 logon, SMTC COM activation can temporarily fail with 0x80040154 before
            // the shell finishes starting — retry calmly every 8s up to ~2 minutes so users never
            // need a manual Task Scheduler startup delay.
            if manager.is_none()
                && smtc_retry_count < 15
                && last_smtc_retry.elapsed() >= Duration::from_secs(8)
            {
                last_smtc_retry = Instant::now();
                smtc_retry_count = smtc_retry_count.saturating_add(1);
                manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    .ok()
                    .and_then(|op| op.join().ok());
            }

            let mut smtc_has_session = false;
            let mut smtc_playing = false;
            let mut smtc_title = String::new();
            let mut smtc_artist = String::new();
            let mut smtc_props_opt = None;
            let mut smtc_timeline = MediaTimeline::default();

            if let Some(ref mgr) = manager {
                if let Some((sess, is_play, props_opt)) = select_best_smtc_session(mgr) {
                    smtc_playing = is_play;
                    if let Some(props) = props_opt {
                        let t = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
                        let a = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
                        if !t.trim().is_empty() || !a.trim().is_empty() {
                            smtc_has_session = true;
                            smtc_title = t;
                            smtc_artist = a;
                            smtc_props_opt = Some(props);
                        }
                    }
                    if let Ok(tl) = sess.GetTimelineProperties() {
                        let start_t = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                        let end_t = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
                        let pos_t = tl.Position().map(|t| t.Duration).unwrap_or(0);
                        let last_upd_100ns = tl
                            .LastUpdatedTime()
                            .map(|dt| dt.UniversalTime)
                            .unwrap_or(0);
                        let dur = ((end_t - start_t).max(0) as f64 / 10_000_000.0) as f32;
                        let pos = ((pos_t - start_t).max(0) as f64 / 10_000_000.0) as f32;
                        smtc_timeline = timeline_tracker.reconcile(
                            &smtc_title,
                            &smtc_artist,
                            smtc_playing,
                            pos,
                            dur,
                            last_upd_100ns,
                            utc_now_filetime_100ns(),
                            Instant::now(),
                        );
                    } else {
                        timeline_tracker.reset();
                    }
                } else {
                    timeline_tracker.reset();
                }
            } else {
                timeline_tracker.reset();
            }

            // 1b. Poll live WASAPI per-app render sessions (powers Per-App Volume Mixer AND captures
            // ANY non-SMTC browser/app audio such as Reddit videos, X/Twitch clips, Discord, games!)
            let (app_sessions, raw_sound_pids, self_peak) = unsafe {
                poll_wasapi_render_sessions(&mut cached_sess_mgr, &mut cached_pid_exe_names)
            };
            let apps_changed = app_sessions != prev_app_sessions;
            if apps_changed {
                prev_app_sessions = app_sessions.clone();
            }

            // Filter out known loopback/DSP/clip-capture processes, user-configured ignored apps,
            // AND any unknown app whose audio mirrors AutumnDeck's own soundscape (Issue #30).
            let self_audible =
                crate::soundscapes::is_soundscape_actively_playing() || self_peak > 0.0004;
            let now_ts = Instant::now();
            let user_ignored = snapshot_user_ignored_audio_apps();
            let mut candidate_exe_peaks: Vec<(u32, String, String, f32)> = Vec::new();
            for &(pid, peak) in &raw_sound_pids {
                if let Some((full_path, exe)) =
                    unsafe { query_pid_exe_path_and_name(pid, &mut cached_pid_exe_names) }
                {
                    let low = exe.to_ascii_lowercase();
                    if is_ignored_universal_audio_exe(&low, &user_ignored) {
                        continue;
                    }
                    candidate_exe_peaks.push((pid, full_path, low, peak));
                }
            }
            let filtered_sound_pids = self_echo_guard.filter_candidates(
                &candidate_exe_peaks,
                self_audible,
                self_peak,
                now_ts,
            );

            // 2. Read WASAPI active audio sessions & desktop media player windows
            // Skip full process snapshot while SMTC is already actively playing.
            let desk_opt = if smtc_playing {
                None
            } else {
                detect_desktop_player(
                    &mut cached_sess_mgr,
                    &mut cached_player_pids,
                    &mut cached_pid_classes,
                    &mut last_player_pid_scan,
                )
            };

            // 2b. Universal active audio fallback (captures Reddit, X, Twitch, Instagram, Discord,
            // or ANY app playing sound right now when SMTC & dedicated desktop players are NOT playing!)
            let desk_is_playing = desk_opt.as_ref().is_some_and(|d| d.is_playing);
            let univ_opt = if !smtc_playing && !desk_is_playing {
                if let Some(found) = unsafe {
                    detect_any_active_audio_app(&filtered_sound_pids, &mut cached_pid_exe_names)
                } {
                    if let Some((_, _, ref top_exe, _)) = candidate_exe_peaks
                        .iter()
                        .find(|(p, _, _, _)| filtered_sound_pids.first().map(|x| x.0) == Some(*p))
                    {
                        self_echo_guard.note_triggered_mute(top_exe, self_audible, now_ts);
                    }
                    last_univ_audio = Some((found.clone(), now_ts));
                    Some(found)
                } else if let Some((ref prev_u, at)) = last_univ_audio {
                    // If our self-echo detector just flagged the triggering app as a loopback echo,
                    // release the 2.4s hold immediately so Soundscape resumes without a 2.7s hiccup!
                    if self_echo_guard.was_trigger_invalidated(now_ts) {
                        last_univ_audio = None;
                        None
                    } else if at.elapsed() <= Duration::from_millis(2400) {
                        // Hold gracefully across 2.4s brief silence gaps (e.g., speech pauses / scrolling)
                        Some(prev_u.clone())
                    } else {
                        last_univ_audio = None;
                        None
                    }
                } else {
                    None
                }
            } else {
                last_univ_audio = None;
                None
            };

            if smtc_playing {
                prefer_desktop = false;
            } else if desk_is_playing {
                prefer_desktop = true;
            } else if desk_opt.is_none() {
                prefer_desktop = false;
            }

            let use_univ = !smtc_playing && !desk_is_playing && univ_opt.is_some();
            let use_desktop = !smtc_playing
                && !use_univ
                && desk_opt.as_ref().is_some_and(|d| d.is_playing || !smtc_has_session || prefer_desktop);

            let mut next_media = MediaSnapshot::default();
            if use_univ {
                if let Some(univ) = univ_opt {
                    active_desktop_hwnd.store(univ.hwnd, Ordering::Relaxed);
                    next_media.title = univ.title;
                    next_media.artist = univ.artist;
                    next_media.is_playing = true;
                    let thumb_key = format!("UNIV|{}|{}", univ.exe_path, next_media.artist);
                    if thumb_key != last_thumb_key {
                        last_thumb_key = thumb_key;
                        thumb_retry_count = 0;
                        cached_cover = if !univ.exe_path.is_empty() {
                            extract_shell_thumbnail_bmp(Path::new(&univ.exe_path)).map(Arc::new)
                        } else {
                            None
                        };
                        last_cover_seq += 1;
                    }
                }
            } else if use_desktop {
                if let Some(desk) = desk_opt {
                    active_desktop_hwnd.store(desk.hwnd, Ordering::Relaxed);
                    next_media.title = desk.title;
                    next_media.artist = desk.artist;
                    next_media.is_playing = desk.is_playing;

                    let thumb_key = format!(
                        "DESK|{}|{}|{}",
                        desk.kind.exe_tag(),
                        next_media.title,
                        next_media.artist
                    );
                    if thumb_key != last_thumb_key {
                        last_thumb_key = thumb_key;
                        thumb_retry_count = 0;
                        cached_cover = read_desktop_player_cover(
                            desk.kind,
                            &desk.raw_title,
                            &next_media.title,
                            &next_media.artist,
                        )
                        .map(Arc::new);
                        last_cover_seq += 1;
                    }
                }
            } else if smtc_has_session {
                active_desktop_hwnd.store(0, Ordering::Relaxed);
                next_media.is_playing = smtc_playing;
                if !smtc_title.trim().is_empty() {
                    next_media.title = smtc_title;
                }
                if !smtc_artist.trim().is_empty() {
                    next_media.artist = smtc_artist;
                }
                let thumb_key = format!("SMTC|{}|{}", next_media.title, next_media.artist);
                if thumb_key != last_thumb_key {
                    last_thumb_key = thumb_key;
                    thumb_retry_count = 0;
                    last_thumb_retry = Instant::now();
                    cached_cover = smtc_props_opt
                        .as_ref()
                        .and_then(read_smtc_thumbnail)
                        .map(Arc::new);
                    last_cover_seq += 1;
                } else if cached_cover.is_none()
                    && thumb_retry_count < 10
                    && last_thumb_retry.elapsed() >= Duration::from_millis(650)
                {
                    // Edge / Chrome / Spotify Web often push Title/Artist before thumbnail finishes fetching!
                    thumb_retry_count += 1;
                    last_thumb_retry = Instant::now();
                    if let Some(bytes) = smtc_props_opt.as_ref().and_then(read_smtc_thumbnail) {
                        cached_cover = Some(Arc::new(bytes));
                        last_cover_seq += 1;
                    }
                }
            } else {
                active_desktop_hwnd.store(0, Ordering::Relaxed);
                if last_thumb_key != "IDLE" {
                    last_thumb_key = "IDLE".to_string();
                    thumb_retry_count = 0;
                    cached_cover = None;
                    last_cover_seq += 1;
                }
            }

            next_media.cover_bytes = cached_cover.clone();
            next_media.cover_seq = last_cover_seq;

            let cur_media_key = (
                next_media.title.clone(),
                next_media.artist.clone(),
                next_media.is_playing,
                next_media.cover_seq,
            );
            let media_changed = cur_media_key != prev_media_key;
            prev_media_key = cur_media_key;

            if let Ok(mut g) = shared.lock() {
                g.media = next_media;
                g.timeline = if smtc_has_session && !use_univ && !use_desktop {
                    smtc_timeline
                } else {
                    MediaTimeline::default()
                };
                if apps_changed {
                    g.app_sessions = app_sessions;
                }
            }
            if (had_action || media_changed || apps_changed)
                && hwnd_raw != 0
                && notify_msg != 0
            {
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd_raw as *mut c_void)), notify_msg, WPARAM(0), LPARAM(0));
                }
            }
        }

        // Poll Control Center hardware/OS state calmly (4.5s when CC visible, 12s when covered,
        // or immediately on any user toggle), plus ultra-lightweight cached COM volume/mute check
        // on each wake (~450ms, <15us with zero endpoint re-enumeration RPCs).
        let want_outputs = audio_outputs_active.load(Ordering::Relaxed);
        let cc_vis = cc_active.load(Ordering::Relaxed);
        let cc_interval_ms = if cc_vis { 4500 } else { 12_000 };
        if !stop.load(Ordering::Relaxed)
            && (had_action
                || prev_cc.is_none()
                || last_cc_sync.elapsed() >= Duration::from_millis(cc_interval_ms))
        {
            let seq_before = audio_action_seq.load(Ordering::Acquire);
            let cc_seq_before = cc_action_seq.load(Ordering::Acquire);
            last_cc_sync = Instant::now();
            let mut cc = if had_action || cc_vis {
                collect_cc_snapshot(&mut cached_vol, want_outputs, &mut cc_heavy_cache, had_action)
            } else {
                let seed = prev_cc.as_ref().cloned().unwrap_or_default();
                collect_cc_snapshot_light(&seed, &mut cached_vol, want_outputs)
            };
            if want_outputs {
                last_audio_enum = Instant::now();
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let cc_changed = {
                if let Ok(mut g) = shared.lock() {
                    // Never clobber newer optimistic volume/mute/endpoint clicks with a stale snapshot
                    if audio_action_seq.load(Ordering::Acquire) != seq_before {
                        cc.vol_pct = g.cc.vol_pct;
                        cc.vol_muted = g.cc.vol_muted;
                        cc.audio_outputs = g.cc.audio_outputs.clone();
                    }
                    // Never clobber optimistic Quick Settings toggles while Windows is applying them!
                    let holding_opt = cc_action_seq.load(Ordering::Acquire) != cc_seq_before
                        || g.cc_optimistic_until.map(|t| t > Instant::now()).unwrap_or(false);
                    if holding_opt {
                        cc.wifi_on = g.cc.wifi_on;
                        cc.bt_on = g.cc.bt_on;
                        cc.air_on = g.cc.air_on;
                        cc.saver_on = g.cc.saver_on;
                        cc.cap_on = g.cc.cap_on;
                        cc.night_on = g.cc.night_on;
                        cc.hot_on = g.cc.hot_on;
                        cc.near_on = g.cc.near_on;
                        cc.dnd_on = g.cc.dnd_on;
                        cc.mic_muted = g.cc.mic_muted;
                        cc.bright_pct = g.cc.bright_pct;
                        cc.acc_state = g.cc.acc_state;
                    }
                    let changed = prev_cc.as_ref() != Some(&cc);
                    g.cc = cc.clone();
                    if changed {
                        prev_cc = Some(cc);
                    }
                    changed
                } else {
                    false
                }
            };
            if (had_action || cc_changed) && hwnd_raw != 0 && notify_msg != 0 {
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd_raw as *mut c_void)), notify_msg, WPARAM(0), LPARAM(0));
                }
            }
        } else if !stop.load(Ordering::Relaxed) {
            if let Some(ref mut prev) = prev_cc {
                let seq_before = audio_action_seq.load(Ordering::Acquire);
                let (vol_pct, vol_muted, ep_changed) = cached_vol.read_volume();
                let need_enum = want_outputs
                    && (ep_changed
                        || prev.audio_outputs.is_empty()
                        || last_audio_enum.elapsed() >= Duration::from_millis(2000));
                let new_outputs = if need_enum {
                    last_audio_enum = Instant::now();
                    Some(cached_vol.enumerate_outputs())
                } else {
                    None
                };
                if audio_action_seq.load(Ordering::Acquire) == seq_before {
                    let outputs_changed = new_outputs
                        .as_ref()
                        .is_some_and(|outs| *outs != prev.audio_outputs);
                    if prev.vol_pct != vol_pct || prev.vol_muted != vol_muted || outputs_changed {
                        prev.vol_pct = vol_pct;
                        prev.vol_muted = vol_muted;
                        if let Some(outs) = new_outputs {
                            prev.audio_outputs = outs;
                        }
                        if let Ok(mut g) = shared.lock() {
                            g.cc.vol_pct = prev.vol_pct;
                            g.cc.vol_muted = prev.vol_muted;
                            if outputs_changed {
                                g.cc.audio_outputs = prev.audio_outputs.clone();
                            }
                        }
                        if hwnd_raw != 0 && notify_msg != 0 {
                            unsafe {
                                let _ = PostMessageW(
                                    Some(HWND(hwnd_raw as *mut c_void)),
                                    notify_msg,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }
            }
        }

        if !wait_for_action_or_timeout(&action_wake, Duration::from_millis(450)) {
            break;
        }
    }

    unsafe {
        RoUninitialize();
    }
}

fn select_best_smtc_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<(
    windows::Media::Control::GlobalSystemMediaTransportControlsSession,
    bool,
    Option<windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties>,
)> {
    let cur_id = mgr
        .GetCurrentSession()
        .ok()
        .and_then(|s| s.SourceAppUserModelId().ok())
        .map(|h| h.to_string_lossy());
    let mut best: Option<(
        i32,
        windows::Media::Control::GlobalSystemMediaTransportControlsSession,
        bool,
        Option<windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties>,
    )> = None;

    if let Ok(sessions) = mgr.GetSessions() {
        let count = sessions.Size().unwrap_or(0);
        for i in 0..count {
            let Ok(sess) = sessions.GetAt(i) else { continue };
            let playing = sess
                .GetPlaybackInfo()
                .ok()
                .and_then(|p| p.PlaybackStatus().ok())
                .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                .unwrap_or(false);
            let props = sess
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|op| op.join().ok());
            let has_meta = props.as_ref().is_some_and(|p| {
                !p.Title().map(|h| h.to_string_lossy()).unwrap_or_default().trim().is_empty()
                    || !p.Artist().map(|h| h.to_string_lossy()).unwrap_or_default().trim().is_empty()
            });
            let is_cur = cur_id.as_ref().is_some_and(|cid| {
                sess.SourceAppUserModelId()
                    .ok()
                    .map(|h| h.to_string_lossy() == *cid)
                    .unwrap_or(false)
            });
            let mut score = 0i32;
            if playing {
                score += 100;
            }
            if has_meta {
                score += 20;
            }
            if is_cur {
                score += 5;
            }
            if best.as_ref().is_none_or(|(bs, _, _, _)| score > *bs) {
                best = Some((score, sess, playing, props));
            }
        }
    }
    if let Some((_, sess, playing, props)) = best {
        return Some((sess, playing, props));
    }
    let sess = mgr.GetCurrentSession().ok()?;
    let playing = sess
        .GetPlaybackInfo()
        .ok()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    let props = sess
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.join().ok());
    Some((sess, playing, props))
}

#[derive(Clone, Debug)]
struct UniversalAudioMatch {
    hwnd: isize,
    exe_path: String,
    title: String,
    artist: String,
}

unsafe fn query_pid_exe_path_and_name(
    pid: u32,
    cache: &mut HashMap<u32, (String, String)>,
) -> Option<(String, String)> {
    if cache.len() > 128 {
        cache.clear();
    }
    if let Some(hit) = cache.get(&pid) {
        return Some(hit.clone());
    }
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 320];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(h);
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let exe = full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string();
    let pair = (full, exe);
    cache.insert(pid, pair.clone());
    Some(pair)
}

fn friendly_exe_display_name(exe: &str) -> String {
    let low = exe.to_ascii_lowercase();
    match low.as_str() {
        "msedge.exe" => "Microsoft Edge".to_string(),
        "chrome.exe" => "Google Chrome".to_string(),
        "brave.exe" => "Brave".to_string(),
        "firefox.exe" => "Firefox".to_string(),
        "opera.exe" => "Opera".to_string(),
        "vivaldi.exe" => "Vivaldi".to_string(),
        "arc.exe" => "Arc".to_string(),
        "spotify.exe" => "Spotify".to_string(),
        "discord.exe" => "Discord".to_string(),
        "telegram.exe" => "Telegram".to_string(),
        "whatsapp.exe" => "WhatsApp".to_string(),
        "vlc.exe" => "VLC".to_string(),
        "genshinimpact.exe" => "Genshin Impact".to_string(),
        "obs64.exe" => "OBS Studio".to_string(),
        "steamwebhelper.exe" => "Steam".to_string(),
        _ => {
            let stem = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
            let mut ch = stem.chars();
            match ch.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), ch.as_str()),
                None => "App".to_string(),
            }
        }
    }
}

/// Cleans browser/app window titles so Reddit, Twitch, X, YouTube, Discord, or any app playing
/// live audio shows a crisp `(Title, Source)` pair in the Dynamic Notch.
pub(crate) fn parse_universal_audio_title(exe: &str, raw_title: &str) -> (String, String) {
    let mut t = raw_title.trim().to_string();
    let app = friendly_exe_display_name(exe);
    let browser_suffixes = [
        " - Personal - Microsoft​ Edge",
        " - Personal - Microsoft Edge",
        " - Work - Microsoft​ Edge",
        " - Work - Microsoft Edge",
        " - Microsoft​ Edge",
        " - Microsoft Edge",
        " - Google Chrome",
        " — Mozilla Firefox",
        " - Mozilla Firefox",
        " - Brave",
        " - Opera",
        " - Vivaldi",
        " - Arc",
    ];
    let mut is_browser = false;
    for suf in browser_suffixes {
        if let Some(stripped) = t.strip_suffix(suf) {
            t = stripped.trim().to_string();
            is_browser = true;
            break;
        }
    }
    // Strip trailing Chromium tab counter like " and 5 more pages"
    if is_browser {
        if let Some(idx) = t.rfind(" and ") {
            if t[idx..].contains(" more page") {
                t.truncate(idx);
                t = t.trim().to_string();
            }
        }
    }

    let mut source = app.clone();
    if is_browser {
        let low = t.to_ascii_lowercase();
        if low.contains(" : r/") || low.ends_with(" - reddit") || low.contains("reddit") {
            if let Some(idx) = t.rfind(" : r/") {
                let sub = t[idx + 3..].trim().to_string();
                t.truncate(idx);
                t = t.trim().to_string();
                source = format!("Reddit • {}", sub);
            } else {
                t = t.trim_end_matches(" - Reddit").trim().to_string();
                source = "Reddit".to_string();
            }
        } else if let Some(s) = t.strip_suffix(" - YouTube") {
            t = s.trim().to_string();
            source = "YouTube".to_string();
        } else if let Some(s) = t.strip_suffix(" - Twitch") {
            t = s.trim().to_string();
            source = "Twitch".to_string();
        } else if let Some(s) = t.strip_suffix(" / X") {
            t = s.trim().to_string();
            source = "X".to_string();
        } else if low.contains("instagram") {
            t = t.trim_end_matches(" • Instagram").trim_end_matches(" - Instagram").trim().to_string();
            source = "Instagram".to_string();
        } else if low.contains("soundcloud") {
            t = t.trim_end_matches(" | Listen online for free on SoundCloud").trim().to_string();
            source = "SoundCloud".to_string();
        }
    }

    if t.is_empty() {
        (app, "Live Audio".to_string())
    } else {
        (t, source)
    }
}

unsafe fn poll_wasapi_render_sessions(
    cached_mgr: &mut Option<IAudioSessionManager2>,
    pid_exe_cache: &mut HashMap<u32, (String, String)>,
) -> (Vec<PerAppAudioSession>, Vec<(u32, f32)>, f32) {
    let acquire = || -> Option<IAudioSessionManager2> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
        let dev = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        dev.Activate(CLSCTX_INPROC_SERVER, None).ok()
    };
    if cached_mgr.is_none() {
        *cached_mgr = acquire();
    }
    let self_pid = GetCurrentProcessId();
    let collect = |mgr: &IAudioSessionManager2,
                   exe_cache: &mut HashMap<u32, (String, String)>|
     -> Option<(Vec<PerAppAudioSession>, Vec<(u32, f32)>, f32)> {
        let enumr = mgr.GetSessionEnumerator().ok()?;
        let count = enumr.GetCount().ok()?;
        let mut by_name: HashMap<String, PerAppAudioSession> = HashMap::new();
        let mut sound_pids: Vec<(u32, f32)> = Vec::new();
        let mut self_peak: f32 = 0.0;
        for i in 0..count {
            let Ok(ctrl) = enumr.GetSession(i) else { continue };
            let Ok(state) = ctrl.GetState() else { continue };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            let Ok(pid) = ctrl2.GetProcessId() else { continue };
            if pid == 0 {
                continue;
            }
            let peak = ctrl
                .cast::<IAudioMeterInformation>()
                .ok()
                .and_then(|m| m.GetPeakValue().ok())
                .unwrap_or(0.0);
            if pid == self_pid {
                if state == AudioSessionStateActive && peak > self_peak {
                    self_peak = peak;
                }
                continue;
            }
            let (vol_pct, muted) = ctrl
                .cast::<ISimpleAudioVolume>()
                .ok()
                .map(|sv| {
                    let v = (sv.GetMasterVolume().unwrap_or(1.0).clamp(0.0, 1.0) * 100.0).round() as u8;
                    let m = sv.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    (v, m)
                })
                .unwrap_or((100, false));
            let active_sound = state == AudioSessionStateActive && !muted && peak > 0.0004;
            if active_sound {
                sound_pids.push((pid, peak));
            }
            if state != AudioSessionStateActive && !active_sound && !muted && vol_pct == 100 {
                continue;
            }
            let Some((_, exe)) = query_pid_exe_path_and_name(pid, exe_cache) else { continue };
            let name = friendly_exe_display_name(&exe);
            let entry = by_name.entry(name.clone()).or_insert_with(|| PerAppAudioSession {
                pid,
                name,
                vol_pct,
                muted,
                active_sound,
            });
            if active_sound {
                entry.active_sound = true;
                entry.pid = pid;
                entry.vol_pct = vol_pct;
                entry.muted = muted;
            }
        }
        let mut list: Vec<PerAppAudioSession> = by_name.into_values().collect();
        list.sort_by(|a, b| b.active_sound.cmp(&a.active_sound).then_with(|| a.name.cmp(&b.name)));
        list.truncate(6);
        sound_pids.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        Some((list, sound_pids, self_peak))
    };

    if let Some(ref mgr) = cached_mgr {
        if let Some(res) = collect(mgr, pid_exe_cache) {
            return res;
        }
        *cached_mgr = acquire();
        if let Some(ref mgr2) = cached_mgr {
            if let Some(res) = collect(mgr2, pid_exe_cache) {
                return res;
            }
        }
    }
    (Vec::new(), Vec::new(), 0.0)
}

static AUTO_MUTE_IGNORE_APPS: std::sync::OnceLock<std::sync::RwLock<Vec<String>>> =
    std::sync::OnceLock::new();

pub fn parse_ignore_apps_list(raw: &str) -> Vec<String> {
    raw.split([',', ';', '\n'])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .map(|s| {
            if s.ends_with(".exe") {
                s
            } else {
                format!("{}.exe", s)
            }
        })
        .collect()
}

pub fn set_auto_mute_ignore_apps(raw: &str) {
    let parsed = parse_ignore_apps_list(raw);
    let lock = AUTO_MUTE_IGNORE_APPS.get_or_init(|| std::sync::RwLock::new(Vec::new()));
    if let Ok(mut g) = lock.write() {
        *g = parsed;
    }
}

fn snapshot_user_ignored_audio_apps() -> Vec<String> {
    AUTO_MUTE_IGNORE_APPS
        .get()
        .and_then(|l| l.read().ok().map(|g| g.clone()))
        .unwrap_or_default()
}

/// Processes that route, enhance, or loopback-capture desktop audio on Windows. Their WASAPI
/// sessions mirror AutumnDeck's own soundscape output and must never trigger Auto-Mute Music
/// or hijack the media widget (GitHub Issue #30: HasteClip, FxSound, OBS, VoiceMeeter, Sonar...).
pub(crate) fn is_ignored_universal_audio_exe(exe_lower: &str, user_ignored: &[String]) -> bool {
    if matches!(
        exe_lower,
        // Windows system / audio host
        "svchost.exe"
            | "audiodg.exe"
            | "explorer.exe"
            | "shellexperiencehost.exe"
            | "systemsettings.exe"
            | "runtimebroker.exe"
            // System-wide DSP, EQ, virtual audio mixers & routers
            | "fxsound.exe"
            | "voicemeeter.exe"
            | "voicemeeterpro.exe"
            | "voicemeeter8.exe"
            | "voicemeeter8x64.exe"
            | "equalizerapo.exe"
            | "peace.exe"
            | "steelseriessonar.exe"
            | "steelseriesgg.exe"
            | "steelseriesggclient.exe"
            | "sonar.exe"
            | "nahimic3.exe"
            | "nahimicservice.exe"
            | "nahimicsvc32.exe"
            | "nahimicsvc64.exe"
            | "dolbyaccess.exe"
            | "boom3d.exe"
            | "wavelink.exe"
            | "wavelinkse.exe"
            | "nvidiabroadcast.exe"
            | "nvidia broadcast.exe"
            | "krisp.exe"
            | "soundlock.exe"
            | "eartrumpet.exe"
            | "realtekaudioconsole.exe"
            | "ravcpl64.exe"
            | "wavesmaxxaudio.exe"
            // Loopback replay buffers, clippers & capture tools
            | "hasteclip.exe"
            | "obs64.exe"
            | "obs32.exe"
            | "streamlabs obs.exe"
            | "medal.exe"
            | "medalencoder.exe"
            | "outplayed.exe"
            | "overwolf.exe"
            | "overwolfbrowser.exe"
            | "insights.exe"
            | "shadowplay.exe"
            | "nvcontainer.exe"
            | "nvidia share.exe"
            | "nvidia overlay.exe"
            | "gamebar.exe"
            | "xboxgamebar.exe"
            | "action.exe"
            | "bandicam.exe"
            | "fraps.exe"
            | "parsec.exe"
            | "parsecd.exe"
            | "sunshine.exe"
            | "moonlight.exe"
            | "sharex.exe"
            | "loom.exe"
            | "audacity.exe"
            | "reaper.exe"
    ) {
        return true;
    }
    user_ignored.iter().any(|u| u == exe_lower)
}

#[derive(Default)]
struct EchoTrackEntry {
    mirror_ticks: u8,
    oscillation_strikes: u8,
    last_strike_at: Option<Instant>,
    seen_independent: bool,
    auto_ignored: bool,
}

/// Automatic zero-config self-echo detector for unknown loopback-capture / EQ / virtual-audio apps.
/// 1. Peak-mirroring check: if an unknown session's WASAPI peak tracks AutumnDeck's own soundscape
///    peak while never producing sound independently, suppress it cleanly.
/// 2. Pause-silence oscillation check: if muting Soundscape because of an unknown app causes that
///    app's audio to vanish immediately (< 1.5s) twice within 20s, auto-ignore it for the session
///    so Auto-Mute Music never enters an infinite pause/resume loop.
#[derive(Default)]
pub(crate) struct SelfEchoGuard {
    by_exe: HashMap<String, EchoTrackEntry>,
    self_stopped_at: Option<Instant>,
    prev_self_audible: bool,
    pending_probe: Option<(String, Instant)>,
    last_invalidated_at: Option<Instant>,
}

impl SelfEchoGuard {
    pub(crate) fn filter_candidates(
        &mut self,
        candidates: &[(u32, String, String, f32)],
        self_audible: bool,
        self_peak: f32,
        now: Instant,
    ) -> Vec<(u32, f32)> {
        if self.prev_self_audible && !self_audible {
            self.self_stopped_at = Some(now);
        } else if self_audible {
            self.self_stopped_at = None;
        }
        self.prev_self_audible = self_audible;

        let active_exes: HashSet<&str> = candidates.iter().map(|(_, _, e, _)| e.as_str()).collect();

        // Check if an unknown app that triggered Auto-Mute went completely silent right after
        // Soundscape paused — strong proof it was echoing AutumnDeck's own audio!
        if let Some((probe_exe, probe_at)) = self.pending_probe.clone() {
            if !self_audible && !active_exes.contains(probe_exe.as_str()) {
                let elapsed = now.saturating_duration_since(probe_at);
                if elapsed <= Duration::from_millis(2200) {
                    let ent = self.by_exe.entry(probe_exe.clone()).or_default();
                    let recent = ent
                        .last_strike_at
                        .map(|t| now.saturating_duration_since(t) <= Duration::from_secs(20))
                        .unwrap_or(false);
                    ent.oscillation_strikes = if recent {
                        ent.oscillation_strikes.saturating_add(1)
                    } else {
                        1
                    };
                    ent.last_strike_at = Some(now);
                    if ent.oscillation_strikes >= 2 {
                        ent.auto_ignored = true;
                        self.last_invalidated_at = Some(now);
                        crate::diagnostics::record_event(
                            "AUTO_MUTE_ECHO_IGNORED",
                            &format!("exe={} reason=pause_silence_loop", probe_exe),
                        );
                    }
                }
                self.pending_probe = None;
            } else if !self_audible
                && active_exes.contains(probe_exe.as_str())
                && self
                    .self_stopped_at
                    .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(650))
                    .unwrap_or(false)
            {
                // Real media! It kept playing cleanly even after Soundscape paused.
                let ent = self.by_exe.entry(probe_exe).or_default();
                ent.seen_independent = true;
                ent.oscillation_strikes = 0;
                ent.mirror_ticks = 0;
                ent.auto_ignored = false;
                self.pending_probe = None;
            } else if now.saturating_duration_since(probe_at) > Duration::from_secs(4) {
                self.pending_probe = None;
            }
        }

        // Any session producing audio well after Soundscape stopped (> 650ms) is genuinely independent.
        let clearly_silent_self = !self_audible
            && self
                .self_stopped_at
                .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(650))
                .unwrap_or(true);

        let mut allowed: Vec<(u32, f32)> = Vec::new();
        for (pid, _, exe_low, peak) in candidates {
            let ent = self.by_exe.entry(exe_low.clone()).or_default();
            if clearly_silent_self {
                ent.seen_independent = true;
                ent.mirror_ticks = 0;
                ent.oscillation_strikes = 0;
                ent.auto_ignored = false;
            }
            if ent.auto_ignored {
                continue;
            }
            // Instant peak-mirror check while AutumnDeck soundscape is playing:
            // Loopback sessions (e.g., HasteClip / FxSound / custom recorder) mirror `self_peak`.
            if self_audible && self_peak > 0.001 && !ent.seen_independent {
                let tol = self_peak.max(*peak) * 0.16 + 0.003;
                if (*peak - self_peak).abs() <= tol {
                    ent.mirror_ticks = ent.mirror_ticks.saturating_add(1);
                    if ent.mirror_ticks >= 2 {
                        ent.auto_ignored = true;
                        crate::diagnostics::record_event(
                            "AUTO_MUTE_ECHO_IGNORED",
                            &format!("exe={} reason=peak_mirror", exe_low),
                        );
                    }
                    // Suppress suspected mirrored echo immediately instead of triggering a stutter!
                    continue;
                } else {
                    ent.mirror_ticks = 0;
                }
            }
            allowed.push((*pid, *peak));
        }
        allowed
    }

    pub(crate) fn note_triggered_mute(&mut self, exe_lower: &str, self_audible: bool, now: Instant) {
        if self_audible && self.pending_probe.is_none() {
            let ent = self.by_exe.entry(exe_lower.to_string()).or_default();
            if !ent.seen_independent {
                self.pending_probe = Some((exe_lower.to_string(), now));
            }
        }
    }

    pub(crate) fn was_trigger_invalidated(&self, now: Instant) -> bool {
        self.last_invalidated_at
            .map(|t| now.saturating_duration_since(t) <= Duration::from_millis(1200))
            .unwrap_or(false)
    }
}

unsafe fn set_app_session_volume(
    cached_mgr: &mut Option<IAudioSessionManager2>,
    target_pid: u32,
    pct: u8,
) -> bool {
    let Some(ref mgr) = cached_mgr else { return false };
    let Ok(enumr) = mgr.GetSessionEnumerator() else { return false };
    let Ok(count) = enumr.GetCount() else { return false };
    let mut target_exe: Option<String> = None;
    let mut cache = HashMap::new();
    if let Some((_, exe)) = query_pid_exe_path_and_name(target_pid, &mut cache) {
        target_exe = Some(exe.to_ascii_lowercase());
    }
    let level = (pct.min(100) as f32) / 100.0;
    let mut changed = false;
    for i in 0..count {
        let Ok(ctrl) = enumr.GetSession(i) else { continue };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
        let Ok(pid) = ctrl2.GetProcessId() else { continue };
        let matches = pid == target_pid
            || target_exe.as_ref().is_some_and(|te| {
                query_pid_exe_path_and_name(pid, &mut cache)
                    .map(|(_, e)| e.eq_ignore_ascii_case(te))
                    .unwrap_or(false)
            });
        if matches {
            if let Ok(sv) = ctrl.cast::<ISimpleAudioVolume>() {
                if sv.SetMasterVolume(level, std::ptr::null()).is_ok() {
                    if pct > 0 {
                        let _ = sv.SetMute(false, std::ptr::null());
                    }
                    changed = true;
                }
            }
        }
    }
    changed
}

unsafe fn toggle_app_session_mute(
    cached_mgr: &mut Option<IAudioSessionManager2>,
    target_pid: u32,
) -> bool {
    let Some(ref mgr) = cached_mgr else { return false };
    let Ok(enumr) = mgr.GetSessionEnumerator() else { return false };
    let Ok(count) = enumr.GetCount() else { return false };
    let mut cache = HashMap::new();
    let target_exe = query_pid_exe_path_and_name(target_pid, &mut cache).map(|(_, e)| e);
    let mut desired_mute: Option<bool> = None;
    for i in 0..count {
        let Ok(ctrl) = enumr.GetSession(i) else { continue };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
        let Ok(pid) = ctrl2.GetProcessId() else { continue };
        let matches = pid == target_pid
            || target_exe.as_ref().is_some_and(|te| {
                query_pid_exe_path_and_name(pid, &mut cache)
                    .map(|(_, e)| e.eq_ignore_ascii_case(te))
                    .unwrap_or(false)
            });
        if matches {
            if let Ok(sv) = ctrl.cast::<ISimpleAudioVolume>() {
                let next = *desired_mute
                    .get_or_insert_with(|| !sv.GetMute().map(|b| b.as_bool()).unwrap_or(false));
                let _ = sv.SetMute(next, std::ptr::null());
            }
        }
    }
    desired_mute.is_some()
}

unsafe fn detect_any_active_audio_app(
    sound_pids: &[(u32, f32)],
    pid_exe_cache: &mut HashMap<u32, (String, String)>,
) -> Option<UniversalAudioMatch> {
    if sound_pids.is_empty() {
        return None;
    }
    // Map loudest sound-producing PIDs (plus browser family matching since Chromium audio runs in
    // a utility sub-process whose exe matches the browser UI window's exe!).
    let mut target_exes: Vec<(String, String, f32)> = Vec::new();
    for &(pid, peak) in sound_pids.iter().take(4) {
        if let Some((full_path, exe)) = query_pid_exe_path_and_name(pid, pid_exe_cache) {
            let low = exe.to_ascii_lowercase();
            let user_ignored = snapshot_user_ignored_audio_apps();
            if is_ignored_universal_audio_exe(&low, &user_ignored) {
                continue;
            }
            if !target_exes.iter().any(|(_, e, _)| e.eq_ignore_ascii_case(&low)) {
                target_exes.push((full_path, low, peak));
            }
        }
    }
    if target_exes.is_empty() {
        return None;
    }

    struct UnivEnumCtx<'a> {
        target_exes: &'a [(String, String, f32)],
        exe_cache: &'a mut HashMap<u32, (String, String)>,
        best: Option<(f32, HWND, String, String, String)>,
    }
    unsafe extern "system" fn univ_cb(hw: HWND, lparam: LPARAM) -> BOOL {
        crate::diagnostics::guard_ffi(
            "system_media::univ_cb",
            || BOOL(1),
            || {
                let ctx = &mut *(lparam.0 as *mut UnivEnumCtx<'_>);
                if !IsWindowVisible(hw).as_bool() {
                    return BOOL(1);
                }
                let mut tbuf = [0u16; 320];
                let tlen = GetWindowTextW(hw, &mut tbuf);
                if tlen <= 0 {
                    return BOOL(1);
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hw, Some(&mut pid));
                let Some((full_path, exe)) = query_pid_exe_path_and_name(pid, ctx.exe_cache) else {
                    return BOOL(1);
                };
                let Some((_, _, peak)) = ctx.target_exes.iter().find(|(_, te, _)| exe.eq_ignore_ascii_case(te)) else {
                    return BOOL(1);
                };
                let safe_len = (tlen as usize).min(tbuf.len());
                let raw_title = String::from_utf16_lossy(&tbuf[..safe_len]);
                if raw_title.trim().is_empty() {
                    return BOOL(1);
                }
                if ctx.best.as_ref().is_none_or(|(bp, _, _, _, _)| *peak > *bp) {
                    ctx.best = Some((*peak, hw, full_path, exe, raw_title));
                }
                BOOL(1)
            },
        )
    }

    let mut ctx = UnivEnumCtx {
        target_exes: &target_exes,
        exe_cache: pid_exe_cache,
        best: None,
    };
    let _ = EnumWindows(Some(univ_cb), LPARAM(&mut ctx as *mut _ as isize));

    if let Some((_, hw, full_path, exe, raw_title)) = ctx.best {
        let (title, artist) = parse_universal_audio_title(&exe, &raw_title);
        return Some(UniversalAudioMatch {
            hwnd: hw.0 as isize,
            exe_path: full_path,
            title,
            artist,
        });
    }
    // Even if window is minimized/hidden to tray, still show the sound-producing app!
    let (full_path, exe, _) = &target_exes[0];
    let name = friendly_exe_display_name(exe);
    Some(UniversalAudioMatch {
        hwnd: 0,
        exe_path: full_path.clone(),
        title: name,
        artist: "Playing Audio".to_string(),
    })
}

fn read_smtc_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    let sz = size.min(4 * 1024 * 1024) as u32;
    if sz == 0 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(sz).ok()?.join().ok()?;
    if loaded == 0 {
        return None;
    }
    let mut buf = vec![0u8; loaded as usize];
    if reader.ReadBytes(&mut buf).is_ok() {
        Some(buf)
    } else {
        None
    }
}

fn send_desktop_app_command(hwnd_raw: isize, app_cmd: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    const WM_APPCOMMAND_MSG: u32 = 0x0319;
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut res = 0usize;
        let ok = SendMessageTimeoutW(
            hwnd,
            WM_APPCOMMAND_MSG,
            WPARAM(hwnd_raw as usize),
            LPARAM(app_cmd << 16),
            SMTO_ABORTIFHUNG,
            120,
            Some(&mut res),
        );
        ok.0 != 0
    }
}

fn find_window_for_aumid(aumid: &str) -> Option<HWND> {
    let low = aumid.to_ascii_lowercase();
    let target_exe = if low.contains("msedge") {
        "msedge.exe"
    } else if low.contains("chrome") {
        "chrome.exe"
    } else if low.contains("brave") {
        "brave.exe"
    } else if low.contains("firefox") {
        "firefox.exe"
    } else if low.contains("opera") {
        "opera.exe"
    } else if low.contains("vivaldi") {
        "vivaldi.exe"
    } else if low.contains("spotify") {
        "spotify.exe"
    } else if low.contains("applemusic") {
        "applemusic.exe"
    } else if low.contains("vlc") {
        "vlc.exe"
    } else if low.contains("foobar") {
        "foobar2000.exe"
    } else if low.ends_with(".exe") {
        aumid.rsplit(['\\', '/']).next().unwrap_or(aumid)
    } else {
        return None;
    };

    struct AumidFindCtx {
        target_exe: String,
        cache: HashMap<u32, (String, String)>,
        found: Option<HWND>,
    }
    unsafe extern "system" fn cb(hw: HWND, lparam: LPARAM) -> BOOL {
        crate::diagnostics::guard_ffi(
            "system_media::find_window_for_aumid_cb",
            || BOOL(1),
            || {
                let ctx = &mut *(lparam.0 as *mut AumidFindCtx);
                if !IsWindowVisible(hw).as_bool() {
                    return BOOL(1);
                }
                let mut tbuf = [0u16; 64];
                if GetWindowTextW(hw, &mut tbuf) <= 0 {
                    return BOOL(1);
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hw, Some(&mut pid));
                if let Some((_, exe)) = query_pid_exe_path_and_name(pid, &mut ctx.cache) {
                    if exe.eq_ignore_ascii_case(&ctx.target_exe) {
                        ctx.found = Some(hw);
                        return BOOL(0);
                    }
                }
                BOOL(1)
            },
        )
    }
    let mut ctx = AumidFindCtx {
        target_exe: target_exe.to_string(),
        cache: HashMap::new(),
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.found
}

fn execute_single_action(
    act: CcAction,
    manager: Option<&GlobalSystemMediaTransportControlsSessionManager>,
    desktop_hwnd: isize,
    heavy: &mut CcHeavyCache,
) {
    const APPCOMMAND_MEDIA_NEXTTRACK: isize = 11;
    const APPCOMMAND_MEDIA_PREVIOUSTRACK: isize = 12;
    const APPCOMMAND_MEDIA_PLAY_PAUSE: isize = 14;

    match act {
        CcAction::MediaPrev => {
            if desktop_hwnd != 0 && send_desktop_app_command(desktop_hwnd, APPCOMMAND_MEDIA_PREVIOUSTRACK) {
                return;
            }
            let mut ok = false;
            if let Some(m) = manager {
                if let Some((s, _, _)) = select_best_smtc_session(m) {
                    if let Ok(op) = s.TrySkipPreviousAsync() {
                        ok = op.join().unwrap_or(false);
                    }
                }
            }
            if !ok {
                send_vk(VK_MEDIA_PREV_TRACK.0 as u8);
            }
        }
        CcAction::MediaPlayPause => {
            if desktop_hwnd != 0 && send_desktop_app_command(desktop_hwnd, APPCOMMAND_MEDIA_PLAY_PAUSE) {
                return;
            }
            let mut ok = false;
            if let Some(m) = manager {
                if let Some((s, _, _)) = select_best_smtc_session(m) {
                    if let Ok(op) = s.TryTogglePlayPauseAsync() {
                        ok = op.join().unwrap_or(false);
                    }
                }
            }
            if !ok {
                send_vk(VK_MEDIA_PLAY_PAUSE.0 as u8);
            }
        }
        CcAction::MediaNext => {
            if desktop_hwnd != 0 && send_desktop_app_command(desktop_hwnd, APPCOMMAND_MEDIA_NEXTTRACK) {
                return;
            }
            let mut ok = false;
            if let Some(m) = manager {
                if let Some((s, _, _)) = select_best_smtc_session(m) {
                    if let Ok(op) = s.TrySkipNextAsync() {
                        ok = op.join().unwrap_or(false);
                    }
                }
            }
            if !ok {
                send_vk(VK_MEDIA_NEXT_TRACK.0 as u8);
            }
        }
        CcAction::MediaSeek(target_secs) => {
            if let Some(m) = manager {
                if let Some((s, _, _)) = select_best_smtc_session(m) {
                    let start_t = s
                        .GetTimelineProperties()
                        .ok()
                        .and_then(|tl| tl.StartTime().ok())
                        .map(|t| t.Duration)
                        .unwrap_or(0);
                    let target_ticks = start_t.saturating_add((target_secs as i64).saturating_mul(10_000_000));
                    if let Ok(op) = s.TryChangePlaybackPositionAsync(target_ticks) {
                        let _ = op.join();
                    }
                }
            }
        }
        CcAction::FocusMediaWindow => {
            let mut target_hw = if desktop_hwnd != 0 {
                Some(HWND(desktop_hwnd as *mut c_void))
            } else {
                None
            };
            if target_hw.is_none() {
                if let Some(m) = manager {
                    if let Some((sess, _, _)) = select_best_smtc_session(m) {
                        if let Ok(aumid) = sess.SourceAppUserModelId() {
                            target_hw = find_window_for_aumid(&aumid.to_string_lossy());
                        }
                    }
                }
            }
            if let Some(hw) = target_hw {
                unsafe {
                    if IsWindow(Some(hw)).as_bool() {
                        if IsIconic(hw).as_bool() {
                            let _ = ShowWindow(hw, SW_RESTORE);
                        }
                        let _ = SetForegroundWindow(hw);
                    }
                }
            }
        }
        CcAction::SetAppVolume { .. } | CcAction::ToggleAppMute(_) => {}
        CcAction::ToggleWifi => {
            if !toggle_radio(RadioKind::WiFi) {
                let cur = read_wifi_state().0;
                let _ = set_wifi_radio_wlan(!cur);
            }
        }
        CcAction::OpenWifiList => {
            heavy.wifi_status_msg.clear();
            heavy.wifi_networks = scan_and_list_wifi_networks(true);
        }
        CcAction::RefreshWifiList => {
            heavy.wifi_status_msg.clear();
            heavy.wifi_networks = scan_and_list_wifi_networks(true);
        }
        CcAction::ConnectWifi {
            ssid,
            profile_name,
            password,
            auth_kind,
        } => {
            match connect_wifi_network(&ssid, &profile_name, password.as_deref(), auth_kind) {
                Ok(()) => {
                    heavy.wifi_status_msg.clear();
                    thread::sleep(Duration::from_millis(260));
                }
                Err(msg) => {
                    heavy.wifi_status_msg = msg;
                }
            }
            heavy.wifi_networks = scan_and_list_wifi_networks(false);
        }
        CcAction::DisconnectWifi => {
            disconnect_wifi_network();
            heavy.wifi_status_msg.clear();
            thread::sleep(Duration::from_millis(200));
            heavy.wifi_networks = scan_and_list_wifi_networks(false);
        }
        CcAction::ToggleBt => {
            if !toggle_radio(RadioKind::Bluetooth) {
                open_uri("ms-settings:bluetooth");
            }
            heavy.bt_status_msg.clear();
        }
        CcAction::OpenBtList | CcAction::RefreshBtList => {
            heavy.bt_status_msg.clear();
            heavy.bt_devices = enumerate_bluetooth_devices();
        }
        CcAction::ToggleBtDevice {
            name,
            address,
            connect,
        } => {
            let ok = toggle_bt_device_native(&name, address, connect);
            if ok {
                // Bluetooth A2DP/HFP link setup typically settles over 400–1500ms; poll briefly so
                // the popover flips cleanly to Connected/Paired without snapping back prematurely.
                let poll_start = Instant::now();
                let mut devs = Vec::new();
                while poll_start.elapsed() < Duration::from_millis(1650) {
                    thread::sleep(Duration::from_millis(220));
                    devs = enumerate_bluetooth_devices();
                    let target_ready = devs.iter().any(|d| {
                        ((address != 0 && d.address == address)
                            || d.name.eq_ignore_ascii_case(&name))
                            && d.connected == connect
                    });
                    if target_ready {
                        break;
                    }
                }
                heavy.bt_devices = devs;
                let conn_names: Vec<&str> = heavy
                    .bt_devices
                    .iter()
                    .filter(|d| d.connected)
                    .map(|d| d.name.as_str())
                    .collect();
                heavy.bt_sub = if conn_names.len() == 1 {
                    conn_names[0].to_string()
                } else if conn_names.len() > 1 {
                    format!("Connected ({})", conn_names.len())
                } else {
                    "On".to_string()
                };
                let settled = heavy.bt_devices.iter().any(|d| {
                    ((address != 0 && d.address == address) || d.name.eq_ignore_ascii_case(&name))
                        && d.connected == connect
                });
                heavy.bt_status_msg = if settled || !connect {
                    String::new()
                } else {
                    format!("Connecting {}...", name)
                };
            } else {
                heavy.bt_status_msg = if connect {
                    format!("Wake {} nearby and retry", name)
                } else {
                    format!("Could not disconnect {}", name)
                };
                thread::sleep(Duration::from_millis(240));
                heavy.bt_devices = enumerate_bluetooth_devices();
            }
        }
        CcAction::ToggleAirplane => {
            if !try_toggle_system_setting_bool(
                "NetworkMobileSettings.dll",
                "SystemSettings_Radio_IsAirplaneModeEnabled_SettingsApp",
                25,
                70,
            ) {
                open_uri("ms-settings:network-airplanemode");
            }
        }
        CcAction::OpenAccessibility => {
            heavy.acc_state = read_accessibility_state();
        }
        CcAction::ToggleAccessibilityItem(idx) => {
            toggle_accessibility_item(idx);
            heavy.acc_state = read_accessibility_state();
            heavy.cap_on = heavy.acc_state.live_captions;
        }
        CcAction::ToggleEnergySaver => {
            if !try_toggle_system_setting_bool(
                "SettingsHandlers_OneCore_BatterySaver.dll",
                "SystemSettings_BatterySaver_LandingPage_OverrideControl",
                20,
                55,
            ) {
                open_uri("ms-settings:batterysaver");
            }
        }
        CcAction::ToggleCaptions => toggle_live_captions(),
        CcAction::ToggleNightLight => {
            // Instant <2ms direct CloudStore Registry flip FIRST (avoids 370ms COM DLL stall!)
            let before = read_night_light();
            toggle_night_light();
            if read_night_light() == before {
                let _ = try_toggle_system_setting_bool(
                    "SettingsHandlers_Display.dll",
                    "SystemSettings_Display_BlueLight_ManualToggleQuickAction",
                    30,
                    75,
                );
            }
        }
        CcAction::ToggleHotspot => {
            if let Some(new_state) = toggle_hotspot_native() {
                heavy.hot_com = new_state;
            } else if try_toggle_system_setting_bool(
                "NetworkMobileSettings.dll",
                "SystemSettings_Connections_InternetSharingEnabled",
                40,
                160,
            ) {
                let wait_start = Instant::now();
                while wait_start.elapsed() < Duration::from_millis(800) {
                    if let Some(st) = read_hotspot_state_opt() {
                        heavy.hot_com = st;
                        break;
                    }
                    thread::sleep(Duration::from_millis(80));
                }
            } else {
                open_uri("ms-settings:network-mobilehotspot");
            }
        }
        CcAction::ToggleNearby => {
            // Instant <1ms direct CDP Registry toggle FIRST!
            toggle_nearby_sharing();
            let _ = try_toggle_system_setting_bool(
                "SettingsHandlers_SharedExperiences_Rome.dll",
                "SystemSettings_SharedExperiences_NearShareQuickAction",
                20,
                55,
            );
        }
        CcAction::ToggleDnd => {
            let _ = toggle_dnd_state();
        }
        CcAction::ToggleMicMute => {
            let _ = toggle_mic_mute();
        }
        CcAction::RefreshVpnList => {
            heavy.vpn_profiles = enumerate_vpn_profiles();
        }
        CcAction::ToggleVpn { name, connect } => {
            let _ = toggle_vpn_connection(&name, connect);
            heavy.vpn_profiles = enumerate_vpn_profiles();
        }
        CcAction::OpenCast => {
            if !open_uri_ok("ms-settings-connectabledevices:devicediscovery") {
                send_win_chord_ext(VK_K.0);
            }
        }
        CcAction::OpenProject => {
            heavy.project_topology = read_project_topology();
        }
        CcAction::SetProjectTopology(topo) => {
            let _ = set_project_topology(topo);
            thread::sleep(Duration::from_millis(180));
            heavy.project_topology = read_project_topology();
        }
        CcAction::ToggleMute => {
            let (cur, muted) = get_master_volume();
            set_master_volume(cur, Some(!muted));
        }
        CcAction::OpenTileSettings(idx) => {
            let uri = match idx {
                0 => "ms-settings:network-wifi",
                1 => "ms-settings:bluetooth",
                2 => "ms-settings:network-airplanemode",
                3 => "ms-settings:easeofaccess",
                4 => "ms-settings:batterysaver",
                5 => "ms-settings:easeofaccess-closedcaptioning",
                6 => "ms-settings:nightlight",
                7 => "ms-settings:network-mobilehotspot",
                8 => "ms-settings:crossdevice",
                _ => "ms-settings:display",
            };
            open_uri(uri);
        }
        _ => {}
    }
}

fn send_vk(vk: u8) {
    unsafe {
        keybd_event(vk, 0, Default::default(), 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
    }
}

fn send_win_chord_ext(vk: u16) {
    let mk = |key: u16, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let seq = [
        mk(VK_LWIN.0, KEYEVENTF_EXTENDEDKEY),
        mk(vk, KEYBD_EVENT_FLAGS(0)),
        mk(vk, KEYEVENTF_KEYUP),
        mk(VK_LWIN.0, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
    ];
    unsafe {
        let sent = SendInput(&seq, size_of::<INPUT>() as i32);
        if sent == 0 {
            keybd_event(VK_LWIN.0 as u8, 0, Default::default(), 0);
            keybd_event(vk as u8, 0, Default::default(), 0);
            keybd_event(vk as u8, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

fn open_uri_ok(uri: &str) -> bool {
    let w = to_wide(uri);
    unsafe {
        let res = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        res.0 as isize > 32
    }
}

fn open_uri(uri: &str) {
    let _ = open_uri_ok(uri);
}

fn toggle_radio(kind: RadioKind) -> bool {
    let Ok(op_acc) = Radio::RequestAccessAsync() else {
        return false;
    };
    let _ = op_acc.join();
    let Ok(op_rad) = Radio::GetRadiosAsync() else {
        return false;
    };
    let Ok(radios) = op_rad.join() else {
        return false;
    };
    for r in radios {
        if r.Kind().ok() == Some(kind) {
            let cur = r.State().ok() == Some(RadioState::On);
            let next = if cur { RadioState::Off } else { RadioState::On };
            if let Ok(op) = r.SetStateAsync(next) {
                return op.join().ok() == Some(RadioAccessStatus::Allowed);
            }
        }
    }
    false
}

fn set_wifi_radio_wlan(enable: bool) -> bool {
    unsafe {
        let mut neg = 0u32;
        let mut client = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg, &mut client) != 0 {
            return false;
        }
        let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
        let mut changed = false;
        if WlanEnumInterfaces(client, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
            let cnt = (*list_ptr).dwNumberOfItems as usize;
            let base = (*list_ptr).InterfaceInfo.as_ptr();
            for i in 0..cnt {
                let info = &*base.add(i);
                let state = WLAN_PHY_RADIO_STATE {
                    dwPhyIndex: 0,
                    dot11SoftwareRadioState: if enable { dot11_radio_state_on } else { dot11_radio_state_off },
                    dot11HardwareRadioState: dot11_radio_state_on,
                };
                if WlanSetInterface(
                    client,
                    &info.InterfaceGuid,
                    windows::Win32::NetworkManagement::WiFi::wlan_intf_opcode_radio_state,
                    size_of::<WLAN_PHY_RADIO_STATE>() as u32,
                    &state as *const _ as *const c_void,
                    None,
                ) == 0
                {
                    changed = true;
                }
            }
            WlanFreeMemory(list_ptr as *mut c_void);
        }
        let _ = WlanCloseHandle(client, None);
        changed
    }
}

fn read_radios_flags() -> (bool, bool) {
    let mut wifi_on = false;
    let mut bt_on = false;
    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(list) = op.join() {
            for r in list {
                match r.Kind().ok() {
                    Some(RadioKind::WiFi) => wifi_on = r.State().ok() == Some(RadioState::On),
                    Some(RadioKind::Bluetooth) => bt_on = r.State().ok() == Some(RadioState::On),
                    _ => {}
                }
            }
        }
    }
    (wifi_on, bt_on)
}

fn read_wifi_state() -> (bool, String) {
    let (mut radio_on, _) = read_radios_flags();
    let (connected, wlan_label, _) = read_wifi_wlan_fast();
    if connected {
        radio_on = true;
    }
    let label = if !radio_on {
        "Off".to_string()
    } else if connected {
        wlan_label
    } else {
        "Disconnected".to_string()
    };
    (radio_on, label)
}

fn read_bt_connected_sub() -> String {
    let key_conn = DEVPROPKEY {
        fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
        pid: 15,
    };
    let key_name = DEVPROPKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };

    let mut names = Vec::new();
    let mut seen = HashSet::new();
    unsafe {
        for enum_str in [w!("BTHENUM"), w!("BTHLE")] {
            let Ok(hdev) = SetupDiGetClassDevsW(None, enum_str, None, DIGCF_ALLCLASSES | DIGCF_PRESENT) else {
                continue;
            };
            let mut did = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            let mut idx = 0u32;
            let mut id_buf = [0u16; 260];
            let mut flag_buf = [0u8; 4];
            let mut name_buf = [0u8; 256];
            while SetupDiEnumDeviceInfo(hdev, idx, &mut did).is_ok() {
                idx += 1;
                if SetupDiGetDeviceInstanceIdW(hdev, &did, Some(&mut id_buf), None).is_ok() {
                    let end = id_buf.iter().position(|&c| c == 0).unwrap_or(id_buf.len());
                    let iid = String::from_utf16_lossy(&id_buf[..end]).to_ascii_uppercase();
                    if !iid.starts_with("BTHENUM\\DEV_") && !iid.starts_with("BTHLE\\DEV_") {
                        continue;
                    }
                    let mut ptype = DEVPROPTYPE(0);
                    let mut req = 0u32;
                    flag_buf[0] = 0;
                    if SetupDiGetDevicePropertyW(
                        hdev,
                        &did,
                        &key_conn,
                        &mut ptype,
                        Some(&mut flag_buf[..1]),
                        Some(&mut req),
                        0,
                    )
                    .is_ok()
                        && flag_buf[0] != 0
                    {
                        let mut dev_name = "Connected".to_string();
                        if SetupDiGetDevicePropertyW(
                            hdev,
                            &did,
                            &key_name,
                            &mut ptype,
                            Some(&mut name_buf),
                            Some(&mut req),
                            0,
                        )
                        .is_ok()
                            && req >= 2
                        {
                            let u16_len = (req as usize / 2).min(name_buf.len() / 2);
                            let slice = std::slice::from_raw_parts(name_buf.as_ptr() as *const u16, u16_len);
                            let raw_n = String::from_utf16_lossy(slice).trim_end_matches('\0').trim().to_string();
                            if !raw_n.is_empty() {
                                dev_name = raw_n;
                            }
                        }
                        if seen.insert(dev_name.to_ascii_lowercase()) {
                            names.push(dev_name);
                        }
                    }
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(hdev);
        }
    }
    if names.len() == 1 {
        names[0].clone()
    } else if names.len() > 1 {
        format!("Connected ({})", names.len())
    } else {
        "Not connected".to_string()
    }
}

fn read_reg_dword(root: HKEY, subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(root, subkey, None, KEY_READ, &mut hk).is_err() {
            return None;
        }
        let mut val = 0u32;
        let mut sz = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(hk, name, None, None, Some(&mut val as *mut u32 as *mut u8), Some(&mut sz)).is_ok();
        let _ = RegCloseKey(hk);
        if ok { Some(val) } else { None }
    }
}

fn scan_process_flags() -> (bool, bool) {
    let mut captions = false;
    let mut acc = false;
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                    let exe = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                    if exe == "livecaptions.exe" {
                        captions = true;
                    } else if matches!(exe.as_str(), "narrator.exe" | "magnify.exe" | "osk.exe" | "voiceaccess.exe") {
                        acc = true;
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    (captions, acc)
}

const NIGHT_LIGHT_KEY: PCWSTR = w!(
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"
);

fn read_night_light() -> bool {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, NIGHT_LIGHT_KEY, None, KEY_READ, &mut hk).is_err() {
            return false;
        }
        let mut buf = vec![0u8; 128];
        let mut sz = buf.len() as u32;
        let ok = RegQueryValueExW(hk, w!("Data"), None, None, Some(buf.as_mut_ptr()), Some(&mut sz)).is_ok();
        let _ = RegCloseKey(hk);
        ok && sz > 18 && buf[18] == 0x15
    }
}

fn toggle_night_light() {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, NIGHT_LIGHT_KEY, None, KEY_READ | KEY_WRITE, &mut hk).is_err() {
            open_uri("ms-settings:nightlight");
            return;
        }
        let mut sz = 0u32;
        if RegQueryValueExW(hk, w!("Data"), None, None, None, Some(&mut sz)).is_err() || sz < 25 {
            let _ = RegCloseKey(hk);
            open_uri("ms-settings:nightlight");
            return;
        }
        let mut data = vec![0u8; sz as usize];
        if RegQueryValueExW(hk, w!("Data"), None, None, Some(data.as_mut_ptr()), Some(&mut sz)).is_err() {
            let _ = RegCloseKey(hk);
            return;
        }
        let is_on = data.get(18).copied() == Some(0x15);
        let mut next = Vec::with_capacity(data.len() + 4);
        if is_on {
            for (i, &b) in data.iter().enumerate() {
                if i == 18 {
                    next.push(0x13);
                } else if i == 23 || i == 24 {
                    continue;
                } else {
                    next.push(b);
                }
            }
        } else {
            for (i, &b) in data.iter().enumerate() {
                if i == 18 {
                    next.push(0x15);
                } else if i == 23 {
                    next.push(0x10);
                    next.push(0x00);
                    next.push(b);
                } else {
                    next.push(b);
                }
            }
        }
        for idx in 10..15.min(next.len()) {
            if next[idx] != 0xff {
                next[idx] = next[idx].wrapping_add(1);
                break;
            }
        }
        let _ = RegSetValueExW(hk, w!("Data"), None, REG_BINARY, Some(&next));
        let _ = RegCloseKey(hk);
    }
}

fn toggle_nearby_sharing() {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\CDP"),
            None,
            KEY_READ | KEY_WRITE,
            &mut hk,
        )
        .is_ok()
        {
            let cur = read_reg_dword(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\CDP"),
                w!("NearShareChannelUserAuthzPolicy"),
            )
            .unwrap_or(0);
            let next: u32 = if cur > 0 { 0 } else { 2 };
            let bytes = next.to_le_bytes();
            let _ = RegSetValueExW(hk, w!("NearShareChannelUserAuthzPolicy"), None, REG_DWORD, Some(&bytes));
            let _ = RegSetValueExW(hk, w!("CdpSessionUserAuthzPolicy"), None, REG_DWORD, Some(&bytes));
            let _ = RegCloseKey(hk);
        } else {
            open_uri("ms-settings:crossdevice");
        }
    }
}

fn toggle_live_captions() {
    let (cap_on, _) = scan_process_flags();
    if cap_on {
        if !try_toggle_system_setting_bool(
            "SettingsHandlers_nt.dll",
            "SystemSettings_Accessibility_Caption_LiveCaptionsQuickAction",
            50,
            150,
        ) {
            open_uri("ms-settings:easeofaccess-closedcaptioning");
        }
    } else {
        unsafe {
            let res = ShellExecuteW(
                None,
                w!("open"),
                w!("LiveCaptions.exe"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if res.0 as isize <= 32 {
                let _ = try_toggle_system_setting_bool(
                    "SettingsHandlers_nt.dll",
                    "SystemSettings_Accessibility_Caption_LiveCaptionsQuickAction",
                    50,
                    150,
                );
            }
        }
    }
}

fn create_tethering_manager() -> Option<NetworkOperatorTetheringManager> {
    if let Ok(prof) = NetworkInformation::GetInternetConnectionProfile() {
        if let Ok(tm) = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&prof) {
            return Some(tm);
        }
    }
    if let Ok(profiles) = NetworkInformation::GetConnectionProfiles() {
        let mut best: Option<(u8, NetworkOperatorTetheringManager)> = None;
        for prof in profiles {
            let level = prof.GetNetworkConnectivityLevel().ok();
            let rank = match level {
                Some(NetworkConnectivityLevel::InternetAccess) => 3,
                Some(NetworkConnectivityLevel::ConstrainedInternetAccess) => 2,
                Some(NetworkConnectivityLevel::LocalAccess) => 1,
                _ => 0,
            };
            if let Ok(tm) = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&prof) {
                if rank == 3 {
                    return Some(tm);
                }
                if best.as_ref().map(|(r, _)| rank > *r).unwrap_or(true) {
                    best = Some((rank, tm));
                }
            }
        }
        if let Some((_, tm)) = best {
            return Some(tm);
        }
    }
    None
}

fn read_hotspot_state_opt() -> Option<bool> {
    let tm = create_tethering_manager()?;
    match tm.TetheringOperationalState().ok()? {
        TetheringOperationalState::On => Some(true),
        TetheringOperationalState::Off => Some(false),
        _ => None, // InTransition / Unknown: preserve cached/optimistic state instead of snapping
    }
}

fn read_hotspot_state() -> bool {
    read_hotspot_state_opt().unwrap_or(false)
}

#[inline]
fn resolve_hotspot_state(winrt_state: Option<bool>, cached_com: bool) -> bool {
    winrt_state.unwrap_or(cached_com)
}

fn toggle_hotspot_native() -> Option<bool> {
    let tm = create_tethering_manager()?;
    // If hotspot is currently mid-transition, let it settle briefly before issuing a new command.
    let settle_start = Instant::now();
    let mut cur = tm.TetheringOperationalState().ok();
    while cur == Some(TetheringOperationalState::InTransition)
        && settle_start.elapsed() < Duration::from_millis(1400)
    {
        thread::sleep(Duration::from_millis(120));
        cur = tm.TetheringOperationalState().ok();
    }
    let want_on = cur != Some(TetheringOperationalState::On);
    let op = if want_on {
        tm.StartTetheringAsync()
    } else {
        tm.StopTetheringAsync()
    };
    let res_op = op.ok()?;
    let res = res_op.join().ok()?;
    let status = res.Status().ok();
    if matches!(
        status,
        Some(TetheringOperationStatus::Success) | Some(TetheringOperationStatus::OperationInProgress)
    ) {
        let wait_start = Instant::now();
        while wait_start.elapsed() < Duration::from_millis(2600) {
            match tm.TetheringOperationalState().ok() {
                Some(TetheringOperationalState::On) => return Some(true),
                Some(TetheringOperationalState::Off) => return Some(false),
                _ => thread::sleep(Duration::from_millis(120)),
            }
        }
        return Some(want_on);
    }
    None
}

fn get_lcd_brightness() -> u8 {
    if let Some(p) = get_lcd_ioctl_brightness() {
        // Some Windows 11 OLED / external-display setups return 0 from \\.\LCD even though the
        // monitor is bright via DDC/CI; verify with DDC/CI before reporting 0%!
        if p > 0 {
            return p;
        }
        if let Some(ddc) = get_ddc_monitor_brightness() {
            if ddc > 0 {
                return ddc;
            }
        }
        return p;
    }
    if let Some(ddc) = get_ddc_monitor_brightness() {
        return ddc;
    }
    65
}

fn query_lcd_handle_brightness(h: windows::Win32::Foundation::HANDLE) -> Option<u8> {
    const IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS: u32 = 0x230498;
    let mut buf = [0u8; 3];
    let mut ret = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
            None,
            0,
            Some(buf.as_mut_ptr() as *mut c_void),
            3,
            Some(&mut ret),
            None,
        )
        .is_ok()
    };
    if ok && ret >= 3 {
        let pct = match buf[0] {
            1 => buf[1],
            2 => buf[2],
            _ => {
                let mut sps = SYSTEM_POWER_STATUS::default();
                let on_ac = unsafe { GetSystemPowerStatus(&mut sps).is_ok() } && sps.ACLineStatus == 1;
                if on_ac { buf[1] } else { buf[2] }
            }
        };
        return Some(pct.min(100));
    }
    None
}

fn open_lcd_read_handle() -> Option<windows::Win32::Foundation::HANDLE> {
    unsafe {
        CreateFileW(
            w!(r"\\.\LCD"),
            0x8000_0000,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()
    }
}

/// Ultra-lightweight persistent `\\.\LCD` IOCTL watcher (~0.015 ms per check every 35 ms -> <0.05% CPU)
/// so laptop Fn+Brightness keys update the Dynamic Notch HUD almost instantaneously instead of lagging 4-12s!
fn run_fast_brightness_watcher(
    shared: Arc<Mutex<SharedState>>,
    live_bright: Arc<LiveBrightnessAtomics>,
    stop: Arc<AtomicBool>,
    stop_wake: Arc<(Mutex<bool>, Condvar)>,
    hwnd_raw: isize,
    notify_msg: u32,
) {
    let mut lcd_handle = open_lcd_read_handle();
    let mut reopen_backoff: u32 = 0;

    while !stop.load(Ordering::Relaxed) {
        let mut read_pct: Option<u8> = None;
        let mut used_fast_lcd = false;

        if let Some(h) = lcd_handle {
            if let Some(p) = query_lcd_handle_brightness(h) {
                if p > 0 {
                    read_pct = Some(p);
                    used_fast_lcd = true;
                } else {
                    // Verify 0% against DDC/CI once before accepting
                    read_pct = Some(get_ddc_monitor_brightness().filter(|&d| d > 0).unwrap_or(0));
                    used_fast_lcd = true;
                }
            } else {
                unsafe {
                    let _ = CloseHandle(h);
                }
                lcd_handle = None;
                reopen_backoff = 10;
            }
        } else {
            if reopen_backoff == 0 {
                lcd_handle = open_lcd_read_handle();
                if let Some(h) = lcd_handle {
                    if let Some(p) = query_lcd_handle_brightness(h) {
                        read_pct = Some(p);
                        used_fast_lcd = true;
                    }
                } else {
                    reopen_backoff = 24;
                }
            } else {
                reopen_backoff = reopen_backoff.saturating_sub(1);
            }
            if read_pct.is_none() {
                read_pct = get_ddc_monitor_brightness();
            }
        }

        if let Some(pct) = read_pct {
            let changed = live_bright.publish(pct);
            if changed {
                if let Ok(mut g) = shared.try_lock() {
                    g.cc.bright_pct = pct;
                }
                if hwnd_raw != 0 && notify_msg != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as *mut c_void)),
                            notify_msg,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        }

        let wait_ms = if used_fast_lcd { 35 } else { 420 };
        if !sleep_or_stop(&stop_wake, Duration::from_millis(wait_ms)) {
            break;
        }
    }

    if let Some(h) = lcd_handle {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

fn get_lcd_ioctl_brightness() -> Option<u8> {
    let h = open_lcd_read_handle()?;
    let res = query_lcd_handle_brightness(h);
    unsafe {
        let _ = CloseHandle(h);
    }
    res
}

fn set_lcd_brightness(pct: u8) {
    const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x23049C;
    let clamped = pct.min(100);
    let mut lcd_ok = false;
    unsafe {
        if let Ok(h) = CreateFileW(
            w!(r"\\.\LCD"),
            0xC000_0000,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) {
            let buf = [3u8, clamped, clamped];
            let mut ret = 0u32;
            lcd_ok = DeviceIoControl(
                h,
                IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
                Some(buf.as_ptr() as *const c_void),
                3,
                None,
                0,
                Some(&mut ret),
                None,
            )
            .is_ok();
            let _ = CloseHandle(h);
        }
    }
    // Always fall back to DDC/CI for external / desktop monitors (or laptops without \\.\LCD)!
    if !lcd_ok {
        set_ddc_monitor_brightness(clamped);
    }
}

#[repr(C)]
struct DxvaPhysicalMonitor {
    h_monitor: isize,
    desc: [u16; 128],
}

fn collect_all_hmonitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn cb(hm: HMONITOR, _: HDC, _: *mut windows::Win32::Foundation::RECT, lp: LPARAM) -> BOOL {
        crate::diagnostics::guard_ffi(
            "system_media::collect_all_hmonitors_cb",
            || BOOL(1),
            || {
                let vec = &mut *(lp.0 as *mut Vec<HMONITOR>);
                vec.push(hm);
                BOOL(1)
            },
        )
    }
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut list as *mut Vec<HMONITOR> as isize));
    }
    list
}

fn get_ddc_monitor_brightness() -> Option<u8> {
    type FnGetCount = unsafe extern "system" fn(HMONITOR, *mut u32) -> i32;
    type FnGetMons = unsafe extern "system" fn(HMONITOR, u32, *mut DxvaPhysicalMonitor) -> i32;
    type FnGetBright = unsafe extern "system" fn(isize, *mut u32, *mut u32, *mut u32) -> i32;
    type FnDestroy = unsafe extern "system" fn(u32, *mut DxvaPhysicalMonitor) -> i32;
    unsafe {
        let dll = LoadLibraryW(w!("dxva2.dll")).ok()?;
        let get_cnt: FnGetCount = std::mem::transmute(GetProcAddress(dll, PCSTR(b"GetNumberOfPhysicalMonitorsFromHMONITOR\0".as_ptr()))?);
        let get_mons: FnGetMons = std::mem::transmute(GetProcAddress(dll, PCSTR(b"GetPhysicalMonitorsFromHMONITOR\0".as_ptr()))?);
        let get_br: FnGetBright = std::mem::transmute(GetProcAddress(dll, PCSTR(b"GetMonitorBrightness\0".as_ptr()))?);
        let destroy: FnDestroy = std::mem::transmute(GetProcAddress(dll, PCSTR(b"DestroyPhysicalMonitors\0".as_ptr()))?);

        for hm in collect_all_hmonitors() {
            let mut cnt = 0u32;
            if get_cnt(hm, &mut cnt) == 0 || cnt == 0 {
                continue;
            }
            let mut mons: Vec<DxvaPhysicalMonitor> = (0..cnt)
                .map(|_| DxvaPhysicalMonitor { h_monitor: 0, desc: [0; 128] })
                .collect();
            if get_mons(hm, cnt, mons.as_mut_ptr()) != 0 {
                let mut found = None;
                for m in &mons {
                    let (mut mn, mut cur, mut mx) = (0u32, 0u32, 0u32);
                    if get_br(m.h_monitor, &mut mn, &mut cur, &mut mx) != 0 && mx > mn {
                        let pct = (((cur.saturating_sub(mn)) as f32 / (mx - mn) as f32) * 100.0)
                            .round()
                            .clamp(0.0, 100.0) as u8;
                        found = Some(pct);
                        break;
                    }
                }
                let _ = destroy(cnt, mons.as_mut_ptr());
                if found.is_some() {
                    return found;
                }
            }
        }
    }
    None
}

fn set_ddc_monitor_brightness(pct: u8) {
    type FnGetCount = unsafe extern "system" fn(HMONITOR, *mut u32) -> i32;
    type FnGetMons = unsafe extern "system" fn(HMONITOR, u32, *mut DxvaPhysicalMonitor) -> i32;
    type FnGetBright = unsafe extern "system" fn(isize, *mut u32, *mut u32, *mut u32) -> i32;
    type FnSetBright = unsafe extern "system" fn(isize, u32) -> i32;
    type FnDestroy = unsafe extern "system" fn(u32, *mut DxvaPhysicalMonitor) -> i32;
    unsafe {
        let Ok(dll) = LoadLibraryW(w!("dxva2.dll")) else { return };
        let (Some(p1), Some(p2), Some(p3), Some(p4), Some(p5)) = (
            GetProcAddress(dll, PCSTR(b"GetNumberOfPhysicalMonitorsFromHMONITOR\0".as_ptr())),
            GetProcAddress(dll, PCSTR(b"GetPhysicalMonitorsFromHMONITOR\0".as_ptr())),
            GetProcAddress(dll, PCSTR(b"GetMonitorBrightness\0".as_ptr())),
            GetProcAddress(dll, PCSTR(b"SetMonitorBrightness\0".as_ptr())),
            GetProcAddress(dll, PCSTR(b"DestroyPhysicalMonitors\0".as_ptr())),
        ) else {
            return;
        };
        let get_cnt: FnGetCount = std::mem::transmute(p1);
        let get_mons: FnGetMons = std::mem::transmute(p2);
        let get_br: FnGetBright = std::mem::transmute(p3);
        let set_br: FnSetBright = std::mem::transmute(p4);
        let destroy: FnDestroy = std::mem::transmute(p5);
        for hm in collect_all_hmonitors() {
            let mut cnt = 0u32;
            if get_cnt(hm, &mut cnt) == 0 || cnt == 0 {
                continue;
            }
            let mut mons: Vec<DxvaPhysicalMonitor> = (0..cnt)
                .map(|_| DxvaPhysicalMonitor { h_monitor: 0, desc: [0; 128] })
                .collect();
            if get_mons(hm, cnt, mons.as_mut_ptr()) != 0 {
                for m in &mons {
                    let (mut mn, mut cur, mut mx) = (0u32, 0u32, 100u32);
                    if get_br(m.h_monitor, &mut mn, &mut cur, &mut mx) != 0 && mx > mn {
                        let val = mn + ((pct as f32 / 100.0) * (mx - mn) as f32).round() as u32;
                        let _ = set_br(m.h_monitor, val.clamp(mn, mx));
                    }
                }
                let _ = destroy(cnt, mons.as_mut_ptr());
            }
        }
    }
}

// =========================================================================
// Native Fast Quick Settings Additions: Mic Mute, Do Not Disturb (WNF),
// Accessibility Suite, and Windows VPN Profiles (rasapi32.dll)
// =========================================================================

fn read_mic_state() -> (bool, String) {
    unsafe {
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) else {
            return (false, "Microphone".to_string());
        };
        let dev = en
            .GetDefaultAudioEndpoint(eCapture, eCommunications)
            .or_else(|_| en.GetDefaultAudioEndpoint(eCapture, eConsole));
        let Ok(dev) = dev else {
            return (false, "No Microphone".to_string());
        };
        let raw_name = read_mmdevice_friendly_name(&dev);
        let name = if raw_name.trim().is_empty() {
            "Microphone".to_string()
        } else {
            shorten_audio_device_name(&raw_name)
        };
        let muted = dev
            .Activate::<IAudioEndpointVolume>(CLSCTX_INPROC_SERVER, None)
            .ok()
            .and_then(|ep| ep.GetMute().ok())
            .map(|b| b.as_bool())
            .unwrap_or(false);
        (muted, name)
    }
}

fn toggle_mic_mute() -> bool {
    unsafe {
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) else {
            return false;
        };
        let mut next_state = false;
        let mut set_any = false;
        for role in [eCommunications, eConsole] {
            if let Ok(dev) = en.GetDefaultAudioEndpoint(eCapture, role) {
                if let Ok(ep) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_INPROC_SERVER, None) {
                    if !set_any {
                        let cur = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        next_state = !cur;
                        set_any = true;
                    }
                    let _ = ep.SetMute(next_state, null());
                }
            }
        }
        next_state
    }
}

/// WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED (`0x0D83063E_A3BF1C75`) — Windows 10/11 Focus Assist / Do Not Disturb!
const WNF_QUIET_HOURS: [u32; 2] = [0xA3BF_1C75, 0x0D83_063E];

fn read_dnd_state() -> bool {
    type FnQueryWnf = unsafe extern "system" fn(*const [u32; 2], *const c_void, *const c_void, *mut u32, *mut c_void, *mut u32) -> i32;
    unsafe {
        if let Ok(dll) = LoadLibraryW(w!("ntdll.dll")) {
            if let Some(p) = GetProcAddress(dll, PCSTR(b"RtlQueryWnfStateData\0".as_ptr())) {
                let query: FnQueryWnf = std::mem::transmute(p);
                let mut stamp = 0u32;
                let mut val = 0u32;
                let mut sz = size_of::<u32>() as u32;
                let st = query(&WNF_QUIET_HOURS, null(), null(), &mut stamp, &mut val as *mut u32 as *mut c_void, &mut sz);
                if st == 0 && sz >= 4 {
                    return val != 0;
                }
            }
        }
    }
    false
}

fn toggle_dnd_state() -> bool {
    type FnPublishWnf = unsafe extern "system" fn(*const [u32; 2], *const c_void, *const c_void, u32, *const c_void) -> i32;
    let next_on = !read_dnd_state();
    let val: u32 = if next_on { 2 } else { 0 }; // 0 = Off, 1 = Priority Only, 2 = Alarms Only / Do Not Disturb
    unsafe {
        if let Ok(dll) = LoadLibraryW(w!("ntdll.dll")) {
            if let Some(p) = GetProcAddress(dll, PCSTR(b"RtlPublishWnfStateData\0".as_ptr())) {
                let publish: FnPublishWnf = std::mem::transmute(p);
                let _ = publish(&WNF_QUIET_HOURS, null(), &val as *const u32 as *const c_void, size_of::<u32>() as u32, null());
            }
        }
    }
    next_on
}

fn kill_exe_by_name(target_lower: &str) -> bool {
    let mut killed = false;
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                    let exe = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                    if exe == target_lower {
                        if let Ok(hp) = OpenProcess(PROCESS_TERMINATE, false, pe.th32ProcessID) {
                            if TerminateProcess(hp, 0).is_ok() {
                                killed = true;
                            }
                            let _ = CloseHandle(hp);
                        }
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    killed
}

pub fn read_accessibility_state() -> AccessibilityState {
    let mut live_captions = false;
    let mut magnifier = false;
    let mut narrator = false;
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                    let exe = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                    match exe.as_str() {
                        "livecaptions.exe" => live_captions = true,
                        "magnify.exe" => magnifier = true,
                        "narrator.exe" => narrator = true,
                        _ => {}
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    let color_filters = read_reg_dword(
        HKEY_CURRENT_USER,
        w!(r"Software\Microsoft\ColorFiltering"),
        w!("Active"),
    ) == Some(1);
    let mono_audio = read_reg_dword(
        HKEY_CURRENT_USER,
        w!(r"Software\Microsoft\Multimedia\Audio"),
        w!("AccessibilityMonoMixState"),
    ) == Some(1);
    let sticky_keys = {
        let mut on = false;
        unsafe {
            let mut hk = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!(r"Control Panel\Accessibility\StickyKeys"),
                None,
                KEY_READ,
                &mut hk,
            )
            .is_ok()
            {
                let mut buf = [0u16; 32];
                let mut sz = (buf.len() * 2) as u32;
                if RegQueryValueExW(hk, w!("Flags"), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut sz)).is_ok() {
                    let s = String::from_utf16_lossy(&buf[..(sz as usize / 2).min(buf.len())]);
                    let flags: u32 = s.trim_matches('\0').trim().parse().unwrap_or(0);
                    on = (flags & 1) != 0;
                }
                let _ = RegCloseKey(hk);
            }
        }
        on
    };
    AccessibilityState {
        live_captions,
        magnifier,
        color_filters,
        narrator,
        mono_audio,
        sticky_keys,
    }
}

fn toggle_accessibility_item(idx: u8) {
    let cur = read_accessibility_state();
    match idx {
        0 => toggle_live_captions(),
        1 => {
            if cur.magnifier {
                let _ = kill_exe_by_name("magnify.exe");
            } else {
                unsafe {
                    let _ = ShellExecuteW(None, w!("open"), w!("Magnify.exe"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
        }
        2 => {
            let next: u32 = if cur.color_filters { 0 } else { 1 };
            unsafe {
                let mut hk = HKEY::default();
                if RegOpenKeyExW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\ColorFiltering"), None, KEY_READ | KEY_WRITE, &mut hk).is_ok() {
                    let _ = RegSetValueExW(hk, w!("Active"), None, REG_DWORD, Some(&next.to_le_bytes()));
                    let _ = RegCloseKey(hk);
                }
                // Also trigger Windows Color Filter shortcut Win+Ctrl+C if enabled, or broadcast setting change
                let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0));
            }
            let _ = try_toggle_system_setting_bool(
                "SettingsHandlers_nt.dll",
                "SystemSettings_Accessibility_ColorFiltering_IsEnabled",
                20,
                55,
            );
        }
        3 => {
            if cur.narrator {
                let _ = kill_exe_by_name("narrator.exe");
            } else {
                unsafe {
                    let _ = ShellExecuteW(None, w!("open"), w!("Narrator.exe"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
            }
        }
        4 => {
            let next: u32 = if cur.mono_audio { 0 } else { 1 };
            unsafe {
                let mut hk = HKEY::default();
                if RegOpenKeyExW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Multimedia\Audio"), None, KEY_READ | KEY_WRITE, &mut hk).is_ok() {
                    let _ = RegSetValueExW(hk, w!("AccessibilityMonoMixState"), None, REG_DWORD, Some(&next.to_le_bytes()));
                    let _ = RegCloseKey(hk);
                    let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0));
                }
            }
        }
        5 => {
            #[repr(C)]
            struct StickyKeysStruct {
                cb_size: u32,
                dw_flags: u32,
            }
            let mut sk = StickyKeysStruct {
                cb_size: size_of::<StickyKeysStruct>() as u32,
                dw_flags: if cur.sticky_keys { 0x01FA } else { 0x01FB },
            };
            unsafe {
                let _ = SystemParametersInfoW(
                    SPI_SETSTICKYKEYS,
                    sk.cb_size,
                    Some(&mut sk as *mut StickyKeysStruct as *mut c_void),
                    SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                );
            }
        }
        _ => {}
    }
}

/// Enumerates native Windows VPN profiles (`RasEnumEntriesW` + `RasEnumConnectionsW` from `rasapi32.dll`).
pub fn enumerate_vpn_profiles() -> Vec<VpnProfileItem> {
    #[repr(C)]
    struct RasEntryNameW {
        dw_size: u32,
        sz_entry_name: [u16; 257],
        dw_flags: u32,
        sz_phonebook_path: [u16; 261],
    }
    #[repr(C)]
    struct RasConnW {
        dw_size: u32,
        hrasconn: isize,
        sz_entry_name: [u16; 257],
        sz_device_type: [u16; 17],
        sz_device_name: [u16; 129],
        sz_phonebook: [u16; 260],
        dw_sub_entry: u32,
        guid_entry: GUID,
        dw_flags: u32,
        luid: u64,
        guid_corr: GUID,
    }
    type FnEnumEntries = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut RasEntryNameW, *mut u32, *mut u32) -> u32;
    type FnEnumConns = unsafe extern "system" fn(*mut RasConnW, *mut u32, *mut u32) -> u32;

    let mut connected_set: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    unsafe {
        let Ok(dll) = LoadLibraryW(w!("rasapi32.dll")) else { return out };
        if let Some(p_conn) = GetProcAddress(dll, PCSTR(b"RasEnumConnectionsW\0".as_ptr())) {
            let enum_conns: FnEnumConns = std::mem::transmute(p_conn);
            let mut buf: Vec<RasConnW> = (0..16).map(|_| std::mem::zeroed()).collect();
            for item in &mut buf {
                item.dw_size = size_of::<RasConnW>() as u32;
            }
            let mut cb = (buf.len() * size_of::<RasConnW>()) as u32;
            let mut cnt = 0u32;
            if enum_conns(buf.as_mut_ptr(), &mut cb, &mut cnt) == 0 {
                for item in buf.iter().take(cnt as usize) {
                    let end = item.sz_entry_name.iter().position(|&c| c == 0).unwrap_or(item.sz_entry_name.len());
                    let name = String::from_utf16_lossy(&item.sz_entry_name[..end]).trim().to_string();
                    if !name.is_empty() {
                        connected_set.insert(name.to_ascii_lowercase());
                    }
                }
            }
        }
        if let Some(p_ent) = GetProcAddress(dll, PCSTR(b"RasEnumEntriesW\0".as_ptr())) {
            let enum_entries: FnEnumEntries = std::mem::transmute(p_ent);
            let mut buf: Vec<RasEntryNameW> = (0..24).map(|_| std::mem::zeroed()).collect();
            for item in &mut buf {
                item.dw_size = size_of::<RasEntryNameW>() as u32;
            }
            let mut cb = (buf.len() * size_of::<RasEntryNameW>()) as u32;
            let mut cnt = 0u32;
            if enum_entries(PCWSTR::null(), PCWSTR::null(), buf.as_mut_ptr(), &mut cb, &mut cnt) == 0 {
                let mut seen = HashSet::new();
                for item in buf.iter().take(cnt as usize) {
                    let end = item.sz_entry_name.iter().position(|&c| c == 0).unwrap_or(item.sz_entry_name.len());
                    let name = String::from_utf16_lossy(&item.sz_entry_name[..end]).trim().to_string();
                    if !name.is_empty() && seen.insert(name.to_ascii_lowercase()) {
                        let connected = connected_set.contains(&name.to_ascii_lowercase());
                        out.push(VpnProfileItem { name, connected });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.cmp(&b.name)));
    out
}

fn toggle_vpn_connection(name: &str, connect: bool) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new("rasdial.exe");
    cmd.arg(name);
    if !connect {
        cmd.arg("/DISCONNECT");
    }
    cmd.creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn shorten_audio_device_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Audio Output".to_string();
    }
    let Some(open) = trimmed.find('(') else {
        return trimmed.to_string();
    };
    if !trimmed.ends_with(')') || open == 0 {
        return trimmed.to_string();
    }
    let prefix = trimmed[..open].trim();
    let mut inner = trimmed[open + 1..trimmed.len() - 1].trim();
    // Strip Windows duplicate-device numeric prefix like "2- " or "3- "
    if let Some(dash) = inner.find('-') {
        if dash > 0 && dash <= 3 && inner[..dash].chars().all(|c| c.is_ascii_digit()) {
            inner = inner[dash + 1..].trim();
        }
    }
    let pref_low = prefix.to_ascii_lowercase();
    let inner_low = inner.to_ascii_lowercase();

    if matches!(
        pref_low.as_str(),
        "headphones" | "headset" | "earphones" | "earbuds" | "headset earphone"
    ) {
        if !inner.is_empty() {
            let is_hf = inner_low.contains("hands-free");
            let mut clean = inner.to_string();
            for suffix in [
                " Hands-Free AG Audio",
                " Hands-Free Audio",
                " Hands-Free",
                " Stereo",
                " High Definition Audio",
                " Audio",
            ] {
                if clean.len() > suffix.len() {
                    let split_at = clean.len() - suffix.len();
                    if clean.is_char_boundary(split_at)
                        && clean[split_at..].eq_ignore_ascii_case(suffix)
                    {
                        clean.truncate(split_at);
                        clean = clean.trim().to_string();
                    }
                }
            }
            if !clean.is_empty() {
                return if is_hf {
                    format!("{} (HF)", clean)
                } else {
                    clean
                };
            }
        }
        return prefix.to_string();
    }

    if pref_low == "speakers" || pref_low == "speaker" {
        let onboard = inner_low.is_empty()
            || inner_low.contains("realtek")
            || inner_low.contains("high definition audio")
            || inner_low.contains("intel")
            || inner_low.contains("conexant")
            || inner_low.contains("synaptics")
            || inner_low.contains("senary")
            || inner_low.contains("sst");
        if onboard {
            return "Speakers".to_string();
        }
        return inner.to_string();
    }

    if pref_low.contains("digital output") || pref_low.contains("spdif") {
        return "Digital Output".to_string();
    }

    prefix.to_string()
}

fn read_mmdevice_id(dev: &windows::Win32::Media::Audio::IMMDevice) -> Option<String> {
    unsafe {
        let pw = dev.GetId().ok()?;
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as *const c_void));
        s.filter(|v| !v.is_empty())
    }
}

fn read_mmdevice_friendly_name(dev: &windows::Win32::Media::Audio::IMMDevice) -> String {
    const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    unsafe {
        let Ok(store): windows::core::Result<IPropertyStore> = dev.OpenPropertyStore(STGM_READ) else {
            return "Audio Output".to_string();
        };
        let Ok(mut pv) = store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) else {
            return "Audio Output".to_string();
        };
        let out = if let Ok(pw) = PropVariantToStringAlloc(&pv) {
            let s = pw.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pw.0 as *const c_void));
            s
        } else {
            String::new()
        };
        let _ = PropVariantClear(&mut pv);
        if out.trim().is_empty() {
            "Audio Output".to_string()
        } else {
            out
        }
    }
}

/// Switches the Windows default audio playback endpoint across Console, Multimedia, and
/// Communications roles using the standard `IPolicyConfig` COM interface.
pub fn set_default_audio_endpoint(device_id: &str) -> bool {
    if device_id.trim().is_empty() {
        return false;
    }
    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    const IID_POLICY_CONFIG_VISTA: GUID =
        GUID::from_u128(0x568b9108_44bf_40b4_9006_86afe5b5a620);

    type SetDefaultEndpointFn =
        unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT;

    unsafe {
        let mut init_ok = false;
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            init_ok = true;
        }
        let w_id = to_wide(device_id);
        let ok = (|| -> bool {
            let Ok(unk): windows::core::Result<windows::core::IUnknown> =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            else {
                return false;
            };
            let mut p_iface: *mut c_void = null_mut();
            let vtbl_slot = if unk.query(&IID_POLICY_CONFIG, &mut p_iface).is_ok()
                && !p_iface.is_null()
            {
                13usize
            } else if unk.query(&IID_POLICY_CONFIG_VISTA, &mut p_iface).is_ok()
                && !p_iface.is_null()
            {
                12usize
            } else {
                return false;
            };
            // Keep RAII ownership of the queried COM interface pointer so Release runs on exit.
            let _guard = windows::core::IUnknown::from_raw(p_iface);
            let vt = *(p_iface as *const *const usize);
            let set_def: SetDefaultEndpointFn = std::mem::transmute(*vt.add(vtbl_slot));
            let r1 = set_def(p_iface, PCWSTR(w_id.as_ptr()), eConsole);
            let r2 = set_def(p_iface, PCWSTR(w_id.as_ptr()), eMultimedia);
            let r3 = set_def(p_iface, PCWSTR(w_id.as_ptr()), eCommunications);
            r1.is_ok() || r2.is_ok() || r3.is_ok()
        })();
        if init_ok {
            CoUninitialize();
        }
        ok
    }
}

/// Fast worker-local CoreAudio cache that tracks the active default render endpoint ID so
/// volume reads, volume writes, and mute toggles NEVER target a stale device after switching
/// between Speakers and Bluetooth headphones.
struct CachedAudioVolume {
    enumerator: Option<IMMDeviceEnumerator>,
    default_id: String,
    ep: Option<IAudioEndpointVolume>,
    cb: Option<IAudioEndpointVolumeCallback>,
    live_vol: Option<Arc<LiveVolumeAtomics>>,
    shared: Option<Arc<Mutex<SharedState>>>,
    last_ep_verify: Instant,
}

impl Drop for CachedAudioVolume {
    fn drop(&mut self) {
        self.detach_callback();
    }
}

impl CachedAudioVolume {
    fn new(live_vol: Arc<LiveVolumeAtomics>, shared: Arc<Mutex<SharedState>>) -> Self {
        Self {
            enumerator: None,
            default_id: String::new(),
            ep: None,
            cb: None,
            live_vol: Some(live_vol),
            shared: Some(shared),
            last_ep_verify: Instant::now() - Duration::from_secs(10),
        }
    }

    fn new_standalone() -> Self {
        Self {
            enumerator: None,
            default_id: String::new(),
            ep: None,
            cb: None,
            live_vol: None,
            shared: None,
            last_ep_verify: Instant::now() - Duration::from_secs(10),
        }
    }

    fn detach_callback(&mut self) {
        if let (Some(ep), Some(cb)) = (self.ep.as_ref(), self.cb.take()) {
            unsafe {
                let _ = ep.UnregisterControlChangeNotify(&cb);
            }
        }
    }

    fn invalidate(&mut self) {
        self.detach_callback();
        self.default_id.clear();
        self.ep = None;
        self.last_ep_verify = Instant::now() - Duration::from_secs(10);
    }

    fn ensure_enumerator(&mut self) -> Option<&IMMDeviceEnumerator> {
        if self.enumerator.is_none() {
            self.enumerator = unsafe {
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()
            };
        }
        self.enumerator.as_ref()
    }

    /// Ensures `self.ep` points to the CURRENT default multimedia render endpoint and attaches
    /// a 0ms event-driven `IAudioEndpointVolumeCallback` whenever the endpoint opens or switches.
    fn ensure_current_ep(&mut self, force_verify: bool) -> Option<(&IAudioEndpointVolume, bool)> {
        if !force_verify
            && self.ep.is_some()
            && self.last_ep_verify.elapsed() < Duration::from_millis(2500)
        {
            return self.ep.as_ref().map(|e| (e, false));
        }
        unsafe {
            let enumerator = self.ensure_enumerator()?.clone();
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            let cur_id = read_mmdevice_id(&dev).unwrap_or_default();
            self.last_ep_verify = Instant::now();
            if self.ep.is_some() && !cur_id.is_empty() && cur_id == self.default_id {
                return self.ep.as_ref().map(|e| (e, false));
            }
            self.detach_callback();
            let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_INPROC_SERVER, None).ok()?;
            if let (Some(lv), Some(sh)) = (self.live_vol.as_ref(), self.shared.as_ref()) {
                let cb: IAudioEndpointVolumeCallback = EndpointVolumeCallback {
                    live: Arc::clone(lv),
                    shared: Arc::clone(sh),
                }
                .into();
                if ep.RegisterControlChangeNotify(&cb).is_ok() {
                    self.cb = Some(cb);
                }
                if let (Ok(scalar), Ok(muted)) = (ep.GetMasterVolumeLevelScalar(), ep.GetMute()) {
                    lv.publish(
                        (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
                        muted.as_bool(),
                    );
                }
            }
            let changed = !self.default_id.is_empty() && cur_id != self.default_id;
            self.default_id = cur_id;
            self.ep = Some(ep);
            self.ep.as_ref().map(|e| (e, changed))
        }
    }

    /// Reads `(vol_pct, vol_muted, default_endpoint_changed)` from the current default output.
    fn read_volume(&mut self) -> (u8, bool, bool) {
        unsafe {
            if let Some((ep, changed)) = self.ensure_current_ep(false) {
                if let (Ok(scalar), Ok(muted)) = (ep.GetMasterVolumeLevelScalar(), ep.GetMute()) {
                    let pct = (scalar * 100.0).round().clamp(0.0, 100.0) as u8;
                    let m = muted.as_bool();
                    if let Some(ref lv) = self.live_vol {
                        lv.publish(pct, m);
                    }
                    return (pct, m, changed);
                }
                self.invalidate();
            }
            if let Some((ep, changed)) = self.ensure_current_ep(true) {
                if let (Ok(scalar), Ok(muted)) = (ep.GetMasterVolumeLevelScalar(), ep.GetMute()) {
                    let pct = (scalar * 100.0).round().clamp(0.0, 100.0) as u8;
                    let m = muted.as_bool();
                    if let Some(ref lv) = self.live_vol {
                        lv.publish(pct, m);
                    }
                    return (pct, m, changed);
                }
                self.invalidate();
            }
            (50, false, false)
        }
    }

    fn set_volume(&mut self, pct: u8, mute_opt: Option<bool>) {
        unsafe {
            let scalar = (pct.min(100) as f32) / 100.0;
            // Fast path: reuse cached IAudioEndpointVolume without GetDefaultAudioEndpoint RPCs so slider drag is instant!
            if let Some((ep, _)) = self.ensure_current_ep(false) {
                let mut ok = ep.SetMasterVolumeLevelScalar(scalar, null()).is_ok();
                if ok {
                    if let Some(m) = mute_opt {
                        ok = ep.SetMute(m, null()).is_ok();
                    }
                }
                if ok {
                    if let Some(ref lv) = self.live_vol {
                        lv.publish(pct.min(100), mute_opt.unwrap_or(false));
                    }
                    return;
                }
                self.invalidate();
            }
            if let Some((ep, _)) = self.ensure_current_ep(true) {
                let _ = ep.SetMasterVolumeLevelScalar(scalar, null());
                if let Some(m) = mute_opt {
                    let _ = ep.SetMute(m, null());
                }
                if let Some(ref lv) = self.live_vol {
                    lv.publish(pct.min(100), mute_opt.unwrap_or(false));
                }
            }
        }
    }

    fn toggle_mute(&mut self) {
        unsafe {
            if let Some((ep, _)) = self.ensure_current_ep(true) {
                if let Ok(muted) = ep.GetMute() {
                    if ep.SetMute(!muted.as_bool(), null()).is_ok() {
                        return;
                    }
                }
                self.invalidate();
            }
            if let Some((ep, _)) = self.ensure_current_ep(true) {
                if let Ok(muted) = ep.GetMute() {
                    let _ = ep.SetMute(!muted.as_bool(), null());
                }
            }
        }
    }

    fn enumerate_outputs(&mut self) -> Vec<AudioOutputDevice> {
        unsafe {
            let Some(enumerator) = self.ensure_enumerator().cloned() else {
                return Vec::new();
            };
            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()
                .and_then(|d| read_mmdevice_id(&d))
                .unwrap_or_default();
            let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
                return Vec::new();
            };
            let count = coll.GetCount().unwrap_or(0);
            let mut raw_list: Vec<(String, String, String, bool)> = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(dev) = coll.Item(i) else { continue };
                let Some(id) = read_mmdevice_id(&dev) else { continue };
                let raw_name = read_mmdevice_friendly_name(&dev);
                let short_name = shorten_audio_device_name(&raw_name);
                let is_def = !default_id.is_empty() && id == default_id;
                raw_list.push((id, short_name, raw_name, is_def));
            }
            // Disambiguate duplicate short names cleanly
            let mut counts: HashMap<String, usize> = HashMap::new();
            for (_, s, _, _) in &raw_list {
                *counts.entry(s.to_ascii_lowercase()).or_insert(0) += 1;
            }
            let mut out: Vec<AudioOutputDevice> = raw_list
                .into_iter()
                .map(|(id, short, raw, is_default)| {
                    let name = if counts.get(&short.to_ascii_lowercase()).copied().unwrap_or(0) > 1 {
                        raw
                    } else {
                        short
                    };
                    AudioOutputDevice {
                        id,
                        name,
                        is_default,
                    }
                })
                .collect();
            // Stable ordering: built-in Speakers first, then alphabetical by (name, id) so buttons
            // never swap slots underneath the cursor when switching active output.
            out.sort_by(|a, b| {
                let a_spk = a.name.to_ascii_lowercase().starts_with("speaker");
                let b_spk = b.name.to_ascii_lowercase().starts_with("speaker");
                b_spk
                    .cmp(&a_spk)
                    .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
                    .then_with(|| a.id.cmp(&b.id))
            });
            out
        }
    }
}

fn get_master_volume() -> (u8, bool) {
    unsafe {
        let mut init_ok = false;
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            init_ok = true;
        }
        let res = (|| -> Option<(u8, bool)> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_INPROC_SERVER, None).ok()?;
            let scalar = ep.GetMasterVolumeLevelScalar().ok()?;
            let muted = ep.GetMute().ok()?.as_bool();
            Some(((scalar * 100.0).round().clamp(0.0, 100.0) as u8, muted))
        })();
        if init_ok {
            CoUninitialize();
        }
        res.unwrap_or((50, false))
    }
}

fn read_wifi_wlan_fast() -> (bool, String, u8) {
    let mut connected = false;
    let mut ssid = String::new();
    let mut signal_pct = 0u8;
    unsafe {
        let mut neg = 0u32;
        let mut client = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg, &mut client) == 0 {
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
            if WlanEnumInterfaces(client, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
                let cnt = (*list_ptr).dwNumberOfItems as usize;
                let base = (*list_ptr).InterfaceInfo.as_ptr();
                for i in 0..cnt {
                    let info = &*base.add(i);
                    if info.isState
                        == windows::Win32::NetworkManagement::WiFi::wlan_interface_state_connected
                    {
                        connected = true;
                        let mut data_sz = 0u32;
                        let mut data_ptr: *mut c_void = null_mut();
                        if WlanQueryInterface(
                            client,
                            &info.InterfaceGuid,
                            wlan_intf_opcode_current_connection,
                            None,
                            &mut data_sz,
                            &mut data_ptr,
                            None,
                        ) == 0
                            && !data_ptr.is_null()
                        {
                            let attr = &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
                            signal_pct = attr.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8;
                            let len =
                                (attr.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize)
                                    .min(32);
                            if len > 0 {
                                ssid = String::from_utf8_lossy(
                                    &attr.wlanAssociationAttributes.dot11Ssid.ucSSID[..len],
                                )
                                .to_string();
                            }
                            WlanFreeMemory(data_ptr);
                        }
                    }
                }
                WlanFreeMemory(list_ptr as *mut c_void);
            }
            let _ = WlanCloseHandle(client, None);
        }
    }
    let label = if !connected {
        "Disconnected".to_string()
    } else if !ssid.is_empty() {
        ssid
    } else {
        "Wi-Fi".to_string()
    };
    let final_sig = if connected {
        if signal_pct > 0 { signal_pct } else { 80 }
    } else {
        0
    };
    (connected, label, final_sig)
}

fn collect_cc_snapshot_light(
    prev: &CcSnapshot,
    cached_vol: &mut CachedAudioVolume,
    include_outputs: bool,
) -> CcSnapshot {
    let mut next = prev.clone();
    let (vol_pct, vol_muted, ep_changed) = cached_vol.read_volume();
    next.vol_pct = vol_pct;
    next.vol_muted = vol_muted;
    if include_outputs || ep_changed || next.audio_outputs.is_empty() {
        next.audio_outputs = cached_vol.enumerate_outputs();
    }
    let (wlan_on, wlan_label, wlan_sig) = read_wifi_wlan_fast();
    if wlan_on {
        next.wifi_on = true;
        next.wifi_name = wlan_label;
        next.wifi_signal = wlan_sig;
    } else {
        next.wifi_signal = 0;
        if next.wifi_name.is_empty() || (prev.wifi_on && !prev.wifi_name.eq_ignore_ascii_case("Off")) {
            next.wifi_name = wlan_label;
        }
    }
    let mut ps = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut ps).is_ok() } {
        next.saver_on = ps.SystemStatusFlag > 0
            || read_reg_dword(
                HKEY_LOCAL_MACHINE,
                w!(r"SYSTEM\CurrentControlSet\Control\Power"),
                w!("EnergySaverState"),
            ) == Some(1);
    }
    next.night_on = read_night_light();
    next.hot_on = read_hotspot_state();
    next.dnd_on = read_dnd_state();
    let (mic_m, mic_n) = read_mic_state();
    next.mic_muted = mic_m;
    next.mic_name = mic_n;
    next.near_on = read_reg_dword(
        HKEY_CURRENT_USER,
        w!(r"Software\Microsoft\Windows\CurrentVersion\CDP"),
        w!("NearShareChannelUserAuthzPolicy"),
    )
    .unwrap_or(0)
        > 0;
    next.disp_on = unsafe { GetSystemMetrics(SM_CMONITORS) > 1 };
    if let Some(b) = get_lcd_ioctl_brightness().filter(|&v| v > 0) {
        next.bright_pct = b;
    }
    next
}

fn set_master_volume(pct: u8, mute_opt: Option<bool>) {
    unsafe {
        let mut init_ok = false;
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            init_ok = true;
        }
        let mut vol = CachedAudioVolume::new_standalone();
        vol.set_volume(pct, mute_opt);
        drop(vol);
        if init_ok {
            CoUninitialize();
        }
    }
}

struct CcHeavyCache {
    last_refresh: Option<Instant>,
    bt_sub: String,
    cap_on: bool,
    acc_on: bool,
    acc_state: AccessibilityState,
    saver_com: Option<bool>,
    hot_com: bool,
    near_com: Option<bool>,
    wifi_networks: Vec<WifiNetworkItem>,
    bt_devices: Vec<BtDeviceItem>,
    vpn_profiles: Vec<VpnProfileItem>,
    project_topology: ProjectTopology,
    wifi_status_msg: String,
    bt_status_msg: String,
}

impl Default for CcHeavyCache {
    fn default() -> Self {
        Self {
            last_refresh: None,
            bt_sub: "Not connected".to_string(),
            cap_on: false,
            acc_on: false,
            acc_state: AccessibilityState::default(),
            saver_com: None,
            hot_com: false,
            near_com: None,
            wifi_networks: Vec::new(),
            bt_devices: Vec::new(),
            vpn_profiles: Vec::new(),
            project_topology: ProjectTopology::PcOnly,
            wifi_status_msg: String::new(),
            bt_status_msg: String::new(),
        }
    }
}

fn collect_cc_snapshot(
    cached_vol: &mut CachedAudioVolume,
    include_outputs: bool,
    heavy: &mut CcHeavyCache,
    force_heavy: bool,
) -> CcSnapshot {
    // Single Radio::GetRadiosAsync() + single Wlan query instead of duplicating both
    let (mut wifi_on, bt_on) = read_radios_flags();
    let (wlan_conn, wlan_label, wlan_sig) = read_wifi_wlan_fast();
    if wlan_conn {
        wifi_on = true;
    }
    let wifi_name = if !wifi_on {
        "Off".to_string()
    } else if wlan_conn {
        wlan_label
    } else {
        "Disconnected".to_string()
    };
    let wifi_signal = if wifi_on {
        if wlan_conn && wlan_sig > 0 { wlan_sig } else { 85 }
    } else {
        0
    };

    let refresh_heavy = force_heavy
        || heavy
            .last_refresh
            .map(|t| t.elapsed() >= Duration::from_secs(6))
            .unwrap_or(true);
    if refresh_heavy {
        heavy.last_refresh = Some(Instant::now());
        heavy.wifi_networks = if wifi_on {
            scan_and_list_wifi_networks(false)
        } else {
            Vec::new()
        };
        heavy.bt_devices = if bt_on {
            enumerate_bluetooth_devices()
        } else {
            Vec::new()
        };
        heavy.project_topology = read_project_topology();
        heavy.bt_sub = if bt_on {
            let conn_devs: Vec<&BtDeviceItem> = heavy
                .bt_devices
                .iter()
                .filter(|d| d.connected)
                .collect();
            if conn_devs.len() == 1 {
                if let Some(bp) = conn_devs[0].battery_pct {
                    format!("{} · {}%", conn_devs[0].name, bp)
                } else {
                    conn_devs[0].name.clone()
                }
            } else if conn_devs.len() > 1 {
                format!("Connected ({})", conn_devs.len())
            } else {
                read_bt_connected_sub()
            }
        } else {
            "Off".to_string()
        };
        heavy.vpn_profiles = enumerate_vpn_profiles();
        heavy.acc_state = read_accessibility_state();
        heavy.cap_on = heavy.acc_state.live_captions;
        heavy.acc_on = heavy.acc_state.live_captions
            || heavy.acc_state.magnifier
            || heavy.acc_state.color_filters
            || heavy.acc_state.narrator
            || heavy.acc_state.mono_audio
            || heavy.acc_state.sticky_keys;
        heavy.saver_com = try_get_system_setting_bool(
            "SettingsHandlers_OneCore_BatterySaver.dll",
            "SystemSettings_BatterySaver_LandingPage_OverrideControl",
        );
        heavy.hot_com = try_get_system_setting_bool(
            "NetworkMobileSettings.dll",
            "SystemSettings_Connections_InternetSharingEnabled",
        )
        .unwrap_or(false);
        heavy.near_com = try_get_system_setting_bool(
            "SettingsHandlers_SharedExperiences_Rome.dll",
            "SystemSettings_SharedExperiences_NearShareQuickAction",
        );
    }

    let bt_sub = if !bt_on {
        "Off".to_string()
    } else if heavy.bt_sub == "Off" {
        read_bt_connected_sub()
    } else {
        heavy.bt_sub.clone()
    };
    let air_on = read_reg_dword(
        HKEY_LOCAL_MACHINE,
        w!(r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState"),
        PCWSTR::null(),
    ) == Some(1);
    let cap_on = heavy.cap_on;
    let mut acc_on = heavy.acc_on;
    if !acc_on {
        if read_reg_dword(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\ColorFiltering"),
            w!("Active"),
        ) == Some(1)
        {
            acc_on = true;
        }
    }
    let mut ps = SYSTEM_POWER_STATUS::default();
    let mut saver_on = unsafe { GetSystemPowerStatus(&mut ps).is_ok() } && ps.SystemStatusFlag > 0;
    if !saver_on {
        if read_reg_dword(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\Power"),
            w!("EnergySaverState"),
        ) == Some(1)
        {
            saver_on = true;
        } else if let Some(v) = heavy.saver_com {
            saver_on = v;
        }
    }
    // Fresh SettingsHandlers_Display instances return unhydrated false at 0ms; CloudStore holds the live state.
    let night_on = read_night_light();
    let hot_on = resolve_hotspot_state(read_hotspot_state_opt(), heavy.hot_com);
    let near_on = heavy.near_com.unwrap_or_else(|| {
        read_reg_dword(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\CDP"),
            w!("NearShareChannelUserAuthzPolicy"),
        )
        .unwrap_or(0)
            > 0
    });
    let dnd_on = read_dnd_state();
    let (mic_muted, mic_name) = read_mic_state();
    let disp_on = unsafe { GetSystemMetrics(SM_CMONITORS) > 1 };
    let bright_pct = get_lcd_brightness();
    let (vol_pct, vol_muted, _) = cached_vol.read_volume();
    let audio_outputs = if include_outputs {
        cached_vol.enumerate_outputs()
    } else {
        Vec::new()
    };

    CcSnapshot {
        wifi_on,
        wifi_name,
        wifi_signal,
        bt_on,
        bt_sub,
        air_on,
        acc_on,
        saver_on,
        cap_on,
        night_on,
        hot_on,
        near_on,
        dnd_on,
        disp_on,
        bright_pct,
        vol_pct,
        vol_muted,
        mic_muted,
        mic_name,
        audio_outputs,
        wifi_networks: heavy.wifi_networks.clone(),
        bt_devices: heavy.bt_devices.clone(),
        vpn_profiles: heavy.vpn_profiles.clone(),
        acc_state: heavy.acc_state,
        project_topology: heavy.project_topology,
        wifi_status_msg: heavy.wifi_status_msg.clone(),
        bt_status_msg: heavy.bt_status_msg.clone(),
    }
}

// =========================================================================
// Native In-Popover Quick Settings Backends: Wi-Fi, Bluetooth & Project
// =========================================================================

fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn build_wlan_profile_xml(ssid: &str, password: Option<&str>, auth_kind: u8) -> String {
    let mut hex = String::with_capacity(ssid.len() * 2);
    for b in ssid.as_bytes() {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02X}", b);
    }
    let esc_ssid = xml_escape(ssid);
    let security = match (password, auth_kind) {
        (Some(pw), 1..=3) if !pw.is_empty() => {
            let (auth, enc) = match auth_kind {
                2 => ("WPA3SAE", "AES"),
                3 => ("WPAPSK", "TKIP"),
                _ => ("WPA2PSK", "AES"),
            };
            format!(
                "<authEncryption><authentication>{}</authentication><encryption>{}</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
                auth,
                enc,
                xml_escape(pw)
            )
        }
        _ => "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".to_string(),
    };
    format!(
        r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{}</name><SSIDConfig><SSID><hex>{}</hex><name>{}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security>{}</security></MSM></WLANProfile>"#,
        esc_ssid, hex, esc_ssid, security
    )
}

fn scan_and_list_wifi_networks(trigger_scan: bool) -> Vec<WifiNetworkItem> {
    let mut map: HashMap<String, WifiNetworkItem> = HashMap::new();
    unsafe {
        let mut neg = 0u32;
        let mut client = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg, &mut client) != 0 {
            return Vec::new();
        }
        let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
        if WlanEnumInterfaces(client, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
            let cnt = (*list_ptr).dwNumberOfItems as usize;
            let base = (*list_ptr).InterfaceInfo.as_ptr();
            if cnt > 0 {
                let guid = (*base).InterfaceGuid;
                if trigger_scan {
                    let _ = WlanScan(client, &guid, None, None, None);
                }
                let mut net_ptr: *mut WLAN_AVAILABLE_NETWORK_LIST = null_mut();
                let flags = WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_ADHOC_PROFILES
                    | WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_MANUAL_HIDDEN_PROFILES;
                if WlanGetAvailableNetworkList(client, &guid, flags, None, &mut net_ptr) == 0
                    && !net_ptr.is_null()
                {
                    let n_cnt = (*net_ptr).dwNumberOfItems as usize;
                    let n_base = (*net_ptr).Network.as_ptr();
                    for i in 0..n_cnt {
                        let net = &*n_base.add(i);
                        let ssid_len = (net.dot11Ssid.uSSIDLength as usize).min(32);
                        let ssid = String::from_utf8_lossy(&net.dot11Ssid.ucSSID[..ssid_len])
                            .trim()
                            .to_string();
                        if ssid.is_empty() {
                            continue;
                        }
                        let p_end = net
                            .strProfileName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(net.strProfileName.len());
                        let profile_name =
                            String::from_utf16_lossy(&net.strProfileName[..p_end])
                                .trim()
                                .to_string();
                        let connected = (net.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0;
                        let has_profile = (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0
                            || !profile_name.is_empty();
                        let secured = net.bSecurityEnabled.as_bool();
                        let signal = net.wlanSignalQuality.min(100) as u8;
                        let auth_kind = if !secured {
                            0
                        } else if net.dot11DefaultAuthAlgorithm.0 == 9 {
                            2
                        } else if net.dot11DefaultAuthAlgorithm.0 == 4 {
                            3
                        } else {
                            1
                        };
                        let key = ssid.to_ascii_lowercase();
                        let item = WifiNetworkItem {
                            ssid,
                            profile_name,
                            signal,
                            secured,
                            connected,
                            has_profile,
                            auth_kind,
                        };
                        if let Some(prev) = map.get_mut(&key) {
                            if item.connected && !prev.connected {
                                *prev = item;
                            } else if item.connected == prev.connected {
                                if item.has_profile && !prev.has_profile {
                                    prev.has_profile = true;
                                    if !item.profile_name.is_empty() {
                                        prev.profile_name = item.profile_name;
                                    }
                                }
                                if item.signal > prev.signal {
                                    prev.signal = item.signal;
                                }
                            }
                        } else {
                            map.insert(key, item);
                        }
                    }
                    WlanFreeMemory(net_ptr as *mut c_void);
                }
            }
            WlanFreeMemory(list_ptr as *mut c_void);
        }
        let _ = WlanCloseHandle(client, None);
    }
    let mut out: Vec<WifiNetworkItem> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.has_profile.cmp(&a.has_profile))
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.to_ascii_lowercase().cmp(&b.ssid.to_ascii_lowercase()))
    });
    out.truncate(18);
    out
}

fn connect_wifi_network(
    ssid: &str,
    profile_name: &str,
    password: Option<&str>,
    auth_kind: u8,
) -> Result<(), String> {
    if ssid.trim().is_empty() {
        return Err("Invalid network name".to_string());
    }
    unsafe {
        let mut neg = 0u32;
        let mut client = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg, &mut client) != 0 {
            return Err("Wi-Fi adapter unavailable".to_string());
        }
        let res = (|| -> Result<(), String> {
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
            if WlanEnumInterfaces(client, None, &mut list_ptr) != 0 || list_ptr.is_null() {
                return Err("No Wi-Fi adapter found".to_string());
            }
            let cnt = (*list_ptr).dwNumberOfItems as usize;
            if cnt == 0 {
                WlanFreeMemory(list_ptr as *mut c_void);
                return Err("No Wi-Fi adapter found".to_string());
            }
            let guid = (*(*list_ptr).InterfaceInfo.as_ptr()).InterfaceGuid;
            WlanFreeMemory(list_ptr as *mut c_void);

            let use_profile = if !profile_name.is_empty() && password.is_none() {
                profile_name.to_string()
            } else {
                let mut reason = 0u32;
                let mut set_ok = false;
                let try_kinds: &[u8] = if auth_kind == 2 { &[2, 1] } else { &[auth_kind] };
                for &ak in try_kinds {
                    let xml = build_wlan_profile_xml(ssid, password, ak);
                    let w_xml = to_wide(&xml);
                    let r_all = WlanSetProfile(
                        client,
                        &guid,
                        0,
                        PCWSTR(w_xml.as_ptr()),
                        PCWSTR::null(),
                        true,
                        None,
                        &mut reason,
                    );
                    if r_all == 0 {
                        set_ok = true;
                        break;
                    }
                    let r_usr = WlanSetProfile(
                        client,
                        &guid,
                        2,
                        PCWSTR(w_xml.as_ptr()),
                        PCWSTR::null(),
                        true,
                        None,
                        &mut reason,
                    );
                    if r_usr == 0 {
                        set_ok = true;
                        break;
                    }
                }
                if !set_ok {
                    return Err("Check security key format".to_string());
                }
                ssid.to_string()
            };

            let w_prof = to_wide(&use_profile);
            let params = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(w_prof.as_ptr()),
                pDot11Ssid: null_mut(),
                pDesiredBssidList: null_mut(),
                dot11BssType: dot11_BSS_type_infrastructure,
                dwFlags: 0,
            };
            let err = WlanConnect(client, &guid, &params, None);
            if err == 0 {
                Ok(())
            } else {
                Err("Could not connect to network".to_string())
            }
        })();
        let _ = WlanCloseHandle(client, None);
        res
    }
}

fn disconnect_wifi_network() {
    unsafe {
        let mut neg = 0u32;
        let mut client = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg, &mut client) == 0 {
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
            if WlanEnumInterfaces(client, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
                if (*list_ptr).dwNumberOfItems > 0 {
                    let guid = (*(*list_ptr).InterfaceInfo.as_ptr()).InterfaceGuid;
                    let _ = WlanDisconnect(client, &guid, None);
                }
                WlanFreeMemory(list_ptr as *mut c_void);
            }
            let _ = WlanCloseHandle(client, None);
        }
    }
}

pub(crate) fn classify_bt_device_kind(cod: u32, name: &str) -> BtDeviceKind {
    let major = (cod >> 8) & 0x1F;
    if major == 0x04 {
        return BtDeviceKind::Audio;
    }
    if major == 0x02 {
        return BtDeviceKind::Phone;
    }
    if major == 0x05 {
        let minor = (cod >> 2) & 0x3F;
        if (minor & 0x20) != 0 {
            return BtDeviceKind::Mouse;
        }
        if (minor & 0x10) != 0 {
            return BtDeviceKind::Keyboard;
        }
        let low = minor & 0x0F;
        if low == 1 || low == 2 {
            return BtDeviceKind::Gamepad;
        }
    }
    let lo = name.to_ascii_lowercase();
    if [
        "buds", "airpod", "headphone", "headset", "earbud", "speaker", "audio", "soundbar",
        "jbl", "bose", "beats", "wh-", "wf-", "realme", "boat", "oneplus", "marshall",
    ]
    .iter()
    .any(|k| lo.contains(k))
    {
        BtDeviceKind::Audio
    } else if lo.contains("mouse") || lo.contains("mx master") || lo.contains("trackpad") {
        BtDeviceKind::Mouse
    } else if lo.contains("keyboard") || lo.contains("keychron") {
        BtDeviceKind::Keyboard
    } else if lo.contains("controller") || lo.contains("xbox") || lo.contains("dualsense") || lo.contains("gamepad") {
        BtDeviceKind::Gamepad
    } else if lo.contains("phone") || lo.contains("iphone") || lo.contains("pixel") || lo.contains("galaxy") || lo.contains("moto") {
        BtDeviceKind::Phone
    } else {
        BtDeviceKind::Other
    }
}

fn parse_bt_mac_from_instance_id(iid: &str) -> Option<u64> {
    let pos = iid.find("DEV_")?;
    let rest = &iid[pos + 4..];
    let hex: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() >= 12 {
        u64::from_str_radix(&hex[..12], 16).ok()
    } else {
        None
    }
}

fn enumerate_bluetooth_devices() -> Vec<BtDeviceItem> {
    let mut by_addr: HashMap<u64, BtDeviceItem> = HashMap::new();
    let mut by_name: HashMap<String, u64> = HashMap::new();

    // 1. Classic paired & connected Bluetooth devices via BluetoothAPIs.dll
    unsafe {
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL(1),
            fReturnRemembered: BOOL(1),
            fReturnUnknown: BOOL(0),
            fReturnConnected: BOOL(1),
            fIssueInquiry: BOOL(0),
            cTimeoutMultiplier: 0,
            hRadio: windows::Win32::Foundation::HANDLE::default(),
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        if let Ok(hfind) = BluetoothFindFirstDevice(&params, &mut info) {
            loop {
                let end = info
                    .szName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szName.len());
                let name = String::from_utf16_lossy(&info.szName[..end])
                    .trim()
                    .to_string();
                let addr = info.Address.Anonymous.ullLong;
                if !name.is_empty() && addr != 0 {
                    let kind = classify_bt_device_kind(info.ulClassofDevice, &name);
                    by_name.insert(name.to_ascii_lowercase(), addr);
                    by_addr.insert(
                        addr,
                        BtDeviceItem {
                            name,
                            address: addr,
                            connected: info.fConnected.as_bool(),
                            kind,
                            battery_pct: None,
                        },
                    );
                }
                info = BLUETOOTH_DEVICE_INFO {
                    dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                if BluetoothFindNextDevice(hfind, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(hfind);
        }
    }

    // 2. Merge live BTHENUM & BTHLE PnP presence/connected state (catches BLE mice, buds & live A2DP state)
    let key_conn = DEVPROPKEY {
        fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
        pid: 15,
    };
    let key_name = DEVPROPKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    // DEVPKEY_Bluetooth_Battery: {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, pid 2 (DEVPROP_TYPE_BYTE 0..=100)
    let key_batt = DEVPROPKEY {
        fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
        pid: 2,
    };
    unsafe {
        for enum_str in [w!("BTHENUM"), w!("BTHLE")] {
            let Ok(hdev) =
                SetupDiGetClassDevsW(None, enum_str, None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
            else {
                continue;
            };
            let mut did = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            let mut idx = 0u32;
            let mut id_buf = [0u16; 260];
            let mut flag_buf = [0u8; 4];
            let mut batt_buf = [0u8; 4];
            let mut name_buf = [0u8; 256];
            while SetupDiEnumDeviceInfo(hdev, idx, &mut did).is_ok() {
                idx += 1;
                if SetupDiGetDeviceInstanceIdW(hdev, &did, Some(&mut id_buf), None).is_err() {
                    continue;
                }
                let end = id_buf.iter().position(|&c| c == 0).unwrap_or(id_buf.len());
                let iid = String::from_utf16_lossy(&id_buf[..end]).to_ascii_uppercase();
                let is_bt_dev = iid.starts_with("BTHENUM\\DEV_")
                    || iid.starts_with("BTHLE\\DEV_")
                    || iid.starts_with("BTHENUM\\{0000111E")
                    || iid.starts_with("BTHLEDEVICE\\");
                if !is_bt_dev {
                    continue;
                }
                let Some(mac) = parse_bt_mac_from_instance_id(&iid) else {
                    continue;
                };
                let mut ptype = DEVPROPTYPE(0);
                let mut req = 0u32;
                batt_buf[0] = 0;
                let dev_batt = if SetupDiGetDevicePropertyW(
                    hdev,
                    &did,
                    &key_batt,
                    &mut ptype,
                    Some(&mut batt_buf[..1]),
                    Some(&mut req),
                    0,
                )
                .is_ok()
                    && req >= 1
                    && batt_buf[0] <= 100
                {
                    Some(batt_buf[0])
                } else {
                    None
                };
                if iid.starts_with("BTHENUM\\{") || iid.starts_with("BTHLEDEVICE\\") {
                    // Hands-Free / Battery Service child node — attach its battery % to parent device!
                    if let (Some(bp), Some(existing)) = (dev_batt, by_addr.get_mut(&mac)) {
                        existing.battery_pct = Some(bp);
                    }
                    continue;
                }
                flag_buf[0] = 0;
                let is_conn = SetupDiGetDevicePropertyW(
                    hdev,
                    &did,
                    &key_conn,
                    &mut ptype,
                    Some(&mut flag_buf[..1]),
                    Some(&mut req),
                    0,
                )
                .is_ok()
                    && flag_buf[0] != 0;
                let mut dev_name = String::new();
                if SetupDiGetDevicePropertyW(
                    hdev,
                    &did,
                    &key_name,
                    &mut ptype,
                    Some(&mut name_buf),
                    Some(&mut req),
                    0,
                )
                .is_ok()
                    && req >= 2
                {
                    let u16_len = (req as usize / 2).min(name_buf.len() / 2);
                    let slice =
                        std::slice::from_raw_parts(name_buf.as_ptr() as *const u16, u16_len);
                    dev_name = String::from_utf16_lossy(slice)
                        .trim_end_matches('\0')
                        .trim()
                        .to_string();
                }
                if let Some(existing) = by_addr.get_mut(&mac) {
                    if is_conn {
                        existing.connected = true;
                    }
                    if let Some(bp) = dev_batt {
                        existing.battery_pct = Some(bp);
                    }
                    if existing.name.is_empty() && !dev_name.is_empty() {
                        existing.name = dev_name;
                    }
                } else if !dev_name.is_empty() {
                    let lo = dev_name.to_ascii_lowercase();
                    if let Some(&prev_mac) = by_name.get(&lo) {
                        if let Some(existing) = by_addr.get_mut(&prev_mac) {
                            if is_conn {
                                existing.connected = true;
                            }
                            if let Some(bp) = dev_batt {
                                existing.battery_pct = Some(bp);
                            }
                        }
                    } else {
                        let kind = classify_bt_device_kind(0, &dev_name);
                        by_name.insert(lo, mac);
                        by_addr.insert(
                            mac,
                            BtDeviceItem {
                                name: dev_name,
                                address: mac,
                                connected: is_conn,
                                kind,
                                battery_pct: dev_batt,
                            },
                        );
                    }
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(hdev);
        }
    }

    let mut out: Vec<BtDeviceItem> = by_addr.into_values().collect();
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| (b.kind == BtDeviceKind::Audio).cmp(&(a.kind == BtDeviceKind::Audio)))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out.truncate(16);
    out
}

// Microsoft ksmedia.h KSPROPSETID_BtAudio property IDs:
//   KSPROPERTY_ONESHOT_RECONNECT  = 0
//   KSPROPERTY_ONESHOT_DISCONNECT = 1
const BT_AUDIO_KSPROP_RECONNECT: u32 = 0;
const BT_AUDIO_KSPROP_DISCONNECT: u32 = 1;

fn bt_endpoint_matches_device(candidate: &str, name_lo: &str, mac_hex: &str) -> bool {
    let slo = candidate.trim().to_ascii_lowercase();
    if slo.is_empty() {
        return false;
    }
    if !mac_hex.is_empty() {
        let stripped: String = slo
            .chars()
            .filter(|c| c.is_ascii_hexdigit())
            .collect();
        if slo.contains(mac_hex) || stripped.contains(mac_hex) {
            return true;
        }
    }
    if !name_lo.is_empty()
        && (slo.contains(name_lo) || (slo.len() >= 4 && name_lo.contains(&slo)))
    {
        return true;
    }
    false
}

/// Connects or disconnects a paired Bluetooth device natively using Windows' exact internal
/// `KSPROPSETID_BtAudio` kernel streaming property (for A2DP/HFP headsets, earbuds, speakers)
/// with `IOCTL_BTH_DISCONNECT_DEVICE` / `BluetoothSetServiceState` fallback for non-audio devices.
fn toggle_bt_device_native(name: &str, address: u64, connect: bool) -> bool {
    const KSPROPSETID_BT_AUDIO: GUID =
        GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
    const KSPROPERTY_TYPE_GET: u32 = 1;
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;
    const DEVICE_STATEMASK_ALL_BITS: u32 = 0x0000_000F;
    const PKEY_DEVICE_DEVICE_DESC: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 2,
    };
    const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    const PKEY_DEVICE_IFACE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822),
        pid: 2,
    };

    let name_lo = name.trim().to_ascii_lowercase();
    let mac_hex = if address != 0 {
        format!("{:012x}", address)
    } else {
        String::new()
    };

    let prop_id = if connect {
        BT_AUDIO_KSPROP_RECONNECT
    } else {
        BT_AUDIO_KSPROP_DISCONNECT
    };
    let prop = KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 {
                Set: KSPROPSETID_BT_AUDIO,
                Id: prop_id,
                Flags: KSPROPERTY_TYPE_GET,
            },
        },
    };

    let send_ks = |ks: &IKsControl| -> bool {
        let mut returned = 0u32;
        unsafe {
            ks.KsProperty(
                &prop,
                size_of::<KSIDENTIFIER>() as u32,
                null_mut(),
                0,
                &mut returned,
            )
            .is_ok()
        }
    };

    let mut ks_sent = false;
    unsafe {
        let init_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            for flow in [eRender, eCapture] {
                let Ok(col) = enumerator.EnumAudioEndpoints(
                    flow,
                    DEVICE_STATE(
                        DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATEMASK_ALL_BITS,
                    ),
                ) else {
                    continue;
                };
                let count = col.GetCount().unwrap_or(0);
                for idx in 0..count {
                    let Ok(dev) = col.Item(idx) else {
                        continue;
                    };
                    let mut matched = false;
                    if let Ok(ep_id_pw) = dev.GetId() {
                        if let Ok(s) = ep_id_pw.to_string() {
                            if bt_endpoint_matches_device(&s, "", &mac_hex) {
                                matched = true;
                            }
                        }
                        CoTaskMemFree(Some(ep_id_pw.0 as *const c_void));
                    }
                    if !matched {
                        if let Ok(store) = dev.OpenPropertyStore(STGM_READ) {
                            for key in [
                                PKEY_DEVICE_FRIENDLY_NAME,
                                PKEY_DEVICE_IFACE_FRIENDLY_NAME,
                                PKEY_DEVICE_DEVICE_DESC,
                            ] {
                                if let Ok(mut pv) = store.GetValue(&key) {
                                    if let Ok(pw) = PropVariantToStringAlloc(&pv) {
                                        if let Ok(s) = pw.to_string() {
                                            if bt_endpoint_matches_device(&s, &name_lo, &mac_hex) {
                                                matched = true;
                                            }
                                        }
                                        CoTaskMemFree(Some(pw.0 as *const c_void));
                                    }
                                    let _ = PropVariantClear(&mut pv);
                                }
                                if matched {
                                    break;
                                }
                            }
                        }
                    }
                    let mut sent_this_ep = false;
                    if let Ok(topo) = dev.Activate::<IDeviceTopology>(CLSCTX_ALL, None) {
                        let c_cnt = topo.GetConnectorCount().unwrap_or(0);
                        for ci in 0..c_cnt {
                            let Ok(conn) = topo.GetConnector(ci) else {
                                continue;
                            };
                            let Ok(peer) = conn.GetConnectedTo() else {
                                continue;
                            };
                            let Ok(peer_id_pw) = peer.GetDeviceIdConnectedTo() else {
                                continue;
                            };
                            let mut peer_matched = matched;
                            if !peer_matched {
                                if let Ok(pid_str) = peer_id_pw.to_string() {
                                    if bt_endpoint_matches_device(&pid_str, &name_lo, &mac_hex) {
                                        peer_matched = true;
                                    }
                                }
                            }
                            if let Ok(hw_dev) = enumerator.GetDevice(PCWSTR(peer_id_pw.0)) {
                                if !peer_matched {
                                    if let Ok(hw_store) = hw_dev.OpenPropertyStore(STGM_READ) {
                                        for key in [
                                            PKEY_DEVICE_FRIENDLY_NAME,
                                            PKEY_DEVICE_IFACE_FRIENDLY_NAME,
                                            PKEY_DEVICE_DEVICE_DESC,
                                        ] {
                                            if let Ok(mut pv) = hw_store.GetValue(&key) {
                                                if let Ok(pw) = PropVariantToStringAlloc(&pv) {
                                                    if let Ok(s) = pw.to_string() {
                                                        if bt_endpoint_matches_device(
                                                            &s, &name_lo, &mac_hex,
                                                        ) {
                                                            peer_matched = true;
                                                        }
                                                    }
                                                    CoTaskMemFree(Some(pw.0 as *const c_void));
                                                }
                                                let _ = PropVariantClear(&mut pv);
                                            }
                                            if peer_matched {
                                                break;
                                            }
                                        }
                                    }
                                }
                                if peer_matched {
                                    if let Ok(ks) = hw_dev.Activate::<IKsControl>(CLSCTX_ALL, None)
                                    {
                                        if send_ks(&ks) {
                                            ks_sent = true;
                                            sent_this_ep = true;
                                        }
                                    }
                                }
                            }
                            CoTaskMemFree(Some(peer_id_pw.0 as *const c_void));
                        }
                    }
                    if matched && !sent_this_ep {
                        if let Ok(ks) = dev.Activate::<IKsControl>(CLSCTX_ALL, None) {
                            if send_ks(&ks) {
                                ks_sent = true;
                            }
                        }
                    }
                }
            }
        }
        if init_ok {
            CoUninitialize();
        }
    }

    if ks_sent {
        return true;
    }

    // Fallback for Classic non-audio devices (mouse, keyboard, phone, controller)
    if address == 0 {
        return false;
    }
    unsafe {
        let fp = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut hradio = windows::Win32::Foundation::HANDLE::default();
        if let Ok(hfind) = BluetoothFindFirstRadio(&fp, &mut hradio) {
            let _ = BluetoothFindRadioClose(hfind);
            if !hradio.0.is_null() {
                let ok = if !connect {
                    let mut addr_val = address;
                    let mut bytes = 0u32;
                    DeviceIoControl(
                        hradio,
                        IOCTL_BTH_DISCONNECT_DEVICE,
                        Some(&mut addr_val as *mut u64 as *const c_void),
                        size_of::<u64>() as u32,
                        None,
                        0,
                        Some(&mut bytes),
                        None,
                    )
                    .is_ok()
                } else {
                    let bdi = BLUETOOTH_DEVICE_INFO {
                        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                        Address: BLUETOOTH_ADDRESS {
                            Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: address },
                        },
                        ..Default::default()
                    };
                    const AUDIO_SINK_GUID: GUID =
                        GUID::from_u128(0x0000110b_0000_1000_8000_00805f9b34fb);
                    const HANDSFREE_GUID: GUID =
                        GUID::from_u128(0x0000111e_0000_1000_8000_00805f9b34fb);
                    const HID_GUID: GUID =
                        GUID::from_u128(0x00001124_0000_1000_8000_00805f9b34fb);
                    let mut any = false;
                    for svc in [AUDIO_SINK_GUID, HANDSFREE_GUID, HID_GUID] {
                        if BluetoothSetServiceState(
                            Some(hradio),
                            &bdi,
                            &svc,
                            BLUETOOTH_SERVICE_ENABLE,
                        ) == 0
                        {
                            any = true;
                        }
                    }
                    any
                };
                let _ = CloseHandle(hradio);
                return ok;
            }
        }
    }
    false
}

fn read_project_topology() -> ProjectTopology {
    unsafe {
        let mut path_cnt = 0u32;
        let mut mode_cnt = 0u32;
        if GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut path_cnt, &mut mode_cnt).0 == 0
            && path_cnt > 0
        {
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_cnt as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_cnt.max(1) as usize];
            let mut topo = DISPLAYCONFIG_TOPOLOGY_ID(0);
            if QueryDisplayConfig(
                QDC_DATABASE_CURRENT,
                &mut path_cnt,
                paths.as_mut_ptr(),
                &mut mode_cnt,
                modes.as_mut_ptr(),
                Some(&mut topo),
            )
            .0 == 0
            {
                return match topo {
                    DISPLAYCONFIG_TOPOLOGY_CLONE => ProjectTopology::Duplicate,
                    DISPLAYCONFIG_TOPOLOGY_EXTEND => ProjectTopology::Extend,
                    DISPLAYCONFIG_TOPOLOGY_EXTERNAL => ProjectTopology::SecondOnly,
                    DISPLAYCONFIG_TOPOLOGY_INTERNAL => ProjectTopology::PcOnly,
                    _ => {
                        if GetSystemMetrics(SM_CMONITORS) > 1 {
                            ProjectTopology::Extend
                        } else {
                            ProjectTopology::PcOnly
                        }
                    }
                };
            }
        }
        if GetSystemMetrics(SM_CMONITORS) > 1 {
            ProjectTopology::Extend
        } else {
            ProjectTopology::PcOnly
        }
    }
}

fn set_project_topology(topo: ProjectTopology) -> bool {
    let (flag, arg) = match topo {
        ProjectTopology::PcOnly => (SDC_TOPOLOGY_INTERNAL, w!("/internal")),
        ProjectTopology::Duplicate => (SDC_TOPOLOGY_CLONE, w!("/clone")),
        ProjectTopology::Extend => (SDC_TOPOLOGY_EXTEND, w!("/extend")),
        ProjectTopology::SecondOnly => (SDC_TOPOLOGY_EXTERNAL, w!("/external")),
    };
    unsafe {
        if SetDisplayConfig(None, None, SDC_APPLY | flag) == 0 {
            return true;
        }
        // Fallback: DisplaySwitch.exe with direct switch flag (applies directly without opening sidebar!)
        let res = ShellExecuteW(
            None,
            w!("open"),
            w!("DisplaySwitch.exe"),
            arg,
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
        );
        res.0 as isize > 32
    }
}

// =========================================================================
// Direct SystemSettings COM Engine (Night Light / Nearby / Airplane / Saver / Hotspot)
// =========================================================================
fn with_system_setting_bool<R, F>(dll_name: &str, setting_id: &str, f: F) -> Option<R>
where
    F: FnOnce(*mut c_void, *mut c_void, &dyn Fn() -> Option<bool>) -> Option<R>,
{
    type GetSettingFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type DsGetValFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

    unsafe {
        let dll_w = to_wide(dll_name);
        let Ok(hmod) = LoadLibraryW(PCWSTR(dll_w.as_ptr())) else {
            return None;
        };
        let Some(p_fn) = GetProcAddress(hmod, PCSTR(b"GetSetting\0".as_ptr())) else {
            return None;
        };
        let get_setting: GetSettingFn = std::mem::transmute(p_fn);

        let h_sid = HSTRING::from(setting_id);
        let raw_sid = std::ptr::read((&h_sid) as *const HSTRING as *const *mut c_void);
        let mut p_obj: *mut c_void = null_mut();
        let hr = get_setting(raw_sid, &mut p_obj);
        drop(h_sid);
        if hr.is_err() || p_obj.is_null() {
            return None;
        }

        // IID IDataSetting = 40c037cc-d8bf-489e-8697-d66baa3221bf
        let obj_unk = windows::core::IUnknown::from_raw(p_obj);
        let iid_ds = GUID::from_u128(0x40c037cc_d8bf_489e_8697_d66baa3221bf);
        let mut p_ds: *mut c_void = null_mut();
        if obj_unk.query(&iid_ds, &mut p_ds).is_err() || p_ds.is_null() {
            return None;
        }
        let ds_unk = windows::core::IUnknown::from_raw(p_ds);

        let h_val = HSTRING::from("Value");
        let raw_val = std::ptr::read((&h_val) as *const HSTRING as *const *mut c_void);
        let read_cur = || -> Option<bool> {
            let vt = *(p_ds as *const *const usize);
            let get_val: DsGetValFn = std::mem::transmute(*vt.add(13));
            let mut p_prop: *mut c_void = null_mut();
            if get_val(p_ds, raw_val, &mut p_prop).is_err() || p_prop.is_null() {
                return None;
            }
            let prop_unk = windows::core::IUnknown::from_raw(p_prop);
            let pv: IPropertyValue = prop_unk.cast().ok()?;
            match pv.Type().ok()? {
                PropertyType::Boolean => pv.GetBoolean().ok(),
                PropertyType::Int32 => Some(pv.GetInt32().unwrap_or(0) != 0),
                _ => None,
            }
        };

        let out = f(p_ds, raw_val, &read_cur);
        drop(ds_unk);
        drop(h_val);
        out
    }
}

fn try_get_system_setting_bool(dll_name: &str, setting_id: &str) -> Option<bool> {
    with_system_setting_bool(dll_name, setting_id, |_, _, read_cur| read_cur())
}

fn try_toggle_system_setting_bool(
    dll_name: &str,
    setting_id: &str,
    init_delay_ms: u64,
    commit_delay_ms: u64,
) -> bool {
    type DsSetValFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;

    with_system_setting_bool(dll_name, setting_id, |p_ds, raw_val, read_cur| unsafe {
        let mut cur_val = read_cur()?;
        if init_delay_ms > 0 {
            thread::sleep(Duration::from_millis(init_delay_ms));
            if let Some(refreshed) = read_cur() {
                cur_val = refreshed;
            }
        }
        if let Ok(new_pv) = PropertyValue::CreateBoolean(!cur_val) {
            let vt = *(p_ds as *const *const usize);
            let set_val: DsSetValFn = std::mem::transmute(*vt.add(14));
            if set_val(p_ds, raw_val, new_pv.as_raw()).is_ok() {
                if commit_delay_ms > 0 {
                    thread::sleep(Duration::from_millis(commit_delay_ms));
                }
                return Some(true);
            }
        }
        None
    })
    .unwrap_or(false)
}

// =========================================================================
// 12-Band Hann-Windowed 1024-pt WASAPI Loopback Spectrum Analyzer
// (with Fast Device-Switch Detection, Pink-Noise Tilt & AGC)
// =========================================================================
pub(crate) const WASAPI_FFT_LEN: usize = 1024;
pub(crate) const WASAPI_BAND_FREQS: [f32; 12] = [
    55.0, 95.0, 160.0, 270.0, 450.0, 750.0, 1250.0, 2100.0, 3500.0, 5800.0, 9000.0, 13000.0,
];

fn build_hann_window() -> [f32; WASAPI_FFT_LEN] {
    let mut win = [0.0f32; WASAPI_FFT_LEN];
    let denom = (WASAPI_FFT_LEN - 1) as f32;
    for (i, slot) in win.iter_mut().enumerate() {
        *slot = 0.5 * (1.0 - (TAU * i as f32 / denom).cos());
    }
    win
}

fn build_goertzel_coeffs(sample_rate: f32) -> [f32; 12] {
    let sr = sample_rate.max(8000.0);
    let mut coeffs = [0.0f32; 12];
    for (bi, &freq) in WASAPI_BAND_FREQS.iter().enumerate() {
        let clamped_f = freq.min(sr * 0.48);
        let omega = TAU * clamped_f / sr;
        coeffs[bi] = 2.0 * omega.cos();
    }
    coeffs
}

/// Smooth, strictly monotonic perceptual loudness curve derived from master endpoint volume.
/// Guarantees 0% volume or Muted always maps to exact `0.0`, while 1%..100% increases smoothly.
pub(crate) fn volume_visualizer_scale(vol_scalar: f32, muted: bool) -> f32 {
    if muted || !vol_scalar.is_finite() || vol_scalar <= 0.005 {
        return 0.0;
    }
    vol_scalar.clamp(0.0, 1.0).powf(0.55)
}

/// Computes 12 perceptually balanced, Hann-windowed Goertzel spectrum bands from a 1024-sample ring.
pub(crate) fn compute_hann_goertzel_bands(
    ring: &[f32; WASAPI_FFT_LEN],
    ring_pos: usize,
    hann: &[f32; WASAPI_FFT_LEN],
    coeffs: &[f32; 12],
    agc_ref: f32,
) -> [f32; 12] {
    let gain = (0.58 / agc_ref.max(0.08)).clamp(0.90, 5.5);
    let mut windowed = [0.0f32; WASAPI_FFT_LEN];
    let mut peak = 0.0f32;
    for i in 0..WASAPI_FFT_LEN {
        let s = (ring[(ring_pos + i) & (WASAPI_FFT_LEN - 1)] * gain).clamp(-1.4, 1.4);
        peak = peak.max(s.abs());
        windowed[i] = s * hann[i];
    }
    if peak < 0.0015 {
        return [0.0; 12];
    }
    let mut out = [0.0f32; 12];
    let inv_norm = 2.0 / (WASAPI_FFT_LEN as f32 * 0.5); // compensate 0.5 Hann coherent gain
    for (bi, &coeff) in coeffs.iter().enumerate() {
        let mut q1 = 0.0f32;
        let mut q2 = 0.0f32;
        for &s in &windowed {
            let q0 = coeff * q1 - q2 + s;
            q2 = q1;
            q1 = q0;
        }
        let mag = (q1 * q1 + q2 * q2 - q1 * q2 * coeff).max(0.0).sqrt() * inv_norm;
        // Compensate 1/f pink-noise rolloff so mid/treble instruments dance alongside kick bass
        let p = bi as f32 / 11.0;
        let tilt = 0.80 + p.powf(1.25) * 1.95;
        let level = (mag * tilt * 2.15).clamp(0.0, 1.25);
        out[bi] = if level < 0.022 {
            0.0
        } else {
            ((level - 0.022) / 0.98).powf(0.74).clamp(0.0, 1.0)
        };
    }
    out
}

/// Computes volume-aware spectrum bands so 0%/Muted is strictly flat (`0.0`) and 1%..100% scales monotonically.
pub(crate) fn compute_volume_scaled_bands(
    ring: &[f32; WASAPI_FFT_LEN],
    ring_pos: usize,
    hann: &[f32; WASAPI_FFT_LEN],
    coeffs: &[f32; 12],
    agc_ref: f32,
    vol_scalar: f32,
    muted: bool,
) -> [f32; 12] {
    let vol_scale = volume_visualizer_scale(vol_scalar, muted);
    if vol_scale <= 0.0 {
        return [0.0; 12];
    }
    let mut bands = compute_hann_goertzel_bands(ring, ring_pos, hann, coeffs, agc_ref);
    for b in &mut bands {
        *b = (*b * vol_scale).clamp(0.0, 1.0);
    }
    bands
}

unsafe fn query_endpoint_id(device: &windows::Win32::Media::Audio::IMMDevice) -> Option<String> {
    let pw = device.GetId().ok()?;
    if pw.0.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *pw.0.add(len) != 0 && len < 512 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len));
    CoTaskMemFree(Some(pw.0 as *const c_void));
    Some(s)
}

fn run_wasapi_loopback_worker(
    shared: Arc<Mutex<SharedState>>,
    stop: Arc<AtomicBool>,
    stop_wake: Arc<(Mutex<bool>, Condvar)>,
    viz_frame_ms: Arc<AtomicU32>,
    viz_needed: Arc<AtomicBool>,
    hwnd_raw: isize,
    notify_msg: u32,
) {
    defer_on_fresh_boot(&stop);
    if stop.load(Ordering::Relaxed) {
        return;
    }
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let hann = build_hann_window();
    let mut smooth = [0.0f32; 12];
    let mut agc_ref = 0.14f32;
    let mut synth_phase = 0.0f32;

    unsafe {
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(
            &MMDeviceEnumerator,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            CoUninitialize();
            return;
        };

        while !stop.load(Ordering::Relaxed) {
            let device_opt = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
                .ok();
            let Some(device) = device_opt else {
                if !sleep_or_stop(&stop_wake, Duration::from_millis(500)) {
                    break;
                }
                continue;
            };
            let active_dev_id = query_endpoint_id(&device);

            let meter_opt = device
                .Activate::<IAudioMeterInformation>(CLSCTX_INPROC_SERVER, None)
                .ok();
            let vol_ep_opt = device
                .Activate::<IAudioEndpointVolume>(CLSCTX_INPROC_SERVER, None)
                .ok();

            let Ok(client) = device.Activate::<IAudioClient>(CLSCTX_INPROC_SERVER, None) else {
                if !sleep_or_stop(&stop_wake, Duration::from_millis(500)) {
                    break;
                }
                continue;
            };
            let Ok(fmt_ptr) = client.GetMixFormat() else {
                if !sleep_or_stop(&stop_wake, Duration::from_millis(500)) {
                    break;
                }
                continue;
            };

            let sample_rate = (*fmt_ptr).nSamplesPerSec.max(8000) as f32;
            let channels = (*fmt_ptr).nChannels.max(1) as usize;
            let bits = (*fmt_ptr).wBitsPerSample;
            let block_align = (*fmt_ptr).nBlockAlign.max(1) as usize;
            let fmt_tag = (*fmt_ptr).wFormatTag;
            let is_float = fmt_tag == 3
                || (fmt_tag == 0xFFFE
                    && std::ptr::addr_of!((*fmt_ptr.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat)
                        .read_unaligned()
                        == GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71));

            // Use a 100ms loopback buffer so variable FPS wakes never overflow or drop packets
            let init_ok = client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    1_000_000,
                    0,
                    fmt_ptr,
                    None,
                )
                .is_ok();
            CoTaskMemFree(Some(fmt_ptr as *const c_void));
            if !init_ok {
                if !sleep_or_stop(&stop_wake, Duration::from_millis(500)) {
                    break;
                }
                continue;
            }
            let Ok(capture) = client.GetService::<IAudioCaptureClient>() else {
                if !sleep_or_stop(&stop_wake, Duration::from_millis(500)) {
                    break;
                }
                continue;
            };
            if client.Start().is_err() {
                if !sleep_or_stop(&stop_wake, Duration::from_millis(500)) {
                    break;
                }
                continue;
            }

            let coeffs = build_goertzel_coeffs(sample_rate);
            let mut ring = [0.0f32; WASAPI_FFT_LEN];
            let mut ring_pos = 0usize;

            let mut silent_ticks = 0u32;
            let mut stream_started = true;
            let mut written_zero = true;

            while !stop.load(Ordering::Relaxed) {
                if !viz_needed.load(Ordering::Relaxed) {
                    if stream_started {
                        let _ = client.Stop();
                        stream_started = false;
                    }
                    if !written_zero {
                        smooth = [0.0; 12];
                        if let Ok(mut g) = shared.lock() {
                            g.bands = smooth;
                        }
                        written_zero = true;
                    }
                    if !sleep_or_stop(&stop_wake, Duration::from_millis(220)) {
                        break;
                    }
                    continue;
                }
                if !stream_started {
                    if client.Start().is_err() {
                        break;
                    }
                    stream_started = true;
                    silent_ticks = 0;
                    ring = [0.0; WASAPI_FFT_LEN];
                    ring_pos = 0;
                }
                let mut peak = 0.0f32;
                let mut pkt_err = false;
                loop {
                    match capture.GetNextPacketSize() {
                        Ok(0) => break,
                        Ok(_) => {
                            let mut data_ptr = null_mut();
                            let mut frames = 0u32;
                            let mut flags = 0u32;
                            if capture
                                .GetBuffer(&mut data_ptr, &mut frames, &mut flags, None, None)
                                .is_ok()
                            {
                                let silent_flag = (flags & 0x2) != 0;
                                if silent_flag || data_ptr.is_null() || frames == 0 || channels == 0 {
                                    for _ in 0..frames {
                                        ring[ring_pos] = 0.0;
                                        ring_pos = (ring_pos + 1) & (WASAPI_FFT_LEN - 1);
                                    }
                                } else if is_float && bits == 32 {
                                    let total_bytes = (frames as usize)
                                        .saturating_mul(channels)
                                        .saturating_mul(4);
                                    let bytes = std::slice::from_raw_parts(
                                        data_ptr as *const u8,
                                        total_bytes,
                                    );
                                    for f in 0..frames as usize {
                                        let mut sum = 0.0f32;
                                        for c in 0..channels {
                                            let off = (f * channels + c) * 4;
                                            let sample = f32::from_le_bytes([
                                                bytes[off],
                                                bytes[off + 1],
                                                bytes[off + 2],
                                                bytes[off + 3],
                                            ]);
                                            if sample.is_finite() {
                                                sum += sample;
                                            }
                                        }
                                        let mono = sum / (channels as f32);
                                        peak = peak.max(mono.abs());
                                        ring[ring_pos] = mono;
                                        ring_pos = (ring_pos + 1) & (WASAPI_FFT_LEN - 1);
                                    }
                                } else if bits == 16 {
                                    let total_bytes = (frames as usize)
                                        .saturating_mul(channels)
                                        .saturating_mul(2);
                                    let bytes = std::slice::from_raw_parts(
                                        data_ptr as *const u8,
                                        total_bytes,
                                    );
                                    for f in 0..frames as usize {
                                        let mut sum = 0.0f32;
                                        for c in 0..channels {
                                            let off = (f * channels + c) * 2;
                                            let sample = i16::from_le_bytes([
                                                bytes[off],
                                                bytes[off + 1],
                                            ]);
                                            sum += sample as f32 / 32768.0;
                                        }
                                        let mono = sum / (channels as f32);
                                        peak = peak.max(mono.abs());
                                        ring[ring_pos] = mono;
                                        ring_pos = (ring_pos + 1) & (WASAPI_FFT_LEN - 1);
                                    }
                                } else if bits == 32 && !is_float {
                                    let total_bytes = (frames as usize)
                                        .saturating_mul(channels)
                                        .saturating_mul(4);
                                    let bytes = std::slice::from_raw_parts(
                                        data_ptr as *const u8,
                                        total_bytes,
                                    );
                                    for f in 0..frames as usize {
                                        let mut sum = 0.0f32;
                                        for c in 0..channels {
                                            let off = (f * channels + c) * 4;
                                            let sample = i32::from_le_bytes([
                                                bytes[off],
                                                bytes[off + 1],
                                                bytes[off + 2],
                                                bytes[off + 3],
                                            ]);
                                            sum += (sample as f32) / 2147483648.0;
                                        }
                                        let mono = sum / (channels as f32);
                                        peak = peak.max(mono.abs());
                                        ring[ring_pos] = mono;
                                        ring_pos = (ring_pos + 1) & (WASAPI_FFT_LEN - 1);
                                    }
                                } else if bits == 24 && block_align >= channels * 3 {
                                    let bytes = std::slice::from_raw_parts(
                                        data_ptr as *const u8,
                                        frames as usize * block_align,
                                    );
                                    for f in 0..frames as usize {
                                        let base = f * block_align;
                                        let mut sum = 0.0f32;
                                        for c in 0..channels {
                                            let o = base + c * 3;
                                            let raw = ((bytes[o] as i32) << 8)
                                                | ((bytes[o + 1] as i32) << 16)
                                                | ((bytes[o + 2] as i8 as i32) << 24);
                                            sum += (raw as f32) / 2147483648.0;
                                        }
                                        let mono = sum / (channels as f32);
                                        peak = peak.max(mono.abs());
                                        ring[ring_pos] = mono;
                                        ring_pos = (ring_pos + 1) & (WASAPI_FFT_LEN - 1);
                                    }
                                }
                                let _ = capture.ReleaseBuffer(frames);
                            } else {
                                break;
                            }
                        }
                        Err(_) => {
                            pkt_err = true;
                            break;
                        }
                    }
                }

                if pkt_err {
                    break;
                }

                let (vol_scalar, vol_muted) = vol_ep_opt
                    .as_ref()
                    .and_then(|ep| {
                        let s = ep.GetMasterVolumeLevelScalar().ok()?;
                        let m = ep.GetMute().ok()?.as_bool();
                        Some((s.clamp(0.0, 1.0), m))
                    })
                    .unwrap_or((1.0, false));
                let vol_scale = volume_visualizer_scale(vol_scalar, vol_muted);

                if vol_scale <= 0.0 {
                    // Master volume is 0% or Muted: guarantee flat zero bars (never fall back to pre-volume endpoint meter!)
                    silent_ticks = silent_ticks.saturating_add(1);
                    agc_ref = agc_ref * 0.92 + 0.18 * 0.08;
                    for b in &mut smooth {
                        *b *= 0.62;
                        if *b < 0.004 {
                            *b = 0.0;
                        }
                    }
                } else if peak >= 0.00035 {
                    silent_ticks = 0;
                    if peak > agc_ref {
                        agc_ref = agc_ref * 0.62 + peak * 0.38;
                    } else {
                        agc_ref = (agc_ref * 0.985 + peak * 0.015).max(0.08);
                    }
                    let raw_bands = compute_volume_scaled_bands(
                        &ring,
                        ring_pos,
                        &hann,
                        &coeffs,
                        agc_ref,
                        vol_scalar,
                        vol_muted,
                    );
                    for bi in 0..12 {
                        let target = raw_bands[bi];
                        if target > smooth[bi] {
                            smooth[bi] = smooth[bi] * 0.24 + target * 0.76;
                        } else {
                            smooth[bi] = smooth[bi] * 0.70 + target * 0.30;
                        }
                    }
                } else {
                    // Only query COM endpoint peak meter when loopback buffer was silent AND volume > 0% & unmuted.
                    // When long-silent (>30 ticks), probe every other tick to cut idle COM RPCs in half.
                    let hw_meter_peak = if silent_ticks <= 30 || silent_ticks % 2 == 0 {
                        meter_opt
                            .as_ref()
                            .and_then(|m| m.GetPeakValue().ok())
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    if hw_meter_peak > 0.003 {
                        // Fallback scaled monotonically by master endpoint volume so low volume never spikes full-up
                        silent_ticks = 0;
                        synth_phase = (synth_phase + 0.22) % (TAU * 32.0);
                        let env = (hw_meter_peak * 2.0).max(0.0).powf(0.72).clamp(0.04, 1.0) * vol_scale;
                        for (bi, s) in smooth.iter_mut().enumerate() {
                            let p = bi as f32 / 11.0;
                            let w1 =
                                (synth_phase * (1.2 + p * 0.7) + bi as f32 * 0.85).sin() * 0.5 + 0.5;
                            let w2 = (synth_phase * 1.9 - bi as f32 * 1.3).cos() * 0.5 + 0.5;
                            let target =
                                (env * (0.28 + 0.72 * (w1 * 0.6 + w2 * 0.4))).clamp(0.0, 1.0);
                            *s = *s * 0.38 + target * 0.62;
                        }
                    } else {
                        silent_ticks = silent_ticks.saturating_add(1);
                        for b in &mut smooth {
                            *b *= 0.68;
                            if *b < 0.004 {
                                *b = 0.0;
                            }
                        }
                    }
                }

                let is_all_zero = smooth.iter().all(|&b| b == 0.0);
                let woke_from_silence = written_zero && !is_all_zero;
                if !(is_all_zero && written_zero) {
                    if let Ok(mut g) = shared.lock() {
                        g.bands = smooth;
                    }
                    written_zero = is_all_zero;
                    if woke_from_silence && hwnd_raw != 0 {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as *mut c_void)),
                            notify_msg,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }

                // Fast default audio output switch detection (e.g., speakers -> Bluetooth/USB DAC)
                if silent_ticks >= 16 && silent_ticks % 16 == 0 {
                    if let Ok(cur_dev) = enumerator
                        .GetDefaultAudioEndpoint(eRender, eMultimedia)
                        .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
                    {
                        let cur_id = query_endpoint_id(&cur_dev);
                        if cur_id != active_dev_id {
                            break;
                        }
                    }
                }

                let active_sleep_ms = viz_frame_ms.load(Ordering::Relaxed).clamp(8, 66) as u64;
                if !sleep_or_stop(
                    &stop_wake,
                    Duration::from_millis(if silent_ticks > 30 { 250 } else { active_sleep_ms }),
                ) {
                    break;
                }
            }

            if stream_started {
                let _ = client.Stop();
            }
        }
        CoUninitialize();
    }
}

// =========================================================================
// Native Rust UI Automation Quick Settings Flyout Helper (Accessibility / Bluetooth)
// =========================================================================
unsafe fn hwnd_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = GetClassNameW(hwnd, &mut buf);
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        String::new()
    }
}

unsafe fn collect_shell_host_pids() -> HashSet<u32> {
    let mut pids = HashSet::new();
    if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
        let mut pe = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let end = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let exe = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                if exe == "shellhost.exe" || exe == "shellexperiencehost.exe" {
                    pids.insert(pe.th32ProcessID);
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    pids
}

fn is_excluded_shell_cls(cls: &str) -> bool {
    matches!(
        cls.to_ascii_lowercase().as_str(),
        "shell_traywnd"
            | "shell_secondarytraywnd"
            | "progman"
            | "workerw"
            | "notifyiconoverflowwindow"
            | "topleveloverflowwindow"
            | "taskbarframe"
    )
}

unsafe fn push_hwnd_and_xaml_children(
    uia: &IUIAutomation,
    hwnd: HWND,
    seen: &mut HashSet<isize>,
    roots: &mut Vec<IUIAutomationElement>,
) {
    if hwnd.0.is_null() || !seen.insert(hwnd.0 as isize) {
        return;
    }
    if let Ok(el) = uia.ElementFromHandle(hwnd) {
        roots.push(el);
    }

    struct ChildCtx {
        children: Vec<HWND>,
    }
    unsafe extern "system" fn enum_child_cb(ch: HWND, lparam: LPARAM) -> BOOL {
        crate::diagnostics::guard_ffi(
            "system_media::enum_child_cb",
            || BOOL(1),
            || {
                if IsWindowVisible(ch).as_bool() {
                    let cls = hwnd_class_name(ch).to_ascii_lowercase();
                    if cls.contains("inputsite")
                        || cls.contains("corewindow")
                        || cls.contains("bridge")
                        || cls.contains("xaml")
                    {
                        let ctx = &mut *(lparam.0 as *mut ChildCtx);
                        ctx.children.push(ch);
                    }
                }
                BOOL(1)
            },
        )
    }

    let mut ctx = ChildCtx {
        children: Vec::new(),
    };
    let _ = EnumChildWindows(
        Some(hwnd),
        Some(enum_child_cb),
        LPARAM(&mut ctx as *mut _ as isize),
    );
    for ch in ctx.children {
        if seen.insert(ch.0 as isize) {
            if let Ok(cel) = uia.ElementFromHandle(ch) {
                roots.push(cel);
            }
        }
    }
}

unsafe fn find_qs_roots(uia: &IUIAutomation) -> Vec<IUIAutomationElement> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(cc) = FindWindowW(w!("ControlCenterWindow"), PCWSTR::null()) {
        if !cc.0.is_null() && IsWindowVisible(cc).as_bool() {
            push_hwnd_and_xaml_children(uia, cc, &mut seen, &mut roots);
        }
    }

    let host_pids = collect_shell_host_pids();
    struct TopCtx {
        pids: HashSet<u32>,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn enum_top_cb(hw: HWND, lparam: LPARAM) -> BOOL {
        crate::diagnostics::guard_ffi(
            "system_media::enum_top_cb",
            || BOOL(1),
            || {
                if !IsWindowVisible(hw).as_bool() {
                    return BOOL(1);
                }
                let cls = hwnd_class_name(hw);
                if is_excluded_shell_cls(&cls) {
                    return BOOL(1);
                }
                let ctx = &mut *(lparam.0 as *mut TopCtx);
                if cls.eq_ignore_ascii_case("ControlCenterWindow") {
                    ctx.found.push(hw);
                    return BOOL(1);
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hw, Some(&mut pid));
                if ctx.pids.contains(&pid) {
                    ctx.found.push(hw);
                }
                BOOL(1)
            },
        )
    }

    let mut top_ctx = TopCtx {
        pids: host_pids,
        found: Vec::new(),
    };
    let _ = EnumWindows(
        Some(enum_top_cb),
        LPARAM(&mut top_ctx as *mut _ as isize),
    );
    for hw in top_ctx.found {
        push_hwnd_and_xaml_children(uia, hw, &mut seen, &mut roots);
    }
    roots
}

unsafe fn element_has_pattern(el: &IUIAutomationElement, require_invoke_only: bool) -> bool {
    let has_tog = el.GetCurrentPattern(UIA_TogglePatternId).is_ok();
    let has_inv = el.GetCurrentPattern(UIA_InvokePatternId).is_ok();
    if require_invoke_only {
        has_inv && !has_tog
    } else {
        has_tog || has_inv
    }
}

unsafe fn resolve_qs_pattern_element(
    uia: &IUIAutomation,
    el: &IUIAutomationElement,
    require_invoke_only: bool,
) -> Option<IUIAutomationElement> {
    if let Ok(walker) = uia.ControlViewWalker() {
        let mut cur = Some(el.clone());
        for _ in 0..4 {
            let Some(c) = cur else {
                break;
            };
            if element_has_pattern(&c, require_invoke_only) {
                return Some(c);
            }
            cur = walker.GetParentElement(&c).ok();
        }
    } else if element_has_pattern(el, require_invoke_only) {
        return Some(el.clone());
    }

    if let Ok(true_cond) = uia.CreateTrueCondition() {
        if let Ok(sub) = el.FindAll(TreeScope_Descendants, &true_cond) {
            let cnt = sub.Length().unwrap_or(0);
            for i in 0..cnt {
                if let Ok(ch) = sub.GetElement(i) {
                    if element_has_pattern(&ch, require_invoke_only) {
                        return Some(ch);
                    }
                }
            }
        }
    }
    None
}

unsafe fn search_qs_target(
    uia: &IUIAutomation,
    roots: &[IUIAutomationElement],
    candidates: &[&str],
    require_invoke_only: bool,
) -> (Option<IUIAutomationElement>, Option<IUIAutomationElement>) {
    let Ok(true_cond) = uia.CreateTrueCondition() else {
        return (None, None);
    };
    let mut rect_fallback: Option<IUIAutomationElement> = None;

    for root in roots {
        let Ok(all) = root.FindAll(TreeScope_Descendants, &true_cond) else {
            continue;
        };
        let cnt = all.Length().unwrap_or(0);
        if cnt == 0 {
            continue;
        }
        for &cand in candidates {
            let cand_l = cand.to_ascii_lowercase();
            for i in 0..cnt {
                let Ok(el) = all.GetElement(i) else {
                    continue;
                };
                let name = el
                    .CurrentName()
                    .map(|b| b.to_string().to_ascii_lowercase())
                    .unwrap_or_default();
                let aid = el
                    .CurrentAutomationId()
                    .map(|b| b.to_string().to_ascii_lowercase())
                    .unwrap_or_default();
                if name.is_empty() && aid.is_empty() {
                    continue;
                }
                if name.contains(&cand_l) || aid.contains(&cand_l) {
                    if let Some(resolved) =
                        resolve_qs_pattern_element(uia, &el, require_invoke_only)
                    {
                        return (Some(resolved), rect_fallback);
                    }
                    if rect_fallback.is_none() {
                        if let Ok(r) = el.CurrentBoundingRectangle() {
                            let w = r.right - r.left;
                            let h = r.bottom - r.top;
                            if w > 10 && h > 10 && w < 420 {
                                rect_fallback = Some(el);
                            }
                        }
                    }
                }
            }
        }
    }
    (None, rect_fallback)
}

fn invoke_quick_settings_tile(candidates: &[&str], require_invoke_only: bool) -> bool {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let res = (|| -> Option<bool> {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
            let mut roots = find_qs_roots(&uia);
            let mut has_target_already = false;
            if !roots.is_empty() {
                let (t0, rf0) = search_qs_target(&uia, &roots, candidates, require_invoke_only);
                if t0.is_some() || rf0.is_some() {
                    has_target_already = true;
                } else {
                    // If Quick Settings is currently open on another L2 subpage (e.g. Wi-Fi list),
                    // click its Back button to return to the Quick Settings home grid first.
                    let (back_btn, _) = search_qs_target(&uia, &roots, &["L2Page_BackButton"], true);
                    if let Some(btn) = back_btn {
                        if let Ok(unk) = btn.GetCurrentPattern(UIA_InvokePatternId) {
                            if let Ok(inv) = unk.cast::<IUIAutomationInvokePattern>() {
                                if inv.Invoke().is_ok() {
                                    thread::sleep(Duration::from_millis(180));
                                    roots = find_qs_roots(&uia);
                                    has_target_already = !roots.is_empty();
                                }
                            }
                        }
                    }
                }
            }
            if roots.is_empty() || !has_target_already {
                let cc_vis = FindWindowW(w!("ControlCenterWindow"), PCWSTR::null())
                    .map(|hw| !hw.0.is_null() && IsWindowVisible(hw).as_bool())
                    .unwrap_or(false);
                if !cc_vis {
                    open_uri("ms-controlcenter:");
                    for i in 0..42 {
                        thread::sleep(Duration::from_millis(30));
                        roots = find_qs_roots(&uia);
                        if !roots.is_empty() {
                            let (t, rf) =
                                search_qs_target(&uia, &roots, candidates, require_invoke_only);
                            if t.is_some() || rf.is_some() {
                                break;
                            }
                        }
                        if i == 8 && roots.is_empty() {
                            send_win_chord_ext(0x41); // Win+A fallback
                        }
                    }
                }
            }
            if roots.is_empty() {
                return Some(false);
            }

            let mut target: Option<IUIAutomationElement> = None;
            let mut rect_fb: Option<IUIAutomationElement> = None;
            for _ in 0..14 {
                roots = find_qs_roots(&uia);
                let (t, rf) = search_qs_target(&uia, &roots, candidates, require_invoke_only);
                if t.is_some() {
                    target = t;
                    rect_fb = rf;
                    break;
                }
                if rect_fb.is_none() {
                    rect_fb = rf;
                }
                thread::sleep(Duration::from_millis(30));
            }

            // If not on Page 1, try clicking Next page / Page 2
            if target.is_none() && rect_fb.is_none() {
                let (next_btn, _) =
                    search_qs_target(&uia, &roots, &["Next page", "Page 2"], true);
                if let Some(btn) = next_btn {
                    if let Ok(unk) = btn.GetCurrentPattern(UIA_InvokePatternId) {
                        if let Ok(inv) = unk.cast::<IUIAutomationInvokePattern>() {
                            if inv.Invoke().is_ok() {
                                thread::sleep(Duration::from_millis(160));
                                roots = find_qs_roots(&uia);
                                let (t, rf) = search_qs_target(
                                    &uia,
                                    &roots,
                                    candidates,
                                    require_invoke_only,
                                );
                                target = t;
                                rect_fb = rf;
                            }
                        }
                    }
                }
            }

            let el = target.or(rect_fb)?;
            if let Ok(unk) = el.GetCurrentPattern(UIA_ScrollItemPatternId) {
                if let Ok(scr) = unk.cast::<IUIAutomationScrollItemPattern>() {
                    if scr.ScrollIntoView().is_ok() {
                        thread::sleep(Duration::from_millis(45));
                    }
                }
            }

            if !require_invoke_only {
                if let Ok(unk) = el.GetCurrentPattern(UIA_TogglePatternId) {
                    if let Ok(tog) = unk.cast::<IUIAutomationTogglePattern>() {
                        if tog.Toggle().is_ok() {
                            return Some(true);
                        }
                    }
                }
            }
            if let Ok(unk) = el.GetCurrentPattern(UIA_InvokePatternId) {
                if let Ok(inv) = unk.cast::<IUIAutomationInvokePattern>() {
                    if inv.Invoke().is_ok() {
                        return Some(true);
                    }
                }
            }

            if let Ok(r) = el.CurrentBoundingRectangle() {
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                if w > 0 && h > 0 {
                    let mut orig = POINT::default();
                    let _ = GetCursorPos(&mut orig);
                    let _ = SetCursorPos(r.left + w / 2, r.top + h / 2);
                    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                    let _ = SetCursorPos(orig.x, orig.y);
                    return Some(true);
                }
            }
            Some(false)
        })()
        .unwrap_or(false);
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

// =========================================================================
// Desktop Media Player Capture (VLC, MPC-HC/BE, PotPlayer, foobar2000, AIMP, MusicBee, mpv, Winamp, WMP)
// =========================================================================
#[derive(Clone, Copy, PartialEq, Eq)]
enum DesktopPlayerKind {
    Vlc,
    MpcHc,
    MpcBe,
    PotPlayer,
    Foobar,
    Aimp,
    MusicBee,
    Winamp,
    Mpv,
    Wmp,
    Kodi,
    GenericPlayer,
}

impl DesktopPlayerKind {
    fn from_exe(exe_lower: &str) -> Option<Self> {
        match exe_lower {
            "vlc.exe" => Some(Self::Vlc),
            "mpc-hc64.exe" | "mpc-hc.exe" => Some(Self::MpcHc),
            "mpc-be64.exe" | "mpc-be.exe" => Some(Self::MpcBe),
            "potplayermini64.exe" | "potplayermini.exe" => Some(Self::PotPlayer),
            "foobar2000.exe" => Some(Self::Foobar),
            "aimp.exe" => Some(Self::Aimp),
            "musicbee.exe" => Some(Self::MusicBee),
            "winamp.exe" => Some(Self::Winamp),
            "mpv.exe" | "mpvnet.exe" => Some(Self::Mpv),
            "wmplayer.exe" => Some(Self::Wmp),
            "kodi.exe" => Some(Self::Kodi),
            "kmplayer.exe" | "kmplayer64.exe" | "gom.exe" | "gom64.exe" | "smplayer.exe"
            | "clementine.exe" | "strawberry.exe" | "dopamine.exe" | "mediamonkey.exe"
            | "audacious.exe" | "itunes.exe" => Some(Self::GenericPlayer),
            _ => None,
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::Vlc => "VLC media player",
            Self::MpcHc => "MPC-HC",
            Self::MpcBe => "MPC-BE",
            Self::PotPlayer => "PotPlayer",
            Self::Foobar => "foobar2000",
            Self::Aimp => "AIMP",
            Self::MusicBee => "MusicBee",
            Self::Winamp => "Winamp",
            Self::Mpv => "mpv",
            Self::Wmp => "Windows Media Player",
            Self::Kodi => "Kodi",
            Self::GenericPlayer => "Desktop Media Player",
        }
    }

    fn exe_tag(self) -> &'static str {
        match self {
            Self::Vlc => "vlc",
            Self::MpcHc => "mpchc",
            Self::MpcBe => "mpcbe",
            Self::PotPlayer => "pot",
            Self::Foobar => "foobar",
            Self::Aimp => "aimp",
            Self::MusicBee => "musicbee",
            Self::Winamp => "winamp",
            Self::Mpv => "mpv",
            Self::Wmp => "wmp",
            Self::Kodi => "kodi",
            Self::GenericPlayer => "player",
        }
    }
}

struct DesktopPlayerMatch {
    hwnd: isize,
    kind: DesktopPlayerKind,
    raw_title: String,
    title: String,
    artist: String,
    is_playing: bool,
}

unsafe fn query_active_audio_pids(cached_mgr: &mut Option<IAudioSessionManager2>) -> HashSet<u32> {
    let mut active = HashSet::new();
    let acquire = || -> Option<IAudioSessionManager2> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
        let dev = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        dev.Activate(CLSCTX_INPROC_SERVER, None).ok()
    };

    if cached_mgr.is_none() {
        *cached_mgr = acquire();
    }

    let collect_from = |mgr: &IAudioSessionManager2, out: &mut HashSet<u32>| -> bool {
        let Ok(enumr) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let Ok(count) = enumr.GetCount() else {
            return false;
        };
        for i in 0..count {
            let Ok(ctrl) = enumr.GetSession(i) else {
                continue;
            };
            let Ok(state) = ctrl.GetState() else {
                continue;
            };
            if state != AudioSessionStateActive {
                continue;
            }
            if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                if let Ok(pid) = ctrl2.GetProcessId() {
                    if pid != 0 {
                        let meter_ok = ctrl
                            .cast::<IAudioMeterInformation>()
                            .ok()
                            .and_then(|m| m.GetPeakValue().ok())
                            .map(|p| p >= 0.0)
                            .unwrap_or(true);
                        if meter_ok {
                            out.insert(pid);
                        }
                    }
                }
            }
        }
        true
    };

    if let Some(ref mgr) = cached_mgr {
        if !collect_from(mgr, &mut active) {
            *cached_mgr = acquire();
            if let Some(ref mgr2) = cached_mgr {
                let _ = collect_from(mgr2, &mut active);
            }
        }
    }
    active
}

unsafe fn collect_desktop_player_pids() -> HashMap<u32, DesktopPlayerKind> {
    let mut map = HashMap::new();
    if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
        let mut pe = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let end = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let exe = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                if let Some(kind) = DesktopPlayerKind::from_exe(&exe) {
                    map.insert(pe.th32ProcessID, kind);
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

fn strip_media_ext(s: &str) -> &str {
    const EXTS: [&str; 18] = [
        ".flac", ".mp3", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".wma", ".alac", ".aiff",
        ".mp4", ".mkv", ".avi", ".mov", ".webm", ".wmv", ".m4v", ".ts",
    ];
    let lower = s.to_ascii_lowercase();
    for ext in EXTS {
        if lower.ends_with(ext) && s.len() > ext.len() {
            let split_at = s.len() - ext.len();
            if s.is_char_boundary(split_at) {
                return &s[..split_at];
            }
        }
    }
    s
}

fn rstrip_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    if s.len() >= suffix.len() {
        let split_at = s.len() - suffix.len();
        if s.is_char_boundary(split_at) && s[split_at..].eq_ignore_ascii_case(suffix) {
            return Some(s[..split_at].trim());
        }
    }
    None
}

fn parse_desktop_player_title(kind: DesktopPlayerKind, raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let idle_titles = [
        "VLC media player",
        "Media Player Classic Home Cinema",
        "MPC-HC",
        "MPC-BE",
        "MPC-BE x64",
        "PotPlayer",
        "PotPlayer64",
        "foobar2000",
        "AIMP",
        "MusicBee",
        "Winamp",
        "Windows Media Player",
        "mpv",
        "mpv.net",
        "Kodi",
    ];
    if idle_titles.iter().any(|t| trimmed.eq_ignore_ascii_case(t)) {
        return None;
    }

    let mut body = trimmed;
    match kind {
        DesktopPlayerKind::Vlc => {
            body = rstrip_ci(body, " - VLC media player").unwrap_or(body);
        }
        DesktopPlayerKind::PotPlayer => {
            body = rstrip_ci(body, " - PotPlayer64")
                .or_else(|| rstrip_ci(body, " - PotPlayer"))
                .unwrap_or(body);
        }
        DesktopPlayerKind::MpcHc => {
            body = rstrip_ci(body, " - Media Player Classic Home Cinema")
                .or_else(|| rstrip_ci(body, " - MPC-HC"))
                .unwrap_or(body);
        }
        DesktopPlayerKind::MpcBe => {
            body = rstrip_ci(body, " - MPC-BE x64")
                .or_else(|| rstrip_ci(body, " - MPC-BE"))
                .unwrap_or(body);
        }
        DesktopPlayerKind::Foobar => {
            if let Some(idx) = body.rfind(" [foobar2000") {
                body = body[..idx].trim();
            } else if let Some(b) = rstrip_ci(body, " - foobar2000") {
                body = b;
            }
        }
        DesktopPlayerKind::Aimp => {
            body = rstrip_ci(body, " - AIMP").unwrap_or(body);
        }
        DesktopPlayerKind::MusicBee => {
            body = rstrip_ci(body, " - MusicBee").unwrap_or(body);
        }
        DesktopPlayerKind::Winamp => {
            body = rstrip_ci(body, " [Paused]").unwrap_or(body);
            body = rstrip_ci(body, " [Stopped]").unwrap_or(body);
            body = rstrip_ci(body, " - Winamp").unwrap_or(body);
            if let Some((num, rest)) = body.split_once(". ") {
                if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                    body = rest.trim();
                }
            }
        }
        DesktopPlayerKind::Mpv => {
            body = rstrip_ci(body, " - mpv.net")
                .or_else(|| rstrip_ci(body, " - mpv"))
                .unwrap_or(body);
        }
        DesktopPlayerKind::Wmp => {
            body = rstrip_ci(body, " - Windows Media Player").unwrap_or(body);
        }
        DesktopPlayerKind::Kodi => {
            body = rstrip_ci(body, " - Kodi").unwrap_or(body);
        }
        DesktopPlayerKind::GenericPlayer => {}
    }

    if body.is_empty() || idle_titles.iter().any(|t| body.eq_ignore_ascii_case(t)) {
        return None;
    }

    let cleaned = strip_media_ext(body).trim();
    if cleaned.is_empty() {
        return None;
    }

    if let Some((left, right)) = cleaned.split_once(" - ") {
        let a = left.trim();
        let t = strip_media_ext(right.trim()).trim();
        if !a.is_empty() && !t.is_empty() {
            return Some((t.to_string(), a.to_string()));
        }
    }

    Some((cleaned.to_string(), kind.display_name().to_string()))
}

unsafe fn query_pid_desktop_player_kind(pid: u32) -> Option<DesktopPlayerKind> {
    if pid == 0 {
        return None;
    }
    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return None;
    };
    let mut buf = [0u16; 320];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(h);
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let exe = full
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&full)
        .to_ascii_lowercase();
    DesktopPlayerKind::from_exe(&exe)
}

/// Pure helper determining whether a full `CreateToolhelp32Snapshot` scan is due.
pub(crate) fn should_run_full_player_pid_scan(
    elapsed: Duration,
    has_known_players: bool,
) -> bool {
    let interval = if has_known_players {
        Duration::from_secs(6)
    } else {
        Duration::from_secs(12)
    };
    elapsed >= interval
}

fn detect_desktop_player(
    cached_mgr: &mut Option<IAudioSessionManager2>,
    cached_pids: &mut HashMap<u32, DesktopPlayerKind>,
    cached_pid_classes: &mut HashMap<u32, Option<DesktopPlayerKind>>,
    last_pid_scan: &mut Instant,
) -> Option<DesktopPlayerMatch> {
    unsafe {
        let active_pids = query_active_audio_pids(cached_mgr);

        // Classify any newly seen active-audio PID with a single O(1) OpenProcess query (~10us)
        // instead of triggering a full system-wide CreateToolhelp32Snapshot every 350ms whenever
        // a browser or chat app holds an audio session.
        if cached_pid_classes.len() > 128 {
            cached_pid_classes.clear();
        }
        for &pid in &active_pids {
            let kind_opt = *cached_pid_classes
                .entry(pid)
                .or_insert_with(|| query_pid_desktop_player_kind(pid));
            if let Some(kind) = kind_opt {
                cached_pids.insert(pid, kind);
            }
        }

        if should_run_full_player_pid_scan(last_pid_scan.elapsed(), !cached_pids.is_empty()) {
            *cached_pids = collect_desktop_player_pids();
            cached_pid_classes.clear();
            for (&pid, &kind) in cached_pids.iter() {
                cached_pid_classes.insert(pid, Some(kind));
            }
            for &pid in &active_pids {
                cached_pid_classes
                    .entry(pid)
                    .or_insert_with(|| cached_pids.get(&pid).copied());
            }
            *last_pid_scan = Instant::now();
        }
        let pids = &*cached_pids;

        // If ZERO known desktop media player processes exist, skip EnumWindows completely!
        if pids.is_empty() {
            return None;
        }

        struct Cand {
            hwnd: HWND,
            kind: DesktopPlayerKind,
            raw_title: String,
            title: String,
            artist: String,
            is_playing: bool,
            visible: bool,
        }
        struct EnumCtx<'a> {
            pids: &'a HashMap<u32, DesktopPlayerKind>,
            active_pids: &'a HashSet<u32>,
            cands: Vec<Cand>,
        }

        unsafe extern "system" fn enum_cb(hw: HWND, lparam: LPARAM) -> BOOL {
            crate::diagnostics::guard_ffi(
                "system_media::desktop_player_enum_cb",
                || BOOL(1),
                || {
                    let ctx = &mut *(lparam.0 as *mut EnumCtx<'_>);
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hw, Some(&mut pid));
                    let Some(kind) = ctx.pids.get(&pid).copied() else {
                        return BOOL(1);
                    };

                    let mut tbuf = [0u16; 512];
                    let tlen = GetWindowTextW(hw, &mut tbuf);
                    if tlen <= 0 {
                        return BOOL(1);
                    }
                    let safe_len = (tlen as usize).min(tbuf.len());
                    let raw_title = String::from_utf16_lossy(&tbuf[..safe_len]);

                    let cls = hwnd_class_name(hw);
                    let cls_low = cls.to_ascii_lowercase();
                    if matches!(
                        cls_low.as_str(),
                        "ime" | "msctfime ui" | "qtrayiconmessagewindowclass" | "static"
                    ) {
                        return BOOL(1);
                    }

                    if let Some((title, artist)) = parse_desktop_player_title(kind, &raw_title) {
                        let vis = IsWindowVisible(hw).as_bool();
                        let is_playing = ctx.active_pids.contains(&pid);
                        ctx.cands.push(Cand {
                            hwnd: hw,
                            kind,
                            raw_title,
                            title,
                            artist,
                            is_playing,
                            visible: vis,
                        });
                    }
                    BOOL(1)
                },
            )
        }

        let mut ctx = EnumCtx {
            pids,
            active_pids: &active_pids,
            cands: Vec::new(),
        };
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut _ as isize));

        // Prefer actively outputting audio first, then visible main player window.
        ctx.cands.sort_by_key(|c| (std::cmp::Reverse(c.is_playing), std::cmp::Reverse(c.visible)));
        ctx.cands.into_iter().next().map(|c| DesktopPlayerMatch {
            hwnd: c.hwnd.0 as isize,
            kind: c.kind,
            raw_title: c.raw_title,
            title: c.title,
            artist: c.artist,
            is_playing: c.is_playing,
        })
    }
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn sanitize_vlc_dir_name(s: &str) -> String {
    s.chars()
        .map(|ch| match ch {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => ch,
        })
        .collect::<String>()
        .trim_end_matches('.')
        .to_string()
}

unsafe fn hbitmap_to_bmp_bytes(hbm: HBITMAP) -> Option<Vec<u8>> {
    let mut bm = BITMAP::default();
    if GetObjectW(
        HGDIOBJ(hbm.0),
        size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut c_void),
    ) == 0
        || bm.bmWidth <= 0
        || bm.bmHeight <= 0
    {
        return None;
    }

    let w = bm.bmWidth;
    let h = bm.bmHeight;
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let total_size = 54 + pixel_bytes;
    let mut out = vec![0u8; total_size];

    // 14-byte BITMAPFILEHEADER
    out[0] = b'B';
    out[1] = b'M';
    out[2..6].copy_from_slice(&(total_size as u32).to_le_bytes());
    out[10..14].copy_from_slice(&54u32.to_le_bytes());

    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    bmi.bmiHeader.biSizeImage = pixel_bytes as u32;

    let hdr_bytes = std::slice::from_raw_parts(
        (&bmi.bmiHeader as *const BITMAPINFOHEADER) as *const u8,
        size_of::<BITMAPINFOHEADER>(),
    );
    out[14..54].copy_from_slice(hdr_bytes);

    let hdc = GetDC(None);
    let copied = GetDIBits(
        hdc,
        hbm,
        0,
        h as u32,
        Some(out[54..].as_mut_ptr() as *mut c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = ReleaseDC(None, hdc);
    if copied <= 0 {
        return None;
    }
    Some(out)
}

fn extract_shell_thumbnail_bmp(path: &Path) -> Option<Vec<u8>> {
    if !path.exists() {
        return None;
    }
    unsafe {
        let wide = to_wide(&path.to_string_lossy());
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbm = factory
            .GetImage(
                SIZE { cx: 160, cy: 160 },
                SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?;
        let out = hbitmap_to_bmp_bytes(hbm);
        let _ = DeleteObject(HGDIOBJ(hbm.0));
        out
    }
}

fn find_folder_cover(dir: &Path) -> Option<Vec<u8>> {
    for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg"] {
        let p = dir.join(name);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                if !bytes.is_empty() {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn find_vlc_recent_matching_path(title: &str, raw_title: &str) -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let ini_path = PathBuf::from(appdata).join("vlc").join("vlc-qt-interface.ini");
    let text = std::fs::read_to_string(&ini_path).ok()?;
    let mut in_recents = false;
    let title_low = title.to_ascii_lowercase();
    let raw_low = raw_title.to_ascii_lowercase();

    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_recents = l.eq_ignore_ascii_case("[RecentsMRL]");
            continue;
        }
        if in_recents {
            if let Some(rest) = l.strip_prefix("list=") {
                for item in rest.split(',') {
                    let mrl = item.trim();
                    if let Some(file_part) = mrl.strip_prefix("file:///") {
                        let decoded = percent_decode_utf8(file_part).replace('/', "\\");
                        let pb = PathBuf::from(&decoded);
                        if pb.exists() {
                            if let Some(stem) = pb.file_stem().and_then(|s| s.to_str()) {
                                let stem_low = stem.to_ascii_lowercase();
                                if (!title_low.is_empty()
                                    && (stem_low.contains(&title_low) || title_low.contains(&stem_low)))
                                    || (!raw_low.is_empty() && raw_low.contains(&stem_low))
                                {
                                    return Some(pb);
                                }
                            }
                        }
                    }
                }
                break;
            }
        }
    }
    None
}

fn find_vlc_cached_artist_art(artist: &str) -> Option<Vec<u8>> {
    if artist.trim().is_empty() || artist.eq_ignore_ascii_case("VLC media player") {
        return None;
    }
    let appdata = std::env::var("APPDATA").ok()?;
    let art_root = PathBuf::from(appdata).join("vlc").join("art").join("artistalbum");
    let safe_artist = sanitize_vlc_dir_name(artist);
    let mut artist_dir = art_root.join(&safe_artist);
    if !artist_dir.is_dir() {
        let target_low = safe_artist.to_ascii_lowercase();
        if let Ok(entries) = std::fs::read_dir(&art_root) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if name == target_low {
                    artist_dir = e.path();
                    break;
                }
            }
        }
    }
    if !artist_dir.is_dir() {
        return None;
    }

    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(albums) = std::fs::read_dir(&artist_dir) {
        for album in albums.flatten() {
            let ap = album.path();
            if !ap.is_dir() {
                continue;
            }
            for fname in ["art.jpg", "art.png", "art.jpeg", "art.bmp"] {
                let cp = ap.join(fname);
                if let Ok(meta) = std::fs::metadata(&cp) {
                    let mod_t = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                    if best.as_ref().is_none_or(|(bt, _)| mod_t > *bt) {
                        best = Some((mod_t, cp));
                    }
                }
            }
        }
    }
    best.and_then(|(_, p)| std::fs::read(p).ok())
}

fn read_desktop_player_cover(
    kind: DesktopPlayerKind,
    raw_title: &str,
    title: &str,
    artist: &str,
) -> Option<Vec<u8>> {
    if kind == DesktopPlayerKind::Vlc {
        if let Some(media_path) = find_vlc_recent_matching_path(title, raw_title) {
            if let Some(bmp) = extract_shell_thumbnail_bmp(&media_path) {
                return Some(bmp);
            }
            if let Some(parent) = media_path.parent() {
                if let Some(fc) = find_folder_cover(parent) {
                    return Some(fc);
                }
            }
        }
        if let Some(art) = find_vlc_cached_artist_art(artist) {
            return Some(art);
        }
    }
    let pb = Path::new(title);
    if pb.exists() {
        if let Some(bmp) = extract_shell_thumbnail_bmp(pb) {
            return Some(bmp);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_stop_no_block_returns_immediately_even_if_workers_stall() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let g1 = Arc::clone(&gate);
        let g2 = Arc::clone(&gate);
        let h1 = thread::spawn(move || {
            let guard = g1.0.lock().unwrap();
            let _wait_guard = g1.1.wait_while(guard, |release| !*release);
        });
        let h2 = thread::spawn(move || {
            let guard = g2.0.lock().unwrap();
            let _wait_guard = g2.1.wait_while(guard, |release| !*release);
        });
        let mut eng = SystemMediaEngine {
            shared: Arc::new(Mutex::new(SharedState {
                media: MediaSnapshot::default(),
                timeline: MediaTimeline::default(),
                cc: CcSnapshot::default(),
                cc_optimistic_until: None,
                bands: [0.0; 12],
                app_sessions: Vec::new(),
            })),
            live_vol: Arc::new(LiveVolumeAtomics::new()),
            live_bright: Arc::new(LiveBrightnessAtomics::new()),
            tx: mpsc::channel().0,
            fast_tx: mpsc::channel().0,
            stop: Arc::new(AtomicBool::new(false)),
            stop_wake: Arc::new((Mutex::new(false), Condvar::new())),
            action_wake: Arc::new((Mutex::new(ActionSignal::default()), Condvar::new())),
            fast_wake: Arc::new((Mutex::new(ActionSignal::default()), Condvar::new())),
            media_thread: Some(h1),
            fast_thread: None,
            audio_thread: Some(h2),
            bright_thread: None,
            cc_active: Arc::new(AtomicBool::new(false)),
            audio_outputs_active: Arc::new(AtomicBool::new(false)),
            audio_action_seq: Arc::new(AtomicU64::new(0)),
            cc_action_seq: Arc::new(AtomicU64::new(0)),
            viz_frame_ms: Arc::new(AtomicU32::new(22)),
            viz_needed: Arc::new(AtomicBool::new(true)),
        };
        let t0 = Instant::now();
        eng.request_stop_no_block();
        let dt_fast = t0.elapsed();
        assert!(dt_fast < Duration::from_millis(50), "fast stop stalled: {:?}", dt_fast);
        let t1 = Instant::now();
        eng.shutdown();
        assert!(t1.elapsed() < Duration::from_millis(20), "follow-up shutdown should be instant");
        // Release test worker threads cleanly after measurement.
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    }

    #[test]
    fn hann_goertzel_separates_bass_mid_treble_and_returns_zero_on_silence() {
        let sr = 48_000.0f32;
        let hann = build_hann_window();
        let coeffs = build_goertzel_coeffs(sr);

        // 1. Pure silence -> exact zero across all 12 bands
        let silent = [0.0f32; WASAPI_FFT_LEN];
        assert_eq!(
            compute_hann_goertzel_bands(&silent, 0, &hann, &coeffs, 0.2),
            [0.0; 12]
        );

        let make_sine = |freq_hz: f32| -> [f32; WASAPI_FFT_LEN] {
            let mut buf = [0.0f32; WASAPI_FFT_LEN];
            for (i, s) in buf.iter_mut().enumerate() {
                *s = 0.5 * (TAU * freq_hz * (i as f32) / sr).sin();
            }
            buf
        };

        // 2. 95 Hz bass tone -> peaks on band 1, treble stays silent
        let bass = compute_hann_goertzel_bands(&make_sine(95.0), 0, &hann, &coeffs, 0.5);
        assert!(bass[1] > 0.55, "95 Hz should strongly excite band 1: {:?}", bass);
        assert!(bass[10] < 0.05, "95 Hz must not leak into 9 kHz band: {:?}", bass);

        // 3. 1250 Hz mid tone -> peaks on band 6
        let mid = compute_hann_goertzel_bands(&make_sine(1250.0), 0, &hann, &coeffs, 0.5);
        assert!(mid[6] > 0.65, "1250 Hz should strongly excite band 6: {:?}", mid);
        assert!(mid[0] < 0.05 && mid[11] < 0.05, "1250 Hz should stay focused on mid band: {:?}", mid);

        // 4. 9000 Hz treble tone -> peaks on band 10, bass stays silent
        let treble = compute_hann_goertzel_bands(&make_sine(9000.0), 0, &hann, &coeffs, 0.5);
        assert!(treble[10] > 0.65, "9000 Hz should strongly excite band 10: {:?}", treble);
        assert!(treble[1] < 0.05, "9000 Hz must not leak into bass band: {:?}", treble);
    }

    #[test]
    fn volume_scaling_zero_is_silent_and_increases_monotonically_to_100() {
        let sr = 48_000.0f32;
        let hann = build_hann_window();
        let coeffs = build_goertzel_coeffs(sr);

        let make_sine = |amp: f32, freq_hz: f32| -> [f32; WASAPI_FFT_LEN] {
            let mut buf = [0.0f32; WASAPI_FFT_LEN];
            for (i, s) in buf.iter_mut().enumerate() {
                *s = amp * (TAU * freq_hz * (i as f32) / sr).sin();
            }
            buf
        };

        // 1. Volume 0% OR Muted at 100% must ALWAYS produce strict zero bands (never jump full up)
        let full_pcm = make_sine(0.75, 160.0);
        assert_eq!(
            compute_volume_scaled_bands(&full_pcm, 0, &hann, &coeffs, 0.75, 0.0, false),
            [0.0; 12]
        );
        assert_eq!(
            compute_volume_scaled_bands(&full_pcm, 0, &hann, &coeffs, 0.75, 1.0, true),
            [0.0; 12]
        );

        // 2. Pre-volume loopback driver (constant PCM amplitude): strictly increases 10% < 40% < 75% < 100%
        let b10 = compute_volume_scaled_bands(&full_pcm, 0, &hann, &coeffs, 0.75, 0.10, false)[2];
        let b40 = compute_volume_scaled_bands(&full_pcm, 0, &hann, &coeffs, 0.75, 0.40, false)[2];
        let b75 = compute_volume_scaled_bands(&full_pcm, 0, &hann, &coeffs, 0.75, 0.75, false)[2];
        let b100 = compute_volume_scaled_bands(&full_pcm, 0, &hann, &coeffs, 0.75, 1.00, false)[2];
        assert!(
            0.0 < b10 && b10 < b40 && b40 < b75 && b75 < b100,
            "Pre-volume loopback must scale monotonically with volume: 10%={b10}, 40%={b40}, 75%={b75}, 100%={b100}"
        );

        // 3. Post-volume loopback driver (PCM scales with volume): strictly increases 10% < 40% < 75% < 100%
        let p10 = make_sine(0.75 * 0.10, 160.0);
        let p40 = make_sine(0.75 * 0.40, 160.0);
        let p75 = make_sine(0.75 * 0.75, 160.0);
        let p100 = make_sine(0.75 * 1.00, 160.0);
        let v10 = compute_volume_scaled_bands(&p10, 0, &hann, &coeffs, (0.75 * 0.10_f32).max(0.08), 0.10, false)[2];
        let v40 = compute_volume_scaled_bands(&p40, 0, &hann, &coeffs, 0.75 * 0.40, 0.40, false)[2];
        let v75 = compute_volume_scaled_bands(&p75, 0, &hann, &coeffs, 0.75 * 0.75, 0.75, false)[2];
        let v100 = compute_volume_scaled_bands(&p100, 0, &hann, &coeffs, 0.75 * 1.00, 1.00, false)[2];
        assert!(
            0.0 < v10 && v10 < v40 && v40 < v75 && v75 < v100,
            "Post-volume loopback must scale monotonically (never reverse!): 10%={v10}, 40%={v40}, 75%={v75}, 100%={v100}"
        );
    }

    #[test]
    fn shorten_audio_device_name_formats_windows_endpoints_cleanly() {
        assert_eq!(
            shorten_audio_device_name("Speakers (Realtek(R) Audio)"),
            "Speakers"
        );
        assert_eq!(
            shorten_audio_device_name("Headphones (realme Buds Air7 Stereo)"),
            "realme Buds Air7"
        );
        assert_eq!(
            shorten_audio_device_name("Headset (realme Buds Air7 Hands-Free AG Audio)"),
            "realme Buds Air7 (HF)"
        );
        assert_eq!(
            shorten_audio_device_name("Headphones (2- Sony WH-1000XM5)"),
            "Sony WH-1000XM5"
        );
        assert_eq!(
            shorten_audio_device_name("DELL U2720Q (NVIDIA High Definition Audio)"),
            "DELL U2720Q"
        );
        assert_eq!(
            shorten_audio_device_name("Realtek Digital Output (Realtek(R) Audio)"),
            "Digital Output"
        );
        assert_eq!(
            shorten_audio_device_name("Speakers (JBL Flip 6)"),
            "JBL Flip 6"
        );
    }

    #[test]
    fn optimistic_audio_actions_update_snapshot_without_blocking() {
        let shared = Arc::new(Mutex::new(SharedState {
            media: MediaSnapshot::default(),
            timeline: MediaTimeline::default(),
            cc: CcSnapshot {
                vol_pct: 40,
                vol_muted: false,
                audio_outputs: vec![
                    AudioOutputDevice {
                        id: "ep-spk".to_string(),
                        name: "Speakers".to_string(),
                        is_default: true,
                    },
                    AudioOutputDevice {
                        id: "ep-buds".to_string(),
                        name: "realme Buds Air7".to_string(),
                        is_default: false,
                    },
                ],
                ..CcSnapshot::default()
            },
            cc_optimistic_until: None,
            bands: [0.0; 12],
            app_sessions: Vec::new(),
        }));
        let (tx, _rx) = mpsc::channel();
        let (fast_tx, _fast_rx) = mpsc::channel();
        let engine = SystemMediaEngine {
            shared: Arc::clone(&shared),
            live_vol: Arc::new(LiveVolumeAtomics::new()),
            live_bright: Arc::new(LiveBrightnessAtomics::new()),
            tx,
            fast_tx,
            stop: Arc::new(AtomicBool::new(true)),
            stop_wake: Arc::new((Mutex::new(true), Condvar::new())),
            action_wake: Arc::new((Mutex::new(ActionSignal::default()), Condvar::new())),
            fast_wake: Arc::new((Mutex::new(ActionSignal::default()), Condvar::new())),
            cc_active: Arc::new(AtomicBool::new(false)),
            audio_outputs_active: Arc::new(AtomicBool::new(true)),
            audio_action_seq: Arc::new(AtomicU64::new(0)),
            cc_action_seq: Arc::new(AtomicU64::new(0)),
            viz_frame_ms: Arc::new(AtomicU32::new(22)),
            viz_needed: Arc::new(AtomicBool::new(false)),
            media_thread: None,
            fast_thread: None,
            audio_thread: None,
            bright_thread: None,
        };

        engine.send_action(CcAction::SetVolume(72));
        let s1 = engine.cc_snapshot();
        assert_eq!(s1.vol_pct, 72);
        assert!(!s1.vol_muted);

        engine.send_action(CcAction::ToggleMute);
        let s2 = engine.cc_snapshot();
        assert!(s2.vol_muted);

        engine.send_action(CcAction::SetAudioOutput("ep-buds".to_string()));
        let s3 = engine.cc_snapshot();
        assert!(!s3.audio_outputs[0].is_default);
        assert!(s3.audio_outputs[1].is_default);
        assert_eq!(engine.audio_action_seq.load(Ordering::Acquire), 3);
    }

    #[test]
    fn desktop_player_full_pid_scan_is_throttled_when_idle() {
        assert!(!should_run_full_player_pid_scan(Duration::from_millis(350), false));
        assert!(!should_run_full_player_pid_scan(Duration::from_secs(11), false));
        assert!(should_run_full_player_pid_scan(Duration::from_secs(12), false));
        assert!(!should_run_full_player_pid_scan(Duration::from_secs(5), true));
        assert!(should_run_full_player_pid_scan(Duration::from_secs(6), true));
    }

    #[test]
    fn custom_quick_settings_wlan_xml_and_bt_device_classification() {
        let wpa2 = build_wlan_profile_xml("Café & Home", Some("p@ss<1>&2"), 1);
        assert!(wpa2.contains("<name>Café &amp; Home</name>"));
        assert!(wpa2.contains("<authentication>WPA2PSK</authentication>"));
        assert!(wpa2.contains("<keyMaterial>p@ss&lt;1&gt;&amp;2</keyMaterial>"));

        let wpa3 = build_wlan_profile_xml("Office6E", Some("secret1234"), 2);
        assert!(wpa3.contains("<authentication>WPA3SAE</authentication>"));

        let open = build_wlan_profile_xml("Airport Free", None, 0);
        assert!(open.contains("<authentication>open</authentication>"));
        assert!(!open.contains("<sharedKey>"));

        assert_eq!(classify_bt_device_kind(0x240404, "Headset"), BtDeviceKind::Audio);
        assert_eq!(classify_bt_device_kind(0, "realme Buds Air 6"), BtDeviceKind::Audio);
        assert_eq!(classify_bt_device_kind(0x002580, "MX Master 3S"), BtDeviceKind::Mouse);
        assert_eq!(classify_bt_device_kind(0x002540, "Keychron K2"), BtDeviceKind::Keyboard);
        assert_eq!(classify_bt_device_kind(0x5A020C, "moto g57"), BtDeviceKind::Phone);
    }

    #[test]
    fn bt_audio_ksproperty_ids_and_hotspot_state_resolution() {
        // Exact Microsoft ksmedia.h KSPROPSETID_BtAudio IDs: RECONNECT=0, DISCONNECT=1
        assert_eq!(BT_AUDIO_KSPROP_RECONNECT, 0);
        assert_eq!(BT_AUDIO_KSPROP_DISCONNECT, 1);

        assert!(bt_endpoint_matches_device(
            "Headphones (realme Buds Air7 Stereo)",
            "realme buds air7",
            "aabbccddeeff"
        ));
        assert!(bt_endpoint_matches_device(
            r"{2}.\\?\bthhfenum#dev_aa:bb:cc:dd:ee:ff",
            "other",
            "aabbccddeeff"
        ));
        assert!(!bt_endpoint_matches_device(
            "Speakers (Realtek Audio)",
            "realme buds air7",
            "aabbccddeeff"
        ));

        // Explicit WinRT Off must override a stale cached_com=true instead of snapping back ON
        assert!(!resolve_hotspot_state(Some(false), true));
        assert!(resolve_hotspot_state(Some(true), false));
        assert!(resolve_hotspot_state(None, true));
        assert!(!resolve_hotspot_state(None, false));
    }

    #[test]
    fn universal_audio_title_parser_captures_reddit_youtube_twitch_and_apps() {
        let (t1, a1) = parse_universal_audio_title(
            "msedge.exe",
            "Koi Pond ASCII Art Wallpaper : r/desktops - Personal - Microsoft Edge",
        );
        assert_eq!(t1, "Koi Pond ASCII Art Wallpaper");
        assert_eq!(a1, "Reddit • r/desktops");

        let (t2, a2) = parse_universal_audio_title(
            "chrome.exe",
            "Lo-Fi Autumn Rain Beats - YouTube - Google Chrome",
        );
        assert_eq!(t2, "Lo-Fi Autumn Rain Beats");
        assert_eq!(a2, "YouTube");

        let (t3, a3) = parse_universal_audio_title(
            "firefox.exe",
            "Shroud Live - Twitch — Mozilla Firefox",
        );
        assert_eq!(t3, "Shroud Live");
        assert_eq!(a3, "Twitch");

        let (t4, a4) = parse_universal_audio_title("discord.exe", "Voice Channel #general");
        assert_eq!(t4, "Voice Channel #general");
        assert_eq!(a4, "Discord");
    }

    #[test]
    fn unicode_and_emoji_title_and_audio_device_fuzz_never_panics() {
        let kinds = [
            DesktopPlayerKind::Vlc,
            DesktopPlayerKind::PotPlayer,
            DesktopPlayerKind::MpcHc,
            DesktopPlayerKind::MpcBe,
            DesktopPlayerKind::Foobar,
            DesktopPlayerKind::Aimp,
            DesktopPlayerKind::MusicBee,
            DesktopPlayerKind::Winamp,
        ];
        // Adversarial UTF-8 byte-boundary strings including the exact length triggers for `rstrip_ci`
        let titles = [
            "",
            "🎵",
            "日本語",
            "1日本語の曲テスト.mp3",
            "12日本語の曲テスト.mp3",
            "123日本語の曲テスト.mp3",
            "🎵 日本語の曲.mp3",
            "한글 노래 제목 - VLC media player",
            "हिन्दी गाना 🎧 - PotPlayer64",
            "أغنية عربية 🎵 - MPC-HC",
            "Русская песня — тест.flac - foobar2000",
            "Sébastien — Août Février [Paused] - Winamp",
            "🎧🔥🎵🎶🎼🎹🥁🎸🎷🎺🎻 - MusicBee",
            "aéîöüñçßøå - AIMP",
            "中文歌曲标题测试长度边界条件.mp4",
        ];
        for &k in &kinds {
            for &raw in &titles {
                let _ = parse_desktop_player_title(k, raw);
                // Sweep every valid char-prefix length to stress byte offsets near every suffix length
                let chars: Vec<char> = raw.chars().collect();
                for n in 0..=chars.len() {
                    let sub: String = chars[..n].iter().collect();
                    let _ = parse_desktop_player_title(k, &sub);
                }
            }
        }
        // Adversarial non-ASCII Bluetooth audio device names
        let devices = [
            "",
            "Headphones (🎧 AirPods Pro)",
            "Headphones (日本語 オーディオ)",
            "Headphones (1日本語テスト)",
            "Headset (Sébastien's Buds Stereo)",
            "Headphones (🔥 Hands-Free AG Audio)",
            "Earbuds (한글 이어폰 Audio)",
            "Speakers (Realtek High Definition Audio)",
            "Headphones (2- 🎵)",
        ];
        for &d in &devices {
            let out = shorten_audio_device_name(d);
            assert!(!out.is_empty());
        }
    }

    #[test]
    fn issue30_loopback_ignore_list_and_self_echo_guard() {
        let user_list = parse_ignore_apps_list("CustomCapture, mydsp.exe; VoiceHelper");
        assert_eq!(
            user_list,
            vec!["customcapture.exe", "mydsp.exe", "voicehelper.exe"]
        );
        // Built-in loopback/DSP apps ignored (Issue #30: HasteClip, FxSound, OBS, VoiceMeeter...)
        assert!(is_ignored_universal_audio_exe("hasteclip.exe", &user_list));
        assert!(is_ignored_universal_audio_exe("fxsound.exe", &user_list));
        assert!(is_ignored_universal_audio_exe("obs64.exe", &user_list));
        assert!(is_ignored_universal_audio_exe("customcapture.exe", &user_list));
        // Real media browsers/players are NOT ignored
        assert!(!is_ignored_universal_audio_exe("chrome.exe", &user_list));
        assert!(!is_ignored_universal_audio_exe("firefox.exe", &user_list));
        assert!(!is_ignored_universal_audio_exe("spotify.exe", &user_list));

        // 1. Instant peak-mirroring protection for an unknown loopback app
        let mut guard = SelfEchoGuard::default();
        let t0 = Instant::now();
        let unknown_mirror = vec![(101u32, String::new(), "unknownclip.exe".to_string(), 0.245)];
        let res1 = guard.filter_candidates(&unknown_mirror, true, 0.25, t0);
        assert!(res1.is_empty(), "mirrored peak must not trigger pause");
        let res2 = guard.filter_candidates(
            &unknown_mirror,
            true,
            0.25,
            t0 + Duration::from_millis(500),
        );
        assert!(res2.is_empty(), "repeated mirrored peak must auto-ignore");

        // 2. Oscillation guard for an unknown gain-boosted EQ router (peak differs from self_peak)
        let mut guard2 = SelfEchoGuard::default();
        let eq_app = vec![(202u32, String::new(), "unknowneq.exe".to_string(), 0.60)];
        let r_a = guard2.filter_candidates(&eq_app, true, 0.20, t0);
        assert_eq!(r_a.len(), 1);
        guard2.note_triggered_mute("unknowneq.exe", true, t0);
        // Soundscape pauses -> unknown EQ immediately drops silent
        let _ = guard2.filter_candidates(&[], false, 0.0, t0 + Duration::from_millis(600));
        // Cycle 2: Soundscape resumes -> unknown EQ reappears -> triggers mute -> drops silent again
        let r_b = guard2.filter_candidates(&eq_app, true, 0.20, t0 + Duration::from_secs(3));
        assert_eq!(r_b.len(), 1);
        guard2.note_triggered_mute("unknowneq.exe", true, t0 + Duration::from_secs(3));
        let _ = guard2.filter_candidates(&[], false, 0.0, t0 + Duration::from_millis(3600));
        assert!(guard2.was_trigger_invalidated(t0 + Duration::from_millis(3700)));
        // Cycle 3: Soundscape resumes -> unknown EQ is now auto-ignored, breaking the loop!
        let r_c = guard2.filter_candidates(&eq_app, true, 0.20, t0 + Duration::from_secs(5));
        assert!(r_c.is_empty(), "oscillating echo app must stay ignored");

        // 3. Real media app keeps playing when Soundscape pauses -> stays allowed!
        let mut guard3 = SelfEchoGuard::default();
        let yt = vec![(303u32, String::new(), "firefox.exe".to_string(), 0.55)];
        let r1 = guard3.filter_candidates(&yt, true, 0.20, t0);
        assert_eq!(r1.len(), 1);
        guard3.note_triggered_mute("firefox.exe", true, t0);
        let _ = guard3.filter_candidates(&yt, false, 0.0, t0 + Duration::from_millis(200));
        let r2 = guard3.filter_candidates(&yt, false, 0.0, t0 + Duration::from_millis(1000));
        assert_eq!(r2.len(), 1, "real media continuing during pause must stay active");
    }

    #[test]
    fn issue35_smtc_timeline_advances_smoothly_without_oscillation() {
        let mut tracker = SmtcTimelineTracker::default();
        let t0 = Instant::now();
        let base_ft: i64 = 134_000_000_000_000_000;

        // 1. Player starts song at 10.0s, duration 240.0s, and freezes Position=10.0s across 500ms polls
        //    (standard Spotify / Chrome / Edge SMTC behavior!).
        let mut last_pos = 0.0f32;
        for step in 0..90u64 {
            let elapsed_ms = step * 500;
            let now = t0 + Duration::from_millis(elapsed_ms);
            let now_ft = base_ft + (elapsed_ms as i64) * 10_000;
            let tl = tracker.reconcile(
                "Midnight City",
                "M83",
                true,
                10.0, // frozen SMTC Position()!
                240.0,
                base_ft, // frozen SMTC LastUpdatedTime()!
                now_ft,
                now,
            );
            let live = tl.live_position_secs_at(true, now);
            assert!(
                live >= last_pos - 0.01,
                "timeline must never jump backward (+1s/-1s oscillation): step={} prev={} now={}",
                step,
                last_pos,
                live
            );
            last_pos = live;
        }
        // After 44.5s of playback (well past the old broken 12.0s cap!), live position must be ~54.5s.
        assert!(
            (last_pos - 54.5).abs() < 0.25,
            "expected ~54.5s after 44.5s playback, got {}",
            last_pos
        );

        // 2. Player with LastUpdatedTime == 0 and frozen Position still advances smoothly!
        let mut tracker_zero_ts = SmtcTimelineTracker::default();
        let tl_a = tracker_zero_ts.reconcile("Song A", "Artist", true, 5.0, 200.0, 0, base_ft, t0);
        assert!((tl_a.live_position_secs_at(true, t0) - 5.0).abs() < 0.05);
        let t20 = t0 + Duration::from_secs(20);
        let tl_b = tracker_zero_ts.reconcile(
            "Song A",
            "Artist",
            true,
            5.0,
            200.0,
            0,
            base_ft + 200_000_000,
            t20,
        );
        let pos_20 = tl_b.live_position_secs_at(true, t20);
        assert!(
            (pos_20 - 25.0).abs() < 0.2,
            "zero-timestamp player must keep running clock (expected 25s, got {})",
            pos_20
        );

        // 3. Pause freezes smoothly; Resume continues; Track change resets cleanly to new song's position.
        let t21 = t0 + Duration::from_secs(21);
        let tl_pause = tracker_zero_ts.reconcile("Song A", "Artist", false, 5.0, 200.0, 0, base_ft, t21);
        assert!((tl_pause.live_position_secs_at(false, t21 + Duration::from_secs(5)) - 26.0).abs() < 0.2);

        let t30 = t0 + Duration::from_secs(30);
        let tl_next = tracker_zero_ts.reconcile("Song B", "Artist 2", true, 0.0, 185.0, 0, base_ft, t30);
        assert!(tl_next.live_position_secs_at(true, t30) < 0.2);
        assert!((tl_next.duration_secs - 185.0).abs() < 0.1);
    }
}
