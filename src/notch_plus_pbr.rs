//! Public Free-only stub for `notch_plus_pbr`.
//!
//! Proprietary AutumnDeck Plus PBR textures are excluded from the open-source repository.

use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[allow(dead_code)]
pub const COMPACT_W: u32 = 512;
#[allow(dead_code)]
pub const COMPACT_H: u32 = 88;
#[allow(dead_code)]
pub const EXPANDED_W: u32 = 640;
#[allow(dead_code)]
pub const EXPANDED_H: u32 = 256;

#[allow(dead_code)]
#[inline]
pub fn evict_rt(_rt: &ID2D1DCRenderTarget) {}
