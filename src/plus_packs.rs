//! Public Free-only stub for `plus_packs`.
//!
//! Optional AutumnDeck Plus makeover packs are excluded from the open-source GitHub repository.

use crate::config::{AppConfig, LiveWallpaperTheme, TaskbarTheme};
use crate::soundscapes::SoundscapeTrack;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct PlusMakeoverPack {
    pub id: &'static str,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub badge: &'static str,
    pub dock_theme: TaskbarTheme,
    pub dock_bg_rgb: u32,
    pub live_theme: LiveWallpaperTheme,
    pub theme_variant: u8,
    pub soundscape: SoundscapeTrack,
    pub accent_rgb: u32,
}

#[allow(dead_code)]
pub const PLUS_MAKEOVER_PACKS: [PlusMakeoverPack; 0] = [];

#[allow(dead_code)]
pub fn apply_plus_makeover_pack(_pack: &PlusMakeoverPack, _cfg: &mut AppConfig) {}
