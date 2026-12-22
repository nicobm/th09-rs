//! Shared per-character descriptor and focus/special-attack helpers used by
//! the `pl00`..`pl15` modules.
//!
//! Each character module owns its row of the native player tables
//! (`g_PlayerFocusEffectIds`, tables `0x303F0`..`0x30400`) and its
//! `CheckFocusAreaCharacter*` / `UpdateFocusedEnemyCharacter*` callbacks.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

use super::{PlayerEnemyCallbackState, PlayerRangeSource, PlayerState};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::{Float3, TWO_PI, wrap_add};

/// Per-character player parameters indexed by `character_id` (0..=15).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterProfile {
    pub id: u8,
    pub focus_effect_id: i32,
    pub table_303f0: i32,
    pub table_303f4: i32,
    pub table_303f8: i32,
    pub table_303fc: i32,
    pub table_30400: i32,
    pub ex_attack_base_limit: i32,
    pub ex_attack_difficulty_scale: i32,
    pub resource_bonus_fraction: f32,
    pub death_bonus_resource_threshold: f32,
    pub updates_while_side_flag0: bool,
    pub enemy_bullet_speed_scale: f32,
    pub effect_enemy_direction_range: u32,
    pub enemy_special_shot_count: i16,
    pub special_attack_threshold: i32,
}

impl CharacterProfile {
    pub const fn table_values(self) -> [i32; 5] {
        [
            self.table_303f0,
            self.table_303f4,
            self.table_303f8,
            self.table_303fc,
            self.table_30400,
        ]
    }
}

pub(crate) fn polar_xy(angle: f32, magnitude: f32) -> Float3 {
    let v = crate::core::unsorted::fmath::polar(angle, magnitude);
    Float3::new(v[0], v[1], 0.0)
}

pub(crate) fn orientation_sign(a: Float3, b: Float3, c: Float3) -> i32 {
    let value = (c.y - a.y) * b.x + (a.y - b.y) * c.x + (b.y - c.y) * a.x;
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}

/// Shared circular focus area for characters 0, 3, 5, 12 and 13
/// (`pl00.cpp: IsWithinCircularFocusArea`).
pub(crate) fn circular_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    delta.x * delta.x + delta.y * delta.y < source.radius * source.radius
}

/// `pl01.cpp: CheckFocusAreaCharacter1`: upper-screen cone.
pub(crate) fn upper_screen_cone_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let player_y = player.position.y + 32.0;
    if player_y <= other.y {
        return false;
    }
    let shifted_y = other.y - (player_y - 448.0);
    let delta_x = other.x - player.position.x;
    let scale = source.width_or_scale;
    let mut limit = (200_704.0 - shifted_y * shifted_y) * scale * scale;
    if limit < 196.0 {
        limit = 196.0;
    }
    delta_x * delta_x <= limit
}

/// `pl02.cpp/pl10.cpp: CheckFocusAreaCharacters2And10`: directional cone.
pub(crate) fn directional_cone_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    let radius = source.radius;
    if delta.x * delta.x + delta.y * delta.y < radius * radius {
        let mut angle = player.angle_from_player(other) - source.angle;
        if angle.abs() > PI {
            if angle > 0.0 {
                angle -= TWO_PI;
            } else {
                angle += TWO_PI;
            }
        }
        angle.abs() <= source.width_or_scale * 0.5
    } else {
        false
    }
}

/// `pl04.cpp/pl08.cpp: CheckFocusAreaCharacter4/8`: two-circle capsule
/// offset by `offset_scale * radius` perpendicular to the source angle.
pub(crate) fn offset_capsule_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
    offset_scale: f32,
) -> bool {
    let other_delta = other - player.position;
    let radius = source.radius;
    let angle = wrap_add(source.angle, FRAC_PI_2);
    let offset = polar_xy(angle, radius * offset_scale);
    let center = if other_delta.x * offset.x + other_delta.y * offset.y > 0.0 {
        player.position - offset
    } else {
        player.position + offset
    };
    let center_delta = center - other;
    center_delta.x * center_delta.x + center_delta.y * center_delta.y < radius * radius
}

/// `pl06.cpp: CheckFocusAreaCharacter6`: horizontal strip.
pub(crate) fn x_strip_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    delta.x * delta.x < source.radius * source.radius
}

/// `pl07.cpp: CheckFocusAreaCharacter7`: circle shifted down by 1.5 radii.
pub(crate) fn shifted_circle_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    let y = delta.y - source.radius * 1.5;
    delta.x * delta.x + y * y < source.radius * source.radius
}

/// `pl09.cpp: CheckFocusAreaCharacter9`: six-lobed ring.
pub(crate) fn ring_lobes_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    let radius = source.radius;
    let distance_squared = delta.x * delta.x + delta.y * delta.y;
    if distance_squared < radius * radius {
        return true;
    }
    if distance_squared > (radius + 24.0) * (radius + 24.0) {
        return false;
    }
    let mut angle = source.angle;
    for index in 0..6 {
        let point = polar_xy(angle, radius + 24.0) + player.position - other;
        if point.x * point.x + point.y * point.y < 576.0 {
            return true;
        }
        if index < 5 {
            angle = wrap_add(source.angle, (index + 1) as f32 * FRAC_PI_3);
        }
    }
    false
}

/// `pl11.cpp: CheckFocusAreaCharacter11`: pentagon with inner pentagram.
pub(crate) fn pentagon_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let other_delta = other - player.position;
    let radius = source.radius;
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

/// `pl14.cpp: CheckFocusAreaCharacter14`: vertical strip.
pub(crate) fn y_strip_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    delta.y * delta.y < source.radius * source.radius
}

/// `pl15.cpp: CheckFocusAreaCharacter15`: cross of two strips.
pub(crate) fn cross_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    let delta = player.position - other;
    delta.x * delta.x < source.radius * source.radius
        || delta.y * delta.y < source.radius * source.radius
}

/// `PlayerEnemyCallback30408Default`: shared focused-enemy drift and timer.
pub(crate) fn default_enemy_callback(
    enemy: &mut PlayerEnemyCallbackState,
    rng: &mut Rng,
    framerate_multiplier: f32,
) {
    enemy.value_2d98 = rng.f32_signed_in_range(0.1);
    let value = if enemy.special_attack_timer.current > 120 {
        -1.0
    } else {
        enemy.special_attack_timer.current as f32 * -0.008_333_334
    };
    enemy.value_2d9c = value;
    enemy.value_2da0 = 0;
    enemy.special_attack_timer.tick(framerate_multiplier);
}
