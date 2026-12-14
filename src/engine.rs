//! The live audio: the microphone in, the track and the voice out, with the corrector
//! running in between so that the singer hears herself tuned while she sings.
//!
//! The sound card calls two functions of its own threads: one with what the microphone
//! captured (it goes into a ring buffer) and one asking for what to play (it takes the
//! microphone from the ring, corrects it and mixes it with the track). The window talks
//! to them only through atomics, a command channel and the ring of the recording, so the
//! audio never waits for the window.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    FromSample, InputCallbackInfo, OutputCallbackInfo, SampleFormat, SizedSample, StreamConfig,
};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::audio::Audio;
use crate::pitch::Range;
use crate::tuner::{self, Tuner};

/// An `f32` that can be shared between threads.
#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(value: f32) -> AtomicF32 {
        AtomicF32(AtomicU32::new(value.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    pub fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed)
    }
}

/// What the window and the audio threads share.
pub struct Shared {
    // Set by the window.
    pub track_volume: AtomicF32,
    pub voice_volume: AtomicF32,
    pub speed: AtomicF32,
    pub mask: AtomicU32,
    pub tune_enabled: AtomicBool,
    /// Hear the corrected microphone while singing.
    pub monitor: AtomicBool,
    // Set by the audio.
    /// Playhead, in frames of the output rate.
    pub position: AtomicU64,
    pub playing: AtomicBool,
    pub recording: AtomicBool,
    pub mic_level: AtomicF32,
    pub detected_hz: AtomicF32,
    /// MIDI note the voice is moved to, or −1.
    pub target_note: AtomicI32,
    /// Delays measured by the sound card, in microseconds.
    pub input_delay_us: AtomicU64,
    pub output_delay_us: AtomicU64,
    /// Microphone frames waiting between the two threads.
    pub cushion: AtomicU32,
    /// The recording could not keep up (the window did not collect it in time).
    pub overflow: AtomicBool,
    /// The sound card stopped (unplugged, or taken by another program).
    pub device_lost: AtomicBool,
}

impl Shared {
    fn new() -> Shared {
        Shared {
            track_volume: AtomicF32::new(0.8),
            voice_volume: AtomicF32::new(1.0),
            speed: AtomicF32::new(0.5),
            mask: AtomicU32::new(0xFFF),
            tune_enabled: AtomicBool::new(true),
            monitor: AtomicBool::new(false),
            position: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            mic_level: AtomicF32::new(0.0),
            detected_hz: AtomicF32::new(0.0),
            target_note: AtomicI32::new(-1),
            input_delay_us: AtomicU64::new(0),
            output_delay_us: AtomicU64::new(0),
            cushion: AtomicU32::new(0),
            overflow: AtomicBool::new(false),
            device_lost: AtomicBool::new(false),
        }
    }

    fn tuning(&self) -> tuner::Settings {
        tuner::Settings {
            mask: self.mask.load(Ordering::Relaxed) as u16,
            speed: self.speed.get(),
            enabled: self.tune_enabled.load(Ordering::Relaxed),
        }
    }
}

/// Orders from the window to the audio.
pub enum Command {
    /// The track, already at the rate of the output.
    Track(Option<Arc<Audio>>),
    /// The recorded voice, as long as the track.
    Take(Option<Arc<Vec<f32>>>),
    Play(u64),
    /// Plays from that frame and records the microphone.
    Record(u64),
    Stop,
    Seek(u64),
}

#[derive(Debug)]
pub enum StartError {
    /// There is no device to play sound on.
    NoOutput,
    /// The device is there but refused to start.
    Output(String),
}

/// The names of the sound devices, to choose them in the settings.
pub fn device_names() -> (Vec<String>, Vec<String>) {
    let host = cpal::default_host();
    let names = |devices: Option<Vec<cpal::Device>>| -> Vec<String> {
        devices
            .unwrap_or_default()
            .iter()
            .filter_map(|device| device.description().ok().map(|d| d.name().to_string()))
            .collect()
    };
    (
        names(host.input_devices().ok().map(Iterator::collect)),
        names(host.output_devices().ok().map(Iterator::collect)),
    )
}

fn find(
    devices: Result<impl Iterator<Item = cpal::Device>, cpal::Error>,
    name: &str,
) -> Option<cpal::Device> {
    devices
        .ok()?
        .find(|device| device.description().is_ok_and(|d| d.name() == name))
}

pub struct Engine {
    pub shared: Arc<Shared>,
    commands: Sender<Command>,
    recorded: HeapCons<f32>,
    /// Sample rate of the output: the track and the recording use it too.
    pub rate: u32,
    pub output_name: String,
    pub input_name: Option<String>,
    /// Why the microphone could not be opened, if it could not.
    pub input_error: Option<String>,
    /// Delay of the corrector, in frames.
    pub tuner_latency: usize,
    _output: cpal::Stream,
    _input: Option<cpal::Stream>,
}

impl Engine {
    /// Opens the devices with these names (or the ones of Windows if `None` or not found).
    pub fn start(
        input: Option<&str>,
        output: Option<&str>,
        range: Range,
    ) -> Result<Engine, StartError> {
        let host = cpal::default_host();
        let output_device = output
            .and_then(|name| find(host.output_devices(), name))
            .or_else(|| host.default_output_device())
            .ok_or(StartError::NoOutput)?;
        let output_config = output_device
            .default_output_config()
            .map_err(|e| StartError::Output(e.to_string()))?;
        let rate = output_config.sample_rate();
        let shared = Arc::new(Shared::new());

        // Half a second of microphone between the threads, and five seconds of recording
        // for the window to collect.
        let (mic_in, mic_out) = HeapRb::<f32>::new(rate as usize / 2).split();
        let (recorded_in, recorded) = HeapRb::<f32>::new(rate as usize * 5).split();
        let (commands, receiver) = mpsc::channel();

        // The microphone first: if it fails, the track can still be played.
        let input_device = input
            .and_then(|name| find(host.input_devices(), name))
            .or_else(|| host.default_input_device());
        let input_name = input_device
            .as_ref()
            .and_then(|d| d.description().ok())
            .map(|d| d.name().to_string());
        let (input_stream, input_error) = match input_device {
            None => (None, Some(String::new())),
            Some(device) => match open_input(&device, rate, mic_in, shared.clone()) {
                Ok(stream) => (Some(stream), None),
                Err(error) => (None, Some(error)),
            },
        };

        let live = Tuner::new(rate, range);
        let tuner_latency = live.latency();
        let player = Player {
            shared: shared.clone(),
            commands: receiver,
            mic: mic_out,
            recorded: recorded_in,
            track: None,
            take: None,
            live,
            replay: Tuner::new(rate, range),
            largest_block: 0,
            level: 0.0,
        };
        let config: StreamConfig = output_config.config();
        let output_stream = open_output(
            &output_device,
            config,
            output_config.sample_format(),
            player,
            shared.clone(),
        )
        .map_err(StartError::Output)?;
        let output_name = output_device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_default();
        Ok(Engine {
            shared,
            commands,
            recorded,
            rate,
            output_name,
            input_name,
            input_error,
            tuner_latency,
            _output: output_stream,
            _input: input_stream,
        })
    }

    pub fn send(&self, command: Command) {
        // The audio thread only goes away with the engine itself.
        let _ = self.commands.send(command);
    }

    /// Hands the recorded microphone that arrived since the last call to `sink`.
    pub fn collect_recording(&mut self, mut sink: impl FnMut(&[f32])) {
        let mut buffer = [0f32; 4096];
        loop {
            let read = self.recorded.pop_slice(&mut buffer);
            if read == 0 {
                break;
            }
            sink(&buffer[..read]);
        }
    }

    /// How late the recorded voice arrives compared with the track the singer heard,
    /// in frames: the delay out to the headphones plus the delay in from the microphone.
    pub fn measured_delay(&self) -> usize {
        let us = self.shared.input_delay_us.load(Ordering::Relaxed)
            + self.shared.output_delay_us.load(Ordering::Relaxed);
        (us as f64 * self.rate as f64 / 1e6) as usize
            + self.shared.cushion.load(Ordering::Relaxed) as usize
    }
}

/// Whether a stream error means the device is gone. Glitches (a late buffer), a refused
/// real-time priority or a move to a new default device only cost a click: the stream
/// keeps running.
fn is_fatal(error: &cpal::Error) -> bool {
    use cpal::ErrorKind;
    matches!(
        error.kind(),
        ErrorKind::DeviceNotAvailable
            | ErrorKind::StreamInvalidated
            | ErrorKind::HostUnavailable
            | ErrorKind::PermissionDenied
    )
}

/// Mixes and converts to the format of the device.
fn open_output(
    device: &cpal::Device,
    config: StreamConfig,
    format: SampleFormat,
    player: Player,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String> {
    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: StreamConfig,
        mut player: Player,
        shared: Arc<Shared>,
    ) -> Result<cpal::Stream, cpal::Error> {
        let channels = config.channels as usize;
        let mut scratch: Vec<(f32, f32)> = Vec::new();
        device.build_output_stream(
            config,
            move |data: &mut [T], info: &OutputCallbackInfo| {
                let frames = data.len() / channels.max(1);
                scratch.resize(frames, (0.0, 0.0));
                player.fill(&mut scratch, info);
                for (frame, (left, right)) in data.chunks_exact_mut(channels).zip(&scratch) {
                    match frame {
                        [mono] => *mono = T::from_sample(0.5 * (left + right)),
                        [l, r, rest @ ..] => {
                            *l = T::from_sample(*left);
                            *r = T::from_sample(*right);
                            rest.iter_mut().for_each(|s| *s = T::from_sample(0.0f32));
                        }
                        [] => {}
                    }
                }
            },
            move |error: cpal::Error| {
                if is_fatal(&error) {
                    shared.device_lost.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
    }
    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, config, player, shared),
        SampleFormat::I16 => build::<i16>(device, config, player, shared),
        SampleFormat::I32 => build::<i32>(device, config, player, shared),
        SampleFormat::U16 => build::<u16>(device, config, player, shared),
        SampleFormat::F64 => build::<f64>(device, config, player, shared),
        other => return Err(format!("{other}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// Opens the microphone, at the rate of the output if it can; otherwise its samples are
/// brought to that rate on the way.
fn open_input(
    device: &cpal::Device,
    rate: u32,
    ring: HeapProd<f32>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String> {
    let default = device.default_input_config().map_err(|e| e.to_string())?;
    let same_rate = device
        .supported_input_configs()
        .ok()
        .and_then(|mut configs| {
            configs.find(|c| {
                c.sample_format() == default.sample_format()
                    && c.channels() == default.channels()
                    && c.contains_rate(rate)
            })
        })
        .map(|c| c.with_sample_rate(rate));
    let chosen = same_rate.unwrap_or(default);
    let config: StreamConfig = chosen.config();

    fn build<T: SizedSample>(
        device: &cpal::Device,
        config: StreamConfig,
        to_rate: u32,
        mut ring: HeapProd<f32>,
        shared: Arc<Shared>,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        f32: FromSample<T>,
    {
        let channels = config.channels as usize;
        let mut converter = RateConverter::new(config.sample_rate, to_rate);
        let mut mono: Vec<f32> = Vec::new();
        let mut converted: Vec<f32> = Vec::new();
        let errors = shared.clone();
        device.build_input_stream(
            config,
            move |data: &[T], info: &InputCallbackInfo| {
                let stamp = info.timestamp();
                if let Some(delay) = stamp.callback.checked_duration_since(stamp.capture) {
                    shared
                        .input_delay_us
                        .store(delay.as_micros() as u64, Ordering::Relaxed);
                }
                mono.clear();
                for frame in data.chunks_exact(channels.max(1)) {
                    mono.push(
                        frame
                            .iter()
                            .map(|s| <f32 as FromSample<T>>::from_sample_(*s))
                            .sum::<f32>()
                            / channels as f32,
                    );
                }
                converted.clear();
                converter.convert(&mono, &mut converted);
                // If the output side is not taking it (it is stopped), it is simply lost.
                ring.push_slice(&converted);
            },
            move |error: cpal::Error| {
                if is_fatal(&error) {
                    errors.device_lost.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
    }
    let stream = match chosen.sample_format() {
        SampleFormat::F32 => build::<f32>(device, config, rate, ring, shared),
        SampleFormat::I16 => build::<i16>(device, config, rate, ring, shared),
        SampleFormat::I32 => build::<i32>(device, config, rate, ring, shared),
        SampleFormat::U16 => build::<u16>(device, config, rate, ring, shared),
        SampleFormat::F64 => build::<f64>(device, config, rate, ring, shared),
        other => return Err(format!("{other}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// Brings a live signal from one rate to another by straight-line interpolation (only
/// used when the microphone cannot run at the rate of the headphones).
struct RateConverter {
    step: f64,
    position: f64,
    previous: f32,
}

impl RateConverter {
    fn new(from: u32, to: u32) -> RateConverter {
        RateConverter {
            step: from as f64 / to as f64,
            position: 0.0,
            previous: 0.0,
        }
    }

    fn convert(&mut self, input: &[f32], output: &mut Vec<f32>) {
        if (self.step - 1.0).abs() < 1e-9 {
            output.extend_from_slice(input);
            return;
        }
        // `position` counts from the sample before `input` (kept in `previous`).
        while self.position < input.len() as f64 {
            let index = self.position.floor() as usize;
            let fraction = (self.position - index as f64) as f32;
            let a = if index == 0 {
                self.previous
            } else {
                input[index - 1]
            };
            let b = input[index];
            output.push(a + (b - a) * fraction);
            self.position += self.step;
        }
        self.position -= input.len() as f64;
        if let Some(last) = input.last() {
            self.previous = *last;
        }
    }
}

/// What the output thread owns.
struct Player {
    shared: Arc<Shared>,
    commands: Receiver<Command>,
    mic: HeapCons<f32>,
    recorded: HeapProd<f32>,
    track: Option<Arc<Audio>>,
    take: Option<Arc<Vec<f32>>>,
    /// Corrects the microphone as it comes in.
    live: Tuner,
    /// Corrects the recorded voice when it is played back.
    replay: Tuner,
    largest_block: usize,
    level: f32,
}

impl Player {
    fn obey(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            let shared = &self.shared;
            match command {
                Command::Track(track) => {
                    self.track = track;
                    shared.playing.store(false, Ordering::Relaxed);
                    shared.recording.store(false, Ordering::Relaxed);
                    shared.position.store(0, Ordering::Relaxed);
                }
                Command::Take(take) => self.take = take,
                Command::Play(from) | Command::Seek(from) | Command::Record(from)
                    if self.track.is_none() =>
                {
                    let _ = from;
                }
                Command::Play(from) => {
                    shared.position.store(from, Ordering::Relaxed);
                    shared.recording.store(false, Ordering::Relaxed);
                    shared.playing.store(true, Ordering::Relaxed);
                    self.prime_replay(from);
                }
                Command::Record(from) => {
                    shared.position.store(from, Ordering::Relaxed);
                    shared.overflow.store(false, Ordering::Relaxed);
                    shared.recording.store(true, Ordering::Relaxed);
                    shared.playing.store(true, Ordering::Relaxed);
                }
                Command::Stop => {
                    shared.playing.store(false, Ordering::Relaxed);
                    shared.recording.store(false, Ordering::Relaxed);
                }
                Command::Seek(to) => {
                    shared.position.store(to, Ordering::Relaxed);
                    self.prime_replay(to);
                }
            }
        }
    }

    /// Gets the replay corrector ready to give the voice at `from` straight away.
    fn prime_replay(&mut self, from: u64) {
        self.replay.reset();
        self.replay.settings = self.shared.tuning();
        if let Some(take) = &self.take {
            for i in 0..self.replay.latency() {
                let value = take.get(from as usize + i).copied().unwrap_or(0.0);
                self.replay.process_sample(value);
            }
        }
    }

    fn fill(&mut self, out: &mut [(f32, f32)], info: &OutputCallbackInfo) {
        self.obey();
        let shared = self.shared.clone();
        let stamp = info.timestamp();
        if let Some(delay) = stamp.playback.checked_duration_since(stamp.callback) {
            shared
                .output_delay_us
                .store(delay.as_micros() as u64, Ordering::Relaxed);
        }

        // Keep only a small cushion of microphone between the threads: every extra frame
        // waiting there is delay in the singer's ears.
        let frames = out.len();
        self.largest_block = self.largest_block.max(frames);
        let waiting = self.mic.occupied_len();
        let keep = frames + self.largest_block;
        if waiting > keep + self.largest_block {
            self.mic.skip(waiting - keep);
        }
        shared.cushion.store(
            self.mic.occupied_len().saturating_sub(frames) as u32,
            Ordering::Relaxed,
        );

        let tuning = shared.tuning();
        self.live.settings = tuning;
        self.replay.settings = tuning;
        let track_volume = shared.track_volume.get();
        let voice_volume = shared.voice_volume.get();
        let monitor = shared.monitor.load(Ordering::Relaxed);
        let mut playing = shared.playing.load(Ordering::Relaxed);
        let mut recording = shared.recording.load(Ordering::Relaxed);
        let mut position = shared.position.load(Ordering::Relaxed) as usize;
        let replay_latency = self.replay.latency();

        for slot in out.iter_mut() {
            let mic = self.mic.try_pop().unwrap_or(0.0);
            self.level = (self.level * 0.9995).max(mic.abs());
            if recording && self.recorded.try_push(mic).is_err() {
                shared.overflow.store(true, Ordering::Relaxed);
            }
            let live = self.live.process_sample(mic);
            let mut left = if monitor { live * voice_volume } else { 0.0 };
            let mut right = left;
            if playing {
                if let Some(track) = &self.track {
                    if position < track.frames() {
                        left += track.left[position] * track_volume;
                        right += track.right[position] * track_volume;
                    }
                    if !recording {
                        if let Some(take) = &self.take {
                            let ahead = take.get(position + replay_latency).copied().unwrap_or(0.0);
                            let voice = self.replay.process_sample(ahead) * voice_volume;
                            left += voice;
                            right += voice;
                        }
                    }
                    position += 1;
                    if position >= track.frames() {
                        playing = false;
                        recording = false;
                    }
                }
            }
            *slot = (left.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0));
        }

        shared.position.store(position as u64, Ordering::Relaxed);
        // Only touch the flags if this block changed them, so a command of the window
        // that arrives meanwhile is not overwritten.
        if !playing {
            shared.playing.store(false, Ordering::Relaxed);
        }
        if !recording {
            shared.recording.store(false, Ordering::Relaxed);
        }
        shared.mic_level.set(self.level);
        shared.detected_hz.set(self.live.detected_hz());
        shared
            .target_note
            .store(self.live.target_note().unwrap_or(-1), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_converter_keeps_count() {
        let mut converter = RateConverter::new(44_100, 48_000);
        let mut out = Vec::new();
        for _ in 0..100 {
            converter.convert(&[0.5; 441], &mut out);
        }
        // 44 100 frames in, about 48 000 out, and the value is kept.
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
        assert!(out[10..].iter().all(|v| (v - 0.5).abs() < 1e-6));
    }
}
