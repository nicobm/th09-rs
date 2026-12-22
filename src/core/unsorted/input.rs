//! TH09 input words, keyboard/joystick mapping helpers and the three
//! `ReplayInputState` records shared by gameplay, menus, replay and network.

use crate::formats::cfg::GameConfig;

// Input word bits (same layout as th08 plus TH09's extra menu/control keys).
pub const SHOT: u16 = 1 << 0;
pub const BOMB: u16 = 1 << 1;
pub const FOCUS: u16 = 1 << 2;
pub const PAUSE: u16 = 1 << 3;
pub const UP: u16 = 1 << 4;
pub const DOWN: u16 = 1 << 5;
pub const LEFT: u16 = 1 << 6;
pub const RIGHT: u16 = 1 << 7;
pub const SKIP: u16 = 1 << 8;
pub const KEY_Q: u16 = 1 << 9;
pub const KEY_S: u16 = 1 << 10;
pub const KEY_HOME: u16 = 1 << 11;
pub const ENTER: u16 = 1 << 12;
pub const KEY_D: u16 = 1 << 13;
pub const RESET: u16 = 1 << 14;

pub const INPUT_STATE_COUNT: usize = 3;
pub const SHARED_INPUT_INDEX: usize = 2;

/// Default pad mapping: shoot, bomb, focus, menu, up, down, left, right, skip.
pub const DEFAULT_PAD_MAPPING: [i16; 9] = [0, 1, 2, 4, -1, -1, -1, -1, 3];

/// Default per-state button/VK/mapping table (27 words = three bindings).
pub const DEFAULT_KEY_CODES: [i16; 27] = [
    0, 1, 2, 4, -1, -1, -1, -1, 3,
    0x5A, 0x58, 0x10, 0x1B, 0x26, 0x28, 0x25, 0x27, 0x11,
    0x2C, 0x2D, 0x2A, 1, 0xC8, 0xD0, 0xCB, 0xCD, 0x1D,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadState {
    pub buttons: u32,
    /// Stick axes in -1000..=1000, y positive down.
    pub axis: [i32; 2],
}

impl PadState {
    pub fn button(&self, index: i16) -> bool {
        u32::try_from(index)
            .ok()
            .filter(|&i| i < 32)
            .is_some_and(|i| self.buttons >> i & 1 != 0)
    }

    pub fn first_button(&self) -> i16 {
        if self.buttons == 0 {
            -1
        } else {
            self.buttons.trailing_zeros() as i16
        }
    }
}

/// Map one raw pad poll through `GameConfig` thresholds and the per-state
/// mapping (shoot, bomb, focus, menu, up, down, left, right, skip).
pub fn joystick_bits(cfg: &GameConfig, pad: &PadState, mapping: &[i16; 9]) -> u16 {
    const BITS: [u16; 9] = [
        SHOT, BOMB, FOCUS, PAUSE, UP, DOWN, LEFT, RIGHT, SKIP,
    ];
    let mut out = 0u16;
    for (i, &idx) in mapping.iter().enumerate() {
        if pad.button(idx) {
            out |= BITS[i];
        }
    }
    let tx = i32::from(cfg.pad_x_axis);
    let ty = i32::from(cfg.pad_y_axis);
    let [x, y] = pad.axis;
    if x > tx {
        out |= RIGHT;
    } else if x < -tx {
        out |= LEFT;
    }
    if y > ty {
        out |= DOWN;
    } else if y < -ty {
        out |= UP;
    }
    out
}

/// One of the three 0x8E-byte input records.
///
/// The first word block (+0x00..+0x2A) is the live polled set used by menus,
/// title and the shared UI state; `auxiliary_2a` is the shot-to-focus counter
/// for `sideFocusMode == 1`. The second block (+0x2C..+0x58) is the replay /
/// gameplay history set consumed by `IsHeld` / `WasPressed` and recorded in
/// replays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayInputState {
    // +0x00 live set
    pub current_input: u16,
    pub word_02: u16,
    pub repeat_output: u16,
    pub word_06: u16,
    pub word_08: u16,
    pub held_frames_live: [u16; 16],
    pub auxiliary_2a: u16,
    // +0x2C history set
    pub history_current: u16,
    pub history_previous: u16,
    pub history_repeat: u16,
    pub history_pressed: u16,
    pub history_released: u16,
    pub unknown_36: u16,
    pub held_frames_history: [u16; 16],
    // +0x58 default mappings (three 9-short bindings).
    pub key_codes58: [i16; 27],
}

impl Default for ReplayInputState {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayInputState {
    pub const fn new() -> Self {
        Self {
            current_input: 0,
            word_02: 0,
            repeat_output: 0,
            word_06: 0,
            word_08: 0,
            held_frames_live: [0; 16],
            auxiliary_2a: 0,
            history_current: 0,
            history_previous: 0,
            history_repeat: 0,
            history_pressed: 0,
            history_released: 0,
            unknown_36: 0,
            held_frames_history: [0; 16],
            key_codes58: DEFAULT_KEY_CODES,
        }
    }

    /// One live poll (`ReadButtons`): previous/held/repeat/pressed/released.
    pub fn update_live(&mut self, buttons: u16) {
        self.word_02 = self.current_input;
        self.current_input = buttons;
        self.repeat_output = 0;
        let mut shifted = buttons;
        let mut bit = 1u16;
        for held in &mut self.held_frames_live {
            if shifted & 1 != 0 {
                *held = held.wrapping_add(1);
                if *held >= 26 {
                    self.repeat_output |= bit;
                    *held -= 8;
                }
            } else {
                *held = 0;
            }
            shifted >>= 1;
            bit = bit.rotate_left(1);
        }
        self.word_06 = (self.current_input ^ self.word_02) & self.current_input;
        self.word_08 = !self.current_input & (self.current_input ^ self.word_02);
    }

    /// `ApplyNetworkInput`: network path updates the live set and its own
    /// held-frame window at +0x0A.
    pub fn apply_network_input(&mut self, input: u16) {
        self.update_live(input);
    }

    /// Copy the live held word into the history set and call `update_history`.
    pub fn capture_live_to_history(&mut self) {
        self.history_previous = self.history_current;
        self.history_current = self.current_input;
    }

    /// Copy an arbitrary frame word (replay playback) into history and update.
    pub fn set_history_current(&mut self, current: u16) {
        self.history_previous = self.history_current;
        self.history_current = current;
    }

    /// `ReplayInputState::Update` / `PlayerInput::UpdateRepeat2`.
    ///
    /// Keeps the target's quirks: the live `repeat_output` is cleared and
    /// `history_repeat` only ever receives bit 0.
    pub fn update_history(&mut self) {
        self.repeat_output = 0;
        let mut shifted = self.history_current;
        for held in &mut self.held_frames_history {
            if shifted & 1 != 0 {
                *held = held.wrapping_add(1);
                if *held >= 26 {
                    self.history_repeat |= 1;
                    *held -= 8;
                }
            } else {
                *held = 0;
            }
            shifted >>= 1;
        }
        self.history_pressed = (self.history_current ^ self.history_previous) & self.history_current;
        self.history_released = (self.history_current ^ self.history_previous) & !self.history_current;
    }

    /// `memset(&g_ReplayInputStates[side], 0, 0x58)` used at the start of
    /// `PlayerUpdateSelectorState`: clears live and history sets while keeping
    /// the 0x58-byte key mapping tail.
    pub fn clear_gameplay_fields(&mut self) {
        let key_codes = self.key_codes58;
        *self = Self {
            key_codes58: key_codes,
            ..Self::new()
        };
    }

    /// Gameplay/menu `IsHeld` over the history word.
    pub fn is_held(&self, mask: u16) -> u16 {
        self.history_current & mask
    }

    /// Gameplay `WasPressed` over the history pressed word.
    pub fn was_pressed(&self, buttons: u16) -> u16 {
        self.history_pressed & buttons
    }

    /// Menu live word `IsHeld` (AsciiInput).
    pub fn live_held(&self, mask: u16) -> u16 {
        self.current_input & mask
    }

    /// Menu live `WasPressed` (AsciiInput `pressed06`).
    pub fn live_pressed(&self, mask: u16) -> u16 {
        self.word_06 & mask
    }

    /// Title `IsPressedScrolling`: direct press or repeat pulse.
    pub fn is_pressed_scrolling(&self, mask: u16) -> bool {
        self.word_06 & mask != 0 || self.repeat_output & mask != 0
    }
}

/// Three input records: P1, P2 and the shared UI/dialogue state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputStates {
    pub states: [ReplayInputState; INPUT_STATE_COUNT],
}

impl InputStates {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, index: usize) -> Option<&ReplayInputState> {
        self.states.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut ReplayInputState> {
        self.states.get_mut(index)
    }

    pub fn shared(&self) -> &ReplayInputState {
        &self.states[SHARED_INPUT_INDEX]
    }

    pub fn shared_mut(&mut self) -> &mut ReplayInputState {
        &mut self.states[SHARED_INPUT_INDEX]
    }

    /// GameManagerSetup's per-frame copy of the five live words from the
    /// shared state into the two playable sides.
    pub fn copy_shared_live_to_sides(&mut self) {
        let (w0, w1, w2, w3, w4) = {
            let s = &self.states[SHARED_INPUT_INDEX];
            (s.current_input, s.word_02, s.repeat_output, s.word_06, s.word_08)
        };
        for s in &mut self.states[..SHARED_INPUT_INDEX] {
            s.current_input = w0;
            s.word_02 = w1;
            s.repeat_output = w2;
            s.word_06 = w3;
            s.word_08 = w4;
        }
    }

    /// Advance all three history sets from the live words (`CaptureFrameSyncState`).
    pub fn capture_all_history_from_live(&mut self) {
        for s in &mut self.states {
            s.capture_live_to_history();
            s.update_history();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_edges_and_repeat() {
        let mut s = ReplayInputState::new();
        s.update_live(SHOT | LEFT);
        assert_eq!(s.current_input, SHOT | LEFT);
        assert_eq!(s.word_06, SHOT | LEFT);
        assert_eq!(s.word_08, 0);
        assert!(s.is_pressed_scrolling(SHOT));
        // Release LEFT, press RIGHT.
        s.update_live(SHOT | RIGHT);
        assert_eq!(s.word_06, RIGHT);
        assert_eq!(s.word_08, LEFT);
        // Hold SHOT long enough for repeat pulses at 26 - 8 = 18 frame cadence.
        for _ in 0..24 {
            s.update_live(SHOT | RIGHT);
        }
        assert_eq!(s.repeat_output & SHOT, SHOT);
        assert_eq!(s.held_frames_live[0], 26 - 8);
    }

    #[test]
    fn history_update_matches_target() {
        let mut s = ReplayInputState::new();
        s.update_live(SHOT | UP | DOWN);
        s.capture_live_to_history();
        s.update_history();
        assert_eq!(s.is_held(UP), UP);
        assert_eq!(s.was_pressed(UP), UP);
        s.update_live(UP);
        s.capture_live_to_history();
        s.update_history();
        assert_eq!(s.is_held(SHOT), 0);
        assert_eq!(s.was_pressed(UP), 0);
        assert_eq!(s.history_released & (SHOT | DOWN), SHOT | DOWN);
    }

    #[test]
    fn pad_mapping_and_axes() {
        let cfg = GameConfig::initialize();
        let pad = PadState {
            buttons: 1 << 0 | 1 << 1 | 1 << 2 | 1 << 4,
            axis: [0, 0],
        };
        assert_eq!(
            joystick_bits(&cfg, &pad, &DEFAULT_PAD_MAPPING),
            SHOT | BOMB | FOCUS | PAUSE
        );
        let pad = PadState {
            buttons: 0,
            axis: [1000, -1000],
        };
        assert_eq!(
            joystick_bits(&cfg, &pad, &DEFAULT_PAD_MAPPING),
            RIGHT | UP
        );
    }
}
