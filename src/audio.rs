//! Audio in memory: reading tracks (MP3, WAV, FLAC, OGG, M4A) and changing their rate.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Stereo audio at a sample rate (a mono file has the same samples on both sides).
#[derive(Clone, Debug, Default)]
pub struct Audio {
    pub rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Audio {
    pub fn frames(&self) -> usize {
        self.left.len()
    }

    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.rate.max(1) as f32
    }

    pub fn mono(&self) -> Vec<f32> {
        self.left
            .iter()
            .zip(&self.right)
            .map(|(l, r)| 0.5 * (l + r))
            .collect()
    }

    /// The same audio at another sample rate.
    pub fn resampled(&self, rate: u32) -> Audio {
        Audio {
            rate,
            left: resample(&self.left, self.rate, rate),
            right: resample(&self.right, self.rate, rate),
        }
    }
}

/// Why a track could not be read.
#[derive(Debug)]
pub enum ReadError {
    /// The file could not be opened.
    Open(std::io::Error),
    /// It is not a kind of audio file SharkTune knows.
    Format,
    /// It is an audio file, but it has no sound in it.
    Empty,
}

pub fn read(path: &Path) -> Result<Audio, ReadError> {
    let file = File::open(path).map_err(ReadError::Open)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| ReadError::Format)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(ReadError::Format)?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or(ReadError::Format)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| ReadError::Format)?;

    let mut audio = Audio::default();
    let mut interleaved: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A cut or damaged end: keep what was read.
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            // A damaged packet is skipped, as players do.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let channels = buffer.spec().channels().count().max(1);
        audio.rate = buffer.spec().rate();
        interleaved.resize(buffer.samples_interleaved(), 0.0);
        buffer.copy_to_slice_interleaved(&mut interleaved);
        for frame in interleaved.chunks_exact(channels) {
            let left = frame[0];
            let right = if channels > 1 { frame[1] } else { left };
            audio.left.push(left);
            audio.right.push(right);
        }
    }
    if audio.frames() == 0 || audio.rate == 0 {
        return Err(ReadError::Empty);
    }
    Ok(audio)
}

/// Half the length of the interpolation filter, in input samples.
const TAPS: usize = 24;
/// Points of the filter table per input sample.
const STEPS: usize = 256;

/// Changes the rate of `input` from `from` to `to` Hz with a windowed sinc filter
/// (high quality; meant for whole tracks, not for live audio).
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() || from == 0 || to == 0 {
        return input.to_vec();
    }
    let step = from as f64 / to as f64;
    // Going down in rate, the filter also removes what the new rate cannot hold.
    let cutoff = (to as f64 / from as f64).min(1.0) * 0.95;
    let half = (TAPS as f64 / cutoff).ceil() as i64;

    // The filter sampled finely once: sinc × Blackman window.
    let table_len = half as usize * STEPS + 2;
    let table: Vec<f32> = (0..table_len)
        .map(|i| {
            let x = i as f64 / STEPS as f64;
            if x >= half as f64 {
                return 0.0;
            }
            let arg = std::f64::consts::PI * x * cutoff;
            let sinc = if x == 0.0 { 1.0 } else { arg.sin() / arg };
            let phase = std::f64::consts::PI * x / half as f64;
            let window = 0.42 + 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos();
            (sinc * window * cutoff) as f32
        })
        .collect();
    let kernel = |distance: f64| -> f32 {
        let at = distance.abs() * STEPS as f64;
        let index = at as usize;
        if index + 1 >= table.len() {
            return 0.0;
        }
        let fraction = (at - index as f64) as f32;
        table[index] * (1.0 - fraction) + table[index + 1] * fraction
    };

    let len = ((input.len() as f64) / step).round() as usize;
    let last = input.len() as i64 - 1;
    (0..len)
        .map(|i| {
            let t = i as f64 * step;
            let centre = t.floor() as i64;
            let mut sum = 0.0;
            for j in (centre - half + 1).max(0)..=(centre + half).min(last) {
                sum += input[j as usize] * kernel(t - j as f64);
            }
            sum
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_the_tone() {
        let tone = |rate: u32, len: usize| -> Vec<f32> {
            (0..len)
                .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / rate as f32).sin() * 0.5)
                .collect()
        };
        let input = tone(44_100, 44_100);
        let output = resample(&input, 44_100, 48_000);
        assert_eq!(output.len(), 48_000);
        let expected = tone(48_000, 48_000);
        // Away from the edges, the result is the same tone at the new rate.
        let worst = output[1000..47_000]
            .iter()
            .zip(&expected[1000..47_000])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 0.01, "differs by {worst}");
    }

    #[test]
    fn reads_a_wav_file() {
        let path = std::env::temp_dir().join("sharktune-prueba-lectura.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 22_050,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..22_050 {
            writer
                .write_sample(((i as f32 * 0.05).sin() * 10_000.0) as i16)
                .unwrap();
        }
        writer.finalize().unwrap();
        let audio = read(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(audio.rate, 22_050);
        assert_eq!(audio.frames(), 22_050);
        assert_eq!(audio.left, audio.right);
    }

    #[test]
    fn a_text_file_is_not_audio() {
        let path = std::env::temp_dir().join("sharktune-prueba-texto.mp3");
        std::fs::write(&path, "esto no es audio").unwrap();
        let result = read(&path);
        std::fs::remove_file(&path).ok();
        assert!(matches!(result, Err(ReadError::Format)));
    }
}
