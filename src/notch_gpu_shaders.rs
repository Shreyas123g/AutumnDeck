//! Public Free-only stub for `notch_gpu_shaders`.
//!
//! Proprietary AutumnDeck Plus HLSL shader sources are excluded from the open-source repository.

use crate::config::NotchTheme;

#[allow(dead_code)]
pub const NOTCH_VS_HLSL: &str = "";

#[allow(dead_code)]
pub const NOTCH_COMMON_HLSL: &str = "";

#[allow(dead_code)]
#[inline]
pub fn notch_skin_supports_hybrid_fast(_theme: NotchTheme) -> bool {
    false
}

#[allow(dead_code)]
#[inline]
pub fn notch_skin_hlsl_source(_theme: NotchTheme) -> Option<&'static str> {
    None
}

#[allow(dead_code)]
#[inline]
pub fn notch_skin_full_hlsl(_theme: NotchTheme, _hybrid_fast: bool) -> Option<String> {
    None
}
