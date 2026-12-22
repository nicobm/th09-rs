//! Character 13 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 13,
    focus_effect_id: 33,
    table_303f0: 14,
    table_303f4: 12,
    table_303f8: 19,
    table_303fc: 44,
    table_30400: 27,
    ex_attack_base_limit: 10,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 1,
    special_attack_threshold: 160,
};
