//! Character 15 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 15,
    focus_effect_id: 37,
    table_303f0: 9,
    table_303f4: 29,
    table_303f8: 14,
    table_303fc: 41,
    table_30400: 22,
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

use crate::core::player::character::cross_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    cross_focus_area(player, other, source)
}

use crate::core::effect::{Effect, EffectEvent, EffectUpdateContext, EffectVertex, player_position};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;

pub(crate) fn draw_effect_type37(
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
        let origin = effect.position;
        let radius = effect.radius;
        let write = |slot: Option<&mut EffectVertex>, x: f32, y: f32, diffuse: u32| {
            if let Some(vertex) = slot {
                vertex.pos = Float3::new(
                    game_manager.transform_popup_x(render_origin.x, x),
                    game_manager.transform_popup_y(render_origin.y, y),
                    origin.z,
                );
                vertex.rhw = 1.0;
                vertex.diffuse = diffuse;
            }
        };
        write(vertices.get_mut(0), origin.x - radius, 0.0, 0x7060_0040);
        write(vertices.get_mut(1), origin.x - radius, 448.0, 0x7060_0040);
        write(vertices.get_mut(2), origin.x, 0.0, 0x3060_0040);
        write(vertices.get_mut(3), origin.x, 448.0, 0x3060_0040);
        write(vertices.get_mut(4), origin.x + radius, 0.0, 0x7060_0040);
        write(vertices.get_mut(5), origin.x + radius, 448.0, 0x7060_0040);
        write(vertices.get_mut(6), -144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(7), 144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(8), -144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(9), 144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(10), -144.0, origin.y + radius, 0x7060_0040);
        write(vertices.get_mut(11), 144.0, origin.y + radius, 0x7060_0040);
        events.push(EffectEvent::DrawTriangleStrip {
            effect_index,
            vertex_offset: 0,
            vertex_count: 6,
        });
        events.push(EffectEvent::DrawTriangleStrip {
            effect_index,
            vertex_offset: 6,
            vertex_count: 6,
        });
    }
}


/// `pl15.cpp: InitEffectType37`.
pub(crate) fn init_effect_type37(effect: &mut Effect) -> i32 {
    effect.vertices = crate::core::effect::EffectVertices::Flat(vec![EffectVertex::default(); 12]);
    effect.origin = effect.position;
    effect.axis0 = Float3::new(0.0, 0.0, 1.0);
    effect.angle = effect.velocity.x;
    effect.axis1 = Float3::new(0.0, -1.0, 0.0);
    effect.thickness = effect.velocity.z;
    effect.ellipse_y = 0.0;
    effect.rotation_or_delay = 0.0;
    effect.segments = 32;
    effect.radius = 0.0;
    effect.frequency_or_duration = 1.0;
    effect.draw_flag = 1;
    0
}

/// `pl15.cpp: UpdateEffectType37`.
pub(crate) fn update_effect_type37(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 8.0 {
        effect.radius += 0.5;
    }
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::exattack::{ExAttackManager, ExAttackManagerContext};

/// `pl15.cpp: InitExAttackType26`.
pub(crate) fn init_ex_attack_type26(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
) -> bool {
    crate::core::pl14::init_ex_attack_types25_and_26(manager, index, context, true)
}

/// `pl15.cpp: UpdateExAttackType26`.
pub(crate) fn update_ex_attack_type26(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
) -> bool {
    crate::core::pl14::update_ex_attack_types25_and_26(manager, index, context, true)
}
