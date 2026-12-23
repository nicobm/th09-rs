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

use crate::core::effect::{Effect, EffectEvent, set_polar2d};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::types::PI;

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

