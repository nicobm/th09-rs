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

use crate::core::exattack::{EFFECT_SPECIAL_ATTACK_TRAIL, ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, interpolate_2d};
use crate::core::unsorted::types::Float3;


pub(crate) fn init_ex_attack_type13(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_type_a(index, context, 0, 3)
}

pub(crate) fn update_ex_attack_type13(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let collision_size = Float3::new(24.0, 24.0, 0.0);
    let ticked2 = manager.records[index].timer.has_ticked_every(2);
    let Some(ExAttackExtra::Common(mut extra)) = manager.records[index].extra.take() else {
        return false;
    };
    let mut finish = false;
    match extra.state {
        2 => {
            if timer > 20 {
                finish = true;
            }
        }
        1 => {
            if ticked2 {
                let position = manager.records[index].position;
                manager.events.push(ExAttackEvent::SpawnEffect {
                    side: opponent as usize,
                    id: EFFECT_SPECIAL_ATTACK_TRAIL,
                    position,
                    count: 1,
                    color: u32::MAX,
                });
            }
            if timer > 20 {
                let position = manager.records[index].position;
                if context.check_hit_areas(opponent, position, collision_size) == 2 {
                    extra.state = 2;
                    manager.records[index].timer.set_current(0);
                    manager.interrupt_record_vms(index);
                } else {
                    context.player(opponent).append_circle_record(position, 14.0, 0);
                }
                if timer > 300 {
                    extra.state = 2;
                    manager.records[index].timer.set_current(0);
                    manager.interrupt_record_vms(index);
                }
            }
        }
        _ => {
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
                180.0,
            );
            manager.records[index].position = pos;
            if timer > 180 {
                manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                    side: side as usize,
                    vm_index: 0,
                    script: 9,
                });
                extra.state += 1;
                manager.records[index].position = extra.spawn40;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
            }
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Common(extra));
    finish
}

