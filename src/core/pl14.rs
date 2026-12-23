//! Character 14 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 14,
    focus_effect_id: 36,
    table_303f0: 9,
    table_303f4: 29,
    table_303f8: 14,
    table_303fc: 34,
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

use crate::core::player::character::y_strip_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    y_strip_focus_area(player, other, source)
}

use crate::core::effect::{Effect, EffectEvent, EffectUpdateContext, EffectVertex, player_position};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;

pub(crate) fn draw_effect_type36(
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
        write(vertices.get_mut(0), -144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(1), 144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(2), -144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(3), 144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(4), -144.0, origin.y + radius, 0x7060_0040);
        write(vertices.get_mut(5), 144.0, origin.y + radius, 0x7060_0040);
    }
    events.push(EffectEvent::DrawTriangleStrip {
        effect_index,
        vertex_offset: 0,
        vertex_count: 6,
    });
}


/// `pl14.cpp: UpdateEffectType36`.
pub(crate) fn update_effect_type36(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 24.0 {
        effect.radius += 0.5;
    }
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::bullet::{BulletSpawnDescriptor, BulletTransformRecord};
use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, interpolate_2d};
use std::f32::consts::FRAC_PI_2;


pub(crate) fn init_ex_attack_types25_and_26(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
    variant26: bool,
) -> bool {
    manager.init_common_spawn(index, context, if variant26 { 3 } else { 2 })
}

pub(crate) fn update_ex_attack_types25_and_26(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
    variant26: bool,
) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let ticked3 = manager.records[index].timer.has_ticked_every(3);
    let Some(ExAttackExtra::Common(mut extra)) = manager.records[index].extra.take() else {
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
                if ticked3 {
                    let position = manager.records[index].position;
                    if variant26 {
                        let descriptor = BulletSpawnDescriptor {
                            position,
                            bullet_type: 19,
                            aim_mode: 2,
                            count1: 1,
                            count2: 1,
                            color: 2,
                            angle: 0.0,
                            speed1: 0.2,
                            transform_flags: 0x10,
                            ..BulletSpawnDescriptor::default()
                        };
                        manager.spawn_bullet_event(opponent, descriptor, true);
                    } else {
                        let mut position = position;
                        position.y += 24.0;
                        let mut descriptor = BulletSpawnDescriptor {
                            position,
                            bullet_type: 19,
                            aim_mode: 3,
                            count1: 1,
                            count2: 1,
                            color: 1,
                            angle: FRAC_PI_2,
                            speed1: 1.2,
                            transform_flags: 0x20,
                            ..BulletSpawnDescriptor::default()
                        };
                        descriptor.transforms[0] = BulletTransformRecord {
                            kind: 2,
                            int0: 0,
                            int1: 0,
                            float0: 120.0,
                            float1: context.rng.f32_signed_in_range(0.015_707_964),
                            allow_while_active: 10,
                        };
                        manager.spawn_bullet_event(opponent, descriptor, true);
                    }
                }
                if timer > if variant26 { 50 } else { 60 } {
                    finish = true;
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
                    script: 8,
                });
                extra.state += 1;
                manager.records[index].position = extra.spawn40;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
            }
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Common(extra));
    finish
}


/// `pl14.cpp: InitExAttackType25`.
pub(crate) fn init_ex_attack_type25(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
) -> bool {
    init_ex_attack_types25_and_26(manager, index, context, false)
}

/// `pl14.cpp: UpdateExAttackType25`.
pub(crate) fn update_ex_attack_type25(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
) -> bool {
    update_ex_attack_types25_and_26(manager, index, context, false)
}
