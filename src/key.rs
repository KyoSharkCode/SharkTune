//! Finds the key of a backing track.
//!
//! The track is turned into a chromagram (how much of each of the 12 notes sounds,
//! whatever the octave) and compared with the profiles of every major and minor key
//! (Krumhansl and Kessler, 1982): the key whose profile fits best wins.

use rustfft::{num_complex::Complex, FftPlanner};

use crate::scale::{Key, Mode};

/// A candidate key and how well it fits (correlation, −1 … 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guess {
    pub key: Key,
    pub score: f32,
}

// How strongly each degree of the scale is felt in a key, from its tonic.
const MAJOR_PROFILE: [f32; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR_PROFILE: [f32; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Rate the track is brought down to before the analysis.
const ANALYSIS_RATE: u32 = 11_025;
const FFT_SIZE: usize = 4096;
const HOP: usize = 2048;
/// Frequencies taken into account: from the bass to the top of the melodies.
const LOWEST_HZ: f32 = 60.0;
const HIGHEST_HZ: f32 = 2000.0;
/// At most this much of the track is analysed (the start is enough to know its key).
const MAX_SECONDS: usize = 300;

/// How much each of the 12 notes (C = 0) sounds in `mono`, normalised to sum 1.
pub fn chroma(mono: &[f32], rate: u32) -> [f32; 12] {
    // Down to about 11 kHz, averaging groups of samples (a gentle low-pass filter).
    let group = (rate / ANALYSIS_RATE).max(1) as usize;
    let low_rate = rate as f32 / group as f32;
    let limit = (MAX_SECONDS * rate as usize).min(mono.len());
    let low: Vec<f32> = mono[..limit]
        .chunks(group)
        .map(|chunk| chunk.iter().sum::<f32>() / chunk.len() as f32)
        .collect();

    let fft = FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
    let window: Vec<f32> = (0..FFT_SIZE)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
        .collect();
    // The note of each frequency bin, or none outside the range.
    let classes: Vec<Option<usize>> = (0..FFT_SIZE / 2)
        .map(|bin| {
            let hz = bin as f32 * low_rate / FFT_SIZE as f32;
            (LOWEST_HZ..=HIGHEST_HZ)
                .contains(&hz)
                .then(|| (crate::scale::hz_to_midi(hz).round() as i32).rem_euclid(12) as usize)
        })
        .collect();

    let mut total = [0f32; 12];
    let mut buffer = vec![Complex::new(0.0, 0.0); FFT_SIZE];
    let mut start = 0;
    while start + FFT_SIZE <= low.len() {
        let frame = &low[start..start + FFT_SIZE];
        start += HOP;
        let energy: f32 = frame.iter().map(|x| x * x).sum::<f32>() / FFT_SIZE as f32;
        if energy < 1e-6 {
            continue;
        }
        for (slot, (sample, weight)) in buffer.iter_mut().zip(frame.iter().zip(&window)) {
            *slot = Complex::new(sample * weight, 0.0);
        }
        fft.process(&mut buffer);
        let mut frame_chroma = [0f32; 12];
        for (bin, class) in classes.iter().enumerate() {
            if let Some(class) = class {
                frame_chroma[*class] += buffer[bin].norm();
            }
        }
        // Each moment counts the same, loud or soft.
        let sum: f32 = frame_chroma.iter().sum();
        if sum > 0.0 {
            for (total, value) in total.iter_mut().zip(frame_chroma) {
                *total += value / sum;
            }
        }
    }
    let sum: f32 = total.iter().sum();
    if sum > 0.0 {
        total.iter_mut().for_each(|value| *value /= sum);
    }
    total
}

fn correlation(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let mean_a = a.iter().sum::<f32>() / 12.0;
    let mean_b = b.iter().sum::<f32>() / 12.0;
    let (mut top, mut sum_a, mut sum_b) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        top += (x - mean_a) * (y - mean_b);
        sum_a += (x - mean_a).powi(2);
        sum_b += (y - mean_b).powi(2);
    }
    if sum_a <= 0.0 || sum_b <= 0.0 {
        0.0
    } else {
        top / (sum_a * sum_b).sqrt()
    }
}

/// Every major and minor key, from the one that fits `chroma` best to the worst.
pub fn rank(chroma: &[f32; 12]) -> Vec<Guess> {
    let mut guesses = Vec::with_capacity(24);
    for (mode, profile) in [(Mode::Major, &MAJOR_PROFILE), (Mode::Minor, &MINOR_PROFILE)] {
        for tonic in 0..12u8 {
            let mut rotated = [0f32; 12];
            for (degree, weight) in profile.iter().enumerate() {
                rotated[(tonic as usize + degree) % 12] = *weight;
            }
            guesses.push(Guess {
                key: Key::new(tonic, mode),
                score: correlation(chroma, &rotated),
            });
        }
    }
    guesses.sort_by(|a, b| b.score.total_cmp(&a.score));
    guesses
}

/// The keys of a track, best first. Empty if the track is silent.
pub fn detect(mono: &[f32], rate: u32) -> Vec<Guess> {
    let chroma = chroma(mono, rate);
    if chroma.iter().all(|value| *value == 0.0) {
        return Vec::new();
    }
    rank(&chroma)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chords (MIDI notes) played one after another, one second each, with a few harmonics.
    fn progression(chords: &[&[i32]], rate: u32) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..3 {
            for chord in chords {
                for i in 0..rate as usize {
                    let t = i as f32 / rate as f32;
                    let mut value = 0.0;
                    for note in *chord {
                        let hz = crate::scale::midi_to_hz(*note as f32);
                        for harmonic in 1..=4 {
                            value += (std::f32::consts::TAU * hz * harmonic as f32 * t).sin()
                                * 0.05
                                / harmonic as f32;
                        }
                    }
                    out.push(value);
                }
            }
        }
        out
    }

    #[test]
    fn finds_c_major() {
        // C – F – G – C, with the bass an octave down.
        let chords: [&[i32]; 4] = [
            &[48, 60, 64, 67],
            &[41, 60, 65, 69],
            &[43, 59, 62, 67],
            &[48, 60, 64, 67],
        ];
        let guesses = detect(&progression(&chords, 44_100), 44_100);
        assert_eq!(guesses[0].key, Key::new(0, Mode::Major));
    }

    #[test]
    fn finds_a_minor() {
        // Am – Dm – E – Am.
        let chords: [&[i32]; 4] = [
            &[45, 57, 60, 64],
            &[50, 57, 62, 65],
            &[40, 56, 59, 64],
            &[45, 57, 60, 64],
        ];
        let guesses = detect(&progression(&chords, 48_000), 48_000);
        assert_eq!(guesses[0].key, Key::new(9, Mode::Minor));
    }

    #[test]
    fn finds_e_flat_major() {
        // Eb – Ab – Bb – Eb.
        let chords: [&[i32]; 4] = [
            &[51, 63, 67, 70],
            &[44, 63, 68, 72],
            &[46, 62, 65, 70],
            &[51, 63, 67, 70],
        ];
        let guesses = detect(&progression(&chords, 48_000), 48_000);
        assert_eq!(guesses[0].key, Key::new(3, Mode::Major));
    }

    #[test]
    fn silence_has_no_key() {
        assert!(detect(&vec![0.0; 100_000], 48_000).is_empty());
    }
}
