//! Player gameplay pattern configuration table and directional offset
//! resolver (`g_PlayerPatternConfigs`, `Player::ResolvePatternOffset`).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerPatternConfig {
    pub opening_long: i32,
    pub opening_medium: i32,
    pub opening_short: i32,
    pub secondary_long: i32,
    pub secondary_medium: i32,
    pub secondary_short: i32,
    pub protocol_value: i32,
}

pub const PLAYER_PATTERN_COUNT: usize = 71;

pub const PLAYER_PATTERN_CONFIGS: [PlayerPatternConfig; PLAYER_PATTERN_COUNT] = [
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 0, secondary_long: 0, secondary_medium: 5, secondary_short: 10, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 0, secondary_long: 0, secondary_medium: 6, secondary_short: 10, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 0, secondary_long: 0, secondary_medium: 7, secondary_short: 15, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 0, secondary_long: 0, secondary_medium: 8, secondary_short: 15, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 0, secondary_long: 0, secondary_medium: 9, secondary_short: 15, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 10, secondary_long: 0, secondary_medium: 10, secondary_short: 10, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 10, secondary_long: 0, secondary_medium: 10, secondary_short: 10, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 10, secondary_long: 0, secondary_medium: 10, secondary_short: 15, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 10, secondary_long: 0, secondary_medium: 15, secondary_short: 15, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 0, opening_medium: 0, opening_short: 10, secondary_long: 0, secondary_medium: 15, secondary_short: 20, protocol_value: 3 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 10, secondary_long: 5, secondary_medium: 10, secondary_short: 10, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 10, secondary_long: 5, secondary_medium: 10, secondary_short: 10, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 10, secondary_long: 5, secondary_medium: 10, secondary_short: 15, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 10, secondary_long: 5, secondary_medium: 15, secondary_short: 15, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 10, secondary_long: 5, secondary_medium: 15, secondary_short: 20, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 15, secondary_long: 5, secondary_medium: 10, secondary_short: 10, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 15, secondary_long: 5, secondary_medium: 10, secondary_short: 10, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 15, secondary_long: 5, secondary_medium: 10, secondary_short: 15, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 15, secondary_long: 5, secondary_medium: 15, secondary_short: 15, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 10, opening_medium: 5, opening_short: 15, secondary_long: 5, secondary_medium: 15, secondary_short: 20, protocol_value: 2 },
    PlayerPatternConfig { opening_long: 15, opening_medium: 10, opening_short: 20, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 15, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 15, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 15, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 15, secondary_short: 25, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 15, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 15, secondary_short: 30, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 10, opening_short: 20, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 15, secondary_short: 25, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 10, opening_short: 20, secondary_long: 30, secondary_medium: 15, secondary_short: 30, protocol_value: 1 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 15, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 15, secondary_short: 30, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 25, secondary_medium: 20, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 20, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 20, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 25, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 15, opening_short: 30, secondary_long: 30, secondary_medium: 25, secondary_short: 30, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 50, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 50, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 50, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 50, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 50, secondary_long: 30, secondary_medium: 10, secondary_short: 30, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 60, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 60, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 60, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 60, secondary_long: 30, secondary_medium: 10, secondary_short: 25, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 30, opening_medium: 20, opening_short: 60, secondary_long: 30, secondary_medium: 10, secondary_short: 30, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 40, opening_medium: 20, opening_short: 60, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 40, opening_medium: 20, opening_short: 60, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 40, opening_medium: 20, opening_short: 70, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 40, opening_medium: 20, opening_short: 70, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 40, opening_medium: 20, opening_short: 70, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 50, opening_medium: 20, opening_short: 80, secondary_long: 25, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 50, opening_medium: 20, opening_short: 90, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 50, opening_medium: 20, opening_short: 100, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 50, opening_medium: 20, opening_short: 110, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 50, opening_medium: 20, opening_short: 120, secondary_long: 30, secondary_medium: 10, secondary_short: 20, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 9_999_999, opening_medium: 9_999_999, opening_short: 9_999_999, secondary_long: 9_999_999, secondary_medium: 9_999_999, secondary_short: 9_999_999, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 30, opening_short: 20, secondary_long: 20, secondary_medium: 20, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 30, opening_short: 22, secondary_long: 20, secondary_medium: 20, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 20, opening_medium: 30, opening_short: 24, secondary_long: 23, secondary_medium: 20, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 25, opening_medium: 30, opening_short: 26, secondary_long: 23, secondary_medium: 25, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 40, opening_medium: 30, opening_short: 28, secondary_long: 25, secondary_medium: 25, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 45, opening_medium: 30, opening_short: 40, secondary_long: 25, secondary_medium: 10, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 50, opening_medium: 30, opening_short: 45, secondary_long: 10, secondary_medium: 10, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 60, opening_medium: 30, opening_short: 50, secondary_long: 10, secondary_medium: 10, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 70, opening_medium: 30, opening_short: 55, secondary_long: 10, secondary_medium: 15, secondary_short: 0, protocol_value: 0 },
    PlayerPatternConfig { opening_long: 70, opening_medium: 30, opening_short: 120, secondary_long: 10, secondary_medium: 15, secondary_short: 0, protocol_value: 0 },
];

pub const PLAYER_PATTERN_FLAGS: [i32; 10] = [
    0x00, 0x10, 0x20, 0x40, 0x80, 0x50, 0x90, 0x60, 0xA0, 0x00,
];
pub const PLAYER_PATTERN_ALTERNATES: [i32; 18] = [
    0, 3, 4, 2, 2, 6, 5, 8, 7, 0, 4, 3, 1, 1, 7, 8, 5, 6,
];
pub const PLAYER_PATTERN_GRID: [[i32; 10]; 12] = [
    [0, 0, 4, 6, 8, 1, 5, 3, 7, 2],
    [0, 0, 1, 6, 5, 4, 3, 8, 7, 2],
    [0, 0, 1, 5, 6, 3, 4, 7, 8, 2],
    [0, 0, 3, 5, 7, 1, 6, 4, 8, 2],
    [0, 0, 4, 8, 6, 2, 7, 3, 5, 1],
    [0, 0, 4, 3, 2, 8, 7, 6, 5, 1],
    [0, 0, 3, 4, 2, 7, 8, 5, 6, 1],
    [0, 0, 3, 7, 5, 2, 8, 4, 6, 1],
    [0, 0, 4, 8, 8, 2, 7, 3, 7, 2],
    [0, 0, 4, 3, 2, 8, 7, 8, 7, 2],
    [0, 0, 3, 4, 2, 7, 8, 7, 8, 2],
    [0, 0, 3, 7, 7, 2, 8, 4, 8, 2],
];

impl super::PlayerState {
    /// `Player::ResolvePatternOffset`.
    pub fn resolve_pattern_offset(&self, pattern: i32, alternate: bool) -> (f32, f32) {
        let mut offset_x = 0.0f32;
        let mut offset_y = 0.0f32;
        let Some(sht) = self.primary_sht.as_ref() else {
            return (0.0, 0.0);
        };
        if alternate {
            match pattern {
                4 => offset_x = sht.focused_axis_speed,
                3 => offset_x = -sht.focused_axis_speed,
                1 => offset_y = -sht.focused_axis_speed,
                2 => offset_y = sht.focused_axis_speed,
                5 => {
                    offset_x = -sht.focused_diagonal_speed;
                    offset_y = offset_x;
                }
                7 => {
                    offset_y = sht.focused_diagonal_speed;
                    offset_x = -offset_y;
                }
                6 => {
                    offset_x = sht.focused_diagonal_speed;
                    offset_y = -offset_x;
                }
                8 => {
                    offset_x = sht.focused_diagonal_speed;
                    offset_y = offset_x;
                }
                _ => {}
            }
        } else {
            match pattern {
                4 => offset_x = sht.normal_axis_speed,
                3 => offset_x = -sht.normal_axis_speed,
                1 => offset_y = -sht.normal_axis_speed,
                2 => offset_y = sht.normal_axis_speed,
                5 => {
                    offset_x = -sht.normal_diagonal_speed;
                    offset_y = offset_x;
                }
                7 => {
                    offset_y = sht.normal_diagonal_speed;
                    offset_x = -offset_y;
                }
                6 => {
                    offset_x = sht.normal_diagonal_speed;
                    offset_y = -offset_x;
                }
                8 => {
                    offset_x = sht.normal_diagonal_speed;
                    offset_y = offset_x;
                }
                _ => {}
            }
        }
        offset_x *= self.movement.speed_multiplier2 * self.movement.speed_multiplier0;
        offset_y *= self.movement.speed_multiplier3 * self.movement.speed_multiplier1;
        (offset_x, offset_y)
    }
    /// `PlayerUpdateSelectorState`: synthetic CPU/auto-play input selection.
    pub fn update_selector_state(
        &mut self,
        input: &mut crate::core::unsorted::input::ReplayInputState,
        game_manager: &mut crate::core::gamemanager::GameManagerState,
        rng: &mut crate::core::unsorted::rng::Rng,
        inputs: &super::PlayerFrameInputs,
    ) {
        input.clear_gameplay_fields();
        let half_sizes = [
            crate::core::unsorted::types::Float3::new(28.0, 28.0, 0.0),
            crate::core::unsorted::types::Float3::new(10.0, 10.0, 0.0),
            self.hurtbox_half_size,
        ];
        let radii = [48.0f32, 16.0f32, 0.0f32];
        let mut half_size_index = 0usize;
        if inputs.front_transition_vm_count != 0 || inputs.front_blocked {
            return;
        }
        let selected_parameter = usize::try_from(
            game_manager
                .sides
                .get(self.side_index)
                .map_or(0, |side| side.selected_parameter),
        )
        .unwrap_or(0);
        let config = PLAYER_PATTERN_CONFIGS
            .get(selected_parameter)
            .copied()
            .unwrap_or_default();
        let opponent_side = 1usize.saturating_sub(self.side_index);
        let side_flags = game_manager
            .sides
            .get(self.side_index)
            .map_or(0, |side| side.flags);
        if game_manager.is_game_mode1() {
            let opening_time = self.header.timer5c.current;
            let timing = config.opening_short.wrapping_mul(60).wrapping_sub(opening_time);
            self.events.push(super::PlayerEvent::FrontSetTimingDigits {
                side: opponent_side,
                value: timing,
            });
        }
        if self.header.flags & 1 == 0 {
            if side_flags & 1 == 0 && inputs.opponent_active_frame_counter <= 360 {
                self.header.timer5c.tick(inputs.framerate_multiplier);
            }
            let phase = self.header.state84;
            let threshold = if phase >= 10 {
                config.opening_long
            } else if phase >= 2 {
                config.opening_medium
            } else {
                config.opening_short
            };
            if game_manager.is_game_mode1() && self.get_update_state() != 1 {
                self.set_update_state(3);
                self.timer303c8.set_current(2);
            }
            if self.header.timer5c.current / 60 >= threshold {
                self.header.flags |= 1;
                if game_manager.is_game_mode1() {
                    self.events.push(super::PlayerEvent::FrontResetPatternTiming {
                        side: opponent_side,
                    });
                    self.events.push(super::PlayerEvent::FrontSetTimingDigits {
                        side: opponent_side,
                        value: -1,
                    });
                }
            }
        } else if self.header.flags & 2 == 0 {
            self.header.timer68.tick(inputs.framerate_multiplier);
            let phase = self.header.state84;
            let threshold = if phase >= 10 {
                config.secondary_long
            } else if phase >= 2 {
                config.secondary_medium
            } else {
                config.secondary_short
            };
            if self.header.timer68.current / 60 >= threshold {
                self.header.flags |= 2;
            }
        }
        game_manager.value_bc = config.protocol_value;

        if self.scalar30388 >= self.pattern.distance_threshold {
            self.pattern.crossed_threshold = 1;
        } else if self.pattern.crossed_threshold != 0 {
            input.history_released |= 1;
            self.pattern.crossed_threshold = 0;
        }
        let mut cell = if self.position.x < -96.0 {
            0
        } else if self.position.x < 0.0 {
            1
        } else if self.position.x < 96.0 {
            2
        } else {
            3
        };
        if self.position.y < 288.0 {
            cell += 4;
        }
        if self.position.y < 192.0 {
            cell += 4;
        }
        let cell = usize::try_from(cell).unwrap_or(0).min(11);
        let mut alternate = false;
        if inputs.side_reward_enemy_count >= 4 {
            input.history_current |= 4;
            alternate = true;
        }
        let current_pattern = usize::try_from(self.pattern.current_pattern).unwrap_or(0).min(9);
        self.pattern_grid[cell][1] = current_pattern as i32;

        let mut selected_pattern = 0i32;
        let mut selected = false;
        let clamp_candidate = |player: &Self, pattern: i32, alternate: bool| -> crate::core::unsorted::types::Float3 {
            let (ox, oy) = player.resolve_pattern_offset(pattern, alternate);
            let mut candidate = player.position;
            candidate.x += ox;
            candidate.y += oy;
            if candidate.x < game_manager.playfield_min_x {
                candidate.x = game_manager.playfield_min_x;
            } else if candidate.x > game_manager.playfield_min_x + game_manager.playfield_clamp_width {
                candidate.x = game_manager.playfield_min_x + game_manager.playfield_clamp_width;
            }
            if candidate.y < game_manager.playfield_min_y {
                candidate.y = game_manager.playfield_min_y;
            } else if candidate.y > game_manager.playfield_min_y + game_manager.playfield_clamp_height {
                candidate.y = game_manager.playfield_min_y + game_manager.playfield_clamp_height;
            }
            candidate
        };
        if self.header.flags & 2 == 0 || inputs.opponent_active_frame_counter > 300 {
            if self.pattern.retry_cooldown != 0 {
                self.pattern.retry_cooldown = self.pattern.retry_cooldown.wrapping_sub(1);
                for index in 0..2usize {
                    half_size_index = index;
                    selected_pattern = self.pattern.current_pattern;
                    let candidate = clamp_candidate(self, selected_pattern, alternate);
                    if self
                        .find_collision(candidate, half_sizes[index], radii[index])
                        .is_none()
                    {
                        selected = true;
                        break;
                    }
                }
            }
            if !selected {
                let mut retry = true;
                while retry {
                    retry = false;
                    'grid: for index in 0..3usize {
                        for pattern_index in index..10usize {
                            selected_pattern = self.pattern_grid[cell][pattern_index];
                            let candidate = clamp_candidate(self, selected_pattern, alternate);
                            if self
                                .find_collision(candidate, half_sizes[index], radii[index])
                                .is_none()
                            {
                                half_size_index = index;
                                selected = true;
                                break 'grid;
                            }
                        }
                    }
                    if !selected && input.history_current & 4 != 0 {
                        input.history_current &= !4;
                        alternate = false;
                        retry = true;
                    }
                }
                if !selected {
                    if self.header.flags & 1 == 0
                        && self.get_update_state() == 0
                        && self.state_timer.current == 0
                    {
                        if self.pattern.crossed_threshold != 0 && self.scalar30384 >= 100.0 {
                            input.history_released |= 1;
                            self.pattern.crossed_threshold = 0;
                            return;
                        }
                        input.history_pressed |= 2;
                        input.history_current |= 2;
                    }
                    self.pattern.current_pattern = selected_pattern;
                    return;
                }
            }
        }

        // pattern_selected:
        if self.scalar30388 >= self.pattern.distance_threshold {
            input.history_released |= 1;
            self.pattern.crossed_threshold = 0;
            self.pattern.distance_threshold =
                (rng.u32_mod(4) as f32 + 1.0) * 100.0;
            if self.pattern.distance_threshold >= 400.0 {
                self.pattern.distance_threshold = 400.0;
            }
        } else if self.pattern.crossed_threshold != 0 {
            input.history_current |= 1;
        }
        let selected_index = usize::try_from(selected_pattern).unwrap_or(0).min(9);
        let mut pattern_flag = PLAYER_PATTERN_FLAGS[selected_index];
        if pattern_flag != 0 && self.header.flags & 2 == 0 {
            if self.pattern.retry_cooldown == 0
                && (0..6).all(|i| {
                    self.pattern.recent_pattern_flags[i]
                        == self.pattern.recent_pattern_flags[i + 1]
                })
            {
                let random_index = rng.u16_mod(2) as usize;
                let candidate_index = random_index
                    .saturating_mul(9)
                    .saturating_add(selected_index)
                    .min(PLAYER_PATTERN_ALTERNATES.len().saturating_sub(1));
                let candidate_pattern = PLAYER_PATTERN_ALTERNATES[candidate_index];
                let candidate = clamp_candidate(self, candidate_pattern, alternate);
                let test_half_size = if half_size_index < 2 {
                    half_size_index + 1
                } else {
                    half_size_index
                };
                if self
                    .find_collision(
                        candidate,
                        half_sizes[test_half_size],
                        radii[test_half_size],
                    )
                    .is_none()
                {
                    selected_pattern = candidate_pattern;
                    self.pattern.retry_cooldown = 8;
                    let index = usize::try_from(selected_pattern).unwrap_or(0).min(9);
                    pattern_flag = PLAYER_PATTERN_FLAGS[index];
                }
            }
            input.history_current |= pattern_flag as u16;
            if self.pattern.retry_cooldown == 0 {
                for history_index in (1..8).rev() {
                    self.pattern.recent_pattern_flags[history_index] =
                        self.pattern.recent_pattern_flags[history_index - 1];
                }
            }
            self.pattern.recent_pattern_flags[0] = pattern_flag;
        } else {
            let mut target = crate::core::unsorted::types::Float3::new(-1000.0, 0.0, 0.0);
            if self.target_override.x > -999.0 {
                target = self.target_override;
            } else if let Some(position) = inputs.priority_enemy_position {
                target = position;
                target.y += 128.0;
                let flags = inputs.priority_enemy_secondary_flags;
                if (flags & 0xC00) == 0xC00 || flags & 0x2000 != 0 {
                    target.y = 400.0;
                }
            } else if let Some(position) = inputs.first_active_enemy_position {
                target = position;
                target.y += 128.0;
            }
            if self.pattern.recent_patterns[0] == self.pattern.recent_patterns[2]
                && self.pattern.recent_patterns[1] == self.pattern.recent_patterns[3]
                && self.pattern.recent_patterns[0] != self.pattern.recent_patterns[1]
            {
                target.x = -target.x;
                target.y = rng.f32_in_range(448.0);
            }
            if target.x > -999.0 {
                if target.y < 448.0 {
                    let candidate = self.position;
                    if target.x + 6.0 < self.position.x {
                        let pattern = if target.y + 6.0 < candidate.y && candidate.y > 48.0 {
                            5
                        } else {
                            7
                        };
                        let candidate = clamp_candidate(self, pattern, alternate);
                        let flag = if self
                            .find_collision(candidate, half_sizes[1], 0.0)
                            .is_none()
                        {
                            PLAYER_PATTERN_FLAGS[pattern as usize]
                        } else {
                            PLAYER_PATTERN_FLAGS[selected_index]
                        };
                        input.history_current |= flag as u16;
                    } else if target.x - 6.0 > self.position.x {
                        let pattern = if target.y + 6.0 < candidate.y && candidate.y > 48.0 {
                            6
                        } else {
                            8
                        };
                        let candidate = clamp_candidate(self, selected_pattern, alternate);
                        let flag = if self
                            .find_collision(candidate, half_sizes[1], 0.0)
                            .is_none()
                        {
                            PLAYER_PATTERN_FLAGS[pattern as usize]
                        } else {
                            PLAYER_PATTERN_FLAGS[selected_index]
                        };
                        input.history_current |= flag as u16;
                    } else {
                        input.history_current |= pattern_flag as u16;
                    }
                } else {
                    input.history_current |= pattern_flag as u16;
                }
            } else {
                input.history_current |= pattern_flag as u16;
            }
            for history_index in (1..8).rev() {
                self.pattern.recent_patterns[history_index] =
                    self.pattern.recent_patterns[history_index - 1];
            }
            let index = usize::try_from(selected_pattern).unwrap_or(0).min(9);
            self.pattern.recent_patterns[0] = PLAYER_PATTERN_FLAGS[index];
        }

        if inputs.side_priority_enemy_is_category3_or_indicator || self.active_regions.is_empty() {
            let interval = if inputs.side_active_enemy_count != 0 { 10 } else { 30 };
            if self.header.timer00.has_ticked_every(interval) {
                input.history_pressed |= 1;
            }
        }
        if game_manager.is_game_mode1()
            && self.header.flags & 2 != 0
            && inputs.opponent_active_frame_counter <= 300
        {
            input.history_pressed &= !1;
        }
        self.pattern.current_pattern = selected_pattern;
        self.header.timer00.tick(inputs.framerate_multiplier);
    }

}
