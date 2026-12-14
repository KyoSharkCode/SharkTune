//! The finished song: the track and the corrected voice mixed, saved as WAV or MP3.

use std::io::Write;
use std::path::Path;

use crate::audio::Audio;
use crate::pitch::Range;
use crate::tuner::{self, Tuner};

/// How the song is put together.
#[derive(Clone, Copy, Debug)]
pub struct Mix {
    /// Volume of the track and of the voice (1 = as recorded).
    pub track_volume: f32,
    pub voice_volume: f32,
    pub tuning: tuner::Settings,
    pub range: Range,
}

/// Loudest sample allowed in the result; louder mixes are turned down as a whole.
const CEILING: f32 = 0.98;

/// `take` with the pitch correction applied, lined up with the original (the delay of
/// the corrector is taken out).
pub fn tune(take: &[f32], rate: u32, settings: tuner::Settings, range: Range) -> Vec<f32> {
    let mut tuner = Tuner::new(rate, range);
    tuner.settings = settings;
    let latency = tuner.latency();
    let mut out = Vec::with_capacity(take.len());
    for (i, sample) in take
        .iter()
        .copied()
        .chain(std::iter::repeat_n(0.0, latency))
        .enumerate()
    {
        let value = tuner.process_sample(sample);
        if i >= latency {
            out.push(value);
        }
    }
    out
}

/// The song: `track` plus the corrected `take` (the voice, at the rate of the track).
pub fn render(track: &Audio, take: &[f32], mix: &Mix) -> Audio {
    let voice = tune(take, track.rate, mix.tuning, mix.range);
    let voice_at = |i: usize| voice.get(i).copied().unwrap_or(0.0) * mix.voice_volume;
    let mut song = Audio {
        rate: track.rate,
        left: track
            .left
            .iter()
            .enumerate()
            .map(|(i, s)| s * mix.track_volume + voice_at(i))
            .collect(),
        right: track
            .right
            .iter()
            .enumerate()
            .map(|(i, s)| s * mix.track_volume + voice_at(i))
            .collect(),
    };
    let peak = song
        .left
        .iter()
        .chain(&song.right)
        .fold(0f32, |peak, s| peak.max(s.abs()));
    if peak > CEILING {
        let gain = CEILING / peak;
        song.left
            .iter_mut()
            .chain(song.right.iter_mut())
            .for_each(|s| *s *= gain);
    }
    song
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Wav,
    Mp3,
}

impl Format {
    /// The format a file name asks for (MP3 if it ends in .mp3, WAV otherwise).
    pub fn of(path: &Path) -> Format {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("mp3") => Format::Mp3,
            _ => Format::Wav,
        }
    }
}

#[derive(Debug)]
pub enum SaveError {
    Write(std::io::Error),
    /// The MP3 encoder refused the audio.
    Encode,
}

impl From<std::io::Error> for SaveError {
    fn from(error: std::io::Error) -> SaveError {
        SaveError::Write(error)
    }
}

pub fn save(song: &Audio, path: &Path, format: Format) -> Result<(), SaveError> {
    match format {
        Format::Wav => save_wav(song, path),
        Format::Mp3 => save_mp3(song, path),
    }
}

fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

fn save_wav(song: &Audio, path: &Path) -> Result<(), SaveError> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: song.rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let hound_error = |error: hound::Error| match error {
        hound::Error::IoError(error) => SaveError::Write(error),
        _ => SaveError::Encode,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(hound_error)?;
    for (left, right) in song.left.iter().zip(&song.right) {
        writer.write_sample(to_i16(*left)).map_err(hound_error)?;
        writer.write_sample(to_i16(*right)).map_err(hound_error)?;
    }
    writer.finalize().map_err(hound_error)
}

fn save_mp3(song: &Audio, path: &Path) -> Result<(), SaveError> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};

    let mut builder = Builder::new().ok_or(SaveError::Encode)?;
    builder.set_num_channels(2).map_err(|_| SaveError::Encode)?;
    builder
        .set_sample_rate(song.rate)
        .map_err(|_| SaveError::Encode)?;
    // MP3 holds at most 48 kHz: higher rates are brought down by the encoder.
    if song.rate > 48_000 {
        builder
            .set_output_sample_rate(std::num::NonZeroU32::new(48_000))
            .map_err(|_| SaveError::Encode)?;
    }
    builder
        .set_brate(Bitrate::Kbps320)
        .map_err(|_| SaveError::Encode)?;
    builder
        .set_quality(Quality::Best)
        .map_err(|_| SaveError::Encode)?;
    let mut encoder = builder.build().map_err(|_| SaveError::Encode)?;

    let left: Vec<i16> = song.left.iter().map(|s| to_i16(*s)).collect();
    let right: Vec<i16> = song.right.iter().map(|s| to_i16(*s)).collect();
    let mut bytes = Vec::new();
    const CHUNK: usize = 1152 * 64;
    for (left, right) in left.chunks(CHUNK).zip(right.chunks(CHUNK)) {
        bytes.reserve(mp3lame_encoder::max_required_buffer_size(left.len()));
        encoder
            .encode_to_vec(DualPcm { left, right }, &mut bytes)
            .map_err(|_| SaveError::Encode)?;
    }
    bytes.reserve(7200);
    encoder
        .flush_to_vec::<FlushNoGap>(&mut bytes)
        .map_err(|_| SaveError::Encode)?;
    std::fs::File::create(path)?.write_all(&bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: u32, seconds: f32, level: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * level)
            .collect()
    }

    fn mix() -> Mix {
        Mix {
            track_volume: 1.0,
            voice_volume: 1.0,
            tuning: tuner::Settings {
                enabled: false,
                ..Default::default()
            },
            range: tuner::RANGE_NORMAL,
        }
    }

    #[test]
    fn the_voice_stays_in_time_with_the_track() {
        let rate = 48_000;
        // A click in the voice at 0.5 s must still be at 0.5 s after the corrector.
        let mut take = vec![0.0; rate as usize];
        take[24_000] = 0.9;
        let tuned = tune(
            &take,
            rate,
            tuner::Settings {
                enabled: false,
                ..Default::default()
            },
            tuner::RANGE_NORMAL,
        );
        assert_eq!(tuned.len(), take.len());
        let loudest = tuned
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap()
            .0;
        assert!(
            (loudest as i64 - 24_000).abs() <= 2,
            "click moved to {loudest}"
        );
    }

    #[test]
    fn loud_mixes_are_turned_down_not_clipped() {
        let rate = 44_100;
        let loud = tone(220.0, rate, 1.0, 0.9);
        let track = Audio {
            rate,
            left: loud.clone(),
            right: loud.clone(),
        };
        let song = render(&track, &loud, &mix());
        let peak = song.left.iter().fold(0f32, |p, s| p.max(s.abs()));
        assert!(peak <= CEILING + 1e-4 && peak > 0.9, "peak {peak}");
    }

    #[test]
    fn saves_wav_and_mp3() {
        let rate = 48_000;
        let sound = tone(330.0, rate, 1.0, 0.3);
        let song = Audio {
            rate,
            left: sound.clone(),
            right: sound,
        };
        let dir = std::env::temp_dir();
        for (name, format) in [
            ("sharktune-prueba.wav", Format::Wav),
            ("sharktune-prueba.mp3", Format::Mp3),
        ] {
            let path = dir.join(name);
            assert_eq!(Format::of(&path), format);
            save(&song, &path, format).unwrap();
            // What was saved reads back as about one second of audio.
            let back = crate::audio::read(&path).unwrap();
            std::fs::remove_file(&path).ok();
            assert!(
                (back.seconds() - 1.0).abs() < 0.1,
                "{name}: {} s",
                back.seconds()
            );
        }
    }
}
