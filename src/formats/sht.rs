//! TH09 player shot file (`plXX.sht`) parser.
//!
//! Layout follows the native 0x42C-byte `PlayerShtFile` header followed by
//! per-power-level descriptor arrays. File-relative descriptor offsets and
//! the loader's callback-table indices are resolved into owned Rust records.

use std::f32::consts::FRAC_PI_4;

use crate::formats::reader::Reader;
use crate::formats::sjis::SjisString;

pub const DESCRIPTOR_SIZE: usize = 0x38;
pub const HEADER_SIZE: usize = 0x42C;

#[derive(Debug, thiserror::Error)]
pub enum ShtError {
    #[error("read past end at {0:#x}")]
    Truncated(usize),
    #[error("descriptor offset {0:#x} out of range")]
    BadDescriptorOffset(u32),
    #[error("missing fire-interval terminator at {0:#x}")]
    UnterminatedDescriptors(usize),
}

pub type Result<T> = std::result::Result<T, ShtError>;

impl From<crate::formats::reader::Truncated> for ShtError {
    fn from(value: crate::formats::reader::Truncated) -> Self {
        Self::Truncated(value.at)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShtCallbacks {
    pub spawn: u32,
    pub update: u32,
    pub draw: u32,
    pub collision: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShtDescriptor {
    pub fire_interval: i16,
    pub position_offset_x: f32,
    pub position_offset_y: f32,
    pub hitbox_x: f32,
    pub hitbox_y: f32,
    pub angle: f32,
    pub speed: f32,
    pub damage: i16,
    pub unknown_1e: i16,
    pub source_option_index: i16,
    pub shot_type: i16,
    pub animation_index: i16,
    pub sound_index: i16,
    pub callbacks: ShtCallbacks,
}

impl ShtDescriptor {
    pub fn is_terminator(&self) -> bool {
        self.fire_interval < 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShtPowerLevel {
    pub descriptors: Vec<ShtDescriptor>,
    pub unknown_04: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShtFile {
    pub shot_power_level_count: u16,
    pub hurtbox_size: f32,
    pub graze_box_size: f32,
    pub item_collection_box_size: f32,
    pub normal_axis_speed: f32,
    pub focused_axis_speed: f32,
    pub normal_diagonal_speed: f32,
    pub focused_diagonal_speed: f32,
    pub charge_rate: f32,
    pub shot_duration: f32,
    pub mode_path0: SjisString,
    pub mode_path1: SjisString,
    pub mode_path2: SjisString,
    pub levels: Vec<ShtPowerLevel>,
}

fn fixed_sjis_path(bytes: &[u8]) -> SjisString {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    SjisString(bytes.get(..end).unwrap_or(bytes).to_vec())
}

fn parse_descriptor(bytes: &[u8], offset: usize) -> Result<ShtDescriptor> {
    let mut r = Reader::at(bytes, offset);
    let fire_interval = r.i16()?;
    if fire_interval < 0 {
        // Retail files terminate a level with only the 4-byte descriptor
        // header (`fireInterval = -1`, two padding bytes).
        return Ok(ShtDescriptor {
            fire_interval,
            ..ShtDescriptor::default()
        });
    }
    r.skip(2);
    Ok(ShtDescriptor {
        fire_interval,
        position_offset_x: r.f32()?,
        position_offset_y: r.f32()?,
        hitbox_x: r.f32()?,
        hitbox_y: r.f32()?,
        angle: r.f32()?,
        speed: r.f32()?,
        damage: r.i16()?,
        unknown_1e: r.i16()?,
        source_option_index: r.i16()?,
        shot_type: r.i16()?,
        animation_index: r.i16()?,
        sound_index: r.i16()?,
        callbacks: ShtCallbacks {
            spawn: r.u32()?,
            update: r.u32()?,
            draw: r.u32()?,
            collision: r.u32()?,
        },
    })
}

impl ShtFile {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER_SIZE {
            return Err(ShtError::Truncated(bytes.len()));
        }
        let mut r = Reader::new(bytes);
        r.skip(2);
        let shot_power_level_count = r.u16()?;
        let hurtbox_size = r.f32()?;
        let graze_box_size = r.f32()?;
        r.skip(4);
        let item_collection_box_size = r.f32()?;
        let normal_axis_speed = r.f32()?;
        let focused_axis_speed = r.f32()?;
        r.skip(8);
        let normal_diagonal_speed = libm::sinf(FRAC_PI_4) * normal_axis_speed;
        let focused_diagonal_speed = libm::sinf(FRAC_PI_4) * focused_axis_speed;
        let charge_rate = r.f32()?;
        let shot_duration = r.f32()?;
        let mode_path0 = fixed_sjis_path(r.bytes(0x40)?);
        let mode_path1 = fixed_sjis_path(r.bytes(0x40)?);
        let mode_path2 = fixed_sjis_path(r.bytes(0x40)?);
        r.seek(HEADER_SIZE);

        let count = usize::from(shot_power_level_count);
        let table_end = HEADER_SIZE.saturating_add(count.saturating_mul(8));
        if bytes.len() < table_end {
            return Err(ShtError::Truncated(bytes.len()));
        }
        let mut offsets = Vec::with_capacity(count);
        for _ in 0..count {
            offsets.push((r.u32()?, r.u32()?));
        }
        let mut levels = Vec::with_capacity(count);
        for (descriptor_offset, unknown_04) in offsets {
            let mut offset = usize::try_from(descriptor_offset)
                .map_err(|_| ShtError::BadDescriptorOffset(descriptor_offset))?;
            let mut descriptors = Vec::new();
            loop {
                if offset.saturating_add(4) > bytes.len() {
                    return Err(ShtError::UnterminatedDescriptors(offset));
                }
                let descriptor = parse_descriptor(bytes, offset)?;
                let terminated = descriptor.is_terminator();
                descriptors.push(descriptor);
                if terminated {
                    break;
                }
                offset = offset.saturating_add(DESCRIPTOR_SIZE);
            }
            levels.push(ShtPowerLevel {
                descriptors,
                unknown_04,
            });
        }
        Ok(Self {
            shot_power_level_count,
            hurtbox_size,
            graze_box_size,
            item_collection_box_size,
            normal_axis_speed,
            focused_axis_speed,
            normal_diagonal_speed,
            focused_diagonal_speed,
            charge_rate,
            shot_duration,
            mode_path0,
            mode_path1,
            mode_path2,
            levels,
        })
    }

    pub fn level_descriptors(&self, level: usize) -> Option<&[ShtDescriptor]> {
        self.levels.get(level).map(|entry| entry.descriptors.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor_bytes(fire: i16, callback_base: u32, tail: bool) -> [u8; DESCRIPTOR_SIZE] {
        let mut out = [0u8; DESCRIPTOR_SIZE];
        out[0..2].copy_from_slice(&fire.to_le_bytes());
        out[4..8].copy_from_slice(&1.5f32.to_le_bytes());
        out[8..12].copy_from_slice(&2.5f32.to_le_bytes());
        out[12..16].copy_from_slice(&8.0f32.to_le_bytes());
        out[16..20].copy_from_slice(&9.0f32.to_le_bytes());
        out[20..24].copy_from_slice(&0.25f32.to_le_bytes());
        out[24..28].copy_from_slice(&4.0f32.to_le_bytes());
        out[28..30].copy_from_slice(&12i16.to_le_bytes());
        out[32..34].copy_from_slice(&(u16::from(tail)).to_le_bytes());
        out[34..36].copy_from_slice(&(if tail { 2i16 } else { 1i16 }).to_le_bytes());
        out[36..38].copy_from_slice(&3i16.to_le_bytes());
        out[38..40].copy_from_slice(&(-1i16).to_le_bytes());
        out[40..44].copy_from_slice(&(callback_base + 1).to_le_bytes());
        out[44..48].copy_from_slice(&(callback_base + 2).to_le_bytes());
        out[48..52].copy_from_slice(&(callback_base + 3).to_le_bytes());
        out[52..56].copy_from_slice(&(callback_base + 4).to_le_bytes());
        out
    }

    fn fixture() -> Vec<u8> {
        let table_end = HEADER_SIZE + 2 * 8;
        let mut out = vec![0u8; table_end];
        out[2..4].copy_from_slice(&2u16.to_le_bytes());
        out[4..8].copy_from_slice(&8.0f32.to_le_bytes());
        out[8..12].copy_from_slice(&12.0f32.to_le_bytes());
        out[16..20].copy_from_slice(&24.0f32.to_le_bytes());
        out[20..24].copy_from_slice(&4.0f32.to_le_bytes());
        out[24..28].copy_from_slice(&2.0f32.to_le_bytes());
        out[28..32].copy_from_slice(&0.0f32.to_le_bytes());
        out[32..36].copy_from_slice(&0.0f32.to_le_bytes());
        out[36..40].copy_from_slice(&1.25f32.to_le_bytes());
        out[40..44].copy_from_slice(&40.0f32.to_le_bytes());
        out[0x2C..0x31].copy_from_slice(b"path0");
        out[0x6C..0x71].copy_from_slice(b"path1");
        out[0xAC..0xB1].copy_from_slice(b"path2");
        out[HEADER_SIZE..HEADER_SIZE + 4]
            .copy_from_slice(&(table_end as u32).to_le_bytes());
        out[HEADER_SIZE + 4..HEADER_SIZE + 8].copy_from_slice(&11u32.to_le_bytes());
        let second_offset = table_end + DESCRIPTOR_SIZE + 4;
        out[HEADER_SIZE + 8..HEADER_SIZE + 12]
            .copy_from_slice(&(second_offset as u32).to_le_bytes());
        out[HEADER_SIZE + 12..HEADER_SIZE + 16].copy_from_slice(&22u32.to_le_bytes());
        out.extend_from_slice(&descriptor_bytes(5, 10, false));
        out.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        out.extend_from_slice(&descriptor_bytes(7, 20, true));
        out.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        out
    }

    #[test]
    fn parses_header_paths_and_power_levels() {
        let sht = ShtFile::parse(&fixture()).expect("sht");
        assert_eq!(sht.shot_power_level_count, 2);
        assert_eq!(sht.hurtbox_size, 8.0);
        assert_eq!(sht.item_collection_box_size, 24.0);
        assert_eq!(sht.mode_path0.decode(), "path0");
        assert_eq!(sht.mode_path1.decode(), "path1");
        assert_eq!(sht.mode_path2.decode(), "path2");
        assert!((sht.normal_diagonal_speed - 4.0 * 0.707_106_77).abs() < 1e-5);
        assert!((sht.focused_diagonal_speed - 2.0 * 0.707_106_77).abs() < 1e-5);
        assert_eq!(sht.levels.len(), 2);
        assert_eq!(sht.levels[0].unknown_04, 11);
        assert_eq!(sht.levels[0].descriptors.len(), 2);
        assert_eq!(sht.levels[0].descriptors[0].fire_interval, 5);
        assert_eq!(sht.levels[0].descriptors[0].callbacks.spawn, 11);
        assert_eq!(sht.levels[0].descriptors[0].callbacks.collision, 14);
        assert!(sht.levels[0].descriptors[1].is_terminator());
        assert_eq!(sht.levels[1].descriptors[0].shot_type, 2);
        assert_eq!(sht.levels[1].descriptors[0].sound_index, -1);
    }

    #[test]
    fn rejects_short_and_unterminated_files() {
        assert!(matches!(ShtFile::parse(&[]), Err(ShtError::Truncated(0))));
        let mut bytes = fixture();
        bytes.truncate(HEADER_SIZE + 16 + DESCRIPTOR_SIZE);
        assert!(matches!(
            ShtFile::parse(&bytes),
            Err(ShtError::UnterminatedDescriptors(_))
        ));
    }
}
