//! Character 0 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 0,
    focus_effect_id: 10,
    table_303f0: 10,
    table_303f4: 29,
    table_303f8: 15,
    table_303fc: 42,
    table_30400: 23,
};

use crate::core::player::character::circular_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

/// `IsWithinCircularFocusArea`: characters 0, 3, 5, 12 and 13.
pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    circular_focus_area(player, other, source)
}
