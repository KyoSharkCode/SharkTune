//! Pitch detection of a voice with the YIN method (de Cheveigné and Kawahara, 2002).
//!
//! The signal is halved in rate before the search: a voice has no fundamental above
//! about 1 kHz, and half the samples make the search four times cheaper.

/// Lowest and highest pitch the detector looks for.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub min_hz: f32,
    pub max_hz: f32,
}

/// A pitch found in a piece of signal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    pub hz: f32,
    /// How periodic the piece is: 1 is a perfect tone, below ~0.85 it is noise.
    pub clarity: f32,
}

/// Signals quieter than this (RMS) are taken as silence.
const SILENCE_RMS: f32 = 0.004;
/// YIN threshold on the normalised difference: lower is stricter.
const THRESHOLD: f32 = 0.15;

pub struct Detector {
    sample_rate: f32,
    range: Range,
    /// The signal at half rate.
    half: Vec<f32>,
    diff: Vec<f32>,
}

impl Detector {
    pub fn new(sample_rate: f32, range: Range) -> Detector {
        let mut detector = Detector {
            sample_rate,
            range,
            half: Vec::new(),
            diff: Vec::new(),
        };
        let span = detector.span();
        detector.half.reserve(span / 2 + 2);
        detector.diff.reserve(detector.max_lag() + 2);
        detector
    }

    /// Longest period searched, in half-rate samples.
    fn max_lag(&self) -> usize {
        (self.sample_rate / 2.0 / self.range.min_hz).ceil() as usize
    }

    /// How many full-rate samples [`Detector::detect`] needs.
    pub fn span(&self) -> usize {
        // Two of the longest periods, at half rate.
        self.max_lag() * 4 + 4
    }

    /// The pitch of the last [`Detector::span`] samples of `signal`, if it has one.
    pub fn detect(&mut self, signal: &[f32]) -> Option<Pitch> {
        let span = self.span().min(signal.len());
        let signal = &signal[signal.len() - span..];
        let rms = (signal.iter().map(|s| s * s).sum::<f32>() / span.max(1) as f32).sqrt();
        if rms < SILENCE_RMS {
            return None;
        }

        // Half rate, with a small low-pass filter so that nothing folds back.
        self.half.clear();
        for i in (1..span - 1).step_by(2) {
            self.half
                .push(0.25 * signal[i - 1] + 0.5 * signal[i] + 0.25 * signal[i + 1]);
        }
        let rate = self.sample_rate / 2.0;
        let max_lag = self.max_lag().min(self.half.len() / 2);
        let min_lag = ((rate / self.range.max_hz).floor() as usize).max(2);
        if max_lag <= min_lag + 2 {
            return None;
        }
        let window = self.half.len() - max_lag;

        // Cumulative mean normalised difference.
        self.diff.clear();
        self.diff.push(1.0);
        let mut running = 0.0;
        for lag in 1..=max_lag {
            let mut sum = 0.0;
            for j in 0..window {
                let delta = self.half[j] - self.half[j + lag];
                sum += delta * delta;
            }
            running += sum;
            self.diff.push(if running > 0.0 {
                sum * lag as f32 / running
            } else {
                1.0
            });
        }

        // The first dip under the threshold, followed down to its bottom.
        let mut lag = (min_lag..max_lag).find(|&lag| self.diff[lag] < THRESHOLD)?;
        while lag + 1 < max_lag && self.diff[lag + 1] < self.diff[lag] {
            lag += 1;
        }
        // A parabola through the three points places the bottom between samples.
        let (a, b, c) = (self.diff[lag - 1], self.diff[lag], self.diff[lag + 1]);
        let bend = a - 2.0 * b + c;
        let shift = if bend.abs() > 1e-9 {
            (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let period = lag as f32 + shift;
        let hz = rate / period;
        (self.range.min_hz..=self.range.max_hz)
            .contains(&hz)
            .then_some(Pitch {
                hz,
                clarity: 1.0 - b,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice_like(hz: f32, rate: f32, len: usize) -> Vec<f32> {
        // A tone with a few harmonics, like a sung vowel.
        (0..len)
            .map(|i| {
                let t = i as f32 / rate;
                (1..=5)
                    .map(|h| (std::f32::consts::TAU * hz * h as f32 * t).sin() * 0.3 / h as f32)
                    .sum()
            })
            .collect()
    }

    #[test]
    fn finds_the_pitch_of_a_voice() {
        let rate = 48_000.0;
        let mut detector = Detector::new(
            rate,
            Range {
                min_hz: 70.0,
                max_hz: 1100.0,
            },
        );
        for hz in [82.4, 110.0, 196.0, 261.6, 440.0, 659.3, 987.8] {
            let signal = voice_like(hz, rate, detector.span());
            let pitch = detector.detect(&signal).expect("no pitch found");
            let cents = 1200.0 * (pitch.hz / hz).log2();
            assert!(cents.abs() < 8.0, "{hz} Hz found as {} Hz", pitch.hz);
        }
    }

    #[test]
    fn silence_and_noise_have_no_pitch() {
        let mut detector = Detector::new(
            44_100.0,
            Range {
                min_hz: 70.0,
                max_hz: 1100.0,
            },
        );
        assert_eq!(detector.detect(&vec![0.0; detector.span()]), None);
        // Deterministic white-ish noise.
        let mut seed = 12345u32;
        let noise: Vec<f32> = (0..detector.span())
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect();
        assert_eq!(detector.detect(&noise), None);
    }
}
