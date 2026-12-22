//! Platform-free TH09 session state for the initial translation milestone:
//! configuration, input polling/history, RNG, score data, background script
//! state and stage camera.

use crate::core::stage::{CameraState, StageScriptEvent, StageScriptState};
use crate::core::unsorted::input::*;
use crate::core::unsorted::rng::Rng;
use crate::formats::score::ScoreData;
use crate::platform::RawInput;
use crate::core::unsorted::config::GameConfig;
use crate::core::unsorted::types::GameMode;

/// Bits always read by `ReadButtons` outside the per-player movement/shoot
/// layout switch (Home/P, D, Esc, Ctrl, Q, S, R, Enter).
pub const GLOBAL_KEYS_MASK: u16 =
    PAUSE | SKIP | KEY_Q | KEY_S | KEY_HOME | ENTER | KEY_D | RESET;

/// Per-player keyboard layout selector from `GameConfig::valueB7/valueB8`.
pub const INPUT_DEVICE_PAD1: u8 = 0;
pub const INPUT_DEVICE_PAD2: u8 = 1;
pub const INPUT_DEVICE_KEYBOARD_FULL: u8 = 2;
pub const INPUT_DEVICE_KEYBOARD_LEFT: u8 = 3;
pub const INPUT_DEVICE_KEYBOARD_RIGHT: u8 = 4;

#[derive(Clone, Debug)]
pub struct Session {
    pub config: GameConfig,
    pub score: ScoreData,
    pub rng: Rng,
    pub inputs: InputStates,
    pub camera: CameraState,
    pub stage_script: StageScriptState,
    pub frame: u64,
    pub game_mode: GameMode,
    pub last_events: Vec<StageScriptEvent>,
    pub bgm_tracks: usize,
}

impl Session {
    pub fn new(config: GameConfig, score: ScoreData, seed: u16) -> Self {
        Self {
            config,
            score,
            rng: Rng::new(seed),
            inputs: InputStates::new(),
            camera: CameraState::default(),
            stage_script: StageScriptState::default(),
            frame: 0,
            game_mode: GameMode::Story,
            last_events: Vec::new(),
            bgm_tracks: 0,
        }
    }

    /// Poll all three `ReplayInputState` records from one host poll, matching
    /// `ReadButtons(0..3)` / `SampleNetworkInput(0..2)` in the original.
    pub fn poll_inputs(&mut self, raw: &RawInput) {
        for side in 0..INPUT_STATE_COUNT {
            sample_network_input(side, true, raw, &self.config, &mut self.inputs);
        }
    }

    /// `CaptureFrameSyncState` history half: copy live words to history and
    /// update repeat/pressed/released for gameplay.
    pub fn capture_history(&mut self) {
        self.inputs.capture_all_history_from_live();
    }

    pub fn shared_is_held(&self, mask: u16) -> bool {
        self.inputs.shared().live_held(mask) != 0
    }

    pub fn shared_was_pressed(&self, mask: u16) -> bool {
        self.inputs.shared().live_pressed(mask) != 0
    }

    /// Sample all three input records and publish the shared live word to
    /// the two sides for this logic frame, without advancing history yet.
    /// Menus/title read the live pressed and repeat fields during the frame;
    /// `capture_history` runs after their update, matching the native chain
    /// (Sampling 0 -> GameManagerSetup 2 -> Title 4 -> CaptureFrameSync 7).
    pub fn begin_frame(&mut self, raw: &RawInput) {
        self.poll_inputs(raw);
        // GameManagerSetupLayout::OnUpdate copies the shared live words into
        // the two side states for Story/Extra (and while replaying a selector).
        if self.game_mode != GameMode::Match {
            self.inputs.copy_shared_live_to_sides();
        }
        self.frame = self.frame.wrapping_add(1);
    }

    /// Advance one fixed 60 Hz logic frame including the history update.
    /// Used by tests/tools that do not split the live and history phases.
    pub fn tick(&mut self, raw: &RawInput) {
        self.begin_frame(raw);
        self.capture_history();
    }
}

/// `SampleNetworkInput`: poll one live input side from the host's raw
/// keyboard word, configured layout and controller pads, then update the
/// network/live repeat, pressed and released fields.
///
/// The Wayland keymap already folds the keyboard layouts into one logical
/// TH09 word; `window_active` preserves the native gate that skips keyboard
/// sampling while the game window is inactive (controllers still poll).
pub fn sample_network_input(
    side: usize,
    window_active: bool,
    raw: &RawInput,
    config: &GameConfig,
    states: &mut InputStates,
) -> u16 {
    let assignment = match side {
        0 => config.value_b7,
        1 => config.value_b8,
        _ => INPUT_DEVICE_KEYBOARD_FULL,
    };
    let keyboard_layout = matches!(
        assignment,
        INPUT_DEVICE_KEYBOARD_FULL | INPUT_DEVICE_KEYBOARD_LEFT | INPUT_DEVICE_KEYBOARD_RIGHT
    );
    let mut buttons = if window_active {
        if keyboard_layout {
            raw.keys
        } else {
            raw.keys & GLOBAL_KEYS_MASK
        }
    } else {
        0
    };
    let mapping = {
        let mut m = [0i16; 9];
        if let Some(state) = states.get(side) {
            m.copy_from_slice(&state.key_codes58[..9]);
        }
        m
    };
    if side >= INPUT_STATE_COUNT - 1 {
        for (pad_idx, assign) in [(0usize, config.value_b7), (1usize, config.value_b8)] {
            if (assign == INPUT_DEVICE_PAD1 || assign == INPUT_DEVICE_PAD2)
                && let Some(pad) = raw.pads.get(pad_idx)
            {
                buttons |= joystick_bits(config, pad, &mapping);
            }
        }
    } else if assignment == INPUT_DEVICE_PAD1 || assignment == INPUT_DEVICE_PAD2 {
        let pad_idx = usize::from(assignment);
        if let Some(pad) = raw.pads.get(pad_idx) {
            buttons |= joystick_bits(config, pad, &mapping);
        }
    }
    if let Some(state) = states.get_mut(side) {
        state.update_live(buttons);
    }
    buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_inputs_sets_live_and_history() {
        let cfg = GameConfig::initialize();
        let mut s = Session::new(cfg, ScoreData::default(), 1);
        let raw = RawInput {
            keys: SHOT | UP,
            pads: [PadState::default(); 2],
            pad_start: [false; 2],
        };
        s.tick(&raw);
        assert_eq!(s.inputs.states[0].history_current, SHOT | UP);
        assert_eq!(s.inputs.states[0].is_held(UP), UP);
        assert_eq!(s.inputs.states[0].was_pressed(SHOT), SHOT);
        assert!(s.inputs.shared().is_held(SHOT) != 0);
        assert_eq!(s.frame, 1);
    }

    #[test]
    fn live_repeat_survives_begin_frame_and_is_cleared_by_capture_history() {
        let mut s = Session::new(GameConfig::initialize(), ScoreData::default(), 3);
        let raw = RawInput {
            keys: DOWN,
            ..Default::default()
        };
        let mut saw_repeat = false;
        for _ in 0..30 {
            s.begin_frame(&raw);
            if s.inputs.shared().repeat_output & DOWN != 0 {
                saw_repeat = true;
            }
            // The title consumes the live repeat in the same frame, then
            // CaptureFrameSyncState clears it.
            s.capture_history();
            assert_eq!(s.inputs.shared().repeat_output & DOWN, 0);
        }
        assert!(saw_repeat);
    }

    #[test]
    fn shared_menu_input_reaches_history() {
        let mut s = Session::new(GameConfig::initialize(), ScoreData::default(), 2);
        let raw = RawInput {
            keys: SHOT | ENTER,
            ..Default::default()
        };
        s.tick(&raw);
        assert_eq!(s.inputs.shared().current_input & (SHOT | ENTER), SHOT | ENTER);
        assert_eq!(s.inputs.shared().word_06 & (SHOT | ENTER), SHOT | ENTER);
    }

    #[test]
    fn sample_network_input_gates_keyboard_and_polls_controllers() {
        let mut config = GameConfig::initialize();
        config.value_b7 = INPUT_DEVICE_PAD1;
        config.value_b8 = INPUT_DEVICE_PAD2;
        let mut states = InputStates::new();
        let raw = RawInput {
            keys: SHOT | UP | ENTER,
            pads: [
                PadState {
                    buttons: 1 << 1, // default mapping: bomb
                    axis: [0, 0],
                },
                PadState {
                    buttons: 1 << 2, // focus
                    axis: [1000, 0], // right
                },
            ],
            pad_start: [false; 2],
        };

        // Active window: globals-only keyboard bits reach pad-assigned sides.
        assert_eq!(
            sample_network_input(0, true, &raw, &config, &mut states),
            ENTER | BOMB
        );
        assert_eq!(
            sample_network_input(1, true, &raw, &config, &mut states),
            ENTER | FOCUS | RIGHT
        );
        assert_eq!(
            sample_network_input(2, true, &raw, &config, &mut states),
            SHOT | UP | ENTER | BOMB | FOCUS | RIGHT
        );
        assert_eq!(states.states[0].current_input, ENTER | BOMB);
        assert_eq!(states.states[0].word_06, ENTER | BOMB);
        assert_eq!(states.states[1].word_06, ENTER | FOCUS | RIGHT);
        assert_eq!(states.states[2].word_06, SHOT | UP | ENTER | BOMB | FOCUS | RIGHT);

        // Inactive window: keyboard is skipped, but controllers still poll;
        // previous input becomes released.
        assert_eq!(
            sample_network_input(0, false, &raw, &config, &mut states),
            BOMB
        );
        assert_eq!(states.states[0].word_06, 0);
        assert_eq!(states.states[0].word_08, ENTER);
        assert_eq!(crate::core::player::player_check_state2(), 0);
    }
}
