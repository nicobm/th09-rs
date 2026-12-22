//! Character 0 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 0,
    focus_effect_id: 10,
    table_303f0: 10,
    table_303f4: 29,
    table_303f8: 15,
    table_303fc: 42,
    table_30400: 23,
    ex_attack_base_limit: 9,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::circular_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

/// `IsWithinCircularFocusArea`: characters 0, 3, 5, 12 and 13.
pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    circular_focus_area(player, other, source)
}
