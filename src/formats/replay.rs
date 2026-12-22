//! TH09 `T9RP` replay format (v1.50a, wire version 2).
//!
//! Layout:
//! - 0xC0-byte `ReplayHeaderView` (magic `T9RP`, version 2, fileSize at
//!   +0x0C, checksum at +0x10, obfuscationKey at +0x15, compressedSize at
//!   +0x18, decompressedSize at +0x1C, `frameOffset[3][10]` at +0x20 and
//!   `fpsOffset[10]` at +0x98).
//! - LZSS-compressed payload stream starting at +0xC0: a 0x12C-byte
//!   `ReplayPayloadView` followed by per-stream frame data and FPS bytes.
//! - Optional trailing `USER` section after the header's fileSize.
//!
//! From +0x18 to `fileSize` both the header tail and compressed bytes are
//! obfuscated by adding a key that advances by 7 per byte. The header
//! checksum is `0x3F000318 + sum(header[0x15..0xC0], compressed)`.

use crate::formats::cfg::GameConfig;
use crate::formats::lzss;
use crate::formats::reader::put_u32;
use crate::formats::ScoreRng;

pub const HEADER_SIZE: usize = 0xC0;
pub const PAYLOAD_SIZE: usize = 0x12C;
pub const STAGE_COUNT: usize = 10;
pub const STREAM_COUNT: usize = 3;
pub const FRAME_HEADER_SIZE: usize = 0x20;
pub const MAGIC: u32 = 0x5052_3954; // "T9RP"
pub const FORMAT_VERSION: u16 = 2;
const CHECK_BASE: u32 = 0x3F00_0318;

#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("not a TH09 replay")]
    NotReplay,
    #[error("unsupported replay format version/config")]
    BadVersion,
    #[error("replay header/file size invalid")]
    Header,
    #[error("replay checksum mismatch")]
    Checksum,
    #[error("replay payload truncated")]
    Truncated,
    #[error("replay frame stream at {0:#x} invalid")]
    FrameStream(usize),
    #[error("replay executable version rejected")]
    ExeVersion,
}

pub type Result<T> = std::result::Result<T, ReplayError>;

fn u16_at(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u16::from_le_bytes)
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn put_u16(b: &mut [u8], o: usize, v: u16) {
    if let Some(s) = b.get_mut(o..o + 2) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameHeader {
    pub value00: u32,
    pub stage_seed: u16,
    pub character_id: u8,
    pub replay_selector: u8,
    pub value08: u8,
    pub selected_stage: u8,
    pub selected_parameter: u16,
    pub value0c: u8,
    pub unknown0d: [u8; 3],
    pub value10: u32,
    pub unknown14: [u8; 0x0C],
}

impl FrameHeader {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < FRAME_HEADER_SIZE {
            return None;
        }
        Some(Self {
            value00: u32_at(b, 0),
            stage_seed: u16_at(b, 4),
            character_id: b[6],
            replay_selector: b[7],
            value08: b[8],
            selected_stage: b[9],
            selected_parameter: u16_at(b, 0x0A),
            value0c: b[0x0C],
            unknown0d: [b[0x0D], b[0x0E], b[0x0F]],
            value10: u32_at(b, 0x10),
            unknown14: b[0x14..0x20].try_into().ok()?,
        })
    }

    pub fn to_bytes(&self) -> [u8; FRAME_HEADER_SIZE] {
        let mut b = [0u8; FRAME_HEADER_SIZE];
        put_u32(&mut b, 0, self.value00);
        put_u16(&mut b, 4, self.stage_seed);
        b[6] = self.character_id;
        b[7] = self.replay_selector;
        b[8] = self.value08;
        b[9] = self.selected_stage;
        put_u16(&mut b, 0x0A, self.selected_parameter);
        b[0x0C] = self.value0c;
        b[0x0D..0x10].copy_from_slice(&self.unknown0d);
        put_u32(&mut b, 0x10, self.value10);
        b[0x14..0x20].copy_from_slice(&self.unknown14);
        b
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameStream {
    pub header: FrameHeader,
    pub inputs: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayPayload {
    pub random_payload_byte: u8,
    pub value_c1: u8,
    pub value_c2: u16,
    pub play_time: [u8; 10],
    pub player_name: [u8; 9],
    pub difficulty: u8,
    pub unknown_d8: [u8; 4],
    pub config: GameConfig,
    pub unknown_1a8: [u8; 0x28],
    pub value_1d0: u32,
    pub value_1d4: u32,
    pub value_1d8: u32,
    pub exe_version: [u8; 6],
    pub unknown_1e2: [u8; 2],
    pub game_mode: u8,
    pub replay_mode: u8,
    pub side0_life: u8,
    pub side1_life: u8,
    pub side0_aux: u8,
    pub side1_aux: u8,
    pub unknown_1ea: [u8; 2],
}

impl ReplayPayload {
    pub fn new_for_config(config: GameConfig) -> Self {
        let mut exe_version = [0u8; 6];
        exe_version[..5].copy_from_slice(b"0150a");
        let mut player_name = [0u8; 9];
        player_name[..7].copy_from_slice(b"NO NAME");
        Self {
            random_payload_byte: 0,
            value_c1: 0x61,
            value_c2: 0x150,
            play_time: [0; 10],
            player_name,
            difficulty: 1,
            unknown_d8: [0; 4],
            config,
            unknown_1a8: [0; 0x28],
            value_1d0: 30,
            value_1d4: crate::formats::score::EXE_SIZE,
            value_1d8: crate::formats::score::EXE_CHECKSUM,
            exe_version,
            unknown_1e2: [0; 2],
            game_mode: 0,
            replay_mode: 0,
            side0_life: 0,
            side1_life: 0,
            side0_aux: 0,
            side1_aux: 0,
            unknown_1ea: [0; 2],
        }
    }

    pub fn parse(b: &[u8]) -> Result<Self> {
        if b.len() < PAYLOAD_SIZE {
            return Err(ReplayError::Truncated);
        }
        let config = GameConfig::from_bytes(&b[0x1C..0x1C + 0xCC])
            .ok_or(ReplayError::BadVersion)?;
        Ok(Self {
            random_payload_byte: b[0],
            value_c1: b[1],
            value_c2: u16_at(b, 2),
            play_time: b[4..14].try_into().map_err(|_| ReplayError::Truncated)?,
            player_name: b[14..23].try_into().map_err(|_| ReplayError::Truncated)?,
            difficulty: b[0x17],
            unknown_d8: b[0x18..0x1C].try_into().map_err(|_| ReplayError::Truncated)?,
            config,
            unknown_1a8: b[0xE8..0x110].try_into().map_err(|_| ReplayError::Truncated)?,
            value_1d0: u32_at(b, 0x110),
            value_1d4: u32_at(b, 0x114),
            value_1d8: u32_at(b, 0x118),
            exe_version: b[0x11C..0x122].try_into().map_err(|_| ReplayError::Truncated)?,
            unknown_1e2: b[0x122..0x124].try_into().map_err(|_| ReplayError::Truncated)?,
            game_mode: b[0x124],
            replay_mode: b[0x125],
            side0_life: b[0x126],
            side1_life: b[0x127],
            side0_aux: b[0x128],
            side1_aux: b[0x129],
            unknown_1ea: b[0x12A..0x12C].try_into().map_err(|_| ReplayError::Truncated)?,
        })
    }

    pub fn to_bytes(&self) -> [u8; PAYLOAD_SIZE] {
        let mut b = [0u8; PAYLOAD_SIZE];
        b[0] = self.random_payload_byte;
        b[1] = self.value_c1;
        put_u16(&mut b, 2, self.value_c2);
        b[4..14].copy_from_slice(&self.play_time);
        b[14..23].copy_from_slice(&self.player_name);
        b[0x17] = self.difficulty;
        b[0x18..0x1C].copy_from_slice(&self.unknown_d8);
        b[0x1C..0xE8].copy_from_slice(&self.config.to_bytes());
        b[0xE8..0x110].copy_from_slice(&self.unknown_1a8);
        put_u32(&mut b, 0x110, self.value_1d0);
        put_u32(&mut b, 0x114, self.value_1d4);
        put_u32(&mut b, 0x118, self.value_1d8);
        b[0x11C..0x122].copy_from_slice(&self.exe_version);
        b[0x122..0x124].copy_from_slice(&self.unknown_1e2);
        b[0x124] = self.game_mode;
        b[0x125] = self.replay_mode;
        b[0x126] = self.side0_life;
        b[0x127] = self.side1_life;
        b[0x128] = self.side0_aux;
        b[0x129] = self.side1_aux;
        b[0x12A..0x12C].copy_from_slice(&self.unknown_1ea);
        b
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub value07: u8,
    pub unknown008: [u8; 4],
    pub unknown14: u8,
    pub obfuscation_key: u8,
    pub unknown16: [u8; 2],
    pub payload: ReplayPayload,
    pub streams: [[Option<FrameStream>; STAGE_COUNT]; STREAM_COUNT],
    pub fps: [Option<Vec<u8>>; STAGE_COUNT],
    pub user: Vec<u8>,
}

impl Replay {
    pub fn new(config: GameConfig) -> Self {
        Self {
            value07: 1,
            unknown008: [0; 4],
            unknown14: 0,
            obfuscation_key: 0x40,
            unknown16: [0; 2],
            payload: ReplayPayload::new_for_config(config),
            streams: std::array::from_fn(|_| std::array::from_fn(|_| None)),
            fps: std::array::from_fn(|_| None),
            user: Vec::new(),
        }
    }

    fn version_accepted(payload: &ReplayPayload) -> bool {
        let n = payload
            .exe_version
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(payload.exe_version.len());
        let v = &payload.exe_version[..n];
        v == b"debug" || v == b"0150a"
    }

    /// Decode and validate a replay file.
    pub fn parse(file: &[u8]) -> Result<Self> {
        if file.len() < HEADER_SIZE {
            return Err(ReplayError::NotReplay);
        }
        if u32_at(file, 0) != MAGIC || u16_at(file, 4) != FORMAT_VERSION || file[6] != 0 {
            return Err(ReplayError::NotReplay);
        }
        let file_size_field = u32_at(file, 0x0C) as usize;
        if file_size_field < HEADER_SIZE || file_size_field > file.len() {
            return Err(ReplayError::Header);
        }
        let mut data = file[..file_size_field].to_vec();
        let mut key = data[0x15];
        for b in data[0x18..].iter_mut() {
            *b = b.wrapping_sub(key);
            key = key.wrapping_add(7);
        }
        let mut checksum = CHECK_BASE;
        for &b in &data[0x15..] {
            checksum = checksum.wrapping_add(u32::from(b));
        }
        if checksum != u32_at(&data, 0x10) {
            return Err(ReplayError::Checksum);
        }
        let compressed_size = u32_at(&data, 0x18) as usize;
        let decompressed_size = u32_at(&data, 0x1C) as usize;
        if compressed_size > data.len() - HEADER_SIZE {
            return Err(ReplayError::Header);
        }
        let payload_stream = lzss::decompress(
            &data[HEADER_SIZE..HEADER_SIZE + compressed_size],
            decompressed_size,
        );
        if payload_stream.len() < PAYLOAD_SIZE {
            return Err(ReplayError::Truncated);
        }
        let payload = ReplayPayload::parse(&payload_stream[..PAYLOAD_SIZE])?;
        if !Self::version_accepted(&payload) {
            return Err(ReplayError::ExeVersion);
        }
        let mut image = Vec::with_capacity(HEADER_SIZE + payload_stream.len());
        image.extend_from_slice(&data[..HEADER_SIZE]);
        image.extend_from_slice(&payload_stream);

        let mut frame_offsets = [[0usize; STAGE_COUNT]; STREAM_COUNT];
        for (stream, row) in frame_offsets.iter_mut().enumerate() {
            for (stage, cell) in row.iter_mut().enumerate() {
                *cell = u32_at(&image, 0x20 + (stream * STAGE_COUNT + stage) * 4) as usize;
            }
        }
        let mut fps_offsets = [0usize; STAGE_COUNT];
        for (stage, cell) in fps_offsets.iter_mut().enumerate() {
            *cell = u32_at(&image, 0x98 + stage * 4) as usize;
        }
        let mut starts: Vec<usize> = Vec::new();
        for off in frame_offsets.iter().flatten().copied() {
            if off != 0 {
                starts.push(off);
            }
        }
        for off in fps_offsets.iter().copied() {
            if off != 0 {
                starts.push(off);
            }
        }
        starts.sort_unstable();
        starts.dedup();
        let section_end = |off: usize| -> usize {
            match starts.binary_search(&off) {
                Ok(i) => starts.get(i + 1).copied().unwrap_or(image.len()),
                Err(i) => starts.get(i).copied().unwrap_or(image.len()),
            }
        };

        let mut streams: [[Option<FrameStream>; STAGE_COUNT]; STREAM_COUNT] =
            std::array::from_fn(|_| std::array::from_fn(|_| None));
        for (stream, row) in frame_offsets.iter().enumerate() {
            for (stage, &off) in row.iter().enumerate() {
                if off == 0 {
                    continue;
                }
                let end = section_end(off);
                if off < HEADER_SIZE
                    || off + FRAME_HEADER_SIZE > end
                    || end > image.len()
                {
                    return Err(ReplayError::FrameStream(off));
                }
                let header = FrameHeader::parse(&image[off..off + FRAME_HEADER_SIZE])
                    .ok_or(ReplayError::FrameStream(off))?;
                let input_bytes = &image[off + FRAME_HEADER_SIZE..end];
                if input_bytes.len() % 2 != 0 {
                    return Err(ReplayError::FrameStream(off));
                }
                let inputs = input_bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                streams[stream][stage] = Some(FrameStream { header, inputs });
            }
        }
        let mut fps: [Option<Vec<u8>>; STAGE_COUNT] = std::array::from_fn(|_| None);
        for stage in 0..STAGE_COUNT {
            let off = fps_offsets[stage];
            if off == 0 {
                continue;
            }
            let end = section_end(off);
            if off > image.len() || end > image.len() || end < off {
                return Err(ReplayError::FrameStream(off));
            }
            fps[stage] = Some(image[off..end].to_vec());
        }

        Ok(Self {
            value07: image[7],
            unknown008: image[8..12].try_into().map_err(|_| ReplayError::Header)?,
            unknown14: image[0x14],
            obfuscation_key: image[0x15],
            unknown16: image[0x16..0x18].try_into().map_err(|_| ReplayError::Header)?,
            payload,
            streams,
            fps,
            user: file[file_size_field..].to_vec(),
        })
    }

    fn build_image(&self) -> (Vec<u8>, usize) {
        let mut image = vec![0u8; HEADER_SIZE + PAYLOAD_SIZE];
        image[..4].copy_from_slice(&MAGIC.to_le_bytes());
        image[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        image[6] = 0;
        image[7] = self.value07;
        image[8..12].copy_from_slice(&self.unknown008);
        image[0x14] = self.unknown14;
        image[0x15] = self.obfuscation_key;
        image[0x16..0x18].copy_from_slice(&self.unknown16);
        image[HEADER_SIZE..HEADER_SIZE + PAYLOAD_SIZE].copy_from_slice(&self.payload.to_bytes());

        let mut current = HEADER_SIZE + PAYLOAD_SIZE;
        for (stream, row) in self.streams.iter().enumerate() {
            for (stage, slot) in row.iter().enumerate() {
                let Some(fs) = slot else {
                    continue;
                };
                put_u32(&mut image, 0x20 + (stream * STAGE_COUNT + stage) * 4, current as u32);
                image.extend_from_slice(&fs.header.to_bytes());
                for w in &fs.inputs {
                    image.extend_from_slice(&w.to_le_bytes());
                }
                current = image.len();
            }
        }
        for (stage, fp) in self.fps.iter().enumerate() {
            let Some(fps) = fp else { continue };
            put_u32(&mut image, 0x98 + stage * 4, current as u32);
            image.extend_from_slice(fps);
            current = image.len();
        }
        let decompressed_size = current - HEADER_SIZE;
        (image, decompressed_size)
    }

    /// Encode the replay like `ReplayManager::SaveReplay`. Draws the three
    /// random fields in the original order: obfuscation key (0x80 range + 0x40),
    /// payload random byte, header unknown14.
    pub fn encode(&mut self, rng: &mut impl ScoreRng) -> Vec<u8> {
        self.obfuscation_key = 0x40 + (rng.u16_mod(0x80) as u8);
        self.payload.random_payload_byte = rng.u16_mod(0x100) as u8;
        self.unknown14 = rng.u16_mod(0x100) as u8;

        let (image, decompressed_size) = self.build_image();
        let compressed = lzss::compress(&image[HEADER_SIZE..]);
        let mut header = image[..HEADER_SIZE].to_vec();
        put_u32(&mut header, 0x18, compressed.len() as u32);
        put_u32(&mut header, 0x1C, decompressed_size as u32);
        put_u32(&mut header, 0x0C, (HEADER_SIZE + compressed.len()) as u32);

        let mut checksum = CHECK_BASE;
        for &b in &header[0x15..] {
            checksum = checksum.wrapping_add(u32::from(b));
        }
        for &b in &compressed {
            checksum = checksum.wrapping_add(u32::from(b));
        }
        put_u32(&mut header, 0x10, checksum);

        let mut key = header[0x15];
        for b in header[0x18..].iter_mut() {
            *b = b.wrapping_add(key);
            key = key.wrapping_add(7);
        }
        let mut payload = compressed;
        for b in &mut payload {
            *b = b.wrapping_add(key);
            key = key.wrapping_add(7);
        }
        let mut out = header;
        out.extend_from_slice(&payload);
        out.extend_from_slice(&self.user);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestRng(u16);
    impl ScoreRng for TestRng {
        fn u16_mod(&mut self, max: u16) -> u16 {
            if max == 0 {
                return 0;
            }
            let t = (self.0 ^ 0x9630).wrapping_sub(0x6553);
            self.0 = t.rotate_left(2);
            self.0 % max
        }
        fn u32_mod(&mut self, max: u32) -> u32 {
            if max == 0 {
                return 0;
            }
            let hi = u32::from(self.u16_mod(0xFFFF));
            let lo = u32::from(self.u16_mod(0xFFFF));
            ((hi << 16) | lo) % max
        }
    }

    #[test]
    fn encode_parse_round_trip() {
        let cfg = GameConfig::initialize();
        let mut replay = Replay::new(cfg.clone());
        replay.payload.player_name[..4].copy_from_slice(b"TEST");
        replay.payload.difficulty = 2;
        let header = FrameHeader {
            value00: 42,
            stage_seed: 0x1234,
            character_id: 3,
            replay_selector: 1,
            value08: 7,
            selected_stage: 0,
            selected_parameter: 9,
            value0c: 5,
            unknown0d: [1, 2, 3],
            value10: 99,
            unknown14: [4; 0x0C],
        };
        replay.streams[0][0] = Some(FrameStream {
            header: header.clone(),
            inputs: vec![1, 2, 3, 0xABCD],
        });
        replay.streams[2][0] = Some(FrameStream {
            header: header.clone(),
            inputs: vec![7, 8],
        });
        replay.fps[0] = Some(vec![0, 100, 50]);
        replay.user = b"USER\x00\x00\x00\x00hello".to_vec();

        let bytes = replay.encode(&mut TestRng(7));
        assert_eq!(&bytes[..4], b"T9RP");
        let parsed = Replay::parse(&bytes).expect("parse");
        assert_eq!(parsed.value07, replay.value07);
        assert_eq!(parsed.payload.player_name, replay.payload.player_name);
        assert_eq!(parsed.payload.config, replay.payload.config);
        assert_eq!(parsed.streams[0][0], replay.streams[0][0]);
        assert_eq!(parsed.streams[2][0], replay.streams[2][0]);
        assert_eq!(parsed.streams[1][0], None);
        assert_eq!(parsed.fps[0], replay.fps[0]);
        assert_eq!(parsed.user, replay.user);
    }

    #[test]
    fn rejects_bad_magic_and_corruption() {
        let mut replay = Replay::new(GameConfig::initialize());
        replay.streams[0][0] = Some(FrameStream {
            header: FrameHeader {
                value00: 0,
                stage_seed: 1,
                character_id: 0,
                replay_selector: 0,
                value08: 0,
                selected_stage: 0,
                selected_parameter: 0,
                value0c: 0,
                unknown0d: [0; 3],
                value10: 0,
                unknown14: [0; 0x0C],
            },
            inputs: vec![1, 2],
        });
        let mut bytes = replay.encode(&mut TestRng(9));
        assert!(Replay::parse(&bytes[..8]).is_err());
        bytes[0] = b'X';
        assert!(Replay::parse(&bytes).is_err());
        let mut bad = replay.encode(&mut TestRng(9));
        let n = bad.len();
        bad[n - 1] ^= 1;
        assert!(Replay::parse(&bad).is_err());
    }
}
