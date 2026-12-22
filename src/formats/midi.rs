//! Standard MIDI File container as `MidiOutput::ParseFile` reads it: header
//! format/division plus each `MTrk` body copied into its own buffer.

use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum MidiError {
    #[error("truncated MIDI header")]
    Header,
    #[error("SMPTE timing is not used by TH09")]
    Smpte,
    #[error("division 0")]
    Division0,
    #[error("truncated MIDI track")]
    Track,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub format: u16,
    pub division: u16,
    pub tracks: Vec<Arc<[u8]>>,
}

fn be_u16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn be_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

/// Parse a standard MIDI file. The native loader reads an 8-byte header
/// record, then the format/track-count/division words at header+8..+14,
/// followed by `num_tracks` `MTrk` chunks.
pub fn parse(file: &[u8]) -> Result<Song, MidiError> {
    if file.len() < 8 {
        return Err(MidiError::Header);
    }
    let header_len = be_u32(file, 4).ok_or(MidiError::Header)? as usize;
    if header_len < 6 || 8usize.checked_add(header_len).is_none_or(|end| end > file.len()) {
        return Err(MidiError::Header);
    }
    let format = be_u16(file, 8).ok_or(MidiError::Header)?;
    let num_tracks = be_u16(file, 10).ok_or(MidiError::Header)?;
    let division = be_u16(file, 12).ok_or(MidiError::Header)?;
    if division & 0x8000 != 0 {
        return Err(MidiError::Smpte);
    }
    if division == 0 {
        return Err(MidiError::Division0);
    }
    let mut cursor = 8 + header_len;
    let mut tracks = Vec::with_capacity(usize::from(num_tracks));
    for _ in 0..num_tracks {
        let track_len = be_u32(file, cursor.checked_add(4).ok_or(MidiError::Track)?)
            .ok_or(MidiError::Track)? as usize;
        let start = cursor.checked_add(8).ok_or(MidiError::Track)?;
        let end = start.checked_add(track_len).ok_or(MidiError::Track)?;
        let bytes = file.get(start..end).ok_or(MidiError::Track)?;
        tracks.push(Arc::<[u8]>::from(bytes));
        cursor = end;
    }
    Ok(Song {
        format,
        division,
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_header_and_tracks() {
        let body = [0x00u8, 0xFF, 0x2F, 0x00];
        let mut d = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        d.extend(480u16.to_be_bytes());
        d.extend(b"MTrk");
        d.extend((body.len() as u32).to_be_bytes());
        d.extend(body);
        let song = parse(&d).expect("song");
        assert_eq!(song.format, 0);
        assert_eq!(song.division, 480);
        assert_eq!(song.tracks.len(), 1);
        assert_eq!(&*song.tracks[0], &body);

        let mut smpte = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        smpte.extend(0xE700u16.to_be_bytes());
        assert!(matches!(parse(&smpte), Err(MidiError::Smpte)));
        let mut zero = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        zero.extend(0u16.to_be_bytes());
        assert!(matches!(parse(&zero), Err(MidiError::Division0)));
        assert!(matches!(parse(b"MTh"), Err(MidiError::Header)));

        let mut trunc = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        trunc.extend(480u16.to_be_bytes());
        trunc.extend(b"MTrk\0\0\0\x08xx");
        assert!(matches!(parse(&trunc), Err(MidiError::Track)));
    }
}
