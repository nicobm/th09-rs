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
