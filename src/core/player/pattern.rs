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
}
