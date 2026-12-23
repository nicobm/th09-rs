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
