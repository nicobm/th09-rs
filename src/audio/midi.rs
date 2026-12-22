//! TH09 MIDI music mode: the original SMF `MidiOutput` parser/sequencer
//! (`Midi.cpp`) plus a pure-Rust `rustysynth` SoundFont output device and
//! sample-clock-driven 1 ms timer.

use std::sync::Arc;

use crate::formats::midi::{self, MidiError, Song};

pub use crate::formats::midi::parse;

const OPEN_TEMPO: u32 = 1_000_000;
pub const MIDI_MAPPER: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZunResult {
    Success,
    Error,
}
impl ZunResult {
    pub const fn as_i32(self) -> i32 {
        match self {
            Self::Success => 0,
            Self::Error => -1,
        }
    }
}

/// MIDI output sink (`midiOutShortMsg` / `midiOutLongMsg`). SysEx data is
/// passed without the leading 0xF0 byte, matching the file body.
pub trait Out {
    fn short(&mut self, msg: [u8; 3]);
    fn sysex(&mut self, data: &[u8]);
}

/// Software replacement for the WinMM `MidiDevice` output port.
#[derive(Clone, Debug, Default)]
pub struct MidiDevice {
    pub handle: bool,
    pub device_id: u32,
    pub sent_short: Vec<[u8; 3]>,
    pub sent_long: Vec<Vec<u8>>,
}

impl MidiDevice {
    pub fn new() -> Self {
        Self::default()
    }

    /// `MidiDevice::OpenDevice`: returns `false` on success (the inverse of
    /// the native error boolean).
    pub fn open_device(&mut self, device_id: u32) -> bool {
        if self.handle {
            if self.device_id != device_id {
                self.close();
            } else {
                return false;
            }
        }
        self.device_id = device_id;
        self.handle = true;
        false
    }

    pub fn close(&mut self) -> ZunResult {
        if !self.handle {
            return ZunResult::Error;
        }
        self.handle = false;
        self.sent_short.clear();
        ZunResult::Success
    }

    /// Native `SendLongMsg` returns `true` on failure / `false` on success
    /// (`midiOutLongMsg != MMSYSERR_NOERROR`), and `false` for a closed port.
    pub fn send_long_msg(&mut self, data: &[u8]) -> bool {
        if !self.handle {
            return false;
        }
        self.sent_long.push(data.to_vec());
        false
    }

    pub fn send_short_msg(&mut self, status: u8, first: u8, second: u8) -> bool {
        if !self.handle {
            return false;
        }
        self.sent_short.push([status, first, second]);
        false
    }
}

#[derive(Clone, Debug, Default)]
pub struct MidiTimer {
    timer_id: u32,
    time_caps_period_min: u32,
    running: bool,
}

impl MidiTimer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Placeholder virtual method: `MidiTimer::OnTimerElapsed`.
    pub fn on_timer_elapsed(&mut self) {}

    pub fn start_timer_impl(&mut self, delay: u32, _data: usize) -> u32 {
        self.stop_timer_impl();
        self.running = true;
        self.timer_id = if delay == 0 { 1 } else { delay };
        self.timer_id
    }

    pub fn stop_timer_impl(&mut self) -> bool {
        self.running = false;
        self.timer_id = 0;
        true
    }

    /// `MidiTimer::DefaultTimerCallback`: dispatches to the timer receiver.
    pub fn default_timer_callback(&mut self) {
        self.on_timer_elapsed();
    }

    pub fn start_timer(&mut self) {
        self.start_timer_impl(16, 0);
    }

    pub fn stop_timer(&mut self) {
        self.stop_timer_impl();
    }

    pub fn timer_id(&self) -> u32 {
        self.timer_id
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn period_min(&self) -> u32 {
        self.time_caps_period_min
    }
}

#[derive(Clone, Debug, Default)]
pub struct DummyMidiTimer {
    pub timer: MidiTimer,
    pub counter: u64,
}

impl DummyMidiTimer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_timer_elapsed(&mut self) {
        self.counter = self.counter.wrapping_add(1);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiChannel {
    pub key_pressed_flags: [u8; 16],
    pub instrument: u8,
    pub instrument_bank: u8,
    pub pan: u8,
    pub effect_one_depth: u8,
    pub effect_three_depth: u8,
    pub channel_volume: u8,
    pub modified_volume: u8,
}

#[derive(Clone, Debug)]
pub struct MidiTrack {
    pub track_playing: bool,
    pub next_event_tick: u64,
    pub data_size: u32,
    pub running_status: u8,
    pub data: Arc<[u8]>,
    pub cursor: usize,
    pub loop_cursor: usize,
    pub loop_next_event_tick: u64,
}

impl Default for MidiTrack {
    fn default() -> Self {
        Self {
            track_playing: false,
            next_event_tick: 0,
            data_size: 0,
            running_status: 0,
            data: Arc::from([]),
            cursor: 0,
            loop_cursor: 0,
            loop_next_event_tick: 0,
        }
    }
}

/// TH09 `MidiOutput` parser, channel state and 1 ms sequencer.
#[derive(Clone, Debug)]
pub struct MidiOutput {
    pub file_data: [Option<Vec<u8>>; 32],
    pub active_file_index: i32,
    pub pending_long_message_headers: [Option<Vec<u8>>; 32],
    pub pending_long_message_header_cursor: i32,
    pub num_tracks: i32,
    pub file_format: u32,
    pub ticks_per_quarter_note: i32,
    pub microseconds_per_quarter_note: u32,
    pub elapsed_milliseconds_at_current_tempo: u64,
    pub elapsed_ticks_before_tempo_change: u64,
    pub tracks: Vec<MidiTrack>,
    pub channels: [MidiChannel; 16],
    pub note_transpose: i8,
    pub fade_out_volume_multiplier: f32,
    pub fade_out_last_set_volume: u32,
    pub volume_updates_suppressed: bool,
    pub fade_out_active: bool,
    pub fade_out_duration_ms: u32,
    pub fade_out_elapsed_ms: u32,
    pub tempo_at_loop_point: u32,
    pub elapsed_milliseconds_at_loop_point: u64,
    pub elapsed_ticks_at_loop_point: u64,
    pub timer: MidiTimer,
    pub dummy_timer: DummyMidiTimer,
    pub output_device: MidiDevice,
}

impl Default for MidiOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MidiOutput {
    fn drop(&mut self) {
        let _ = self.stop_playback();
        self.clear_tracks();
        for idx in 0..32 {
            self.release_file_data(idx);
        }
    }
}

impl MidiOutput {
    pub fn new() -> Self {
        Self {
            file_data: std::array::from_fn(|_| None),
            active_file_index: -1,
            pending_long_message_headers: std::array::from_fn(|_| None),
            pending_long_message_header_cursor: 0,
            num_tracks: 0,
            file_format: 0,
            ticks_per_quarter_note: 0,
            microseconds_per_quarter_note: 0,
            elapsed_milliseconds_at_current_tempo: 0,
            elapsed_ticks_before_tempo_change: 0,
            tracks: Vec::new(),
            channels: std::array::from_fn(|_| MidiChannel::default()),
            note_transpose: 0,
            fade_out_volume_multiplier: 0.0,
            fade_out_last_set_volume: 0,
            volume_updates_suppressed: false,
            fade_out_active: false,
            fade_out_duration_ms: 0,
            fade_out_elapsed_ms: 0,
            tempo_at_loop_point: 0,
            elapsed_milliseconds_at_loop_point: 0,
            elapsed_ticks_at_loop_point: 0,
            timer: MidiTimer::new(),
            dummy_timer: DummyMidiTimer::new(),
            output_device: MidiDevice::new(),
        }
    }

    pub fn ntohs(val: u16) -> u16 {
        u16::from_be_bytes(val.to_le_bytes())
    }

    pub fn ntohl(val: u32) -> u32 {
        u32::from_be_bytes(val.to_le_bytes())
    }

    /// `MidiOutput::SkipVariableLength`.
    pub fn skip_variable_length(data: &[u8], cursor: &mut usize) -> u32 {
        let mut length = 0u32;
        loop {
            let Some(&tmp) = data.get(*cursor) else {
                return length;
            };
            *cursor += 1;
            length = length.wrapping_mul(0x80).wrapping_add(u32::from(tmp & 0x7f));
            if tmp & 0x80 == 0 {
                return length;
            }
        }
    }

    fn read_file_data_bytes_impl(&mut self, idx: usize, data: Vec<u8>) -> i32 {
        if self.active_file_index == idx as i32 {
            let _ = self.stop_playback();
        }
        self.release_file_data(idx);
        if idx < 32 {
            self.file_data[idx] = Some(data);
            0
        } else {
            -1
        }
    }

    /// `MidiOutput::ReadFileData`: load a file into one of the 32 slots.
    pub fn read_file_data(&mut self, idx: usize, path: &str) -> i32 {
        if self.active_file_index == idx as i32 {
            let _ = self.stop_playback();
        }
        self.release_file_data(idx);
        match std::fs::read(path) {
            Ok(data) if idx < 32 => {
                self.file_data[idx] = Some(data);
                0
            }
            Ok(_) => -1,
            Err(_) => {
                log::error!("MIDI file could not be read: {path}");
                -1
            }
        }
    }

    pub fn load_file_data(&mut self, idx: usize, data: Vec<u8>) -> i32 {
        self.read_file_data_bytes_impl(idx, data)
    }

    /// `MidiOutput::ReleaseFileData`.
    pub fn release_file_data(&mut self, idx: usize) {
        if let Some(slot) = self.file_data.get_mut(idx) {
            *slot = None;
        }
    }

    /// `MidiOutput::ClearTracks`.
    pub fn clear_tracks(&mut self) {
        self.tracks.clear();
        self.num_tracks = 0;
    }

    /// `MidiOutput::ParseFile`: replace the active track list from slot `file_idx`.
    pub fn parse_file(&mut self, file_idx: usize) -> i32 {
        self.clear_tracks();
        let Some(bytes) = self.file_data.get(file_idx).and_then(Option::as_deref) else {
            return -1;
        };
        let song = match midi::parse(bytes) {
            Ok(song) => song,
            Err(e) => {
                log::error!("MIDI parse failed: {e}");
                return -1;
            }
        };
        self.apply_song(&song);
        self.active_file_index = file_idx as i32;
        0
    }

    fn apply_song(&mut self, song: &Song) {
        self.file_format = u32::from(song.format);
        self.ticks_per_quarter_note = i32::from(song.division);
        self.num_tracks = song.tracks.len() as i32;
        self.tracks = song
            .tracks
            .iter()
            .map(|data| MidiTrack {
                track_playing: true,
                data_size: data.len() as u32,
                data: data.clone(),
                ..MidiTrack::default()
            })
            .collect();
        self.microseconds_per_quarter_note = OPEN_TEMPO;
    }

    /// `MidiOutput::LoadFile`: parse slot 31 from a path, then release the
    /// temporary byte buffer.
    pub fn load_file(&mut self, path: &str) -> i32 {
        if self.read_file_data(0x1f, path) != 0 {
            return -1;
        }
        let _ = self.parse_file(0x1f);
        self.release_file_data(0x1f);
        0
    }

    pub fn load_file_bytes(&mut self, bytes: &[u8]) -> i32 {
        self.load_file_data(0x1f, bytes.to_vec());
        let result = self.parse_file(0x1f);
        self.release_file_data(0x1f);
        if result != 0 { -1 } else { 0 }
    }

    /// `MidiOutput::LoadTracks`: reset playback cursors and first deltas.
    pub fn load_tracks(&mut self) {
        self.fade_out_volume_multiplier = 1.0;
        self.fade_out_active = false;
        self.elapsed_milliseconds_at_current_tempo = 0;
        self.elapsed_ticks_before_tempo_change = 0;
        for track in &mut self.tracks {
            track.cursor = 0;
            track.loop_cursor = 0;
            track.track_playing = true;
            track.next_event_tick =
                u64::from(Self::skip_variable_length(&track.data, &mut track.cursor));
            track.loop_next_event_tick = 0;
        }
    }

    pub fn has_tracks(&self) -> bool {
        !self.tracks.is_empty()
    }

    /// `MidiOutput::Play`: rewind tracks, open device and start 1 ms timer.
    pub fn play(&mut self) -> i32 {
        if self.tracks.is_empty() {
            return -1;
        }
        self.load_tracks();
        let _ = self.output_device.open_device(MIDI_MAPPER);
        self.timer.start_timer_impl(1, 0);
        0
    }

    /// `MidiOutput::StopPlayback`.
    pub fn stop_playback(&mut self) -> i32 {
        if self.tracks.is_empty() {
            return -1;
        }
        for i in 0..32 {
            if self.pending_long_message_headers[i].is_some() {
                let _ = self.unprepare_header(i as i32);
            }
        }
        self.timer.stop_timer_impl();
        let _ = self.output_device.close();
        self.active_file_index = -1;
        0
    }

    /// `MidiOutput::UnprepareHeader`: release a pending SysEx header slot.
    pub fn unprepare_header(&mut self, index: i32) -> i32 {
        let Ok(index) = usize::try_from(index) else {
            return -1;
        };
        if index >= 32 || self.pending_long_message_headers[index].is_none() {
            return -1;
        }
        self.pending_long_message_headers[index] = None;
        0
    }

    /// `MidiOutput::SetFadeOut`.
    pub fn set_fade_out(&mut self, ms: u32) -> i32 {
        self.fade_out_volume_multiplier = 0.0;
        self.fade_out_duration_ms = ms;
        self.fade_out_elapsed_ms = 0;
        self.fade_out_active = true;
        0
    }

    fn playback_tick(&self) -> u64 {
        let tempo = u64::from(self.microseconds_per_quarter_note.max(1));
        self.elapsed_ticks_before_tempo_change
            + (self.elapsed_milliseconds_at_current_tempo
                * u64::from(self.ticks_per_quarter_note.max(0) as u32)
                * 1000)
                / tempo
    }

    /// `MidiOutput::OnTimerElapsed` (one 1 ms callback).
    pub fn on_timer_elapsed(&mut self, out: &mut impl Out) {
        let mut current_playback_tick = self.playback_tick();
        if self.fade_out_active {
            if self.fade_out_elapsed_ms < self.fade_out_duration_ms {
                self.fade_out_volume_multiplier = 1.0
                    - self.fade_out_elapsed_ms as f32 / self.fade_out_duration_ms as f32;
                if (self.fade_out_volume_multiplier * 128.0) as u32
                    != self.fade_out_last_set_volume
                {
                    self.fade_out_set_volume(0, out);
                }
                self.fade_out_last_set_volume = (self.fade_out_volume_multiplier * 128.0) as u32;
                self.fade_out_elapsed_ms += 1;
            } else {
                self.fade_out_volume_multiplier = 0.0;
                return;
            }
        }
        let mut track_loaded = false;
        for i in 0..self.tracks.len() {
            if self.tracks[i].track_playing {
                track_loaded = true;
                while self.tracks[i].track_playing {
                    if self.tracks[i].next_event_tick <= current_playback_tick {
                        self.process_msg(i, out);
                        current_playback_tick = self.playback_tick();
                        continue;
                    }
                    break;
                }
            }
        }
        self.elapsed_milliseconds_at_current_tempo += 1;
        if !track_loaded {
            self.load_tracks();
        }
    }

    /// `MidiOutput::ProcessMsg`: execute one SMF event from track `track_idx`.
    pub fn process_msg(&mut self, track_idx: usize, out: &mut impl Out) {
        let Some(track) = self.tracks.get(track_idx) else {
            return;
        };
        let data = track.data.clone();
        let mut cursor = track.cursor;
        let Some(&first) = data.get(cursor) else {
            self.tracks[track_idx].track_playing = false;
            return;
        };
        let mut status_byte = first;
        if status_byte < 0x80 {
            status_byte = self.tracks[track_idx].running_status;
        } else {
            cursor += 1;
        }
        let message_type = status_byte & 0xf0;
        let channel = usize::from(status_byte & 0x0f);
        let mut event_data1 = 0u8;
        let mut event_data2 = 0u8;

        if message_type == 0xf0 {
            if status_byte == 0xf0 {
                let slot = (self.pending_long_message_header_cursor.rem_euclid(32)) as usize;
                if self.pending_long_message_headers[slot].is_some() {
                    let _ = self.unprepare_header(slot as i32);
                }
                let event_len = Self::skip_variable_length(&data, &mut cursor) as usize;
                let end = cursor.saturating_add(event_len).min(data.len());
                let mut payload = Vec::with_capacity(end.saturating_sub(cursor) + 1);
                payload.push(0xf0);
                payload.extend_from_slice(&data[cursor..end]);
                cursor = end;
                let body = payload[1..].to_vec();
                self.pending_long_message_headers[slot] = Some(payload);
                out.sysex(&body);
                self.pending_long_message_header_cursor =
                    (self.pending_long_message_header_cursor + 1).rem_euclid(32);
            } else if status_byte == 0xff {
                let meta_type = data.get(cursor).copied().unwrap_or(0);
                cursor += usize::from(cursor < data.len());
                let event_len = Self::skip_variable_length(&data, &mut cursor) as usize;
                let end = cursor.saturating_add(event_len).min(data.len());
                match meta_type {
                    0x2f => {
                        self.tracks[track_idx].track_playing = false;
                        return;
                    }
                    0x51 => {
                        let tempo = u64::from(self.microseconds_per_quarter_note.max(1));
                        self.elapsed_ticks_before_tempo_change +=
                            self.elapsed_milliseconds_at_current_tempo
                                * u64::from(self.ticks_per_quarter_note.max(0) as u32)
                                * 1000
                                / tempo;
                        self.elapsed_milliseconds_at_current_tempo = 0;
                        self.microseconds_per_quarter_note = 0;
                        for &b in &data[cursor..end] {
                            self.microseconds_per_quarter_note = self
                                .microseconds_per_quarter_note
                                .wrapping_mul(0x100)
                                .wrapping_add(u32::from(b))
                                .wrapping_add(self.microseconds_per_quarter_note);
                        }
                    }
                    _ => {}
                }
                cursor = end;
            }
        } else {
            match message_type {
                0x80 | 0x90 | 0xa0 | 0xb0 | 0xe0 => {
                    event_data1 = data.get(cursor).copied().unwrap_or(0);
                    cursor += 1;
                    event_data2 = data.get(cursor).copied().unwrap_or(0);
                    cursor += 1;
                }
                0xc0 | 0xd0 => {
                    event_data1 = data.get(cursor).copied().unwrap_or(0);
                    cursor += 1;
                }
                _ => {}
            }
            match message_type {
                0x90 if event_data2 != 0 => {
                    event_data1 = (i32::from(event_data1) + i32::from(self.note_transpose)) as u8;
                    let byte = usize::from(event_data1 >> 3) & 15;
                    self.channels[channel].key_pressed_flags[byte] |=
                        1 << (event_data1 & 7);
                }
                0x90 | 0x80 => {
                    event_data1 = (i32::from(event_data1) + i32::from(self.note_transpose)) as u8;
                    let byte = usize::from(event_data1 >> 3) & 15;
                    self.channels[channel].key_pressed_flags[byte] &=
                        !(1 << (event_data1 & 7));
                }
                0xc0 => self.channels[channel].instrument = event_data1,
                0xb0 => match event_data1 {
                    0 => self.channels[channel].instrument_bank = event_data2,
                    7 => {
                        self.channels[channel].channel_volume = event_data2;
                        let adjusted = (f32::from(event_data2)
                            * self.fade_out_volume_multiplier)
                            as i32;
                        let adjusted = adjusted.clamp(0, 0x7f) as u8;
                        self.channels[channel].modified_volume = adjusted;
                        event_data2 = adjusted;
                    }
                    91 => self.channels[channel].effect_one_depth = event_data2,
                    93 => self.channels[channel].effect_three_depth = event_data2,
                    10 => self.channels[channel].pan = event_data2,
                    2 => {
                        self.tracks[track_idx].cursor = cursor;
                        for track in &mut self.tracks {
                            track.loop_cursor = track.cursor;
                            track.loop_next_event_tick = track.next_event_tick;
                        }
                        self.tempo_at_loop_point = self.microseconds_per_quarter_note;
                        self.elapsed_milliseconds_at_loop_point =
                            self.elapsed_milliseconds_at_current_tempo;
                        self.elapsed_ticks_at_loop_point =
                            self.elapsed_ticks_before_tempo_change;
                    }
                    4 => {
                        for track in &mut self.tracks {
                            track.cursor = track.loop_cursor;
                            track.next_event_tick = track.loop_next_event_tick;
                        }
                        self.microseconds_per_quarter_note = self.tempo_at_loop_point;
                        self.elapsed_milliseconds_at_current_tempo =
                            self.elapsed_milliseconds_at_loop_point;
                        self.elapsed_ticks_before_tempo_change =
                            self.elapsed_ticks_at_loop_point;
                        cursor = self.tracks[track_idx].cursor;
                    }
                    _ => {}
                },
                _ => {}
            }
            if status_byte < 0xf0 {
                out.short([status_byte, event_data1, event_data2]);
            }
        }
        self.tracks[track_idx].running_status = status_byte;
        let delta = Self::skip_variable_length(&data, &mut cursor);
        self.tracks[track_idx].cursor = cursor;
        self.tracks[track_idx].next_event_tick = self.tracks[track_idx]
            .next_event_tick
            .wrapping_add(u64::from(delta));
    }

    /// `MidiOutput::FadeOutSetVolume`: update channel volume controllers.
    pub fn fade_out_set_volume(&mut self, volume_offset: i32, out: &mut impl Out) {
        if self.volume_updates_suppressed {
            return;
        }
        for channel in 0..16usize {
            let status = (channel as u8).wrapping_add(0xb0);
            let value = (f32::from(self.channels[channel].channel_volume)
                * self.fade_out_volume_multiplier) as i32
                + volume_offset;
            let value = value.clamp(0, 127) as u8;
            out.short([status, 7, value]);
        }
    }

    /// `MidiOutput::PlayFile`: stop, parse slot `idx`, play.
    pub fn play_file(&mut self, idx: usize) {
        let _ = self.stop_playback();
        let _ = self.parse_file(idx);
        let _ = self.play();
    }

    /// `MidiPlaybackPathView::PlayPath`.
    pub fn play_path(&mut self, path: &str) {
        let _ = self.stop_playback();
        let _ = self.load_file(path);
        let _ = self.play();
    }

    pub fn dummy_timer_on_timer_elapsed(&mut self) {
        self.dummy_timer.on_timer_elapsed();
    }
}

/// Rustysynth output implementing the native `MidiDevice` sink.
pub struct Synth {
    synth: rustysynth::Synthesizer,
}

impl Synth {
    pub fn new(font: &Arc<rustysynth::SoundFont>, rate: u32) -> anyhow::Result<Self> {
        let settings = rustysynth::SynthesizerSettings::new(rate as i32);
        let synth = rustysynth::Synthesizer::new(font, &settings)
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(Self { synth })
    }

    pub fn reset_notes(&mut self) {
        self.synth.note_off_all(false);
    }

    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.synth.render(left, right);
    }
}

impl Out for Synth {
    fn short(&mut self, msg: [u8; 3]) {
        self.synth.process_midi_message(
            i32::from(msg[0] & 0x0f),
            i32::from(msg[0] & 0xf0),
            i32::from(msg[1]),
            i32::from(msg[2]),
        );
    }

    fn sysex(&mut self, data: &[u8]) {
        const RESETS: [&[u8]; 3] = [
            &[0x7e, 0x7f, 0x09, 0x01, 0xf7],
            &[0x41, 0x10, 0x42, 0x12, 0x40, 0x00, 0x7f, 0x00, 0x41, 0xf7],
            &[0x43, 0x10, 0x4c, 0x00, 0x00, 0x7e, 0x00, 0xf7],
        ];
        if RESETS.contains(&data) {
            self.synth.reset();
        }
    }
}

/// Sample-clock-driven 1 ms timer plus SoundFont synth and sequencer.
pub struct Player {
    pub synth: Synth,
    pub seq: MidiOutput,
    pub playing: bool,
    rate: u32,
    acc: u64,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Player {
    pub fn new(font: &Arc<rustysynth::SoundFont>, rate: u32) -> anyhow::Result<Self> {
        Ok(Self {
            synth: Synth::new(font, rate)?,
            seq: MidiOutput::new(),
            playing: false,
            rate,
            acc: 0,
            left: Vec::new(),
            right: Vec::new(),
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn load_and_play(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
        let _ = self.seq.stop_playback();
        self.playing = false;
        if self.seq.load_file_bytes(bytes) != 0 {
            return Err(anyhow::anyhow!("{}", MidiError::Track));
        }
        if self.seq.play() != 0 {
            return Err(anyhow::anyhow!("{}", MidiError::Track));
        }
        self.playing = self.seq.has_tracks();
        self.acc = 0;
        Ok(())
    }

    pub fn play(&mut self) {
        if self.seq.has_tracks() && self.seq.play() == 0 {
            self.playing = true;
        }
    }

    pub fn stop(&mut self) {
        let _ = self.seq.stop_playback();
        self.playing = false;
        self.synth.reset_notes();
    }

    pub fn fade_out_ms(&mut self, ms: u32) {
        let _ = self.seq.set_fade_out(ms);
    }

    pub fn render(&mut self, n: usize) -> (&[f32], &[f32]) {
        self.left.resize(n, 0.0);
        self.right.resize(n, 0.0);
        let mut done = 0;
        while done < n {
            let left_ms = (u64::from(self.rate) - self.acc).div_ceil(1000) as usize;
            let k = left_ms.clamp(1, n - done);
            self.synth.render(
                &mut self.left[done..done + k],
                &mut self.right[done..done + k],
            );
            self.acc += k as u64 * 1000;
            done += k;
            if self.acc >= u64::from(self.rate) {
                self.acc -= u64::from(self.rate);
                if self.playing {
                    self.seq.on_timer_elapsed(&mut self.synth);
                }
            }
        }
        (&self.left, &self.right)
    }
}

/// SoundFont lookup: `TH09_SOUNDFONT` / explicit path, then system dirs.
pub fn find_soundfont(
    configured: Option<&std::path::Path>,
    dirs: &[std::path::PathBuf],
) -> Option<std::path::PathBuf> {
    const PREFERRED: [&str; 3] = ["default.sf2", "FluidR3_GM.sf2", "GeneralUser.sf2"];
    if let Some(p) = configured {
        return Some(p.to_path_buf());
    }
    for d in dirs {
        if let Some(p) = PREFERRED.iter().map(|f| d.join(f)).find(|p| p.is_file()) {
            return Some(p);
        }
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        let mut sf2: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2")))
            .collect();
        sf2.sort();
        if let Some(p) = sf2.into_iter().next() {
            return Some(p);
        }
    }
    None
}

pub fn load_soundfont(path: &std::path::Path) -> anyhow::Result<Arc<rustysynth::SoundFont>> {
    let mut f = std::io::BufReader::new(
        std::fs::File::open(path)
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?,
    );
    let sf = rustysynth::SoundFont::new(&mut f)
        .map_err(|e| anyhow::anyhow!("{}: {e:?}", path.display()))?;
    Ok(Arc::new(sf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log {
        short: Vec<([u8; 3], u64)>,
        sysex: usize,
        now: u64,
    }

    impl Out for Log {
        fn short(&mut self, msg: [u8; 3]) {
            self.short.push((msg, self.now));
        }
        fn sysex(&mut self, _: &[u8]) {
            self.sysex += 1;
        }
    }

    fn smf(division: u16, events: &[(u32, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (d, e) in events {
            let mut v = vec![(*d & 0x7f) as u8];
            let mut delta = *d >> 7;
            while delta > 0 {
                v.insert(0, 0x80 | (delta & 0x7f) as u8);
                delta >>= 7;
            }
            body.extend(v);
            body.extend_from_slice(e);
        }
        let mut f = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        f.extend(division.to_be_bytes());
        f.extend(b"MTrk");
        f.extend((body.len() as u32).to_be_bytes());
        f.extend(body);
        f
    }

    fn tick_ms(seq: &mut MidiOutput, log: &mut Log, ms: usize) {
        for _ in 0..ms {
            seq.on_timer_elapsed(log);
            log.now += 1;
        }
    }

    #[test]
    fn ntohs_ntohl_and_vlq() {
        assert_eq!(MidiOutput::ntohs(0x3412), 0x1234);
        assert_eq!(MidiOutput::ntohl(0x7856_3412), 0x1234_5678);
        let data = [0x81, 0x00, 0x7f];
        let mut cursor = 0;
        assert_eq!(MidiOutput::skip_variable_length(&data, &mut cursor), 128);
        assert_eq!(cursor, 2);
        assert_eq!(MidiOutput::skip_variable_length(&data, &mut cursor), 127);
        assert_eq!(cursor, 3);
    }

    #[test]
    fn parse_events_tempo_running_status_channels_and_sysex() {
        let file = smf(
            480,
            &[
                (0, &[0xff, 0x51, 3, 0x07, 0xc9, 0x00]),
                (0, &[0xb0, 7, 100]),
                (0, &[0xb0, 0, 3]),
                (0, &[0xc0, 42]),
                (0, &[0x90, 60, 100]),
                (0, &[0xf0, 3, 0x7e, 0x7f, 0xf7]),
                (0, &[0x80, 60, 0]),
                (10, &[0xff, 0x2f, 0]),
            ],
        );
        let mut seq = MidiOutput::new();
        assert_eq!(seq.load_file_bytes(&file), 0);
        assert_eq!(seq.num_tracks, 1);
        assert_eq!(seq.active_file_index, 0x1f);
        assert_eq!(seq.microseconds_per_quarter_note, OPEN_TEMPO);
        assert_eq!(seq.file_data[0x1f], None);
        let mut out = Log::default();
        assert_eq!(seq.play(), 0);
        // Tempo byte fold quirk: 7·66049 + 201·257 + 0·257 = 514000.
        tick_ms(&mut seq, &mut out, 1);
        assert_eq!(seq.microseconds_per_quarter_note, 514_000);
        let msgs: Vec<[u8; 3]> = out.short.iter().map(|(m, _)| *m).collect();
        assert_eq!(
            msgs,
            vec![
                [0xb0, 7, 100],
                [0xb0, 0, 3],
                [0xc0, 42, 0],
                [0x90, 60, 100],
                [0x80, 60, 0],
            ]
        );
        assert_eq!(out.sysex, 1);
        assert_eq!(seq.channels[0].instrument, 42);
        assert_eq!(seq.channels[0].instrument_bank, 3);
        assert_eq!(seq.channels[0].channel_volume, 100);
        assert_eq!(seq.channels[0].modified_volume, 100);
        assert_eq!(seq.channels[0].key_pressed_flags[60 >> 3] & (1 << (60 & 7)), 0);
        assert!(seq.pending_long_message_headers[0].is_some());
        assert_eq!(seq.unprepare_header(0), 0);
        assert_eq!(seq.unprepare_header(0), -1);
        // Playback reaches the end-of-track and reloads tracks at the end.
        out.short.clear();
        tick_ms(&mut seq, &mut out, 600);
        assert_eq!(seq.fade_out_volume_multiplier, 1.0);
    }

    #[test]
    fn fade_out_and_channel_volume_scaling() {
        let file = smf(
            480,
            &[
                (0, &[0xb0, 7, 100]),
                (0, &[0xb0, 7, 100]),
                (100_000, &[0xff, 0x2f, 0]),
            ],
        );
        let mut seq = MidiOutput::new();
        seq.load_file_bytes(&file);
        let mut out = Log::default();
        seq.play();
        tick_ms(&mut seq, &mut out, 1);
        let msgs: Vec<[u8; 3]> = out.short.iter().map(|(m, _)| *m).collect();
        assert_eq!(msgs, vec![[0xb0, 7, 100], [0xb0, 7, 100]]);
        out.short.clear();
        seq.set_fade_out(10);
        tick_ms(&mut seq, &mut out, 1); // elapsed 0 -> mult 1, q 128
        assert_eq!(seq.fade_out_last_set_volume, 128);
        assert_eq!(out.short.len(), 16);
        assert_eq!(out.short[0].0, [0xb0, 7, 100]);
        out.short.clear();
        tick_ms(&mut seq, &mut out, 1); // elapsed 1 -> mult 0.9, q 115
        assert_eq!(out.short.len(), 16);
        assert_eq!(seq.fade_out_last_set_volume, 115);
        assert_eq!(out.short[0].0, [0xb0, 7, 90]);
        tick_ms(&mut seq, &mut out, 20); // fade reaches duration; returns early
        assert_eq!(seq.fade_out_volume_multiplier, 0.0);
        assert_eq!(seq.fade_out_elapsed_ms, 10);
        seq.volume_updates_suppressed = true;
        out.short.clear();
        seq.fade_out_set_volume(0, &mut out);
        assert!(out.short.is_empty());
    }

    #[test]
    fn loop_markers_restore_all_track_cursors_and_timing() {
        let file = smf(
            1000,
            &[
                (0, &[0xb0, 2, 0]),
                (0, &[0x90, 60, 100]),
                (0, &[0x80, 60, 0]),
                (120, &[0xb0, 4, 0]),
                (0, &[0xff, 0x2f, 0]),
            ],
        );
        let mut seq = MidiOutput::new();
        assert_eq!(seq.load_file_bytes(&file), 0);
        let mut out = Log::default();
        seq.play();
        tick_ms(&mut seq, &mut out, 125);
        let msgs: Vec<[u8; 3]> = out.short.iter().map(|(m, _)| *m).collect();
        assert_eq!(
            &msgs[..5],
            &[
                [0xb0, 2, 0],
                [0x90, 60, 100],
                [0x80, 60, 0],
                [0xb0, 4, 0],
                [0x90, 60, 100],
            ]
        );
        // Loop restoration replays note events from the CC2 checkpoint.
        assert!(seq.tracks[0].loop_cursor > 0);
        assert_eq!(seq.tempo_at_loop_point, 1_000_000);
    }

    #[test]
    fn midi_device_timer_and_playback_path_methods() {
        let mut dev = MidiDevice::new();
        assert_eq!(dev.close(), ZunResult::Error);
        assert!(!dev.open_device(MIDI_MAPPER));
        assert!(dev.handle);
        assert!(!dev.open_device(MIDI_MAPPER));
        assert!(!dev.send_short_msg(0x90, 60, 100));
        assert_eq!(dev.sent_short, vec![[0x90, 60, 100]]);
        assert!(!dev.send_long_msg(&[0xf0, 1, 0xf7]));
        assert_eq!(dev.sent_long.len(), 1);
        assert_eq!(dev.close(), ZunResult::Success);
        assert!(!dev.send_long_msg(&[0xf0]));
        assert_eq!(dev.close(), ZunResult::Error);

        let mut timer = MidiTimer::new();
        assert!(timer.stop_timer_impl());
        assert_eq!(timer.start_timer_impl(1, 0), 1);
        assert!(timer.running());
        timer.default_timer_callback();
        timer.start_timer();
        assert_eq!(timer.timer_id(), 16);
        timer.stop_timer();
        assert!(!timer.running());
        let mut dummy = DummyMidiTimer::new();
        dummy.on_timer_elapsed();
        dummy.on_timer_elapsed();
        assert_eq!(dummy.counter, 2);

        let mut seq = MidiOutput::new();
        assert_eq!(seq.play(), -1);
        assert_eq!(seq.stop_playback(), -1);
        seq.play_path("/nonexistent/file.mid");
        assert!(!seq.has_tracks());
    }
}
