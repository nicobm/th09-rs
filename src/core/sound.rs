//! Pure sound-command helpers shared by the platform-free core. The actual
//! mixer/MIDI host lives in [`crate::audio`].

/// BGM track descriptor kept by the core (Cirno-Labs `MusicTune` shape).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MusicTune {
    pub track: u8,
    pub music_mode: u8,
}
