//! Pure-Rust civil-time formatting and TZif local-time offset lookup.
//!
//! Replaces `chrono`/`iana-time-zone` with a small self-contained implementation:
//! Unix seconds -> Gregorian civil date (Howard Hinnant's algorithm) and a
//! TZif v1/v2/v3 parser for `$TZ` or `/etc/localtime`. No system C time API is
//! called.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CivilTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

pub fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs().cast_signed())
}

/// Convert Unix seconds (already shifted by any local offset) to UTC civil
/// fields using the proleptic Gregorian calendar.
pub fn civil_from_unix(epoch_seconds: i64) -> CivilTime {
    let days = epoch_seconds.div_euclid(86_400);
    let day_seconds = epoch_seconds.rem_euclid(86_400);
    let z = days.saturating_add(719_468);
    let era = if z >= 0 {
        z
    } else {
        z.saturating_sub(146_096)
    } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    CivilTime {
        year: i32::try_from(year).unwrap_or(0),
        month: u32::try_from(month).unwrap_or(1),
        day: u32::try_from(day).unwrap_or(1),
        hour: (day_seconds / 3_600) as u32,
        minute: ((day_seconds % 3_600) / 60) as u32,
        second: (day_seconds % 60) as u32,
    }
}

pub fn format_civil(time: CivilTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        time.year, time.month, time.day, time.hour, time.minute, time.second
    )
}

fn read_be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(slice))
}

fn signed_be_i32(bytes: &[u8], offset: usize) -> Option<i32> {
    let raw = bytes
        .get(offset..offset.checked_add(4)?)?
        .try_into()
        .ok()?;
    Some(i32::from_be_bytes(raw))
}

fn signed_be_i64(bytes: &[u8], offset: usize) -> Option<i64> {
    let raw = bytes
        .get(offset..offset.checked_add(8)?)?
        .try_into()
        .ok()?;
    Some(i64::from_be_bytes(raw))
}

#[derive(Clone, Copy, Debug)]
struct TzHeader {
    version: u8,
    ttisgmtcnt: usize,
    ttisstdcnt: usize,
    leapcnt: usize,
    timecnt: usize,
    typecnt: usize,
    charcnt: usize,
}

fn parse_header(bytes: &[u8], offset: usize) -> Option<TzHeader> {
    if bytes.get(offset..offset.checked_add(4)?)? != b"TZif" {
        return None;
    }
    let version = *bytes.get(offset + 4)?;
    let ttisgmtcnt = read_be_u32(bytes, offset + 20)? as usize;
    let ttisstdcnt = read_be_u32(bytes, offset + 24)? as usize;
    let leapcnt = read_be_u32(bytes, offset + 28)? as usize;
    let timecnt = read_be_u32(bytes, offset + 32)? as usize;
    let typecnt = read_be_u32(bytes, offset + 36)? as usize;
    let charcnt = read_be_u32(bytes, offset + 40)? as usize;
    if typecnt == 0 {
        return None;
    }
    Some(TzHeader {
        version,
        ttisgmtcnt,
        ttisstdcnt,
        leapcnt,
        timecnt,
        typecnt,
        charcnt,
    })
}

fn data_block_len(header: &TzHeader, time_size: usize) -> Option<usize> {
    let times = header.timecnt.checked_mul(time_size)?;
    let indices = header.timecnt;
    let types = header.typecnt.checked_mul(6)?;
    let leaps = header.leapcnt.checked_mul(time_size + 4)?;
    times
        .checked_add(indices)?
        .checked_add(types)?
        .checked_add(header.charcnt)?
        .checked_add(leaps)?
        .checked_add(header.ttisstdcnt)?
        .checked_add(header.ttisgmtcnt)
}

fn block_offset_for_epoch(
    bytes: &[u8],
    start: usize,
    header: &TzHeader,
    time_size: usize,
    epoch: i64,
) -> Option<i32> {
    let mut pos = start;
    let transition_offset = pos;
    pos = pos.checked_add(header.timecnt.checked_mul(time_size)?)?;
    let index_offset = pos;
    pos = pos.checked_add(header.timecnt)?;
    let type_offset = pos;
    pos = pos.checked_add(header.typecnt.checked_mul(6)?)?;
    let _ = pos;
    let transitions_end = transition_offset + header.timecnt * time_size;
    let indices_end = index_offset + header.timecnt;
    let types_end = type_offset + header.typecnt * 6;
    if types_end > bytes.len() || indices_end > bytes.len() || transitions_end > bytes.len() {
        return None;
    }
    let mut chosen: Option<usize> = None;
    for index in 0..header.timecnt {
        let transition = if time_size == 8 {
            signed_be_i64(bytes, transition_offset + index * 8)?
        } else {
            i64::from(signed_be_i32(bytes, transition_offset + index * 4)?)
        };
        if transition <= epoch {
            chosen = Some(usize::from(*bytes.get(index_offset + index)?));
        } else {
            break;
        }
    }
    let type_index = match chosen {
        Some(index) if index < header.typecnt => index,
        _ => (0..header.typecnt)
            .find(|&index| bytes.get(type_offset + index * 6 + 4).copied() == Some(0))
            .unwrap_or(0),
    };
    signed_be_i32(bytes, type_offset + type_index * 6)
}

/// Parse a TZif v1/v2/v3 byte stream and return the UTC offset (seconds east)
/// applicable at `epoch`.
pub fn parse_tzif_offset(bytes: &[u8], epoch: i64) -> Option<i32> {
    let first = parse_header(bytes, 0)?;
    if first.version == 0 || first.version == b'0' {
        return block_offset_for_epoch(bytes, 44, &first, 4, epoch);
    }
    let first_len = data_block_len(&first, 4)?;
    let second_header_offset = 44usize.checked_add(first_len)?;
    let second = parse_header(bytes, second_header_offset)?;
    block_offset_for_epoch(bytes, second_header_offset + 44, &second, 8, epoch)
}

fn tz_env_file(tz: &str) -> Option<PathBuf> {
    let raw = tz.strip_prefix(':').unwrap_or(tz);
    if raw.is_empty()
        || raw.eq_ignore_ascii_case("UTC")
        || raw.eq_ignore_ascii_case("GMT")
        || raw.eq_ignore_ascii_case("Etc/UTC")
    {
        return None;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return path.exists().then(|| path.to_path_buf());
    }
    for base in ["/usr/share/zoneinfo", "/usr/lib/zoneinfo", "/etc/zoneinfo"] {
        let candidate = Path::new(base).join(raw);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn offset_from_file(path: &Path, epoch: i64) -> i32 {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| parse_tzif_offset(&bytes, epoch))
        .unwrap_or(0)
}

/// Local UTC offset in seconds for `epoch`, using `$TZ` when set and
/// `/etc/localtime` otherwise. On unreadable/unsupported values returns UTC.
pub fn local_offset_seconds(epoch: i64) -> i32 {
    if let Some(tz) = std::env::var_os("TZ") {
        let tz = tz.to_string_lossy();
        if let Some(path) = tz_env_file(&tz) {
            return offset_from_file(&path, epoch);
        }
        return 0;
    }
    offset_from_file(Path::new("/etc/localtime"), epoch)
}

pub fn local_time_now() -> CivilTime {
    let epoch = now_unix_seconds();
    let offset = i64::from(local_offset_seconds(epoch));
    civil_from_unix(epoch.saturating_add(offset))
}

pub fn format_local_now() -> String {
    format_civil(local_time_now())
}

/// Format a civil time exactly like `FormatCurrentDateString`:
/// `strftime(buffer, 10, "%y/%m/%d", localtime(&now))`. Returns the 10-byte
/// native record span (8 characters plus terminating NUL and padding).
pub fn format_short_date(time: CivilTime) -> [u8; 10] {
    let year = time.year.rem_euclid(100);
    let text = format!("{year:02}/{:02}/{:02}", time.month, time.day);
    let mut out = [0u8; 10];
    let bytes = text.as_bytes();
    let count = bytes.len().min(8);
    out[..count].copy_from_slice(&bytes[..count]);
    out
}

/// `FormatCurrentDateString` for the current local civil date.
pub fn format_current_date_bytes() -> [u8; 10] {
    format_short_date(local_time_now())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn append_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_be_bytes());
    }
    fn append_i32(out: &mut Vec<u8>, value: i32) {
        out.extend_from_slice(&value.to_be_bytes());
    }
    fn append_i64(out: &mut Vec<u8>, value: i64) {
        out.extend_from_slice(&value.to_be_bytes());
    }

    fn tzif_v2_fixture() -> Vec<u8> {
        let mut out = Vec::new();
        // v1 header: no transitions, one UTC type.
        out.extend_from_slice(b"TZif2");
        out.extend_from_slice(&[0; 15]);
        append_u32(&mut out, 0);
        append_u32(&mut out, 0);
        append_u32(&mut out, 0);
        append_u32(&mut out, 0);
        append_u32(&mut out, 1);
        append_u32(&mut out, 4);
        append_i32(&mut out, 0);
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(b"UTC\0");
        // v2 header: two transitions (winter/summer), two types.
        out.extend_from_slice(b"TZif2");
        out.extend_from_slice(&[0; 15]);
        append_u32(&mut out, 0);
        append_u32(&mut out, 0);
        append_u32(&mut out, 0);
        append_u32(&mut out, 2);
        append_u32(&mut out, 2);
        append_u32(&mut out, 8);
        let winter = 1_700_000_000i64;
        let summer = winter + 180 * 86_400;
        append_i64(&mut out, winter);
        append_i64(&mut out, summer);
        out.extend_from_slice(&[0, 1]);
        append_i32(&mut out, 3_600);
        out.extend_from_slice(&[0, 0]);
        append_i32(&mut out, 7_200);
        out.extend_from_slice(&[1, 0]);
        out.extend_from_slice(b"WINTSUMM\0");
        out
    }

    #[test]
    fn civil_conversion_handles_epoch_and_leap_day() {
        assert_eq!(
            civil_from_unix(0),
            CivilTime {
                year: 1970,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0
            }
        );
        assert_eq!(
            civil_from_unix(1_700_000_000),
            CivilTime {
                year: 2023,
                month: 11,
                day: 14,
                hour: 22,
                minute: 13,
                second: 20
            }
        );
        assert_eq!(
            civil_from_unix(1_709_164_800),
            CivilTime {
                year: 2024,
                month: 2,
                day: 29,
                hour: 0,
                minute: 0,
                second: 0
            }
        );
        assert_eq!(format_civil(civil_from_unix(0)), "1970-01-01 00:00:00");
        assert_eq!(civil_from_unix(-1).second, 59);
    }

    #[test]
    fn format_short_date_matches_strftime_layout() {
        let time = CivilTime {
            year: 2005,
            month: 3,
            day: 9,
            hour: 10,
            minute: 20,
            second: 30,
        };
        let bytes = format_short_date(time);
        assert_eq!(&bytes[..8], b"05/03/09");
        assert_eq!(&bytes[8..], &[0, 0]);
        let wrapped = format_short_date(CivilTime {
            year: 2099,
            month: 12,
            day: 31,
            ..time
        });
        assert_eq!(&wrapped[..8], b"99/12/31");
        let current = format_current_date_bytes();
        assert_eq!(current[8], 0);
    }

    #[test]
    fn tzif_v2_selects_transition_offsets() {
        let bytes = tzif_v2_fixture();
        assert_eq!(parse_tzif_offset(&bytes, 1_600_000_000), Some(3_600));
        assert_eq!(parse_tzif_offset(&bytes, 1_700_000_000), Some(3_600));
        assert_eq!(
            parse_tzif_offset(&bytes, 1_700_000_000 + 180 * 86_400),
            Some(7_200)
        );
        assert_eq!(parse_tzif_offset(b"not a tzif", 0), None);
    }
}
