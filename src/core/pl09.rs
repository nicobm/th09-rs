//! Character 9 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 9,
    focus_effect_id: 29,
    table_303f0: 15,
    table_303f4: 13,
    table_303f8: 20,
    table_303fc: 42,
    table_30400: 28,
};

use crate::core::player::character::ring_lobes_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    ring_lobes_focus_area(player, other, source)
}
