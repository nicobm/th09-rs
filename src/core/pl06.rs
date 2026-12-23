//! Character 6 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 6,
    focus_effect_id: 27,
    table_303f0: 9,
    table_303f4: 29,
    table_303f8: 14,
    table_303fc: 41,
    table_30400: 22,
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

use crate::core::player::character::x_strip_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    x_strip_focus_area(player, other, source)
}

use crate::core::effect::{Effect, EffectEvent, EffectUpdateContext, EffectVertex, player_position};
use crate::core::gamemanager::GameManager;
use crate::core::player::PlayerRenderOrigin;
use crate::core::sprite::F_DISABLE_ZWRITE;

pub(crate) fn draw_effect_type27(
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
    }
    events.push(EffectEvent::DrawTriangleStrip {
        effect_index,
        vertex_offset: 0,
        vertex_count: 6,
    });
}


/// `pl06.cpp: UpdateEffectType27`.
pub(crate) fn update_effect_type27(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 16.0 {
        effect.radius += 0.5;
    }
    effect.position = player_position(context.players, side_index);
    1
}

/// `pl06.cpp: UpdateEffectType35`.
pub(crate) fn update_effect_type35(
    effect: &mut Effect,
    context: &mut EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    if let Some(player) = context.players.get_mut(side_index) {
        player.fire_shots(effect.timer.current, 2);
    }
    1
}

/// `pl06.cpp: InitEffectType35`.
pub(crate) fn init_effect_type35(
    effect: &mut Effect,
    effect_index: usize,
    side_index: usize,
    events: &mut Vec<EffectEvent>,
) -> i32 {
    if let Some(vm) = effect.vms.first_mut() {
        vm.flags |= F_DISABLE_ZWRITE;
        vm.pos2 = crate::core::unsorted::types::Float3::default();
    }
    events.push(EffectEvent::ExecutePlayerAnmScriptOnEffectVm {
        effect_index,
        side: side_index,
        script: 7,
    });
    0
}

use crate::core::bullet::{BulletSpawnDescriptor, BulletTransformRecord};
use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, interpolate_2d};
use std::f32::consts::PI;


pub(crate) fn init_ex_attack_type15(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    manager.init_common_spawn(index, context, 1)
}

pub(crate) fn update_ex_attack_type15(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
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
                let mut descriptor = BulletSpawnDescriptor {
                    position: manager.records[index].position,
                    bullet_type: 19,
                    aim_mode: 5,
                    count1: 8,
                    count2: 1,
                    color: 0,
                    angle: context.rng.f32_signed_in_range(PI),
                    speed1: 0.2,
                    transform_flags: 0x10,
                    ..BulletSpawnDescriptor::default()
                };
                descriptor.transforms[0] = BulletTransformRecord {
                    kind: 1,
                    int0: 0,
                    int1: 0,
                    float0: 120.0,
                    float1: 0.016_666_668,
                    allow_while_active: -999,
                };
                manager.spawn_bullet_event(opponent, descriptor.clone(), true);
                descriptor.aim_mode = 3;
                descriptor.color = 4;
                descriptor.transforms[0] = BulletTransformRecord {
                    kind: 1,
                    int0: 0,
                    int1: 0,
                    float0: 100.0,
                    float1: 0.016,
                    allow_while_active: -999,
                };
                manager.spawn_bullet_event(opponent, descriptor, true);
                finish = true;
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

