//! `th09.cfg` image: the 0xCC-byte `GameConfiguration` at Supervisor+0x388.
//!
//! The file is a raw little-endian copy of the original packed structure:
//! six 0x12-byte controller bindings, an opaque 0x38-byte block, version
//! `0x90003`, pad thresholds, option bytes, volumes, reserved bytes and the
//! trailing options word.

use crate::formats::reader::{Reader, put_u32, u32_at};

pub const SIZE: usize = 0xCC;
pub const VERSION: u32 = 0x90003;

/// Six 18-byte serialized controller bindings (three primary, three
/// secondary). Each binding is stored as nine little-endian `u16` words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControllerBinding {
    pub words: [u16; 9],
}

impl ControllerBinding {
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() != 18 {
            return None;
        }
        let mut words = [0u16; 9];
        for (i, w) in words.iter_mut().enumerate() {
            *w = u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
        }
        Some(Self { words })
    }

    pub fn to_bytes(self) -> [u8; 18] {
        let mut b = [0u8; 18];
        for (i, w) in self.words.iter().enumerate() {
            b[2 * i..2 * i + 2].copy_from_slice(&w.to_le_bytes());
        }
        b
    }
}

// Default keyCodes58 values of every ReplayInputState constructor. The
// original aliases g_ControllerMapping over states[0].keyCodes58 and over
// states[1].keyCodes58, whose constructors write the same 27 words.
const DEFAULT_KEYS: [u16; 27] = [
    0, 1, 2, 4, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 3,
    0x5A, 0x58, 0x10, 0x1B, 0x26, 0x28, 0x25, 0x27, 0x11,
    0x2C, 0x2D, 0x2A, 1, 0xC8, 0xD0, 0xCB, 0xCD, 0x1D,
];

impl ControllerBinding {
    pub const fn default_primary(i: usize) -> Self {
        let mut words = [0u16; 9];
        let base = i * 9;
        let mut k = 0;
        while k < 9 {
            words[k] = DEFAULT_KEYS[base + k];
            k += 1;
        }
        Self { words }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameConfig {
    /// Serialized bindings 0..6: primary 0..3 then secondary 0..3.
    pub bindings: [ControllerBinding; 6],
    /// Opaque bytes at +0x6C..+0xA4, preserved verbatim.
    pub unknown_006c: [u8; 0x38],
    pub version: u32,
    pub pad_x_axis: u16,
    pub pad_y_axis: u16,
    pub value_ac: u8,
    pub value_ad: u8,
    /// 0 off, 1 WAV (`thbgm.dat`), 2 MIDI.
    pub music_mode: u8,
    /// `valueAF`; 1 enables sound effects.
    pub play_sounds: u8,
    pub difficulty: u8,
    pub windowed: u8,
    pub value_b2: u8,
    pub value_b3: u8,
    pub side_focus_mode: [u8; 2],
    pub value_b6: u8,
    /// Device assignment for side 0: 0 pad1, 1 pad2, 2 keyboard full, 3 left, 4 right.
    pub value_b7: u8,
    /// Device assignment for side 1.
    pub value_b8: u8,
    pub value_b9: u8,
    pub music_volume: u8,
    pub sfx_volume: u8,
    pub unknown_00bc: [u8; 0x0C],
    pub options: u32,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self::initialize()
    }
}

impl GameConfig {
    /// `GameConfiguration::Initialize()` at startup / reset.
    pub const fn initialize() -> Self {
        let [b0, b1, b2] = [
            ControllerBinding::default_primary(0),
            ControllerBinding::default_primary(1),
            ControllerBinding::default_primary(2),
        ];
        Self {
            bindings: [b0, b1, b2, b0, b1, b2],
            unknown_006c: [0; 0x38],
            version: VERSION,
            pad_x_axis: 600,
            pad_y_axis: 600,
            value_ac: 0,
            value_ad: 0,
            music_mode: 1,
            play_sounds: 1,
            difficulty: 1,
            windowed: 0,
            value_b2: 0,
            value_b3: 2,
            side_focus_mode: [0, 0],
            value_b6: 0,
            value_b7: 0,
            value_b8: 1,
            value_b9: 2,
            music_volume: 100,
            sfx_volume: 80,
            unknown_00bc: [0; 0x0C],
            options: 0,
        }
    }

    pub fn to_bytes(&self) -> [u8; SIZE] {
        let mut b = [0u8; SIZE];
        for (i, binding) in self.bindings.iter().enumerate() {
            b[i * 18..(i + 1) * 18].copy_from_slice(&binding.to_bytes());
        }
        b[0x6C..0xA4].copy_from_slice(&self.unknown_006c);
        b[0xA4..0xA8].copy_from_slice(&self.version.to_le_bytes());
        b[0xA8..0xAA].copy_from_slice(&self.pad_x_axis.to_le_bytes());
        b[0xAA..0xAC].copy_from_slice(&self.pad_y_axis.to_le_bytes());
        b[0xAC] = self.value_ac;
        b[0xAD] = self.value_ad;
        b[0xAE] = self.music_mode;
        b[0xAF] = self.play_sounds;
        b[0xB0] = self.difficulty;
        b[0xB1] = self.windowed;
        b[0xB2] = self.value_b2;
        b[0xB3] = self.value_b3;
        b[0xB4] = self.side_focus_mode[0];
        b[0xB5] = self.side_focus_mode[1];
        b[0xB6] = self.value_b6;
        b[0xB7] = self.value_b7;
        b[0xB8] = self.value_b8;
        b[0xB9] = self.value_b9;
        b[0xBA] = self.music_volume;
        b[0xBB] = self.sfx_volume;
        b[0xBC..0xC8].copy_from_slice(&self.unknown_00bc);
        b[0xC8..0xCC].copy_from_slice(&self.options.to_le_bytes());
        b
    }

    /// `Supervisor::LoadConfig` validation: exact length, version and option
    /// range gates. Invalid files fall back to [`Self::initialize`].
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() != SIZE {
            return None;
        }
        let mut r = Reader::new(b);
        let version = r.seek(0xA4).u32().ok()?;
        if version != VERSION
            || b[0xAC] >= 3
            || b[0xAD] >= 2
            || b[0xAE] >= 3
            || b[0xB0] >= 6
            || b[0xAF] >= 2
            || b[0xB1] >= 2
            || b[0xB2] >= 3
            || b[0xB3] >= 3
        {
            return None;
        }
        let mut bindings = [ControllerBinding { words: [0; 9] }; 6];
        for (i, binding) in bindings.iter_mut().enumerate() {
            let c = b.get(i * 18..(i + 1) * 18)?;
            *binding = ControllerBinding::from_bytes(c)?;
        }
        Some(Self {
            bindings,
            unknown_006c: b.get(0x6C..0xA4)?.try_into().ok()?,
            version,
            pad_x_axis: u16::from_le_bytes([b[0xA8], b[0xA9]]),
            pad_y_axis: u16::from_le_bytes([b[0xAA], b[0xAB]]),
            value_ac: b[0xAC],
            value_ad: b[0xAD],
            music_mode: b[0xAE],
            play_sounds: b[0xAF],
            difficulty: b[0xB0],
            windowed: b[0xB1],
            value_b2: b[0xB2],
            value_b3: b[0xB3],
            side_focus_mode: [b[0xB4], b[0xB5]],
            value_b6: b[0xB6],
            value_b7: b[0xB7],
            value_b8: b[0xB8],
            value_b9: b[0xB9],
            music_volume: b[0xBA],
            sfx_volume: b[0xBB],
            unknown_00bc: b.get(0xBC..0xC8)?.try_into().ok()?,
            options: u32_at(b, 0xC8),
        })
    }

    /// Apply the `LoadConfig` BGM probe: `thbgm.dat` present => WAV (1),
    /// absent => MIDI mode (2).
    pub fn set_music_mode_for_bgm(&mut self, bgm_dat_present: bool) {
        self.music_mode = if bgm_dat_present { 1 } else { 2 };
    }
}

// Keep the little-endian writer import used by future score/replay codecs.
#[allow(dead_code)]
fn _write_options(b: &mut [u8], value: u32) {
    put_u32(b, 0xC8, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_round_trip() {
        let cfg = GameConfig::initialize();
        let b = cfg.to_bytes();
        assert_eq!(b.len(), 0xCC);
        assert_eq!(&b[0xA4..0xA8], &VERSION.to_le_bytes());
        assert_eq!(b[0xA8..0xAC], [0x58, 0x02, 0x58, 0x02]);
        assert_eq!(b[0xAE], 1);
        assert_eq!(b[0xAF], 1);
        assert_eq!(b[0xB0], 1);
        assert_eq!(b[0xB3], 2);
        assert_eq!(b[0xBA], 100);
        assert_eq!(b[0xBB], 80);
        assert_eq!(b[0xB7], 0);
        assert_eq!(b[0xB8], 1);
        assert_eq!(GameConfig::from_bytes(&b), Some(cfg));
    }

    #[test]
    fn validation_rejects_bad_version_or_ranges() {
        let mut b = GameConfig::initialize().to_bytes();
        assert!(GameConfig::from_bytes(&b[..0xCB]).is_none());
        b[0xB0] = 6;
        assert!(GameConfig::from_bytes(&b).is_none());
        let mut b = GameConfig::initialize().to_bytes();
        b[0xAE] = 3;
        assert!(GameConfig::from_bytes(&b).is_none());
        let mut b = GameConfig::initialize().to_bytes();
        b[0xA4..0xA8].copy_from_slice(&0x80001u32.to_le_bytes());
        assert!(GameConfig::from_bytes(&b).is_none());
    }

    #[test]
    fn bindings_defaults_follow_replay_input_state() {
        let cfg = GameConfig::initialize();
        assert_eq!(cfg.bindings[0].words[0], 0);
        assert_eq!(cfg.bindings[0].words[8], 3);
        assert_eq!(cfg.bindings[3], cfg.bindings[0]);
        assert_eq!(cfg.bindings[4], cfg.bindings[1]);
        assert_eq!(cfg.bindings[5], cfg.bindings[2]);
    }
}
