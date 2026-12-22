//! TH09 `ScreenEffect`: screen fades, arcade pulse, shake and shake envelope
//! chain callbacks and draw passes.
//!
//! Platform-free: drawing is emitted through [`Recorder`]. Shake outputs are
//! kept in the manager's camera-frame-offset and ANM frame-shake fields, which
//! the gameplay renderer/host can consume.

use crate::core::gamemanager::GameManager;
use crate::core::unsorted::rng::Rng;
use crate::out::drawlist::{FULLSCREEN, Recorder, SCREEN_H, SCREEN_W};

pub const SCREEN_EFFECT_FULL_FADE_IN: u8 = 0;
pub const SCREEN_EFFECT_SHAKE: u8 = 1;
pub const SCREEN_EFFECT_ARCADE_FADE_OUT: u8 = 2;
pub const SCREEN_EFFECT_ARCADE_PULSE: u8 = 3;
pub const SCREEN_EFFECT_FULL_FADE_OUT: u8 = 4;
pub const SCREEN_EFFECT_FULL_FADE_HOLD: u8 = 5;
pub const SCREEN_EFFECT_SPLIT_FADE_HOLD: u8 = 6;
pub const SCREEN_EFFECT_SHAKE_ENVELOPE: u8 = 7;

const SHAKE_AXIS_CHOICES: u32 = 3;
const SHAKE_AXIS_ZERO: u32 = 0;
const SHAKE_AXIS_POSITIVE: u32 = 1;
const SHAKE_AXIS_NEGATIVE: u32 = 2;

/// Native `ScreenEffectType` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenEffectKind {
    FullFadeIn,
    Shake,
    ArcadeFadeOut,
    ArcadePulse,
    FullFadeOut,
    FullFadeHold,
    SplitFadeHold,
    ShakeEnvelope,
}

impl ScreenEffectKind {
    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            SCREEN_EFFECT_FULL_FADE_IN => Some(Self::FullFadeIn),
            SCREEN_EFFECT_SHAKE => Some(Self::Shake),
            SCREEN_EFFECT_ARCADE_FADE_OUT => Some(Self::ArcadeFadeOut),
            SCREEN_EFFECT_ARCADE_PULSE => Some(Self::ArcadePulse),
            SCREEN_EFFECT_FULL_FADE_OUT => Some(Self::FullFadeOut),
            SCREEN_EFFECT_FULL_FADE_HOLD => Some(Self::FullFadeHold),
            SCREEN_EFFECT_SPLIT_FADE_HOLD => Some(Self::SplitFadeHold),
            SCREEN_EFFECT_SHAKE_ENVELOPE => Some(Self::ShakeEnvelope),
            _ => None,
        }
    }

    pub const fn index(self) -> u8 {
        match self {
            Self::FullFadeIn => SCREEN_EFFECT_FULL_FADE_IN,
            Self::Shake => SCREEN_EFFECT_SHAKE,
            Self::ArcadeFadeOut => SCREEN_EFFECT_ARCADE_FADE_OUT,
            Self::ArcadePulse => SCREEN_EFFECT_ARCADE_PULSE,
            Self::FullFadeOut => SCREEN_EFFECT_FULL_FADE_OUT,
            Self::FullFadeHold => SCREEN_EFFECT_FULL_FADE_HOLD,
            Self::SplitFadeHold => SCREEN_EFFECT_SPLIT_FADE_HOLD,
            Self::ShakeEnvelope => SCREEN_EFFECT_SHAKE_ENVELOPE,
        }
    }

    pub const fn has_draw(self) -> bool {
        !matches!(self, Self::Shake | Self::ShakeEnvelope)
    }
}

/// One registered effect (native 0x38-byte `ScreenEffect`).
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenEffect {
    pub kind: ScreenEffectKind,
    pub context_index: i32,
    pub draw_priority: i32,
    pub overlay_alpha: i32,
    pub duration: i32,
    /// Native union `rawParameter0/1/2` / `shakeEnvelope`.
    pub raw_parameter: [i32; 3],
    pub fade_release_requested: i32,
    pub timer: i32,
    id: u64,
}

impl ScreenEffect {
    pub fn shake_envelope(&self) -> [i32; 3] {
        self.raw_parameter
    }
}

/// Rectangle used by `ScreenEffect::DrawSquare` (native `ScreenEffectRect`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenEffectRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl ScreenEffectRect {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn fullscreen() -> Self {
        Self::new(0.0, 0.0, SCREEN_W, SCREEN_H)
    }
}

/// Convert a native D3DCOLOR (`0xAARRGGBB`) to RGBA channel order.
pub const fn d3d_to_rgba(color: u32) -> [u8; 4] {
    [
        ((color >> 16) & 0xFF) as u8,
        ((color >> 8) & 0xFF) as u8,
        (color & 0xFF) as u8,
        ((color >> 24) & 0xFF) as u8,
    ]
}

/// `ScreenEffect::DrawSquare`: fill the clipped rectangle using diffuse colour.
pub fn draw_square(rec: &mut Recorder, rect: ScreenEffectRect, color: u32) {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    rec.rect(
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        d3d_to_rgba(color),
    );
}

/// Outputs produced by the shake callbacks for the rest of the renderer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShakeOutputs {
    /// `g_Supervisor.cameras[0..3].frameOffsetX/Y`.
    pub camera_frame_offsets: [[f32; 2]; 3],
    /// `g_AnmManager.frameShakeX1C/Y20`.
    pub frame_shake: [f32; 2],
}

/// Global screen-effect chain state (`g_ScreenEffectCounter` plus registered
/// effects in chain order).
#[derive(Clone, Debug, Default)]
pub struct ScreenEffectManager {
    pub effects: Vec<ScreenEffect>,
    /// Native `g_ScreenEffectCounter`; decremented once per Supervisor frame.
    pub counter: i32,
    pub outputs: ShakeOutputs,
    next_id: u64,
}

impl ScreenEffectManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// `ScreenEffect::RegisterChain`.
    #[allow(clippy::too_many_arguments)]
    pub fn start_effect(
        &mut self,
        kind: ScreenEffectKind,
        duration_frames: i32,
        primary_parameter: i32,
        secondary_parameter: i32,
        tertiary_parameter: i32,
        draw_priority: i32,
        context_index: i32,
    ) -> u64 {
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        self.effects.push(ScreenEffect {
            kind,
            context_index,
            draw_priority,
            overlay_alpha: 0,
            duration: duration_frames,
            raw_parameter: [
                primary_parameter,
                secondary_parameter,
                tertiary_parameter,
            ],
            fade_release_requested: 0,
            timer: 0,
            id,
        });
        id
    }

    /// `ScreenEffect::BeginFadeRelease` on a handle previously returned by
    /// [`Self::register`].
    pub fn begin_fade_release(&mut self, handle: u64) -> bool {
        if let Some(effect) = self.effects.iter_mut().find(|effect| effect.id == handle) {
            effect.fade_release_requested = 1;
            effect.timer = 0;
            true
        } else {
            false
        }
    }

    pub fn effect(&self, handle: u64) -> Option<&ScreenEffect> {
        self.effects.iter().find(|effect| effect.id == handle)
    }

    pub fn effect_mut(&mut self, handle: u64) -> Option<&mut ScreenEffect> {
        self.effects.iter_mut().find(|effect| effect.id == handle)
    }

    /// Run all registered calculation callbacks for one frame, mirroring the
    /// Supervisor reset of frame offsets before the chain and the end-of-frame
    /// decrement of `g_ScreenEffectCounter`.
    pub fn on_update(&mut self, gm: &GameManager, rng: &mut Rng) {
        self.outputs = ShakeOutputs::default();
        let counter = self.counter;
        let mut index = 0;
        while index < self.effects.len() {
            let remove = {
                let effect = &mut self.effects[index];
                calc_effect(effect, counter, gm, rng, &mut self.outputs)
            };
            if remove {
                self.effects.remove(index);
            } else {
                index += 1;
            }
        }
        if self.counter != 0 {
            self.counter = self.counter.wrapping_sub(1);
        }
    }

    /// Draw all effects in ascending draw priority (stable by registration
    /// order, matching equal-priority chain insertion order).
    pub fn on_draw(&self, rec: &mut Recorder) {
        rec.set_viewport(FULLSCREEN);
        let mut ordered: Vec<&ScreenEffect> = self.effects.iter().collect();
        ordered.sort_by_key(|effect| effect.draw_priority);
        for effect in ordered {
            draw_effect(effect, rec);
        }
    }
}

/// Calculation callback result: true removes the effect from the chain.
fn shake_axis_value(choice: u32, amount: f32) -> f32 {
    match choice {
        SHAKE_AXIS_POSITIVE => amount,
        SHAKE_AXIS_NEGATIVE => -amount,
        SHAKE_AXIS_ZERO => 0.0,
        _ => 0.0,
    }
}

fn calc_effect(
    effect: &mut ScreenEffect,
    counter: i32,
    gm: &GameManager,
    rng: &mut Rng,
    outputs: &mut ShakeOutputs,
) -> bool {
    match effect.kind {
        ScreenEffectKind::FullFadeIn => calc_fade_in(effect),
        ScreenEffectKind::Shake => calc_shake(effect, counter, gm, rng, outputs),
        ScreenEffectKind::ArcadeFadeOut | ScreenEffectKind::FullFadeOut => {
            calc_fade_out(effect, counter, gm)
        }
        ScreenEffectKind::ArcadePulse => calc_arcade_pulse(effect, counter),
        ScreenEffectKind::FullFadeHold | ScreenEffectKind::SplitFadeHold => calc_fade_hold(effect),
        ScreenEffectKind::ShakeEnvelope => {
            calc_shake_envelope(effect, gm, rng, outputs)
        }
    }
}

/// `ScreenEffect::CalcFadeIn`.
fn calc_fade_in(effect: &mut ScreenEffect) -> bool {
    let duration = effect.duration;
    if duration != 0 {
        let alpha = (255.0f32
            - ((255.0f32 * effect.timer as f32) / duration as f32)) as i32;
        effect.overlay_alpha = alpha.max(0);
    }
    if effect.timer >= duration {
        return true;
    }
    effect.timer = effect.timer.wrapping_add(1);
    false
}

/// `ScreenEffect::CalcFadeOut`.
fn calc_fade_out(effect: &mut ScreenEffect, counter: i32, gm: &GameManager) -> bool {
    if counter != 0 {
        return true;
    }
    let duration = effect.duration;
    if duration != 0 {
        let alpha = ((255.0f32 * effect.timer as f32) / duration as f32) as i32;
        effect.overlay_alpha = alpha.max(0);
    }
    if effect.timer >= duration {
        return true;
    }
    if gm.in_game_menu == 0 && gm.menu_state_97c8_active == 0 {
        effect.timer = effect.timer.wrapping_add(1);
    }
    false
}

/// `ScreenEffect::CalcFadeHold`.
fn calc_fade_hold(effect: &mut ScreenEffect) -> bool {
    if effect.fade_release_requested == 0 {
        let duration = effect.duration;
        if duration != 0 && effect.timer <= duration {
            effect.overlay_alpha =
                ((effect.timer as f32 * 255.0f32) / duration as f32) as i32;
        } else {
            effect.overlay_alpha = 255;
        }
    } else if effect.timer <= 8 {
        effect.overlay_alpha = 128 - (effect.timer as f32 * (255.0f32 / 8.0f32)) as i32;
    } else {
        return true;
    }
    effect.timer = effect.timer.wrapping_add(1);
    false
}

/// `ScreenEffect::CalcArcadePulse`.
fn calc_arcade_pulse(effect: &mut ScreenEffect, counter: i32) -> bool {
    let alpha = ((effect.raw_parameter[1] as u32) >> 24) as i32 & 0xFF;
    if counter != 0 {
        return true;
    }
    let duration = effect.duration;
    if effect.timer < duration {
        let fade = if duration != 0 {
            ((effect.timer as f32 * alpha as f32) / duration as f32) as i32
        } else {
            0
        };
        effect.overlay_alpha = (alpha - fade).max(0);
    } else {
        effect.overlay_alpha = 0;
        effect.raw_parameter[0] = effect.raw_parameter[0].wrapping_sub(1);
        if effect.raw_parameter[0] <= 0 {
            return true;
        }
        effect.timer = 0;
    }
    effect.timer = effect.timer.wrapping_add(1);
    false
}

/// `ScreenEffect::CalcShake`.
fn calc_shake(
    effect: &mut ScreenEffect,
    counter: i32,
    gm: &GameManager,
    rng: &mut Rng,
    outputs: &mut ShakeOutputs,
) -> bool {
    let context = usize::try_from(effect.context_index).unwrap_or(usize::MAX);
    if gm
        .sides
        .get(context)
        .is_some_and(|side| side.flags & 1 != 0)
    {
        return false;
    }
    if gm.flags & 0x1800 != 0 {
        return false;
    }
    if counter != 0 {
        return true;
    }
    effect.timer = effect.timer.wrapping_add(1);
    let duration = effect.duration;
    if effect.timer >= duration {
        return true;
    }
    if duration == 0 {
        return true;
    }
    let delta = effect.raw_parameter[1].wrapping_sub(effect.raw_parameter[0]);
    let shake_amount = (effect.timer as f32 * delta as f32) / duration as f32
        + effect.raw_parameter[0] as f32;
    let choice_x = rng.u32_mod(SHAKE_AXIS_CHOICES);
    let choice_y = rng.u32_mod(SHAKE_AXIS_CHOICES);
    if let Some(offset) = outputs.camera_frame_offsets.get_mut(context) {
        offset[0] = shake_axis_value(choice_x, shake_amount);
        offset[1] = shake_axis_value(choice_y, shake_amount);
    }
    false
}

/// `ScreenEffect::CalcShakeEnvelope`.
fn calc_shake_envelope(
    effect: &mut ScreenEffect,
    gm: &GameManager,
    rng: &mut Rng,
    outputs: &mut ShakeOutputs,
) -> bool {
    if gm.stage_frame_count <= 1 {
        return true;
    }
    effect.timer = effect.timer.wrapping_add(1);
    let fade_in_end = effect.raw_parameter[0];
    let hold_frames = effect.raw_parameter[1] as u32;
    let fade_out_frames = effect.raw_parameter[2] as u32;
    let shake_amount = if effect.timer < fade_in_end {
        let amount = if fade_in_end == 0 {
            0.0
        } else {
            effect.timer as f64 / fade_in_end as f64
        };
        effect.duration as f32 * amount as f32
    } else {
        let amount = if effect.timer
            < (fade_in_end as u32).wrapping_add(hold_frames) as i32
        {
            1.0f32
        } else {
            let remaining_duration = hold_frames.wrapping_add(fade_out_frames);
            let end = (fade_in_end as u32).wrapping_add(remaining_duration) as i32;
            if effect.timer < end {
                if fade_out_frames == 0 {
                    0.0
                } else {
                    (end as f32 - effect.timer as f32) / fade_out_frames as f32
                }
            } else {
                return true;
            }
        };
        effect.duration as f32 * amount
    };
    let choice_x = rng.u32_mod(SHAKE_AXIS_CHOICES);
    let choice_y = rng.u32_mod(SHAKE_AXIS_CHOICES);
    outputs.frame_shake[0] = shake_axis_value(choice_x, shake_amount);
    outputs.frame_shake[1] = shake_axis_value(choice_y, shake_amount);
    false
}

/// Draw callbacks in `ScreenEffect.cpp`.
fn draw_effect(effect: &ScreenEffect, rec: &mut Recorder) {
    let overlay = (effect.overlay_alpha as u32) << 24;
    let primary = effect.raw_parameter[0] as u32;
    match effect.kind {
        ScreenEffectKind::FullFadeIn | ScreenEffectKind::FullFadeOut => {
            // DrawFullFade configures gameplay viewport (2) then fills the screen.
            rec.set_viewport(FULLSCREEN);
            draw_square(
                rec,
                ScreenEffectRect::fullscreen(),
                primary | overlay,
            );
        }
        ScreenEffectKind::ArcadeFadeOut => {
            draw_square(
                rec,
                ScreenEffectRect::new(32.0, 16.0, 416.0, 464.0),
                primary | overlay,
            );
        }
        ScreenEffectKind::FullFadeHold => {
            draw_square(
                rec,
                ScreenEffectRect::fullscreen(),
                primary | overlay,
            );
        }
        ScreenEffectKind::SplitFadeHold => {
            let color = primary | overlay;
            draw_square(
                rec,
                ScreenEffectRect::new(16.0, 16.0, 304.0, 464.0),
                color,
            );
            draw_square(
                rec,
                ScreenEffectRect::new(336.0, 16.0, 624.0, 464.0),
                color,
            );
        }
        ScreenEffectKind::ArcadePulse => {
            let color = overlay | (effect.raw_parameter[1] as u32 & 0x00FF_FFFF);
            draw_square(
                rec,
                ScreenEffectRect::new(32.0, 16.0, 416.0, 464.0),
                color,
            );
        }
        ScreenEffectKind::Shake | ScreenEffectKind::ShakeEnvelope => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::out::drawlist::DrawCmd;

    fn rects(rec: &Recorder) -> Vec<(f32, f32, f32, f32, [u8; 4])> {
        rec.draws
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Rect {
                    x,
                    y,
                    w,
                    h,
                    color,
                } => Some((*x, *y, *w, *h, *color)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn fade_in_and_fade_out_progress_and_finish() {
        let gm = GameManager::default();
        let mut rng = Rng::new(7);
        let mut manager = ScreenEffectManager::new();
        let handle = manager.start_effect(ScreenEffectKind::FullFadeIn, 2, 0x00FF_FFFF, 0, 0, 35, 2);
        manager.on_update(&gm, &mut rng);
        let effect = manager.effect(handle).expect("fade in");
        assert_eq!(effect.overlay_alpha, 255);
        assert_eq!(effect.timer, 1);
        manager.on_update(&gm, &mut rng);
        let effect = manager.effect(handle).expect("fade in");
        assert_eq!(effect.overlay_alpha, 127);
        assert_eq!(effect.timer, 2);
        manager.on_update(&gm, &mut rng);
        assert!(manager.effect(handle).is_none());

        let handle = manager.start_effect(ScreenEffectKind::FullFadeOut, 4, 0, 0, 0, 35, 2);
        manager.counter = 1;
        manager.on_update(&gm, &mut rng);
        // CalcFadeOut removes immediately while g_ScreenEffectCounter != 0.
        assert!(manager.effect(handle).is_none());

        let handle = manager.start_effect(ScreenEffectKind::FullFadeOut, 4, 0, 0, 0, 35, 2);
        manager.on_update(&gm, &mut rng);
        let effect = manager.effect(handle).expect("fade out");
        assert_eq!(effect.overlay_alpha, 0);
        assert_eq!(effect.timer, 1);
        manager.on_update(&gm, &mut rng);
        assert_eq!(manager.effect(handle).expect("fade out").overlay_alpha, 63);
    }

    #[test]
    fn fade_hold_release_and_arcade_pulse() {
        let gm = GameManager::default();
        let mut rng = Rng::new(1);
        let mut manager = ScreenEffectManager::new();
        let hold = manager.start_effect(ScreenEffectKind::FullFadeHold, 4, 0x00FF_FFFF, 0, 0, 35, 2);
        manager.on_update(&gm, &mut rng);
        assert_eq!(manager.effect(hold).expect("hold").overlay_alpha, 0);
        for _ in 0..4 {
            manager.on_update(&gm, &mut rng);
        }
        let effect = manager.effect(hold).expect("hold");
        assert_eq!(effect.overlay_alpha, 255);
        assert_eq!(effect.timer, 5);
        assert!(manager.begin_fade_release(hold));
        manager.on_update(&gm, &mut rng);
        let effect = manager.effect(hold).expect("hold");
        assert_eq!(effect.timer, 1);
        assert_eq!(effect.overlay_alpha, 128);

        let pulse = manager.start_effect(
            ScreenEffectKind::ArcadePulse,
            4,
            2,
            0xFF80_4020u32 as i32,
            0,
            35,
            2,
        );
        manager.on_update(&gm, &mut rng);
        let effect = manager.effect(pulse).expect("pulse");
        assert_eq!(effect.overlay_alpha, 255);
        assert_eq!(effect.timer, 1);
        manager.on_update(&gm, &mut rng);
        assert_eq!(manager.effect(pulse).expect("pulse").overlay_alpha, 192);
        for _ in 0..20 {
            manager.on_update(&gm, &mut rng);
        }
        assert!(manager.effect(pulse).is_none());
    }

    #[test]
    fn shake_uses_rng_axis_choices_and_respects_gates() {
        let mut gm = GameManager::default();
        let mut manager = ScreenEffectManager::new();
        let shake = manager.start_effect(ScreenEffectKind::Shake, 4, 16, 0, 0, 35, 0);
        let mut expected_rng = Rng::new(0x1234);
        let mut rng = expected_rng;
        let mx = expected_rng.u32_mod(3);
        let my = expected_rng.u32_mod(3);
        manager.on_update(&gm, &mut rng);
        let amount = 12.0f32;
        let effect = manager.effect(shake).expect("shake");
        assert_eq!(effect.timer, 1);
        let expected_x = match mx {
            1 => amount,
            2 => -amount,
            _ => 0.0,
        };
        let expected_y = match my {
            1 => amount,
            2 => -amount,
            _ => 0.0,
        };
        assert_eq!(manager.outputs.camera_frame_offsets[0], [expected_x, expected_y]);

        gm.sides[0].flags |= 1;
        manager.on_update(&gm, &mut rng);
        assert_eq!(manager.effect(shake).expect("shake").timer, 1);
        gm.sides[0].flags = 0;
        gm.flags |= 0x1000;
        manager.on_update(&gm, &mut rng);
        assert_eq!(manager.effect(shake).expect("shake").timer, 1);
    }

    #[test]
    fn draw_callbacks_fill_expected_rects_and_colors() {
        let mut manager = ScreenEffectManager::new();
        let hold = manager.start_effect(
            ScreenEffectKind::FullFadeHold,
            4,
            0x00FF_FFFF,
            0,
            0,
            10,
            2,
        );
        let split = manager.start_effect(
            ScreenEffectKind::SplitFadeHold,
            4,
            0x00FF_FFFF,
            0,
            0,
            20,
            2,
        );
        let pulse = manager.start_effect(
            ScreenEffectKind::ArcadePulse,
            4,
            0,
            0xAA12_3456u32 as i32,
            0,
            5,
            2,
        );
        for effect in &mut manager.effects {
            effect.overlay_alpha = if effect.id == pulse { 0x40 } else { 0x80 };
        }
        let mut rec = Recorder::new();
        manager.on_draw(&mut rec);
        let rects = rects(&rec);
        // Sorted by draw priority: pulse(5), hold(10), split(20)x2.
        assert_eq!(
            rects,
            vec![
                (32.0, 16.0, 384.0, 448.0, [0x12, 0x34, 0x56, 0x40]),
                (0.0, 0.0, 640.0, 480.0, [0xFF, 0xFF, 0xFF, 0x80]),
                (16.0, 16.0, 288.0, 448.0, [0xFF, 0xFF, 0xFF, 0x80]),
                (336.0, 16.0, 288.0, 448.0, [0xFF, 0xFF, 0xFF, 0x80]),
            ]
        );
        let _ = hold;
        let _ = split;
    }
}
