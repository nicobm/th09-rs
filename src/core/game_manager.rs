//! Minimal semantic `GameManager` state shared by the title selection flow
//! and the upcoming gameplay managers. Field names follow the reconstructed
//! `GameManager.hpp`/`GameManagerSideState.hpp` ownership without mirroring
//! the native byte layout.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameManagerSide {
    pub character_id: i32,
    pub previous_character_id: i32,
    pub selector: i32,
    pub selected_parameter: i32,
    pub aux_path_index: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameManagerState {
    pub sides: [GameManagerSide; 2],
    // Title/GameManager flag bits (+0x134); bits 1/3/8 drive title/demo flow.
    pub flags: u32,
    // GameMode: 0 Story, 1 Extra, 2 Match.
    pub game_mode: i32,
    // Match submode: 0 story-vs-CPU, 1 P1-vs-P2, 2 P1-vs-CPU, 3 CPU-vs-CPU, 4 Extra.
    pub replay_mode: i32,
    pub difficulty: i32,
    pub stage_number: i32,
    pub selected_stage: i32,
    pub side0_life_setting: i32,
    pub side1_life_setting: i32,
    pub reset_flag: u8,
    pub selected_replay_path: String,
}

