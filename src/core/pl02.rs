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

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, History32Extra};
use crate::core::sprite::Sprite;


pub(crate) fn init_ex_attack_type3(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    manager.records[index].vms = (0..5).map(|_| Sprite::default()).collect();
    for vm_index in 0..5 {
        manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
            side: side as usize,
            vm_index,
            script: 9 + vm_index as i32,
        });
    }
    let opponent_raw = context.player_position(opponent);
    let opponent_pos = Float3::new(
        context.transform_x(opponent, opponent_raw.x),
        context.transform_y(opponent, opponent_raw.y),
        0.0,
    );
    let spawn = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    manager.records[index].position = spawn;
    manager.records[index].header_state = 2;
    let angle = crate::core::unsorted::fmath::atan2_f(
        opponent_pos.y - spawn.y,
        opponent_pos.x - spawn.x,
    );
    manager.records[index].rotation = angle;
    let p = crate::core::unsorted::fmath::polar(angle, 3.5);
    let extra = History32Extra {
        state: 0,
        motion04: Float3::new(p[0], p[1], 0.0),
        history10: [spawn; 32],
    };
    manager.records[index].extra = Some(ExAttackExtra::History32(Box::new(extra)));
    let _ = manager.add_attack(4, spawn, side, index as i32, Some(index), context);
    false
}

pub(crate) fn init_ex_attack_type4(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let parameter_record = manager.records[index].parameter_record;
    let mut pos = manager.records[index].position;
    pos.x = context.inverse_x(opponent, pos.x);
    pos.y = context.inverse_y(opponent, pos.y);
    manager.records[index].position = pos;
    manager.records[index].header_state = opponent;
    let (rotation, motion, source_state) = match parameter_record
        .and_then(|source| manager.records.get(source))
    {
        Some(source) => {
            let (motion, state) = match source.extra.as_ref() {
                Some(ExAttackExtra::History32(extra)) => (extra.motion04, Some(extra.state)),
                Some(ExAttackExtra::Common(extra)) => (extra.motion04, Some(extra.state)),
                _ => (Float3::default(), None),
            };
            (source.rotation, motion, state)
        }
        None => (0.0, Float3::default(), None),
    };
    manager.records[index].rotation = rotation;
    let _ = source_state;
    manager.records[index].vms = (0..5).map(|_| Sprite::default()).collect();
    for vm_index in 0..5 {
        manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
            side: side as usize,
            vm_index,
            script: 14 + vm_index as i32,
        });
    }
    let extra = History32Extra {
        state: 0,
        motion04: motion,
        history10: [pos; 32],
    };
    manager.records[index].extra = Some(ExAttackExtra::History32(Box::new(extra)));
    false
}

pub(crate) fn update_ex_attack_type3(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let opponent = manager.records[index].opponent_side;
    let pos = manager.records[index].position;
    let Some(ExAttackExtra::History32(mut extra)) = manager.records[index].extra.take() else {
        return false;
    };
    let mut finish = false;
    match extra.state {
        0 => {
            for i in (1..32).rev() {
                extra.history10[i] = extra.history10[i - 1];
            }
            extra.history10[0] = pos;
            if let Some(record) = manager.records.get_mut(index) {
                for vm_index in 1..5 {
                    if let Some(vm) = record.vms.get_mut(vm_index) {
                        vm.pos2 = extra.history10[vm_index * 6] - pos;
                    }
                }
            }
            let history12 = extra.history10[12];
            let history24 = extra.history10[24];
            let history31 = extra.history10[31];
            let origin = context
                .render_origins
                .get(opponent as usize)
                .copied()
                .unwrap_or_default();
            let size = Float3::new(12.0, 12.0, 0.0);
            let pos0 = Float3::new(
                context.game_manager.inverse_transform_popup_x(origin.x, pos.x),
                context.game_manager.inverse_transform_popup_y(origin.y, pos.y),
                0.0,
            );
            let pos1 = Float3::new(
                context.game_manager.inverse_transform_popup_x(origin.x, history12.x),
                context.game_manager.inverse_transform_popup_y(origin.y, history12.y),
                0.0,
            );
            let pos2 = Float3::new(
                context.game_manager.inverse_transform_popup_x(origin.x, history24.x),
                context.game_manager.inverse_transform_popup_y(origin.y, history24.y),
                0.0,
            );
            let hit = context.check_hit_areas(opponent, pos0, size) == 2
                || context.check_hit_areas(opponent, pos1, size) == 2
                || context.check_hit_areas(opponent, pos2, size) == 2;
            if hit {
                manager.records[index].timer.set_current(0);
                extra.state = 1;
                manager.interrupt_record_vms(index);
            } else if timer >= 30 {
                manager.records[index].position += extra.motion04;
                if history31.x < -32.0
                    || history31.x > 672.0
                    || history31.y < -32.0
                    || history31.y > 512.0
                {
                    finish = true;
                }
            }
        }
        1 if timer >= 15 => finish = true,
        1 => {}
        _ => {}
    }
    manager.records[index].extra = Some(ExAttackExtra::History32(extra));
    finish
}

pub(crate) fn update_ex_attack_type4(manager: &mut ExAttackManager, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
    let timer = manager.record_timer(index);
    let opponent = manager.records[index].opponent_side;
    let position = manager.records[index].position;
    let parameter_record = manager.records[index].parameter_record;
    let (source_state, source_tail) = match parameter_record
        .and_then(|source| manager.records.get(source))
    {
        Some(source) => match source.extra.as_ref() {
            Some(ExAttackExtra::History32(source_extra)) => {
                (Some(source_extra.state), Some(source_extra.history10[24]))
            }
            _ => (None, None),
        },
        None => (None, None),
    };
    let Some(ExAttackExtra::History32(mut extra)) = manager.records[index].extra.take() else {
        return false;
    };
    let mut finish = false;
    match extra.state {
        1 if timer >= 15 => finish = true,
        1 => {}
        0 => {
            for i in (1..32).rev() {
                extra.history10[i] = extra.history10[i - 1];
            }
            extra.history10[0] = position;
            if let Some(record) = manager.records.get_mut(index) {
                for vm_index in 1..5 {
                    if let Some(vm) = record.vms.get_mut(vm_index) {
                        vm.pos2 = extra.history10[vm_index * 6] - position;
                    }
                }
            }
            let source_invalid = source_state.is_none() || source_state != Some(0);
            if source_invalid {
                manager.records[index].timer.set_current(0);
                extra.state = 1;
                manager.interrupt_record_vms(index);
            } else if timer >= 30 {
                let history6 = extra.history10[6];
                let history12 = extra.history10[12];
                let history18 = extra.history10[18];
                let history24 = extra.history10[24];
                manager.records[index].position += extra.motion04;
                let player = context.player(opponent);
                player.append_circle_record(position, 12.0, 0);
                player.append_circle_record(history6, 12.0, 0);
                player.append_circle_record(history12, 12.0, 0);
                player.append_circle_record(history18, 12.0, 0);
                player.append_circle_record(history24, 12.0, 0);
                if let Some(tail) = source_tail
                    && (tail.x < -32.0
                        || tail.x > 672.0
                        || tail.y < -32.0
                        || tail.y > 512.0)
                {
                    finish = true;
                }
            }
        }
        _ => {}
    }
    manager.records[index].extra = Some(ExAttackExtra::History32(extra));
    finish
}

