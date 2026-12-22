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
