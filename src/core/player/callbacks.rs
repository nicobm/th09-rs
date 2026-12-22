//! Player position predicate callbacks (`g_PlayerCallback30404`) and enemy
//! special-attack callbacks (`g_PlayerCallback30408`).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

use super::PlayerState;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, wrap_add};

/// Fields of the native range-source object read by `PlayerPositionCallback*`
/// at +0x7C/+0x80/+0x84. The +0x84 word is `scale84` in type 1 and `width84`
/// in type 2.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerRangeSource {
    pub radius: f32,
    pub angle: f32,
    pub width_or_scale: f32,
}

/// Observable enemy fields updated by `PlayerEnemyCallback30408*`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerEnemyCallbackState {
    pub value_2d98: f32,
    pub value_2d9c: f32,
    pub value_2da0: i32,
    pub special_attack_timer: ZunTimer,
}

fn orientation_sign(a: Float3, b: Float3, c: Float3) -> i32 {
    let value = (c.y - a.y) * b.x + (a.y - b.y) * c.x + (b.y - c.y) * a.x;
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}

fn polar_xy(angle: f32, magnitude: f32) -> Float3 {
    let v = crate::core::unsorted::fmath::polar(angle, magnitude);
    Float3::new(v[0], v[1], 0.0)
}

impl PlayerState {
    /// `PlayerPositionCallback*`: shared predicate dispatch for
    /// `InvokePositionCallback` based on the per-character callback index.
    pub fn invoke_position_callback(&self, other: Float3, source: &PlayerRangeSource) -> bool {
        let delta = self.position - other;
        let other_delta = other - self.position;
        let radius = source.radius;
        match self.callback30404 {
            1 => {
                let player_y = self.position.y + 32.0;
                if player_y <= other.y {
                    return false;
                }
                let shifted_y = other.y - (player_y - 448.0);
                let delta_x = other.x - self.position.x;
                let scale = source.width_or_scale;
                let mut limit = (200_704.0 - shifted_y * shifted_y) * scale * scale;
                if limit < 196.0 {
                    limit = 196.0;
                }
                delta_x * delta_x <= limit
            }
            2 | 10 => {
                if delta.x * delta.x + delta.y * delta.y < radius * radius {
                    let mut angle = self.angle_from_player_to_point(other) - source.angle;
                    if angle.abs() > PI {
                        if angle > 0.0 {
                            angle -= crate::core::unsorted::types::TWO_PI;
                        } else {
                            angle += crate::core::unsorted::types::TWO_PI;
                        }
                    }
                    angle.abs() <= source.width_or_scale * 0.5
                } else {
                    false
                }
            }
            4 | 8 => {
                let offset_scale = if self.callback30404 == 4 {
                    0.5
                } else {
                    0.866_025_4
                };
                let angle = wrap_add(source.angle, FRAC_PI_2);
                let offset = polar_xy(angle, radius * offset_scale);
                let center = if other_delta.x * offset.x + other_delta.y * offset.y > 0.0 {
                    self.position - offset
                } else {
                    self.position + offset
                };
                let center_delta = center - other;
                center_delta.x * center_delta.x + center_delta.y * center_delta.y
                    < radius * radius
            }
            6 => delta.x * delta.x < radius * radius,
            7 => {
                let y = delta.y - radius * 1.5;
                delta.x * delta.x + y * y < radius * radius
            }
            9 => {
                let distance_squared = delta.x * delta.x + delta.y * delta.y;
                if distance_squared < radius * radius {
                    return true;
                }
                if distance_squared > (radius + 24.0) * (radius + 24.0) {
                    return false;
                }
                let mut angle = source.angle;
                for index in 0..6 {
                    let point = polar_xy(angle, radius + 24.0) + self.position - other;
                    if point.x * point.x + point.y * point.y < 576.0 {
                        return true;
                    }
                    if index < 5 {
                        angle = wrap_add(source.angle, (index + 1) as f32 * FRAC_PI_3);
                    }
                }
                false
            }
            11 => {
                let mut points = [Float3::default(); 10];
                let mut angle = source.angle;
                for index in 0..5 {
                    points[index * 2] = polar_xy(angle, radius);
                    angle = wrap_add(angle, 1.256_637_1);
                }
                points[1] = (points[0] - points[4]) / 1.618 + points[4];
                points[3] = (points[2] - points[6]) / 1.618 + points[6];
                points[5] = (points[4] - points[8]) / 1.618 + points[8];
                points[7] = (points[6] - points[0]) / 1.618 + points[0];
                points[9] = (points[8] - points[2]) / 1.618 + points[2];
                (orientation_sign(other_delta, points[0], points[4]) >= 0
                    && orientation_sign(other_delta, points[4], points[7]) >= 0
                    && orientation_sign(other_delta, points[7], points[0]) >= 0)
                    || (orientation_sign(other_delta, points[8], points[2]) >= 0
                        && orientation_sign(other_delta, points[2], points[5]) >= 0
                        && orientation_sign(other_delta, points[5], points[8]) >= 0)
                    || (orientation_sign(other_delta, points[6], points[0]) >= 0
                        && orientation_sign(other_delta, points[0], points[3]) >= 0
                        && orientation_sign(other_delta, points[3], points[6]) >= 0)
            }
            14 => delta.y * delta.y < radius * radius,
            15 => {
                delta.x * delta.x < radius * radius
                    || delta.y * delta.y < radius * radius
            }
            _ => delta.x * delta.x + delta.y * delta.y < radius * radius,
        }
    }

    /// `PlayerEnemyCallback30408Default/Type2/Type4`.
    pub fn invoke_enemy_callback(
        &self,
        enemy: &mut PlayerEnemyCallbackState,
        rng: &mut Rng,
        framerate_multiplier: f32,
    ) {
        match self.callback30408 {
            2 => {
                enemy.value_2d98 = 0.0;
                enemy.value_2d9c = 0.0;
                enemy.value_2da0 = 0;
            }
            4 => {
                enemy.value_2d98 = rng.f32_signed_in_range(0.1);
                let value = if enemy.special_attack_timer.current > 120 {
                    -1.5
                } else {
                    enemy.special_attack_timer.current as f32 * -0.012_5
                };
                enemy.value_2d9c = value;
                enemy.value_2da0 = 0;
            }
            _ => {
                enemy.value_2d98 = rng.f32_signed_in_range(0.1);
                let value = if enemy.special_attack_timer.current > 120 {
                    -1.0
                } else {
                    enemy.special_attack_timer.current as f32 * -0.008_333_334
                };
                enemy.value_2d9c = value;
                enemy.value_2da0 = 0;
            }
        }
        enemy.special_attack_timer.tick(framerate_multiplier);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player_with_callback(index: usize) -> PlayerState {
        let mut p = PlayerState::new(0, 0, 0);
        p.callback30404 = index;
        p.callback30408 = index;
        p.position = Float3::new(0.0, 100.0, 0.0);
        p
    }

    #[test]
    fn position_callbacks_cover_range_cone_side_and_capsule_predicates() {
        let mut p = player_with_callback(0);
        let src = PlayerRangeSource {
            radius: 20.0,
            angle: 0.0,
            width_or_scale: 1.0,
        };
        assert!(p.invoke_position_callback(Float3::new(10.0, 100.0, 0.0), &src));
        assert!(!p.invoke_position_callback(Float3::new(30.0, 100.0, 0.0), &src));

        // Type 1: upper screen cone with scale.
        p.callback30404 = 1;
        let type1 = PlayerRangeSource {
            radius: 0.0,
            angle: 0.0,
            width_or_scale: 1.0,
        };
        assert!(p.invoke_position_callback(Float3::new(0.0, 90.0, 0.0), &type1));
        assert!(!p.invoke_position_callback(Float3::new(1000.0, 90.0, 0.0), &type1));

        // Type 2/10: directional cone.
        p.callback30404 = 2;
        let cone = PlayerRangeSource {
            radius: 100.0,
            angle: 0.0,
            width_or_scale: 0.5,
        };
        assert!(p.invoke_position_callback(Float3::new(50.0, 100.0, 0.0), &cone));
        assert!(!p.invoke_position_callback(Float3::new(0.0, 50.0, 0.0), &cone));

        // Type 4/8: two-circle capsule with forward/back selection.
        p.position = Float3::new(0.0, 0.0, 0.0);
        p.callback30404 = 4;
        let capsule = PlayerRangeSource {
            radius: 20.0,
            angle: 0.0,
            width_or_scale: 0.0,
        };
        // offset at angle pi/2 is (0, 10); other (0, 5) is ahead (dot>0),
        // so center = position - offset = (0,-10), distance 15 < 20.
        assert!(p.invoke_position_callback(Float3::new(0.0, 5.0, 0.0), &capsule));
        p.callback30404 = 8;
        assert!(p.invoke_position_callback(Float3::new(0.0, 0.0, 0.0), &capsule));
        assert!(!p.invoke_position_callback(Float3::new(0.0, 40.0, 0.0), &capsule));

        // Type 6/7/14/15 predicates.
        p.callback30404 = 6;
        assert!(p.invoke_position_callback(Float3::new(5.0, 50.0, 0.0), &capsule));
        p.callback30404 = 7;
        assert!(p.invoke_position_callback(Float3::new(0.0, -20.0, 0.0), &capsule));
        p.callback30404 = 14;
        assert!(!p.invoke_position_callback(Float3::new(50.0, 50.0, 0.0), &capsule));
        assert!(p.invoke_position_callback(Float3::new(50.0, 5.0, 0.0), &capsule));
        p.callback30404 = 15;
        assert!(p.invoke_position_callback(Float3::new(5.0, 50.0, 0.0), &capsule));
        assert!(!p.invoke_position_callback(Float3::new(50.0, 50.0, 0.0), &capsule));
    }

    #[test]
    fn type9_and_type11_callbacks_match_ring_and_pentagon_geometry() {
        let mut p = player_with_callback(9);
        p.position = Float3::new(0.0, 0.0, 0.0);
        let src = PlayerRangeSource {
            radius: 40.0,
            angle: 0.0,
            width_or_scale: 0.0,
        };
        assert!(p.invoke_position_callback(Float3::new(0.0, 20.0, 0.0), &src));
        // On the 24px outer ring at angle 0.
        assert!(p.invoke_position_callback(Float3::new(64.0, 0.0, 0.0), &src));
        // In the gap between the ring lobes.
        assert!(!p.invoke_position_callback(Float3::new(51.96, 30.0, 0.0), &src));

        p.callback30404 = 11;
        let pent = PlayerRangeSource {
            radius: 50.0,
            angle: 0.0,
            width_or_scale: 0.0,
        };
        assert!(p.invoke_position_callback(Float3::new(20.0, 0.0, 0.0), &pent));
        assert!(!p.invoke_position_callback(Float3::new(80.0, 80.0, 0.0), &pent));
    }

    #[test]
    fn enemy_callbacks_ramp_until_120_and_tick_timer() {
        let mut p = player_with_callback(0);
        let mut rng = Rng::new(5);
        let mut enemy = PlayerEnemyCallbackState::default();
        p.invoke_enemy_callback(&mut enemy, &mut rng, 1.0);
        assert_eq!(enemy.special_attack_timer.current, 1);
        assert_eq!(enemy.value_2d9c, 0.0);
        assert_eq!(enemy.value_2da0, 0);
        enemy.special_attack_timer.set_current(121);
        p.invoke_enemy_callback(&mut enemy, &mut rng, 1.0);
        assert_eq!(enemy.value_2d9c, -1.0);
        assert_eq!(enemy.special_attack_timer.current, 122);

        // Type 2 zeros without consuming RNG; type 4 ramps to -1.5.
        p.callback30408 = 2;
        let before = rng;
        p.invoke_enemy_callback(&mut enemy, &mut rng, 1.0);
        assert_eq!(rng, before);
        assert_eq!((enemy.value_2d98, enemy.value_2d9c), (0.0, 0.0));
        p.callback30408 = 4;
        enemy.special_attack_timer.set_current(121);
        p.invoke_enemy_callback(&mut enemy, &mut rng, 1.0);
        assert_eq!(enemy.value_2d9c, -1.5);
        assert!(enemy.value_2d98 >= -0.1 && enemy.value_2d98 <= 0.1);
    }
}
