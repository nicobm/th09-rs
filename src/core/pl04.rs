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
