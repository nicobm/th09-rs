//! `thbgm.fmt` 0x34-byte track records and the `thbgm.dat` ZWAV header probe.

use crate::formats::reader::{Reader, u32_at};

/// One stereo PCM track stored inside `thbgm.dat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub name: String,
    /// Byte offset of the track data in `thbgm.dat`.
    pub offset: u64,
    /// Intro length in bytes (`startOffset` + `introLength` is the loop point).
    pub intro_length: usize,
    /// Total stored length in bytes.
    pub total_length: usize,
}

impl Track {
    /// Loop start as a stereo-frame index (16-bit stereo, 4 bytes/frame).
    pub fn loop_start_frame(&self) -> usize {
        self.intro_length / 4
    }

    /// Stored total length in stereo frames.
    pub fn length_frames(&self) -> usize {
        self.total_length / 4
    }
}

const ZWAV: u32 = u32::from_le_bytes(*b"ZWAV");
pub const HEADER_BYTES: usize = 0x0C;
pub const RECORD_BYTES: usize = 0x34;
pub const HEADER_VERSION: u32 = 1;
pub const HEADER_FORMAT: u32 = 0x900;

/// Parse `bgm/thbgm.fmt`: 0x34-byte records until an empty name.
pub fn parse_fmt(data: &[u8]) -> Vec<Track> {
    data.as_chunks::<RECORD_BYTES>()
        .0
        .iter()
        .take_while(|e| e[0] != 0)
        .map(|e| {
            let name = String::from_utf8_lossy(&e[..16])
                .trim_end_matches('\0')
                .to_string();
            let start_offset = u64::from(u32_at(e, 0x10));
            let intro_length = u32_at(e, 0x18) as usize;
            let total_length = u32_at(e, 0x1C) as usize;
            Track {
                name,
                offset: start_offset,
                intro_length,
                total_length,
            }
        })
        .collect()
}

/// `LoadConfig` probe on the first 12 bytes of `thbgm.dat`: "ZWAV", version 1, format 0x900.
pub fn header_valid(h: &[u8]) -> bool {
    let mut r = Reader::new(h);
    r.u32() == Ok(ZWAV) && r.u32() == Ok(HEADER_VERSION) && r.u32() == Ok(HEADER_FORMAT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_records_and_validates_header() {
        let mut d = vec![0u8; RECORD_BYTES * 3];
        d[..11].copy_from_slice(b"th09_01.wav");
        d[0x10..0x14].copy_from_slice(&0x100u32.to_le_bytes());
        d[0x18..0x1C].copy_from_slice(&0x40u32.to_le_bytes());
        d[0x1C..0x20].copy_from_slice(&0x400u32.to_le_bytes());
        d[RECORD_BYTES..RECORD_BYTES + 11].copy_from_slice(b"th09_02.wav");
        let tracks = parse_fmt(&d);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].name, "th09_01.wav");
        assert_eq!(tracks[1].name, "th09_02.wav");
        assert_eq!(
            (
                tracks[0].offset,
                tracks[0].intro_length,
                tracks[0].total_length,
                tracks[0].loop_start_frame(),
                tracks[0].length_frames(),
            ),
            (0x100, 0x40, 0x400, 0x10, 0x100)
        );

        let mut h = b"ZWAV".to_vec();
        h.extend(1u32.to_le_bytes());
        h.extend(0x900u32.to_le_bytes());
        assert!(header_valid(&h));
        h[8..12].copy_from_slice(&0x800u32.to_le_bytes());
        assert!(!header_valid(&h));
        assert!(!header_valid(&h[..8]));
    }
}
