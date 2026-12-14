//! The pitch corrector: detects the note being sung and moves it to the nearest note
//! of the key, sample by sample, with a fixed and short delay.
//!
//! The pitch is moved with TD-PSOLA (pitch-synchronous overlap-add): the voice is cut
//! into grains two periods long, centred on its pitch marks (one per period), and the
//! grains are laid again closer together (higher pitch) or further apart (lower pitch).
//! The length of the sound does not change and the timbre of the voice is kept.

use std::collections::VecDeque;

use crate::pitch::{Detector, Range};
use crate::scale;

/// What the corrector does; the audio thread can change it at any time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The notes the voice is moved to (bit `n` = pitch class `n`).
    pub mask: u16,
    /// 0 = natural (slow and gentle correction) … 1 = robotic (instant jumps).
    pub speed: f32,
    /// Off: the voice goes through untouched (with the same delay).
    pub enabled: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            mask: 0xFFF,
            speed: 0.5,
            enabled: true,
        }
    }
}

/// Pitch range for voices that do not go very low; it keeps the delay short.
pub const RANGE_NORMAL: Range = Range {
    min_hz: 100.0,
    max_hz: 1100.0,
};
/// Pitch range that also covers deep voices, at the cost of a longer delay.
pub const RANGE_LOW: Range = Range {
    min_hz: 65.0,
    max_hz: 1100.0,
};

/// Slowest correction (the "natural" end), in seconds.
const SLOWEST: f32 = 0.30;
/// Below this clarity the voice is taken as unvoiced (breath, consonants).
const MIN_CLARITY: f32 = 0.8;
/// How far (in semitones) the voice must move away from its note to change note.
const HYSTERESIS: f32 = 0.75;
/// Most analysis marks kept: enough to reach back beyond the delay.
const MAX_MARKS: usize = 96;

#[derive(Clone, Copy, Debug)]
struct Mark {
    /// Position in the input, in samples.
    pos: i64,
    /// Period of the voice there, in samples (half the length of its grain).
    period: f32,
    /// How much the grain is sped up: 2 = an octave up.
    ratio: f32,
}

pub struct Tuner {
    pub settings: Settings,
    rate: f32,
    detector: Detector,
    /// Input and output rings, indexed by absolute sample position.
    input: Vec<f32>,
    output: Vec<f32>,
    weight: Vec<f32>,
    ring_mask: usize,
    /// Samples received so far.
    count: i64,
    latency: i64,
    hop: usize,
    since_analysis: usize,
    unvoiced_period: f32,
    max_period: f32,
    period: f32,
    voiced: bool,
    /// Current correction in semitones (smoothed) and the note it aims at.
    shift: f32,
    target: Option<i32>,
    detected_hz: f32,
    marks: VecDeque<Mark>,
    next_grain: f64,
    scratch: Vec<f32>,
}

impl Tuner {
    pub fn new(sample_rate: u32, range: Range) -> Tuner {
        let rate = sample_rate as f32;
        let detector = Detector::new(rate, range);
        let max_period = rate / range.min_hz;
        let hop = ((rate * 0.005) as usize).max(32);
        let latency = (2.0 * max_period) as i64 + hop as i64;
        let ring = ((latency as usize + 4 * max_period as usize + detector.span()) * 2)
            .next_power_of_two();
        let span = detector.span();
        Tuner {
            settings: Settings::default(),
            rate,
            detector,
            input: vec![0.0; ring],
            output: vec![0.0; ring],
            weight: vec![0.0; ring],
            ring_mask: ring - 1,
            count: 0,
            latency,
            hop,
            since_analysis: 0,
            unvoiced_period: (rate / 200.0).round(),
            max_period,
            period: (rate / 200.0).round(),
            voiced: false,
            shift: 0.0,
            target: None,
            detected_hz: 0.0,
            marks: VecDeque::with_capacity(MAX_MARKS + 1),
            next_grain: 0.0,
            scratch: Vec::with_capacity(span),
        }
    }

    /// The delay between a sample going in and coming out, in samples.
    pub fn latency(&self) -> usize {
        self.latency as usize
    }

    /// The pitch heard last, in Hz (0 when there is no clear note).
    pub fn detected_hz(&self) -> f32 {
        self.detected_hz
    }

    /// The note (MIDI number) the voice is being moved to, if any.
    pub fn target_note(&self) -> Option<i32> {
        self.target
    }

    /// Forgets everything heard, as if it had just been created.
    pub fn reset(&mut self) {
        self.input.fill(0.0);
        self.output.fill(0.0);
        self.weight.fill(0.0);
        self.count = 0;
        self.since_analysis = 0;
        self.period = self.unvoiced_period;
        self.voiced = false;
        self.shift = 0.0;
        self.target = None;
        self.detected_hz = 0.0;
        self.marks.clear();
        self.next_grain = 0.0;
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        for sample in samples {
            *sample = self.process_sample(*sample);
        }
    }

    /// Takes one input sample and gives the output sample `latency()` samples behind it.
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let at = self.count as usize & self.ring_mask;
        self.input[at] = x;
        self.count += 1;

        self.since_analysis += 1;
        if self.since_analysis >= self.hop {
            self.since_analysis = 0;
            self.analyse();
        }
        self.add_marks();

        let now = self.count - 1 - self.latency;
        if now < 0 {
            return 0.0;
        }
        self.add_grains(now);
        let at = now as usize & self.ring_mask;
        let value = self.output[at] / self.weight[at].max(1.0);
        self.output[at] = 0.0;
        self.weight[at] = 0.0;
        value
    }

    /// Finds the pitch of the latest input and updates the correction.
    fn analyse(&mut self) {
        let span = self.detector.span().min(self.count as usize);
        self.scratch.clear();
        for pos in self.count as usize - span..self.count as usize {
            self.scratch.push(self.input[pos & self.ring_mask]);
        }
        let pitch = self
            .detector
            .detect(&self.scratch)
            .filter(|pitch| pitch.clarity >= MIN_CLARITY);
        let Some(pitch) = pitch else {
            self.voiced = false;
            self.target = None;
            self.shift = 0.0;
            self.detected_hz = 0.0;
            return;
        };
        self.voiced = true;
        self.detected_hz = pitch.hz;
        self.period = self.rate / pitch.hz;

        let midi = scale::hz_to_midi(pitch.hz);
        let mask = self.settings.mask;
        // Stay on the current note until the voice clearly leaves it: no flickering
        // between two notes when singing right in the middle.
        let note = match self.target {
            Some(note) if scale::in_mask(mask, note) && (midi - note as f32).abs() < HYSTERESIS => {
                note
            }
            _ => scale::nearest_note(midi, mask),
        };
        self.target = Some(note);
        let wanted = note as f32 - midi;
        let slowness = SLOWEST * (1.0 - self.settings.speed.clamp(0.0, 1.0)).powi(2);
        let step = if slowness < 1e-4 {
            1.0
        } else {
            1.0 - (-(self.hop as f32) / (slowness * self.rate)).exp()
        };
        self.shift += (wanted - self.shift) * step;
    }

    /// Places the analysis marks the input received so far allows: one per period,
    /// on the peak of each period while there is a note.
    fn add_marks(&mut self) {
        loop {
            let period = if self.voiced {
                self.period
            } else {
                self.unvoiced_period
            };
            let last = self.marks.back().map_or(-(period as i64), |mark| mark.pos);
            let predicted = last + period.round() as i64;
            let pos = if self.voiced {
                let radius = (period * 0.25) as i64;
                if predicted + radius >= self.count {
                    return;
                }
                let mut best = predicted;
                let mut best_value = f32::MIN;
                for pos in (predicted - radius).max(last + 1)..=predicted + radius {
                    let value = self.input[pos.max(0) as usize & self.ring_mask];
                    if value > best_value {
                        best_value = value;
                        best = pos;
                    }
                }
                best
            } else {
                if predicted >= self.count {
                    return;
                }
                predicted
            };
            let ratio = if self.voiced && self.settings.enabled {
                2f32.powf(self.shift / 12.0)
            } else {
                1.0
            };
            self.marks.push_back(Mark { pos, period, ratio });
            if self.marks.len() > MAX_MARKS {
                self.marks.pop_front();
            }
        }
    }

    /// Lays every grain that starts at or before output position `now`.
    fn add_grains(&mut self, now: i64) {
        loop {
            let centre = self.next_grain;
            // Most samples: the next grain is still far ahead.
            if centre - self.max_period as f64 > now as f64 {
                return;
            }
            // The closest mark whose grain the input already holds in full.
            let Some(mark) = self
                .marks
                .iter()
                .filter(|mark| mark.pos + mark.period.ceil() as i64 + 1 < self.count)
                .min_by(|a, b| {
                    (a.pos as f64 - centre)
                        .abs()
                        .total_cmp(&(b.pos as f64 - centre).abs())
                })
                .copied()
            else {
                return;
            };
            if centre - mark.period as f64 > now as f64 {
                return;
            }
            let half = mark.period.round().max(1.0) as i64;
            let middle = centre.round() as i64;
            for offset in -half..=half {
                let at = middle + offset;
                if at < now {
                    continue;
                }
                let source = mark.pos + offset;
                let value = if source < 0 {
                    0.0
                } else {
                    self.input[source as usize & self.ring_mask]
                };
                let window = 0.5 + 0.5 * (std::f32::consts::PI * offset as f32 / half as f32).cos();
                let at = at as usize & self.ring_mask;
                self.output[at] += value * window;
                self.weight[at] += window;
            }
            self.next_grain += mark.period as f64 / mark.ratio as f64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scale::{Key, Mode};

    fn sung(hz: f32, rate: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / rate;
                (1..=4)
                    .map(|h| (std::f32::consts::TAU * hz * h as f32 * t).sin() * 0.25 / h as f32)
                    .sum()
            })
            .collect()
    }

    fn pitch_of(signal: &[f32], rate: f32) -> f32 {
        let mut detector = Detector::new(rate, RANGE_LOW);
        detector.detect(signal).expect("no pitch in the output").hz
    }

    #[test]
    fn moves_an_out_of_tune_note_to_the_key() {
        let rate = 48_000;
        // A4 sung 40 cents flat; in C major it must come out as A4 (440 Hz).
        let flat = 440.0 * 2f32.powf(-40.0 / 1200.0);
        let mut tuner = Tuner::new(rate, RANGE_NORMAL);
        tuner.settings = Settings {
            mask: Key::new(0, Mode::Major).mask(),
            speed: 1.0,
            enabled: true,
        };
        let mut signal = sung(flat, rate as f32, rate as usize);
        tuner.process(&mut signal);
        let tail = &signal[signal.len() - 8192..];
        let cents = 1200.0 * (pitch_of(tail, rate as f32) / 440.0).log2();
        assert!(cents.abs() < 10.0, "came out {cents:.1} cents away from A4");
        assert_eq!(tuner.target_note(), Some(69));
    }

    #[test]
    fn a_note_outside_the_key_goes_to_the_nearest_one() {
        let rate = 44_100;
        // F#4 is not in C major: slightly sharp, it must go up to G4.
        let sharp_f = scale::midi_to_hz(66.3);
        let mut tuner = Tuner::new(rate, RANGE_NORMAL);
        tuner.settings = Settings {
            mask: Key::new(0, Mode::Major).mask(),
            speed: 1.0,
            enabled: true,
        };
        let mut signal = sung(sharp_f, rate as f32, rate as usize);
        tuner.process(&mut signal);
        let tail = &signal[signal.len() - 8192..];
        let cents = 1200.0 * (pitch_of(tail, rate as f32) / scale::midi_to_hz(67.0)).log2();
        assert!(cents.abs() < 12.0, "came out {cents:.1} cents away from G4");
    }

    #[test]
    fn switched_off_it_only_delays() {
        let rate = 48_000;
        let mut tuner = Tuner::new(rate, RANGE_NORMAL);
        tuner.settings.enabled = false;
        let input = sung(233.0, rate as f32, rate as usize / 2);
        let mut output = input.clone();
        tuner.process(&mut output);
        let delay = tuner.latency();
        // Same pitch and about the same level, once the delay has passed.
        let tail = &output[output.len() - 8192..];
        assert!((pitch_of(tail, rate as f32) / 233.0 - 1.0).abs() < 0.01);
        let level = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let ratio = level(tail) / level(&input[input.len() - 8192 - delay..input.len() - delay]);
        assert!((0.8..1.2).contains(&ratio), "level changed by {ratio}");
        // The delay is short enough to hear yourself while singing.
        assert!(delay as f32 / rate as f32 <= 0.025, "delay {delay} samples");
    }

    #[test]
    fn a_sliding_voice_comes_out_without_clicks() {
        let rate = 48_000;
        let mut tuner = Tuner::new(rate, RANGE_NORMAL);
        tuner.settings = Settings {
            mask: Key::new(0, Mode::Major).mask(),
            speed: 1.0,
            enabled: true,
        };
        // A voice sliding from 196 to 330 Hz with vibrato: the hardest case, notes change all the time.
        let len = rate as usize * 2;
        let mut phase = 0.0f32;
        let input: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let hz = 196.0
                    * (330.0f32 / 196.0).powf(t / 2.0)
                    * (1.0 + 0.01 * (std::f32::consts::TAU * 5.5 * t).sin());
                phase += std::f32::consts::TAU * hz / rate as f32;
                (1..=4)
                    .map(|h| (phase * h as f32).sin() * 0.25 / h as f32)
                    .sum()
            })
            .collect();
        let mut output = input.clone();
        tuner.process(&mut output);
        let jump = |s: &[f32]| {
            s.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        let settled = &output[tuner.latency() + 1000..];
        // A click would be a jump far bigger than anything the voice itself does.
        assert!(
            jump(settled) < jump(&input) * 2.0,
            "jump {} vs {}",
            jump(settled),
            jump(&input)
        );
    }

    #[test]
    fn silence_stays_silent() {
        let mut tuner = Tuner::new(48_000, RANGE_NORMAL);
        let mut signal = vec![0.0; 20_000];
        tuner.process(&mut signal);
        assert!(signal.iter().all(|x| *x == 0.0));
    }
}
