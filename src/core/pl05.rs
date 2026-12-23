#![allow(clippy::field_reassign_with_default)]
//! Character 5 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 5,
    focus_effect_id: 24,
    table_303f0: 10,
    table_303f4: 29,
    table_303f8: 15,
    table_303fc: 41,
    table_30400: 23,
    ex_attack_base_limit: 25,
    ex_attack_difficulty_scale: 2,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 200,
};

use crate::core::effect::{Effect, EffectUpdateContext, player_position};

/// `pl05.cpp: UpdateEffectType24`.
pub(crate) fn update_effect_type24(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 48.0 {
        effect.radius += 8.0;
    }
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, Vector5Extra, interpolate_2d};
use crate::core::unsorted::types::Float3;
use std::f32::consts::PI;


pub(crate) fn init_ex_attack_type5(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = Vector5Extra::default();
    extra.vector10 = Float3::new(0.0, 0.028, 0.0);
    manager.records[index].header_state = 2;
    let angle34 = context.rng.f32_signed_in_range(PI);
    let mag34 = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(angle34, mag34);
    extra.control34 = Float3::new(p[0], p[1], 0.0);
    let angle40 = context.rng.f32_signed_in_range(PI);
    let mag40 = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(angle40, mag40);
    extra.control40 = Float3::new(p[0], p[1], 0.0);
    extra.point1c = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    let opponent_pos = context.player_position(opponent);
    extra.spawn4c = Float3::new(
        context.rng.f32_signed_in_range(32.0) + opponent_pos.x,
        16.0,
        0.0,
    );
    extra.point28 = Float3::new(
        context.transform_x(opponent, extra.spawn4c.x),
        context.transform_y(opponent, extra.spawn4c.y),
        0.0,
    );
    manager.records[index].extra = Some(ExAttackExtra::Vector5(extra));
    false
}

pub(crate) fn init_ex_attack_type10(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = Vector5Extra::default();
    extra.vector10 = Float3::new(
        context.rng.f32_signed_in_range(0.001),
        0.025,
        0.0,
    );
    manager.records[index].timer.set_current(40);
    manager.records[index].header_state = 2;
    extra.point1c = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    let angle34 = context.rng.f32_signed_in_range(PI);
    let mag34 = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(angle34, mag34);
    extra.control34 = Float3::new(p[0], p[1], 0.0);
    let angle40 = context.rng.f32_signed_in_range(PI);
    let mag40 = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(angle40, mag40);
    extra.control40 = Float3::new(p[0], p[1], 0.0);
    extra.spawn4c = record_pos;
    extra.point28 = Float3::new(
        context.transform_x(opponent, record_pos.x),
        context.transform_y(opponent, record_pos.y),
        0.0,
    );
    manager.records[index].extra = Some(ExAttackExtra::Vector5(extra));
    false
}

pub(crate) fn update_ex_attack_types5_and_10(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let collision_size = Float3::new(6.0, 32.0, 0.0);
    let Some(ExAttackExtra::Vector5(mut extra)) = manager.records[index].extra.take() else {
        return false;
    };
    let mut finish = false;
    match extra.state {
        2 => {
            if timer > 12 {
                finish = true;
            }
        }
        1 => {
            if timer > 12 {
                let position = manager.records[index].position;
                if context.check_hit_areas(opponent, position, collision_size) == 2 {
                    extra.state = 2;
                    manager.records[index].timer.set_current(0);
                    manager.interrupt_record_vms(index);
                } else {
                    let new_pos = manager.records[index].position + extra.vector04;
                    manager.records[index].position = new_pos;
                    extra.vector04 += extra.vector10;
                    if extra.vector04.y > 4.5 {
                        extra.vector04.y = 4.5;
                    }
                    context
                        .player(opponent)
                        .append_box_record(new_pos, collision_size, 0);
                    if new_pos.y >= 480.0 {
                        finish = true;
                    }
                }
            }
        }
        _ => {
            let mut pos = manager.records[index].position;
            interpolate_2d(
                &mut pos.x,
                &mut pos.y,
                extra.point28.x,
                extra.point28.y,
                extra.point1c.x,
                extra.point1c.y,
                extra.control40.x,
                extra.control40.y,
                extra.control34.x,
                extra.control34.y,
                timer as f32,
                40.0,
            );
            manager.records[index].position = pos;
            if timer > 40 {
                manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                    side: side as usize,
                    vm_index: 0,
                    script: 9,
                });
                extra.state += 1;
                manager.records[index].position = extra.spawn4c;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
            }
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Vector5(extra));
    finish
}

