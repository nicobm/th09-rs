//! Player position predicate callbacks (`g_PlayerCallback30404`) and enemy
//! special-attack callbacks (`g_PlayerCallback30408`).

use super::PlayerState;
use crate::core::player::character::default_enemy_callback;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::Float3;
use crate::core::{pl00, pl01, pl02, pl04, pl06, pl07, pl08, pl09, pl11, pl14, pl15};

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

impl PlayerState {
    /// `PlayerPositionCallback*`: dispatch through the per-character
    /// `pl00`..`pl15` focus-area predicates.
    pub fn invoke_position_callback(&self, other: Float3, source: &PlayerRangeSource) -> bool {
        match self.callback30404 {
            1 => pl01::check_focus_area(self, other, source),
            2 | 10 => pl02::check_focus_area(self, other, source),
            4 => pl04::check_focus_area(self, other, source),
            6 => pl06::check_focus_area(self, other, source),
            7 => pl07::check_focus_area(self, other, source),
            8 => pl08::check_focus_area(self, other, source),
            9 => pl09::check_focus_area(self, other, source),
            11 => pl11::check_focus_area(self, other, source),
            14 => pl14::check_focus_area(self, other, source),
            15 => pl15::check_focus_area(self, other, source),
            _ => pl00::check_focus_area(self, other, source),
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
            2 => pl02::update_focused_enemy(enemy, rng, framerate_multiplier),
            4 => pl04::update_focused_enemy(enemy, rng, framerate_multiplier),
            _ => default_enemy_callback(enemy, rng, framerate_multiplier),
        }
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
