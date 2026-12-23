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

use crate::core::effect::{Effect, EffectUpdateContext, player_position, player_velocity_x};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3};

/// `pl10.cpp: UpdateEffectType30`.
pub(crate) fn update_effect_type30(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.aperture_or_scale < FRAC_PI_2 {
        effect.aperture_or_scale += 0.031_415_93;
    }
    effect.position = player_position(context.players, side_index);
    effect.angle = -FRAC_PI_2;
    1
}

/// `pl10.cpp: UpdateEffectType31`.
pub(crate) fn update_effect_type31(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 128.0 {
        effect.radius += 6.0;
    }
    let velocity_x = player_velocity_x(context.players, side_index);
    if velocity_x < 0.0 {
        effect.angle += (-2.0 * FRAC_PI_3 - effect.angle) * 0.02;
    } else if velocity_x > 0.0 {
        effect.angle += (-FRAC_PI_3 - effect.angle) * 0.02;
    } else {
        effect.angle += (-FRAC_PI_2 - effect.angle) * 0.05;
    }
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::effect::{EffectVertex, EffectVertices};
use crate::core::unsorted::types::Float3;

/// `pl10.cpp: InitEffectType30`.
pub(crate) fn init_effect_type30(effect: &mut Effect) -> i32 {
    effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.aperture_or_scale = 0.0;
    effect.segments = 16;
    effect.frequency_or_duration = 1.0;
    effect.radius = 128.0;
    effect.draw_flag = 1;
    effect.angle = -FRAC_PI_2;
    0
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, Type18Extra, interpolate_2d};
use crate::core::unsorted::types::wrap_add;
use std::f32::consts::PI;


pub(crate) fn init_ex_attack_types18_and_24(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
    variant24: bool,
) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = Type18Extra::default();
    if variant24 {
        manager.records[index].timer.set_current(90);
    }
    let angle = context.rng.f32_in_range(-PI);
    let p = crate::core::unsorted::fmath::polar(angle, 2.0);
    extra.motion04 = Float3::new(p[0], p[1], 0.0);
    manager.records[index].header_state = 2;
    let a = context.rng.f32_signed_in_range(PI);
    let m = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(a, m);
    extra.control28 = Float3::new(p[0], p[1], 0.0);
    let a = context.rng.f32_signed_in_range(PI);
    let m = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(a, m);
    extra.control34 = Float3::new(p[0], p[1], 0.0);
    extra.point10 = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    if variant24 {
        extra.spawn40 = record_pos;
    } else {
        extra.spawn40.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
        extra.spawn40.y = context.rng.f32_in_range(128.0);
    }
    extra.point1c = Float3::new(
        context.transform_x(opponent, extra.spawn40.x),
        context.transform_y(opponent, extra.spawn40.y),
        0.0,
    );
    manager.records[index].extra = Some(ExAttackExtra::Type18(Box::new(extra)));
    false
}

pub(crate) fn update_ex_attack_types18_and_24(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let collision_size = Float3::new(24.0, 24.0, 0.0);
    let Some(ExAttackExtra::Type18(mut extra)) = manager.records[index].extra.take() else {
        return false;
    };
    let mut finish = false;
    match extra.state {
        0 => {
            let mut pos = manager.records[index].position;
            interpolate_2d(
                &mut pos.x,
                &mut pos.y,
                extra.point1c.x,
                extra.point1c.y,
                extra.point10.x,
                extra.point10.y,
                extra.control34.x,
                extra.control34.y,
                extra.control28.x,
                extra.control28.y,
                timer as f32,
                90.0,
            );
            manager.records[index].position = pos;
            if timer > 90 {
                for (vm_index, script) in [9, 10, 10, 10].into_iter().enumerate() {
                    manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index,
                        script,
                    });
                }
                extra.state += 1;
                manager.records[index].position = extra.spawn40;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
                let pos = manager.records[index].position;
                extra.angle4c = context.players[opponent as usize].angle_to_player(pos);
                extra.speed50 = 0.2;
                extra.reflected54 = 0;
                extra.trail_positions58 = [pos; 16];
                let rotation = manager.records[index].rotation;
                extra.trail_angles118 = [rotation; 16];
            }
        }
        2 => {
            if timer > 20 {
                finish = true;
            }
        }
        1 => {
            for i in (1..16).rev() {
                extra.trail_positions58[i] = extra.trail_positions58[i - 1];
                extra.trail_angles118[i] = extra.trail_angles118[i - 1];
            }
            let pos = manager.records[index].position;
            extra.trail_positions58[0] = pos;
            extra.trail_angles118[0] = extra.angle4c;
            {
                let record = &mut manager.records[index];
                if let Some(vm) = record.vms.get_mut(0) {
                    vm.rotation.z = extra.angle4c;
                    vm.flags |= 4;
                }
                let offsets = [
                    extra.trail_positions58[1] - pos,
                    extra.trail_positions58[3] - pos,
                    extra.trail_positions58[5] - pos,
                ];
                let angles = [
                    extra.trail_angles118[1],
                    extra.trail_angles118[3],
                    extra.trail_angles118[5],
                ];
                for vm_index in 1..4 {
                    if let Some(vm) = record.vms.get_mut(vm_index) {
                        vm.pos2 = offsets[vm_index - 1];
                        vm.rotation.z = angles[vm_index - 1];
                        vm.flags |= 4;
                    }
                }
            }
            if timer > 20 {
                let p = crate::core::unsorted::fmath::polar(extra.angle4c, extra.speed50);
                extra.motion04 = Float3::new(p[0], p[1], 0.0);
                extra.speed50 += 0.1;
                if context.check_hit_areas(opponent, pos, collision_size) == 2 {
                    extra.state = 2;
                    manager.records[index].timer.set_current(0);
                    manager.interrupt_record_vms(index);
                    manager.records[index].extra = Some(ExAttackExtra::Type18(extra));
                    return false;
                }
                manager.records[index].position += extra.motion04;
                let new_pos = manager.records[index].position;
                if extra.reflected54 == 0
                    && (new_pos.x < -144.0 || new_pos.x > 144.0)
                {
                    extra.motion04.x = -extra.motion04.x;
                    extra.angle4c = wrap_add(PI - extra.angle4c, 0.0);
                    extra.reflected54 = 1;
                }
                let p = crate::core::unsorted::fmath::polar(extra.angle4c, extra.speed50);
                let collision_point = Float3::new(p[0], p[1], 0.0) + new_pos;
                context
                    .player(opponent)
                    .append_circle_record(collision_point, 12.0, 0);
                if new_pos.y >= 480.0 {
                    finish = true;
                }
            }
        }
        _ => {}
    }
    manager.records[index].extra = Some(ExAttackExtra::Type18(extra));
    finish
}

