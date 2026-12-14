//! Music theory the tuner needs: keys, scales and the nearest note of a scale.

/// The kind of scale the tuner snaps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Major,
    Minor,
    /// Every semitone: corrects towards the nearest note, whatever the key.
    Chromatic,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Major, Mode::Minor, Mode::Chromatic];

    /// The semitones of the scale, counted from its tonic.
    fn steps(self) -> &'static [u8] {
        match self {
            Mode::Major => &[0, 2, 4, 5, 7, 9, 11],
            // Natural minor.
            Mode::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Mode::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Mode::Major => "mayor",
            Mode::Minor => "menor",
            Mode::Chromatic => "cromatica",
        }
    }

    pub fn from_code(code: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|mode| mode.code() == code)
    }
}

/// A key: its tonic (pitch class, C = 0 … B = 11) and its mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub tonic: u8,
    pub mode: Mode,
}

impl Key {
    pub const fn new(tonic: u8, mode: Mode) -> Key {
        Key {
            tonic: tonic % 12,
            mode,
        }
    }

    /// The pitch classes of the key as a bit mask: bit `n` is pitch class `n`.
    pub fn mask(&self) -> u16 {
        self.mode
            .steps()
            .iter()
            .fold(0u16, |mask, step| mask | 1 << ((self.tonic + step) % 12))
    }
}

/// Whether pitch class `class` (0–11) belongs to `mask`.
pub fn in_mask(mask: u16, class: i32) -> bool {
    mask & (1 << class.rem_euclid(12)) != 0
}

/// MIDI note number (A4 = 69) of a frequency, with fractions for the cents in between.
pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

pub fn midi_to_hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// The note of `mask` closest to `midi` (an empty mask allows every note).
pub fn nearest_note(midi: f32, mask: u16) -> i32 {
    let mask = if mask & 0xFFF == 0 { 0xFFF } else { mask };
    let below = midi.floor() as i32;
    // The farthest a note of a scale can be is a few semitones: look on both sides.
    (below - 6..=below + 7)
        .filter(|note| in_mask(mask, *note))
        .min_by(|a, b| {
            (*a as f32 - midi)
                .abs()
                .total_cmp(&(*b as f32 - midi).abs())
        })
        .unwrap_or(midi.round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_major_has_the_white_keys() {
        assert_eq!(Key::new(0, Mode::Major).mask(), 0b1010_1011_0101);
        // A minor shares them.
        assert_eq!(
            Key::new(9, Mode::Minor).mask(),
            Key::new(0, Mode::Major).mask()
        );
    }

    #[test]
    fn snaps_to_the_scale() {
        let c_major = Key::new(0, Mode::Major).mask();
        // C#4 (61) is not in C major: it goes to C4 or D4, whichever is closer.
        assert_eq!(nearest_note(60.8, c_major), 60);
        assert_eq!(nearest_note(61.7, c_major), 62);
        assert_eq!(nearest_note(64.4, c_major), 64);
        assert_eq!(nearest_note(61.2, Key::new(0, Mode::Chromatic).mask()), 61);
    }

    #[test]
    fn converts_between_hz_and_notes() {
        assert!((hz_to_midi(440.0) - 69.0).abs() < 1e-4);
        assert!((midi_to_hz(60.0) - 261.6256).abs() < 1e-2);
    }
}
