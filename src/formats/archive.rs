//! `th09.dat` PBGZ archive reader: encrypted header, encrypted + LZSS file
//! table and encrypted/LZSS payload entries.

use std::collections::HashMap;

use crate::formats::crypt::{CryptRow, block_decrypt, decrypt_entry};
use crate::formats::lzss;

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("not a PBGZ archive")]
    NotPbgz,
    #[error("bad PBGZ header (count {count}, table offset {table_off:#x})")]
    BadHeader { count: i32, table_off: usize },
    #[error("bad PBGZ file table")]
    BadTable,
    #[error("{0} not in archive")]
    NotFound(String),
    #[error("entry {0} out of bounds")]
    OutOfBounds(String),
}

pub type Result<T> = std::result::Result<T, ArchiveError>;

const MAGIC: &[u8; 4] = b"PBGZ";
const COUNT_BIAS: u32 = 123_456;
const TABLE_OFF_BIAS: u32 = 345_678;
const TABLE_SIZE_BIAS: u32 = 567_891;
const HEADER_CIPHER: CryptRow = CryptRow {
    key: 0,
    xor_value: 0x1B,
    xor_inc: 0x37,
    chunk_size: 0x0C,
    max_bytes: 0x400,
};
const TABLE_CIPHER: CryptRow = CryptRow {
    key: 0,
    xor_value: 0x3E,
    xor_inc: 0x9B,
    chunk_size: 0x80,
    max_bytes: 0x400,
};

#[derive(Clone, Debug)]
pub struct Entry {
    /// ASCII-lowercased lookup key.
    pub key: String,
    pub name: String,
    pub offset: usize,
    pub decompressed_size: usize,
    pub field_c: u32,
    pub end: usize,
}

pub struct Archive {
    data: Vec<u8>,
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn read_cstr(b: &[u8], at: usize) -> Option<(String, usize)> {
    let rest = b.get(at..)?;
    let nul = rest.iter().position(|&c| c == 0)?;
    let name = String::from_utf8_lossy(&rest[..nul]).into_owned();
    Some((name, at + nul + 1))
}

impl Archive {
    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        if data.len() < 16 || &data[..4] != MAGIC {
            return Err(ArchiveError::NotPbgz);
        }
        let hdr = block_decrypt(
            &data[4..16],
            HEADER_CIPHER.xor_value,
            HEADER_CIPHER.xor_inc,
            HEADER_CIPHER.chunk_size,
            HEADER_CIPHER.max_bytes,
        );
        let count = u32_at(&hdr, 0)
            .unwrap_or(0)
            .wrapping_sub(COUNT_BIAS)
            .cast_signed();
        let table_off = u32_at(&hdr, 4)
            .unwrap_or(0)
            .wrapping_sub(TABLE_OFF_BIAS) as usize;
        let table_size = u32_at(&hdr, 8)
            .unwrap_or(0)
            .wrapping_sub(TABLE_SIZE_BIAS) as usize;
        if count <= 0 || table_off >= data.len() {
            return Err(ArchiveError::BadHeader { count, table_off });
        }
        let count = count.cast_unsigned() as usize;
        let table_raw = block_decrypt(
            &data[table_off..],
            TABLE_CIPHER.xor_value,
            TABLE_CIPHER.xor_inc,
            TABLE_CIPHER.chunk_size,
            TABLE_CIPHER.max_bytes,
        );
        let table = lzss::decompress(&table_raw, table_size);

        let mut entries = Vec::with_capacity(count);
        let mut p = 0usize;
        for _ in 0..count {
            let (name, next) = read_cstr(&table, p).ok_or(ArchiveError::BadTable)?;
            p = next;
            let offset = u32_at(&table, p).ok_or(ArchiveError::BadTable)? as usize;
            let decompressed_size =
                u32_at(&table, p + 4).ok_or(ArchiveError::BadTable)? as usize;
            let field_c = u32_at(&table, p + 8).ok_or(ArchiveError::BadTable)?;
            p += 12;
            let key = name.to_ascii_lowercase();
            entries.push(Entry {
                key,
                name,
                offset,
                decompressed_size,
                field_c,
                end: table_off,
            });
        }
        let mut index = HashMap::with_capacity(entries.len());
        for i in 0..entries.len() {
            let end = if i + 1 < entries.len() {
                entries[i + 1].offset
            } else {
                table_off
            };
            entries[i].end = end;
            // PbgArchive::FindEntry walks entries in table order, first match wins.
            index.entry(entries[i].key.clone()).or_insert(i);
        }
        Ok(Self {
            data,
            entries,
            index,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn names(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.name.clone()).collect()
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        let key = name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(name)
            .to_ascii_lowercase();
        self.index.get(&key).map(|&i| &self.entries[i])
    }

    pub fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Read, LZSS-decompress and (when signed) decrypt one archive member.
    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        let e = self
            .find(name)
            .ok_or_else(|| ArchiveError::NotFound(name.to_owned()))?;
        if e.offset > e.end || e.end > self.data.len() {
            return Err(ArchiveError::OutOfBounds(e.name.clone()));
        }
        let compressed = &self.data[e.offset..e.end];
        let mut out = lzss::decompress(compressed, e.decompressed_size);
        if out.len() > e.decompressed_size {
            out.truncate(e.decompressed_size);
        }
        Ok(decrypt_entry(out))
    }

    /// Read a member and parse its first four bytes as a little-endian `u32`.
    pub fn read_u32(&self, name: &str) -> Result<u32> {
        let data = self.read(name)?;
        Ok(u32_at(&data, 0).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::crypt::{encrypt, ROWS, SIGNATURE};

    fn build_archive(entries: &[(&str, &[u8], Option<usize>)]) -> Vec<u8> {
        // Lay out payloads right after the 16-byte header.
        let mut payload_area = Vec::new();
        let mut meta: Vec<(String, u32, u32, u32)> = Vec::new();
        for (name, plain, row_idx) in entries {
            let offset = 16 + payload_area.len();
            let stored: Vec<u8> = match row_idx {
                None => plain.to_vec(),
                Some(i) => {
                    let r = ROWS[*i];
                    let mut raw = vec![
                        SIGNATURE[0].wrapping_sub(0x20),
                        SIGNATURE[1].wrapping_sub(0x40),
                        SIGNATURE[2].wrapping_sub(0x60),
                        r.key.wrapping_sub(0x10u8.wrapping_mul((*i as u8).wrapping_add(1))),
                    ];
                    raw.extend_from_slice(&encrypt(plain, r));
                    raw
                }
            };
            let compressed = lzss::compress(&stored);
            payload_area.extend_from_slice(&compressed);
            let stored_len = stored.len() as u32;
            meta.push(((*name).to_owned(), offset as u32, stored_len, 0));
        }
        let table_off = 16 + payload_area.len();
        let mut table = Vec::new();
        for (name, offset, size, field_c) in &meta {
            table.extend_from_slice(name.as_bytes());
            table.push(0);
            table.extend_from_slice(&offset.to_le_bytes());
            table.extend_from_slice(&size.to_le_bytes());
            table.extend_from_slice(&field_c.to_le_bytes());
        }
        let compressed_table = lzss::compress(&table);
        let table_size = table.len() as u32;
        let enc_table = encrypt(&compressed_table, TABLE_CIPHER);
        let mut header = Vec::new();
        header.extend_from_slice(&(meta.len() as u32 + COUNT_BIAS).to_le_bytes());
        header.extend_from_slice(&(table_off as u32 + TABLE_OFF_BIAS).to_le_bytes());
        header.extend_from_slice(&(table_size + TABLE_SIZE_BIAS).to_le_bytes());
        let enc_header = encrypt(&header, HEADER_CIPHER);
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&enc_header);
        out.extend_from_slice(&payload_area);
        out.extend_from_slice(&enc_table);
        out
    }

    #[test]
    fn read_plain_and_encrypted_entries() {
        let a = build_archive(&[
            ("plain.txt", b"hello world", None),
            ("secret.dat", b"secret payload payload", Some(2)),
            ("empty.bin", b"", None),
        ]);
        let ar = Archive::from_bytes(a).expect("archive");
        assert_eq!(ar.names(), ["plain.txt", "secret.dat", "empty.bin"]);
        assert_eq!(ar.read("PLAIN.TXT").expect("plain"), b"hello world");
        assert_eq!(
            ar.read("secret.dat").expect("secret"),
            b"secret payload payload"
        );
        assert_eq!(ar.read("empty.bin").expect("empty"), b"");
        assert!(matches!(ar.read("missing"), Err(ArchiveError::NotFound(_))));
    }

    #[test]
    fn cipher_table_constants_match_th09() {
        // These exact (xor, increment, chunk, limit) tuples were recovered from
        // th09.exe; transposing xor/step silently breaks real th09.dat loading
        // while self-consistent round trips still pass.
        assert_eq!(
            (HEADER_CIPHER.xor_value, HEADER_CIPHER.xor_inc, HEADER_CIPHER.chunk_size, HEADER_CIPHER.max_bytes),
            (0x1B, 0x37, 0x0C, 0x400)
        );
        assert_eq!(
            (TABLE_CIPHER.xor_value, TABLE_CIPHER.xor_inc, TABLE_CIPHER.chunk_size, TABLE_CIPHER.max_bytes),
            (0x3E, 0x9B, 0x80, 0x400)
        );
    }

    #[test]
    fn rejects_non_archive() {
        assert!(matches!(
            Archive::from_bytes(b"not an archive".to_vec()),
            Err(ArchiveError::NotPbgz)
        ));
        assert!(Archive::from_bytes(Vec::new()).is_err());
    }
}
