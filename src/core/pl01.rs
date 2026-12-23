//! Character 1 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 1,
    focus_effect_id: 16,
    table_303f0: 10,
    table_303f4: 29,
    table_303f8: 15,
    table_303fc: 42,
    table_30400: 23,
    ex_attack_base_limit: 8,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.15,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::upper_screen_cone_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    upper_screen_cone_focus_area(player, other, source)
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, interpolate_2d};


pub(crate) fn init_ex_attack_type2(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_type_a(index, context, 0, 2)
}

pub(crate) fn update_ex_attack_type2(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let opponent = manager.records[index].opponent_side;
    let Some(ExAttackExtra::Common(extra)) = manager.records[index].extra.take() else {
        return false;
    };
    let mut finish = false;
    if extra.state == 0 {
        let mut pos = manager.records[index].position;
        interpolate_2d(
            &mut pos.x,
            &mut pos.y,
            extra.point1c.x,
            extra.point1c.y,
            extra.point10.x,
            extra.point10.y,
            extra.point34.x,
            extra.point34.y,
            extra.point28.x,
            extra.point28.y,
            timer as f32,
            90.0,
        );
        manager.records[index].position = pos;
        if timer > 90 {
            let spawn = extra.spawn40;
            let mut variables = [0i32; 30];
            variables[8] = 0xBFC9_0FDBu32 as i32;
            manager.events.push(ExAttackEvent::SpawnEnemyUsingOpposingEcl {
                side: opponent as usize,
                subroutine: 8,
                position: spawn,
                life: 20,
                defeat_token_type: -2,
                score: 1000,
                initial_variables: variables,
            });
            finish = true;
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Common(extra));
    let _ = context;
    finish
}

