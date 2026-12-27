//! Public Free-only stub for `notch_plus_hud`.
//!
//! All 8 Free Dynamic Notch themes render in `dynamic_notch.rs`. Optional AutumnDeck Plus HUD
//! skins are excluded from the open-source repository.

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

use crate::config::NotchTheme;
use crate::notch_plus_skins::PlusSkinAnimState;

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlusMeterKind {
    Volume,
    Muted,
    Brightness,
    PowerCharging,
}

#[inline]
pub fn plus_hud_split_x(_theme: NotchTheme, _is_gate: bool, _is_slim: bool) -> f32 {
    0.0
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_meter_hud(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _kind: PlusMeterKind,
    _progress: f32,
    _value_text: &str,
    _accent_override: Option<(u8, u8, u8)>,
    _tf_val: Option<&IDWriteTextFormat>,
    _phase: f32,
    _alpha: f32,
) -> bool {
    false
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlusBtnRole {
    Positive,
    Destructive,
    Neutral,
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlusAlertKind {
    AgentGate,
    AgentEvent,
    Notification,
    Reminder,
    NightLightGuard,
    RenderComplete,
    CapsLock,
    ShelfDropped,
    ColorPicked,
}

#[allow(dead_code)]
pub struct PlusAlertDrawCtx<'a> {
    pub kind: PlusAlertKind,
    pub label: &'a str,
    pub value_text: &'a str,
    pub accent_rgb: (u8, u8, u8),
    pub gate_frac: Option<f32>,
    pub hover_slot: u8,
    pub txt_primary: &'a str,
    pub txt_secondary: &'a str,
    pub txt_tertiary: &'a str,
    pub tf_sub: Option<&'a IDWriteTextFormat>,
    pub tf_sub_sm: Option<&'a IDWriteTextFormat>,
    pub tf_micro: Option<&'a IDWriteTextFormat>,
    pub tf_badge: Option<&'a IDWriteTextFormat>,
    pub phase: f32,
    pub alpha: f32,
}

#[allow(dead_code)]
#[derive(Default, Clone, Copy)]
pub struct PlusAlertHitSlots {
    pub primary: Option<D2D_RECT_F>,
    pub secondary: Option<D2D_RECT_F>,
    pub tertiary: Option<D2D_RECT_F>,
}

#[allow(dead_code, clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_hud_button(
    _rt: &ID2D1DCRenderTarget,
    _rect: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _role: PlusBtnRole,
    _hovered: bool,
    _label: &str,
    _tf_badge: Option<&IDWriteTextFormat>,
    _alpha: f32,
) {
}

#[allow(dead_code, clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_status_core(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _cx: f32,
    _cy: f32,
    _r: f32,
    _s: f32,
    _theme: NotchTheme,
    _tint: (u8, u8, u8),
    _phase: f32,
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_alert_hud(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _ctx: &PlusAlertDrawCtx<'_>,
) -> Option<PlusAlertHitSlots> {
    None
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_sneak_peek_hud(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _cover_bmp: Option<&ID2D1Bitmap>,
    _title: &str,
    _artist: &str,
    _bands: &[f32; 12],
    _anim: &PlusSkinAnimState,
    _tf_sub: Option<&IDWriteTextFormat>,
    _tf_sub_sm: Option<&IDWriteTextFormat>,
    _alpha: f32,
) -> bool {
    false
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlusCompactLiveKind {
    AgentSession { pending_gate: bool },
    Recording { finalizing: bool, hovered_stop: bool },
    FocusTimer { is_break: bool, progress: u8 },
    Exporting { progress_pct: u8 },
    Download,
    ShelfFlash,
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_compact_live_hud(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _kind: PlusCompactLiveKind,
    _primary_text: &str,
    _right_text: &str,
    _tf_sub: Option<&IDWriteTextFormat>,
    _tf_sub_sm: Option<&IDWriteTextFormat>,
    _tf_micro: Option<&IDWriteTextFormat>,
    _tf_badge: Option<&IDWriteTextFormat>,
    _phase: f32,
    _alpha: f32,
) -> Option<Option<D2D_RECT_F>> {
    None
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_slim_telemetry(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _cpu_pct: f32,
    _gpu_pct: f32,
    _ram_pct: f32,
    _temp_c: f32,
    _clock_txt: &str,
    _tf_badge: Option<&IDWriteTextFormat>,
    _phase: f32,
) -> bool {
    false
}
