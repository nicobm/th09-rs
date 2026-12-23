//! TH09 `ReplayManager` recording/playback runtime and T9RP save metadata.
//!
//! The pure-Rust implementation keeps the original three input streams, per-
//! stage frame headers, 30-frame FPS sampling, focus-mode auxiliary counter
//! and the T9RP payload/user-section layout. File opening is injected through
//! a caller-provided closure so `core` stays platform/filesystem-free.

use crate::core::gamemanager::GameManager;
use crate::core::unsorted::input::{InputStates, SHARED_INPUT_INDEX};
use crate::core::unsorted::rng::Rng;
use crate::formats::ScoreRng;
use crate::formats::cfg::GameConfig;
use crate::formats::replay::{
    FrameHeader, FrameStream, Replay, STAGE_COUNT, STREAM_COUNT,
};
use crate::formats::score::{EXE_CHECKSUM, EXE_SIZE};

pub const FRAMES_PER_FPS_SAMPLE: i32 = 30;
pub const INPUT_FRAME_CAPACITY: usize = 3600;
pub const FPS_STREAM_BYTES: usize = 121;
pub const LINK_ROLLOVER_FRAMES: i32 = 3598;
pub const INPUT_STREAM_COUNT: usize = 3;

const REPLAY_CHARACTER_NAMES: [&[u8]; 16] = [
    b"\x97\xec\x96\xb2",
    b"\x96\x82\x97\x9d\x8d\xb9",
    b"\x8d\xe7\x96\xe9",
    b"\x97\x64\x96\xb2",
    b"\x97\xe9\x90\xe5",
    b"\x83\x60\x83\x8b\x83\x6d",
    b"\x83\x8a\x83\x8a\x83\x4a",
    b"\x83\x7e\x83\x58\x83\x65\x83\x42\x83\x41",
    b"\x82\xc4\x82\xee",
    b"\x97\x48\x8d\x81",
    b"\x95\xb6",
    b"\x83\x81\x83\x66\x83\x42\x83\x58\x83\x93",
    b"\x8f\xac\x92\xac",
    b"\x8e\x6c\x8b\x47\x89\x66\x95\x50",
    b"\x83\x81\x83\x8b\x83\x89\x83\x93",
    b"\x83\x8b\x83\x69\x83\x54",
];

const REPLAY_MODE_NAMES: [&[u8]; 6] = [
    b"Story",
    b"Extra",
    b"Match \x90\x6c vs \x90\x6c",
    b"Match \x90\x6c vs \x8e\xae",
    b"Match \x8e\xae vs \x90\x6c",
    b"Match \x8e\xae vs \x8e\xae",
];

const REPLAY_DIFFICULTY_NAMES: [&[u8]; 5] = [
    b"Easy",
    b"Normal",
    b"Hard",
    b"Lunatic",
    b"Extra",
];

/// One recording link (`ReplayBufferLink` before allocation details). A new
/// link is created after `LINK_ROLLOVER_FRAMES` frames.
#[derive(Clone, Debug)]
pub struct RecordedLink {
    pub inputs: [Vec<u16>; INPUT_STREAM_COUNT],
    pub fps: [u8; FPS_STREAM_BYTES],
    pub fps_cursor: usize,
    pub frame_count: i32,
}

impl Default for RecordedLink {
    fn default() -> Self {
        Self {
            inputs: std::array::from_fn(|_| Vec::with_capacity(INPUT_FRAME_CAPACITY)),
            fps: [0; FPS_STREAM_BYTES],
            fps_cursor: 0,
            frame_count: 0,
        }
    }
}

/// One stage's recording state: three frame headers and linked buffers.
#[derive(Clone, Debug)]
pub struct RecordingStage {
    pub headers: [FrameHeader; STREAM_COUNT],
    pub links: Vec<RecordedLink>,
}

impl Default for RecordingStage {
    fn default() -> Self {
        Self {
            headers: std::array::from_fn(|_| FrameHeader::default()),
            links: vec![RecordedLink::default()],
        }
    }
}

/// Native `ReplayManager` runtime state in safe Rust form.
#[derive(Clone, Debug)]
pub struct ReplayManager {
    pub frame_counter: i32,
    pub input_delay: i32,
    pub replay_data: Option<Replay>,
    pub input_cursors: [usize; INPUT_STREAM_COUNT],
    pub fps_cursor: usize,
    pub frame_rng_seed: u16,
    pub frame_event_flags: u16,
    pub unknown110: i32,
    pub replay_mode: i32,
    pub replay_path: Option<String>,
    pub stage_buffers: [Option<RecordingStage>; STAGE_COUNT],
    pub playback_stage: usize,
    pub recorded_fps: i32,
    pub playback_fps_warning: bool,
    /// Test/runtime override for `Supervisor::IsSpeedhackDetected`.
    pub speedhack_detected: bool,
    pub config_snapshot: GameConfig,
}

impl Default for ReplayManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayManager {
    pub fn new() -> Self {
        Self {
            frame_counter: 0,
            input_delay: 0,
            replay_data: None,
            input_cursors: [0; INPUT_STREAM_COUNT],
            fps_cursor: 0,
            frame_rng_seed: 0,
            frame_event_flags: 0,
            unknown110: 0,
            replay_mode: 0,
            replay_path: None,
            stage_buffers: std::array::from_fn(|_| None),
            playback_stage: 0,
            recorded_fps: 0,
            playback_fps_warning: false,
            speedhack_detected: false,
            config_snapshot: GameConfig::initialize(),
        }
    }

    /// `ReplayManager::Create`: mode 0 records, mode 1 plays back `replay_path`.
    pub fn register_chain(replay_mode: i32, replay_path: Option<String>) -> Self {
        let mut manager = Self::new();
        manager.replay_mode = replay_mode;
        manager.replay_path = replay_path;
        manager
    }

    /// `ReplayManager::LoadReplayData`: parse and validate a T9RP file.
    pub fn load_replay_data(data: &[u8]) -> Option<Replay> {
        Replay::parse(data).ok()
    }

    /// `ReplayManager::BeginRecordingStage`.
    pub fn record_added_callback(&mut self, gm: &GameManager, config: &GameConfig) {
        self.frame_counter = 0;
        self.unknown110 = 0;
        if self.replay_data.is_none() {
            let mut replay = Replay::new(config.clone());
            replay.value07 = 0;
            replay.payload.value_c1 = 0x61;
            replay.payload.value_c2 = 0x150;
            replay.payload.exe_version = *b"0150a\0";
            replay.payload.value_1d4 = EXE_SIZE;
            replay.payload.value_1d8 = EXE_CHECKSUM;
            replay.payload.difficulty = gm.difficulty as u8;
            replay.payload.game_mode = gm.game_mode as u8;
            replay.payload.replay_mode = gm.replay_mode as u8;
            replay.payload.side0_life = gm.side0_life_setting as u8;
            replay.payload.side1_life = gm.side1_life_setting as u8;
            replay.payload.side0_aux = gm.sides[0].aux_path_index as u8;
            replay.payload.side1_aux = gm.sides[1].aux_path_index as u8;
            replay.payload.player_name = [0; 9];
            replay.payload.player_name[..4].copy_from_slice(b"NO N");
            replay.payload.config = config.clone();
            self.replay_data = Some(replay);
        }
        let stage = match usize::try_from(gm.stage_number) {
            Ok(stage) if stage < STAGE_COUNT => stage,
            _ => return,
        };
        let mut recording = RecordingStage::default();
        let [frame0, frame1, frame2] = &mut recording.headers;
        frame0.value00 = gm.sides[0].runtime.score as u32;
        frame1.value00 = gm.sides[1].runtime.score as u32;
        frame0.stage_seed = gm.seed_copy;
        frame1.stage_seed = gm.seed_copy;
        frame2.stage_seed = gm.seed_copy;
        frame0.character_id = gm.sides[0].character_id as u8;
        frame1.character_id = gm.sides[1].character_id as u8;
        frame0.replay_selector = gm.sides[0].selector as u8;
        frame1.replay_selector = gm.sides[1].selector as u8;
        frame0.selected_parameter = gm.sides[0].selected_parameter as u16;
        frame1.selected_parameter = gm.sides[1].selected_parameter as u16;
        frame0.value08 = (gm.sides[0].runtime.value00.trunc() as i32) as u8;
        frame1.value08 = (gm.sides[1].runtime.value00.trunc() as i32) as u8;
        frame0.value0c = gm.value_f4 as u8;
        frame0.selected_stage = gm.selected_stage as i8 as u8;
        frame0.value10 = gm.sides[0].runtime.phase as u32;
        self.stage_buffers[stage] = Some(recording);
    }

    /// `ReplayManager::RecordInputAndFps`: store one frame of the three input
    /// words and sampled FPS, rolling the buffer link at 3598 frames.
    pub fn record_on_update(
        &mut self,
        inputs: &InputStates,
        gm: &GameManager,
        recorded_fps: i32,
    ) -> i32 {
        let flags = gm.flags;
        if flags & 4 == 0 || self.speedhack_detected {
            return 1;
        }
        if flags & 0x200 != 0 {
            if self.input_delay >= 3 {
                return 1;
            }
            self.input_delay = self.input_delay.wrapping_add(1);
        }
        let stage = match usize::try_from(gm.stage_number) {
            Ok(stage) if stage < STAGE_COUNT => stage,
            _ => return 1,
        };
        let frame_counter = self.frame_counter;
        if let Some(recording) = self.stage_buffers[stage].as_mut() {
            let values = [
                if gm.sides[0].selector == 0 {
                    inputs.states[0].history_current
                } else {
                    0
                },
                if gm.sides[1].selector == 0 {
                    inputs.states[1].history_current
                } else {
                    0
                },
                inputs.states[SHARED_INPUT_INDEX].history_current,
            ];
            if recording.links.is_empty() {
                recording.links.push(RecordedLink::default());
            }
            let rollover = if let Some(link) = recording.links.last_mut() {
                for stream in 0..INPUT_STREAM_COUNT {
                    link.inputs[stream].push(values[stream]);
                }
                link.frame_count = link.frame_count.wrapping_add(1);
                if frame_counter % FRAMES_PER_FPS_SAMPLE == 0
                    && link.fps_cursor < FPS_STREAM_BYTES
                {
                    link.fps[link.fps_cursor] = recorded_fps as u8;
                    link.fps_cursor += 1;
                }
                link.frame_count >= LINK_ROLLOVER_FRAMES
            } else {
                false
            };
            if rollover {
                recording.links.push(RecordedLink::default());
            }
        }
        self.frame_counter = self.frame_counter.wrapping_add(1);
        1
    }

    /// `ReplayManager::PlaybackInputAndFps`: feed recorded input histories
    /// into the three `ReplayInputState` records and sample playback FPS.
    pub fn play_on_update(
        &mut self,
        inputs: &mut InputStates,
        gm: &GameManager,
        config: &GameConfig,
    ) -> i32 {
        if gm.flags & 4 != 0 && gm.flags & 0x200 == 0 {
            let stage = usize::try_from(gm.stage_number).unwrap_or(usize::MAX);
            let mut values = [0u16; INPUT_STREAM_COUNT];
            for (stream, value) in values.iter_mut().enumerate() {
                *value = self
                    .replay_data
                    .as_ref()
                    .and_then(|replay| replay.streams.get(stream))
                    .and_then(|row| row.get(stage))
                    .and_then(Option::as_ref)
                    .and_then(|frame| frame.inputs.get(self.input_cursors[stream]))
                    .copied()
                    .unwrap_or(0);
            }
            for (index, value) in values.into_iter().enumerate() {
                inputs.states[index].set_history_current(value);
                inputs.states[index].update_history();
            }
            for side in 0..2 {
                if config.side_focus_mode[side] == 1 {
                    let state = &mut inputs.states[side];
                    if state.is_held(1) != 0 {
                        state.auxiliary_2a =
                            state.auxiliary_2a.saturating_add(1).min(8);
                    } else {
                        state.auxiliary_2a = 0;
                    }
                }
            }
            for cursor in &mut self.input_cursors {
                *cursor = cursor.saturating_add(1);
            }
            if self.frame_counter % FRAMES_PER_FPS_SAMPLE == 0 {
                let byte = self
                    .replay_data
                    .as_ref()
                    .and_then(|replay| replay.fps.get(stage))
                    .and_then(Option::as_ref)
                    .and_then(|fps| fps.get(self.fps_cursor.saturating_add(1)))
                    .copied()
                    .unwrap_or(0);
                self.recorded_fps = i32::from(byte & 0x7F);
                self.playback_fps_warning = byte & 0x80 != 0;
                self.fps_cursor = self.fps_cursor.saturating_add(1);
            }
            self.frame_counter = self.frame_counter.wrapping_add(1);
        }
        1
    }

    /// `ReplayManager::BeginPlaybackStage`: load (if needed) and restore the
    /// stage frame header, side states, configuration snapshot and RNG seed.
    pub fn play_added_callback(
        &mut self,
        gm: &mut GameManager,
        config: &mut GameConfig,
        rng: &mut Rng,
        mut read_file: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> i32 {
        self.frame_counter = 0;
        if self.replay_data.is_none() {
            let Some(path) = self.replay_path.clone() else {
                return -1;
            };
            let Some(bytes) = read_file(&path) else {
                return -1;
            };
            let Some(parsed) = Self::load_replay_data(&bytes) else {
                return -1;
            };
            self.replay_data = Some(parsed);
            self.unknown110 = 0;
        }
        let stage = match usize::try_from(gm.stage_number) {
            Ok(stage) if stage < STAGE_COUNT => stage,
            _ => return -1,
        };
        let Some(replay) = self.replay_data.as_ref() else {
            return -1;
        };
        let Some(frame0) = replay.streams[0][stage].as_ref().map(|fs| fs.header.clone())
        else {
            return -1;
        };
        let Some(frame1) = replay.streams[1][stage].as_ref().map(|fs| fs.header.clone())
        else {
            return -1;
        };
        let payload = replay.payload.clone();
        if (gm.is_game_mode0() || gm.is_game_mode1()) && stage > 0 {
            for frame in replay.streams[1].iter().take(stage) {
                if let Some(frame) = frame.as_ref() {
                    let character = usize::from(frame.header.character_id);
                    if let Some(slot) = gm.used_characters.get_mut(character) {
                        *slot = 1;
                    }
                }
            }
        }
        gm.sides[0].character_id = i32::from(frame0.character_id);
        gm.sides[1].character_id = i32::from(frame1.character_id);
        gm.sides[0].selector = i32::from(frame0.replay_selector);
        gm.sides[1].selector = i32::from(frame1.replay_selector);
        gm.sides[0].selected_parameter = i32::from(frame0.selected_parameter);
        gm.sides[1].selected_parameter = i32::from(frame1.selected_parameter);
        gm.value_f4 = i32::from(frame0.value0c);
        gm.selected_stage = i32::from(frame0.selected_stage as i8);
        gm.difficulty = i32::from(payload.difficulty);
        gm.side0_life_setting = i32::from(payload.side0_life);
        gm.side1_life_setting = i32::from(payload.side1_life);
        gm.sides[0].aux_path_index = i32::from(payload.side0_aux);
        gm.sides[1].aux_path_index = i32::from(payload.side1_aux);
        gm.sides[0].runtime.score = frame0.value00 as i32;
        gm.sides[1].runtime.score = frame1.value00 as i32;
        gm.sides[0].runtime.value04 = frame0.value00;
        gm.sides[1].runtime.value04 = frame1.value00;
        gm.sides[0].runtime.value00 = f32::from(frame0.value08);
        gm.sides[1].runtime.value00 = f32::from(frame1.value08);
        gm.sides[0].runtime.phase = frame0.value10 as i32;
        *config = payload.config.clone();
        self.config_snapshot = config.clone();
        rng.set_seed(frame0.stage_seed);
        self.input_cursors = [0; INPUT_STREAM_COUNT];
        self.fps_cursor = 0;
        self.input_delay = 0;
        self.playback_stage = stage;
        self.recorded_fps = 0;
        self.playback_fps_warning = false;
        0
    }

    /// `ReplayManager::CaptureFrameSyncState`: sync live polled inputs into
    /// history, capture the per-frame RNG seed/flags and update focus aux.
    pub fn record_on_update2(
        &mut self,
        inputs: &mut InputStates,
        gm: &mut GameManager,
        rng: &mut Rng,
        config: &GameConfig,
    ) -> i32 {
        self.frame_event_flags = if gm.replay_pause_recorded != 0 { 0x100 } else { 0 };
        self.frame_rng_seed = rng.seed;
        rng.reset_generation_count();
        for state in &mut inputs.states {
            let current = state.current_input;
            if state.history_current != current {
                state.set_history_current(current);
            }
            state.update_history();
        }
        gm.replay_pause_recorded = 0;
        for side in 0..2 {
            if config.side_focus_mode[side] == 1 {
                let state = &mut inputs.states[side];
                if state.is_held(1) != 0 {
                    state.auxiliary_2a = state.auxiliary_2a.saturating_add(1).min(8);
                } else {
                    state.auxiliary_2a = 0;
                }
            }
        }
        1
    }

    /// `ReplayManager::ControlPlaybackFrameAdvance`: return 6 to hold the
    /// gameplay calc chain on blocked playback frames except every third one.
    pub fn play_on_update2(
        &self,
        gm: &GameManager,
        front_blocked: bool,
    ) -> i32 {
        if gm.flags & 4 != 0
            && gm.flags & 0x200 == 0
            && front_blocked
            && self.frame_counter % 3 != 2
        {
            return 6;
        }
        1
    }

    /// `ReplayManager::SaveReplay`: materialize recorded links into a T9RP
    /// image including the Shift-JIS USER metadata section.
    pub fn save_replay(
        &mut self,
        replay_name: &[u8],
        date: &[u8],
        gm: &GameManager,
        rng: &mut impl ScoreRng,
    ) -> Option<Vec<u8>> {
        let mut replay = self.replay_data.clone()?;
        for stage in 0..STAGE_COUNT {
            let Some(recording) = self.stage_buffers[stage].as_ref() else {
                continue;
            };
            for stream in 0..STREAM_COUNT {
                let inputs: Vec<u16> = recording
                    .links
                    .iter()
                    .flat_map(|link| link.inputs[stream].iter().copied())
                    .collect();
                replay.streams[stream][stage] = Some(FrameStream {
                    header: recording.headers[stream].clone(),
                    inputs,
                });
            }
            let mut fps = Vec::new();
            for link in &recording.links {
                let length = usize::try_from(link.frame_count / FRAMES_PER_FPS_SAMPLE)
                    .unwrap_or(0)
                    .min(FPS_STREAM_BYTES);
                fps.extend_from_slice(&link.fps[..length]);
            }
            replay.fps[stage] = Some(fps);
        }
        replay.value07 = 1;
        let mut player_name = [0u8; 9];
        let name_len = replay_name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(replay_name.len())
            .min(8);
        player_name[..name_len].copy_from_slice(&replay_name[..name_len]);
        replay.payload.player_name = player_name;
        let mut play_time = [0u8; 10];
        let date_len = date
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(date.len())
            .min(9);
        play_time[..date_len].copy_from_slice(&date[..date_len]);
        replay.payload.play_time = play_time;
        replay.payload.value_1d0 = FRAMES_PER_FPS_SAMPLE as u32;
        replay.user = build_replay_user_section(&replay, replay_name, date, gm);
        Some(replay.encode(rng))
    }

    /// `ReplayManager::ReleaseReplayManagerCore`: drop runtime buffers.
    pub fn release_core(&mut self) {
        self.replay_data = None;
        self.stage_buffers.fill(None);
        self.unknown110 = 0;
        self.input_cursors = [0; INPUT_STREAM_COUNT];
        self.fps_cursor = 0;
    }

    /// `ReplayManager::Release`: clear all manager state.
    pub fn release(&mut self) {
        self.release_core();
        self.frame_counter = 0;
        self.input_delay = 0;
        self.frame_rng_seed = 0;
        self.frame_event_flags = 0;
        self.replay_mode = 0;
        self.replay_path = None;
        self.playback_stage = 0;
        self.recorded_fps = 0;
        self.playback_fps_warning = false;
        self.speedhack_detected = false;
    }

    /// `DispatchReplayStage`: mode 0 starts recording, mode 1 starts playback.
    pub fn run_added_callback(
        &mut self,
        replay_mode: i32,
        gm: &mut GameManager,
        config: &mut GameConfig,
        rng: &mut Rng,
        read_file: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> i32 {
        match replay_mode {
            0 => {
                self.record_added_callback(gm, config);
                0
            }
            1 => self.play_added_callback(gm, config, rng, read_file),
            _ => 0,
        }
    }
}

fn push_line(buffer: &mut Vec<u8>, prefix: &[u8], value: &[u8], suffix: &[u8]) {
    buffer.extend_from_slice(prefix);
    buffer.extend_from_slice(value);
    buffer.extend_from_slice(suffix);
}

fn build_replay_user_section(
    replay: &Replay,
    replay_name: &[u8],
    date: &[u8],
    gm: &GameManager,
) -> Vec<u8> {
    let mut info = Vec::new();
    let name_end = replay_name.iter().position(|&b| b == 0).unwrap_or(replay_name.len());
    let name = &replay_name[..name_end];
    let date_end = date.iter().position(|&b| b == 0).unwrap_or(date.len());
    let date = &date[..date_end];
    push_line(
        &mut info,
        b"\x83\x76\x83\x8c\x83\x43\x83\x84\x81\x5b\x96\xbc\t",
        name,
        b"\r\n",
    );
    push_line(
        &mut info,
        b"\x83\x76\x83\x8c\x83\x43\x8e\x9e\x8d\x8f\t",
        date,
        b"\r\n",
    );
    let difficulty = REPLAY_DIFFICULTY_NAMES
        .get(usize::from(replay.payload.difficulty))
        .copied()
        .unwrap_or(b"Normal");
    push_line(
        &mut info,
        b"\x93\xef\x88\xd5\x93\x78\t\t",
        difficulty,
        b"\r\n",
    );
    let mut mode_index = usize::try_from(gm.game_mode).unwrap_or(0);
    if gm.game_mode == 2 {
        mode_index = usize::try_from(gm.replay_mode + 2).unwrap_or(0);
    }
    let mode_name = REPLAY_MODE_NAMES
        .get(mode_index)
        .copied()
        .unwrap_or(b"Match");
    push_line(&mut info, b"\x83\x82\x81\x5b\x83\x68\t\t", mode_name, b"\r\n");
    let side0_character = REPLAY_CHARACTER_NAMES
        .get(usize::try_from(gm.sides[0].character_id).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or(b"");
    let side1_character = REPLAY_CHARACTER_NAMES
        .get(usize::try_from(gm.sides[1].character_id).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or(b"");
    if !gm.is_game_mode2() {
        push_line(
            &mut info,
            b"\x8e\x67\x97\x70\x83\x4c\x83\x83\x83\x89\t\t",
            side0_character,
            b"\r\n",
        );
    } else {
        info.extend_from_slice(b"\x91\xce\x90\xed\x83\x4c\x83\x83\x83\x89\t\t");
        info.extend_from_slice(side0_character);
        info.extend_from_slice(b" vs ");
        info.extend_from_slice(side1_character);
        info.extend_from_slice(b"\r\n");
    }
    let life_line = format!(
        "{:1.1} vs {:1.1}",
        gm.side0_life_setting as f32 * 0.5,
        gm.side1_life_setting as f32 * 0.5
    );
    push_line(
        &mut info,
        b"\x8f\x89\x8a\xfa\x91\xcc\x97\xcd\t\t",
        life_line.as_bytes(),
        b"\r\n",
    );
    push_line(
        &mut info,
        b"\x83\x51\x81\x5b\x83\x80\x82\xcc\x83\x6e\x81\x5b\x83\x57\x83\x87\x83\x93\t",
        b"\x93\x8c\x95\xfb\x89\xd4\x89\x66\x92\xcb ver 1.50a",
        b"\r\n",
    );
    let mut size = info.len() as u32 + 13;
    size = size.wrapping_add(size & 1);
    let mut user = Vec::with_capacity(size as usize);
    user.extend_from_slice(b"USER");
    user.extend_from_slice(&size.to_le_bytes());
    user.extend_from_slice(&[0, 0, 0, 0]);
    let data_len = usize::try_from(size.saturating_sub(12)).unwrap_or(0);
    let mut data = vec![0u8; data_len];
    let copy_len = info.len().min(data.len());
    data[..copy_len].copy_from_slice(&info[..copy_len]);
    user.extend_from_slice(&data);
    user
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::unsorted::input::ReplayInputState;

    struct TestRng(u16);
    impl ScoreRng for TestRng {
        fn u16_mod(&mut self, max: u16) -> u16 {
            if max == 0 {
                return 0;
            }
            let value = (self.0 ^ 0x9630).wrapping_sub(0x6553);
            self.0 = value.rotate_left(2);
            self.0 % max
        }
        fn u32_mod(&mut self, max: u32) -> u32 {
            if max == 0 {
                return 0;
            }
            let high = u32::from(self.u16_mod(0xFFFF));
            let low = u32::from(self.u16_mod(0xFFFF));
            ((high << 16) | low) % max
        }
    }

    fn header() -> FrameHeader {
        FrameHeader::default()
    }

    #[test]
    fn record_round_trip_writes_streams_headers_and_user_section() {
        let config = GameConfig::initialize();
        let mut gm = GameManager::default();
        gm.flags = 4;
        gm.stage_number = 2;
        gm.selected_stage = 3;
        gm.difficulty = 1;
        gm.game_mode = 0;
        gm.replay_mode = 0;
        gm.seed_copy = 0x1234;
        gm.value_f4 = 4;
        gm.side0_life_setting = 10;
        gm.side1_life_setting = 8;
        gm.sides[0].character_id = 4;
        gm.sides[1].character_id = 5;
        gm.sides[0].selector = 0;
        gm.sides[1].selector = 0;
        gm.sides[0].selected_parameter = 60;
        gm.sides[1].selected_parameter = 61;
        gm.sides[0].aux_path_index = 1;
        gm.sides[0].runtime.score = 1234;
        gm.sides[0].runtime.value00 = 7.0;
        gm.sides[0].runtime.phase = 9;
        gm.sides[1].runtime.score = 2345;
        gm.sides[1].runtime.value00 = 2.0;

        let mut manager = ReplayManager::register_chain(0, None);
        manager.record_added_callback(&gm, &config);
        let mut inputs = InputStates::new();
        for frame in 0..31u16 {
            inputs.states[0].history_current = 0x100 + frame;
            inputs.states[1].history_current = 0x200 + frame;
            inputs.states[2].history_current = 0x300 + frame;
            assert_eq!(
                manager.record_on_update(&inputs, &gm, 60 + i32::from(frame)),
                1
            );
        }
        let mut rng = TestRng(7);
        let bytes = manager
            .save_replay(b"TESTER\0", b"07/04/12", &gm, &mut rng)
            .expect("save replay");
        let parsed = Replay::parse(&bytes).expect("parse saved replay");
        assert_eq!(&parsed.payload.player_name[..6], b"TESTER");
        assert_eq!(&parsed.payload.play_time[..8], b"07/04/12");
        assert_eq!(
            (parsed.payload.side0_life, parsed.payload.side1_life),
            (10, 8)
        );
        let stream0 = parsed.streams[0][2].as_ref().expect("stream0");
        let stream1 = parsed.streams[1][2].as_ref().expect("stream1");
        let stream2 = parsed.streams[2][2].as_ref().expect("stream2");
        assert_eq!(stream0.header.value00, 1234);
        assert_eq!(stream1.header.value00, 2345);
        assert_eq!(stream0.header.stage_seed, 0x1234);
        assert_eq!(stream0.header.character_id, 4);
        assert_eq!(stream1.header.character_id, 5);
        assert_eq!(stream0.header.selected_parameter, 60);
        assert_eq!(stream0.header.value0c, 4);
        assert_eq!(stream0.header.selected_stage, 3);
        assert_eq!(stream0.header.value10, 9);
        assert_eq!(stream0.inputs.len(), 31);
        assert_eq!(stream0.inputs[0], 0x100);
        assert_eq!(stream1.inputs[0], 0x200);
        assert_eq!(stream2.inputs[0], 0x300);
        let fps = parsed.fps[2].as_ref().expect("fps");
        assert_eq!(fps, &[60]);
        let user = &parsed.user;
        assert_eq!(&user[..4], b"USER");
        let user_size = u32::from_le_bytes(user[4..8].try_into().unwrap());
        assert_eq!(user.len(), user_size as usize);
        assert_eq!(user_size % 2, 0);
        assert!(user.windows(6).any(|w| w == b"TESTER"));
        assert!(user.windows(8).any(|w| w == b"07/04/12"));
        assert!(user.windows(6).any(|w| w == b"Normal"));
        assert!(user.windows(5).any(|w| w == b"Story"));
    }

    #[test]
    fn playback_restores_header_side_state_rng_and_input_streams() {
        let mut config = GameConfig::initialize();
        config.side_focus_mode = [1, 1];
        let mut replay = Replay::new(config.clone());
        replay.payload.difficulty = 3;
        replay.payload.side0_life = 10;
        replay.payload.side1_life = 8;
        replay.payload.side0_aux = 1;
        replay.payload.side1_aux = 0;
        let frame0 = FrameHeader {
            value00: 1234,
            stage_seed: 0x5678,
            character_id: 4,
            replay_selector: 0,
            value08: 7,
            selected_stage: 3,
            selected_parameter: 60,
            value0c: 4,
            value10: 9,
            ..header()
        };
        let frame1 = FrameHeader {
            value00: 2345,
            stage_seed: 0x5678,
            character_id: 5,
            replay_selector: 1,
            value08: 2,
            selected_parameter: 61,
            ..header()
        };
        let frame2 = FrameHeader {
            stage_seed: 0x5678,
            ..header()
        };
        let stream = |header: FrameHeader, base: u16| FrameStream {
            header,
            inputs: (0..40).map(|i| base + i).collect(),
        };
        replay.streams[0][2] = Some(stream(frame0, 0x100));
        replay.streams[1][2] = Some(stream(frame1, 0x200));
        replay.streams[2][2] = Some(stream(frame2, 0x300));
        replay.fps[2] = Some(vec![0, 0x85, 0x06]);
        let mut rng = TestRng(9);
        let bytes = replay.encode(&mut rng);

        let mut manager = ReplayManager::register_chain(1, Some("demo/test.rpy".to_owned()));
        let mut gm = GameManager::default();
        gm.flags = 4;
        gm.stage_number = 2;
        gm.difficulty = 0;
        gm.game_mode = 0;
        gm.sides[0].character_id = 9;
        let mut play_config = GameConfig::initialize();
        let mut game_rng = Rng::new(1);
        let status = manager.play_added_callback(
            &mut gm,
            &mut play_config,
            &mut game_rng,
            |path| (path == "demo/test.rpy").then(|| bytes.clone()),
        );
        assert_eq!(status, 0);
        assert_eq!(gm.sides[0].character_id, 4);
        assert_eq!(gm.sides[1].character_id, 5);
        assert_eq!(gm.sides[0].selector, 0);
        assert_eq!(gm.sides[1].selector, 1);
        assert_eq!(gm.sides[0].selected_parameter, 60);
        assert_eq!(gm.sides[1].selected_parameter, 61);
        assert_eq!(gm.value_f4, 4);
        assert_eq!(gm.selected_stage, 3);
        assert_eq!(gm.difficulty, 3);
        assert_eq!((gm.side0_life_setting, gm.side1_life_setting), (10, 8));
        assert_eq!((gm.sides[0].aux_path_index, gm.sides[1].aux_path_index), (1, 0));
        assert_eq!(gm.sides[0].runtime.score, 1234);
        assert_eq!(gm.sides[0].runtime.value04, 1234);
        assert_eq!(gm.sides[1].runtime.score, 2345);
        assert_eq!(gm.sides[0].runtime.value00, 7.0);
        assert_eq!(gm.sides[1].runtime.value00, 2.0);
        assert_eq!(gm.sides[0].runtime.phase, 9);
        assert_eq!(play_config.side_focus_mode, [1, 1]);
        assert_eq!(game_rng.seed, 0x5678);

        let mut inputs = InputStates::new();
        manager.play_on_update(&mut inputs, &gm, &play_config);
        assert_eq!(inputs.states[0].history_current, 0x100);
        assert_eq!(inputs.states[1].history_current, 0x200);
        assert_eq!(inputs.states[2].history_current, 0x300);
        assert_eq!(manager.recorded_fps, 5);
        assert!(manager.playback_fps_warning);
        assert_eq!(manager.input_cursors, [1, 1, 1]);
        assert_eq!(manager.fps_cursor, 1);
        assert_eq!(inputs.states[0].auxiliary_2a, 0);
        assert_eq!(inputs.states[1].auxiliary_2a, 0);
    }

    #[test]
    fn capture_frame_sync_records_history_flags_rng_and_focus_aux() {
        let mut manager = ReplayManager::new();
        let mut inputs = InputStates::new();
        inputs.states[0].current_input = 1;
        inputs.states[0].history_current = 0xFF;
        inputs.states[1].current_input = 2;
        inputs.states[2].current_input = 0x300;
        let mut gm = GameManager::default();
        gm.replay_pause_recorded = 5;
        let mut rng = Rng::new(0x3456);
        rng.generation_count = 4;
        let mut config = GameConfig::initialize();
        config.side_focus_mode = [1, 0];
        assert_eq!(
            manager.record_on_update2(&mut inputs, &mut gm, &mut rng, &config),
            1
        );
        assert_eq!(manager.frame_event_flags, 0x100);
        assert_eq!(manager.frame_rng_seed, 0x3456);
        assert_eq!(rng.generation_count, 0);
        assert_eq!(gm.replay_pause_recorded, 0);
        assert_eq!(inputs.states[0].history_current, 1);
        assert_eq!(inputs.states[0].history_previous, 0xFF);
        assert_eq!(inputs.states[2].history_current, 0x300);
        assert_eq!(inputs.states[0].auxiliary_2a, 1);
        for _ in 0..10 {
            manager.record_on_update2(&mut inputs, &mut gm, &mut rng, &config);
        }
        assert_eq!(inputs.states[0].auxiliary_2a, 8);
    }

    #[test]
    fn record_on_update2_preserves_precaptured_pressed_edges() {
        let mut manager = ReplayManager::new();
        let mut inputs = InputStates::new();
        inputs.states[0].update_live(1);
        inputs.capture_all_history_from_live();
        assert_eq!(inputs.states[0].history_pressed, 1);
        let mut gm = GameManager::default();
        let mut rng = Rng::new(1);
        let config = GameConfig::initialize();
        assert_eq!(
            manager.record_on_update2(&mut inputs, &mut gm, &mut rng, &config),
            1
        );
        assert_eq!(inputs.states[0].history_current, 1);
        assert_eq!(inputs.states[0].history_previous, 0);
        assert_eq!(inputs.states[0].history_pressed, 1);
    }

    #[test]
    fn playback_control_holds_blocked_frames_except_third() {
        let mut manager = ReplayManager::new();
        let mut gm = GameManager::default();
        gm.flags = 4;
        for frame in 0..3 {
            manager.frame_counter = frame;
            assert_eq!(
                manager.play_on_update2(&gm, true),
                if frame == 2 { 1 } else { 6 }
            );
        }
        gm.flags |= 0x200;
        assert_eq!(manager.play_on_update2(&gm, true), 1);
        gm.flags = 4;
        assert_eq!(manager.play_on_update2(&gm, false), 1);
    }

    #[test]
    fn recording_two_stages_keeps_independent_stage_buffers() {
        let config = GameConfig::initialize();
        let mut gm = GameManager::default();
        gm.flags = 4;
        gm.stage_number = 0;
        gm.sides[0].character_id = 1;
        gm.sides[1].character_id = 2;
        let mut manager = ReplayManager::register_chain(0, None);
        manager.record_added_callback(&gm, &config);
        let mut inputs = InputStates::new();
        for frame in 0..5u16 {
            inputs.states[0].history_current = 0x10 + frame;
            assert_eq!(manager.record_on_update(&inputs, &gm, 60), 1);
        }
        gm.stage_number = 1;
        gm.sides[0].character_id = 3;
        gm.selected_stage = 1;
        manager.record_added_callback(&gm, &config);
        for frame in 0..3u16 {
            inputs.states[0].history_current = 0x20 + frame;
            assert_eq!(manager.record_on_update(&inputs, &gm, 60), 1);
        }
        let mut rng = TestRng(3);
        let bytes = manager
            .save_replay(b"TWO\0", b"07/04/12", &gm, &mut rng)
            .expect("save two-stage replay");
        let parsed = Replay::parse(&bytes).expect("parse two-stage replay");
        let stage0 = parsed.streams[0][0].as_ref().expect("stage 0 stream");
        let stage1 = parsed.streams[0][1].as_ref().expect("stage 1 stream");
        assert_eq!(stage0.inputs, vec![0x10, 0x11, 0x12, 0x13, 0x14]);
        assert_eq!(stage1.inputs, vec![0x20, 0x21, 0x22]);
        assert_eq!(stage0.header.character_id, 1);
        assert_eq!(stage1.header.character_id, 3);
        assert_eq!(stage1.header.selected_stage, 1);
    }

    #[test]
    fn recording_rolls_links_and_playback_missing_stream_reads_zero() {
        let config = GameConfig::initialize();
        let mut gm = GameManager::default();
        gm.flags = 4;
        gm.stage_number = 0;
        let mut manager = ReplayManager::register_chain(0, None);
        manager.record_added_callback(&gm, &config);
        let inputs = InputStates::new();
        for _ in 0..LINK_ROLLOVER_FRAMES {
            manager.record_on_update(&inputs, &gm, 0);
        }
        let recording = manager.stage_buffers[0].as_ref().expect("stage");
        assert_eq!(recording.links.len(), 2);
        assert_eq!(recording.links[0].frame_count, LINK_ROLLOVER_FRAMES);
        assert_eq!(recording.links[1].frame_count, 0);
        let _ = ReplayInputState::new();
        let mut playback = ReplayManager::new();
        let mut empty = InputStates::new();
        playback.replay_data = Some(Replay::new(config.clone()));
        let gm_play = GameManager {
            flags: 4,
            stage_number: 0,
            ..GameManager::default()
        };
        playback.play_on_update(&mut empty, &gm_play, &config);
        assert_eq!(empty.states[0].history_current, 0);
        assert_eq!(empty.states[1].history_current, 0);
        assert_eq!(empty.states[2].history_current, 0);
    }
}
