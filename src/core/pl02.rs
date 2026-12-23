//! Character 2 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 2,
    focus_effect_id: 17,
    table_303f0: 19,
    table_303f4: 38,
    table_303f8: 24,
    table_303fc: 45,
    table_30400: 32,
    ex_attack_base_limit: 11,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: f32::INFINITY,
    updates_while_side_flag0: true,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::directional_cone_focus_area;
use crate::core::player::{PlayerEnemyCallbackState, PlayerRangeSource, PlayerState};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    directional_cone_focus_area(player, other, source)
}

/// `pl02.cpp: UpdateFocusedEnemyCharacter2`: clears the drift offsets and
/// the unknown 2da0 word while the special-attack timer advances.
pub fn update_focused_enemy(
    enemy: &mut PlayerEnemyCallbackState,
    _rng: &mut Rng,
    framerate_multiplier: f32,
) {
    enemy.value_2d98 = 0.0;
    enemy.value_2d9c = 0.0;
    enemy.value_2da0 = 0;
    enemy.special_attack_timer.tick(framerate_multiplier);
}

use crate::core::effect::{Effect, EffectEvent, EffectUpdateContext, EffectVertex, EffectVertices, player_movement_angle, player_position, set_polar2d};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::types::{PI, TWO_PI, wrap_add};
use std::f32::consts::FRAC_PI_2;

pub(crate) fn draw_effect_type16(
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
        let segments = effect.segments;
        if segments <= 1 {
            return;
        }
        let angle_step = PI / (segments - 1) as f32;
        let mut angle = 0.0;
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            let center_y = origin.y - 432.0;
            center.pos = Float3::new(
                game_manager.transform_popup_x(render_origin.x, origin.x),
                game_manager.transform_popup_y(render_origin.y, center_y),
                origin.z,
            );
            center.rhw = 1.0;
            center.diffuse = 0x3060_0040;
        }
        for vertex_index in 1..=segments as usize {
            if let Some(vertex) = vertices.get_mut(vertex_index) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, 448.0);
                pos.x *= effect.aperture_or_scale;
                pos += origin;
                let vertex_y = pos.y - 432.0;
                vertex.pos = Float3::new(
                    game_manager.transform_popup_x(render_origin.x, pos.x),
                    game_manager.transform_popup_y(render_origin.y, vertex_y),
                    pos.z,
                );
                vertex.rhw = 1.0;
                vertex.diffuse = 0x5060_0040;
            }
            angle += angle_step;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (effect.segments + 1) as u32,
    });
}


/// `pl02.cpp: InitEffectType16`.
pub(crate) fn init_effect_type16(effect: &mut Effect) -> i32 {
    effect.vertices = crate::core::effect::EffectVertices::Flat(vec![EffectVertex::default(); 33]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.angle = effect.velocity.x;
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.segments = 32;
    effect.radius = 16.0;
    effect.frequency_or_duration = 1.0;
    effect.draw_flag = 1;
    effect.aperture_or_scale = 0.01;
    0
}

/// `pl02.cpp: UpdateEffectType16`.
pub(crate) fn update_effect_type16(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.timer.current >= 30 && effect.aperture_or_scale < 0.08 {
        effect.aperture_or_scale += 0.001;
    }
    effect.position = player_position(context.players, side_index);
    1
}

/// `pl02.cpp: UpdateEffectType17`.
pub(crate) fn update_effect_type17(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    if effect.aperture_or_scale < FRAC_PI_2 {
        effect.aperture_or_scale += 0.052_359_88;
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
    effect.angle = wrap_add(effect.angle, difference * 0.25);
    1
}

/// `pl02.cpp: InitEffectType17`.
pub(crate) fn init_effect_type17(
    effect: &mut Effect,
    context: &crate::core::effect::EffectSpawnContext<'_>,
    side_index: usize,
) -> i32 {
    effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.angle = wrap_add(player_movement_angle(context.players, side_index), PI);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.aperture_or_scale = 0.0;
    effect.segments = 16;
    effect.frequency_or_duration = 1.0;
    effect.radius = 160.0;
    effect.draw_flag = 1;
    0
}
