//! Platform-free TH09 session state for the initial translation milestone:
//! configuration, input polling/history, RNG, score data, background script
//! state and stage camera.

use crate::core::background::{CameraState, StageScriptEvent, StageScriptState};
use crate::core::input::*;
use crate::core::rng::Rng;
use crate::formats::score::ScoreData;
use crate::platform::RawInput;
use crate::core::config::GameConfig;
use crate::core::types::GameMode;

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
    /// Set when the boot diagnostic asks the host to exit.
    pub quit: bool,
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
            quit: false,
            last_events: Vec::new(),
            bgm_tracks: 0,
        }
    }

    /// Poll all three `ReplayInputState` records from one host poll, matching
    /// `ReadButtons(0..3)` in the original.
    pub fn poll_inputs(&mut self, raw: &RawInput) {
        for side in 0..INPUT_STATE_COUNT {
            let assignment = match side {
                0 => self.config.value_b7,
                1 => self.config.value_b8,
                _ => INPUT_DEVICE_KEYBOARD_FULL,
            };
            let mut buttons = if assignment == INPUT_DEVICE_KEYBOARD_FULL
                || assignment == INPUT_DEVICE_KEYBOARD_LEFT
                || assignment == INPUT_DEVICE_KEYBOARD_RIGHT
            {
                raw.keys
            } else {
                raw.keys & GLOBAL_KEYS_MASK
            };

            let mapping = {
                let s = &self.inputs.states[side];
                let mut m = [0i16; 9];
                m.copy_from_slice(&s.key_codes58[..9]);
                m
            };
            if side == SHARED_INPUT_INDEX {
                // Shared state polls both controllers when either side owns a pad.
                for (pad_idx, assign) in
                    [(0usize, self.config.value_b7), (1usize, self.config.value_b8)]
                {
                    if assign == INPUT_DEVICE_PAD1 || assign == INPUT_DEVICE_PAD2 {
                        buttons |= joystick_bits(&self.config, &raw.pads[pad_idx], &mapping);
                    }
                }
            } else if assignment == INPUT_DEVICE_PAD1 || assignment == INPUT_DEVICE_PAD2 {
                let pad_idx = usize::from(assignment);
                if let Some(pad) = raw.pads.get(pad_idx) {
                    buttons |= joystick_bits(&self.config, pad, &mapping);
                }
            }
            if let Some(s) = self.inputs.get_mut(side) {
                s.update_live(buttons);
            }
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

    /// Advance one fixed 60 Hz logic frame. In this milestone the session
    /// updates the input/replay pipeline and counts frames; gameplay
    /// subsystem translation plugs into this method.
    pub fn tick(&mut self, raw: &RawInput) {
        self.poll_inputs(raw);
        // GameManagerSetupLayout::OnUpdate copies the shared live words into
        // the two side states for Story/Extra (and while replaying a selector).
        if self.game_mode != GameMode::Match {
            self.inputs.copy_shared_live_to_sides();
        }
        self.capture_history();
        if self.shared_was_pressed(PAUSE) || self.shared_is_held(KEY_Q) {
            self.quit = true;
        }
        self.frame = self.frame.wrapping_add(1);
    }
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
    fn shared_escape_requests_quit() {
        let mut s = Session::new(GameConfig::initialize(), ScoreData::default(), 2);
        let raw = RawInput {
            keys: PAUSE,
            ..Default::default()
        };
        s.tick(&raw);
        assert!(s.quit);
    }
}
