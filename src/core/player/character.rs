//! Shared per-character descriptor used by the `pl00`..`pl15` modules.
//!
//! Each character module owns its row of the native player tables
//! (`g_PlayerFocusEffectIds`, tables `0x303F0`..`0x30400`).

/// Per-character player parameters indexed by `character_id` (0..=15).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterProfile {
    pub id: u8,
    pub focus_effect_id: i32,
    pub table_303f0: i32,
    pub table_303f4: i32,
    pub table_303f8: i32,
    pub table_303fc: i32,
    pub table_30400: i32,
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
