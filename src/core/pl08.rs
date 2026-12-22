//! Character 8 per-character player tables and callback selection.

use crate::core::player::CharacterProfile;

pub const PROFILE: CharacterProfile = CharacterProfile {
    id: 8,
    focus_effect_id: 28,
    table_303f0: 15,
    table_303f4: 13,
    table_303f8: 20,
    table_303fc: 40,
    table_30400: 28,
};

use crate::core::player::character::offset_capsule_focus_area;
use crate::core::player::{PlayerRangeSource, PlayerState};
use crate::core::unsorted::types::Float3;

pub fn check_focus_area(
    player: &PlayerState,
    other: Float3,
    source: &PlayerRangeSource,
) -> bool {
    offset_capsule_focus_area(player, other, source, 0.866_025_4)
}
