//! Character 12 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 12,
    focus_effect_id: 32,
    table_303f0: 12,
    table_303f4: 10,
    table_303f8: 17,
    table_303fc: 41,
    table_30400: 25,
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

use crate::core::effect::{Effect, EffectEvent, EffectUpdateContext, EffectVertex, EffectVertices, player_position, set_polar2d, transform_vertex};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::types::{Float3, PI, TWO_PI};

pub(crate) fn draw_effect_type32(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManager,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag == 0 {
        return;
    }
    let Some(vertices) = effect.vertices.flat_mut() else {
        return;
    };
    let segments = effect.segments;
    if segments <= 1 {
        return;
    }
    let angle_step = TWO_PI / (segments - 1) as f32;
    let mut angle = -PI;
    let origin = effect.position;
    if let Some(center) = vertices.get_mut(0) {
        center.pos = transform_vertex(origin, game_manager, render_origin);
        center.rhw = 1.0;
        center.diffuse = 0x4060_0040;
    }
    for vertex_index in 1..=segments as usize {
        if angle >= PI {
            angle -= TWO_PI;
        }
        if let Some(vertex) = vertices.get_mut(vertex_index) {
            let mut pos = Float3::new(0.0, 0.0, 0.0);
            set_polar2d(&mut pos, angle, effect.radius);
            pos += origin;
            vertex.pos = transform_vertex(pos, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x7060_0040;
        }
        angle += angle_step;
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (segments + 1) as u32,
    });
}


/// `pl12.cpp: UpdateEffectType32`.
pub(crate) fn update_effect_type32(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    if effect.radius > 0.0 {
        effect.draw_flag = 1;
        effect.radius -= 32.0;
    } else {
        effect.draw_flag = 0;
    }
    effect.position = player_position(context.players, side_index);
    1
}

/// `pl12.cpp: UpdateEffectType33`.
pub(crate) fn update_effect_type33(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 96.0 {
        effect.radius += 16.0;
    }
    effect.position = player_position(context.players, side_index);
    1
}

/// `pl12.cpp: InitEffectType32`.
pub(crate) fn init_effect_type32(effect: &mut Effect) -> i32 {
    effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.angle = effect.velocity.x;
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.segments = 32;
    effect.radius = 640.0;
    effect.frequency_or_duration = 1.0;
    effect.draw_flag = 1;
    0
}

use crate::core::bullet::BulletSpawnDescriptor;
use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, Type20Extra, interpolate_2d};
use crate::core::unsorted::types::wrap_add;


pub(crate) fn init_ex_attack_type21(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_ring(index, context, true)
}

pub(crate) fn init_ex_attack_type20(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = Type20Extra::default();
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
    extra.spawn40.x = context
        .rng
        .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
    extra.spawn40.y = context.rng.f32_in_range(144.0) + 32.0;
    extra.point1c = Float3::new(
        context.transform_x(opponent, extra.spawn40.x),
        context.transform_y(opponent, extra.spawn40.y),
        0.0,
    );
    extra.speed4c = 1.0;
    extra.angle50 = context.rng.f32_signed_in_range(PI);
    extra.angle_step54 = if context.rng.u16_mod(2) != 0 {
        0.104_719_76
    } else {
        -0.104_719_76
    };
    extra.counter58 = 0;
    manager.records[index].extra = Some(ExAttackExtra::Type20(extra));
    false
}

pub(crate) fn update_ex_attack_type20(manager: &mut ExAttackManager, index: usize, _context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let opponent = manager.records[index].opponent_side;
    let Some(ExAttackExtra::Type20(mut extra)) = manager.records[index].extra.take() else {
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
            if timer >= 30 {
                finish = true;
            } else if manager.records[index].timer.has_ticked_every(2) {
                let descriptor = BulletSpawnDescriptor {
                    position: manager.records[index].position,
                    color: (extra.counter58 % 3) as i16,
                    angle: extra.angle50,
                    speed1: extra.speed4c,
                    bullet_type: 21,
                    aim_mode: 5,
                    count1: 8,
                    count2: 1,
                    transform_flags: 0,
                    ..BulletSpawnDescriptor::default()
                };
                manager.spawn_bullet_event(opponent, descriptor, false);
                extra.angle50 += extra.angle_step54;
                extra.counter58 = extra.counter58.wrapping_add(1);
                extra.speed4c += 0.2;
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
                extra.control34.x,
                extra.control34.y,
                extra.control28.x,
                extra.control28.y,
                timer as f32,
                90.0,
            );
            manager.records[index].position = pos;
            if timer > 90 {
                extra.state += 1;
                manager.records[index].position = extra.spawn40;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
                if let Some(vm) = manager.records[index].vms.first_mut() {
                    vm.flags &= !2;
                }
            }
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Type20(extra));
    finish
}

pub(crate) fn update_ex_attack_type21(manager: &mut ExAttackManager, index: usize, _context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let Some(ExAttackExtra::Ring(mut extra)) = manager.records[index].extra.take() else {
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
                extra.state += 1;
                manager.records[index].position = extra.spawn40;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
                manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                    side: side as usize,
                    vm_index: 0,
                    script: 11,
                });
                if let Some(vm) = manager.records[index].vms.first_mut() {
                    vm.flags &= !2;
                }
            }
        }
        1 => {
            let mut uv_angle = extra.angle688;
            let mut history_angle = -PI;
            for sample in 0..32usize {
                let uv = crate::core::unsorted::fmath::polar(uv_angle, 0.5);
                extra.vertices4c[sample + 1].u = uv[0] + 0.5;
                extra.vertices4c[sample + 1].v = uv[1] + 0.5;
                uv_angle = wrap_add(uv_angle, 0.202_683_4);
                extra.magnitudes578[sample] += extra.angular_steps5fc[sample];
                let p = crate::core::unsorted::fmath::polar(
                    history_angle,
                    extra.magnitudes578[sample],
                );
                extra.history3e8[sample + 1] = Float3::new(
                    p[0] + extra.spawn40.x,
                    p[1] + extra.spawn40.y,
                    extra.spawn40.z,
                );
                history_angle += 0.202_683_4;
            }
            extra.angle688 = wrap_add(extra.angle688, 0.052_359_88);
            let position = manager.records[index].position;
            manager.events.push(ExAttackEvent::ConvertNearbyBullets {
                record_index: index,
                side: opponent as usize,
                position,
                radius_squared: 1024.0,
                primary: true,
            });
            manager.events.push(ExAttackEvent::ConvertNearbyBullets {
                record_index: index,
                side: opponent as usize,
                position,
                radius_squared: 1024.0,
                primary: false,
            });
            let flags = manager.records[index]
                .vms
                .first()
                .map_or(0u32, |vm| vm.flags & 0xFF);
            if flags & 1 == 0 {
                finish = true;
            }
        }
        2 if timer > 20 => finish = true,
        2 => {}
        _ => {}
    }
    manager.records[index].extra = Some(ExAttackExtra::Ring(extra));
    finish
}

pub(crate) fn draw_ex_attack_types19_and_21(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) {
    let side = manager.records[index].side;
    let alpha = manager
        .records[index]
        .vms
        .first()
        .map_or(255u8, |vm| vm.color1[3]);
    let Some(ExAttackExtra::Ring(mut extra)) = manager.records[index].extra.take() else {
        return;
    };
    if extra.state >= 1 {
        let mut angle = -PI;
        let first = extra.history3e8[0];
        extra.vertices4c[0].pos = Float3::new(
            context.transform_x(side, first.x),
            context.transform_y(side, first.y),
            0.0,
        );
        extra.vertices4c[0].diffuse = ((alpha as u32) << 24) | 0x00FF_FFFF;
        for step in 0..31usize {
            if angle >= PI {
                angle -= TWO_PI;
            }
            let hist = extra.history3e8[step + 1];
            extra.vertices4c[step + 1].pos = Float3::new(
                context.transform_x(side, hist.x),
                context.transform_y(side, hist.y),
                0.0,
            );
            extra.vertices4c[step + 1].diffuse = 0x0080_80FF;
            angle += 0.202_683_4;
        }
        extra.vertices4c[32] = extra.vertices4c[1];
        manager.events.push(ExAttackEvent::DrawTexturedTriangleFan {
            record_index: index,
            vertex_count: 33,
        });
    }
    extra.draw_pending684 = 0;
    manager.records[index].extra = Some(ExAttackExtra::Ring(extra));
}

