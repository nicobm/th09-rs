//! Character 10 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 10,
    focus_effect_id: 30,
    table_303f0: 13,
    table_303f4: 11,
    table_303f8: 18,
    table_303fc: 40,
    table_30400: 26,
    ex_attack_base_limit: 20,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 0.93,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::effect::{Effect, EffectUpdateContext, player_position, player_velocity_x};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3};

/// `pl10.cpp: UpdateEffectType30`.
pub(crate) fn update_effect_type30(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.aperture_or_scale < FRAC_PI_2 {
        effect.aperture_or_scale += 0.031_415_93;
    }
    effect.position = player_position(context.players, side_index);
    effect.angle = -FRAC_PI_2;
    1
}

/// `pl10.cpp: UpdateEffectType31`.
pub(crate) fn update_effect_type31(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 128.0 {
        effect.radius += 6.0;
    }
    let velocity_x = player_velocity_x(context.players, side_index);
    if velocity_x < 0.0 {
        effect.angle += (-2.0 * FRAC_PI_3 - effect.angle) * 0.02;
    } else if velocity_x > 0.0 {
        effect.angle += (-FRAC_PI_3 - effect.angle) * 0.02;
    } else {
        effect.angle += (-FRAC_PI_2 - effect.angle) * 0.05;
    }
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::effect::{EffectVertex, EffectVertices};
use crate::core::unsorted::types::Float3;

/// `pl10.cpp: InitEffectType30`.
pub(crate) fn init_effect_type30(effect: &mut Effect) -> i32 {
    effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.aperture_or_scale = 0.0;
    effect.segments = 16;
    effect.frequency_or_duration = 1.0;
    effect.radius = 128.0;
    effect.draw_flag = 1;
    effect.angle = -FRAC_PI_2;
    0
}
