//! TH09 `score.dat`: encrypted/LZSS container with TH9K, HSCR high-score
//! records, LSNM last-name, PLST play statistics and VRSM version chapters.

use crate::formats::crypt::{block_decrypt, block_encrypt};
use crate::formats::lzss;
use crate::formats::reader::{Reader, Truncated, put_u32, u16_at, u32_at};
use crate::formats::ScoreRng;

pub const HEADER_SIZE: usize = 0x18;
pub const RECORD_SIZE: usize = 0x2C;
pub const RECORDS_PER_BUCKET: usize = 5;
pub const CATEGORIES: usize = 16;
pub const DIFFICULTIES: usize = 5;
pub const TABLE_RECORDS: usize = CATEGORIES * DIFFICULTIES * RECORDS_PER_BUCKET;
pub const LAST_NAME_SIZE: usize = 0x18;
pub const PLAY_STATS_SIZE: usize = 0x1FC;
pub const VERSION_SIZE: usize = 0x1C;

pub const MAGIC_TH9K: u32 = 0x4B39_4854;
pub const MAGIC_HSCR: u32 = 0x5243_5348;
pub const MAGIC_LSNM: u32 = 0x4D4E_534C;
pub const MAGIC_PLST: u32 = 0x5453_4C50;
pub const MAGIC_VRSM: u32 = 0x4D53_5256;

/// v1.50a executable identity recorded by VRSM and replay headers.
pub const EXE_SIZE: u32 = 685_056;
pub const EXE_CHECKSUM: u32 = 2_884_521_103;
pub const EXE_VERSION: &[u8; 5] = b"0150a";

const SCORE_CIPHER: (u8, u8, usize, usize) = (0x3A, 0xCD, 0x100, 0xC00);

#[derive(Debug, thiserror::Error)]
pub enum ScoreError {
    #[error("score.dat too short")]
    TooShort,
    #[error("score.dat checksum or header mismatch")]
    Header,
    #[error("score.dat missing TH9K chapter")]
    NoTh9k,
    #[error("score.dat chapter invalid at {0:#x}")]
    BadChapter(usize),
    #[error("score.dat config/version invalid")]
    BadVersion,
    #[error("score.dat: {0}")]
    Truncated(#[from] Truncated),
}

pub type Result<T> = std::result::Result<T, ScoreError>;

/// 0x2C-byte HSCR high-score record.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreRecord {
    pub magic: u32,
    pub chapter_size: u16,
    pub chapter_size_copy: u16,
    pub version: u8,
    pub runtime_marker: u8,
    pub unknown_0a: [u8; 2],
    pub score: u32,
    pub value_10: f32,
    pub category0: u8,
    pub category1: u8,
    pub rank: u8,
    pub unknown_17: u8,
    pub name: [u8; 9],
    pub date: [u8; 6],
    pub unknown_27: [u8; 4],
    pub score_digit: i8,
}

impl ScoreRecord {
    pub fn default_for(category0: u8, category1: u8, rank: u8) -> Self {
        let mut name = [0u8; 9];
        name[..8].copy_from_slice(b"No Name ");
        let mut date = [0u8; 6];
        date[..5].copy_from_slice(b"--/--");
        Self {
            magic: MAGIC_HSCR,
            chapter_size: RECORD_SIZE as u16,
            chapter_size_copy: RECORD_SIZE as u16,
            version: 2,
            runtime_marker: 0,
            unknown_0a: [0; 2],
            score: 100_000u32.saturating_sub(20_000 * u32::from(rank)),
            value_10: 0.0,
            category0,
            category1,
            rank,
            unknown_17: 0,
            name,
            date,
            unknown_27: [0; 4],
            score_digit: 0,
        }
    }

    pub fn parse(b: &[u8]) -> Result<Self> {
        if b.len() < RECORD_SIZE {
            return Err(ScoreError::Truncated(Truncated { at: b.len() }));
        }
        let mut r = Reader::new(b);
        Ok(Self {
            magic: r.u32()?,
            chapter_size: r.u16()?,
            chapter_size_copy: r.u16()?,
            version: r.u8()?,
            runtime_marker: r.u8()?,
            unknown_0a: r.array::<2>()?,
            score: r.u32()?,
            value_10: r.f32()?,
            category0: r.u8()?,
            category1: r.u8()?,
            rank: r.u8()?,
            unknown_17: r.u8()?,
            name: r.array::<9>()?,
            date: r.array::<6>()?,
            unknown_27: r.array::<4>()?,
            score_digit: r.i8()?,
        })
    }

    pub fn to_bytes(&self) -> [u8; RECORD_SIZE] {
        let mut b = [0u8; RECORD_SIZE];
        put_u32(&mut b, 0, self.magic);
        b[4..6].copy_from_slice(&self.chapter_size.to_le_bytes());
        b[6..8].copy_from_slice(&self.chapter_size_copy.to_le_bytes());
        b[8] = self.version;
        b[9] = self.runtime_marker;
        b[10..12].copy_from_slice(&self.unknown_0a);
        put_u32(&mut b, 0x0C, self.score);
        b[0x10..0x14].copy_from_slice(&self.value_10.to_bits().to_le_bytes());
        b[0x14] = self.category0;
        b[0x15] = self.category1;
        b[0x16] = self.rank;
        b[0x17] = self.unknown_17;
        b[0x18..0x21].copy_from_slice(&self.name);
        b[0x21..0x27].copy_from_slice(&self.date);
        b[0x27..0x2B].copy_from_slice(&self.unknown_27);
        b[0x2B] = self.score_digit.cast_unsigned();
        b
    }

    pub fn name_str(&self) -> String {
        let end = self.name.iter().position(|&c| c == 0).unwrap_or(self.name.len());
        String::from_utf8_lossy(&self.name[..end]).into_owned()
    }

    /// `TitleScoreRecordView::InsertIntoTable`: insert by descending score,
    /// shift lower ranks, assign the actual rank; returns the inserted rank or 99.
    pub fn insert_into(&self, table: &mut [ScoreRecord; TABLE_RECORDS]) -> usize {
        let bucket = usize::from(self.category0) * DIFFICULTIES * RECORDS_PER_BUCKET
            + usize::from(self.category1) * RECORDS_PER_BUCKET;
        if bucket + RECORDS_PER_BUCKET > table.len() || self.category0 as usize >= CATEGORIES || self.category1 as usize >= DIFFICULTIES {
            return 99;
        }
        let mut rank_index = RECORDS_PER_BUCKET;
        for i in 0..RECORDS_PER_BUCKET {
            if self.score >= table[bucket + i].score {
                rank_index = i;
                break;
            }
        }
        if rank_index < RECORDS_PER_BUCKET {
            for i in (rank_index + 1..RECORDS_PER_BUCKET).rev() {
                table[bucket + i] = table[bucket + i - 1].clone();
                table[bucket + i].rank = i as u8;
            }
            table[bucket + rank_index] = self.clone();
            table[bucket + rank_index].rank = rank_index as u8;
            rank_index
        } else {
            99
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastNameRecord {
    pub magic: u32,
    pub chapter_size: u16,
    pub chapter_size_copy: u16,
    pub version: u8,
    pub runtime_marker: u8,
    pub unknown_0a: [u8; 2],
    pub name: [u8; 9],
    pub padding: [u8; 3],
}

impl Default for LastNameRecord {
    fn default() -> Self {
        let mut name = [0u8; 9];
        name[..8].fill(b' ');
        Self {
            magic: MAGIC_LSNM,
            chapter_size: LAST_NAME_SIZE as u16,
            chapter_size_copy: LAST_NAME_SIZE as u16,
            version: 1,
            runtime_marker: 0,
            unknown_0a: [0; 2],
            name,
            padding: [0; 3],
        }
    }
}

impl LastNameRecord {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < LAST_NAME_SIZE {
            return None;
        }
        let magic = u32_at(b, 0);
        if magic != MAGIC_LSNM || b[8] != 1 {
            return None;
        }
        Some(Self {
            magic,
            chapter_size: u16_at(b, 4),
            chapter_size_copy: u16_at(b, 6),
            version: b[8],
            runtime_marker: b[9],
            unknown_0a: [b[0x0A], b[0x0B]],
            name: b[0x0C..0x15].try_into().ok()?,
            padding: b[0x15..0x18].try_into().ok()?,
        })
    }

    pub fn to_bytes(&self) -> [u8; LAST_NAME_SIZE] {
        let mut b = [0u8; LAST_NAME_SIZE];
        put_u32(&mut b, 0, self.magic);
        b[4..6].copy_from_slice(&self.chapter_size.to_le_bytes());
        b[6..8].copy_from_slice(&self.chapter_size_copy.to_le_bytes());
        b[8] = self.version;
        b[9] = self.runtime_marker;
        b[0x0A..0x0C].copy_from_slice(&self.unknown_0a);
        b[0x0C..0x15].copy_from_slice(&self.name);
        b[0x15..0x18].copy_from_slice(&self.padding);
        b
    }
}

/// 0x1FC-byte PLST statistics record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayStatsRecord {
    pub magic: u32,
    pub chapter_size: u16,
    pub chapter_size_copy: u16,
    pub version: u8,
    pub runtime_marker: u8,
    pub unknown_0a: [u8; 2],
    pub total_ms: [u32; 4],
    pub game_ms: [u32; 4],
    pub bgm_unlocked: [u8; 32],
    pub character_unlocked: [[u8; 16]; 3],
    pub character_stats: [[i32; 6]; 16],
}

impl Default for PlayStatsRecord {
    fn default() -> Self {
        let mut bgm_unlocked = [0u8; 32];
        bgm_unlocked[0] = 1;
        let mut character_unlocked = [[0u8; 16]; 3];
        for i in 0..5 {
            character_unlocked[0][i] = 1;
            character_unlocked[1][i] = 1;
        }
        Self {
            magic: MAGIC_PLST,
            chapter_size: PLAY_STATS_SIZE as u16,
            chapter_size_copy: PLAY_STATS_SIZE as u16,
            version: 3,
            runtime_marker: 0,
            unknown_0a: [0; 2],
            total_ms: [0; 4],
            game_ms: [0; 4],
            bgm_unlocked,
            character_unlocked,
            character_stats: [[0; 6]; 16],
        }
    }
}

impl PlayStatsRecord {
    /// `PlayStatsRecordView::IncrementCharacterStat` (capped at 999999).
    pub fn increment_character_stat(&mut self, character: i32, stat_index: usize) {
        let Ok(character) = usize::try_from(character) else {
            return;
        };
        if let Some(value) = self
            .character_stats
            .get_mut(character)
            .and_then(|row| row.get_mut(stat_index))
            && *value < 999_999
        {
            *value += 1;
        }
    }

    pub fn set_character_unlocked0(&mut self, character: i32) {
        if let Ok(index) = usize::try_from(character)
            && let Some(slot) = self.character_unlocked[0].get_mut(index)
        {
            *slot = 1;
        }
    }

    pub fn set_character_unlocked1(&mut self, character: i32) {
        if let Ok(index) = usize::try_from(character)
            && let Some(slot) = self.character_unlocked[1].get_mut(index)
        {
            *slot = 1;
        }
    }

    pub fn set_character_unlocked2(&mut self, character: i32) {
        if let Ok(index) = usize::try_from(character)
            && let Some(slot) = self.character_unlocked[2].get_mut(index)
        {
            *slot = 1;
        }
    }

    pub fn has_any_primary_character_stat(&self, character: i32) -> bool {
        let Ok(character) = usize::try_from(character) else {
            return false;
        };
        self.character_stats.get(character).is_some_and(|row| {
            row[0] != 0 || row[1] != 0 || row[2] != 0 || row[3] != 0 || row[4] != 0
        })
    }

    pub fn get_character_stat5(&self, character: i32) -> i32 {
        usize::try_from(character)
            .ok()
            .and_then(|index| self.character_stats.get(index))
            .map_or(0, |row| row[5])
    }

    /// `PlayStatsRecordView::IncrementCharacterStat5` (capped at 999999).
    pub fn increment_character_stat5(&mut self, character: i32) {
        self.increment_character_stat(character, 5);
    }

    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < PLAY_STATS_SIZE {
            return None;
        }
        if u32_at(b, 0) != MAGIC_PLST || b[8] != 3 {
            return None;
        }
        let mut r = Reader::at(b, 0x0C);
        let mut total_ms = [0u32; 4];
        let mut game_ms = [0u32; 4];
        for v in &mut total_ms {
            *v = r.u32().ok()?;
        }
        for v in &mut game_ms {
            *v = r.u32().ok()?;
        }
        let bgm_unlocked = r.array::<32>().ok()?;
        let mut character_unlocked = [[0u8; 16]; 3];
        for c in &mut character_unlocked {
            *c = r.array::<16>().ok()?;
        }
        let mut character_stats = [[0i32; 6]; 16];
        for c in &mut character_stats {
            for v in c.iter_mut() {
                *v = r.i32().ok()?;
            }
        }
        Some(Self {
            magic: MAGIC_PLST,
            chapter_size: u16_at(b, 4),
            chapter_size_copy: u16_at(b, 6),
            version: b[8],
            runtime_marker: b[9],
            unknown_0a: [b[0x0A], b[0x0B]],
            total_ms,
            game_ms,
            bgm_unlocked,
            character_unlocked,
            character_stats,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = vec![0u8; PLAY_STATS_SIZE];
        put_u32(&mut b, 0, self.magic);
        b[4..6].copy_from_slice(&self.chapter_size.to_le_bytes());
        b[6..8].copy_from_slice(&self.chapter_size_copy.to_le_bytes());
        b[8] = self.version;
        b[9] = self.runtime_marker;
        b[0x0A..0x0C].copy_from_slice(&self.unknown_0a);
        let mut o = 0x0C;
        for v in self.total_ms.iter().chain(self.game_ms.iter()) {
            put_u32(&mut b, o, *v);
            o += 4;
        }
        b[0x2C..0x4C].copy_from_slice(&self.bgm_unlocked);
        o = 0x4C;
        for row in &self.character_unlocked {
            b[o..o + 16].copy_from_slice(row);
            o += 16;
        }
        o = 0x7C;
        for row in &self.character_stats {
            for v in row {
                put_u32(&mut b, o, v.cast_unsigned());
                o += 4;
            }
        }
        b
    }

    pub fn add_elapsed_ms(&mut self, elapsed_ms: u32, run_time: bool) {
        let slots = if run_time { &mut self.total_ms } else { &mut self.game_ms };
        let mut d = elapsed_ms;
        slots[0] = slots[0].wrapping_add(d / 3_600_000);
        d %= 3_600_000;
        slots[1] = slots[1].wrapping_add(d / 60_000);
        d %= 60_000;
        slots[2] = slots[2].wrapping_add(d / 1000);
        d %= 1000;
        slots[3] = slots[3].wrapping_add(d);
        if slots[3] >= 1000 {
            slots[2] += slots[3] / 1000;
            slots[3] %= 1000;
        }
        if slots[2] >= 60 {
            slots[1] += slots[2] / 60;
            slots[2] %= 60;
        }
        if slots[1] >= 60 {
            slots[0] += slots[1] / 60;
            slots[1] %= 60;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRecord {
    pub version: [u8; 8],
    pub exe_size: u32,
    pub exe_checksum: u32,
}

impl Default for VersionRecord {
    fn default() -> Self {
        let mut version = [0u8; 8];
        version[..5].copy_from_slice(EXE_VERSION);
        Self {
            version,
            exe_size: EXE_SIZE,
            exe_checksum: EXE_CHECKSUM,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScoreData {
    pub unknown_00: u8,
    pub rng_value1: u8,
    pub rng_value2: u8,
    pub unknown_07: u8,
    pub title_table: [ScoreRecord; TABLE_RECORDS],
    pub last_name: LastNameRecord,
    pub play_stats: PlayStatsRecord,
    pub version_record: VersionRecord,
}

impl Default for ScoreData {
    fn default() -> Self {
        let title_table = std::array::from_fn(|i| {
            let rank = (i % RECORDS_PER_BUCKET) as u8;
            let cat1 = ((i / RECORDS_PER_BUCKET) % DIFFICULTIES) as u8;
            let cat0 = (i / (RECORDS_PER_BUCKET * DIFFICULTIES)) as u8;
            ScoreRecord::default_for(cat0, cat1, rank)
        });
        Self {
            unknown_00: 0,
            rng_value1: 0,
            rng_value2: 0,
            unknown_07: 0,
            title_table,
            last_name: LastNameRecord::default(),
            play_stats: PlayStatsRecord::default(),
            version_record: VersionRecord::default(),
        }
    }
}

impl ScoreData {
    pub fn record(&self, category0: usize, category1: usize, rank: usize) -> Option<&ScoreRecord> {
        if category0 >= CATEGORIES || category1 >= DIFFICULTIES || rank >= RECORDS_PER_BUCKET {
            return None;
        }
        self.title_table
            .get(category0 * DIFFICULTIES * RECORDS_PER_BUCKET + category1 * RECORDS_PER_BUCKET + rank)
    }

    pub fn record_mut(
        &mut self,
        category0: usize,
        category1: usize,
        rank: usize,
    ) -> Option<&mut ScoreRecord> {
        if category0 >= CATEGORIES || category1 >= DIFFICULTIES || rank >= RECORDS_PER_BUCKET {
            return None;
        }
        self.title_table.get_mut(
            category0 * DIFFICULTIES * RECORDS_PER_BUCKET + category1 * RECORDS_PER_BUCKET + rank,
        )
    }

    /// Parse and validate an on-disk `score.dat`. The outer block cipher is
    /// always applied; the payload chapter scan matches `OpenScore` /
    /// `LoadScoreRecords` / `LoadLastName` / `LoadPlayStats`.
    pub fn parse(file: &[u8]) -> Result<Self> {
        if file.len() < HEADER_SIZE {
            return Err(ScoreError::TooShort);
        }
        let mut data = block_decrypt(
            file,
            SCORE_CIPHER.0,
            SCORE_CIPHER.1,
            SCORE_CIPHER.2,
            SCORE_CIPHER.3,
        );
        // Un-obfuscate the rolling XOR over bytes 2..end (key starts at byte 1).
        let mut xor = 0u8;
        let mut shifted = 0usize;
        let mut checksum = 0u16;
        let len = data.len();
        let mut bytes = 1usize;
        let mut to_shift = len - 2;
        while to_shift > 0 {
            xor = xor.wrapping_add(data[bytes]);
            xor = (xor & 0xE0) >> 5 | (xor & 0x1F) << 3;
            data[bytes + 1] ^= xor;
            if shifted >= 2 {
                checksum = checksum.wrapping_add(u16::from(data[bytes + 1]));
            }
            bytes += 1;
            to_shift -= 1;
            shifted += 1;
        }
        let stored_checksum = u16_at(&data, 2);
        let version = u16_at(&data, 4);
        let header_size = u32_at(&data, 8) as usize;
        let total_size = u32_at(&data, 0x0C) as usize;
        let decompressed_payload_size = u32_at(&data, 0x10) as usize;
        let compressed_size = u32_at(&data, 0x14) as usize;
        if stored_checksum != checksum
            || header_size != HEADER_SIZE
            || version != 4
            || compressed_size > data.len().saturating_sub(HEADER_SIZE)
        {
            return Err(ScoreError::Header);
        }
        let payload = lzss::decompress(
            &data[HEADER_SIZE..HEADER_SIZE + compressed_size],
            decompressed_payload_size,
        );
        let mut image = Vec::with_capacity(HEADER_SIZE + payload.len());
        image.extend_from_slice(&data[..HEADER_SIZE]);
        image.extend_from_slice(&payload);
        if total_size > image.len() || total_size < HEADER_SIZE {
            return Err(ScoreError::Header);
        }
        // Chapter scan: every top-level record carries its own 12-byte header.
        let mut out = Self {
            unknown_00: data[0],
            rng_value1: data[1],
            rng_value2: data[6],
            unknown_07: data[7],
            ..Self::default()
        };
        let mut pos = header_size;
        let mut found_th9k = false;
        let end = total_size.min(image.len());
        while pos + 12 <= end {
            let chapter = &image[pos..end];
            let magic = u32_at(chapter, 0);
            let chapter_size = usize::from(u16_at(chapter, 4));
            if magic == MAGIC_TH9K {
                if chapter[8] != 1 {
                    return Err(ScoreError::BadVersion);
                }
                found_th9k = true;
            } else if magic == MAGIC_HSCR && chapter[8] == 2 && chapter_size == RECORD_SIZE {
                let rec = ScoreRecord::parse(chapter)?;
                if (rec.category0 as usize) < CATEGORIES
                    && (rec.category1 as usize) < DIFFICULTIES
                    && (rec.rank as usize) < RECORDS_PER_BUCKET
                {
                    let idx = rec.category0 as usize * DIFFICULTIES * RECORDS_PER_BUCKET
                        + rec.category1 as usize * RECORDS_PER_BUCKET
                        + rec.rank as usize;
                    out.title_table[idx] = rec;
                }
            } else if magic == MAGIC_LSNM && chapter[8] == 1 && chapter_size >= LAST_NAME_SIZE {
                if let Some(rec) = LastNameRecord::parse(chapter) {
                    out.last_name = rec;
                }
            } else if magic == MAGIC_PLST && chapter[8] == 3 && chapter_size >= PLAY_STATS_SIZE {
                if let Some(rec) = PlayStatsRecord::parse(chapter) {
                    out.play_stats = rec;
                }
            } else if magic == MAGIC_VRSM && chapter[8] == 1 && chapter_size >= VERSION_SIZE {
                let mut version = [0u8; 8];
                version.copy_from_slice(&chapter[0x0C..0x14]);
                out.version_record = VersionRecord {
                    version,
                    exe_size: u32_at(chapter, 0x14),
                    exe_checksum: u32_at(chapter, 0x18),
                };
            }
            if chapter_size == 0 || chapter_size > end - pos {
                return Err(ScoreError::BadChapter(pos));
            }
            pos += chapter_size;
        }
        if !found_th9k {
            return Err(ScoreError::NoTh9k);
        }
        // Best-effort defaults for absent optional chapters.
        if out.last_name.magic != MAGIC_LSNM {
            out.last_name = LastNameRecord::default();
        }
        if out.play_stats.magic != MAGIC_PLST {
            out.play_stats = PlayStatsRecord::default();
        }
        Ok(out)
    }

    /// Serialize exactly like `SaveTitleScoreData`: TH9K first, then HSCR/LSNM/
    /// PLST in RNG-selected order, VRSM last, LZSS payload, checksum, XOR fold
    /// and outer block encryption.
    pub fn encode(&self, rng: &mut impl ScoreRng) -> Vec<u8> {
        let mut payload = Vec::new();
        let mut th9k = [0u8; 12];
        put_u32(&mut th9k, 0, MAGIC_TH9K);
        th9k[4..6].copy_from_slice(&12u16.to_le_bytes());
        th9k[6..8].copy_from_slice(&12u16.to_le_bytes());
        th9k[8] = 1;
        payload.extend_from_slice(&th9k);

        let mut pending = 7u8;
        while pending != 0 {
            let kind = rng.u32_mod(3);
            if pending & 1 != 0 && kind == 0 {
                for rec in &self.title_table {
                    payload.extend_from_slice(&rec.to_bytes());
                }
                pending ^= 1;
            } else if pending & 2 != 0 && kind == 1 {
                payload.extend_from_slice(&self.last_name.to_bytes());
                pending ^= 2;
            } else if pending & 4 != 0 && kind == 2 && self.play_stats.version != 0 {
                payload.extend_from_slice(&self.play_stats.to_bytes());
                pending ^= 4;
            } else if pending & 4 != 0 && kind == 2 && self.play_stats.version == 0 {
                // Retail would spin until the RNG picks another branch; keep
                // the same mask and consume another draw.
                pending ^= 4;
            }
        }

        let mut vrsm = vec![0u8; VERSION_SIZE];
        put_u32(&mut vrsm, 0, MAGIC_VRSM);
        vrsm[4..6].copy_from_slice(&(VERSION_SIZE as u16).to_le_bytes());
        vrsm[6..8].copy_from_slice(&(VERSION_SIZE as u16).to_le_bytes());
        vrsm[8] = 1;
        vrsm[0x0C..0x14].copy_from_slice(&self.version_record.version);
        put_u32(&mut vrsm, 0x14, self.version_record.exe_size);
        put_u32(&mut vrsm, 0x18, self.version_record.exe_checksum);
        payload.extend_from_slice(&vrsm);

        let total_uncompressed = HEADER_SIZE + payload.len();
        let compressed = lzss::compress(&payload);
        let mut image = vec![0u8; HEADER_SIZE];
        image.extend_from_slice(&compressed);
        let on_disk_len = image.len();

        image[0] = self.unknown_00;
        image[1] = rng.u16_mod(0x100) as u8;
        image[4..6].copy_from_slice(&4u16.to_le_bytes());
        image[6] = rng.u16_mod(0x100) as u8;
        image[7] = self.unknown_07;
        put_u32(&mut image, 8, HEADER_SIZE as u32);
        put_u32(&mut image, 0x0C, total_uncompressed as u32);
        put_u32(&mut image, 0x10, payload.len() as u32);
        put_u32(&mut image, 0x14, compressed.len() as u32);

        let mut checksum = 0u16;
        for &b in &image[4..on_disk_len] {
            checksum = checksum.wrapping_add(u16::from(b));
        }
        image[2..4].copy_from_slice(&checksum.to_le_bytes());

        // Rolling XOR from byte 2 to the end, seeded by byte 1.
        let mut xor = image[1];
        let count = on_disk_len - 2;
        for p in 1..=count {
            let old_next = image[p + 1];
            xor = (xor & 0xE0) >> 5 | (xor & 0x1F) << 3;
            image[p + 1] ^= xor;
            xor = xor.wrapping_add(old_next);
        }
        block_encrypt(
            &image,
            SCORE_CIPHER.0,
            SCORE_CIPHER.1,
            SCORE_CIPHER.2,
            SCORE_CIPHER.3,
        )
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
    fn round_trip_default_and_edited() {
        let mut s = ScoreData::default();
        let mut rec = s.record(0, 1, 2).expect("record").clone();
        rec.score = 123_450;
        rec.name[..4].copy_from_slice(b"TEST");
        assert_eq!(rec.insert_into(&mut s.title_table), 0);
        assert_eq!(s.record(0, 1, 0).map(|r| r.score), Some(123_450));
        s.last_name.name[..3].copy_from_slice(b"ABC");
        s.play_stats.add_elapsed_ms(3_723_456, true);

        let bytes = s.encode(&mut TestRng(42));
        let parsed = ScoreData::parse(&bytes).expect("parse");
        assert_eq!(parsed.record(0, 1, 0).map(|r| r.score), Some(123_450));
        assert_eq!(&parsed.last_name.name[..3], b"ABC");
        assert_eq!(parsed.play_stats.total_ms, s.play_stats.total_ms);
        assert_eq!(parsed.version_record, s.version_record);
    }

    #[test]
    fn rejects_corruption() {
        let mut bytes = ScoreData::default().encode(&mut TestRng(1));
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        assert!(ScoreData::parse(&bytes).is_err());
        assert!(ScoreData::parse(&bytes[..10]).is_err());
    }
}
