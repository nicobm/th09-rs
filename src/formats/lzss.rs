//! ZUN LZSS codec used by PBGZ archives, `score.dat` and T9RP replays.
//!
//! Wire format: 1 flag bit per token. A set flag is followed by 8 literal bits;
//! a clear flag is followed by a 13-bit dictionary offset and a 4-bit match
//! length (stored length + 3 bytes). Offset 0 ends the stream. The 0x2000-byte
//! ring starts at cursor 1, matching `Lzss::Decode` in th09.exe.

const DICT_SIZE: usize = 0x2000;
const DICT_MASK: usize = DICT_SIZE - 1;

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    mask: u8,
    cur: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            mask: 0x80,
            cur: 0,
        }
    }

    fn bit(&mut self) -> u32 {
        if self.mask == 0x80 {
            self.cur = self.data.get(self.pos).copied().unwrap_or(0);
            self.pos += 1;
        }
        let b = u32::from(self.cur & self.mask != 0);
        self.mask >>= 1;
        if self.mask == 0 {
            self.mask = 0x80;
        }
        b
    }

    fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |acc, _| (acc << 1) | self.bit())
    }
}

/// Decode one LZSS stream. `size_hint` is the caller's decompressed length
/// hint (used only for preallocation); the stream's end marker terminates it.
pub fn decompress(input: &[u8], size_hint: usize) -> Vec<u8> {
    let mut ring = [0u8; DICT_SIZE];
    let mut rp = 1usize;
    // A single input bit can produce at most one output byte.
    let cap = size_hint.min(input.len().saturating_mul(8));
    let mut out = Vec::with_capacity(cap);
    let mut br = BitReader::new(input);
    loop {
        if br.pos > input.len() {
            break;
        }
        if br.bit() != 0 {
            let c = br.bits(8) as u8;
            out.push(c);
            ring[rp] = c;
            rp = (rp + 1) & DICT_MASK;
        } else {
            let off = br.bits(13) as usize;
            if off == 0 {
                break;
            }
            let len = br.bits(4) as usize + 3;
            for i in 0..len {
                let c = ring[(off + i) & DICT_MASK];
                out.push(c);
                ring[rp] = c;
                rp = (rp + 1) & DICT_MASK;
            }
        }
    }
    out
}

struct BitWriter {
    out: Vec<u8>,
    cur: u8,
    mask: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            cur: 0,
            mask: 0x80,
        }
    }

    fn bits(&mut self, value: u32, n: u32) {
        for shift in (0..n).rev() {
            if (value >> shift) & 1 != 0 {
                self.cur |= self.mask;
            }
            self.mask >>= 1;
            if self.mask == 0 {
                self.out.push(self.cur);
                self.cur = 0;
                self.mask = 0x80;
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.mask != 0x80 {
            self.out.push(self.cur);
        }
        self.out
    }
}

/// Encode a byte slice to a valid ZUN LZSS stream. The greedy matcher is
/// byte-compatible with the original decoder; byte-identical output to the
/// original encoder is not required for archives, scores or replays.
pub fn compress(input: &[u8]) -> Vec<u8> {
    const MAX_MATCH: usize = 18;
    // Keep the generated offset inside the 13-bit window and never use offset 0
    // (the end marker).
    const WINDOW: usize = DICT_SIZE - MAX_MATCH;

    let mut w = BitWriter::new();
    let mut head: std::collections::HashMap<[u8; 3], Vec<usize>> =
        std::collections::HashMap::new();
    let mut i = 0usize;
    while i < input.len() {
        let mut best_pos = 0usize;
        let mut best_len = 0usize;
        if i + 3 <= input.len() {
            let key = [input[i], input[i + 1], input[i + 2]];
            if let Some(candidates) = head.get(&key) {
                for &j in candidates.iter().rev() {
                    if i - j > WINDOW {
                        break;
                    }
                    // Position zero in the dictionary would encode as the end marker.
                    if (j + 1) & DICT_MASK == 0 {
                        continue;
                    }
                    let n = (0..MAX_MATCH.min(input.len() - i))
                        .take_while(|&k| input[j + k] == input[i + k])
                        .count();
                    if n > best_len {
                        best_len = n;
                        best_pos = j;
                        if n == MAX_MATCH {
                            break;
                        }
                    }
                }
            }
        }
        let emitted = if best_len >= 3 {
            w.bits(0, 1);
            w.bits(((best_pos + 1) & DICT_MASK) as u32, 13);
            w.bits((best_len - 3) as u32, 4);
            best_len
        } else {
            w.bits(1, 1);
            w.bits(u32::from(input[i]), 8);
            1
        };
        for k in i..i + emitted {
            if k + 3 <= input.len() {
                head.entry([input[k], input[k + 1], input[k + 2]])
                    .or_default()
                    .push(k);
            }
        }
        i += emitted;
    }
    w.bits(0, 1);
    w.bits(0, 13);
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_varied_inputs() {
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            b"a".to_vec(),
            b"abc".to_vec(),
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_vec(),
            b"The quick brown fox jumps over the lazy dog. ".repeat(40),
            (0..4096u32).map(|i| (i * 37 % 251) as u8).collect(),
        ];
        for data in cases {
            let packed = compress(&data);
            let unpacked = decompress(&packed, data.len());
            assert_eq!(unpacked, data);
        }
    }

    #[test]
    fn truncated_input_does_not_panic() {
        let packed = compress(b"hello hello hello hello");
        for n in 0..packed.len() {
            let _ = decompress(&packed[..n], 64);
        }
        let _ = decompress(&[0xff; 3], 10_000);
    }
}
