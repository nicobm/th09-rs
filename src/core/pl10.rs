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
