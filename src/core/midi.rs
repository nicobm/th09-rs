//! MIDI data facade shared by the core. SMF parsing lives in
//! [`crate::formats::midi`] and the host sequencer/mixer lives in
//! [`crate::audio::midi`].

pub use crate::formats::midi::*;
