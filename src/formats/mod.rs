//! Pure parsers and writers for the TH09 on-disk formats: PBGZ archives,
//! LZSS/cipher codecs, ANM, ECL, STD, FrontMessage, replay, score.dat,
//! th09.cfg and thbgm.fmt. Bytes in, plain structs out; no filesystem IO.

#![forbid(unsafe_code)]

pub mod anm;
pub mod archive;
pub mod cfg;
pub mod crypt;
pub mod ecl;
pub mod frontmsg;
pub mod img;
pub mod lzss;
pub mod midi;
pub mod reader;
pub mod replay;
pub mod score;
pub mod sht;
pub mod sjis;
pub mod std;
pub mod thbgm;

/// Random draws needed by the original savers (`RngRuntimeView`).
pub trait ScoreRng {
    fn u16_mod(&mut self, max: u16) -> u16;
    fn u32_mod(&mut self, max: u32) -> u32;
}

/// Legacy byte-oriented random source for future format writers.
pub trait ByteSource {
    fn next_byte(&mut self) -> u8;
}
