//! TH09 FrontMessage (`plXX.msg`, `plXX_match.msg`) dialogue table and
//! instruction format.
//!
//! File layout: `count: i32` followed by `count` 8-byte entries (`offset:
//! u32`, `weight: i32`). Each non-zero offset points into the same buffer at a
//! chain of variable-length instructions: `time: u16`, `opcode: u8`, `size:
//! u8`, then `size + 4` total bytes including the 4-byte header. Strings are
//! XOR-obfuscated Shift-JIS with key = 0x77 and step = 7 + 0x10 * n.

use crate::formats::sjis::SjisString;

#[derive(Debug, thiserror::Error)]
pub enum FrontMsgError {
    #[error("message file too short")]
    TooShort,
    #[error("message table truncated")]
    TruncatedTable,
    #[error("message instruction out of range at {0:#x}")]
    BadInstruction(usize),
}

pub type Result<T> = std::result::Result<T, FrontMsgError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableEntry {
    pub offset: u32,
    pub weight: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub off: usize,
    pub time: u16,
    pub opcode: u8,
    pub arg_size: u8,
}

impl Instruction {
    pub fn next_offset(&self) -> usize {
        self.off + 4 + usize::from(self.arg_size)
    }
}

#[derive(Clone, Debug)]
pub struct MessageFile {
    data: Vec<u8>,
    pub entries: Vec<TableEntry>,
}

/// Decode a TH09 dialogue string from `src` until the zero terminator.
pub fn decode_string(src: &[u8]) -> SjisString {
    let mut key = 0x77u8;
    let mut step = 7u8;
    let mut out = Vec::new();
    for &b in src {
        let decoded = b ^ key;
        if decoded == 0 {
            break;
        }
        out.push(decoded);
        key = key.wrapping_add(step);
        step = step.wrapping_add(0x10);
    }
    SjisString(out)
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

impl MessageFile {
    pub fn parse(data: Vec<u8>) -> Result<Self> {
        if data.len() < 4 {
            return Err(FrontMsgError::TooShort);
        }
        let count = u32_at(&data, 0).cast_signed();
        if count < 0 || data.len() < 4 + count as usize * 8 {
            return Err(FrontMsgError::TruncatedTable);
        }
        let mut entries = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let at = 4 + i * 8;
            entries.push(TableEntry {
                offset: u32_at(&data, at),
                weight: u32_at(&data, at + 4).cast_signed(),
            });
        }
        Ok(Self { data, entries })
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Instruction at absolute file offset. Arguments follow at `off + 4` and
    /// span `opcode` is decoded by the caller.
    pub fn instruction(&self, off: usize) -> Option<Instruction> {
        let h = self.data.get(off..off.checked_add(4)?)?;
        let arg_size = h[3];
        let end = off.checked_add(4 + usize::from(arg_size))?;
        if end > self.data.len() {
            return None;
        }
        Some(Instruction {
            off,
            time: u16::from_le_bytes([h[0], h[1]]),
            opcode: h[2],
            arg_size,
        })
    }

    pub fn args(&self, ins: &Instruction) -> &[u8] {
        let start = ins.off + 4;
        let end = (start + usize::from(ins.arg_size)).min(self.data.len());
        self.data.get(start..end).unwrap_or(&[])
    }

    pub fn i16_arg(&self, ins: &Instruction, k: usize) -> i16 {
        let a = self.args(ins);
        let o = 2 * k;
        i16::from_le_bytes([
            a.get(o).copied().unwrap_or(0),
            a.get(o + 1).copied().unwrap_or(0),
        ])
    }

    pub fn i32_arg(&self, ins: &Instruction, k: usize) -> i32 {
        let a = self.args(ins);
        u32_at(a, 4 * k).cast_signed()
    }

    pub fn u8_arg(&self, ins: &Instruction, k: usize) -> u8 {
        self.args(ins).get(k).copied().unwrap_or(0)
    }

    /// Decode a text string starting at argument byte offset `from`.
    pub fn string(&self, ins: &Instruction, from: usize) -> SjisString {
        let a = self.args(ins);
        let Some(rest) = a.get(from..) else {
            return SjisString::default();
        };
        decode_string(rest)
    }

    /// First instruction of entry `index`, following its relative offset.
    pub fn entry_instruction(&self, index: usize) -> Option<Instruction> {
        let off = self.entries.get(index)?.offset as usize;
        self.instruction(off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_string(s: &[u8]) -> Vec<u8> {
        let mut key = 0x77u8;
        let mut step = 7u8;
        let mut out = Vec::new();
        for &b in s {
            out.push(b ^ key);
            key = key.wrapping_add(step);
            step = step.wrapping_add(0x10);
        }
        out.push(key);
        out
    }

    #[test]
    fn string_codec_round_trip() {
        let plain = [0x83, 0x76, 0x83, 0x8C, b'!'];
        let enc = encode_string(&plain);
        assert_eq!(decode_string(&enc).as_bytes(), plain);
    }

    #[test]
    fn table_and_instruction_parse() {
        let mut d = Vec::new();
        d.extend_from_slice(&2i32.to_le_bytes());
        d.extend_from_slice(&20u32.to_le_bytes());
        d.extend_from_slice(&100i32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        // entry 0 starts after the 4-byte count and two 8-byte entries (offset 20).
        let text = encode_string(b"hi");
        let arg_size = 4 + text.len();
        d.push(10);
        d.push(0);
        d.push(3);
        d.push(arg_size as u8);
        d.extend_from_slice(&0i16.to_le_bytes());
        d.extend_from_slice(&0i16.to_le_bytes());
        d.extend_from_slice(&text);
        // opcode 0 terminator
        d.extend_from_slice(&[0, 0, 0, 4]);
        d.extend_from_slice(&[0; 4]);

        let mf = MessageFile::parse(d).expect("msg");
        assert_eq!(mf.entries.len(), 2);
        assert_eq!(mf.entries[0].offset, 20);
        assert_eq!(mf.entries[0].weight, 100);
        let ins = mf.entry_instruction(0).expect("ins");
        assert_eq!((ins.time, ins.opcode), (10, 3));
        assert_eq!(mf.i16_arg(&ins, 1), 0);
        assert_eq!(mf.string(&ins, 4).as_bytes(), b"hi");
        let end = mf.instruction(ins.next_offset()).expect("end");
        assert_eq!(end.opcode, 0);
    }
}
