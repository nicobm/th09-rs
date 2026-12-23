//! Character 9 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 9,
    focus_effect_id: 29,
    table_303f0: 15,
    table_303f4: 13,
    table_303f8: 20,
    table_303fc: 42,
    table_30400: 28,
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

use crate::core::player::character::ring_lobes_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    ring_lobes_focus_area(player, other, source)
}

use crate::core::effect::{Effect, EffectEvent, EffectVertex, EffectVertices, set_polar2d, transform_vertex};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::types::{PI, TWO_PI, wrap_add};
use std::f32::consts::FRAC_PI_3;

pub(crate) fn draw_effect_type29(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManager,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag == 0 {
        return;
    }
    let segments = effect.segments;
    if segments <= 1 {
        return;
    }
    let radius = effect.radius;
    let origin = effect.position;
    let center_angle = effect.angle;
    let Some(vertices) = effect.vertices.flat_mut() else {
        return;
    };
    let step = TWO_PI / (segments - 1) as f32;
    let mut angle = -PI;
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
            set_polar2d(&mut pos, angle, radius);
            pos += origin;
            vertex.pos = transform_vertex(pos, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x7060_0040;
        }
        angle += step;
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (segments + 1) as u32,
    });
    let small_segments = segments / 2;
    if small_segments <= 1 {
        return;
    }
    let small_step = TWO_PI / (small_segments - 1) as f32;
    let offsets = [0.0, FRAC_PI_3, 2.0 * FRAC_PI_3, PI, 4.0 * FRAC_PI_3, 5.0 * FRAC_PI_3];
    let mut fan_offset = (segments + 1) as usize;
    for add_angle in offsets {
        let angle_base = wrap_add(center_angle, add_angle);
        let mut fan_angle = angle_base;
        let mut centre = Float3::new(0.0, 0.0, 0.0);
        set_polar2d(&mut centre, fan_angle, radius + 24.0);
        centre += origin;
        if let Some(vertex) = vertices.get_mut(fan_offset) {
            vertex.pos = transform_vertex(centre, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x4060_0040;
        }
        fan_offset += 1;
        for _ in 0..small_segments {
            if fan_angle >= PI {
                fan_angle -= TWO_PI;
            }
            if let Some(vertex) = vertices.get_mut(fan_offset) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, fan_angle, 24.0);
                pos += centre;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
            fan_angle += small_step;
            fan_offset += 1;
        }
        events.push(EffectEvent::DrawTriangleFan {
            effect_index,
            vertex_offset: fan_offset - (small_segments as usize + 1),
            vertex_count: (small_segments + 1) as u32,
        });
    }
}


/// `pl09.cpp: InitEffectType29`.
pub(crate) fn init_effect_type29(effect: &mut Effect) -> i32 {
    effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 198]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.angle = 0.0;
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.segments = 32;
    effect.radius = 32.0;
    effect.frequency_or_duration = 1.0;
    effect.draw_flag = 1;
    0
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, Type17Extra, interpolate_2d};


pub(crate) fn init_ex_attack_type17(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let _ = context.rng.f32_in_range(-PI);
    let mut extra = Type17Extra::default();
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
    extra.spawn40.y = context.rng.f32_in_range(128.0);
    extra.point1c = Float3::new(
        context.transform_x(opponent, extra.spawn40.x),
        context.transform_y(opponent, extra.spawn40.y),
        0.0,
    );
    extra.scalar04 = 0.0;
    extra.scalar0c = 0.0;
    extra.scalar08 = context.rng.f32_in_range(2.0) + 0.5;
    manager.records[index].extra = Some(ExAttackExtra::Type17(extra));
    false
}

pub(crate) fn update_ex_attack_type17(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let collision_size = Float3::new(24.0, 24.0, 0.0);
    let Some(ExAttackExtra::Type17(mut extra)) = manager.records[index].extra.take() else {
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
                let pos = manager.records[index].position;
                if context.check_hit_areas(opponent, pos, collision_size) == 2 {
                    extra.state = 2;
                    manager.records[index].timer.set_current(0);
                    manager.interrupt_record_vms(index);
                } else {
                    let motion = Float3::new(extra.scalar04, extra.scalar08, extra.scalar0c);
                    manager.records[index].position += motion;
                    let pos = manager.records[index].position;
                    let radius = if extra.variant4c < 2 { 28.0 } else { 18.0 };
                    context.player(opponent).append_circle_record(pos, radius, 0);
                    if pos.y >= 512.0 {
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
                extra.control34.x,
                extra.control34.y,
                extra.control28.x,
                extra.control28.y,
                timer as f32,
                90.0,
            );
            manager.records[index].position = pos;
            if timer > 90 {
                extra.variant4c = context.rng.u16_mod(4) as i16;
                manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                    side: side as usize,
                    vm_index: 0,
                    script: i32::from(extra.variant4c) + 9,
                });
                extra.state += 1;
                manager.records[index].position = extra.spawn40;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
            }
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Type17(extra));
    finish
}

