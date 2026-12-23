//! Character 8 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 8,
    focus_effect_id: 28,
    table_303f0: 15,
    table_303f4: 13,
    table_303f8: 20,
    table_303fc: 40,
    table_30400: 28,
    ex_attack_base_limit: 10,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: 200.0,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::offset_capsule_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    offset_capsule_focus_area(player, other, source, 0.866_025_4)
}

use crate::core::effect::{Effect, EffectUpdateContext, player_position};
use crate::core::unsorted::types::wrap_add;

/// `pl08.cpp: UpdateEffectType28`.
pub(crate) fn update_effect_type28(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 320.0 {
        effect.radius += 8.0;
    }
    effect.position = player_position(context.players, side_index);
    effect.angle = 0.0;
    1
}

/// `pl08.cpp: UpdateEffectType29`.
pub(crate) fn update_effect_type29(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 48.0 {
        effect.radius += 4.0;
    }
    effect.angle = wrap_add(effect.angle, 0.052_359_88);
    effect.position = player_position(context.players, side_index);
    1
}
