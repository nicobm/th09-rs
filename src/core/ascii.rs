//! Screen-space ASCII text queue (`AsciiManager::AddString`/`DrawStrings`).
//!
//! The original renders each byte as a glyph sprite from `ascii.anm` entry 0
//! (index `byte - ' '`) with top-left anchoring, per-string color/scale and
//! `spaceWidth = 9` advance. The queue is filled during draw callbacks and
//! flushed by the low/high-priority ASCII draw callbacks; this port draws it
//! at the end of the frame through [`AnmManager::draw_ascii_glyph`].

use crate::core::anm_manager::AnmManager;
use crate::core::types::{Float2, Float3};
use crate::out::drawlist::Recorder;

pub const ASCII_ANM_SLOT: usize = 1;

#[derive(Clone, Debug)]
pub struct AsciiString {
    pub text: Vec<u8>,
    pub position: Float3,
    pub color: u32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub is_selected: i32,
    pub is_gui: i32,
}

#[derive(Clone, Debug)]
pub struct AsciiManager {
    pub strings: Vec<AsciiString>,
    pub color: u32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub is_gui: i32,
    pub is_selected: i32,
    pub space_width: f32,
}

impl Default for AsciiManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AsciiManager {
    pub fn new() -> Self {
        let mut a = Self {
            strings: Vec::new(),
            color: 0xFFFF_FFFF,
            scale_x: 1.0,
            scale_y: 1.0,
            is_gui: 0,
            is_selected: 0,
            space_width: 9.0,
        };
        a.reset();
        a
    }

    /// `AsciiManager::Reset`: clear queue/state and restore defaults.
    pub fn reset(&mut self) {
        self.strings.clear();
        self.color = 0xFFFF_FFFF;
        self.scale_x = 1.0;
        self.scale_y = 1.0;
        self.is_gui = 0;
        self.is_selected = 0;
        self.space_width = 9.0;
    }

    pub fn reset_strings(&mut self) {
        self.strings.clear();
    }

    /// `AsciiManager::AddString`: copies up to 63 bytes + NUL semantics.
    pub fn add_string(&mut self, position: Float3, text: &str) {
        self.add_bytes(position, text.as_bytes());
    }

    /// Byte-preserving variant for replay names/paths (Shift-JIS/ASCII).
    pub fn add_bytes(&mut self, position: Float3, text: &[u8]) {
        if self.strings.len() >= 256 {
            return;
        }
        let bytes: Vec<u8> = text.iter().take(63).copied().collect();
        self.strings.push(AsciiString {
            text: bytes,
            position,
            color: self.color,
            scale_x: self.scale_x,
            scale_y: self.scale_y,
            is_selected: 0,
            is_gui: self.is_gui,
        });
    }

    /// `AsciiManager::DrawStrings`: newline advances y by `14 * scaleY` and
    /// resets x; space advances by `spaceWidth * scaleX`; glyphs advance x by
    /// the same scaled space width after drawing.
    pub fn draw(&self, manager: &AnmManager, rec: &mut Recorder) {
        for s in &self.strings {
            let mut pos = s.position;
            let space = self.space_width * s.scale_x;
            let scale = Float2::new(s.scale_x, s.scale_y);
            for &byte in &s.text {
                if byte == b'\n' {
                    pos.y += 14.0 * s.scale_y;
                    pos.x = s.position.x;
                } else if byte == b' ' {
                    pos.x += space;
                } else {
                    let index = usize::from(byte.wrapping_sub(b' '));
                    manager.draw_ascii_glyph(ASCII_ANM_SLOT, index, pos, scale, s.color, rec);
                    pos.x += space;
                }
            }
        }
    }
}
