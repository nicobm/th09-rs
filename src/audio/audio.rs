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
    volume: f32,
    sfx_volume: f32,
    bgm_fade: f32,
    bgm_fade_step: f32,
    stopped: bool,
}

impl Mixer {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        let step = BGM_RATE / self.out_rate;
        for (k, fr) in out.chunks_exact_mut(channels).enumerate() {
            let (l, r) = match &mut self.music {
                Some(m) if !m.samples.is_empty() && !self.stopped => m.next(step),
                _ => (0.0, 0.0),
            };
            let (mut l, mut r) = (l * self.volume * self.bgm_fade, r * self.volume * self.bgm_fade);
            if self.bgm_fade_step > 0.0 {
                self.bgm_fade = (self.bgm_fade - self.bgm_fade_step).max(0.0);
            }
            let sfx_volume = self.sfx_volume;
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
                l += s[0] * vc.gain[0] * sfx_volume;
                r += s[1] * vc.gain[1] * sfx_volume;
                vc.pos += w.rate / self.out_rate;
            }
            let _ = k;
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
    no_audio: bool,
    retry_at: Option<std::time::Instant>,
    tracks: Vec<Track>,
    bgm_path: Option<PathBuf>,
    open_stream: OpenStream,
}

impl Audio {
    pub fn new(cfg: AudioConfig) -> Self {
        let mixer = Arc::new(Mutex::new(Mixer {
            volume: 1.0,
            sfx_volume: 1.0,
            bgm_fade: 1.0,
            bgm_fade_step: 0.0,
            out_rate: BGM_RATE,
            voices: vec![Voice::default(); 54],
            ..Default::default()
        }));
        Self {
            mixer,
            stream: None,
            lost: Arc::new(AtomicBool::new(false)),
            started: false,
            no_audio: cfg.no_audio || std::env::var_os("TH09_NO_AUDIO").is_some(),
            retry_at: None,
            tracks: Vec::new(),
            bgm_path: None,
            open_stream,
        }
    }

    /// Load `bgm/thbgm.fmt` (from the archive) and locate `thbgm.dat`.
    pub fn init_bgm(&mut self, archive: &Archive, bgm_path: Option<PathBuf>) {
        self.bgm_path = bgm_path;
        match archive.read("bgm/thbgm.fmt") {
            Ok(data) => self.tracks = thbgm::parse_fmt(&data),
            Err(e) => log::warn!("bgm/thbgm.fmt: {e}"),
        }
    }

    /// Apply the 0..100 BGM/SFX volume settings from `GameConfiguration`.
    pub fn set_volumes(&mut self, bgm: u8, sfx: u8) {
        let mut m = lock(&self.mixer);
        m.volume = f32::from(bgm.min(100)) / 100.0;
        m.sfx_volume = f32::from(sfx.min(100)) / 100.0;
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
                        Ok(w) => Some(Arc::new(w)),
                        Err(e) => {
                            log::warn!("{name}: {e:#}");
                            None
                        }
                    },
                    Err(e) => {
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
        lock(&self.mixer).voices = voices;
    }

    /// `SoundPlayer::PlaySoundByIdx(idx, pan)`: slot volume defaults to the
    /// per-index attenuation table when `volume` is None.
    pub fn play_se(&mut self, id: usize, pan: i32, volume: Option<i32>) {
        self.reopen_if_lost(std::time::Instant::now());
        let Some(&(_, table_vol)) = SOUND_BUFFER_IDX_VOL.get(id) else {
            return;
        };
        let vol = volume.unwrap_or(i32::from(table_vol));
        let mut m = lock(&self.mixer);
        let Some(v) = m.voices.get_mut(id) else {
            return;
        };
        let g = db_gain(vol);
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

    fn play_track(&mut self, t: Track) {
        if self.no_audio {
            return;
        }
        let Some(path) = self.bgm_path.clone() else {
            log::info!("bgm: thbgm.dat not found; running without BGM");
            return;
        };
        let generation = {
            let mut m = lock(&self.mixer);
            m.generation += 1;
            m.music = None;
            m.stopped = false;
            m.bgm_fade = 1.0;
            m.bgm_fade_step = 0.0;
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
        let mut m = lock(&self.mixer);
        m.stopped = true;
        if let Some(music) = &mut m.music {
            music.cursor = 0.0;
        }
    }

    pub fn pause_bgm(&mut self, paused: bool) {
        lock(&self.mixer).stopped = paused;
    }

    /// `Supervisor::FadeOutMusic`: linearly fade the current BGM to silence.
    pub fn fade_out_bgm(&mut self, seconds: f32) {
        let mut m = lock(&self.mixer);
        m.bgm_fade = 1.0;
        let frames = seconds.max(0.001) as f64 * m.out_rate;
        m.bgm_fade_step = (1.0 / frames) as f32;
    }

    pub fn release_bgm(&mut self) {
        let mut m = lock(&self.mixer);
        m.generation += 1;
        m.music = None;
    }

    pub fn ensure_started(&mut self) {
        if !self.started {
            self.open();
        }
    }

    fn reopen_if_lost(&mut self, now: std::time::Instant) {
        if self.no_audio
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
        if self.no_audio {
            self.started = true;
            return;
        }
        self.lost.store(false, Ordering::Relaxed);
        match (self.open_stream)(self.mixer.clone(), self.lost.clone()) {
            Ok(s) => {
                self.stream = Some(s);
                self.started = true;
            }
            Err(e) => log::warn!("audio disabled: {e:#}"),
        }
    }
}

trait OutputStream {}
struct PulseStream {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl OutputStream for PulseStream {}
impl Drop for PulseStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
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
    lock(&mixer).out_rate = f64::from(rate);
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let handle = std::thread::Builder::new()
        .name("th09-audio".to_owned())
        .spawn(move || {
            let mut buf = vec![0.0f32; chunk_frames * channels];
            while !thread_stop.load(Ordering::Acquire) {
                render_guarded(&mixer, &mut buf, channels);
                loop {
                    if thread_stop.load(Ordering::Acquire) {
                        return;
                    }
                    match stream.write(&buf) {
                        Ok(()) => break,
                        Err(OxiSoundError::Overrun(_)) => std::thread::sleep(std::time::Duration::from_millis(4)),
                        Err(e) => {
                            log::warn!("audio error: {e}");
                            lost.store(true, Ordering::Relaxed);
                            return;
                        }
                    }
                }
            }
        })?;
    log::info!("audio: oxisound-pulse {rate} Hz × {channels}, chunk {chunk_frames} frames");
    Ok(Box::new(PulseStream { stop, handle: Some(handle) }))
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
            volume: 1.0,
            sfx_volume: 1.0,
            bgm_fade: 1.0,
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
