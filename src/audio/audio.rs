//! Audio back end: streaming PCM BGM from `thbgm.dat` and the 54 mapped SFX
//! voices, mixed on a background producer feeding `oxisound-pulse`.

use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::audio::bgm::{Frame, Pcm, PcmWriter, RING_FRAMES};
use crate::formats::archive::Archive;
use crate::formats::thbgm::{self, Track};

const BGM_RATE: f64 = 44100.0;
const CHUNK: usize = crate::audio::bgm::BLOCK;
const RING: usize = RING_FRAMES;

/// DirectSound's minimum volume in hundredths of a decibel.
pub const DSBVOLUME_MIN: i32 = -10_000;
pub const S_OK: i32 = 0;
pub const S_FALSE: i32 = 1;

const AUDIO_DEBUG_HISTORY_LIMIT: usize = 96;
static AUDIO_DEBUG_HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
static AUDIO_STATUS: Mutex<Option<Result<String, String>>> = Mutex::new(None);

fn push_audio_history(history: &mut Vec<String>, line: String) {
    if history.len() >= AUDIO_DEBUG_HISTORY_LIMIT {
        history.remove(0);
    }
    history.push(line);
}

/// Records an audio diagnostic line for the startup failure report and, when
/// `TH09_AUDIO_DEBUG` is set, also prints it to `stderr`.
pub(crate) fn audio_debug(args: std::fmt::Arguments<'_>) {
    let line = args.to_string();
    push_audio_history(&mut lock(&AUDIO_DEBUG_HISTORY), line.clone());
    if std::env::var_os("TH09_AUDIO_DEBUG").is_some() {
        eprintln!("[audio] {line}");
    }
}

/// Returns the recent audio diagnostic history (oldest first, bounded).
pub(crate) fn recent_audio_debug() -> Vec<String> {
    lock(&AUDIO_DEBUG_HISTORY).clone()
}

fn set_audio_status(status: Result<String, String>) {
    *lock(&AUDIO_STATUS) = Some(status);
}

/// Result of opening the real-time audio stream, for startup diagnostics.
pub fn audio_status() -> Result<String, String> {
    lock(&AUDIO_STATUS)
        .clone()
        .unwrap_or_else(|| Err("audio backend not initialized".to_owned()))
}

pub const FADE_NONE: i32 = 0;
pub const FADE_OUT: i32 = 1;
pub const FADE_IN: i32 = 2;
pub const FADE_PARTIAL_IN: i32 = 3;
pub const FADE_PARTIAL_OUT: i32 = 4;

/// `SoundProcessView::SetVolume` background-volume curve: `1-(1-x)^2`.
pub fn bgm_volume_scale(bgm_volume: i32) -> f32 {
    let mut scale = bgm_volume as f32 / 100.0;
    if bgm_volume != 0 {
        scale = 1.0 - scale;
        scale *= scale;
        scale = 1.0 - scale;
    }
    scale
}

/// `SoundProcessView::SetVolume`: transform a relative volume (hundredths
/// of dB) through the configured BGM volume curve.
pub fn shape_bgm_volume_db(volume: i32, bgm_volume: i32) -> i32 {
    if bgm_volume == 0 {
        return DSBVOLUME_MIN;
    }
    let scale = bgm_volume_scale(bgm_volume);
    ((volume + 5000) as f32 * scale) as i32 - 5000
}

/// `SoundPlayer::ProcessQueues` SFX volume curve: `1-(1-x)^3`.
pub fn sfx_volume_scale(sfx_volume: i32) -> f32 {
    let mut scale = sfx_volume as f32 / 100.0;
    if sfx_volume != 0 {
        scale = 1.0 - scale;
        scale = scale * scale * scale;
        scale = 1.0 - scale;
    }
    scale
}

/// Transform an SFX table attenuation through the SFX volume curve.
pub fn shape_sfx_volume_db(volume: i32, sfx_volume: i32) -> i32 {
    if sfx_volume == 0 {
        return DSBVOLUME_MIN;
    }
    let scale = sfx_volume_scale(sfx_volume);
    ((volume + 5000) as f32 * scale) as i32 - 5000
}

/// `StreamingSoundProcessView` fade state machine (1/60 s ticks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamingFade {
    pub fade_type: i32,
    pub current_fade_progress: i32,
    pub total_fade: i32,
    /// Current `newVolume` argument passed to `SetVolume`.
    pub volume_db: i32,
}

impl StreamingFade {
    /// `StreamingSoundProcessView::FadeOut(seconds)`.
    pub fn fade_out(&mut self, seconds: f32) {
        self.fade_type = FADE_OUT;
        self.total_fade = (seconds * 60.0) as i32;
        self.current_fade_progress = self.total_fade;
    }

    /// `StreamingSoundProcessView::UpdateFadeOut`.
    pub fn update_fade_out(&mut self) -> i32 {
        if self.fade_type == FADE_OUT {
            self.current_fade_progress -= 1;
            if self.current_fade_progress <= 0 {
                self.fade_type = FADE_NONE;
                return S_FALSE;
            }
            self.volume_db =
                self.current_fade_progress * 5000 / self.total_fade - 5000;
        }
        S_OK
    }

    /// `StreamingSoundProcessView::UpdateFadeIn`.
    pub fn update_fade_in(&mut self) -> i32 {
        if self.fade_type == FADE_IN {
            self.current_fade_progress -= 1;
            if self.current_fade_progress <= 0 {
                self.fade_type = FADE_NONE;
                return S_FALSE;
            }
            self.volume_db =
                0 - self.current_fade_progress * 5000 / self.total_fade;
        }
        S_OK
    }

    /// `StreamingSoundProcessView::UpdatePartialFadeIn`.
    pub fn update_partial_fade_in(&mut self) -> i32 {
        if self.fade_type == FADE_PARTIAL_IN {
            self.current_fade_progress -= 1;
            if self.current_fade_progress <= 0 {
                self.fade_type = FADE_NONE;
                return S_FALSE;
            }
            self.volume_db =
                0 - self.current_fade_progress * 1000 / self.total_fade;
        }
        S_OK
    }

    /// `StreamingSoundProcessView::UpdatePartialFadeOut`.
    pub fn update_partial_fade_out(&mut self) -> i32 {
        if self.fade_type == FADE_PARTIAL_OUT {
            self.current_fade_progress -= 1;
            if self.current_fade_progress <= 0 {
                self.fade_type = FADE_NONE;
                return S_FALSE;
            }
            self.volume_db =
                self.current_fade_progress * 1000 / self.total_fade - 1000;
        }
        S_OK
    }

    /// `SoundPlayer::UpdateFades` order: out, in, partial-out, partial-in.
    pub fn update_fades(&mut self) -> i32 {
        let mut result = self.update_fade_out();
        result |= self.update_fade_in();
        result |= self.update_partial_fade_out();
        result |= self.update_partial_fade_in();
        result
    }
}

/// 54 TH09 sound-effect slots mapping onto 39 loaded WAV buffers.
/// Each entry is (buffer slot, DirectSound attenuation in 1/100 dB).
pub const SOUND_BUFFER_IDX_VOL: [(u8, i16); 54] = [
    (0, -2100), (0, -2400), (1, -1600), (1, -1900), (2, -1500), (3, -1100),
    (4, -1100), (5, -1900), (6, -2200), (7, -2400), (8, -1500), (9, -1500),
    (10, -1800), (11, -1800), (12, -1100), (5, -1100), (13, -1300),
    (14, -1400), (15, -1300), (0, -1900), (16, -1080), (0, -1900),
    (5, -900), (6, -1800), (7, -1800), (17, -1100), (18, -1300),
    (19, -1500), (20, -500), (0, -1900), (21, -1100), (38, -300),
    (21, -1200), (17, -500), (22, -800), (23, -800), (0, -1900),
    (24, -1100), (25, -300), (26, -200), (27, 0), (27, -600), (8, -400),
    (28, -1000), (29, -1000), (30, -400), (31, -700), (32, -700),
    (33, -350), (34, -500), (35, -900), (36, -900), (37, -900), (12, -500),
];

/// The 39 unique WAV members loaded by `InitSoundBuffers`.
pub const SFX_FILES: [&str; 39] = [
    "se_plst00.wav", "se_enep00.wav", "se_pldead00.wav", "se_power0.wav",
    "se_power1.wav", "se_tan00.wav", "se_tan01.wav", "se_tan02.wav",
    "se_ok00.wav", "se_cancel00.wav", "se_select00.wav", "se_gun00.wav",
    "se_cat00.wav", "se_lazer00.wav", "se_lazer01.wav", "se_enep01.wav",
    "se_damage00.wav", "se_kira00.wav", "se_kira01.wav", "se_kira02.wav",
    "se_extend.wav", "se_graze.wav", "se_pause.wav", "se_cardget.wav",
    "se_damage01.wav", "se_timeout2.wav", "se_invalid.wav", "se_slash.wav",
    "se_charge00.wav", "se_charge01b.wav", "se_exattack.wav", "se_eterase.wav",
    "se_gosp.wav", "se_life1.wav", "se_playerdead.wav", "se_chargeup.wav",
    "se_warning.wav", "se_timestop0.wav", "se_powerup.wav",
];

/// The 19 BGM entries: (track id, archive WAV base name, sound-player slot,
/// unlock index). Original `g_SupervisorMusicTracks` at `SupervisorRuntime.cpp`.
pub const MUSIC_TRACKS: [(i32, &str, i32, u8); 19] = [
    (0, "th09_00.wav", -1, 0),
    (2, "th09_01.wav", 0, 1),
    (3, "th09_00b.wav", 1, 2),
    (4, "th09_02.wav", 2, 3),
    (5, "th07_10_b.wav", 3, 4),
    (6, "th08_12.wav", 4, 5),
    (7, "th09_05.wav", 5, 6),
    (8, "th07_09.wav", 6, 7),
    (9, "th09_07.wav", 7, 8),
    (10, "th09_10.wav", 8, 9),
    (11, "th09_13.wav", 9, 12),
    (12, "th09_08_2.wav", 10, 10),
    (13, "th09_12.wav", 11, 11),
    (14, "th09_09.wav", 12, 13),
    (15, "th09_11.wav", 13, 14),
    (1, "th09_00c.wav", -1, 15),
    (18, "th09_15.wav", -1, 16),
    (16, "th09_14.wav", -1, 17),
    (17, "th09_17.wav", -1, 18),
];

/// The playing BGM model (DirectSound streaming ring semantics).
struct Music {
    samples: Arc<Pcm>,
    loop_start: usize,
    chunks: [u64; 16],
    refill: usize,
    file: u64,
    cursor: f64,
}

impl Music {
    fn new(samples: Arc<Pcm>, loop_start: usize) -> Self {
        Self {
            samples,
            loop_start,
            chunks: std::array::from_fn(|k| (k * CHUNK) as u64),
            refill: 0,
            file: RING as u64,
            cursor: 0.0,
        }
    }
    fn track_frame(&self, s: u64) -> usize {
        let n = self.samples.len() as u64;
        if s < n {
            return s as usize;
        }
        let ls = (self.loop_start as u64).min(n.saturating_sub(1));
        let span = n.saturating_sub(ls).max(1);
        (ls + (s - n) % span) as usize
    }
    fn ring_sample(&self, r: usize) -> [f32; 2] {
        let r = r % RING;
        let s = self.samples.get(self.track_frame(self.chunks[r / CHUNK] + (r % CHUNK) as u64));
        [f32::from(s[0]) / 32768.0, f32::from(s[1]) / 32768.0]
    }
    fn notify(&mut self, entered: usize) {
        if entered == self.refill {
            return;
        }
        self.chunks[self.refill] = self.file;
        self.file += CHUNK as u64;
        self.refill = (self.refill + 1) % 16;
    }
    fn next(&mut self, step: f64) -> (f32, f32) {
        let i = self.cursor as usize;
        let t = (self.cursor - i as f64) as f32;
        let (a, b) = (self.ring_sample(i), self.ring_sample(i + 1));
        self.cursor += step;
        let k = self.cursor as usize / CHUNK;
        if k != i / CHUNK {
            self.notify(k % 16);
        }
        if self.cursor >= RING as f64 {
            self.cursor -= RING as f64;
        }
        (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
    }
}

pub struct Wave {
    samples: Vec<[f32; 2]>,
    rate: f64,
}

fn le_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(offset..offset.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn le_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

struct WavFormat {
    channels: usize,
    sample_rate: u32,
    bits: u16,
}

/// Read a RIFF/WAVE PCM (8/16-bit, mono/stereo) buffer without external crates.
pub fn parse_wav(data: &[u8]) -> Result<Wave> {
    anyhow::ensure!(
        data.len() >= 12 && data.get(..4) == Some(b"RIFF") && data.get(8..12) == Some(b"WAVE"),
        "invalid wav header"
    );
    let mut format: Option<WavFormat> = None;
    let mut pcm_range: Option<(usize, usize)> = None;
    let mut pos = 12usize;
    while pos.saturating_add(8) <= data.len() {
        let Some(chunk_size) = le_u32(data, pos + 4).map(|v| v as usize) else {
            break;
        };
        let start = pos + 8;
        let end = start
            .checked_add(chunk_size)
            .filter(|&end| end <= data.len())
            .ok_or_else(|| anyhow::anyhow!("truncated wav chunk"))?;
        match data.get(pos..pos + 4) {
            Some(b"fmt ") => {
                anyhow::ensure!(chunk_size >= 16, "truncated wav fmt chunk");
                let tag = le_u16(data, start).unwrap_or(0);
                let channels = usize::from(le_u16(data, start + 2).unwrap_or(0));
                let sample_rate = le_u32(data, start + 4).unwrap_or(0);
                let bits = le_u16(data, start + 14).unwrap_or(0);
                let is_pcm = tag == 1
                    || (tag == 0xFFFE
                        && chunk_size >= 40
                        && le_u16(data, start + 24) == Some(1));
                anyhow::ensure!(
                    is_pcm,
                    "unsupported wav format tag {tag}/{channels}/{bits}"
                );
                anyhow::ensure!(
                    (1..=2).contains(&channels) && (bits == 8 || bits == 16),
                    "unsupported wav format int/{channels}/{bits}"
                );
                if format.is_none() {
                    format = Some(WavFormat {
                        channels,
                        sample_rate,
                        bits,
                    });
                }
            }
            Some(b"data") if pcm_range.is_none() => {
                pcm_range = Some((start, end));
            }
            _ => {}
        }
        pos = end.saturating_add(chunk_size & 1);
    }
    let format = format.ok_or_else(|| anyhow::anyhow!("wav missing fmt chunk"))?;
    let (start, end) = pcm_range.ok_or_else(|| anyhow::anyhow!("wav missing data chunk"))?;
    let bytes = data
        .get(start..end)
        .ok_or_else(|| anyhow::anyhow!("truncated wav data chunk"))?;
    let frame_bytes = format.channels * usize::from(format.bits / 8);
    let mut samples = Vec::with_capacity(bytes.len() / frame_bytes.max(1));
    if format.bits == 8 {
        for frame in bytes.chunks_exact(frame_bytes) {
            let left = f32::from(i16::from(frame[0]) - 128) / 128.0;
            let right = if format.channels == 2 {
                f32::from(i16::from(frame[1]) - 128) / 128.0
            } else {
                left
            };
            samples.push([left, right]);
        }
    } else {
        for frame in bytes.chunks_exact(frame_bytes) {
            let left = f32::from(i16::from_le_bytes([frame[0], frame[1]])) / 32768.0;
            let right = if format.channels == 2 {
                f32::from(i16::from_le_bytes([frame[2], frame[3]])) / 32768.0
            } else {
                left
            };
            samples.push([left, right]);
        }
    }
    Ok(Wave {
        samples,
        rate: f64::from(format.sample_rate),
    })
}

#[derive(Default, Clone)]
struct Voice {
    wave: Option<Arc<Wave>>,
    pos: f64,
    gain: [f32; 2],
    playing: bool,
}

fn db_gain(db: i32) -> f32 {
    if db <= -10000 {
        0.0
    } else {
        10f32.powf(db as f32 / 2000.0)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn render_guarded(mixer: &Mutex<Mixer>, out: &mut [f32], channels: usize) {
    let mut m = lock(mixer);
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| m.render(out, channels))).is_err() {
        out.fill(0.0);
    }
}

#[derive(Default)]
struct Mixer {
    voices: Vec<Voice>,
    music: Option<Music>,
    generation: u32,
    out_rate: f64,
    bgm_volume: u8,
    sfx_volume: u8,
    bgm_fade: StreamingFade,
    bgm_fade_accum: f32,
    bgm_ended: bool,
    stopped: bool,
    midi: Option<crate::audio::midi::Player>,
    font: Option<Arc<rustysynth::SoundFont>>,
}

impl Mixer {
    /// The MIDI player for the current output rate, recreated from the
    /// SoundFont when the device rate changes.
    fn midi(&mut self) -> Option<&mut crate::audio::midi::Player> {
        let rate = self.out_rate as u32;
        if self.midi.as_ref().is_none_or(|p| p.rate() != rate) {
            let font = self.font.as_ref()?.clone();
            let mut player = match crate::audio::midi::Player::new(&font, rate) {
                Ok(player) => player,
                Err(e) => {
                    log::warn!("midi synth: {e:#}");
                    self.font = None;
                    return None;
                }
            };
            if let Some(old) = self.midi.take() {
                player.seq = old.seq;
                player.playing = old.playing;
            }
            self.midi = Some(player);
        }
        self.midi.as_mut()
    }

    fn stop_midi(&mut self) {
        if let Some(player) = self.midi.as_mut() {
            player.stop();
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let step = BGM_RATE / self.out_rate;
        let tick = (self.out_rate / 60.0) as f32;
        let frames = out.len() / channels;
        if self.midi.is_some() {
            self.midi();
        }
        let midi = self.midi.as_mut().map(|p| p.render(frames));
        let mut bgm_gain = db_gain(shape_bgm_volume_db(
            self.bgm_fade.volume_db,
            i32::from(self.bgm_volume),
        ));
        for (frame_index, fr) in out.chunks_exact_mut(channels).enumerate() {
            if self.bgm_fade.fade_type != FADE_NONE {
                self.bgm_fade_accum += 1.0;
                while self.bgm_fade_accum >= tick {
                    self.bgm_fade_accum -= tick;
                    let fade_type = self.bgm_fade.fade_type;
                    let status = self.bgm_fade.update_fades();
                    if fade_type == FADE_OUT && status & S_FALSE != 0 {
                        self.bgm_ended = true;
                    }
                }
                bgm_gain = db_gain(shape_bgm_volume_db(
                    self.bgm_fade.volume_db,
                    i32::from(self.bgm_volume),
                ));
            }
            let (mut l, mut r) = if !self.stopped && !self.bgm_ended {
                match &mut self.music {
                    Some(m) if !m.samples.is_empty() => m.next(step),
                    _ => (0.0, 0.0),
                }
            } else {
                (0.0, 0.0)
            };
            l *= bgm_gain;
            r *= bgm_gain;
            if let Some((midi_left, midi_right)) = midi
                && let (Some(&ml), Some(&mr)) = (
                    midi_left.get(frame_index),
                    midi_right.get(frame_index),
                )
            {
                l += ml;
                r += mr;
            }
            for vc in self.voices.iter_mut().filter(|v| v.playing) {
                let Some(w) = &vc.wave else { continue };
                let i = vc.pos as usize;
                if i >= w.samples.len() {
                    vc.playing = false;
                    continue;
                }
                let a = w.samples[i];
                let b = w.samples[(i + 1).min(w.samples.len() - 1)];
                let t = (vc.pos - i as f64) as f32;
                let s = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                l += s[0] * vc.gain[0];
                r += s[1] * vc.gain[1];
                vc.pos += w.rate / self.out_rate;
            }
            if channels > 1 {
                fr[0] = l.clamp(-1.0, 1.0);
                fr[1] = r.clamp(-1.0, 1.0);
            } else {
                fr[0] = ((l + r) * 0.5).clamp(-1.0, 1.0);
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AudioConfig {
    pub no_audio: bool,
}

pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
    stream: Option<Box<dyn OutputStream>>,
    lost: Arc<AtomicBool>,
    started: bool,
    shutting_down: bool,
    no_audio: bool,
    retry_at: Option<std::time::Instant>,
    tracks: Vec<Track>,
    bgm_path: Option<PathBuf>,
    open_stream: OpenStream,
    midi_files: HashMap<String, Arc<[u8]>>,
    loaded_sfx: usize,
}

impl Audio {
    pub fn new(cfg: AudioConfig) -> Self {
        let no_audio = cfg.no_audio || std::env::var_os("TH09_NO_AUDIO").is_some();
        let mixer = Arc::new(Mutex::new(Mixer {
            voices: vec![Voice::default(); 54],
            out_rate: BGM_RATE,
            bgm_volume: 100,
            sfx_volume: 100,
            ..Default::default()
        }));
        if !no_audio {
            let configured = std::env::var_os("TH09_SOUNDFONT").map(PathBuf::from);
            let dirs = crate::startup::soundfont_dirs();
            if let Some(path) = crate::audio::midi::find_soundfont(
                configured.as_deref(),
                &dirs,
            ) {
                match crate::audio::midi::load_soundfont(&path) {
                    Ok(font) => {
                        log::info!("midi: soundfont {}", path.display());
                        lock(&mixer).font = Some(font);
                    }
                    Err(e) => log::warn!("midi: {e:#}"),
                }
            } else {
                log::info!("midi: no SoundFont found (set TH09_SOUNDFONT); MIDI mode stays silent");
            }
        }
        if no_audio {
            set_audio_status(Err("disabled by TH09_NO_AUDIO".to_owned()));
            audio_debug(format_args!("audio disabled by TH09_NO_AUDIO"));
        }
        Self {
            mixer,
            stream: None,
            lost: Arc::new(AtomicBool::new(false)),
            started: false,
            shutting_down: false,
            no_audio,
            retry_at: None,
            tracks: Vec::new(),
            bgm_path: None,
            open_stream,
            midi_files: HashMap::new(),
            loaded_sfx: 0,
        }
    }

    /// Load `bgm/thbgm.fmt` (from the archive), locate `thbgm.dat`, and
    /// collect archive `.mid` members for MIDI music mode.
    pub fn init_bgm(&mut self, archive: &Archive, bgm_path: Option<PathBuf>) {
        self.bgm_path = bgm_path;
        audio_debug(format_args!(
            "init_bgm: thbgm.dat present={}",
            self.bgm_path.is_some()
        ));
        match archive.read("bgm/thbgm.fmt") {
            Ok(data) => {
                self.tracks = thbgm::parse_fmt(&data);
                audio_debug(format_args!(
                    "init_bgm: thbgm.fmt loaded {} tracks",
                    self.tracks.len()
                ));
            }
            Err(e) => {
                audio_debug(format_args!("init_bgm: thbgm.fmt failed: {e}"));
                log::warn!("bgm/thbgm.fmt: {e}");
            }
        }
        let mut midi_files = HashMap::new();
        for entry in archive.entries() {
            let base = entry
                .name
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&entry.name);
            if !base.to_ascii_lowercase().ends_with(".mid") {
                continue;
            }
            match archive.read(&entry.name) {
                Ok(data) => {
                    midi_files.insert(
                        base.to_ascii_lowercase(),
                        Arc::<[u8]>::from(data),
                    );
                }
                Err(e) => log::warn!("midi {}: {e}", entry.name),
            }
        }
        self.midi_files = midi_files;
    }

    /// Apply the 0..100 BGM/SFX volume settings from `GameConfiguration`.
    pub fn set_volumes(&mut self, bgm: u8, sfx: u8) {
        let mut m = lock(&self.mixer);
        m.bgm_volume = bgm.min(100);
        m.sfx_volume = sfx.min(100);
    }

    pub fn bgm_track_count(&self) -> usize {
        self.tracks.len()
    }

    pub fn load_se(&mut self, archive: &Archive) {
        let mut waves: HashMap<&str, Option<Arc<Wave>>> = HashMap::new();
        let mut voices = Vec::with_capacity(54);
        for &(slot, _vol) in &SOUND_BUFFER_IDX_VOL {
            let name = SFX_FILES[slot as usize];
            let wave = waves
                .entry(name)
                .or_insert_with(|| match archive.read(name) {
                    Ok(data) => match parse_wav(&data) {
                        Ok(w) => {
                            audio_debug(format_args!(
                                "sfx decoded {name}: frames={} rate={}",
                                w.samples.len(),
                                w.rate
                            ));
                            Some(Arc::new(w))
                        }
                        Err(e) => {
                            audio_debug(format_args!("sfx decode failed {name}: {e:#}"));
                            log::warn!("{name}: {e:#}");
                            None
                        }
                    },
                    Err(e) => {
                        audio_debug(format_args!("sfx read failed {name}: {e}"));
                        log::warn!("{name}: {e}");
                        None
                    }
                })
                .clone();
            voices.push(Voice {
                wave,
                ..Voice::default()
            });
        }
        self.loaded_sfx = waves.values().filter(|wave| wave.is_some()).count();
        audio_debug(format_args!(
            "load_se: decoded {} of {} SFX files",
            self.loaded_sfx,
            SFX_FILES.len()
        ));
        lock(&self.mixer).voices = voices;
    }

    pub fn sfx_clip_count(&self) -> usize {
        self.loaded_sfx
    }

    /// `SoundPlayer::PlaySoundByIdx(idx, pan)`: slot volume defaults to the
    /// per-index attenuation table when `volume` is None.
    pub fn play_sound_now(&mut self, id: usize, pan: i32, volume: Option<i32>) {
        self.reopen_if_lost(std::time::Instant::now());
        let Some(&(_, table_vol)) = SOUND_BUFFER_IDX_VOL.get(id) else {
            return;
        };
        let vol = volume.unwrap_or(i32::from(table_vol));
        let mut m = lock(&self.mixer);
        let g = db_gain(shape_sfx_volume_db(vol, i32::from(m.sfx_volume)));
        let Some(v) = m.voices.get_mut(id) else {
            return;
        };
        let pan = pan.clamp(-10000, 10000);
        v.gain = [g * db_gain(-pan.max(0)), g * db_gain(pan.min(0))];
        v.pos = 0.0;
        v.playing = v.wave.is_some();
        log::trace!("se idx {id} pan {pan} vol {vol} playing={}", v.playing);
    }

    /// Play the WAV track whose basename matches `wav_name` (e.g. `th09_01.wav`).
    pub fn play_bgm_by_name(&mut self, wav_name: &str) {
        let Some(track) = self
            .tracks
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(wav_name))
            .cloned()
        else {
            audio_debug(format_args!("play_bgm: {wav_name} not in thbgm.fmt"));
            log::warn!("bgm: {wav_name} not in thbgm.fmt");
            return;
        };
        self.play_track(track);
    }

    /// Play the track for a `SupervisorMusicTracks` id.
    pub fn play_music_id(&mut self, id: i32) {
        let Some((_, wav, _, _)) = MUSIC_TRACKS.iter().find(|(tid, ..)| *tid == id) else {
            log::warn!("music id {id}: unknown");
            return;
        };
        self.play_bgm_by_name(wav);
    }

    /// `Supervisor::PlayMusic` MIDI mode: convert the table WAV name to its
    /// archive `.mid` counterpart and play it through the MIDI sequencer.
    pub fn play_midi_id(&mut self, id: i32) {
        let Some((_, wav, _, _)) = MUSIC_TRACKS.iter().find(|(tid, ..)| *tid == id) else {
            log::warn!("music id {id}: unknown");
            return;
        };
        let midi = match wav.strip_suffix(".wav") {
            Some(stem) => format!("{stem}.mid"),
            None => wav.to_string(),
        };
        self.play_midi_name(&midi);
    }

    pub fn play_midi_name(&mut self, midi_name: &str) {
        let Some(bytes) = self
            .midi_files
            .get(&midi_name.to_ascii_lowercase())
            .cloned()
        else {
            log::warn!("midi: {midi_name} not in archive");
            return;
        };
        let mut m = lock(&self.mixer);
        m.generation += 1;
        m.music = None;
        m.stopped = false;
        m.bgm_ended = false;
        m.bgm_fade = StreamingFade::default();
        m.bgm_fade_accum = 0.0;
        if let Some(player) = m.midi() {
            if let Err(e) = player.load_and_play(bytes.as_ref()) {
                log::warn!("midi: {midi_name}: {e:#}");
            }
        } else {
            log::warn!("midi: no SoundFont; {midi_name} cannot play");
        }
    }

    pub fn fade_out_midi(&mut self, ms: u32) {
        if let Some(player) = lock(&self.mixer).midi() {
            player.fade_out_ms(ms);
        }
    }

    fn play_track(&mut self, t: Track) {
        audio_debug(format_args!(
            "play_bgm: {} offset={} length={} loop={}",
            t.name,
            t.offset,
            t.length_frames(),
            t.loop_start_frame()
        ));
        if self.no_audio {
            audio_debug(format_args!("play_bgm: ignored because audio is disabled"));
            return;
        }
        let Some(path) = self.bgm_path.clone() else {
            audio_debug(format_args!("play_bgm: thbgm.dat not found; running without BGM"));
            log::info!("bgm: thbgm.dat not found; running without BGM");
            return;
        };
        let generation = {
            let mut m = lock(&self.mixer);
            m.stop_midi();
            m.generation += 1;
            m.music = None;
            m.stopped = false;
            m.bgm_ended = false;
            m.bgm_fade = StreamingFade::default();
            m.bgm_fade_accum = 0.0;
            m.generation
        };
        let mixer = self.mixer.clone();
        let job = move || {
            let t0 = std::time::Instant::now();
            let pcm = Pcm::new(t.length_frames());
            let (name, loop_start, first) = (t.name.clone(), t.loop_start_frame(), RING.min(t.length_frames()));
            let name_for_thread = name.clone();
            let mut started = false;
            let m2 = mixer.clone();
            let mut w = PcmWriter::with(pcm.clone(), move |p, ready| {
                if !started {
                    if ready < first {
                        return lock(&m2).generation == generation;
                    }
                    let mut m = lock(&m2);
                    if m.generation != generation {
                        return false;
                    }
                    m.music = Some(Music::new(p.clone(), loop_start));
                    started = true;
                    log::info!("bgm {name_for_thread}: first {ready} frames after {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
                    return true;
                }
                Arc::strong_count(p) > 1
            });
            match crate::audio::bgm::stream_file(&path, t.offset, t.length_frames(), &mut w) {
                Ok(()) => log::info!("bgm {name}: {} frames ready", pcm.ready()),
                Err(e) => log::warn!("bgm {name}: {e}"),
            }
        };
        std::thread::spawn(job);
    }

    pub fn stop_bgm(&mut self) {
        audio_debug(format_args!("stop_bgm"));
        let mut m = lock(&self.mixer);
        m.stopped = true;
        m.bgm_fade.fade_type = FADE_NONE;
        if let Some(music) = &mut m.music {
            music.cursor = 0.0;
        }
        m.stop_midi();
    }

    pub fn pause_bgm(&mut self, paused: bool) {
        audio_debug(format_args!("pause_bgm paused={paused}"));
        lock(&self.mixer).stopped = paused;
    }

    /// `Supervisor::FadeOutMusic`: `StreamingSoundProcessView::FadeOut`
    /// schedules the native 60 Hz fade using the BGM volume curve.
    pub fn fade_out_bgm(&mut self, seconds: f32) {
        audio_debug(format_args!("fade_out_bgm {seconds}s"));
        let mut m = lock(&self.mixer);
        m.bgm_fade.fade_out(seconds);
        m.bgm_fade_accum = 0.0;
    }

    pub fn release_bgm(&mut self) {
        audio_debug(format_args!("release_bgm"));
        let mut m = lock(&self.mixer);
        m.stop_midi();
        m.generation += 1;
        m.music = None;
        m.bgm_fade = StreamingFade::default();
        m.bgm_fade_accum = 0.0;
        m.bgm_ended = false;
    }

    /// Stop the mixer and join the output thread, discarding queued audio so
    /// the PulseAudio stream closes cleanly on program exit.
    pub fn shutdown(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        {
            let mut m = lock(&self.mixer);
            m.stopped = true;
            m.bgm_fade.fade_type = FADE_NONE;
            m.bgm_ended = false;
            m.music = None;
            m.generation = m.generation.wrapping_add(1);
            m.stop_midi();
        }
        if let Some(stream) = self.stream.as_mut() {
            stream.shutdown();
        }
        self.stream = None;
        self.started = false;
    }

    pub fn ensure_started(&mut self) {
        if !self.started && !self.shutting_down {
            self.open();
        }
    }

    fn reopen_if_lost(&mut self, now: std::time::Instant) {
        if self.no_audio
            || self.shutting_down
            || !self.started
            || (self.stream.is_some() && !self.lost.load(Ordering::Relaxed))
            || self.retry_at.is_some_and(|t| now < t)
        {
            return;
        }
        self.retry_at = Some(now + std::time::Duration::from_secs(1));
        self.stream = None;
        self.open();
    }

    fn open(&mut self) {
        if self.no_audio || self.shutting_down {
            if self.no_audio {
                self.started = true;
                set_audio_status(Err("disabled by TH09_NO_AUDIO".to_owned()));
            }
            return;
        }
        let runtime_dir =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "<unset>".to_owned());
        audio_debug(format_args!(
            "opening default Pulse/PipeWire sink (XDG_RUNTIME_DIR={runtime_dir})"
        ));
        self.lost.store(false, Ordering::Relaxed);
        match (self.open_stream)(self.mixer.clone(), self.lost.clone()) {
            Ok(s) => {
                self.stream = Some(s);
                self.started = true;
                set_audio_status(Ok(
                    "PipeWire/PulseAudio via oxisound-pulse (44.1 kHz stereo)".to_owned(),
                ));
                audio_debug(format_args!("audio thread started"));
            }
            Err(e) => {
                let message = format!("Pulse/PipeWire open failed: {e:#}");
                set_audio_status(Err(message.clone()));
                audio_debug(format_args!("{message}"));
                log::warn!("audio disabled: {e:#}");
            }
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.shutdown();
    }
}

trait OutputStream: Send {
    /// Stop the producer thread and flush pending audio before dropping.
    fn shutdown(&mut self) {}
}
struct PulseStream {
    stop: Arc<AtomicBool>,
    graceful: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl PulseStream {
    fn finish(&mut self, graceful: bool) {
        if graceful {
            self.graceful.store(true, Ordering::Release);
        }
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
impl OutputStream for PulseStream {
    fn shutdown(&mut self) {
        self.finish(true);
    }
}
impl Drop for PulseStream {
    fn drop(&mut self) {
        self.finish(false);
    }
}

type OpenStream = fn(Arc<Mutex<Mixer>>, Arc<AtomicBool>) -> Result<Box<dyn OutputStream>>;

fn open_stream(mixer: Arc<Mutex<Mixer>>, lost: Arc<AtomicBool>) -> Result<Box<dyn OutputStream>> {
    use oxisound_core::{OutputStream as _, OxiSoundError, StreamConfig};
    use oxisound_pulse::{PulseDevice, PulseDeviceRole};
    let rate = 44_100u32;
    let channels = 2usize;
    let chunk_frames = 512usize;
    let config = StreamConfig::builder()
        .sample_rate(rate)
        .channels(channels as u16)
        .buffer_size(chunk_frames as u32)
        .buffer_capacity_secs(0.08)
        .build();
    let device = PulseDevice::open_default(PulseDeviceRole::Sink, crate::app::WINDOW_TITLE)
        .map_err(|e| anyhow::anyhow!("oxisound-pulse open: {e}"))?;
    let mut stream = device
        .open_output_concrete(config)
        .map_err(|e| anyhow::anyhow!("oxisound-pulse open: {e}"))?;
    audio_debug(format_args!("Pulse/PipeWire output stream opened"));
    lock(&mixer).out_rate = f64::from(rate);
    let stop = Arc::new(AtomicBool::new(false));
    let graceful = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_graceful = graceful.clone();
    let handle = std::thread::Builder::new()
        .name("th09-audio".to_owned())
        .spawn(move || {
            let mut buf = vec![0.0f32; chunk_frames * channels];
            'audio: loop {
                if thread_stop.load(Ordering::Acquire) {
                    break;
                }
                render_guarded(&mixer, &mut buf, channels);
                loop {
                    if thread_stop.load(Ordering::Acquire) {
                        break 'audio;
                    }
                    match stream.write(&buf) {
                        Ok(()) => break,
                        Err(OxiSoundError::Overrun(_)) => std::thread::sleep(std::time::Duration::from_millis(4)),
                        Err(e) => {
                            audio_debug(format_args!(
                                "audio stream write failed; thread exiting: {e}"
                            ));
                            log::warn!("audio error: {e}");
                            lost.store(true, Ordering::Relaxed);
                            break 'audio;
                        }
                    }
                }
            }
            if thread_graceful.load(Ordering::Acquire) {
                if let Err(e) = stream.discard_buffered() {
                    log::debug!("audio shutdown discard: {e}");
                }
                // Dropping the stream queues DELETE_PLAYBACK_STREAM while the
                // connection is still alive. A round-trip makes the reactor
                // write that delete before we park the connection.
                drop(stream);
                let _ = device.server_info();
                // oxisound-pulse 0.2.1 shuts its socket down in
                // PulseConnection::drop, which the pulseaudio reactor reports as
                // `Reactor error: Client disconnected`. Keep the idle
                // connection alive until process exit instead of emitting that
                // spurious error during graceful shutdown.
                std::mem::forget(device);
            }
        })?;
    log::info!("audio: oxisound-pulse {rate} Hz × {channels}, chunk {chunk_frames} frames");
    Ok(Box::new(PulseStream {
        stop,
        graceful,
        handle: Some(handle),
    }))
}

// Keep the unused `Frame` alias visible to future BGM samplers/tests.
#[allow(dead_code)]
type FrameAlias = Frame;

#[allow(dead_code)]
fn _path_ref(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_history_is_bounded() {
        let mut history = Vec::new();
        for i in 0..(AUDIO_DEBUG_HISTORY_LIMIT + 12) {
            push_audio_history(&mut history, format!("line {i}"));
        }
        assert_eq!(history.len(), AUDIO_DEBUG_HISTORY_LIMIT);
        assert_eq!(history[0], "line 12");
        assert_eq!(
            history[AUDIO_DEBUG_HISTORY_LIMIT - 1],
            format!("line {}", AUDIO_DEBUG_HISTORY_LIMIT + 11)
        );
    }

    #[test]
    fn se_table_matches_39_buffers() {
        assert_eq!(SOUND_BUFFER_IDX_VOL.len(), 54);
        assert_eq!(SFX_FILES.len(), 39);
        assert!(SOUND_BUFFER_IDX_VOL.iter().all(|&(i, _)| (i as usize) < SFX_FILES.len()));
    }

    #[test]
    fn wav_parse_and_mixer_render() {
        // Build a tiny 16-bit mono 8 kHz WAV in memory.
        let samples: Vec<i16> = vec![0, 16384, -16384, 0];
        let data_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + data_bytes.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data_bytes);
        let wave = parse_wav(&wav).expect("wav");
        assert_eq!(wave.samples.len(), 4);
        assert!((wave.samples[1][0] - 0.5).abs() < 0.001);
        assert!((wave.rate - 8000.0).abs() < 0.1);

        let mut mixer = Mixer {
            out_rate: 44100.0,
            voices: vec![Voice::default(); 54],
            ..Default::default()
        };
        mixer.voices[0] = Voice {
            wave: Some(Arc::new(wave)),
            pos: 0.0,
            gain: [1.0, 1.0],
            playing: true,
        };
        let mut out = vec![0.0f32; 128];
        mixer.render(&mut out, 2);
        assert!(out[2] > 0.0);
        assert!(!mixer.voices[0].playing);
    }

    #[test]
    fn streaming_fade_state_machine_matches_native_steps() {
        let mut fade = StreamingFade::default();
        assert_eq!(fade.update_fade_out(), S_OK);
        assert_eq!(fade.update_fades(), S_OK);

        fade.fade_out(1.0);
        assert_eq!(fade.fade_type, FADE_OUT);
        assert_eq!((fade.total_fade, fade.current_fade_progress), (60, 60));
        assert_eq!(fade.update_fade_out(), S_OK);
        assert_eq!(fade.current_fade_progress, 59);
        assert_eq!(fade.volume_db, 59 * 5000 / 60 - 5000);
        let mut ticks = 1;
        while fade.current_fade_progress > 1 {
            assert_eq!(fade.update_fade_out(), S_OK);
            ticks += 1;
        }
        assert_eq!(fade.current_fade_progress, 1);
        assert_eq!(fade.volume_db, 5000 / 60 - 5000);
        assert_eq!(fade.update_fade_out(), S_FALSE);
        // The final tick stops without overwriting the last computed volume.
        assert_eq!(fade.fade_type, FADE_NONE);
        assert_eq!(fade.volume_db, 5000 / 60 - 5000);
        assert_eq!(ticks, 59);

        let mut fade_in = StreamingFade {
            fade_type: FADE_IN,
            current_fade_progress: 50,
            total_fade: 50,
            volume_db: 0,
        };
        assert_eq!(fade_in.update_fade_in(), S_OK);
        assert_eq!(fade_in.current_fade_progress, 49);
        assert_eq!(fade_in.volume_db, -(49 * 5000 / 50));
        while fade_in.current_fade_progress > 1 {
            assert_eq!(fade_in.update_fade_in(), S_OK);
        }
        assert_eq!(fade_in.volume_db, -(5000 / 50));
        assert_eq!(fade_in.update_fade_in(), S_FALSE);
        assert_eq!(fade_in.fade_type, FADE_NONE);

        let mut partial_in = StreamingFade {
            fade_type: FADE_PARTIAL_IN,
            current_fade_progress: 10,
            total_fade: 10,
            volume_db: 0,
        };
        assert_eq!(partial_in.update_partial_fade_in(), S_OK);
        assert_eq!((partial_in.current_fade_progress, partial_in.volume_db), (9, -900));
        while partial_in.current_fade_progress > 1 {
            assert_eq!(partial_in.update_partial_fade_in(), S_OK);
        }
        assert_eq!(partial_in.volume_db, -100);
        assert_eq!(partial_in.update_partial_fade_in(), S_FALSE);
        assert_eq!(partial_in.fade_type, FADE_NONE);

        let mut partial_out = StreamingFade {
            fade_type: FADE_PARTIAL_OUT,
            current_fade_progress: 10,
            total_fade: 10,
            volume_db: 0,
        };
        assert_eq!(partial_out.update_partial_fade_out(), S_OK);
        assert_eq!((partial_out.current_fade_progress, partial_out.volume_db), (9, -100));
        while partial_out.current_fade_progress > 1 {
            assert_eq!(partial_out.update_partial_fade_out(), S_OK);
        }
        assert_eq!(partial_out.volume_db, -900);
        assert_eq!(partial_out.update_partial_fade_out(), S_FALSE);
        assert_eq!(partial_out.fade_type, FADE_NONE);
    }

    #[test]
    fn sound_manager_volume_curves_match_native_tables() {
        assert_eq!(bgm_volume_scale(0), 0.0);
        assert!((bgm_volume_scale(100) - 1.0).abs() < 1e-6);
        assert!((bgm_volume_scale(50) - 0.75).abs() < 1e-6);
        assert!((bgm_volume_scale(25) - (1.0 - 0.75 * 0.75)).abs() < 1e-6);
        assert_eq!(shape_bgm_volume_db(0, 100), 0);
        assert_eq!(shape_bgm_volume_db(0, 50), -1250);
        assert_eq!(shape_bgm_volume_db(-5000, 50), -5000);
        assert_eq!(shape_bgm_volume_db(0, 0), DSBVOLUME_MIN);

        assert_eq!(sfx_volume_scale(0), 0.0);
        assert!((sfx_volume_scale(100) - 1.0).abs() < 1e-6);
        assert!((sfx_volume_scale(50) - 0.875).abs() < 1e-6);
        assert_eq!(shape_sfx_volume_db(0, 100), 0);
        assert_eq!(shape_sfx_volume_db(0, 50), -625);
        assert_eq!(shape_sfx_volume_db(0, 0), DSBVOLUME_MIN);
        assert_eq!(db_gain(0), 1.0);
        assert_eq!(db_gain(DSBVOLUME_MIN), 0.0);
        assert!((db_gain(-2000) - 0.1).abs() < 1e-5);
    }

    #[test]
    fn audio_shutdown_stops_mixer_and_output_stream() {
        struct RecordingStream {
            shutdown: Arc<AtomicBool>,
            dropped: Arc<AtomicBool>,
        }
        impl OutputStream for RecordingStream {
            fn shutdown(&mut self) {
                self.shutdown.store(true, Ordering::SeqCst);
            }
        }
        impl Drop for RecordingStream {
            fn drop(&mut self) {
                self.dropped.store(true, Ordering::SeqCst);
            }
        }

        let mut audio = Audio::new(AudioConfig { no_audio: true });
        let shutdown = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicBool::new(false));
        audio.started = true;
        audio.stream = Some(Box::new(RecordingStream {
            shutdown: shutdown.clone(),
            dropped: dropped.clone(),
        }));
        {
            let mut m = lock(&audio.mixer);
            m.stopped = false;
            m.bgm_fade.fade_out(1.0);
            m.bgm_fade_accum = 3.0;
        }
        audio.shutdown();
        assert!(shutdown.load(Ordering::SeqCst));
        assert!(dropped.load(Ordering::SeqCst));
        assert!(audio.stream.is_none());
        {
            let m = lock(&audio.mixer);
            assert!(m.stopped);
            assert_eq!(m.bgm_fade.fade_type, FADE_NONE);
            assert!(m.music.is_none());
            assert!(m.midi.is_none());
        }
        // Shutdown is idempotent and does not reopen the output.
        audio.shutdown();
        audio.ensure_started();
        assert!(audio.stream.is_none());
    }

    #[test]
    fn mixer_applies_bgm_curve_and_60hz_fade_out() {
        let pcm = Pcm::from_frames(&[[16384, 16384]; 16]);
        let mut mixer = Mixer {
            out_rate: 60.0,
            bgm_volume: 100,
            sfx_volume: 100,
            music: Some(Music::new(pcm, 0)),
            ..Default::default()
        };
        let mut out = [0.0f32; 2];
        mixer.render(&mut out, 2);
        assert!((out[0] - 0.5).abs() < 1e-4);
        assert!((out[1] - 0.5).abs() < 1e-4);

        mixer.bgm_volume = 50;
        mixer.render(&mut out, 2);
        let expected = 0.5 * db_gain(shape_bgm_volume_db(0, 50));
        assert!((out[0] - expected).abs() < 1e-4);

        mixer.bgm_volume = 100;
        mixer.bgm_fade.fade_out(1.0);
        let mut frames = vec![0.0f32; 60 * 2];
        mixer.render(&mut frames, 2);
        assert!(mixer.bgm_ended);
        assert_eq!(mixer.bgm_fade.fade_type, FADE_NONE);
        assert_eq!(mixer.bgm_fade.volume_db, 5000 / 60 - 5000);
        assert!(frames[0] > 0.0);
        assert_eq!(frames[59 * 2], 0.0);
        assert_eq!(frames[59 * 2 + 1], 0.0);

        // Paused/stopped music renders silence.
        mixer.bgm_ended = false;
        mixer.stopped = true;
        mixer.render(&mut out, 2);
        assert_eq!(out, [0.0, 0.0]);
    }

    #[test]
    fn music_loops_at_intro_and_notifies_ring_slots() {
        let pcm = Pcm::from_frames(&[[1, 1], [2, 2], [3, 3], [4, 4]]);
        let mut music = Music::new(pcm, 2);
        assert_eq!(music.track_frame(0), 0);
        assert_eq!(music.track_frame(3), 3);
        assert_eq!(music.track_frame(4), 2);
        assert_eq!(music.track_frame(5), 3);
        assert_eq!(music.track_frame(6), 2);
        assert_eq!(music.file, RING as u64);
        music.notify(1);
        assert_eq!(music.chunks[0], RING as u64);
        assert_eq!(music.refill, 1);
        assert_eq!(music.file, RING as u64 + CHUNK as u64);
        // Repeating the current refill index is ignored.
        music.notify(1);
        assert_eq!(music.chunks[0], RING as u64);
        assert_eq!(music.file, RING as u64 + CHUNK as u64);
        music.notify(2);
        assert_eq!(music.chunks[1], RING as u64 + CHUNK as u64);
        assert_eq!(music.refill, 2);
    }
    #[test]
    fn wav_parser_handles_8bit_stereo_and_rejects_bad_chunks() {
        let data = [128u8, 0, 255, 128];
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&8u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        let wave = parse_wav(&wav).expect("8-bit wav");
        assert_eq!(wave.samples.len(), 2);
        assert_eq!(wave.samples[0], [0.0, -1.0]);
        assert!((wave.samples[1][0] - (127.0 / 128.0)).abs() < 1e-5);
        assert_eq!(wave.samples[1][1], 0.0);
        assert!(parse_wav(b"RIFF").is_err());
        assert!(parse_wav(&wav[..40]).is_err());
    }

}
