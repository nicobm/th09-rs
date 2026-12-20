//! TH09 block cipher (`FileSystem::Decrypt` / `Encrypt`) and the eight
//! payload decryption rows used by `TryDecryptFromTable`.

/// One row of the payload cipher table at the original `g_DecryptParams`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CryptRow {
    pub key: u8,
    pub xor_value: u8,
    pub xor_inc: u8,
    pub chunk_size: usize,
    pub max_bytes: usize,
}

pub const ROWS: [CryptRow; 8] = [
    CryptRow { key: 0x5D, xor_value: 0x1B, xor_inc: 0x37, chunk_size: 0x0040, max_bytes: 0x2800 },
    CryptRow { key: 0x74, xor_value: 0x51, xor_inc: 0xE9, chunk_size: 0x0040, max_bytes: 0x3000 },
    CryptRow { key: 0x71, xor_value: 0xC1, xor_inc: 0x51, chunk_size: 0x0400, max_bytes: 0x0400 },
    CryptRow { key: 0x8A, xor_value: 0x03, xor_inc: 0x19, chunk_size: 0x0400, max_bytes: 0x0400 },
    CryptRow { key: 0x95, xor_value: 0xAB, xor_inc: 0xCD, chunk_size: 0x0200, max_bytes: 0x1000 },
    CryptRow { key: 0xB7, xor_value: 0x12, xor_inc: 0x34, chunk_size: 0x0400, max_bytes: 0x0400 },
    CryptRow { key: 0x9D, xor_value: 0x35, xor_inc: 0x97, chunk_size: 0x0080, max_bytes: 0x2800 },
    CryptRow { key: 0xAA, xor_value: 0x99, xor_inc: 0x37, chunk_size: 0x0400, max_bytes: 0x1000 },
];

pub const SIGNATURE: [u8; 3] = [0x85, 0xA4, 0xDA];

/// Header-table cipher for the PBGZ archive header and score.dat/replay files.
pub const fn row(key: u8, xor_value: u8, xor_inc: u8, chunk_size: usize, max_bytes: usize) -> CryptRow {
    CryptRow {
        key,
        xor_value,
        xor_inc,
        chunk_size,
        max_bytes,
    }
}

/// Decrypt `src` with the original block/stride permutation.
pub fn decrypt(src: &[u8], r: CryptRow) -> Vec<u8> {
    crypt(src, r.xor_value, r.xor_inc, r.chunk_size, r.max_bytes, false)
}

/// Encrypt `src` with the inverse of [`decrypt`].
pub fn encrypt(src: &[u8], r: CryptRow) -> Vec<u8> {
    crypt(src, r.xor_value, r.xor_inc, r.chunk_size, r.max_bytes, true)
}

/// Convenience wrapper matching `FileSystem::Decrypt(data, size, xor, inc, block, max)`.
pub fn block_decrypt(src: &[u8], key: u8, step: u8, block: usize, limit: usize) -> Vec<u8> {
    crypt(src, key, step, block, limit, false)
}

/// Convenience wrapper matching `FileSystem::Encrypt`.
pub fn block_encrypt(src: &[u8], key: u8, step: u8, block: usize, limit: usize) -> Vec<u8> {
    crypt(src, key, step, block, limit, true)
}

fn crypt(src: &[u8], mut key: u8, step: u8, block: usize, limit: usize, enc: bool) -> Vec<u8> {
    if block == 0 {
        return src.to_vec();
    }
    let len = src.len();
    let mut out = src.to_vec();
    let rem = len % block;
    let tail = if rem < block / 4 { rem } else { 0 } + (len & 1);
    let mut left = len.saturating_sub(tail);
    let mut budget = limit.cast_signed();
    let mut pos = 0usize;
    while left > 0 && budget > 0 {
        let b = left.min(block);
        let mut s = pos;
        for half in 0..2 {
            let mut d = pos + b - 1 - half;
            let n = if half == 0 { b.div_ceil(2) } else { b / 2 };
            for _ in 0..n {
                if enc {
                    out[s] = src[d] ^ key;
                } else {
                    out[d] = src[s] ^ key;
                }
                key = key.wrapping_add(step);
                s += 1;
                d = d.wrapping_sub(2);
            }
        }
        pos += b;
        left -= b;
        budget -= block.cast_signed();
    }
    out
}

/// Try the TH09 4-byte payload signature/table decryption. If the input does
/// not start with the cipher signature or the key is not in the table, the
/// original returns the buffer unchanged. On a hit, the 4-byte header is
/// stripped and the remaining bytes are decrypted with the matching row.
pub fn decrypt_entry(data: Vec<u8>) -> Vec<u8> {
    if data.len() < 4 {
        return data;
    }
    if data[0] != SIGNATURE[0].wrapping_sub(0x20)
        || data[1] != SIGNATURE[1].wrapping_sub(0x40)
        || data[2] != SIGNATURE[2].wrapping_sub(0x60)
    {
        return data;
    }
    let target = data[3];
    let mut found = None;
    for (i, r) in ROWS.iter().enumerate() {
        let biased = r
            .key
            .wrapping_sub(0x10u8.wrapping_mul((i as u8).wrapping_add(1)));
        if target == biased {
            found = Some(*r);
            break;
        }
    }
    let Some(r) = found else {
        return data;
    };
    decrypt(&data[4..], r)
}

/// Read `u16` at an offset or 0.
pub fn u16_at(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u16::from_le_bytes)
}

/// Read `u32` at an offset or 0.
pub fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_round_trip() {
        for len in [1usize, 2, 3, 7, 12, 0x80, 0x101, 0x400, 0x999] {
            let data: Vec<u8> = (0..len).map(|i| (i * 73 + 11) as u8).collect();
            let e = block_encrypt(&data, 0x3A, 0xCD, 0x100, 0xC00);
            let d = block_decrypt(&e, 0x3A, 0xCD, 0x100, 0xC00);
            assert_eq!(d, data, "len {len}");
        }
    }

    #[test]
    fn table_payload_round_trip() {
        let plain = b"hello encrypted asset payload".repeat(4);
        for (i, r) in ROWS.iter().enumerate() {
            let mut raw = Vec::new();
            raw.extend_from_slice(&[
                SIGNATURE[0].wrapping_sub(0x20),
                SIGNATURE[1].wrapping_sub(0x40),
                SIGNATURE[2].wrapping_sub(0x60),
                r.key.wrapping_sub(0x10u8.wrapping_mul((i as u8).wrapping_add(1))),
            ]);
            raw.extend_from_slice(&encrypt(&plain, *r));
            let got = decrypt_entry(raw);
            assert_eq!(got, plain, "row {i}");
        }
    }

    #[test]
    fn plain_payload_passes_through() {
        let data = b"not encrypted".to_vec();
        assert_eq!(decrypt_entry(data.clone()), data);
    }
}
