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

use crate::core::effect::{Effect, EffectUpdateContext, player_position};

/// `pl00.cpp: UpdateEffectType10`.
pub(crate) fn update_effect_type10(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 96.0 {
        effect.radius += 4.0;
    }
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::exattack::{CommonExtra, ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, interpolate_2d};
use std::f32::consts::PI;


pub(crate) fn init_ex_attack_type0(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_type_a(index, context, 0, 0)
}

pub(crate) fn init_ex_attack_type1(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    // Preserve the source's type-local point1C transform receiver.
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = CommonExtra::default();
    let angle = context.rng.f32_in_range(-PI);
    let p = crate::core::unsorted::fmath::polar(angle, 2.0);
    extra.motion04 = Float3::new(p[0], p[1], 0.0);
    extra.state = 0;
    manager.records[index].header_state = 2;
    manager.records[index].timer.set_current(90);
    let angle28 = context.rng.f32_signed_in_range(PI);
    let mag28 = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(angle28, mag28);
    extra.point28 = Float3::new(p[0], p[1], 0.0);
    let angle34 = context.rng.f32_signed_in_range(PI);
    let mag34 = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(angle34, mag34);
    extra.point34 = Float3::new(p[0], p[1], 0.0);
    extra.point10 = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    extra.spawn40.x = context.rng.f32_signed_in_range(64.0) + record_pos.x;
    extra.spawn40.y = context.rng.f32_signed_in_range(64.0) + record_pos.x;
    extra.point1c = Float3::new(
        context.transform_x(opponent, extra.spawn40.x),
        context.transform_y(opponent, extra.spawn40.y),
        0.0,
    );
    manager.records[index].extra = Some(ExAttackExtra::Common(extra));
    false
}

pub(crate) fn update_ex_attack_types0_and_1(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let collision_size = Float3::new(24.0, 24.0, 0.0);
    let timer = manager.record_timer(index);
    let opponent = manager.records[index].opponent_side;
    let side = manager.records[index].side;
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
            if timer > 20 {
                let position = manager.records[index].position;
                if context.check_hit_areas(opponent, position, collision_size) == 2 {
                    extra.state = 2;
                    manager.records[index].timer.set_current(0);
                    manager.interrupt_record_vms(index);
                } else {
                    manager.records[index].position += extra.motion04;
                    if (extra.motion04.x < 0.0 && manager.records[index].position.x < -144.0)
                        || (extra.motion04.x > 0.0 && manager.records[index].position.x > 144.0)
                    {
                        extra.motion04.x = -extra.motion04.x;
                    }
                    extra.motion04.y += 0.04;
                    if extra.motion04.y > 3.0 {
                        extra.motion04.y = 3.0;
                    }
                    let p = manager.records[index].position;
                    context.player(opponent).append_circle_record(p, 18.0, 0);
                    if p.y >= 480.0 {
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

