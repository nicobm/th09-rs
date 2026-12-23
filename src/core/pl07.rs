//! Character 7 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 7,
    focus_effect_id: 25,
    table_303f0: 12,
    table_303f4: 10,
    table_303f8: 17,
    table_303fc: 43,
    table_30400: 25,
    ex_attack_base_limit: 9,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 4,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::shifted_circle_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    shifted_circle_focus_area(player, other, source)
}

use crate::core::effect::{Effect, EffectUpdateContext, player_position};

/// `pl07.cpp: UpdateEffectType25`.
pub(crate) fn update_effect_type25(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 56.0 {
        effect.radius += 4.0;
    }
    let y_offset = effect.radius * 1.5;
    effect.position = player_position(context.players, side_index);
    effect.position.y -= y_offset;
    1
}

use crate::core::exattack::{ExAttackManager, ExAttackManagerContext};


pub(crate) fn init_ex_attack_type6(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_rotating(index, context, 6)
}

pub(crate) fn init_ex_attack_type7(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_rotating(index, context, 7)
}

pub(crate) fn init_ex_attack_type8(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_rotating(index, context, 8)
}

pub(crate) fn init_ex_attack_type9(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_rotating(index, context, 9)
}

pub(crate) fn init_ex_attack_types11_and_12(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_rotating(index, context, 11)
}

pub(crate) fn update_ex_attack_type6(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.update_rotating_common(index, context, 0)
}

pub(crate) fn update_ex_attack_type7(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.update_rotating_common(index, context, 1)
}

pub(crate) fn update_ex_attack_types8_and_9(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.update_rotating_common(index, context, 4)
}

pub(crate) fn update_ex_attack_type11(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.update_rotating_common(index, context, 2)
}

pub(crate) fn update_ex_attack_type12(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.update_rotating_common(index, context, 3)
}

