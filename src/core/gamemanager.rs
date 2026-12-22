//! `GameManager` runtime state: dual-side gameplay records, coordinate
//! bounds, opponent selection tables and the title handoff snapshot.
//!
//! Field names follow the reconstructed `GameManager.hpp`/
//! `GameManagerSideState.hpp` ownership without mirroring the native byte
//! layout. The title selection flow carries a [`GameManagerState`] into
//! [`crate::core::gamemanager::gameplay::Gameplay`], which owns the live stage runtime.

use crate::core::unsorted::rng::Rng;
use crate::formats::score::ScoreData;

/// Native `GameSideRuntime` 0xA0-byte score/phase buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameSideRuntime {
    pub value00: f32,
    pub value04: u32,
    pub score: i32,
    pub value0c: u32,
    pub phase: i32,
    pub value14: u8,
    pub result_transition: f32,
}

/// One gameplay side (0x38-byte native `GameManagerSide`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameManagerSide {
    pub character_id: i32,
    pub previous_character_id: i32,
    pub selector: i32,
    pub selected_parameter: i32,
    pub aux_path_index: i32,
    pub flags: u32,
    pub runtime: GameSideRuntime,
}

impl GameManagerSide {
    /// `GameManagerSide::AddScore`: add two's-complement `score / 10` to the
    /// side runtime score word.
    pub fn add_score(&mut self, score: i32) {
        let quotient = (score / 10) as u32;
        self.runtime.score = (self.runtime.score as u32).wrapping_add(quotient) as i32;
    }
}

/// One 0x10-byte opponent selection table row (`OpponentSelectionEntry`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpponentSelectionEntry {
    pub key00: i16,
    pub value_f4_02: i16,
    pub character04: i16,
    pub field06: i16,
    pub field08: i16,
    pub field0a: i16,
    pub field0c: i16,
    pub weight0e: i16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameManagerState {
    pub sides: [GameManagerSide; 2],
    // Title/GameManager flag bits (+0x134); bits 1/3/8 drive title/demo flow.
    pub flags: u32,
    // GameMode: 0 Story, 1 Extra, 2 Match.
    pub game_mode: i32,
    pub transition_bits: u32,
    // Match submode: 0 story-vs-CPU, 1 P1-vs-P2, 2 P1-vs-CPU, 3 CPU-vs-CPU, 4 Extra.
    pub replay_mode: i32,
    pub difficulty: i32,
    pub stage_number: i32,
    pub selected_stage: i32,
    pub side0_life_setting: i32,
    pub side1_life_setting: i32,
    pub reset_flag: u8,
    pub selected_replay_path: String,
    pub value_f4: i32,
    pub value_f8: i32,
    pub runtime_values: [i32; 4],
    pub selected_entry: OpponentSelectionEntry,
    pub rank_elapsed_frames: u32,
    pub rank_level: i32,
    pub rank_tier: i32,
    pub rank_min: i32,
    pub value_bc: i32,
    pub rank_tier_frames: u32,
    pub rank_step_interval: u32,
    pub rank_max: i32,
    pub ex_gauge_bonus: i32,
    pub active_frames: i32,
    pub used_characters: [u8; 16],
    pub speed: f32,
    pub instruction_mask: u32,
    pub gameplay_setup_state: i32,
    pub gameplay_setup_wait_frames: i32,
    pub playtime_frames: i32,
    pub replay_pause_recorded: i32,
    pub in_game_menu: u8,
    pub menu_state_97c8_active: u8,
    pub menu_state_a7a8_active: u8,
    pub demo_frame_count: i32,
    pub mode_byte: u8,
    pub seed: u16,
    pub seed_copy: u16,
    pub stage_frame_count: i32,
    pub coordinate_offset_x: f32,
    pub coordinate_offset_y: f32,
    pub playfield_width: f32,
    pub playfield_height: f32,
    pub playfield_min_x: f32,
    pub playfield_min_y: f32,
    pub playfield_clamp_width: f32,
    pub playfield_clamp_height: f32,
    pub last_spawn_lane: i32,
    pub value_380: i32,
}

impl GameManagerState {
    /// `GameManagerResetView::InitializeCoordinateBounds`.
    pub fn initialize_coordinate_bounds(&mut self) {
        self.coordinate_offset_x = -144.0;
        self.coordinate_offset_y = 0.0;
        self.playfield_width = 288.0;
        self.playfield_height = 448.0;
        self.playfield_min_x = -136.0;
        self.playfield_min_y = 16.0;
        self.playfield_clamp_width = 272.0;
        self.playfield_clamp_height = 416.0;
    }

    /// `GameManagerResetView::ResetForSupervisorAdded`: zero the manager,
    /// restore coordinate bounds and default life settings.
    pub fn reset_for_supervisor_added(&mut self) {
        *self = Self::default();
        self.initialize_coordinate_bounds();
        self.reset_flag = 0;
        self.side0_life_setting = 10;
        self.side1_life_setting = 10;
    }

    /// `GameManager::TransformPopupX` (global render origin passed in).
    pub fn transform_popup_x(&self, origin_x: u32, value: f32) -> f32 {
        origin_x as f32 + value - self.coordinate_offset_x
    }

    /// `GameManager::TransformPopupY`.
    pub fn transform_popup_y(&self, origin_y: u32, value: f32) -> f32 {
        origin_y as f32 + value - self.coordinate_offset_y
    }

    /// `GameManager::InverseTransformPopupX`.
    pub fn inverse_transform_popup_x(&self, origin_x: u32, value: f32) -> f32 {
        value - origin_x as f32 + self.coordinate_offset_x
    }

    /// `GameManager::InverseTransformPopupY`.
    pub fn inverse_transform_popup_y(&self, origin_y: u32, value: f32) -> f32 {
        value - origin_y as f32 + self.coordinate_offset_y
    }

    /// `GameManager::IsWithinPlayfield` (hard-coded 288x448 field bounds).
    pub fn is_within_playfield(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if width / 2.0 + x < -144.0 {
            return false;
        }
        if 144.0 < x - width / 2.0 {
            return false;
        }
        if height / 2.0 + y < 0.0 {
            return false;
        }
        if 448.0 < y - height / 2.0 {
            return false;
        }
        true
    }

    pub fn is_game_mode0(&self) -> bool {
        self.game_mode == 0
    }

    pub fn is_game_mode1(&self) -> bool {
        self.game_mode == 1
    }

    pub fn is_game_mode2(&self) -> bool {
        self.game_mode == 2
    }

    /// `GameManagerSetupLayout::AdvanceTimedState`: award the timed gauge
    /// extension below 7.0 (returns true when SOUND_EXTEND plays), advance the
    /// phase counter and pin story/extra phases at 99999.
    pub fn advance_timed_state(&mut self) -> bool {
        let mut play_extend = false;
        let state = &mut self.sides[0].runtime;
        if state.value00 < 7.0 {
            state.value00 += 1.0;
            play_extend = true;
        }
        state.phase = (state.phase as u32).wrapping_add(1) as i32;
        if self.game_mode == 1 {
            if state.phase >= 8 {
                state.phase = 99999;
            }
        } else if state.phase >= 5 {
            state.phase = 99999;
        }
        play_extend
    }

    /// `GameManager_CutChain`: clamp final side scores to 999,999,999 and
    /// publish them to the interpolated score word, restoring game speed.
    pub fn cut_chain(&mut self) {
        for side in &mut self.sides {
            if side.runtime.score >= 1_000_000_000 {
                side.runtime.score = 999_999_999;
            }
            side.runtime.value04 = side.runtime.score as u32;
        }
        self.speed = 1.0;
    }

    /// `GameManagerSetupLayout::CleanupGameplayState` rank/state tail.
    pub fn cleanup_rank_state(&mut self) {
        if self.game_mode == 2 {
            self.rank_level =
                (self.rank_level as u32).wrapping_sub(8) as i32;
            if self.rank_level < self.rank_min {
                self.rank_level = self.rank_min;
            }
        } else {
            let stage_value = self.rank_min;
            match self.difficulty {
                0 => {
                    self.rank_level = self.stage_number / 3 + 1;
                    self.rank_max = self.stage_number / 2 + 6;
                    self.rank_step_interval = 600u32
                        .wrapping_mul((stage_value as u32).wrapping_add(3));
                }
                1 => {
                    self.rank_level =
                        (self.stage_number as u32).wrapping_add(1) as i32;
                    self.rank_max =
                        (self.stage_number as u32).wrapping_add(10) as i32;
                    self.rank_step_interval = 600u32
                        .wrapping_mul((stage_value as u32).wrapping_add(2));
                }
                2 => {
                    self.rank_level =
                        (self.stage_number as u32).wrapping_add(3) as i32;
                    self.rank_max = self.stage_number / 2 + 15;
                    self.rank_step_interval = 600u32
                        .wrapping_mul(stage_value as u32)
                        .wrapping_add(900);
                }
                3 => {
                    self.rank_level =
                        (self.stage_number as u32).wrapping_add(6) as i32;
                    self.rank_max = self.stage_number / 2 + 17;
                    self.rank_step_interval = 600u32
                        .wrapping_mul(stage_value as u32)
                        .wrapping_add(900);
                }
                4 => {
                    self.rank_level = 18;
                    self.rank_max = 22;
                    self.rank_step_interval = 600u32
                        .wrapping_mul((stage_value as u32).wrapping_add(1));
                }
                _ => {}
            }
            self.rank_level = (self.rank_level as u32)
                .wrapping_sub(
                    (2i32.wrapping_mul(stage_value)) as u32,
                ) as i32;
            if self.rank_level < 1 {
                self.rank_level = 1;
            }
        }
        self.rank_elapsed_frames = 0;
        self.stage_frame_count = 0;
        self.ex_gauge_bonus = (self.ex_gauge_bonus as u32)
            .wrapping_sub(1000) as i32;
        if self.ex_gauge_bonus < 0 {
            self.ex_gauge_bonus = 0;
        }
    }

    pub fn is_replay_neutral(&self) -> bool {
        ((self.flags >> 3) & 1) != 0
    }

    pub fn has_flag_bit0(&self) -> bool {
        self.flags & 1 != 0
    }

    /// `SupervisorAudioGameManagerView::HasFlagBit1`: bit 1 of the
    /// GameManager flags word.
    pub fn has_flag_bit1(&self) -> bool {
        (self.flags >> 1) & 1 != 0
    }

    /// `GameManagerSetupLayout::OnDraw`: promote the live pause flag to state
    /// 2, then report whether the draw chain should continue.
    pub fn setup_on_draw(&mut self, supervisor_state: i32) -> bool {
        if self.in_game_menu != 0 {
            self.in_game_menu = 2;
        }
        supervisor_state == 2
            && self.flags & 0x60 != 0x20
            && self.gameplay_setup_state == 0
    }

    /// `GameManagerSetupLayout::DeletedCallback` state publication side:
    /// remember previous character selections/stage, clear the active chain
    /// flag and reset the stage frame counter.
    pub fn finalize_deleted(&mut self) {
        for side in &mut self.sides {
            side.previous_character_id = side.character_id;
        }
        self.value_f8 = self.value_f4;
        self.flags &= !4;
        self.stage_frame_count = 0;
    }

    /// `GameManagerValueCCView::SubtractSaturating` on `exGaugeBonus`.
    pub fn subtract_saturating_ex_gauge_bonus(&mut self, amount: i32) {
        self.ex_gauge_bonus =
            (self.ex_gauge_bonus as u32).wrapping_sub(amount as u32) as i32;
        if self.ex_gauge_bonus < 0 {
            self.ex_gauge_bonus = 0;
        }
    }

    /// `GameManager::SelectOpponentConfiguration`: choose the opponent entry,
    /// parameter variant, update character usage/statistics and mode values.
    pub fn select_opponent_configuration(
        &mut self,
        rng: &mut Rng,
        score: &mut ScoreData,
        network_active: bool,
    ) {
        if self.is_game_mode0() || self.is_game_mode1() {
            let entries = usize::try_from(self.sides[0].character_id)
                .ok()
                .and_then(|index| OPPONENT_LISTS.get(index).copied())
                .unwrap_or(OPPONENT_LISTS[0]);
            let mut candidates: Vec<OpponentSelectionEntry> = Vec::new();
            let mut total_weight: i32 = 0;
            let target_key = self.stage_number;
            for entry in entries {
                if entry.key00 < 0 {
                    break;
                }
                if i32::from(entry.key00) == target_key {
                    total_weight = total_weight.wrapping_add(i32::from(entry.weight0e));
                    candidates.push(*entry);
                }
            }

            let mut roll = rng.u32_mod(total_weight as u32) as u16;
            let mut selected_index = 0usize;
            if !candidates.is_empty() {
                loop {
                    let candidate = candidates[selected_index];
                    let weight = candidate.weight0e as u16;
                    let used = usize::try_from(candidate.character04)
                        .ok()
                        .and_then(|index| self.used_characters.get(index))
                        .copied()
                        .unwrap_or(0);
                    if roll.cast_signed() < weight.cast_signed() && used == 0 {
                        break;
                    }
                    roll = roll.wrapping_sub(weight);
                    selected_index += 1;
                    if selected_index >= candidates.len() {
                        break;
                    }
                }
            }

            if selected_index >= candidates.len() {
                selected_index = 0;
                let first_used = candidates
                    .first()
                    .and_then(|candidate| {
                        usize::try_from(candidate.character04)
                            .ok()
                            .and_then(|index| self.used_characters.get(index))
                            .copied()
                    })
                    .unwrap_or(0);
                if first_used != 0 {
                    loop {
                        selected_index += 1;
                        let Some(candidate) = candidates.get(selected_index) else {
                            break;
                        };
                        let used = usize::try_from(candidate.character04)
                            .ok()
                            .and_then(|index| self.used_characters.get(index))
                            .copied()
                            .unwrap_or(0);
                        if used == 0 {
                            break;
                        }
                    }
                    if selected_index >= candidates.len() {
                        selected_index = 0;
                    }
                }
            }

            let selected = candidates
                .get(selected_index)
                .copied()
                .or_else(|| entries.first().copied())
                .unwrap_or_default();
            self.value_f4 = i32::from(selected.value_f4_02);
            self.sides[1].character_id = i32::from(selected.character04);
            score
                .play_stats
                .increment_character_stat5(i32::from(selected.character04));
            if let Ok(index) = usize::try_from(self.sides[1].character_id)
                && let Some(slot) = self.used_characters.get_mut(index)
            {
                *slot = 1;
            }
            self.selected_entry = selected;

            let state = &self.sides[0].runtime;
            let variant_branch = state.value14 != 0
                || state.value00.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater);
            let index = self.stage_number.wrapping_add(9i32.wrapping_mul(self.difficulty));
            let table_index = if variant_branch {
                let mut variant = self.runtime_values[0];
                if variant > 3 {
                    variant = 3;
                }
                5i32
                    .wrapping_mul(index)
                    .wrapping_add(1)
                    .wrapping_add(variant)
            } else {
                5i32.wrapping_mul(index)
            };
            let parameter = usize::try_from(table_index)
                .ok()
                .and_then(|index| OPPONENT_PARAMETER_TABLE.get(index))
                .copied()
                .unwrap_or(0);
            self.sides[1].selected_parameter = parameter;
            return;
        }

        let selector = self.selected_stage;
        self.stage_number = 9;
        let mut selected;
        if selector == -1 {
            let random_side = usize::try_from(rng.u32_mod(2)).unwrap_or(0);
            let wanted = self.sides.get(random_side).map_or(0, |side| side.character_id);
            selected = scan_opponent_entry(wanted);
        } else if selector == -2 {
            let mut available_count = 0u32;
            let unlocked_row = &score.play_stats.character_unlocked[0];
            for count_character in (0..=13).step_by(2) {
                for offset in 0..2 {
                    let character = count_character + offset;
                    let unlocked = usize::try_from(character)
                        .ok()
                        .and_then(|index| unlocked_row.get(index))
                        .copied()
                        .unwrap_or(0)
                        != 0;
                    if unlocked || network_active {
                        available_count += 1;
                    }
                }
            }

            let selected_visible = rng.u32_mod(available_count) as i32;
            let mut visible_index = 0i32;
            let mut character = 0i32;
            'search: loop {
                for offset in 0..4 {
                    let candidate_character = character + offset;
                    let unlocked = usize::try_from(candidate_character)
                        .ok()
                        .and_then(|index| unlocked_row.get(index))
                        .copied()
                        .unwrap_or(0)
                        != 0;
                    if unlocked || network_active {
                        if visible_index == selected_visible {
                            character = candidate_character;
                            break 'search;
                        }
                        visible_index += 1;
                    }
                }
                character += 4;
                if character >= 16 {
                    break;
                }
            }
            selected = scan_opponent_entry(character);
        } else {
            selected = scan_opponent_entry(selector);
        }
        if selected.key00 < 0 {
            selected = OPPONENT_ENTRIES[0];
        }

        let mode_value = usize::try_from(self.difficulty)
            .ok()
            .and_then(|index| OPPONENT_MODE_VALUES.get(index))
            .copied()
            .unwrap_or(0);
        self.sides[0].selected_parameter = mode_value;
        self.sides[1].selected_parameter = mode_value;
        self.value_f4 = i32::from(selected.value_f4_02);
        self.selected_entry = selected;
    }
}

fn scan_opponent_entry(target: i32) -> OpponentSelectionEntry {
    for entry in OPPONENT_ENTRIES {
        if entry.key00 < 0 {
            return entry;
        }
        if i32::from(entry.character04) == target {
            return entry;
        }
    }
    OPPONENT_ENTRIES.last().copied().unwrap_or_default()
}

const OPPONENT_ENTRIES: [OpponentSelectionEntry; 17] = [
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: 0, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: 1, field06: 200, field08: 0, field0a: 0, field0c: 3, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 1, character04: 2, field06: 200, field08: 0, field0a: 0, field0c: 4, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 2, character04: 3, field06: 200, field08: 0, field0a: 0, field0c: 5, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 3, character04: 4, field06: 200, field08: 0, field0a: 0, field0c: 6, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 4, character04: 5, field06: 200, field08: 0, field0a: 0, field0c: 7, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 5, character04: 6, field06: 200, field08: 0, field0a: 0, field0c: 8, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 6, character04: 7, field06: 200, field08: 0, field0a: 0, field0c: 9, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: 8, field06: 200, field08: 0, field0a: 0, field0c: 10, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 13, character04: 9, field06: 200, field08: 0, field0a: 0, field0c: 11, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 9, character04: 10, field06: 200, field08: 0, field0a: 0, field0c: 12, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 14, character04: 11, field06: 200, field08: 0, field0a: 0, field0c: 13, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 11, character04: 12, field06: 200, field08: 0, field0a: 0, field0c: 14, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 15, character04: 13, field06: 200, field08: 0, field0a: 0, field0c: 15, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 5, character04: 14, field06: 200, field08: 0, field0a: 0, field0c: 8, weight0e: 86 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 5, character04: 15, field06: 200, field08: 0, field0a: 0, field0c: 8, weight0e: 86 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_00: [OpponentSelectionEntry; 21] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 32 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 1, field06: 13, field08: 14, field0a: 15, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 1, character04: 2, field06: 23, field08: 24, field0a: 25, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_01: [OpponentSelectionEntry; 24] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 32 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 32 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 32 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 1, character04: 2, field06: 23, field08: 24, field0a: 25, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 0, field06: 3, field08: 4, field0a: 5, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_02: [OpponentSelectionEntry; 23] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 256 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 10, character04: 11, field06: 110, field08: 111, field0a: 112, field0c: 13, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_03: [OpponentSelectionEntry; 24] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 48 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 48 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 48 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 48 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 24 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 24 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_04: [OpponentSelectionEntry; 21] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 32 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 10, character04: 11, field06: 110, field08: 111, field0a: 112, field0c: 13, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_05: [OpponentSelectionEntry; 25] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 96 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 4, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 4, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 4, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 256 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 8, character04: 9, field06: 90, field08: 91, field0a: 92, field0c: 11, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_06: [OpponentSelectionEntry; 20] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 5, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 8, character04: 9, field06: 90, field08: 91, field0a: 92, field0c: 11, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_07: [OpponentSelectionEntry; 21] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 64 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 6, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 6, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 6, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 6, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 6, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 6, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 0, field06: 3, field08: 4, field0a: 5, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 10, character04: 11, field06: 110, field08: 111, field0a: 112, field0c: 13, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 8, character04: 9, field06: 90, field08: 91, field0a: 92, field0c: 11, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_08: [OpponentSelectionEntry; 19] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 48 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 48 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 7, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 10, character04: 11, field06: 110, field08: 111, field0a: 112, field0c: 13, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_09: [OpponentSelectionEntry; 24] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 48 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 48 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 48 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 1, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_10: [OpponentSelectionEntry; 24] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 96 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 0, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 10, character04: 11, field06: 110, field08: 111, field0a: 112, field0c: 13, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_11: [OpponentSelectionEntry; 20] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 14, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 2, weight0e: 96 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 14, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 14, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 14, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 2, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 14, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 14, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 14, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 14, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 14, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 14, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 14, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 2, weight0e: 96 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 14, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 14, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 14, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 14, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 2, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 8, character04: 9, field06: 90, field08: 91, field0a: 92, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_12: [OpponentSelectionEntry; 20] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 8, character04: 9, field06: 90, field08: 91, field0a: 92, field0c: 11, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 13, field06: 130, field08: 131, field0a: 132, field0c: 15, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LIST_13: [OpponentSelectionEntry; 21] = [
    OpponentSelectionEntry { key00: 0, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 0, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 4, character04: 5, field06: 50, field08: 51, field0a: 52, field0c: 7, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 6, character04: 7, field06: 70, field08: 71, field0a: 72, field0c: 9, weight0e: 128 },
    OpponentSelectionEntry { key00: 1, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 5, character04: 6, field06: 60, field08: 61, field0a: 62, field0c: 8, weight0e: 128 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 2, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 3, value_f4_02: 7, character04: 8, field06: 80, field08: 81, field0a: 82, field0c: 10, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 1, character04: 2, field06: 20, field08: 21, field0a: 22, field0c: 4, weight0e: 128 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 3, character04: 4, field06: 40, field08: 41, field0a: 42, field0c: 6, weight0e: 64 },
    OpponentSelectionEntry { key00: 4, value_f4_02: 2, character04: 3, field06: 30, field08: 31, field0a: 32, field0c: 5, weight0e: 96 },
    OpponentSelectionEntry { key00: 5, value_f4_02: 0, character04: 1, field06: 10, field08: 11, field0a: 12, field0c: 3, weight0e: 128 },
    OpponentSelectionEntry { key00: 6, value_f4_02: 9, character04: 10, field06: 100, field08: 101, field0a: 102, field0c: 12, weight0e: 256 },
    OpponentSelectionEntry { key00: 7, value_f4_02: 11, character04: 12, field06: 120, field08: 121, field0a: 122, field0c: 14, weight0e: 256 },
    OpponentSelectionEntry { key00: 8, value_f4_02: 12, character04: 0, field06: 0, field08: 1, field0a: 2, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: 9, value_f4_02: 0, character04: -1, field06: 200, field08: 0, field0a: 0, field0c: 2, weight0e: 256 },
    OpponentSelectionEntry { key00: -1, value_f4_02: -1, character04: -1, field06: -1, field08: 0, field0a: 0, field0c: 0, weight0e: 0 },
];

const OPPONENT_LISTS: [&[OpponentSelectionEntry]; 14] = [

    &OPPONENT_LIST_00,

    &OPPONENT_LIST_01,

    &OPPONENT_LIST_02,

    &OPPONENT_LIST_03,

    &OPPONENT_LIST_04,

    &OPPONENT_LIST_05,

    &OPPONENT_LIST_06,

    &OPPONENT_LIST_07,

    &OPPONENT_LIST_08,

    &OPPONENT_LIST_09,

    &OPPONENT_LIST_10,

    &OPPONENT_LIST_11,

    &OPPONENT_LIST_12,

    &OPPONENT_LIST_13,

];

/// `g_OpponentParameterTable[index]` shared by setup, transitions and tests.
pub fn opponent_parameter_at(index: i32) -> i32 {
    usize::try_from(index)
        .ok()
        .and_then(|index| OPPONENT_PARAMETER_TABLE.get(index))
        .copied()
        .unwrap_or(0)
}

const OPPONENT_PARAMETER_TABLE: [i32; 225] = [
    5, 4, 3, 2, 1,
    5, 4, 3, 2, 1,
    5, 4, 3, 2, 1,
    8, 8, 4, 2, 1,
    10, 10, 5, 3, 1,
    22, 12, 6, 3, 1,
    26, 14, 7, 4, 1,
    40, 16, 8, 4, 1,
    55, 30, 9, 5, 1,
    5, 4, 3, 2, 1,
    5, 4, 3, 2, 1,
    5, 4, 3, 2, 1,
    10, 10, 12, 9, 7,
    12, 18, 15, 11, 9,
    38, 20, 18, 15, 10,
    45, 32, 25, 20, 15,
    50, 32, 25, 20, 15,
    60, 59, 45, 40, 30,
    8, 5, 3, 2, 1,
    8, 5, 3, 2, 1,
    8, 5, 3, 2, 1,
    10, 10, 12, 9, 7,
    12, 18, 15, 11, 9,
    45, 20, 18, 15, 10,
    50, 32, 25, 20, 15,
    50, 32, 25, 20, 15,
    60, 59, 45, 40, 30,
    12, 8, 3, 2, 1,
    12, 8, 3, 2, 1,
    12, 8, 3, 2, 1,
    15, 10, 12, 9, 7,
    18, 18, 15, 11, 9,
    45, 20, 18, 15, 10,
    50, 32, 25, 20, 15,
    50, 32, 25, 20, 15,
    60, 59, 45, 40, 30,
    61, 61, 61, 61, 61,
    62, 62, 61, 61, 61,
    63, 63, 61, 61, 61,
    64, 64, 61, 61, 61,
    65, 65, 61, 61, 61,
    66, 65, 61, 61, 61,
    67, 65, 64, 61, 61,
    68, 66, 64, 61, 61,
    70, 69, 68, 67, 65,
];

const OPPONENT_MODE_VALUES: [i32; 80] = [
    10, 30, 50, 60, 0, 15266047, 15788287, 16771312,
    16771312, 15266047, 15788287, 16771312, 16771312, 15266047, 15788287, 16771312,
    16771312, 15266047, 15788287, 16771312, 16771312, 15266047, 15788287, 16771312,
    16771312, 15266047, 15788287, 16771312, 16771312, 15266047, 15788287, 16771312,
    16771312, 15266047, 15788287, 16771312, 16771312, 15266047, 15788287, 16771312,
    16771312, 15266047, 15788287, 16771312, 16771312, 15266047, 15788287, 16771312,
    16771312, 15266047, 15788287, 16771312, 16771312, 1, 2, 0,
    3, 4, 0, 5, 6, 0, 7, 8,
    0, 7, 9, 0, 10, 11, 0, 12,
    13, 15, 12, 14, 15, 16, 17, 0,
];


#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::formats::score::ScoreData;

    #[test]
    fn reset_coordinates_modes_and_playfield_bounds() {
        let mut gm = GameManagerState::default();
        gm.reset_for_supervisor_added();
        assert_eq!(gm.coordinate_offset_x, -144.0);
        assert_eq!(gm.playfield_width, 288.0);
        assert_eq!(gm.playfield_height, 448.0);
        assert_eq!(gm.playfield_min_x, -136.0);
        assert_eq!(gm.playfield_clamp_height, 416.0);
        assert_eq!((gm.side0_life_setting, gm.side1_life_setting), (10, 10));
        assert_eq!(gm.transform_popup_x(100, 20.0), 264.0);
        assert_eq!(gm.inverse_transform_popup_x(100, 264.0), 20.0);
        assert_eq!(gm.transform_popup_y(50, 20.0), 70.0);
        assert_eq!(gm.inverse_transform_popup_y(50, 70.0), 20.0);

        assert!(gm.is_within_playfield(-140.0, 0.0, 8.0, 8.0));
        assert!(!gm.is_within_playfield(-150.0, 0.0, 8.0, 8.0));
        assert!(!gm.is_within_playfield(150.0, 0.0, 8.0, 8.0));
        assert!(!gm.is_within_playfield(0.0, -5.0, 8.0, 8.0));
        assert!(!gm.is_within_playfield(0.0, 453.0, 8.0, 8.0));

        gm.game_mode = 1;
        assert!(!gm.is_game_mode0());
        assert!(gm.is_game_mode1());
        assert!(!gm.is_game_mode2());
        gm.flags = 0x08;
        assert!(gm.is_replay_neutral());
        assert!(!gm.has_flag_bit0());
        gm.flags = 0x09;
        assert!(gm.has_flag_bit0());
    }

    #[test]
    fn side_score_and_saturating_gauge_wrap_like_native() {
        let mut side = GameManagerSide::default();
        side.add_score(123);
        assert_eq!(side.runtime.score, 12);
        side.add_score(-23);
        assert_eq!(side.runtime.score, 10);
        side.runtime.score = i32::MAX;
        side.add_score(100);
        assert_eq!(side.runtime.score, i32::MIN.wrapping_add(9));

        let mut gm = GameManagerState::default();
        gm.ex_gauge_bonus = 10;
        gm.subtract_saturating_ex_gauge_bonus(4);
        assert_eq!(gm.ex_gauge_bonus, 6);
        gm.subtract_saturating_ex_gauge_bonus(20);
        assert_eq!(gm.ex_gauge_bonus, 0);
        gm.ex_gauge_bonus = -5;
        gm.subtract_saturating_ex_gauge_bonus(-7);
        assert_eq!(gm.ex_gauge_bonus, 2);
    }

    #[test]
    fn play_stats_helpers_cap_and_unlock() {
        let mut score = ScoreData::default();
        score.play_stats.increment_character_stat(3, 2);
        assert_eq!(score.play_stats.character_stats[3][2], 1);
        score.play_stats.character_stats[3][2] = 999_999;
        score.play_stats.increment_character_stat(3, 2);
        assert_eq!(score.play_stats.character_stats[3][2], 999_999);
        score.play_stats.increment_character_stat5(4);
        assert_eq!(score.play_stats.get_character_stat5(4), 1);
        assert!(score.play_stats.has_any_primary_character_stat(3));
        score.play_stats.set_character_unlocked0(9);
        score.play_stats.set_character_unlocked1(9);
        score.play_stats.set_character_unlocked2(9);
        assert_eq!(score.play_stats.character_unlocked[0][9], 1);
        assert_eq!(score.play_stats.character_unlocked[1][9], 1);
        assert_eq!(score.play_stats.character_unlocked[2][9], 1);
        score.play_stats.increment_character_stat(-1, 0);
        assert!(!score.play_stats.has_any_primary_character_stat(-1));
    }

    #[test]
    fn story_opponent_selection_weights_usage_and_variant_parameter() {
        let mut gm = GameManagerState::default();
        gm.game_mode = 0;
        gm.difficulty = 0;
        gm.stage_number = 0;
        gm.sides[0].character_id = 0;
        let mut score = ScoreData::default();
        let mut rng = Rng::new(1);
        // seed 1 -> roll 119 < weight 128 of the first candidate entry (char 5)
        gm.select_opponent_configuration(&mut rng, &mut score, false);
        assert_eq!(gm.sides[1].character_id, 5);
        assert_eq!(gm.value_f4, 4);
        assert_eq!(gm.selected_entry.character04, 5);
        assert_eq!(gm.selected_entry.field06, 50);
        assert_eq!(gm.used_characters[5], 1);
        assert_eq!(score.play_stats.character_stats[5][5], 1);
        // default side0 runtime has value00 = 0, taking variant branch table[1]
        assert_eq!(gm.sides[1].selected_parameter, 4);
        assert_eq!(gm.stage_number, 0);

        // seed 2 -> roll 199, subtract 128 => selects second candidate (char 7)
        let mut gm2 = GameManagerState::default();
        gm2.game_mode = 0;
        gm2.stage_number = 0;
        gm2.sides[0].character_id = 0;
        gm2.runtime_values[0] = 9;
        gm2.sides[0].runtime.value00 = 1.0;
        let mut rng = Rng::new(2);
        gm2.select_opponent_configuration(&mut rng, &mut score, false);
        assert_eq!(gm2.sides[1].character_id, 7);
        assert_eq!(gm2.value_f4, 6);
        assert_eq!(gm2.sides[1].selected_parameter, 5);

        // Used candidate is skipped and roll wraps as signed short.
        let mut gm3 = GameManagerState::default();
        gm3.game_mode = 0;
        gm3.stage_number = 0;
        gm3.sides[0].character_id = 0;
        gm3.used_characters[5] = 1;
        gm3.sides[0].runtime.value00 = 1.0;
        gm3.runtime_values[0] = 2;
        let mut rng = Rng::new(1);
        gm3.select_opponent_configuration(&mut rng, &mut score, false);
        assert_eq!(gm3.sides[1].character_id, 7);
        assert_eq!(gm3.sides[1].selected_parameter, 5);
    }

    #[test]
    fn extra_and_match_opponent_selection_modes() {
        let mut score = ScoreData::default();
        let mut gm = GameManagerState::default();
        gm.game_mode = 1;
        gm.stage_number = 1;
        gm.difficulty = 1;
        gm.sides[0].character_id = 1;
        gm.sides[0].runtime.value00 = 1.0;
        let mut rng = Rng::new(42);
        gm.select_opponent_configuration(&mut rng, &mut score, false);
        assert!([5, 7].contains(&gm.sides[1].character_id));
        assert_eq!(gm.sides[1].selected_parameter, 5);

        // Match selector >= 0 maps directly to the character entry and mode values.
        let mut gm = GameManagerState::default();
        gm.game_mode = 2;
        gm.difficulty = 2;
        gm.selected_stage = 13;
        gm.select_opponent_configuration(&mut rng, &mut score, false);
        assert_eq!(gm.stage_number, 9);
        assert_eq!(gm.sides[0].selected_parameter, 50);
        assert_eq!(gm.sides[1].selected_parameter, 50);
        assert_eq!(gm.value_f4, 15);
        assert_eq!(gm.selected_entry.character04, 13);

        // Match selector -1 picks one of the two sides' characters by RNG.
        let mut gm = GameManagerState::default();
        gm.game_mode = 2;
        gm.difficulty = 0;
        gm.selected_stage = -1;
        gm.sides[0].character_id = 2;
        gm.sides[1].character_id = 3;
        let mut rng = Rng::new(1); // next_u32 % 2 == 1 -> side1 char 3
        gm.select_opponent_configuration(&mut rng, &mut score, false);
        assert_eq!(gm.selected_entry.character04, 3);
        assert_eq!(gm.value_f4, 2);
        assert_eq!(gm.sides[0].selected_parameter, 10);

        // Match selector -2 selects the visible unlocked character row.
        let mut gm = GameManagerState::default();
        gm.game_mode = 2;
        gm.difficulty = 4;
        gm.selected_stage = -2;
        score.play_stats.character_unlocked[0] = [0; 16];
        score.play_stats.character_unlocked[0][3] = 1;
        let mut rng = Rng::new(7);
        gm.select_opponent_configuration(&mut rng, &mut score, false);
        assert_eq!(gm.selected_entry.character04, 3);
        assert_eq!(gm.sides[0].selected_parameter, 0);
        assert_eq!(gm.value_f4, 2);

        // Network active exposes all rows including locked ones.
        let mut gm = GameManagerState::default();
        gm.game_mode = 2;
        gm.selected_stage = -2;
        score.play_stats.character_unlocked[0] = [0; 16];
        let mut rng = Rng::new(1);
        gm.select_opponent_configuration(&mut rng, &mut score, true);
        assert!(gm.selected_entry.character04 >= 0);
    }

    #[test]
    fn advance_timed_state_and_cut_chain_match_native_limits() {
        let mut gm = GameManagerState::default();
        gm.game_mode = 0;
        gm.sides[0].runtime.value00 = 5.0;
        gm.sides[0].runtime.phase = 0;
        assert!(gm.advance_timed_state());
        assert_eq!(gm.sides[0].runtime.value00, 6.0);
        assert_eq!(gm.sides[0].runtime.phase, 1);
        assert!(gm.advance_timed_state());
        assert_eq!(gm.sides[0].runtime.value00, 7.0);
        assert_eq!(gm.sides[0].runtime.phase, 2);
        // At 7.0 the extend sound no longer plays, but phase still advances
        // and pins once it reaches the story limit of 5.
        assert!(!gm.advance_timed_state());
        assert_eq!(gm.sides[0].runtime.phase, 3);
        for _ in 0..4 {
            gm.advance_timed_state();
        }
        assert_eq!(gm.sides[0].runtime.phase, 99999);

        // Extra mode pins at phase 8.
        gm.game_mode = 1;
        gm.sides[0].runtime.phase = 7;
        assert!(!gm.advance_timed_state());
        assert_eq!(gm.sides[0].runtime.phase, 99999);

        // CutChain clamps 1e9+ scores and publishes value04 for both sides.
        gm.sides[0].runtime.score = 1_234_567_890;
        gm.sides[0].runtime.value04 = 7;
        gm.sides[1].runtime.score = 42;
        gm.sides[1].runtime.value04 = 9;
        gm.speed = 0.25;
        gm.cut_chain();
        assert_eq!(gm.sides[0].runtime.score, 999_999_999);
        assert_eq!(gm.sides[0].runtime.value04, 999_999_999);
        assert_eq!(gm.sides[1].runtime.score, 42);
        assert_eq!(gm.sides[1].runtime.value04, 42);
        assert_eq!(gm.speed, 1.0);
    }

    #[test]
    fn setup_draw_flag1_and_deleted_state_match_native() {
        let mut gm = GameManagerState::default();
        assert!(!gm.has_flag_bit1());
        gm.flags = 2;
        assert!(gm.has_flag_bit1());
        gm.in_game_menu = 1;
        assert!(gm.setup_on_draw(2));
        assert_eq!(gm.in_game_menu, 2);
        assert!(!gm.setup_on_draw(1));
        gm.flags = 0x20;
        assert!(!gm.setup_on_draw(2));
        gm.flags = 0;
        gm.gameplay_setup_state = 1;
        assert!(!gm.setup_on_draw(2));
        gm.gameplay_setup_state = 0;
        assert!(gm.setup_on_draw(2));

        gm.sides[0].character_id = 4;
        gm.sides[1].character_id = 9;
        gm.sides[0].previous_character_id = 0;
        gm.sides[1].previous_character_id = 0;
        gm.value_f4 = 6;
        gm.value_f8 = 0;
        gm.flags = 4;
        gm.stage_frame_count = 17;
        gm.finalize_deleted();
        assert_eq!(gm.sides[0].previous_character_id, 4);
        assert_eq!(gm.sides[1].previous_character_id, 9);
        assert_eq!(gm.value_f8, 6);
        assert_eq!(gm.flags & 4, 0);
        assert_eq!(gm.stage_frame_count, 0);
    }
}

pub mod gameplay;
pub mod session;
