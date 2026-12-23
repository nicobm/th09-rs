//! Character 8 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 8,
    focus_effect_id: 28,
    table_303f0: 15,
    table_303f4: 13,
    table_303f8: 20,
    table_303fc: 40,
    table_30400: 28,
    ex_attack_base_limit: 10,
    ex_attack_difficulty_scale: 1,
    resource_bonus_fraction: 0.0,
    death_bonus_resource_threshold: 200.0,
    updates_while_side_flag0: false,
    enemy_bullet_speed_scale: 1.0,
    effect_enemy_direction_range: 5,
    enemy_special_shot_count: 3,
    special_attack_threshold: 160,
};

use crate::core::player::character::offset_capsule_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    offset_capsule_focus_area(player, other, source, 0.866_025_4)
}

use crate::core::effect::{Effect, EffectUpdateContext, player_position};
use crate::core::unsorted::types::wrap_add;

/// `pl08.cpp: UpdateEffectType28`.
pub(crate) fn update_effect_type28(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 320.0 {
        effect.radius += 8.0;
    }
    effect.position = player_position(context.players, side_index);
    effect.angle = 0.0;
    1
}

/// `pl08.cpp: UpdateEffectType29`.
pub(crate) fn update_effect_type29(
    effect: &mut Effect,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
) -> i32 {
    effect.draw_flag = 1;
    if effect.radius < 48.0 {
        effect.radius += 4.0;
    }
    effect.angle = wrap_add(effect.angle, 0.052_359_88);
    effect.position = player_position(context.players, side_index);
    1
}

use crate::core::exattack::{ExAttackEvent, ExAttackExtra, ExAttackManager, ExAttackManagerContext, Scalar16Extra, interpolate_2d};
use std::f32::consts::PI;


pub(crate) fn init_ex_attack_types16_and_23(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
    variant23: bool,
) -> bool {
    manager.spawn_common_effect_vm(index, context);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let record_pos = manager.records[index].position;
    let mut extra = Scalar16Extra::default();
    if variant23 {
        manager.records[index].timer.set_current(90);
    }
    let angle = context.rng.f32_in_range(-PI);
    let p = crate::core::unsorted::fmath::polar(angle, 2.0);
    extra.motion04 = Float3::new(p[0], p[1], 0.0);
    manager.records[index].header_state = 2;
    let a = context.rng.f32_signed_in_range(PI);
    let m = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(a, m);
    extra.control2c = Float3::new(p[0], p[1], 0.0);
    let a = context.rng.f32_signed_in_range(PI);
    let m = context.rng.f32_in_range(192.0);
    let p = crate::core::unsorted::fmath::polar(a, m);
    extra.control38 = Float3::new(p[0], p[1], 0.0);
    extra.point14 = Float3::new(
        context.transform_x(side, record_pos.x),
        context.transform_y(side, record_pos.y),
        0.0,
    );
    if variant23 {
        extra.spawn44 = record_pos;
    } else {
        extra.spawn44.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 64.0);
        extra.spawn44.y = context.rng.f32_in_range(128.0);
    }
    extra.point20 = Float3::new(
        context.transform_x(opponent, extra.spawn44.x),
        context.transform_y(opponent, extra.spawn44.y),
        0.0,
    );
    manager.records[index].extra = Some(ExAttackExtra::Scalar16(extra));
    false
}

pub(crate) fn update_ex_attack_types16_and_23(
    manager: &mut ExAttackManager,
    index: usize,
    context: &mut ExAttackManagerContext<'_>,
) -> bool {
    let timer = manager.record_timer(index);
    let side = manager.records[index].side;
    let opponent = manager.records[index].opponent_side;
    let collision_size = Float3::new(24.0, 24.0, 0.0);
    let Some(ExAttackExtra::Scalar16(mut extra)) = manager.records[index].extra.take() else {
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
                    manager.records[index].position += extra.motion04;
                    extra.motion04.x += extra.scalar10;
                    if manager.records[index].position.x < -144.0
                        || manager.records[index].position.x > 144.0
                    {
                        extra.motion04.x *= -1.0;
                    }
                    if manager.records[index].position.y >= 464.0 {
                        finish = true;
                    } else {
                        let pos = manager.records[index].position;
                        context.player(opponent).append_circle_record(pos, 13.0, 0);
                    }
                }
            }
        }
        _ => {
            let mut pos = manager.records[index].position;
            interpolate_2d(
                &mut pos.x,
                &mut pos.y,
                extra.point20.x,
                extra.point20.y,
                extra.point14.x,
                extra.point14.y,
                extra.control38.x,
                extra.control38.y,
                extra.control2c.x,
                extra.control2c.y,
                timer as f32,
                90.0,
            );
            manager.records[index].position = pos;
            if timer > 90 {
                extra.state += 1;
                manager.records[index].position = extra.spawn44;
                manager.records[index].header_state = opponent;
                manager.records[index].timer.set_current(0);
                if manager.records[index].position.x < 0.0 {
                    manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 11,
                    });
                    extra.scalar10 = -0.03;
                } else {
                    manager.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 12,
                    });
                    extra.scalar10 = 0.03;
                }
                extra.motion04.y = 2.0;
                extra.motion04.x = 0.0;
            }
        }
    }
    manager.records[index].extra = Some(ExAttackExtra::Scalar16(extra));
    finish
}

