//! SharkTune: sing over a backing track with pitch correction set to its key.
//!
//! The core (decoding, key detection, pitch correction, mixing and export) does not
//! draw and does not need a sound card, so it is tested on its own.

pub mod audio;
pub mod engine;
pub mod i18n;
pub mod key;
pub mod mix;
pub mod pitch;
pub mod scale;
pub mod settings;
pub mod tuner;
