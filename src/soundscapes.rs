//! Warm Studio Ambient & Musical Soundscape Engine for AutumnDeck (`v2.2.1`).
//!
//! Architecture:
//! - **Built-In Organic Beds, Musical Library & Custom Local Music Player**
//!   (*Soft Rain*, *Warm Hearth*, *Night Breeze*, *Ghibli Piano*, *Lo-Fi Rhodes*, *Sakura Koto*,
//!   *Starlight Drift*, *Coastal Piano*, *Scene Sync*, and *Custom Music* supporting any
//!   local `.mp3` / `.wav` / `.m4a` / `.flac` file via native Windows Media Foundation).
//! - **Resource & Game Safe:** Opens Windows `waveOut` lazily ONLY while playing; smoothly
//!   fades out and releases the audio device immediately when muted, paused in Game Safe Mode,
//!   or auto-muted while external music/video is playing.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{GUID, HSTRING};
use windows::Win32::Media::Audio::{
    waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
    waveOutWrite, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM, WAVE_MAPPER,
    WHDR_DONE,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSourceReader, MFAudioFormat_Float, MFAudioFormat_PCM, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Audio, MFSTARTUP_LITE, MFShutdown, MFStartup,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_VERSION,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use crate::config::LiveWallpaperTheme;

const SAMPLE_RATE: u32 = 44_100;
const CHANNELS: u16 = 2;
const BUFFER_FRAMES: usize = 4096; // ~92.9 ms per audio buffer
const NUM_BUFFERS: usize = 3; // ~278 ms triple-buffered cushion against OS jitter
/// Cap in-memory WAV decode (for small bundled tracks / non-MF fallback) to ~4 minutes (~42 MB).
/// User-selected Browse Audio tracks stream directly via `CustomAudioStream` with unlimited duration.
const MAX_CUSTOM_PCM_SAMPLES: usize = (SAMPLE_RATE as usize) * 2 * 240;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum SoundscapeTrack {
    Off = 0,
    AutoScene = 1,
    // Organic Ambient Beds & Musical Library
    RainOnGlass = 2,
    CozyCampfire = 3,
    NightForestWind = 4,
    GhibliFeltPiano = 5,
    LofiRainRhodes = 6,
    SakuraKotoGarden = 7,
    StarlightDrift = 8,
    CoastalDuskPiano = 9,
    // Custom Local Audio File (MP3/WAV/M4A/FLAC)
    CustomFile = 10,
}

impl Default for SoundscapeTrack {
    fn default() -> Self {
        Self::Off
    }
}

impl SoundscapeTrack {
    /// Grid tracks displayed in the 2x5 Soundscape & Music Mixer (`Off`, `Scene Sync` + 8 tracks).
    pub const ALL: [SoundscapeTrack; 10] = [
        Self::Off,
        Self::AutoScene,
        Self::RainOnGlass,
        Self::CozyCampfire,
        Self::NightForestWind,
        Self::GhibliFeltPiano,
        Self::LofiRainRhodes,
        Self::SakuraKotoGarden,
        Self::StarlightDrift,
        Self::CoastalDuskPiano,
    ];

    #[allow(dead_code)]
    pub const ALL_WITH_CUSTOM: [SoundscapeTrack; 11] = [
        Self::Off,
        Self::AutoScene,
        Self::RainOnGlass,
        Self::CozyCampfire,
        Self::NightForestWind,
        Self::GhibliFeltPiano,
        Self::LofiRainRhodes,
        Self::SakuraKotoGarden,
        Self::StarlightDrift,
        Self::CoastalDuskPiano,
        Self::CustomFile,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::AutoScene => "Scene Sync",
            Self::RainOnGlass => "Soft Rain",
            Self::CozyCampfire => "Warm Hearth",
            Self::NightForestWind => "Night Breeze",
            Self::GhibliFeltPiano => "Ghibli Piano",
            Self::LofiRainRhodes => "Lo-Fi Rhodes",
            Self::SakuraKotoGarden => "Sakura Koto",
            Self::StarlightDrift => "Starlight Drift",
            Self::CoastalDuskPiano => "Coastal Piano",
            Self::CustomFile => "Custom Music",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::AutoScene => "auto_scene",
            Self::RainOnGlass => "rain_on_glass",
            Self::CozyCampfire => "cozy_campfire",
            Self::NightForestWind => "night_forest_wind",
            Self::GhibliFeltPiano => "ghibli_felt_piano",
            Self::LofiRainRhodes => "lofi_rain_rhodes",
            Self::SakuraKotoGarden => "sakura_koto_garden",
            Self::StarlightDrift => "starlight_drift",
            Self::CoastalDuskPiano => "coastal_dusk_piano",
            Self::CustomFile => "custom_file",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "auto_scene" | "scene_sync" => Self::AutoScene,
            "rain" | "rain_on_glass" | "soft_rain" => Self::RainOnGlass,
            "campfire" | "cozy_campfire" | "warm_hearth" => Self::CozyCampfire,
            "wind" | "night_wind" | "night_forest_wind" | "night_breeze" => Self::NightForestWind,
            "ghibli" | "ghibli_felt_piano" | "ghibli_piano" => Self::GhibliFeltPiano,
            "lofi" | "lofi_rain_rhodes" | "konbini" | "midnight_konbini" => Self::LofiRainRhodes,
            "koto" | "sakura_koto_garden" | "kyoto" | "kyoto_chimes" | "tourbillon"
            | "tourbillon_tick" => Self::SakuraKotoGarden,
            "starlight" | "starlight_drift" | "space" | "deep_space_drone" => Self::StarlightDrift,
            "coastal" | "coastal_dusk_piano" | "lighthouse" | "stormy_lighthouse" => {
                Self::CoastalDuskPiano
            }
            "custom" | "custom_file" | "custom_music" => Self::CustomFile,
            _ => Self::Off,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AutoScene,
            2 => Self::RainOnGlass,
            3 => Self::CozyCampfire,
            4 => Self::NightForestWind,
            5 => Self::GhibliFeltPiano,
            6 => Self::LofiRainRhodes,
            7 => Self::SakuraKotoGarden,
            8 => Self::StarlightDrift,
            9 => Self::CoastalDuskPiano,
            10 => Self::CustomFile,
            _ => Self::Off,
        }
    }

    #[allow(dead_code)]
    pub fn next_cycle(self) -> Self {
        let idx = Self::ALL_WITH_CUSTOM.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL_WITH_CUSTOM[(idx + 1) % Self::ALL_WITH_CUSTOM.len()]
    }
}

/// Resolves which concrete ambient track should play given the user's selected setting
/// and active live wallpaper theme.
pub fn resolve_effective_track(
    selected: SoundscapeTrack,
    active_theme: LiveWallpaperTheme,
) -> SoundscapeTrack {
    match selected {
        SoundscapeTrack::Off => SoundscapeTrack::Off,
        SoundscapeTrack::CustomFile => SoundscapeTrack::CustomFile,
        SoundscapeTrack::AutoScene => match active_theme {
            LiveWallpaperTheme::StorybookTreehouse | LiveWallpaperTheme::FloatingSkyIslands => {
                SoundscapeTrack::GhibliFeltPiano
            }
            LiveWallpaperTheme::MidnightKonbiniWindow
            | LiveWallpaperTheme::MidnightRainyAlley
            | LiveWallpaperTheme::PixelNeonAlley
            | LiveWallpaperTheme::ObservatoryRainGlass => SoundscapeTrack::LofiRainRhodes,
            LiveWallpaperTheme::AutumnShrinePond
            | LiveWallpaperTheme::KyotoLanternShadowbox
            | LiveWallpaperTheme::AnimeSakuraMoon => SoundscapeTrack::SakuraKotoGarden,
            LiveWallpaperTheme::ObservableUniverse3D
            | LiveWallpaperTheme::LiveNightEarthGlobe
            | LiveWallpaperTheme::InteractiveSolarOrrery
            | LiveWallpaperTheme::ConstellationStarAtlas
            | LiveWallpaperTheme::CosmicNebulaStarfield => SoundscapeTrack::StarlightDrift,
            LiveWallpaperTheme::PaperTheaterLighthouse
            | LiveWallpaperTheme::SunsetSeaTrain
            | LiveWallpaperTheme::MidnightOceanSwell
            | LiveWallpaperTheme::EclipseQuietSea
            | LiveWallpaperTheme::LivingTidepool
            | LiveWallpaperTheme::SubmarinePortholeTrench => SoundscapeTrack::CoastalDuskPiano,
            LiveWallpaperTheme::CampfireWoodsMist
            | LiveWallpaperTheme::KintsugiSumi
            | LiveWallpaperTheme::VelvetFluidInk => SoundscapeTrack::CozyCampfire,
            _ => SoundscapeTrack::NightForestWind,
        },
        other => other,
    }
}

/// Decodes an uncompressed 16-bit PCM WAV file into stereo 44.1 kHz `i16` interleaved samples,
/// cleanly resampling lower/higher WAV sample rates (such as 24 kHz studio masters) without pitch shift.
pub fn decode_pcm16_wav(bytes: &[u8]) -> Option<Vec<i16>> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut audio_fmt = 0u16;
    let mut channels = 0u16;
    let mut src_rate = SAMPLE_RATE;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let sz = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(sz).min(bytes.len());
        if id == b"fmt " && payload_end - payload_start >= 16 {
            audio_fmt = u16::from_le_bytes([bytes[payload_start], bytes[payload_start + 1]]);
            channels = u16::from_le_bytes([bytes[payload_start + 2], bytes[payload_start + 3]]);
            src_rate = u32::from_le_bytes([
                bytes[payload_start + 4],
                bytes[payload_start + 5],
                bytes[payload_start + 6],
                bytes[payload_start + 7],
            ]);
            bits_per_sample =
                u16::from_le_bytes([bytes[payload_start + 14], bytes[payload_start + 15]]);
        } else if id == b"data" {
            data_slice = Some(&bytes[payload_start..payload_end]);
        }
        pos = payload_end + (sz & 1);
    }

    if audio_fmt != 1
        || bits_per_sample != 16
        || (channels != 1 && channels != 2)
        || src_rate < 8_000
        || src_rate > 192_000
    {
        return None;
    }
    let raw = data_slice?;
    if raw.len() < 4 {
        return None;
    }
    let cap_samples = MAX_CUSTOM_PCM_SAMPLES & !1;
    let raw_samples = if channels == 1 {
        raw.len().min(cap_samples)
    } else {
        (raw.len() / 2).min(cap_samples)
    };
    let mut stereo = Vec::with_capacity(raw_samples);
    if channels == 2 {
        for ch in raw.chunks_exact(2) {
            stereo.push(i16::from_le_bytes([ch[0], ch[1]]));
            if stereo.len() >= cap_samples {
                break;
            }
        }
    } else {
        for ch in raw.chunks_exact(2) {
            let s = i16::from_le_bytes([ch[0], ch[1]]);
            stereo.push(s);
            stereo.push(s);
            if stereo.len() >= cap_samples {
                break;
            }
        }
    }
    stereo.truncate(stereo.len() & !1);
    if stereo.len() < 4 {
        return None;
    }
    if src_rate == SAMPLE_RATE {
        return Some(stereo);
    }
    // High-quality linear stereo resampler to 44.1 kHz
    let src_frames = stereo.len() / 2;
    let dst_frames = (((src_frames as u64) * (SAMPLE_RATE as u64) / (src_rate as u64)) as usize)
        .min(cap_samples / 2);
    if dst_frames < 2 {
        return None;
    }
    let mut out = Vec::with_capacity(dst_frames * 2);
    let step = (src_frames as f64) / (dst_frames as f64);
    for i in 0..dst_frames {
        let fpos = (i as f64) * step;
        let idx0 = (fpos as usize).min(src_frames - 1);
        let idx1 = (idx0 + 1) % src_frames;
        let frac = (fpos - idx0 as f64) as f32;
        let l0 = stereo[idx0 * 2] as f32;
        let r0 = stereo[idx0 * 2 + 1] as f32;
        let l1 = stereo[idx1 * 2] as f32;
        let r1 = stereo[idx1 * 2 + 1] as f32;
        out.push((l0 + (l1 - l0) * frac).clamp(-32767.0, 32767.0) as i16);
        out.push((r0 + (r1 - r0) * frac).clamp(-32767.0, 32767.0) as i16);
    }
    Some(out)
}

/// Media Foundation stream format metadata queried after `SetCurrentMediaType`.
#[derive(Clone, Copy, Debug)]
struct MfAudioFormat {
    src_rate: u32,
    src_channels: u16,
    src_bits: u16,
    is_float: bool,
}

unsafe fn configure_and_read_mf_reader(path: &Path) -> Option<(IMFSourceReader, MfAudioFormat)> {
    let url = HSTRING::from(path.as_os_str());
    let reader = MFCreateSourceReaderFromURL(&url, None).ok()?;
    let stream_idx = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
    reader.SetStreamSelection(stream_idx, true).ok()?;

    // Request uncompressed PCM without locking sample rate/channel count so 48 kHz, 96 kHz,
    // mono, stereo, and 5.1 MP3/M4A/AAC/FLAC/WAV files all negotiate cleanly.
    let mt16 = MFCreateMediaType().ok()?;
    mt16.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
    mt16.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
    mt16.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
    if reader.SetCurrentMediaType(stream_idx, None, &mt16).is_err() {
        let mt_pcm = MFCreateMediaType().ok()?;
        mt_pcm.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
        mt_pcm.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
        if reader.SetCurrentMediaType(stream_idx, None, &mt_pcm).is_err() {
            let mt_flt = MFCreateMediaType().ok()?;
            mt_flt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
            mt_flt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).ok()?;
            reader.SetCurrentMediaType(stream_idx, None, &mt_flt).ok()?;
        }
    }
    let fmt = read_mf_audio_format(&reader)?;
    Some((reader, fmt))
}

unsafe fn read_mf_audio_format(reader: &IMFSourceReader) -> Option<MfAudioFormat> {
    let cur = reader
        .GetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32)
        .ok()?;
    let src_channels = cur
        .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
        .unwrap_or(2)
        .clamp(1, 8) as u16;
    let src_rate = cur
        .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
        .unwrap_or(SAMPLE_RATE)
        .clamp(8_000, 192_000);
    let src_bits = cur
        .GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)
        .unwrap_or(16) as u16;
    let is_float = cur
        .GetGUID(&MF_MT_SUBTYPE)
        .map(|g| g == MFAudioFormat_Float)
        .unwrap_or(false);
    if !matches!(src_bits, 16 | 24 | 32) {
        return None;
    }
    Some(MfAudioFormat {
        src_rate,
        src_channels,
        src_bits,
        is_float,
    })
}

/// Converts a raw decoded Media Foundation PCM/Float audio buffer into stereo `f32` frames in `[-32768, 32767]`,
/// then resamples continuously to `44_100 Hz` stereo `i16` into `dst`.
fn decode_and_resample_mf_bytes(
    raw: &[u8],
    fmt: MfAudioFormat,
    prev_frame: &mut [f32; 2],
    has_prev: &mut bool,
    resample_pos: &mut f64,
    mut push_stereo: impl FnMut(i16, i16),
) -> usize {
    let bps = (fmt.src_bits as usize) / 8;
    let chs = fmt.src_channels as usize;
    let frame_bytes = bps.saturating_mul(chs);
    if frame_bytes == 0 || raw.len() < frame_bytes {
        return 0;
    }

    let ratio = (fmt.src_rate as f64) / (SAMPLE_RATE as f64);
    let mut emitted_frames = 0usize;

    for frame in raw.chunks_exact(frame_bytes) {
        let read_ch = |c: usize| -> f32 {
            let off = c * bps;
            match (fmt.src_bits, fmt.is_float) {
                (16, false) => i16::from_le_bytes([frame[off], frame[off + 1]]) as f32,
                (24, false) => {
                    let s24 = i32::from_le_bytes([0, frame[off], frame[off + 1], frame[off + 2]]) >> 8;
                    (s24 as f32) / 256.0
                }
                (32, false) => {
                    let s32 = i32::from_le_bytes([
                        frame[off],
                        frame[off + 1],
                        frame[off + 2],
                        frame[off + 3],
                    ]);
                    (s32 as f32) / 65536.0
                }
                (32, true) => {
                    let f = f32::from_le_bytes([
                        frame[off],
                        frame[off + 1],
                        frame[off + 2],
                        frame[off + 3],
                    ]);
                    if f.is_finite() {
                        (f * 32767.0).clamp(-32767.0, 32767.0)
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            }
        };

        let cur = match chs {
            1 => {
                let s = read_ch(0);
                [s, s]
            }
            2 => [read_ch(0), read_ch(1)],
            _ => {
                // Clean fold-down for 5.1/multi-channel audio (FL, FR, FC)
                let fl = read_ch(0);
                let fr = read_ch(1);
                let fc = read_ch(2);
                [
                    (fl * 0.72 + fc * 0.45).clamp(-32767.0, 32767.0),
                    (fr * 0.72 + fc * 0.45).clamp(-32767.0, 32767.0),
                ]
            }
        };

        if fmt.src_rate == SAMPLE_RATE {
            push_stereo(
                cur[0].clamp(-32767.0, 32767.0) as i16,
                cur[1].clamp(-32767.0, 32767.0) as i16,
            );
            emitted_frames += 1;
        } else if !*has_prev {
            *prev_frame = cur;
            *has_prev = true;
            *resample_pos = 0.0;
        } else {
            while *resample_pos < 1.0 {
                let frac = *resample_pos as f32;
                let l = prev_frame[0] + (cur[0] - prev_frame[0]) * frac;
                let r = prev_frame[1] + (cur[1] - prev_frame[1]) * frac;
                push_stereo(
                    l.clamp(-32767.0, 32767.0) as i16,
                    r.clamp(-32767.0, 32767.0) as i16,
                );
                emitted_frames += 1;
                *resample_pos += ratio;
            }
            *resample_pos -= 1.0;
            *prev_frame = cur;
        }
    }

    emitted_frames
}

/// Real-time streaming Media Foundation audio decoder for user-selected Browse Audio files.
///
/// Guarantees:
/// - **Unlimited track length** (plays 5-minute songs or 3-hour mixes without any 4-minute cutoff).
/// - **Tiny memory footprint** (< 256 KB ring buffer instead of 42 MB decoded PCM in RAM).
/// - **Seamless looping** (rewinds via `SetCurrentPosition(0)` or cleanly reopens on EOF).
/// - **Exact pause/resume** (pausing for YouTube/games/mute keeps exact position; never restarts from 00:00).
struct CustomAudioStream {
    path: String,
    reader: Option<IMFSourceReader>,
    fmt: MfAudioFormat,
    pending: VecDeque<i16>,
    prev_frame: [f32; 2],
    has_prev: bool,
    resample_pos: f64,
    frames_since_rewind: usize,
    played_frames_44k: u64,
    consecutive_errors: u8,
    com_owned: bool,
    mf_owned: bool,
}

impl CustomAudioStream {
    fn open(path: &Path) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        unsafe {
            let com_owned = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let mf_owned = MFStartup(MF_VERSION, MFSTARTUP_LITE).is_ok();
            if !mf_owned {
                if com_owned {
                    CoUninitialize();
                }
                return None;
            }
            match configure_and_read_mf_reader(path) {
                Some((reader, fmt)) => Some(Self {
                    path: path.to_string_lossy().into_owned(),
                    reader: Some(reader),
                    fmt,
                    pending: VecDeque::with_capacity(BUFFER_FRAMES * 4),
                    prev_frame: [0.0; 2],
                    has_prev: false,
                    resample_pos: 0.0,
                    frames_since_rewind: 0,
                    played_frames_44k: 0,
                    consecutive_errors: 0,
                    com_owned,
                    mf_owned,
                }),
                None => {
                    let _ = MFShutdown();
                    if com_owned {
                        CoUninitialize();
                    }
                    None
                }
            }
        }
    }

    fn reopen_reader(&mut self) -> bool {
        self.reader = None;
        self.has_prev = false;
        self.resample_pos = 0.0;
        self.frames_since_rewind = 0;
        let path = Path::new(&self.path);
        if !path.is_file() {
            return false;
        }
        unsafe {
            if let Some((reader, fmt)) = configure_and_read_mf_reader(path) {
                self.reader = Some(reader);
                self.fmt = fmt;
                true
            } else {
                false
            }
        }
    }

    fn rewind_to_start(&mut self) -> bool {
        self.has_prev = false;
        self.resample_pos = 0.0;
        if self.frames_since_rewind > 0 {
            if let Some(ref reader) = self.reader {
                let zero = PROPVARIANT::from(0i64);
                let ok = unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &zero).is_ok() };
                if ok {
                    self.frames_since_rewind = 0;
                    return true;
                }
            }
        }
        self.reopen_reader()
    }

    /// Reads and decodes one Media Foundation sample into `self.pending`.
    /// Returns `true` if streaming should continue, `false` if the stream cannot produce audio.
    fn pump_once(&mut self) -> bool {
        let Some(reader) = self.reader.as_ref() else {
            return self.reopen_reader();
        };

        let mut flags = 0u32;
        let mut sample_opt = None;
        let read_res = unsafe {
            reader.ReadSample(
                MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample_opt),
            )
        };

        if read_res.is_err() || (flags & 0x1) != 0 {
            // Transient decode / reader error (MF_SOURCE_READERF_ERROR) — reopen cleanly.
            self.consecutive_errors = self.consecutive_errors.saturating_add(1);
            if self.consecutive_errors > 3 {
                return false;
            }
            return self.reopen_reader();
        }

        if (flags & 0x10) != 0 {
            // MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED
            if let Some(new_fmt) = unsafe { read_mf_audio_format(reader) } {
                self.fmt = new_fmt;
                self.has_prev = false;
                self.resample_pos = 0.0;
            }
        }

        if let Some(sample) = sample_opt {
            unsafe {
                if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    let mut cur_len = 0u32;
                    if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() {
                        if !ptr.is_null() && cur_len > 0 {
                            let raw = std::slice::from_raw_parts(ptr, cur_len as usize);
                            let emitted = decode_and_resample_mf_bytes(
                                raw,
                                self.fmt,
                                &mut self.prev_frame,
                                &mut self.has_prev,
                                &mut self.resample_pos,
                                |l, r| {
                                    self.pending.push_back(l);
                                    self.pending.push_back(r);
                                },
                            );
                            if emitted > 0 {
                                self.frames_since_rewind =
                                    self.frames_since_rewind.saturating_add(emitted);
                                self.consecutive_errors = 0;
                            }
                        }
                        let _ = buf.Unlock();
                    }
                }
            }
        }

        if (flags & 0x2) != 0 {
            // MF_SOURCE_READERF_ENDOFSTREAM — seamless loop back to 00:00
            let had_audio = self.frames_since_rewind > 0;
            if !self.rewind_to_start() {
                return false;
            }
            if !had_audio {
                self.consecutive_errors = self.consecutive_errors.saturating_add(1);
                if self.consecutive_errors >= 2 {
                    return false;
                }
            }
        }

        true
    }

    fn fill_block(
        &mut self,
        out: &mut [i16],
        gain: &mut f32,
        target_gain: f32,
        gain_slew: f32,
    ) -> bool {
        let mut pumps = 0usize;
        while self.pending.len() < out.len() && pumps < 128 {
            pumps += 1;
            if !self.pump_once() {
                break;
            }
        }
        if self.pending.len() < 2 {
            out.fill(0);
            return false;
        }
        for frame in out.chunks_exact_mut(2) {
            *gain += (target_gain - *gain) * gain_slew;
            let l = self.pending.pop_front().unwrap_or(0) as f32;
            let r = self.pending.pop_front().unwrap_or(0) as f32;
            frame[0] = (l * *gain).clamp(-32767.0, 32767.0) as i16;
            frame[1] = (r * *gain).clamp(-32767.0, 32767.0) as i16;
            self.played_frames_44k = self.played_frames_44k.saturating_add(1);
        }
        true
    }
}

impl Drop for CustomAudioStream {
    fn drop(&mut self) {
        // Always release the COM IMFSourceReader BEFORE MFShutdown / CoUninitialize!
        self.reader = None;
        unsafe {
            if self.mf_owned {
                let _ = MFShutdown();
            }
            if self.com_owned {
                CoUninitialize();
            }
        }
    }
}

/// Decodes ANY local audio file supported by Windows Media Foundation (`.mp3`, `.m4a`, `.aac`,
/// `.wav`, `.flac`, `.wma`) into 44.1 kHz stereo 16-bit PCM for seamless looping.
pub fn decode_audio_file_pcm(path: &Path) -> Option<Vec<i16>> {
    if !path.is_file() {
        return None;
    }
    // Fast-path uncompressed PCM WAV without COM/MF overhead (cap at 64 MB so huge WAVs stream safely via MF)
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("wav"))
        .unwrap_or(false)
        && fs::metadata(path).map(|m| m.len() <= 64 * 1024 * 1024).unwrap_or(false)
    {
        if let Ok(bytes) = fs::read(path) {
            if let Some(pcm) = decode_pcm16_wav(&bytes) {
                return Some(pcm);
            }
        }
    }

    // Native Windows Media Foundation IMFSourceReader decode (MP3 / M4A / AAC / FLAC / WMA)
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let mf_ok = MFStartup(MF_VERSION, MFSTARTUP_LITE).is_ok();
        let res = (|| -> Option<Vec<i16>> {
            if !mf_ok {
                return None;
            }
            let (reader, mut fmt) = configure_and_read_mf_reader(path)?;
            let mut prev_frame = [0.0f32; 2];
            let mut has_prev = false;
            let mut resample_pos = 0.0f64;

            let mut out: Vec<i16> = Vec::with_capacity(SAMPLE_RATE as usize * 2 * 16);
            loop {
                let mut flags = 0u32;
                let mut sample_opt = None;
                if reader
                    .ReadSample(
                        MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                        0,
                        None,
                        Some(&mut flags),
                        None,
                        Some(&mut sample_opt),
                    )
                    .is_err()
                {
                    break;
                }
                if (flags & 0x10) != 0 {
                    if let Some(new_fmt) = read_mf_audio_format(&reader) {
                        fmt = new_fmt;
                        has_prev = false;
                        resample_pos = 0.0;
                    }
                }
                if let Some(sample) = sample_opt {
                    if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                        let mut ptr: *mut u8 = std::ptr::null_mut();
                        let mut cur_len = 0u32;
                        if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() {
                            if !ptr.is_null() && cur_len > 0 {
                                let raw = std::slice::from_raw_parts(ptr, cur_len as usize);
                                decode_and_resample_mf_bytes(
                                    raw,
                                    fmt,
                                    &mut prev_frame,
                                    &mut has_prev,
                                    &mut resample_pos,
                                    |l, r| {
                                        if out.len() + 2 <= MAX_CUSTOM_PCM_SAMPLES {
                                            out.push(l);
                                            out.push(r);
                                        }
                                    },
                                );
                            }
                            let _ = buf.Unlock();
                        }
                    }
                }
                if (flags & 0x3) != 0 || out.len() >= MAX_CUSTOM_PCM_SAMPLES {
                    // MF_SOURCE_READERF_ERROR | MF_SOURCE_READERF_ENDOFSTREAM
                    break;
                }
            }
            drop(reader);
            out.truncate(out.len() & !1);
            if out.len() >= 4 {
                // Smooth 30ms fade-in/out on custom tracks so loop boundaries never click
                let fade = (SAMPLE_RATE as usize * 30 / 1000).min(out.len() / 8);
                let total_frames = out.len() / 2;
                for i in 0..fade {
                    let g = (i as f32) / (fade as f32);
                    out[i * 2] = ((out[i * 2] as f32) * g) as i16;
                    out[i * 2 + 1] = ((out[i * 2 + 1] as f32) * g) as i16;
                    let j = total_frames - 1 - i;
                    out[j * 2] = ((out[j * 2] as f32) * g) as i16;
                    out[j * 2 + 1] = ((out[j * 2 + 1] as f32) * g) as i16;
                }
                Some(out)
            } else {
                None
            }
        })();
        if mf_ok {
            let _ = MFShutdown();
        }
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

/// Resolves the directory containing bundled free studio WAV tracks:
/// 1. `<exe_dir>\Audio` (Setup `.exe` and Portable `.zip` installs)
/// 2. `<exe_dir>\assets\audio` (running `AutumnDeck.exe` directly from repo root)
/// 3. `<CARGO_MANIFEST_DIR>\assets\audio` (debug/test builds)
pub fn resolve_bundled_audio_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(base) = exe.parent() {
            let bundled = base.join("Audio");
            if bundled.is_dir() {
                return Some(bundled);
            }
            let repo_assets = base.join("assets").join("audio");
            if repo_assets.is_dir() {
                return Some(repo_assets);
            }
        }
    }
    #[cfg(any(debug_assertions, test))]
    {
        let dev_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("audio");
        if dev_dir.is_dir() {
            return Some(dev_dir);
        }
    }
    None
}

fn try_load_bundled_audio_file(track: SoundscapeTrack) -> Option<Vec<i16>> {
    if (track as u8) < 5 || track == SoundscapeTrack::CustomFile {
        return None;
    }
    let dir = resolve_bundled_audio_dir()?;
    for ext in ["wav", "mp3", "m4a"] {
        let path = dir.join(format!("{}.{}", track.as_str(), ext));
        if path.is_file() {
            if let Some(pcm) = decode_audio_file_pcm(&path) {
                return Some(pcm);
            }
        }
    }
    None
}

/// Smooth, zero-harshness multi-pole stereo ambient DSP generator (with external WAV/MP3 streaming).
pub struct AmbientDsp {
    rng: u64,
    phase: f64,
    pink_l: [f32; 7],
    pink_r: [f32; 7],
    // Cascaded 2-pole warm low-pass states for silky non-fatiguing acoustics
    lp1_l: f32,
    lp1_r: f32,
    lp2_l: f32,
    lp2_r: f32,
    hp_l: f32,
    hp_r: f32,
    crackle_env_l: f32,
    crackle_env_r: f32,
    crackle_lp_l: f32,
    crackle_lp_r: f32,
    gain: f32,
    wav_track: SoundscapeTrack,
    wav_custom_path: String,
    wav_pcm: Option<Vec<i16>>,
    wav_cursor: usize,
    custom_stream: Option<CustomAudioStream>,
    last_custom_retry: Option<Instant>,
}

impl AmbientDsp {
    pub fn new() -> Self {
        Self {
            rng: 0x9E37_79B9_7F4A_7C15,
            phase: 0.0,
            pink_l: [0.0; 7],
            pink_r: [0.0; 7],
            lp1_l: 0.0,
            lp1_r: 0.0,
            lp2_l: 0.0,
            lp2_r: 0.0,
            hp_l: 0.0,
            hp_r: 0.0,
            crackle_env_l: 0.0,
            crackle_env_r: 0.0,
            crackle_lp_l: 0.0,
            crackle_lp_r: 0.0,
            gain: 0.0,
            wav_track: SoundscapeTrack::Off,
            wav_custom_path: String::new(),
            wav_pcm: None,
            wav_cursor: 0,
            custom_stream: None,
            last_custom_retry: None,
        }
    }

    /// Releases open custom audio streams & cached PCM and resets cursor to 00:00.
    /// Called ONLY when the user turns Soundscapes Off (never when paused by YouTube/games/mute!).
    pub fn unload_audio(&mut self) {
        self.custom_stream = None;
        self.wav_pcm = None;
        self.wav_custom_path.clear();
        self.wav_track = SoundscapeTrack::Off;
        self.wav_cursor = 0;
        self.gain = 0.0;
        self.last_custom_retry = None;
    }

    /// Smoothly fades the currently active audio down to 0.0 WITHOUT resetting playback position
    /// or dropping the loaded custom stream / PCM buffer, so resuming after YouTube or games
    /// continues from the exact millisecond it paused.
    pub fn render_pause_fade(&mut self, out: &mut [i16]) {
        let gain_slew = 0.0024f32;
        if let Some(ref mut stream) = self.custom_stream {
            let _ = stream.fill_block(out, &mut self.gain, 0.0, gain_slew);
            return;
        }
        if let Some(ref pcm) = self.wav_pcm {
            let total = pcm.len() & !1;
            if total >= 2 {
                for frame in out.chunks_exact_mut(2) {
                    self.gain += (0.0 - self.gain) * gain_slew;
                    let sl = (pcm[self.wav_cursor] as f32) * self.gain;
                    let sr = (pcm[self.wav_cursor + 1] as f32) * self.gain;
                    self.wav_cursor += 2;
                    if self.wav_cursor >= total {
                        self.wav_cursor = 0;
                    }
                    frame[0] = sl.clamp(-32767.0, 32767.0) as i16;
                    frame[1] = sr.clamp(-32767.0, 32767.0) as i16;
                }
                return;
            }
        }
        self.gain = 0.0;
        out.fill(0);
    }

    fn load_custom_source(&mut self, path_str: &str) {
        self.custom_stream = None;
        self.wav_pcm = None;
        self.wav_cursor = 0;
        let p = path_str.trim();
        if p.is_empty() {
            self.last_custom_retry = None;
            return;
        }
        let path = Path::new(p);
        if let Some(stream) = CustomAudioStream::open(path) {
            self.custom_stream = Some(stream);
            self.last_custom_retry = None;
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("wav"))
            .unwrap_or(false)
        {
            // Fallback for Windows N editions without Media Foundation codecs on pure PCM WAVs
            if let Ok(bytes) = fs::read(path) {
                self.wav_pcm = decode_pcm16_wav(&bytes);
            }
            self.last_custom_retry = if self.wav_pcm.is_some() {
                None
            } else {
                Some(Instant::now())
            };
        } else {
            self.last_custom_retry = Some(Instant::now());
        }
    }

    #[inline]
    fn next_rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 40) as f32 / ((1u32 << 23) as f32)) - 1.0
    }

    #[inline]
    fn pink_step(state: &mut [f32; 7], white: f32) -> f32 {
        state[0] = 0.99886 * state[0] + white * 0.0555179;
        state[1] = 0.99332 * state[1] + white * 0.0750759;
        state[2] = 0.96900 * state[2] + white * 0.1538520;
        state[3] = 0.86650 * state[3] + white * 0.3104856;
        state[4] = 0.55000 * state[4] + white * 0.5329522;
        state[5] = -0.7616 * state[5] - white * 0.0168980;
        let out = state[0]
            + state[1]
            + state[2]
            + state[3]
            + state[4]
            + state[5]
            + state[6]
            + white * 0.5362;
        state[6] = white * 0.115926;
        out * 0.11
    }

    #[allow(dead_code)]
    pub fn render_block(&mut self, track: SoundscapeTrack, target_gain: f32, out: &mut [i16]) {
        self.render_block_with_custom(track, "", target_gain, out);
    }

    /// Fills `out` (length = `frames * 2`, interleaved stereo i16) with smooth gain ramping.
    pub fn render_block_with_custom(
        &mut self,
        track: SoundscapeTrack,
        custom_path: &str,
        target_gain: f32,
        out: &mut [i16],
    ) {
        let need_reload = self.wav_track != track
            || (track == SoundscapeTrack::CustomFile && self.wav_custom_path != custom_path);
        if need_reload {
            self.wav_track = track;
            self.wav_custom_path = if track == SoundscapeTrack::CustomFile {
                custom_path.to_string()
            } else {
                String::new()
            };
            if track == SoundscapeTrack::CustomFile {
                self.load_custom_source(custom_path);
            } else {
                self.custom_stream = None;
                self.last_custom_retry = None;
                self.wav_pcm = try_load_bundled_audio_file(track);
                self.wav_cursor = 0;
            }
        } else if track == SoundscapeTrack::CustomFile
            && self.custom_stream.is_none()
            && self.wav_pcm.is_none()
            && !custom_path.trim().is_empty()
            && self
                .last_custom_retry
                .map(|t| t.elapsed() >= Duration::from_secs(2))
                .unwrap_or(true)
        {
            // Auto-retry transient open failures (e.g., OneDrive hydration / brief file lock)
            self.load_custom_source(custom_path);
        }

        let dt = 1.0f32 / (SAMPLE_RATE as f32);
        let gain_slew = 0.0012f32;

        if let Some(ref mut stream) = self.custom_stream {
            if stream.fill_block(out, &mut self.gain, target_gain, gain_slew) {
                return;
            }
            // Stream died (e.g., file moved/locked mid-playback) — release and retry in 2s
            self.custom_stream = None;
            self.last_custom_retry = Some(Instant::now());
            return;
        }

        if let Some(ref pcm) = self.wav_pcm {
            let total = pcm.len() & !1;
            if total >= 2 {
                for frame in out.chunks_exact_mut(2) {
                    self.gain += (target_gain - self.gain) * gain_slew;
                    let sl = (pcm[self.wav_cursor] as f32) * self.gain;
                    let sr = (pcm[self.wav_cursor + 1] as f32) * self.gain;
                    self.wav_cursor += 2;
                    if self.wav_cursor >= total {
                        self.wav_cursor = 0;
                    }
                    frame[0] = sl.clamp(-32767.0, 32767.0) as i16;
                    frame[1] = sr.clamp(-32767.0, 32767.0) as i16;
                }
                return;
            }
        }

        for frame in out.chunks_exact_mut(2) {
            self.gain += (target_gain - self.gain) * gain_slew;
            self.phase += dt as f64;
            let t = self.phase as f32;

            let wl = self.next_rand();
            let wr = self.next_rand();
            let pl = Self::pink_step(&mut self.pink_l, wl);
            let pr = Self::pink_step(&mut self.pink_r, wr);

            let (sl, sr) = match track {
                SoundscapeTrack::Off | SoundscapeTrack::CustomFile => (0.0, 0.0),
                SoundscapeTrack::RainOnGlass | SoundscapeTrack::AutoScene => {
                    // Silky velvet rain bed: 2-pole warm LP (~1.8 kHz) + gentle HP (~140 Hz), ZERO sine beeps!
                    self.lp1_l += (pl - self.lp1_l) * 0.16;
                    self.lp1_r += (pr - self.lp1_r) * 0.16;
                    self.lp2_l += (self.lp1_l - self.lp2_l) * 0.22;
                    self.lp2_r += (self.lp1_r - self.lp2_r) * 0.22;
                    self.hp_l += (self.lp2_l - self.hp_l) * 0.015;
                    self.hp_r += (self.lp2_r - self.hp_r) * 0.015;
                    let rain_l = self.lp2_l - self.hp_l * 0.72;
                    let rain_r = self.lp2_r - self.hp_r * 0.72;
                    let swell = 0.86 + 0.14 * (t * 0.14).sin();
                    (rain_l * 0.62 * swell, rain_r * 0.62 * swell)
                }
                SoundscapeTrack::CozyCampfire => {
                    // Deep warm hearth glow (2-pole ~280 Hz rumble) + soft muffled wooden embers (never harsh pops)
                    self.lp1_l += (pl - self.lp1_l) * 0.032;
                    self.lp1_r += (pr - self.lp1_r) * 0.032;
                    self.lp2_l += (self.lp1_l - self.lp2_l) * 0.055;
                    self.lp2_r += (self.lp1_r - self.lp2_r) * 0.055;
                    let flicker = 0.84 + 0.16 * (t * 0.85).sin() * (t * 0.37).cos();
                    if self.crackle_env_l < 0.001 && wl > 0.9991 {
                        self.crackle_env_l = 0.12;
                    }
                    if self.crackle_env_r < 0.001 && wr > 0.9991 {
                        self.crackle_env_r = 0.12;
                    }
                    self.crackle_lp_l += (pl - self.crackle_lp_l) * 0.24;
                    self.crackle_lp_r += (pr - self.crackle_lp_r) * 0.24;
                    let cl = self.crackle_lp_l * self.crackle_env_l;
                    let cr = self.crackle_lp_r * self.crackle_env_r;
                    self.crackle_env_l *= 0.992;
                    self.crackle_env_r *= 0.992;
                    (
                        self.lp2_l * 1.10 * flicker + cl,
                        self.lp2_r * 1.10 * flicker + cr,
                    )
                }
                SoundscapeTrack::NightForestWind => {
                    // Soft rolling meadow breeze (2-pole swept warm LP, ZERO 4280 Hz mosquito cricket!)
                    let lfo_l = 0.014 + 0.042 * (0.5 + 0.5 * (t * 0.13).sin());
                    let lfo_r = 0.014 + 0.042 * (0.5 + 0.5 * (t * 0.11 + 1.4).sin());
                    self.lp1_l += (pl - self.lp1_l) * lfo_l;
                    self.lp1_r += (pr - self.lp1_r) * lfo_r;
                    self.lp2_l += (self.lp1_l - self.lp2_l) * 0.06;
                    self.lp2_r += (self.lp1_r - self.lp2_r) * 0.06;
                    self.hp_l += (self.lp2_l - self.hp_l) * 0.006;
                    self.hp_r += (self.lp2_r - self.hp_r) * 0.006;
                    (
                        (self.lp2_l - self.hp_l) * 0.92,
                        (self.lp2_r - self.hp_r) * 0.92,
                    )
                }
                // Clean, noise-free musical synthesis fallback (used only if bundled Audio\ WAVs are absent)
                SoundscapeTrack::GhibliFeltPiano => {
                    // Tender Fmaj9 -> Cmaj9 -> Dm9 -> Bbmaj7 felt-piano arpeggio + smooth phase-safe bass
                    const PROG: [[f32; 4]; 4] = [
                        [174.61, 220.00, 261.63, 329.63],
                        [130.81, 196.00, 246.94, 293.66],
                        [146.83, 220.00, 261.63, 329.63],
                        [116.54, 174.61, 220.00, 261.63],
                    ];
                    let step = (t / 0.85) as usize;
                    let local_t = t % 0.85;
                    let bar_t = t % 3.4;
                    let chord = &PROG[(step / 4) % 4];
                    let note_hz = chord[step % 4] * if (step % 8) >= 4 { 2.0 } else { 1.0 };
                    let atk = (local_t / 0.018).min(1.0);
                    let rel = ((0.85 - local_t) / 0.06).clamp(0.0, 1.0);
                    let env = atk * rel * (-local_t * 2.1).exp();
                    let felt = ((local_t * note_hz * TAU).sin() * 0.76
                        + (local_t * note_hz * 2.0 * TAU).sin() * 0.16 * (-local_t * 3.5).exp())
                        * env
                        * 0.22;
                    let bass_env =
                        (bar_t / 0.12).min(1.0) * ((3.4 - bar_t) / 0.12).clamp(0.0, 1.0);
                    let bass = (bar_t * chord[0] * 0.5 * TAU).sin() * bass_env * 0.11;
                    let pan = 0.35 + ((step % 4) as f32) * 0.10;
                    (felt * (1.0 - pan * 0.4) + bass, felt * (0.6 + pan * 0.4) + bass)
                }
                SoundscapeTrack::LofiRainRhodes => {
                    // Warm Fender Rhodes ninth chords (zero harsh noise bed, smooth bar transitions)
                    const RHODES_PROG: [[f32; 3]; 4] = [
                        [220.00, 261.63, 329.63],
                        [196.00, 246.94, 293.66],
                        [174.61, 220.00, 261.63],
                        [164.81, 196.00, 246.94],
                    ];
                    let bar = ((t / 3.2) as usize) % 4;
                    let bt = t % 3.2;
                    let env = (bt / 0.03).min(1.0)
                        * ((3.2 - bt) / 0.12).clamp(0.0, 1.0)
                        * (-bt * 0.65).exp();
                    let ch = &RHODES_PROG[bar];
                    let pan_lfo = 0.5 + 0.18 * (t * 2.1).sin();
                    let tone = ((bt * ch[0] * TAU).sin()
                        + (bt * ch[1] * TAU).sin() * 0.8
                        + (bt * ch[2] * TAU).sin() * 0.65
                        + (bt * ch[0] * 2.0 * TAU).sin() * 0.14 * (-bt * 2.4).exp())
                        * env
                        * 0.11;
                    (tone * (1.0 - pan_lfo * 0.28), tone * (0.72 + pan_lfo * 0.28))
                }
                SoundscapeTrack::SakuraKotoGarden => {
                    // Japanese pentatonic silk pluck (clean harmonics, zero static hiss)
                    const KOTO: [f32; 6] = [293.66, 329.63, 392.00, 440.00, 587.33, 440.00];
                    let step = (t / 0.72) as usize;
                    let lt = t % 0.72;
                    let f = KOTO[(step * 5 + (step / 4)) % 6];
                    let env = (lt / 0.008).min(1.0)
                        * ((0.72 - lt) / 0.05).clamp(0.0, 1.0)
                        * (-lt * 2.6).exp();
                    let pluck = ((lt * f * TAU).sin()
                        + 0.30 * (lt * f * 2.0 * TAU).sin() * (-lt * 5.0).exp())
                        * env
                        * 0.19;
                    (pluck * 0.92, pluck * 1.08)
                }
                SoundscapeTrack::CoastalDuskPiano => {
                    // Reflective piano dyads with smooth fade-in/out (zero loud noise bed)
                    let lt = t % 3.5;
                    let bar = ((t / 3.5) as usize) % 4;
                    let freqs = [246.94f32, 220.00, 196.00, 293.66];
                    let f = freqs[bar];
                    let env = (lt / 0.025).min(1.0)
                        * ((3.5 - lt) / 0.14).clamp(0.0, 1.0)
                        * (-lt * 0.75).exp();
                    let piano = ((lt * f * TAU).sin()
                        + 0.55 * (lt * f * 1.5 * TAU).sin()
                        + 0.20 * (lt * f * 2.0 * TAU).sin() * (-lt * 2.2).exp())
                        * env
                        * 0.12;
                    (piano * 0.96, piano * 1.04)
                }
                SoundscapeTrack::StarlightDrift => {
                    // Pure lush harmonic celesta pad (zero static hiss)
                    let breath = 0.62 + 0.38 * (t * 0.11).sin();
                    let pad = ((t * 146.83 * TAU).sin() * 0.085
                        + (t * 220.00 * TAU).sin() * 0.058
                        + (t * 261.63 * TAU).sin() * 0.036
                        + (t * 329.63 * TAU).sin() * 0.022)
                        * breath;
                    (pad, pad * 0.96)
                }
            };

            let scale = 32767.0 * self.gain;
            frame[0] = (sl * scale).clamp(-32767.0, 32767.0) as i16;
            frame[1] = (sr * scale).clamp(-32767.0, 32767.0) as i16;
        }
    }
}

struct SoundscapeShared {
    track: AtomicU8,
    volume_pct: AtomicU8,
    suppressed: AtomicBool,
    shutdown: AtomicBool,
    custom_path: Mutex<String>,
}

/// Non-blocking owner for the background `waveOut` soundscape & custom music player thread.
pub struct SoundscapeEngine {
    shared: Arc<SoundscapeShared>,
    worker: Option<JoinHandle<()>>,
}

impl SoundscapeEngine {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(SoundscapeShared {
                track: AtomicU8::new(SoundscapeTrack::Off as u8),
                volume_pct: AtomicU8::new(35),
                suppressed: AtomicBool::new(false),
                shutdown: AtomicBool::new(false),
                custom_path: Mutex::new(String::new()),
            }),
            worker: None,
        }
    }

    #[allow(dead_code)]
    pub fn update(
        &mut self,
        selected: SoundscapeTrack,
        active_theme: LiveWallpaperTheme,
        volume_pct: u8,
        suppressed_by_game_or_media: bool,
    ) {
        self.update_with_custom(
            selected,
            active_theme,
            "",
            volume_pct,
            suppressed_by_game_or_media,
        );
    }

    pub fn update_with_custom(
        &mut self,
        selected: SoundscapeTrack,
        active_theme: LiveWallpaperTheme,
        custom_path: &str,
        volume_pct: u8,
        suppressed_by_game_or_media: bool,
    ) {
        let mut effective = resolve_effective_track(selected, active_theme);
        if effective == SoundscapeTrack::CustomFile && custom_path.trim().is_empty() {
            effective = SoundscapeTrack::Off;
        }
        if let Ok(mut cp) = self.shared.custom_path.lock() {
            if cp.as_str() != custom_path {
                *cp = custom_path.to_string();
            }
        }
        let vol = volume_pct.min(100);
        self.shared.track.store(effective as u8, Ordering::Release);
        self.shared.volume_pct.store(vol, Ordering::Release);
        self.shared
            .suppressed
            .store(suppressed_by_game_or_media, Ordering::Release);

        let want_audio =
            effective != SoundscapeTrack::Off && vol > 0 && !suppressed_by_game_or_media;
        if want_audio && self.worker.is_none() && !self.shared.shutdown.load(Ordering::Acquire) {
            let shared = Arc::clone(&self.shared);
            self.worker = thread::Builder::new()
                .name("AutumnSoundscape".to_string())
                .spawn(move || soundscape_worker_loop(shared))
                .ok();
        }
    }

    /// Non-blocking shutdown signal (safe during `WM_ENDSESSION` or before restoring taskbar on exit).
    pub fn signal_stop(&self) {
        self.shared.shutdown.store(true, Ordering::Release);
        self.shared
            .track
            .store(SoundscapeTrack::Off as u8, Ordering::Release);
    }

    pub fn stop(&mut self) {
        self.signal_stop();
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for SoundscapeEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Decides whether `soundscape_worker_loop` should tear down and reopen `WAVE_MAPPER` after
/// audio output errors or a stalled output device (e.g. headphone unplug, Bluetooth disconnect,
/// or Modern Standby sleep/wake).
pub(crate) fn should_reopen_wave_out(write_failed: bool, stalled_ticks: u16) -> bool {
    write_failed || stalled_ticks >= 60
}

#[inline]
fn is_hdr_done(hdr: &WAVEHDR) -> bool {
    // WAVEHDR is #[repr(packed(1))] (alignment 1), so volatile-reading the struct copy
    // is properly aligned and prevents the compiler from caching driver-mutated dwFlags.
    let copy = unsafe { std::ptr::read_volatile(hdr as *const WAVEHDR) };
    (copy.dwFlags & WHDR_DONE) != 0
}

fn soundscape_worker_loop(shared: Arc<SoundscapeShared>) {
    let mut dsp = AmbientDsp::new();
    let wfx = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * (CHANNELS as u32) * 2,
        nBlockAlign: CHANNELS * 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };

    let mut bufs: [Vec<i16>; NUM_BUFFERS] = [
        vec![0i16; BUFFER_FRAMES * (CHANNELS as usize)],
        vec![0i16; BUFFER_FRAMES * (CHANNELS as usize)],
        vec![0i16; BUFFER_FRAMES * (CHANNELS as usize)],
    ];

    let mut hwo: Option<HWAVEOUT> = None;
    let mut hdrs: Box<[WAVEHDR; NUM_BUFFERS]> = Box::new([WAVEHDR::default(); NUM_BUFFERS]);
    let mut in_flight = [false; NUM_BUFFERS];
    let mut idle_fade_ticks = 0u8;
    let mut stalled_ticks = 0u16;

    while !shared.shutdown.load(Ordering::Acquire) {
        let track = SoundscapeTrack::from_u8(shared.track.load(Ordering::Acquire));
        let vol = shared.volume_pct.load(Ordering::Acquire).min(100);
        let suppressed = shared.suppressed.load(Ordering::Acquire);
        let custom_path = if track == SoundscapeTrack::CustomFile {
            shared
                .custom_path
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let active = track != SoundscapeTrack::Off && vol > 0 && !suppressed;

        if !active {
            stalled_ticks = 0;
            if let Some(dev) = hwo {
                if idle_fade_ticks < 2 {
                    idle_fade_ticks += 1;
                    for i in 0..NUM_BUFFERS {
                        if !in_flight[i] || is_hdr_done(&hdrs[i]) {
                            if in_flight[i] {
                                unsafe {
                                    let _ = waveOutUnprepareHeader(
                                        dev,
                                        &mut hdrs[i],
                                        size_of::<WAVEHDR>() as u32,
                                    );
                                }
                                in_flight[i] = false;
                            }
                            // Fade smoothly WITHOUT resetting wav_cursor / custom_stream!
                            dsp.render_pause_fade(&mut bufs[i]);
                            hdrs[i] = WAVEHDR {
                                lpData: windows::core::PSTR(bufs[i].as_mut_ptr() as *mut u8),
                                dwBufferLength: (bufs[i].len() * 2) as u32,
                                ..Default::default()
                            };
                            unsafe {
                                if waveOutPrepareHeader(dev, &mut hdrs[i], size_of::<WAVEHDR>() as u32)
                                    == 0
                                {
                                    if waveOutWrite(dev, &mut hdrs[i], size_of::<WAVEHDR>() as u32)
                                        == 0
                                    {
                                        in_flight[i] = true;
                                    } else {
                                        let _ = waveOutUnprepareHeader(
                                            dev,
                                            &mut hdrs[i],
                                            size_of::<WAVEHDR>() as u32,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(35));
                    continue;
                }
                close_wave_out(dev, &mut hdrs, &mut in_flight);
                hwo = None;
                dsp.gain = 0.0;
            }
            // Only release the loaded audio stream & reset cursor when user explicitly sets Off.
            // While paused by YouTube / external media / fullscreen game / Mute, preserve exact position!
            if track == SoundscapeTrack::Off {
                dsp.unload_audio();
            }
            thread::sleep(Duration::from_millis(120));
            continue;
        }

        idle_fade_ticks = 0;
        if hwo.is_none() {
            let mut raw = HWAVEOUT::default();
            let rc = unsafe {
                waveOutOpen(
                    Some(&mut raw),
                    WAVE_MAPPER,
                    &wfx,
                    None,
                    None,
                    CALLBACK_NULL,
                )
            };
            if rc == 0 && !raw.0.is_null() {
                hwo = Some(raw);
                in_flight = [false; NUM_BUFFERS];
                stalled_ticks = 0;
            } else {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        }

        let Some(dev) = hwo else {
            continue;
        };
        let norm_v = (vol as f32) / 100.0;
        let target_gain = (norm_v * norm_v) * 0.72;

        let mut submitted = false;
        let mut write_failed = false;
        for i in 0..NUM_BUFFERS {
            let ready = !in_flight[i] || is_hdr_done(&hdrs[i]);
            if ready {
                if in_flight[i] {
                    unsafe {
                        let _ = waveOutUnprepareHeader(
                            dev,
                            &mut hdrs[i],
                            size_of::<WAVEHDR>() as u32,
                        );
                    }
                    in_flight[i] = false;
                }
                dsp.render_block_with_custom(track, &custom_path, target_gain, &mut bufs[i]);
                hdrs[i] = WAVEHDR {
                    lpData: windows::core::PSTR(bufs[i].as_mut_ptr() as *mut u8),
                    dwBufferLength: (bufs[i].len() * 2) as u32,
                    ..Default::default()
                };
                unsafe {
                    if waveOutPrepareHeader(dev, &mut hdrs[i], size_of::<WAVEHDR>() as u32) == 0 {
                        if waveOutWrite(dev, &mut hdrs[i], size_of::<WAVEHDR>() as u32) == 0 {
                            in_flight[i] = true;
                            submitted = true;
                        } else {
                            let _ = waveOutUnprepareHeader(
                                dev,
                                &mut hdrs[i],
                                size_of::<WAVEHDR>() as u32,
                            );
                            write_failed = true;
                            break;
                        }
                    } else {
                        write_failed = true;
                        break;
                    }
                }
            }
        }
        if submitted {
            stalled_ticks = 0;
        } else {
            stalled_ticks = stalled_ticks.saturating_add(1);
        }
        if should_reopen_wave_out(write_failed, stalled_ticks) {
            close_wave_out(dev, &mut hdrs, &mut in_flight);
            hwo = None;
            stalled_ticks = 0;
            thread::sleep(Duration::from_millis(320));
            continue;
        }
        thread::sleep(Duration::from_millis(if submitted { 18 } else { 25 }));
    }

    if let Some(dev) = hwo {
        close_wave_out(dev, &mut hdrs, &mut in_flight);
    }
    dsp.unload_audio();
}

fn close_wave_out(
    dev: HWAVEOUT,
    hdrs: &mut [WAVEHDR; NUM_BUFFERS],
    in_flight: &mut [bool; NUM_BUFFERS],
) {
    unsafe {
        let _ = waveOutReset(dev);
        for i in 0..NUM_BUFFERS {
            if in_flight[i] {
                let _ = waveOutUnprepareHeader(dev, &mut hdrs[i], size_of::<WAVEHDR>() as u32);
                in_flight[i] = false;
            }
        }
        let _ = waveOutClose(dev);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_roundtrip_and_scene_sync_resolution() {
        for &t in &SoundscapeTrack::ALL {
            assert_eq!(SoundscapeTrack::from_str(t.as_str()), t);
            assert_eq!(SoundscapeTrack::from_u8(t as u8), t);
            assert!(!t.label().is_empty());
        }
        assert_eq!(SoundscapeTrack::from_str("custom_file"), SoundscapeTrack::CustomFile);
        // Legacy aliases still migrate cleanly
        assert_eq!(SoundscapeTrack::from_str("tourbillon_tick"), SoundscapeTrack::SakuraKotoGarden);
        assert_eq!(SoundscapeTrack::from_str("deep_space_drone"), SoundscapeTrack::StarlightDrift);

        // Selected tracks play smoothly
        assert_eq!(
            resolve_effective_track(SoundscapeTrack::GhibliFeltPiano, LiveWallpaperTheme::None),
            SoundscapeTrack::GhibliFeltPiano
        );

        // AutoScene picks fitting ambient/musical beds for active scenes
        assert_eq!(
            resolve_effective_track(
                SoundscapeTrack::AutoScene,
                LiveWallpaperTheme::MidnightRainyAlley,
            ),
            SoundscapeTrack::LofiRainRhodes
        );
        assert_eq!(
            resolve_effective_track(
                SoundscapeTrack::AutoScene,
                LiveWallpaperTheme::LiveNightEarthGlobe,
            ),
            SoundscapeTrack::StarlightDrift
        );
    }

    #[test]
    fn ambient_dsp_renders_finite_bounded_stereo_audio_for_every_track() {
        let mut dsp = AmbientDsp::new();
        let mut buf = vec![0i16; 1024];
        for &track in &SoundscapeTrack::ALL {
            dsp.render_block(track, 0.5, &mut buf);
            if track == SoundscapeTrack::Off {
                assert!(buf.iter().all(|&s| s == 0));
            } else {
                let peak = buf.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
                assert!(peak > 0, "Track {:?} produced silence", track);
                assert!(peak <= 32767);
            }
        }
    }

    #[test]
    fn decode_pcm16_wav_parses_and_resamples_stereo_pcm() {
        // Minimal valid 16-bit stereo PCM WAV at 24 kHz (4 frames -> resampled cleanly to 44.1 kHz)
        let mut wav = Vec::new();
        let data_bytes: u32 = 4 * 4;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&2u16.to_le_bytes()); // Stereo
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&(24_000u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for s in [1000i16, -1000, 2000, -2000, 1500, -1500, 500, -500] {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let pcm = decode_pcm16_wav(&wav).expect("valid 24kHz WAV must decode & resample");
        assert!(pcm.len() >= 12);
        assert_eq!(pcm.len() % 2, 0);
        assert!(decode_pcm16_wav(b"not a wav").is_none());
    }

    #[test]
    fn bundled_free_studio_music_tracks_decode_cleanly() {
        let free_music = [
            SoundscapeTrack::GhibliFeltPiano,
            SoundscapeTrack::LofiRainRhodes,
            SoundscapeTrack::SakuraKotoGarden,
            SoundscapeTrack::StarlightDrift,
            SoundscapeTrack::CoastalDuskPiano,
        ];
        for track in free_music {
            let pcm = try_load_bundled_audio_file(track)
                .unwrap_or_else(|| panic!("Missing bundled WAV for {:?}", track));
            assert!(pcm.len() > SAMPLE_RATE as usize * 2, "{:?} WAV too short", track);
            assert_eq!(pcm.len() % 2, 0);
            let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            assert!(peak > 500, "{:?} WAV appears silent", track);
        }
    }

    #[test]
    fn high_stability_soundscape_device_recovery_wav_cap_and_dsp_stress() {
        // Audio device recovery trigger: write error or >= 60 stalled ticks (~1.5s)
        assert!(!should_reopen_wave_out(false, 0));
        assert!(!should_reopen_wave_out(false, 59));
        assert!(should_reopen_wave_out(false, 60));
        assert!(should_reopen_wave_out(true, 0));

        // Malformed / degenerate WAV inputs must return None cleanly (never panic or OOM)
        assert!(decode_pcm16_wav(&[]).is_none());
        assert!(decode_pcm16_wav(b"RIFF\x00\x00\x00\x00WAVEfmt ").is_none());
        let mut bad_rate_wav = Vec::new();
        bad_rate_wav.extend_from_slice(b"RIFF");
        bad_rate_wav.extend_from_slice(&44u32.to_le_bytes());
        bad_rate_wav.extend_from_slice(b"WAVEfmt ");
        bad_rate_wav.extend_from_slice(&16u32.to_le_bytes());
        bad_rate_wav.extend_from_slice(&1u16.to_le_bytes());
        bad_rate_wav.extend_from_slice(&2u16.to_le_bytes());
        bad_rate_wav.extend_from_slice(&0u32.to_le_bytes()); // 0 Hz invalid
        bad_rate_wav.extend_from_slice(&0u32.to_le_bytes());
        bad_rate_wav.extend_from_slice(&4u16.to_le_bytes());
        bad_rate_wav.extend_from_slice(&16u16.to_le_bytes());
        bad_rate_wav.extend_from_slice(b"data");
        bad_rate_wav.extend_from_slice(&8u32.to_le_bytes());
        bad_rate_wav.extend_from_slice(&[1u8; 8]);
        assert!(decode_pcm16_wav(&bad_rate_wav).is_none());

        // Rapid track-switching DSP stress test across all tracks (zero panics / bounded PCM)
        let mut dsp = AmbientDsp::new();
        let mut buf = vec![0i16; 512];
        let all = SoundscapeTrack::ALL.to_vec();
        for round in 0..8 {
            for &track in &all {
                let gain = if round % 2 == 0 { 0.65 } else { 0.15 };
                dsp.render_block(track, gain, &mut buf);
                assert!(buf.iter().all(|&s| s.unsigned_abs() <= 32767));
            }
        }
    }

    #[test]
    fn custom_audio_streams_seamlessly_across_eof_and_resumes_after_media_pause() {
        // Build a synthetic 0.25-second 48 kHz stereo PCM WAV file (tests 48 kHz -> 44.1 kHz
        // streaming resampling, EOF rewind/looping, and pause/resume cursor preservation).
        let tmp_wav = std::env::temp_dir().join(format!(
            "autumndeck_custom_stream_test_{}.wav",
            std::process::id()
        ));
        let rate: u32 = 48_000;
        let frames: usize = (rate / 4) as usize; // 0.25 s
        let data_bytes: u32 = (frames * 4) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&2u16.to_le_bytes()); // Stereo
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..frames {
            let phase = (i as f32) * 440.0 * TAU / (rate as f32);
            let s = (phase.sin() * 14000.0) as i16;
            wav.extend_from_slice(&s.to_le_bytes());
            wav.extend_from_slice(&(-s).to_le_bytes());
        }
        fs::write(&tmp_wav, &wav).expect("write temp wav");
        let path_str = tmp_wav.to_string_lossy().into_owned();

        let mut dsp = AmbientDsp::new();
        let mut buf = vec![0i16; BUFFER_FRAMES * 2];

        // 1. Stream > 1.1 seconds (~4+ full loops of the 0.25s track) — must NEVER stop at EOF!
        for block_idx in 0..12 {
            dsp.render_block_with_custom(SoundscapeTrack::CustomFile, &path_str, 0.6, &mut buf);
            let peak = buf.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            assert!(
                peak > 100,
                "Custom stream went silent on block {} (EOF loop broken)",
                block_idx
            );
        }
        assert!(dsp.custom_stream.is_some(), "Custom stream must stay active across EOF loops");
        let pos_before_yt = dsp.custom_stream.as_ref().unwrap().played_frames_44k;
        assert!(pos_before_yt >= (BUFFER_FRAMES as u64) * 12);

        // 2. Simulate YouTube starting: smooth pause fade + audio device close (no unload_audio!)
        dsp.render_pause_fade(&mut buf);
        dsp.render_pause_fade(&mut buf);
        dsp.gain = 0.0;
        assert!(
            dsp.custom_stream.is_some(),
            "YouTube/media pause must NOT destroy custom stream or restart from 00:00"
        );
        let pos_after_pause = dsp.custom_stream.as_ref().unwrap().played_frames_44k;
        assert!(pos_after_pause >= pos_before_yt);

        // 3. Simulate YouTube closing: resume must continue monotonically from paused position!
        dsp.render_block_with_custom(SoundscapeTrack::CustomFile, &path_str, 0.6, &mut buf);
        let peak_resumed = buf.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        assert!(peak_resumed > 100, "Resumed custom stream must produce audio immediately");
        let pos_after_resume = dsp.custom_stream.as_ref().unwrap().played_frames_44k;
        assert_eq!(
            pos_after_resume,
            pos_after_pause + BUFFER_FRAMES as u64,
            "Resume must continue right where it paused instead of restarting at 00:00"
        );

        // 4. Explicit Off releases the file handle & resets state cleanly
        dsp.unload_audio();
        assert!(dsp.custom_stream.is_none());
        assert_eq!(dsp.wav_track, SoundscapeTrack::Off);

        let _ = fs::remove_file(&tmp_wav);
    }
}
