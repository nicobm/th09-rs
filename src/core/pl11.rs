//! Character 11 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 11,
    focus_effect_id: 31,
    table_303f0: 12,
    table_303f4: 10,
    table_303f8: 17,
    table_303fc: 40,
    table_30400: 25,
    ex_attack_base_limit: 10,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::pentagon_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    pentagon_focus_area(player, other, source)
}

use crate::core::effect::{Effect, EffectEvent, EffectVertex, EffectVertices, set_polar2d, transform_vertex};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::types::wrap_add;
use std::f32::consts::FRAC_PI_2;

pub(crate) fn draw_effect_type31(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManager,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let mut points = [Float3::default(); 10];
        let mut angle = effect.angle;
        set_polar2d(&mut points[0], angle, effect.radius);
        for point_index in [2usize, 4, 6, 8] {
            angle = wrap_add(angle, 1.256_637_1);
            set_polar2d(&mut points[point_index], angle, effect.radius);
        }
        points[1] = (points[0] - points[4]) / 1.618 + points[4];
        points[3] = (points[2] - points[6]) / 1.618 + points[6];
        points[5] = (points[4] - points[8]) / 1.618 + points[8];
        points[7] = (points[6] - points[0]) / 1.618 + points[0];
        points[9] = (points[8] - points[2]) / 1.618 + points[2];
        for point in &mut points {
            point.z = 0.0;
        }
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            center.pos = transform_vertex(origin, game_manager, render_origin);
            center.rhw = 1.0;
            center.diffuse = 0x2060_0040;
        }
        for (point_index, point) in points.iter().enumerate() {
            if let Some(vertex) = vertices.get_mut(point_index + 1) {
                vertex.pos = transform_vertex(*point + origin, game_manager, render_origin);
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
        }
        if let Some(vertex) = vertices.get_mut(11) {
            vertex.pos = transform_vertex(points[0] + origin, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x7060_0040;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: 12,
    });
}


/// `pl11.cpp: InitEffectType31`.
pub(crate) fn init_effect_type31(effect: &mut Effect) -> i32 {
    effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.segments = 32;
    effect.radius = 16.0;
    effect.frequency_or_duration = 1.0;
    effect.draw_flag = 1;
    effect.angle = -FRAC_PI_2;
    0
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, interpolate_2d};
use std::f32::consts::PI;


pub(crate) fn init_ex_attack_type19(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_ring(index, context, false)
}

pub(crate) fn update_ex_attack_type19(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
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
                    script: 9,
                });
                if let Some(vm) = manager.records[index].vms.first_mut() {
                    vm.flags &= !2;
                }
            }
        }
        1 => {
            extra.vertices4c[0].u += extra.drift67c;
            if extra.vertices4c[0].u < 0.0 {
                for vertex in &mut extra.vertices4c {
                    vertex.u += 1.0;
                }
            }
            extra.vertices4c[0].v += extra.drift67c;
            if extra.vertices4c[0].v < 0.0 {
                for vertex in &mut extra.vertices4c {
                    vertex.v += 1.0;
                }
            }
            let mut angle = -PI;
            for sample in 0..32usize {
                extra.vertices4c[sample + 1].u += extra.drift67c;
                if extra.vertices4c[sample + 1].u < 0.0 {
                    for vertex in &mut extra.vertices4c {
                        vertex.u += 1.0;
                    }
                }
                extra.vertices4c[sample + 1].v += extra.drift67c;
                if extra.vertices4c[sample + 1].v < 0.0 {
                    for vertex in &mut extra.vertices4c {
                        vertex.v += 1.0;
                    }
                }
                extra.magnitudes578[sample] += extra.angular_steps5fc[sample];
                let p = crate::core::unsorted::fmath::polar(angle, extra.magnitudes578[sample]);
                extra.history3e8[sample + 1] = Float3::new(
                    p[0] + extra.spawn40.x,
                    p[1] + extra.spawn40.y,
                    extra.spawn40.z,
                );
                angle += 0.202_683_4;
            }
            if timer < 300 && timer > 20 {
                let opponent_pos = context.players[opponent as usize].position;
                let delta = opponent_pos - manager.records[index].position;
                if delta.x * delta.x + delta.y * delta.y <= 4096.0 {
                    let player = context.player(opponent);
                    player.movement.speed_multiplier2 *= 0.4;
                    player.movement.speed_multiplier3 *= 0.4;
                }
            }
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

