//! Public Free-only stub for `notch_plus_assets`.
//!
//! Proprietary AutumnDeck Plus Dynamic Notch textures are excluded from the open-source repository.

use crate::config::NotchTheme;

#[allow(dead_code)]
#[inline]
pub fn skin_asset_pack(_theme: NotchTheme) -> Option<[Option<&'static [u8]>; 4]> {
    None
}
