//! Character 4 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 4,
    focus_effect_id: 26,
    table_303f0: 10,
    table_303f4: 29,
    table_303f8: 15,
    table_303fc: 38,
    table_30400: 23,
    ex_attack_base_limit: 15,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::offset_capsule_focus_area;
use crate::core::player::{PlayerEnemyCallbackState, PlayerRangeSource, PlayerState};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    offset_capsule_focus_area(player, other, source, 0.5)
}

/// `pl04.cpp: UpdateFocusedEnemyCharacter4`: drift reaches -1.5 after 120
/// frames of the special-attack timer.
pub fn update_focused_enemy(
    enemy: &mut PlayerEnemyCallbackState,
    rng: &mut Rng,
    framerate_multiplier: f32,
) {
    enemy.value_2d98 = rng.f32_signed_in_range(0.1);
    let value = if enemy.special_attack_timer.current > 120 {
        -1.5
    } else {
        enemy.special_attack_timer.current as f32 * -0.012_5
    };
    enemy.value_2d9c = value;
    enemy.value_2da0 = 0;
    enemy.special_attack_timer.tick(framerate_multiplier);
}
