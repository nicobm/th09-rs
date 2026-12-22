//! Character 11 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 11,
    focus_effect_id: 31,
    table_303f0: 12,
    table_303f4: 10,
    table_303f8: 17,
    table_303fc: 40,
    table_30400: 25,
};

use crate::core::player::character::pentagon_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    pentagon_focus_area(player, other, source)
}
