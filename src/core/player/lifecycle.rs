//! Player per-frame lifecycle: state 3/4 transitions, death/bomb handling,
//! bullet/graze collision rewards and `Player::OnUpdate` orchestration.

use super::{
    EffectPool, PlayerEvent, PlayerFrameInputs, PlayerState,
    PlayerVmTarget, SOUND_BULLET_ERASE, SOUND_PICHUN, PLAYER_DEATH_RING_EFFECT,
    PLAYER_PATTERN_CONFIGS,
};
use crate::core::unsorted::config::GameConfig;
use crate::core::gamemanager::GameManager;
use crate::core::unsorted::input::{BOMB, ReplayInputState};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::{D3dColor, Float3, PI};
use crate::formats::sjis::SjisString;

/// `PlayerCheckState2` 0x44AB20: shared three-byte zero-return leaf used by
/// Player/Enemy/ExAttack/SpellCard callback tables.
pub fn player_check_state2() -> i32 {
    0
}

impl PlayerState {
    fn set_main_vm_argb(&mut self, color: u32) {
        self.main_vm.color1 = D3dColor(color).to_bgra();
    }

    fn emit_card_attack(&mut self, callback_row: i32, attack_class: i32, path: Option<SjisString>) {
        if let Some(mode_path) = path {
            self.events.push(PlayerEvent::StartCardAttack {
                target_side: 1usize.saturating_sub(self.side_index),
                callback_row,
                attack_class,
                value: 0,
                mode_path,
            });
        }
    }

    /// `PlayerTransitionSpecial`.
    pub fn update_respawning_state(&mut self, framerate_multiplier: f32, volatile_flags: u32) {
        self.transition_state.transition_counter = 60;
        let timer = self.timer303c8.current as f32;
        let value = 1.0 - timer * 0.033_333_335;
        self.main_vm.scale.y = value + value + 1.0;
        self.main_vm.scale.x = 1.0 - value;
        self.main_vm.flags = (self.main_vm.flags & !0x20) | 0x10;
        self.movement.speed_multiplier1 = 1.0;
        self.movement.speed_multiplier0 = 1.0;
        let timer_current = self.timer303c8.current;
        let alpha = ((255i32.wrapping_mul(timer_current)) / 30) as u8;
        self.main_vm.color1 = [0xFF, 0xFF, 0xFF, alpha];
        self.transition_state.state_word = 0;
        if self.side_index == 0 {
            self.position.x = value * -176.0;
        } else {
            self.position.x = value * 176.0;
        }
        self.position.y = value * 64.0 + 384.0;
        if self.timer303c8.current >= 30 {
            self.set_update_state(3);
            self.main_vm.scale.x = 1.0;
            self.main_vm.scale.y = 1.0;
            self.set_main_vm_argb(0xFFFF_FFFF);
            self.main_vm.flags &= !0x30;
            self.position.x = 0.0;
            self.position.y = 384.0;
        }
        let _ = (framerate_multiplier, volatile_flags);
    }

    /// `PlayerUpdateCommon`.
    pub fn update_invulnerability(&mut self, framerate_multiplier: f32, volatile_flags: u32) {
        if self.transition_state.transition_counter != 0 {
            self.transition_state.transition_counter -= 1;
        }
        if self.get_update_state() == 3 {
            self.timer303c8
                .decrement_i(1, framerate_multiplier, volatile_flags);
            if self.timer303c8.current <= 0 {
                if self.state_effect_active {
                    self.state_effect_active = false;
                    self.events.push(PlayerEvent::DeactivateStateEffect {
                        side: self.side_index,
                    });
                }
                self.set_update_state(0);
                self.timer303c8.set_current(0);
                self.set_main_vm_argb(0xFFFF_FFFF);
            } else {
                let current = self.timer303c8.current;
                if current % 8 < 2 {
                    self.set_main_vm_argb(0xFFF0_2020);
                } else {
                    self.set_main_vm_argb(0xFFFF_FFFF);
                }
            }
        } else {
            self.timer303c8.tick(framerate_multiplier);
        }
        if self.state_timer.current > 0 {
            let current = self.timer303c8.current;
            if current % 4 < 2 {
                self.set_main_vm_argb(0xFFF0_2020);
            } else {
                self.set_main_vm_argb(0xFFFF_FFFF);
            }
            self.state_timer
                .decrement_i(1, framerate_multiplier, volatile_flags);
            if self.state_timer.current <= 0 {
                self.state_timer.set_current(0);
                self.set_main_vm_argb(0xFFFF_FFFF);
            }
        }
    }

    /// `PlayerCheckState2` (always zero in retail).
    pub fn update_unknown0_is_2(&self) -> i32 {
        player_check_state2()
    }

    /// `PlayerCheckState4`.
    pub fn update_dying_state(&mut self, game_manager: &GameManager) -> i32 {
        if (self.timer303c8.current as f32) < 60.0 {
            let factor = (60.0 - self.timer303c8.current as f32) / 20.0;
            self.position += self.movement.velocity * factor;
            let min_x = game_manager.playfield_min_x;
            let max_x = min_x + game_manager.playfield_clamp_width;
            let min_y = game_manager.playfield_min_y;
            let max_y = min_y + game_manager.playfield_clamp_height;
            if self.position.x < min_x {
                self.position.x = min_x;
            } else if self.position.x > max_x {
                self.position.x = max_x;
            }
            if self.position.y < min_y {
                self.position.y = min_y;
            } else if self.position.y > max_y {
                self.position.y = max_y;
            }
            let timer_current = self.timer303c8.current;
            let alpha = ((255i32.wrapping_mul(timer_current)) / 10) as u8;
            self.main_vm.color1 = [0xFF, 0xFF, 0xFF, alpha];
            return 0;
        }
        let respawn_value = if self.header.state84 == 1 {
            400.0
        } else {
            130.0 - self.header.state84 as f32 * 10.0
        };
        self.add_unknown30388(respawn_value);
        self.set_update_state(3);
        self.timer303c8.set_current(60);
        self.add_hit_circle(self.position, 16.0, 20.0, 8, 0);
        self.add_kind4_circle(self.position, 16.0, 20.0, 10, 8, 0);
        0
    }

    /// `Player::EnterDeathState`.
    pub fn die(
        &mut self,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) {
        if inputs.transition_block_flag {
            return;
        }
        self.events.push(PlayerEvent::PlayPositionedSound {
            id: SOUND_PICHUN,
            x: self.position.x,
        });
        let mut counter_step = game_manager.rank_tier;
        if self.selector != 0 {
            counter_step = counter_step.wrapping_add(game_manager.value_bc);
        }
        if self.header.state84 <= 1 {
            let death_bonus_threshold =
                crate::core::player::character_profile(self.character_id)
                    .death_bonus_resource_threshold;
            if self.scalar30388 >= death_bonus_threshold {
                if self.scalar30388 >= 400.0 {
                    if !inputs.opponent_has_side_category3 {
                        let path = self.primary_sht.as_ref().map(|s| s.mode_path2.clone());
                        self.emit_card_attack(2, 2, path);
                        self.scalar30384 = 0.0;
                        self.scalar30388 = 0.0;
                        self.configure_state3_effect(3);
                        return;
                    }
                    let path = self.primary_sht.as_ref().map(|s| s.mode_path1.clone());
                    self.emit_card_attack(1, 1, path);
                    self.scalar30384 = 100.0;
                    self.scalar30388 = 100.0;
                    self.configure_state3_effect(2);
                    return;
                }
                if self.scalar30388 >= 300.0 {
                    let path = self.primary_sht.as_ref().map(|s| s.mode_path1.clone());
                    self.emit_card_attack(1, 1, path);
                    self.scalar30384 = 0.0;
                    self.scalar30388 = 0.0;
                    self.configure_state3_effect(2);
                    return;
                }
                if self.scalar30388 >= 200.0 {
                    let path = self.primary_sht.as_ref().map(|s| s.mode_path0.clone());
                    self.emit_card_attack(0, 0, path);
                    self.scalar30384 = 0.0;
                    self.scalar30388 = 0.0;
                    self.configure_state3_effect(1);
                    return;
                }
            }
            self.header.state84 = 0;
            self.events.push(PlayerEvent::SelectOpponentSide {
                side: 1usize.saturating_sub(self.side_index),
            });
            self.events.push(PlayerEvent::SpawnFixedEffect {
                pool: EffectPool::Side(self.side_index),
                id: PLAYER_DEATH_RING_EFFECT,
                position: self.position,
                slot_index: 4,
                color: 0xFF40_40FF,
            });
        } else {
            let remaining = self.header.state84.wrapping_sub(counter_step);
            if remaining > 1 {
                self.header.state84 = remaining;
            } else {
                self.events.push(PlayerEvent::PlaySound {
                    id: super::SOUND_LOW_LIFE_WARNING,
                    pan: self.side_pan(),
                });
                self.events.push(PlayerEvent::FrontClearState {
                    side: self.side_index,
                    state: 0,
                });
                self.header.state84 = 1;
            }
        }
        self.set_update_state(4);
        self.timer303c8.set_current(0);
        let angle = rng.f32_signed_in_range(PI);
        self.movement.movement_angle = angle;
        self.movement.velocity = Float3::new(libm::cosf(angle), libm::sinf(angle), 0.0);
        self.events.push(PlayerEvent::SetFrontNativeTimer {
            side: self.side_index,
            timer: 60,
            color: 0x80FF_0000,
        });
        if self.focus_effect_active {
            self.events.push(PlayerEvent::InterruptFixedEffect {
                pool: EffectPool::Side(self.side_index),
                slot_index: self.side_index as i32,
            });
            self.focus_effect_active = false;
            if self.secondary_effect_active {
                self.events.push(PlayerEvent::DeactivateFixedEffect {
                    pool: EffectPool::Side(self.side_index),
                    slot_index: self.side_index as i32 + 2,
                });
                self.secondary_effect_active = false;
            }
        }
        game_manager.subtract_saturating_ex_gauge_bonus(1500);
        if game_manager.rank_tier > 4 {
            game_manager.rank_tier -= 2;
        } else if game_manager.rank_tier > 2 {
            game_manager.rank_tier -= 1;
        }
        self.owner_state.prepare_reset();
        let max_value = self.owner_state.max_value;
        if let Some(side) = game_manager.sides.get_mut(self.side_index) {
            side.add_score(max_value);
        }
        self.owner_state.max_value = 0;
        self.owner_state.value0c = 0;
        self.owner_state.timer14.set_current(0);
        self.header.reset();
    }

    /// `UpdatePlayerBombState`.
    pub fn update_spell_card_input(
        &mut self,
        input: &ReplayInputState,
        inputs: &PlayerFrameInputs,
    ) {
        if inputs.front_transition_vm_count != 0 {
            return;
        }
        if self.get_update_state() == 4 {
            return;
        }
        if input.is_held(BOMB) == 0 {
            return;
        }
        if self.scalar30388 >= 400.0 {
            if !inputs.opponent_has_side_category3 {
                let path = self.primary_sht.as_ref().map(|s| s.mode_path2.clone());
                self.emit_card_attack(2, 2, path);
                self.scalar30384 = 0.0;
                self.scalar30388 = 0.0;
                self.configure_state3_effect(3);
            } else {
                let path = self.primary_sht.as_ref().map(|s| s.mode_path1.clone());
                self.emit_card_attack(1, 1, path);
                self.scalar30384 = 100.0;
                self.scalar30388 = 100.0;
                self.configure_state3_effect(2);
            }
            return;
        }
        if self.scalar30388 >= 300.0 {
            let path = self.primary_sht.as_ref().map(|s| s.mode_path1.clone());
            self.emit_card_attack(1, 1, path);
            self.scalar30384 = 0.0;
            self.scalar30388 = 0.0;
            self.configure_state3_effect(2);
            return;
        }
        if self.scalar30388 >= 200.0 {
            let path = self.primary_sht.as_ref().map(|s| s.mode_path0.clone());
            self.emit_card_attack(0, 0, path);
            self.scalar30384 = 0.0;
            self.scalar30388 = 0.0;
            self.configure_state3_effect(1);
        }
    }

    /// `PlayerUpdateStageD`: reset enemy tracking and movement multipliers.
    pub fn reset_targets(&mut self) {
        self.tracking.tracked_x = -999.0;
        self.tracking.tracked_y = -999.0;
        self.tracking.unknown0c = Float3::new(-999.0, -999.0, 0.0);
        self.tracking.trailing_word = 0;
        self.movement.speed_multiplier3 = 1.0;
        self.movement.speed_multiplier2 = 1.0;
    }

    /// `PlayerUpdateStageC`: query collision at player and enter death state.
    pub fn check_death(
        &mut self,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) -> bool {
        if self.get_update_state() == 0
            && self.state_timer.current <= 0
            && self.find_collision_at_player().is_some()
        {
            self.die(game_manager, rng, inputs);
            return true;
        }
        false
    }

    /// `Player::CheckBulletCollision`.
    pub fn check_hit_areas(
        &mut self,
        position: Float3,
        _collision_size: Float3,
        bullet: Option<super::BulletCollisionInfo>,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) -> i32 {
        let candidates = self.active_scan_ids();
        for id in candidates {
            let region = *self.region_snapshot(id);
            if region.kind38 != 1 && region.kind38 != 2 && region.kind38 != 3 {
                continue;
            }
            if region.collision_delay40 > 0 {
                continue;
            }
            let contains = if region.radius != 0.0 {
                let x_delta = position.x - region.center_x;
                let y_delta = position.y - region.center_y;
                x_delta * x_delta + y_delta * y_delta
                    < region.radius * region.radius
            } else if region.angle != 0.0 {
                let delta = Float3::new(
                    position.x - region.center_x,
                    position.y - region.center_y,
                    0.0,
                );
                let rotated = super::collision::rotate_player_collision_vector(delta, -region.angle);
                -region.half_width <= rotated.x
                    && rotated.x <= region.half_width
                    && -region.half_height <= rotated.y
                    && rotated.y <= region.half_height
            } else {
                let min_x = region.center_x - region.half_width;
                let max_x = region.center_x + region.half_width;
                let min_y = region.center_y - region.half_height;
                let max_y = region.center_y + region.half_height;
                !(min_x > position.x
                    || max_x < position.x
                    || min_y > position.y
                    || max_y < position.y)
            };
            if !contains {
                continue;
            }
            if region.kind38 == 2 || region.kind38 == 3 {
                let Some(bullet) = bullet else {
                    continue;
                };
                if bullet.bullet_type != 0 {
                    continue;
                }
                let origin = inputs.render_origin;
                let effect_position = Float3::new(
                    game_manager.transform_popup_x(origin.x, position.x),
                    game_manager.transform_popup_y(origin.y, position.y),
                    0.0,
                );
                let velocity = Float3::new(
                    rng.f32_signed_in_range(game_manager.playfield_width * 0.5 - 8.0),
                    rng.f32_in_range(128.0),
                    0.0,
                );
                self.events.push(PlayerEvent::SpawnEffectWithVelocity {
                    pool: EffectPool::Shared,
                    id: self.side_index as i32 + 1,
                    position: effect_position,
                    velocity,
                    count: 1,
                    color: u32::MAX,
                    cancel: Some(super::BulletCancelPayload {
                        bullet_speed: bullet.speed,
                        bullet_type: bullet.bullet_type,
                        color: bullet.color,
                        side: bullet.controller_side_index as i32,
                        extra_attribute: bullet.extra_attribute,
                    }),
                });
                self.add_unknown30388(0.2);
                self.events.push(PlayerEvent::PlaySound {
                    id: SOUND_BULLET_ERASE,
                    pan: self.side_pan(),
                });
                let reward_mode = i32::from(game_manager.difficulty >= 3) + 2;
                let state38 = self.owner_state.state38;
                let reward_value = if state38 > 100 {
                    1000
                } else {
                    (state38 as u32).wrapping_mul(10) as i32
                };
                self.apply_owner_reward(
                    position,
                    reward_mode,
                    2,
                    0,
                    reward_value,
                    game_manager,
                    rng,
                    inputs,
                );
                if let Some(side) = game_manager.sides.get_mut(self.side_index) {
                    side.add_score(50);
                }
            }
            let region = self.region_snapshot_mut(id);
            region.hit_count2c = region.hit_count2c.wrapping_add(1);
            return 2;
        }
        0
    }

    /// `Player::CheckGrazeCollision`.
    pub fn check_graze(
        &mut self,
        position: Float3,
        collision_size: Float3,
        bullet: Option<super::BulletCollisionInfo>,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) -> i32 {
        if self.check_hit_areas(position, collision_size, bullet, game_manager, rng, inputs) != 0 {
            return 2;
        }
        let incoming_min_x = position.x - collision_size.x * 0.5 - 60.0;
        let incoming_min_y = position.y - collision_size.y * 0.5 - 60.0;
        let incoming_max_x = collision_size.x * 0.5 + position.x + 60.0;
        let incoming_max_y = collision_size.y * 0.5 + position.y + 60.0;
        if self.graze_bounds_min.x <= incoming_max_x
            && self.graze_bounds_max.x >= incoming_min_x
            && self.graze_bounds_min.y <= incoming_max_y
            && self.graze_bounds_max.y >= incoming_min_y
        {
            return 1;
        }
        0
    }

    /// `Player::OnUpdate` core orchestration (selector update is added by the
    /// pattern-selector slice).
    pub fn on_update(
        &mut self,
        input: &mut ReplayInputState,
        config: &GameConfig,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) -> i32 {
        if game_manager.flags & 0x1800 != 0 {
            return 1;
        }
        let (side_flags, side_character_id) = game_manager
            .sides
            .get(self.side_index)
            .map_or((0, 0), |side| (side.flags, side.character_id));
        let side_profile = crate::core::player::character_profile(side_character_id);
        if side_flags & 1 != 0 && !side_profile.updates_while_side_flag0 {
            return 1;
        }
        if side_flags & 1 == 0 {
            self.update_before_state(game_manager, rng, inputs);
        }
        if self.get_update_state() == 5 {
            return 1;
        }
        let mut transition_special = false;
        if self.get_update_state() == 4 {
            if self.update_dying_state(game_manager) != 0 {
                transition_special = true;
            }
        } else if self.get_update_state() == 2 {
            if self.update_unknown0_is_2() != 0 {
                transition_special = true;
            }
        } else if self.get_update_state() == 1 {
            transition_special = true;
        }
        if transition_special {
            self.update_respawning_state(inputs.framerate_multiplier, inputs.volatile_flags);
        }
        self.update_invulnerability(inputs.framerate_multiplier, inputs.volatile_flags);
        self.update_hit_areas();
        if !inputs.front_blocked {
            self.update_spell_card_input(input, inputs);
        }
        let state = self.get_update_state();
        if state != 2 && state != 4 && state != 1 {
            self.handle_input(
                input,
                config,
                game_manager,
                inputs.framerate_multiplier,
            );
        }
        self.events.push(PlayerEvent::ExecuteScript {
            target: PlayerVmTarget::Main,
            side: self.side_index,
        });
        self.update_bullets(
            game_manager,
            inputs.framerate_multiplier,
            inputs.volatile_flags,
        );
        if !inputs.front_blocked {
            self.owner_state.active_frame_counter =
                self.owner_state.active_frame_counter.wrapping_add(1);
            if self.front_side_clear_pending() {
                self.events.push(PlayerEvent::PlaySound {
                    id: super::SOUND_LOW_LIFE_WARNING,
                    pan: self.side_pan(),
                });
                self.events.push(PlayerEvent::FrontClearState {
                    side: self.side_index,
                    state: 0,
                });
                self.set_front_side_clear_pending(false);
                if game_manager.is_game_mode1() && self.side_index == 0 {
                    let parameter = usize::try_from(inputs.opponent_selected_parameter)
                        .unwrap_or(0);
                    let config_entry = PLAYER_PATTERN_CONFIGS
                        .get(parameter)
                        .copied()
                        .unwrap_or_default();
                    let timing = config_entry
                        .opening_short
                        .wrapping_mul(60)
                        .wrapping_sub(inputs.opponent_header_timer5c);
                    self.events.push(PlayerEvent::FrontSetPatternTiming {
                        side: self.side_index,
                        timing,
                    });
                }
            }
            if inputs.front_transition_vm_count == 0 {
                self.update_charge_attack(
                    input,
                    config,
                    game_manager,
                    inputs.framerate_multiplier,
                    inputs.opponent_has_side_category3,
                );
            }
        }
        if side_flags & 1 == 0 && inputs.front_transition_vm_count == 0 {
            self.check_death(game_manager, rng, inputs);
        }
        self.reset_targets();
        if side_flags & 1 == 0 {
            self.update_owner_state(
                game_manager,
                inputs.framerate_multiplier,
                inputs.volatile_flags,
            );
        }
        self.collision_query.clear();
        1
    }
}
