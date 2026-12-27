//! Public Free-only stub for `notch_gpu_engine`.
//!
//! Proprietary AutumnDeck Plus GPU Dynamic Notch shaders are excluded from the open-source
//! GitHub repository.

use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[inline]
pub fn spawn_background_prewarm() {}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NotchGpuUniforms {
    pub res_time: [f32; 4],
    pub state: [f32; 4],
    pub cursor: [f32; 4],
    pub mech: [f32; 4],
    pub ripple0: [f32; 4],
    pub ripple1: [f32; 4],
    pub ripple2: [f32; 4],
    pub bands0: [f32; 4],
    pub bands1: [f32; 4],
    pub bands2: [f32; 4],
    pub clock_ang: [f32; 4],
    pub hud: [f32; 4],
}

#[allow(dead_code)]
#[inline]
pub fn evict_gpu_rt(_rt: &ID2D1DCRenderTarget) {}

#[allow(dead_code)]
#[inline]
pub fn debug_gpu_backend_info() -> Option<(&'static str, usize)> {
    None
}
