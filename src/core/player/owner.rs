//! Player owner reward ledger, reward callback table, tail reward states and
//! `UpdateBeforeState`.

use super::{
    EffectPool, PlayerEvent, PlayerFrameInputs, PlayerRenderOrigin, PlayerState,
    PlayerVmTarget, SOUND_POWERUP,
};
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;

pub const TAIL_RESPAWN_RESOURCE: i32 = 0;
pub const TAIL_OPPONENT_BURST: i32 = 1;
pub const TAIL_COMBO_400: i32 = 2;
pub const TAIL_BONUS_70000: i32 = 3;

impl PlayerState {
    /// `PlayerOwnerState::ApplyReward`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_owner_reward(
        &mut self,
        position: Float3,
        value0_in: i32,
        value1: i32,
        value2: i32,
        value3_in: i32,
        game_manager: &mut GameManagerState,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) {
        if inputs.transition_block_flag {
            return;
        }
        let old_value = self.owner_state.value0c;
        self.owner_state.active_frame_counter = 0;
        self.owner_state.state = self.owner_state.state.wrapping_add(1);
        if self.owner_state.max_state < self.owner_state.state {
            self.owner_state.max_state = self.owner_state.state;
        }
        let scaled_value3 = value3_in.wrapping_mul(game_manager.rank_level) / 10;
        self.owner_state.value0c = self
            .owner_state
            .value0c
            .wrapping_add(value3_in)
            .wrapping_add(scaled_value3);
        if self.owner_state.value0c % 10 != 0 {
            self.owner_state.value0c = self
                .owner_state
                .value0c
                .wrapping_sub(self.owner_state.value0c % 10)
                .wrapping_add(10);
        }
        if self.owner_state.value0c > 999_990 {
            self.owner_state.value0c = 999_990;
            if let Some(side) = game_manager.sides.get_mut(self.side_index) {
                side.add_score(5000);
            }
        }

        let opponent_side = 1usize.saturating_sub(self.side_index);
        if self.owner_state.value0c >= 500_000 && old_value < 500_000 {
            if let Some(sht) = self.primary_sht.as_ref() {
                self.events.push(PlayerEvent::StartCardAttack {
                    target_side: opponent_side,
                    callback_row: 1,
                    attack_class: 1,
                    value: 0,
                    mode_path: sht.mode_path1.clone(),
                });
            }
            if !inputs.opponent_has_side_category3
                && let Some(sht) = self.primary_sht.as_ref()
            {
                self.events.push(PlayerEvent::StartCardAttack {
                    target_side: opponent_side,
                    callback_row: 2,
                    attack_class: 2,
                    value: 0,
                    mode_path: sht.mode_path2.clone(),
                });
            }
        } else if self.owner_state.value0c >= 300_000 && old_value < 300_000 {
            if !inputs.opponent_has_side_category3
                && let Some(sht) = self.primary_sht.as_ref()
            {
                self.events.push(PlayerEvent::StartCardAttack {
                    target_side: opponent_side,
                    callback_row: 2,
                    attack_class: 2,
                    value: 0,
                    mode_path: sht.mode_path2.clone(),
                });
            }
        } else if self.owner_state.value0c >= 100_000
            && old_value < 100_000
            && let Some(sht) = self.primary_sht.as_ref()
        {
            self.events.push(PlayerEvent::StartCardAttack {
                target_side: opponent_side,
                callback_row: 2,
                attack_class: 2,
                value: 0,
                mode_path: sht.mode_path2.clone(),
            });
        }

        let popup_value = if self.owner_state.value0c >= 999_990 {
            -1
        } else {
            self.owner_state.value0c
        };
        let popup_color = if self.owner_state.value0c >= 300_000 {
            0xFFFF_FF00
        } else if self.owner_state.value0c >= 100_000 {
            0xFFFF_FFC0
        } else {
            0xFFFF_FFFF
        };
        let show_popup = if self.owner_state.state < 10 {
            self.owner_state.state % 2 == 0
        } else if self.owner_state.state < 30 {
            self.owner_state.state % 5 == 0
        } else {
            self.owner_state.state % 10 == 0
        };
        if show_popup {
            self.events.push(PlayerEvent::CreateScorePopup {
                side: self.side_index,
                position,
                value: popup_value,
                color: popup_color,
            });
        }

        let mut value0 = value0_in;
        if value0 != 0 {
            if game_manager.difficulty == 2 {
                value0 = (value0 as u32).wrapping_mul(5) as i32 / 4;
            } else if game_manager.difficulty == 3 {
                value0 = (value0 as u32).wrapping_mul(4) as i32 / 3;
            }
            self.owner_state.reward_meter =
                self.owner_state.reward_meter.wrapping_add(value0);
            self.owner_state.spawn_counter =
                self.owner_state.spawn_counter.wrapping_add(value1);
            self.owner_state.value34 = self.owner_state.value34.wrapping_add(value2);
            self.run_owner_reward_callback(position, game_manager);

            let spawn_threshold = 60u32
                .wrapping_sub((3u32.wrapping_mul(game_manager.rank_level as u32)) / 2)
                as i32;
            while self.owner_state.spawn_counter >= spawn_threshold {
                if inputs.opponent_reward_enemy_count < 25 {
                    let origin = inputs.render_origin;
                    let effect_position = Float3::new(
                        game_manager.transform_popup_x(origin.x, position.x)
                            + rng.f32_signed_in_range(32.0),
                        game_manager.transform_popup_y(origin.y, position.y)
                            + rng.f32_signed_in_range(32.0),
                        0.0,
                    );
                    let velocity = Float3::new(
                        rng.f32_signed_in_range(game_manager.playfield_width * 0.5 - 8.0),
                        rng.f32_in_range(128.0),
                        0.0,
                    );
                    let scale = rng.f32_in_range(0.5) * 0.016_666_668
                        + game_manager.rank_level as f32 * 0.001_666_666_7;
                    self.events.push(PlayerEvent::SpawnRewardEffect {
                        pool: EffectPool::Shared,
                        id: self.side_index as i32 + 3,
                        position: effect_position,
                        velocity,
                        count: 1,
                        color: u32::MAX,
                        value_a4: 0,
                        value_a6: 1,
                        scale,
                        side: self.side_index as i32,
                        delay: 0.0,
                    });
                }
                self.owner_state.spawn_counter = self
                    .owner_state
                    .spawn_counter
                    .wrapping_add(2i32.wrapping_mul(game_manager.rank_level).wrapping_sub(60));
                self.owner_state.reward_meter = self.owner_state.reward_meter.wrapping_sub(10);
                if self.owner_state.reward_meter < 0 {
                    self.owner_state.reward_meter = 0;
                }
            }

            let meter_threshold = 4i32.wrapping_mul(30i32.wrapping_sub(game_manager.rank_level));
            while self.owner_state.reward_meter >= meter_threshold {
                let origin = inputs.render_origin;
                let effect_position = Float3::new(
                    game_manager.transform_popup_x(origin.x, position.x)
                        + rng.f32_signed_in_range(32.0),
                    game_manager.transform_popup_y(origin.y, position.y)
                        + rng.f32_signed_in_range(32.0),
                    0.0,
                );
                let velocity = Float3::new(
                    rng.f32_signed_in_range(game_manager.playfield_width * 0.5 - 8.0),
                    rng.f32_in_range(128.0),
                    0.0,
                );
                let rank = game_manager.rank_level as f32;
                let scale = match game_manager.difficulty {
                    0 => rank * 0.04 + 0.9,
                    1 => rank * 0.05 + 1.1,
                    2 => rank * 0.08 + 1.3,
                    3 => rank * 0.11 + 1.3,
                    4 => rank * 0.04 + 1.6,
                    _ => 0.0,
                };
                self.events.push(PlayerEvent::SpawnRewardEffect {
                    pool: EffectPool::Shared,
                    id: self.side_index as i32 + 1,
                    position: effect_position,
                    velocity,
                    count: 1,
                    color: u32::MAX,
                    value_a4: 0,
                    value_a6: 4,
                    scale,
                    side: self.side_index as i32,
                    delay: 0.0,
                });
                self.owner_state.reward_meter = self
                    .owner_state
                    .reward_meter
                    .wrapping_add(4i32.wrapping_mul(game_manager.rank_level).wrapping_sub(120));
            }
        }

        if self.owner_state.timer20.current < 30 {
            self.owner_state.timer20.increment(30.0, inputs.framerate_multiplier, inputs.volatile_flags);
        } else if self.owner_state.timer20.current < 50 {
            self.owner_state.timer20.increment(5.0, inputs.framerate_multiplier, inputs.volatile_flags);
        } else if self.owner_state.timer20.current < 60 {
            self.owner_state.timer20.increment(2.0, inputs.framerate_multiplier, inputs.volatile_flags);
        }
        let result = self.owner_state.value0c;
        if self.owner_state.max_value <= result {
            self.owner_state.max_value = result;
            let current = self.owner_state.timer20.current.wrapping_add(45);
            self.owner_state.timer14.set_current(current);
        }
    }

    fn run_owner_reward_callback(
        &mut self,
        position: Float3,
        game_manager: &GameManagerState,
    ) {
        let rank = game_manager.rank_level;
        let callback = self.owner_state.reward_callback;
        let (attack_type, threshold, delta, spawn_cost) = match callback {
            0 => (0, 5 * (28 - rank), 5 * rank - 140, false),
            1 => (2, 3 * (40 - rank), 4 * rank - 120, false),
            2 => (3, 2 * (45 - rank), 2 * rank - 90, false),
            3 => (13, 70 - 3 * rank, -70, false),
            4 => (14, 5 * (28 - rank), 5 * rank - 140, false),
            5 => (5, 25 - rank / 2, rank / 2 - 25, false),
            6 => (15, 100 - 3 * rank, 5 * rank - 140, false),
            7 => (6, 200 - 3 * rank, 3 * rank - 200, true),
            8 => (16, 100 - 3 * rank, 3 * rank - 100, false),
            9 => (17, 2 * (30 - rank), 2 * rank - 60, false),
            10 => (18, 4 * (25 - rank), 4 * rank - 100, false),
            11 => (19, 5 * (28 - rank), 5 * rank - 140, false),
            12 => (20, 4 * (40 - rank), 4 * rank - 160, false),
            13 => (21, 5 * (28 - rank), 5 * rank - 140, false),
            14 => (25, 100 - 3 * rank, 5 * rank - 140, false),
            15 => (26, 80 - 3 * rank, 3 * rank - 80, false),
            _ => return,
        };
        while self.owner_state.value34 >= threshold {
            self.events.push(PlayerEvent::SpawnExAttack {
                attack_type,
                position,
                side: self.side_index,
                argument: 0,
            });
            self.owner_state.value34 = self.owner_state.value34.wrapping_add(delta);
            if spawn_cost {
                let old = self.owner_state.spawn_counter;
                self.owner_state.spawn_counter = old - 5;
                if self.owner_state.spawn_counter < 0 {
                    self.owner_state.spawn_counter = 0;
                }
            }
        }
    }

    /// `Player::UpdateBeforeState`: advance reward tail pickups, collect them
    /// and update target override.
    pub fn update_before_state(
        &mut self,
        game_manager: &mut GameManagerState,
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
    ) {
        let box_size = self.primary_sht.as_ref().map_or(
            self.item_collection_half_size.x.max(self.item_collection_half_size.y) * 2.0,
            |sht| sht.item_collection_box_size,
        );
        let collection_size = Float3::new(box_size, box_size, 16.0);
        self.target_override.x = -1000.0;
        for tail_index in 0..super::PLAYER_TAIL_COUNT {
            if self.tail_states[tail_index].active == 0 {
                continue;
            }
            self.tail_states[tail_index].position += self.tail_states[tail_index].velocity;
            if self.tail_states[tail_index].position.y >= 464.0 {
                self.tail_states[tail_index].active = 0;
                continue;
            }
            let motion_value = self.tail_states[tail_index].velocity.y;
            if motion_value < 3.0 {
                let new_velocity = self.tail_states[tail_index].velocity.y + 0.03;
                self.tail_states[tail_index].velocity.y = new_velocity;
            } else {
                self.tail_states[tail_index].velocity.y = 3.0;
            }
            let tail_position = self.tail_states[tail_index].position;
            let tail_kind = self.tail_states[tail_index].kind;
            if self.calc_item_collection_collision(tail_position, collection_size) {
                match tail_kind {
                    TAIL_RESPAWN_RESOURCE => self.add_respawn_resource(400.0),
                    TAIL_OPPONENT_BURST => {
                        let count = game_manager.rank_level
                            + 2 * game_manager.difficulty
                            + 10;
                        let origin: PlayerRenderOrigin = inputs.render_origin;
                        for burst_index in 0..count {
                            let effect_position = Float3::new(
                                game_manager.transform_popup_x(origin.x, self.position.x)
                                    + rng.f32_signed_in_range(64.0),
                                game_manager.transform_popup_y(origin.y, self.position.y)
                                    + rng.f32_signed_in_range(64.0),
                                0.0,
                            );
                            let velocity = Float3::new(
                                rng.f32_signed_in_range(game_manager.playfield_width * 0.5 - 8.0),
                                rng.f32_in_range(128.0),
                                0.0,
                            );
                            let rank = game_manager.rank_level as f32;
                            let scale = match game_manager.difficulty {
                                0 => rank * 0.04 + 0.9,
                                1 => rank * 0.05 + 1.1,
                                2 => rank * 0.08 + 1.3,
                                3 => rank * 0.1 + 1.7,
                                4 => rank * 0.08 + 1.5,
                                _ => 0.0,
                            };
                            self.events.push(PlayerEvent::SpawnRewardEffect {
                                pool: EffectPool::Shared,
                                id: self.side_index as i32 + 1,
                                position: effect_position,
                                velocity,
                                count: 1,
                                color: u32::MAX,
                                value_a4: 3,
                                value_a6: 4,
                                scale,
                                side: self.side_index as i32,
                                delay: burst_index as f32 * 2.0,
                            });
                        }
                    }
                    TAIL_COMBO_400 => self.apply_owner_reward(
                        tail_position,
                        1,
                        0,
                        400,
                        0,
                        game_manager,
                        rng,
                        inputs,
                    ),
                    TAIL_BONUS_70000 => self.apply_owner_reward(
                        tail_position,
                        0,
                        0,
                        0,
                        70_000,
                        game_manager,
                        rng,
                        inputs,
                    ),
                    _ => {}
                }
                self.tail_states[tail_index].active = 0;
                self.events.push(PlayerEvent::PlaySound {
                    id: SOUND_POWERUP,
                    pan: self.side_pan(),
                });
            } else {
                self.target_override.x = tail_position.x;
                self.target_override.y = 400.0 - (400.0 - tail_position.y) * 0.5;
            }
        }
    }

    /// `Player::SpawnRewardTailState`.
    pub fn spawn_reward_tail_state(
        &mut self,
        kind: i32,
        position: Float3,
        inputs: &PlayerFrameInputs,
    ) {
        if inputs.front_transition_vm_count != 0 {
            return;
        }
        for tail_index in 0..super::PLAYER_TAIL_COUNT {
            if self.tail_states[tail_index].active == 0 {
                self.tail_states[tail_index].kind = kind;
                self.tail_states[tail_index].position = position;
                self.tail_states[tail_index].velocity = Float3::new(0.0, -1.5, 0.0);
                self.tail_states[tail_index].active = 1;
                self.events.push(PlayerEvent::SetAndExecuteScript {
                    target: PlayerVmTarget::Tail(tail_index),
                    side: self.side_index,
                    script: kind + 70,
                });
                return;
            }
        }
    }

    /// Prepare active reward tail VMs for drawing.
    pub fn prepare_tail_state_draw(
        &mut self,
        game_manager: &GameManagerState,
        render_origin: PlayerRenderOrigin,
    ) {
        for tail in &mut self.tail_states {
            if tail.active == 0 {
                continue;
            }
            tail.vm.pos = Float3::new(
                game_manager.transform_popup_x(render_origin.x, tail.position.x),
                game_manager.transform_popup_y(render_origin.y, tail.position.y),
                0.15,
            );
        }
    }
}
