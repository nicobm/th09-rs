//! Character 15 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 15,
    focus_effect_id: 37,
    table_303f0: 9,
    table_303f4: 29,
    table_303f8: 14,
    table_303fc: 41,
    table_30400: 22,
};

use crate::core::player::character::cross_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    cross_focus_area(player, other, source)
}
