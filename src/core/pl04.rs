//! Character 4 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 4,
    focus_effect_id: 26,
    table_303f0: 10,
    table_303f4: 29,
    table_303f8: 15,
    table_303fc: 38,
    table_30400: 23,
    ex_attack_base_limit: 15,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::offset_capsule_focus_area;
use crate::core::player::{PlayerEnemyCallbackState, PlayerRangeSource, PlayerState};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    offset_capsule_focus_area(player, other, source, 0.5)
}

/// `pl04.cpp: UpdateFocusedEnemyCharacter4`: drift reaches -1.5 after 120
/// frames of the special-attack timer.
pub fn update_focused_enemy(
    enemy: &mut PlayerEnemyCallbackState,
    rng: &mut Rng,
    framerate_multiplier: f32,
) {
    enemy.value_2d98 = rng.f32_signed_in_range(0.1);
    let value = if enemy.special_attack_timer.current > 120 {
        -1.5
    } else {
        enemy.special_attack_timer.current as f32 * -0.012_5
    };
    enemy.value_2d9c = value;
    enemy.value_2da0 = 0;
    enemy.special_attack_timer.tick(framerate_multiplier);
}

use crate::core::effect::{Effect, EffectEvent, EffectUpdateContext, EffectVertices, player_movement_angle, player_position, set_polar2d, transform_vertex};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::types::{PI, TWO_PI, wrap_add};
use std::f32::consts::FRAC_PI_2;

pub(crate) fn draw_effect_type34(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManager,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    let Some(vertices) = effect.vertices.type34_mut() else {
        return;
    };
    let alpha = if vertices.state00 == 0 {
        255u8
    } else {
        (255i32.wrapping_sub(effect.timer.current.wrapping_mul(255) / 50)) as u8
    };
    let origin = effect.position;
    let width50 = vertices.width50;
    let mut angle = -PI;
    let _ = wrap_add(angle, -FRAC_PI_2);
    if let Some(center) = vertices.fan54.get_mut(0) {
        center.pos = transform_vertex(origin, game_manager, render_origin);
        center.diffuse = ((alpha as u32) << 22) | 0x00FF_0000;
        center.rhw = 1.0;
    }
    let fan_color = ((alpha as u32) << 24) | 0x00FF_0000;
    for index in 0..32usize {
        if angle >= PI {
            angle -= TWO_PI;
        }
        if let Some(vertex) = vertices.fan54.get_mut(index + 1) {
            let mut pos = Float3::new(0.0, 0.0, 0.0);
            set_polar2d(&mut pos, angle, width50);
            pos += origin;
            vertex.pos = transform_vertex(pos, game_manager, render_origin);
            vertex.diffuse = fan_color;
            vertex.rhw = 1.0;
        }
        angle += 0.202_683_4;
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: 33,
    });
    events.push(EffectEvent::FlushVertexBuffer { effect_index });
    let line_color = ((alpha as u32) << 24) | 0x00FF_FFFF;
    let mut layer = 0usize;
    loop {
        for index in 0..32usize {
            if angle >= PI {
                angle -= TWO_PI;
            }
            let jitter = vertices
                .jitter_ce8
                .get(layer)
                .and_then(|row| row.get(index))
                .copied()
                .unwrap_or(0.0);
            if let Some(row) = vertices.lines2e8.get_mut(layer)
                && let Some(vertex) = row.get_mut(index)
            {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, jitter + width50);
                pos += origin;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.diffuse = line_color;
                vertex.rhw = 1.0;
            }
            angle += 0.202_683_4;
        }
        events.push(EffectEvent::DrawLineStrip {
            effect_index,
            layer,
            vertex_count: 32,
        });
        if vertices.state00 == 0 {
            break;
        }
        angle += 0.050_670_85;
        layer += 1;
        if layer >= 4 {
            break;
        }
    }
    vertices.unknown4c = 0;
}

pub(crate) fn update_effect_type34(effect: &mut Effect, context: &mut EffectUpdateContext<'_>) -> i32 {
    let Some(vertices) = effect.vertices.type34_mut() else {
        return 1;
    };
    if vertices.state00 == 0 {
        let remaining = 1.0 - effect.timer.sub_frame * 0.02;
        vertices.width50 = (1.0 - remaining * remaining) * 64.0;
        if effect.timer.current >= 50 {
            vertices.state00 = 1;
            effect.timer.set_current(0);
        }
    } else {
        for layer in 0..4usize {
            for index in 0..32usize {
                let value = context
                    .rng
                    .f32_signed_in_range(effect.timer.sub_frame);
                if let Some(row) = vertices.jitter_ce8.get_mut(layer)
                    && let Some(slot) = row.get_mut(index)
                {
                    *slot = value;
                }
            }
        }
        if effect.timer.current >= 30 {
            return 0;
        }
    }
    1
}

/// `pl04.cpp: InitEffectType34`.
pub(crate) fn init_effect_type34(effect: &mut Effect) -> i32 {
    effect.vertices = EffectVertices::Type34(Box::default());
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.angle = effect.velocity.x;
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.frequency_or_duration = 1.0;
    effect.segments = 32;
    effect.radius = 16.0;
    effect.draw_flag = 1;
    if let EffectVertices::Type34(vertices) = &mut effect.vertices {
        vertices.width50 = 0.0;
        vertices.state00 = 0;
    }
    0
}

/// `pl04.cpp: UpdateEffectType26`.
pub(crate) fn update_effect_type26(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 112.0 {
        effect.radius += 8.0;
    }
    effect.position = player_position(context.players, side_index);
    let target = wrap_add(player_movement_angle(context.players, side_index), PI);
    let mut difference = target - effect.angle;
    if target > effect.angle {
        if difference > PI {
            difference -= TWO_PI;
        }
    } else if difference < -PI {
        difference += TWO_PI;
    }
    effect.angle = wrap_add(effect.angle, difference * 0.125);
    1
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackFanVertex, ExAttackManager, ExAttackManagerContext, FanExtra, SOUND_LASER_0, interpolate_2d};


pub(crate) fn init_ex_attack_type14(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = FanExtra::default();
    let angle = context.rng.f32_in_range(0.196_349_55) + FRAC_PI_2;
    let p = crate::core::unsorted::fmath::polar(angle, 2.0);
    extra.motion04 = Float3::new(p[0], p[1], 0.0);
    extra.state = 0;
    manager.records[index].header_state = 2;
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
    extra.spawn40.x = context
        .rng
        .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
    extra.spawn40.y = context.rng.f32_in_range(128.0);
    extra.point1c = Float3::new(
        context.transform_x(opponent, extra.spawn40.x),
        context.transform_y(opponent, extra.spawn40.y),
        0.0,
    );
    extra.value50 = 4.0;
    manager.records[index].extra = Some(ExAttackExtra::Fan(Box::new(extra)));
    false
}

pub(crate) fn init_ex_attack_type22(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let parameter = manager.records[index].parameter_vector.unwrap_or_default();
    let mut extra = FanExtra::default();
    let p = crate::core::unsorted::fmath::polar(parameter.z, 2.0);
    extra.motion04 = Float3::new(p[0], p[1], 0.0);
    extra.state = 0;
    manager.records[index].header_state = 2;
    let a = context.rng.f32_signed_in_range(PI);
    let m = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(a, m);
    extra.point28 = Float3::new(p[0], p[1], 0.0);
    let a = context.rng.f32_signed_in_range(PI);
    let m = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(a, m);
    extra.point34 = Float3::new(p[0], p[1], 0.0);
    extra.point10 = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    extra.spawn40 = Float3::new(parameter.x, parameter.y, 0.0);
    extra.point1c = Float3::new(
        context.transform_x(opponent, extra.spawn40.x),
        context.transform_y(opponent, extra.spawn40.y),
        0.0,
    );
    extra.value50 = 4.0;
    manager.records[index].extra = Some(ExAttackExtra::Fan(Box::new(extra)));
    false
}

pub(crate) fn update_ex_attack_types14_and_22(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let collision_size = Float3::new(24.0, 24.0, 0.0);
    let Some(ExAttackExtra::Fan(mut extra)) = manager.records[index].extra.take() else {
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
        1 => {
            let position = manager.records[index].position;
            let opponent_pos = context.players[opponent as usize].position;
            let delta = opponent_pos - position;
            manager.records[index].position += extra.motion04;
            let new_pos = manager.records[index].position;
            if context.check_hit_areas(opponent, new_pos, collision_size) == 2
                || new_pos.y > 480.0
            {
                finish = true;
            } else if delta.x * delta.x + delta.y * delta.y < 9216.0 {
                manager.events.push(ExAttackEvent::PlaySound {
                    id: SOUND_LASER_0,
                    pan: if opponent != 0 { 500 } else { -500 },
                });
                if let Some(vm) = manager.records[index].vms.first_mut() {
                    vm.flags &= !1;
                    vm.ip = None;
                    vm.color1 = [255; 4];
                }
                extra.state += 1;
                manager.records[index].timer.set_current(0);
            }
        }
        2 => {
            let t = timer as f32;
            let remaining = 1.0 - t * 0.020_833_334;
            extra.value50 = (1.0 - remaining * remaining) * 64.0;
            let value50 = extra.value50;
            let position = manager.records[index].position;
            if timer > 1 {
                if context.check_hit_areas(opponent, position, collision_size) == 2 {
                    extra.state += 1;
                    manager.records[index].timer.set_current(0);
                } else {
                    context
                        .player(opponent)
                        .append_circle_record(position, value50 * 0.8, 0);
                }
                if timer >= 30 {
                    extra.state += 1;
                    manager.records[index].timer.set_current(0);
                }
            }
        }
        3 => {
            let timer_f = timer as f32;
            let mut angle = -PI;
            for group in 0..4usize {
                for sample in 0..32usize {
                    if angle >= PI {
                        angle -= TWO_PI;
                    }
                    extra.fan_groups2e8[group][0].pos.z = 0.0;
                    extra.random_d38[group][sample] =
                        context.rng.f32_signed_in_range(timer_f);
                    angle += 0.202_683_4;
                }
                angle += 0.050_670_85;
            }
            if timer >= 30 {
                finish = true;
            }
        }
        _ => {}
    }
    manager.records[index].extra = Some(ExAttackExtra::Fan(extra));
    finish
}

pub(crate) fn draw_ex_attack_types14_and_22(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) {
    let side = manager.records[index].side;
    let position = manager.records[index].position;
    let timer = manager.records[index].timer.current;
    let Some(ExAttackExtra::Fan(mut extra)) = manager.records[index].extra.take() else {
        return;
    };
    if extra.state >= 2 {
        let mut angle = -PI;
        let alpha: i32 = if extra.state == 2 {
            0xFF
        } else {
            0xFF - timer * 0xFF / 30
        };
        extra.center_fan54[0].pos = Float3::new(
            context.transform_x(side, position.x),
            context.transform_y(side, position.y),
            0.0,
        );
        extra.center_fan54[0].rhw = 1.0;
        extra.center_fan54[0].diffuse = (((alpha / 2) as u32) << 24) | 0x00FF_FFFF;
        for i in 1..33usize {
            if angle >= PI {
                angle -= TWO_PI;
            }
            let p = crate::core::unsorted::fmath::polar(angle, extra.value50);
            extra.center_fan54[i] = ExAttackFanVertex {
                pos: Float3::new(
                    context.transform_x(side, p[0] + position.x),
                    context.transform_y(side, p[1] + position.y),
                    0.0,
                ),
                rhw: 1.0,
                diffuse: ((alpha as u32) << 24) | 0x00FF_4040,
            };
            angle += 0.202_683_4;
        }
        if let Some(vm) = manager.records[index].vms.first_mut() {
            vm.color1 = [255; 4];
        }
        manager.events.push(ExAttackEvent::DrawTriangleFan {
            record_index: index,
            vertex_count: 33,
        });
        let group_count = if extra.state == 1 { 1 } else { 4 };
        for group in 0..group_count {
            for sample in 0..32usize {
                if angle >= PI {
                    angle -= TWO_PI;
                }
                let radius = extra.random_d38[group][sample] + extra.value50;
                let p = crate::core::unsorted::fmath::polar(angle, radius);
                extra.fan_groups2e8[group][sample] = ExAttackFanVertex {
                    pos: Float3::new(
                        context.transform_x(side, p[0] + position.x),
                        context.transform_y(side, p[1] + position.y),
                        0.0,
                    ),
                    rhw: 1.0,
                    diffuse: ((alpha as u32) << 24) | 0x00FF_FFFF,
                };
                angle += 0.202_683_4;
            }
            manager.events.push(ExAttackEvent::DrawLineStrip {
                record_index: index,
                group,
            });
            if extra.state != 1 {
                angle += 0.050_670_85;
            }
        }
        extra.draw_pending4c = 0;
    }
    manager.records[index].extra = Some(ExAttackExtra::Fan(extra));
}

