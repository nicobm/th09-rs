//! Character 3 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 3,
    focus_effect_id: 18,
    table_303f0: 10,
    table_303f4: 31,
    table_303f8: 15,
    table_303fc: 45,
    table_30400: 23,
    ex_attack_base_limit: 20,
    ex_attack_difficulty_scale: 2,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::effect::{Effect, EffectUpdateContext, player_position};

/// `pl03.cpp: UpdateEffectType18`.
pub(crate) fn update_effect_type18(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 144.0 {
        effect.radius += 0.7;
    }
    effect.position = player_position(context.players, side_index);
    1
}
