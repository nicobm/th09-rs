//! TH09 `.std` stage background file parser and its 35-opcode camera fog script.
//!
//! Layout (observed in the v1.50a executable):
//! - 0x490-byte `RawStageHeader` (`objectCount` i16, `quadCount` i16,
//!   `objectInstancesOffset` i32, `scriptOffset` i32, unknown, stageName[128],
//!   songNames[4][128], songPaths[4][128]).
//! - 0x38-byte object headers with a variable chain of 0x1C/0x24-byte quads.
//! - 0x10-byte object instances.
//! - 0x14-byte script instructions (`frame` i32, `opcode` i16, `size` i16, args[3]).
//!
//! The interpreter state lives in `core::background`, while this module only
//! parses bytes into typed records.

use crate::formats::reader::{Reader, Truncated};

#[derive(Debug, thiserror::Error)]
pub enum StdError {
    #[error("std: {0}")]
    Truncated(#[from] Truncated),
    #[error("std: bad quad record size {size} at {at:#x}")]
    BadQuadSize { size: usize, at: usize },
    #[error("std: script is not 0x14-byte aligned")]
    BadScriptSize,
}

pub type Result<T> = std::result::Result<T, StdError>;
pub type Vec3 = [f32; 3];

pub const HEADER_BYTES: usize = 0x490;
pub const OBJECT_HEADER_BYTES: usize = 0x38;
pub const QUAD_BASIC_BYTES: usize = 0x1C;
pub const INSTANCE_BYTES: usize = 0x10;
pub const SCRIPT_BYTES: usize = 0x14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QuadKind {
    /// Type 0, 0x1C bytes.
    Sprite { pos: Vec3, w: f32, h: f32 },
    /// Type 1, 0x24 bytes.
    Ribbon { a: Vec3, b: Vec3, w: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub script: i16,
    pub vm: usize,
    pub kind: QuadKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: i16,
    pub z_level: i8,
    pub pos: Vec3,
    pub size: Vec3,
    pub quads: Vec<Quad>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub object: usize,
    pub pos: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptIns {
    pub frame: i32,
    pub opcode: i16,
    pub size: i16,
    pub args: [u32; 3],
}

impl ScriptIns {
    pub fn i(&self, k: usize) -> i32 {
        self.args[k].cast_signed()
    }
    pub fn f(&self, k: usize) -> f32 {
        f32::from_bits(self.args[k])
    }
    pub fn v(&self) -> Vec3 {
        [self.f(0), self.f(1), self.f(2)]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Std {
    pub quad_count: usize,
    pub stage_name: String,
    pub song_names: [String; 4],
    pub song_paths: [String; 4],
    pub objects: Vec<Object>,
    pub instances: Vec<Instance>,
    pub script: Vec<ScriptIns>,
}

fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

fn vec3(b: &[u8], o: usize) -> Vec3 {
    let f = |k: usize| {
        f32::from_bits(u32::from_le_bytes(
            b.get(o + k * 4..o + k * 4 + 4)
                .and_then(|s| s.try_into().ok())
                .unwrap_or([0; 4]),
        ))
    };
    [f(0), f(1), f(2)]
}

fn i16_at(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b.get(o).copied().unwrap_or(0), b.get(o + 1).copied().unwrap_or(0)])
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([
        b.get(o).copied().unwrap_or(0),
        b.get(o + 1).copied().unwrap_or(0),
        b.get(o + 2).copied().unwrap_or(0),
        b.get(o + 3).copied().unwrap_or(0),
    ])
}

/// Parse a `.std` stage background file.
pub fn parse(data: &[u8]) -> Result<Std> {
    let mut r = Reader::new(data);
    if data.len() < HEADER_BYTES {
        return Err(StdError::Truncated(Truncated { at: data.len() }));
    }
    let object_count = usize::from(i16_at(data, 0).max(0).cast_unsigned());
    let quad_count = usize::from(i16_at(data, 2).max(0).cast_unsigned());
    let instances_off = u32_at(data, 4) as usize;
    let script_off = u32_at(data, 8) as usize;

    let stage_name = cstr(&data[0x10..0x90]);
    let mut song_names: [String; 4] = std::array::from_fn(|_| String::new());
    let mut song_paths: [String; 4] = std::array::from_fn(|_| String::new());
    for k in 0..4 {
        let name_off = 0x90 + k * 0x80;
        let path_off = 0x290 + k * 0x80;
        if let Some(s) = data.get(name_off..name_off + 0x80) {
            song_names[k] = cstr(s);
        }
        if let Some(s) = data.get(path_off..path_off + 0x80) {
            song_paths[k] = cstr(s);
        }
    }

    let mut objects = Vec::with_capacity(object_count);
    // Object pointers live in an array at header+0x490; each is an image offset.
    let obj_table = HEADER_BYTES;
    let mut vm = 0usize;
    for i in 0..object_count {
        let obj_off = r.seek(obj_table + i * 4).u32()? as usize;
        let o = data
            .get(obj_off..obj_off + OBJECT_HEADER_BYTES)
            .ok_or(StdError::Truncated(Truncated { at: obj_off }))?;
        let id = i16_at(o, 0);
        let z_level = o[2] as i8;
        let pos = vec3(o, 4);
        let size = vec3(o, 0x10);
        let mut quads = Vec::new();
        let mut qoff = obj_off + 0x1C;
        loop {
            let h = data
                .get(qoff..qoff + QUAD_BASIC_BYTES)
                .ok_or(StdError::Truncated(Truncated { at: qoff }))?;
            let ty = i16_at(h, 0);
            if ty < 0 {
                break;
            }
            let byte_size = i16_at(h, 2);
            let script = i16_at(h, 4);
            let kind = match ty {
                0 => QuadKind::Sprite {
                    pos: vec3(h, 8),
                    w: f32::from_bits(u32_at(h, 0x14)),
                    h: f32::from_bits(u32_at(h, 0x18)),
                },
                1 => {
                    if byte_size < 0x24 {
                        return Err(StdError::BadQuadSize {
                            size: byte_size.max(0) as usize,
                            at: qoff,
                        });
                    }
                    let h2 = data
                        .get(qoff..qoff + 0x24)
                        .ok_or(StdError::Truncated(Truncated { at: qoff }))?;
                    QuadKind::Ribbon {
                        a: vec3(h2, 8),
                        b: vec3(h2, 0x14),
                        w: f32::from_bits(u32_at(h2, 0x20)),
                    }
                }
                _ => QuadKind::Sprite {
                    pos: vec3(h, 8),
                    w: f32::from_bits(u32_at(h, 0x14)),
                    h: f32::from_bits(u32_at(h, 0x18)),
                },
            };
            let adv = usize::try_from(byte_size).map_err(|_| StdError::BadQuadSize {
                size: 0,
                at: qoff,
            })?;
            if adv < QUAD_BASIC_BYTES {
                return Err(StdError::BadQuadSize { size: adv, at: qoff });
            }
            quads.push(Quad { script, vm, kind });
            vm += 1;
            qoff = qoff
                .checked_add(adv)
                .ok_or(StdError::Truncated(Truncated { at: qoff }))?;
        }
        objects.push(Object {
            id,
            z_level,
            pos,
            size,
            quads,
        });
    }

    // Instances: the exact count is not stored; the table ends at script_off.
    let mut instances = Vec::new();
    if instances_off >= HEADER_BYTES && script_off >= instances_off {
        let count = (script_off - instances_off) / INSTANCE_BYTES;
        for i in 0..count {
            let off = instances_off + i * INSTANCE_BYTES;
            let b = &data[off..off + INSTANCE_BYTES];
            let object = usize::from(i16_at(b, 0).max(0).cast_unsigned());
            instances.push(Instance {
                object,
                pos: vec3(b, 4),
            });
        }
    }

    let mut script = Vec::new();
    if script_off >= HEADER_BYTES && script_off <= data.len() {
        let bytes = &data[script_off..];
        for chunk in bytes.as_chunks::<SCRIPT_BYTES>().0 {
            let ins = ScriptIns {
                frame: u32_at(chunk, 0).cast_signed(),
                opcode: i16_at(chunk, 4),
                size: i16_at(chunk, 6),
                args: [
                    u32_at(chunk, 8),
                    u32_at(chunk, 12),
                    u32_at(chunk, 16),
                ],
            };
            script.push(ins);
            if ins.frame == -1 && ins.opcode == 0 {
                // Keep parsing to the end; the interpreter stops at -1.
            }
        }
    }

    Ok(Std {
        quad_count,
        stage_name,
        song_names,
        song_paths,
        objects,
        instances,
        script,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_stage() {
        let mut d = vec![0u8; HEADER_BYTES + 8 + OBJECT_HEADER_BYTES + QUAD_BASIC_BYTES + INSTANCE_BYTES + SCRIPT_BYTES * 2];
        // 1 object, 1 quad
        d[0..2].copy_from_slice(&1i16.to_le_bytes());
        d[2..4].copy_from_slice(&1i16.to_le_bytes());
        let obj_off = (HEADER_BYTES + 8) as u32;
        let inst_off = (obj_off as usize + OBJECT_HEADER_BYTES + QUAD_BASIC_BYTES) as u32;
        let script_off = inst_off + INSTANCE_BYTES as u32;
        d[4..8].copy_from_slice(&inst_off.to_le_bytes());
        d[8..12].copy_from_slice(&script_off.to_le_bytes());
        d[0x10..0x15].copy_from_slice(b"stg01");
        d[HEADER_BYTES..HEADER_BYTES + 4].copy_from_slice(&obj_off.to_le_bytes());
        let o = obj_off as usize;
        d[o..o + 2].copy_from_slice(&7i16.to_le_bytes());
        d[o + 2] = 2;
        d[o + 4..o + 8].copy_from_slice(&1.5f32.to_le_bytes());
        let q = o + 0x1C;
        d[q..q + 2].copy_from_slice(&0i16.to_le_bytes());
        d[q + 2..q + 4].copy_from_slice(&(QUAD_BASIC_BYTES as i16).to_le_bytes());
        d[q + 4..q + 6].copy_from_slice(&5i16.to_le_bytes());
        d[q + 0x14..q + 0x18].copy_from_slice(&32.0f32.to_le_bytes());
        d[q + 0x18..q + 0x1C].copy_from_slice(&48.0f32.to_le_bytes());
        // Quad-list terminator (type -1) after the object's first quad.
        d[q + QUAD_BASIC_BYTES..q + QUAD_BASIC_BYTES + 2].copy_from_slice(&(-1i16).to_le_bytes());
        let s = script_off as usize;
        d[s..s + 4].copy_from_slice(&10i32.to_le_bytes());
        d[s + 4..s + 6].copy_from_slice(&1i16.to_le_bytes());
        d[s + 8..s + 12].copy_from_slice(&0xff00_0010u32.to_le_bytes());
        d[s + SCRIPT_BYTES..s + SCRIPT_BYTES + 4].copy_from_slice(&(-1i32).to_le_bytes());
        d[s + SCRIPT_BYTES + 4..s + SCRIPT_BYTES + 6].copy_from_slice(&0i16.to_le_bytes());

        let std = parse(&d).expect("std");
        assert_eq!(std.quad_count, 1);
        assert_eq!(std.stage_name, "stg01");
        assert_eq!(std.objects.len(), 1);
        assert_eq!(std.objects[0].id, 7);
        assert_eq!(std.objects[0].z_level, 2);
        assert_eq!(std.objects[0].quads.len(), 1);
        assert_eq!(std.objects[0].quads[0].script, 5);
        assert_eq!(std.instances.len(), 1);
        assert_eq!(std.script.len(), 2);
        assert_eq!(std.script[0].frame, 10);
        assert_eq!(std.script[0].opcode, 1);
        assert_eq!(std.script[1].frame, -1);
    }
}
