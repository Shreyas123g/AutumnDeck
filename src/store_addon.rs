//! Public Free-only stub for `store_addon`.
//!
//! The open-source GitHub edition omits Microsoft Store Add-On purchasing (`Windows.Services.Store`)
//! and all AutumnDeck Plus paid content. Every entitlement check returns `false`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use windows::Win32::Foundation::HWND;

use crate::updater::{detect_current_channel, UpdateChannel};

pub const PLUS_ADDON_STORE_ID: &str = "9P7BFXT1J093";
pub const PLUS_ADDON_PRODUCT_ID: &str = "autumndeck_plus";
pub const PLUS_PREVIEW_DURATION_SECS: u64 = 20;

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum PlusFeature {
    DeepSpaceWorlds,
    MakeoverPacks,
    LivingPhotoFx,
    StudioSoundscapes,
    KineticWidgets,
}

#[allow(dead_code)]
impl PlusFeature {
    pub const ALL: [PlusFeature; 5] = [
        PlusFeature::KineticWidgets,
        PlusFeature::DeepSpaceWorlds,
        PlusFeature::MakeoverPacks,
        PlusFeature::LivingPhotoFx,
        PlusFeature::StudioSoundscapes,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::KineticWidgets => "Kinetic Widgets",
            Self::DeepSpaceWorlds => "3D & Living Worlds",
            Self::MakeoverPacks => "Living World Makeovers",
            Self::LivingPhotoFx => "Spatial 3D Living Playlist",
            Self::StudioSoundscapes => "Studio Soundscapes",
        }
    }

    pub fn subtitle(self) -> &'static str {
        "Optional Microsoft Store add-on"
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlusStage {
    Idle,
    Checking,
    NotOwned,
    Purchasing,
    Owned,
    StoreUnavailable,
    Error,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PlusSnapshot {
    pub channel: UpdateChannel,
    pub stage: PlusStage,
    pub owned: bool,
    pub formatted_price: Option<String>,
    pub store_title: Option<String>,
    pub status_text: String,
    pub preview_feature: Option<PlusFeature>,
    pub preview_until: Option<Instant>,
    #[cfg(debug_assertions)]
    pub dev_override_owned: bool,
}

#[allow(dead_code)]
impl PlusSnapshot {
    pub fn initial(channel: UpdateChannel) -> Self {
        Self {
            channel,
            stage: PlusStage::NotOwned,
            owned: false,
            formatted_price: None,
            store_title: None,
            status_text: "Open-source Free edition".to_string(),
            preview_feature: None,
            preview_until: None,
            #[cfg(debug_assertions)]
            dev_override_owned: false,
        }
    }

    #[inline]
    pub fn is_unlocked(&self) -> bool {
        false
    }

    #[inline]
    pub fn is_busy(&self) -> bool {
        false
    }

    #[inline]
    pub fn has_access(&self, _feature: PlusFeature) -> bool {
        false
    }

    #[inline]
    pub fn is_preview_active_for(&self, _feature: PlusFeature) -> bool {
        false
    }

    #[inline]
    pub fn preview_remaining_secs(&self) -> Option<u64> {
        None
    }

    pub fn primary_button_label(&self) -> String {
        "Get Store Edition".to_string()
    }

    pub fn pill_label(&self) -> String {
        "AutumnDeck Plus".to_string()
    }
}

#[allow(dead_code)]
pub fn license_entry_matches_plus(_map_key: &str, _offer_token: &str) -> bool {
    false
}

#[allow(dead_code)]
pub fn plus_pack_dir_for_exe(exe_path: &Path, subdir: &str) -> PathBuf {
    let base = exe_path.parent().unwrap_or_else(|| Path::new("."));
    let clean = subdir.trim_matches(['\\', '/', ' ']);
    if clean.is_empty() {
        base.join("Plus")
    } else {
        base.join("Plus").join(clean)
    }
}

#[allow(dead_code)]
pub fn resolve_plus_pack_dir(_subdir: &str) -> Option<PathBuf> {
    None
}

#[allow(dead_code)]
pub struct PlusManager {
    channel: UpdateChannel,
}

#[allow(dead_code)]
impl PlusManager {
    pub fn new(_notify_hwnd: HWND, _notify_msg: u32) -> Self {
        Self::new_for_channel(HWND::default(), 0, detect_current_channel())
    }

    pub fn new_for_channel(_notify_hwnd: HWND, _notify_msg: u32, channel: UpdateChannel) -> Self {
        Self { channel }
    }

    pub fn snapshot(&self) -> PlusSnapshot {
        PlusSnapshot::initial(self.channel)
    }

    pub fn refresh_async(&self, _owner_hwnd: HWND, _user_initiated: bool) {}

    pub fn start_purchase(&self, _owner_hwnd: HWND) {
        crate::config::open_microsoft_store_page();
    }

    pub fn start_preview(&self, _feature: PlusFeature) {}

    pub fn clear_expired_preview(&self) -> bool {
        false
    }

    #[cfg(debug_assertions)]
    pub fn toggle_dev_override(&self) {}
}
