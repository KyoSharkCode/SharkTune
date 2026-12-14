//! The window: the track and its key, the waveform with the transport, the autotune
//! and the mix, and the settings.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, pos2, vec2, Rect, Sense, Stroke, StrokeKind, Ui};

use sharktune::audio::{self, Audio, ReadError};
use sharktune::engine::{self, Command, Engine, StartError};
use sharktune::i18n::{self, t, tf, Language, T};
use sharktune::key::{self, Guess};
use sharktune::mix::{self, Format, Mix, SaveError};
use sharktune::pitch::Range;
use sharktune::scale::{self, Key, Mode};
use sharktune::settings::Settings;
use sharktune::tuner;

use crate::theme;
use crate::widgets::{self, ButtonKind, Icon};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_URL: &str = "https://github.com/KyoSharkCode/SharkTune";
/// Frames of audio summarised by each point of a waveform: 5 ms.
const PEAK_SECONDS: f32 = 0.005;
/// Rate used before a sound card is open.
const FALLBACK_RATE: u32 = 48_000;

/// A loaded track, ready to play at the rate of the sound card.
struct Song {
    name: String,
    /// As read from the file (kept to change rate if the sound card changes).
    original: Arc<Audio>,
    track: Arc<Audio>,
    peaks: Vec<f32>,
    guesses: Vec<Guess>,
}

struct Recording {
    /// Next frame of the timeline the singer hears (it advances with each sample).
    cursor: i64,
    /// How late the microphone arrives, in frames.
    delay: i64,
}

#[derive(Clone, PartialEq)]
enum NoticeKind {
    Info,
    Error,
}

#[derive(Clone)]
struct Notice {
    kind: NoticeKind,
    text: String,
    folder: Option<PathBuf>,
}

pub struct SharkTuneApp {
    settings: Settings,
    engine: Option<Engine>,
    engine_error: Option<String>,
    devices: (Vec<String>, Vec<String>),
    song: Option<Song>,
    loading: Option<Receiver<Result<Song, ReadError>>>,
    key: Key,
    key_manual: bool,
    /// The recorded voice, as long as the track, at its rate.
    take: Vec<f32>,
    take_peaks: Vec<f32>,
    has_take: bool,
    recording: Option<Recording>,
    exporting: Option<Receiver<Result<PathBuf, SaveError>>>,
    notice: Option<Notice>,
    show_settings: bool,
    /// When the sound devices were last reopened after a disconnection.
    last_restart: Option<std::time::Instant>,
}

fn peak_frames(rate: u32) -> usize {
    ((rate as f32 * PEAK_SECONDS) as usize).max(1)
}

fn peaks_of(samples: impl Iterator<Item = f32>, rate: u32, frames: usize) -> Vec<f32> {
    let size = peak_frames(rate);
    let mut peaks = vec![0f32; frames.div_ceil(size)];
    for (i, sample) in samples.enumerate().take(frames) {
        let peak = &mut peaks[i / size];
        *peak = peak.max(sample.abs());
    }
    peaks
}

fn clock(seconds: f32) -> String {
    let seconds = seconds.max(0.0) as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn read_error_text(error: &ReadError) -> String {
    match error {
        ReadError::Open(error) => tf(T::ErrOpen, &[&error.to_string()]),
        ReadError::Format => t(T::ErrFormat).to_string(),
        ReadError::Empty => t(T::ErrEmpty).to_string(),
    }
}

/// Opens a folder or a web page with the program Windows has for it.
fn open_externally(target: &str) {
    #[cfg(windows)]
    let result = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(not(windows))]
    let result = std::process::Command::new("xdg-open").arg(target).spawn();
    let _ = result;
}

impl SharkTuneApp {
    pub fn new(cc: &eframe::CreationContext<'_>, track: Option<PathBuf>) -> SharkTuneApp {
        let settings = Settings::load();
        let language = settings.language.unwrap_or_else(i18n::system_language);
        i18n::set_language(language);
        theme::install(&cc.egui_ctx, language);
        let mut app = SharkTuneApp {
            settings,
            engine: None,
            engine_error: None,
            devices: engine::device_names(),
            song: None,
            loading: None,
            key: Key::new(0, Mode::Chromatic),
            key_manual: false,
            take: Vec::new(),
            take_peaks: Vec::new(),
            has_take: false,
            recording: None,
            exporting: None,
            notice: None,
            show_settings: false,
            last_restart: None,
        };
        app.start_engine();
        if let Some(track) = track {
            app.load(track);
        }
        app
    }

    fn range(&self) -> Range {
        if self.settings.low_voice {
            tuner::RANGE_LOW
        } else {
            tuner::RANGE_NORMAL
        }
    }

    fn rate(&self) -> u32 {
        self.engine
            .as_ref()
            .map_or(FALLBACK_RATE, |engine| engine.rate)
    }

    // ---- Sound card -------------------------------------------------------------------

    /// (Re)opens the sound devices and hands them the track and the voice.
    fn start_engine(&mut self) {
        self.recording = None;
        self.engine = None;
        let range = self.range();
        match Engine::start(
            self.settings.input.as_deref(),
            self.settings.output.as_deref(),
            range,
        ) {
            Ok(engine) => {
                self.engine_error = engine.input_error.as_ref().map(|error| {
                    if error.is_empty() {
                        t(T::NoMic).to_string()
                    } else {
                        tf(T::MicFailed, &[error.as_str()])
                    }
                });
                let rate = engine.rate;
                self.engine = Some(engine);
                // A sound card at another rate: the track and the voice follow it.
                if let Some(song) = &mut self.song {
                    if song.track.rate != rate {
                        let old_rate = song.track.rate;
                        song.track = Arc::new(song.original.resampled(rate));
                        song.peaks =
                            peaks_of(song.track.mono().into_iter(), rate, song.track.frames());
                        let mut take = audio::resample(&self.take, old_rate, rate);
                        take.resize(song.track.frames(), 0.0);
                        self.take = take;
                        self.take_peaks =
                            peaks_of(self.take.iter().copied(), rate, self.take.len());
                    }
                }
                self.send_song();
            }
            Err(StartError::NoOutput) => self.engine_error = Some(t(T::NoOutput).to_string()),
            Err(StartError::Output(error)) => {
                self.engine_error = Some(tf(T::OutputFailed, &[&error]))
            }
        }
    }

    fn send(&self, command: Command) {
        if let Some(engine) = &self.engine {
            engine.send(command);
        }
    }

    fn send_song(&self) {
        let track = self.song.as_ref().map(|song| song.track.clone());
        self.send(Command::Track(track));
        self.send(Command::Take(
            self.has_take.then(|| Arc::new(self.take.clone())),
        ));
    }

    fn push_settings(&self) {
        let Some(engine) = &self.engine else { return };
        let shared = &engine.shared;
        shared.track_volume.set(self.settings.track_volume);
        shared.voice_volume.set(self.settings.voice_volume);
        shared.speed.set(self.settings.speed);
        shared.mask.store(self.key.mask() as u32, Ordering::Relaxed);
        shared
            .monitor
            .store(self.settings.monitor, Ordering::Relaxed);
    }

    fn playing(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|engine| engine.shared.playing.load(Ordering::Relaxed))
    }

    fn position(&self) -> usize {
        self.engine.as_ref().map_or(0, |engine| {
            engine.shared.position.load(Ordering::Relaxed) as usize
        })
    }

    // ---- Track ------------------------------------------------------------------------

    fn open_track(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                t(T::AudioFiles),
                &["mp3", "wav", "flac", "ogg", "m4a", "aac"],
            )
            .pick_file()
        else {
            return;
        };
        self.load(path);
    }

    fn load(&mut self, path: PathBuf) {
        self.send(Command::Stop);
        let rate = self.rate();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = audio::read(&path).map(|original| {
                let track = original.resampled(rate);
                let mono = track.mono();
                let guesses = key::detect(&mono, rate);
                let peaks = peaks_of(mono.into_iter(), rate, track.frames());
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Song {
                    name,
                    original: Arc::new(original),
                    track: Arc::new(track),
                    peaks,
                    guesses,
                }
            });
            let _ = sender.send(result);
        });
        self.loading = Some(receiver);
        self.notice = None;
    }

    fn loaded(&mut self, song: Song) {
        let frames = song.track.frames();
        self.key = song
            .guesses
            .first()
            .map_or(Key::new(0, Mode::Chromatic), |guess| guess.key);
        self.key_manual = false;
        self.take = vec![0.0; frames];
        self.take_peaks = vec![0.0; frames.div_ceil(peak_frames(song.track.rate))];
        self.has_take = false;
        self.song = Some(song);
        self.send_song();
    }

    // ---- Transport --------------------------------------------------------------------

    fn toggle_play(&mut self) {
        if self.recording.is_some() || self.playing() {
            self.send(Command::Stop);
            return;
        }
        let Some(song) = &self.song else { return };
        let position = self.position();
        let from = if position + 10 >= song.track.frames() {
            0
        } else {
            position
        };
        self.send(Command::Play(from as u64));
    }

    fn toggle_record(&mut self) {
        if self.recording.is_some() {
            self.send(Command::Stop);
            return;
        }
        let Some(engine) = &self.engine else { return };
        if engine.input_error.is_some() || self.song.is_none() {
            return;
        }
        let rate = engine.rate as i64;
        let from = self.position() as i64;
        let delay = engine.measured_delay() as i64 + self.settings.sync_ms as i64 * rate / 1000;
        // Leftovers of an earlier recording in the ring are not part of this one.
        engine.send(Command::Stop);
        self.engine.as_mut().unwrap().collect_recording(|_| {});
        self.recording = Some(Recording {
            cursor: from,
            delay,
        });
        self.send(Command::Record(from as u64));
        self.notice = None;
    }

    /// Puts what the microphone recorded into the voice, in time with the track.
    fn collect(&mut self) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        let Some(engine) = &mut self.engine else {
            return;
        };
        let Some(song) = &self.song else { return };
        let size = peak_frames(song.track.rate);
        let take = &mut self.take;
        let peaks = &mut self.take_peaks;
        engine.collect_recording(|samples| {
            for sample in samples {
                let at = recording.cursor - recording.delay;
                recording.cursor += 1;
                if at >= 0 && (at as usize) < take.len() {
                    take[at as usize] = *sample;
                    let peak = &mut peaks[at as usize / size];
                    *peak = peak.max(sample.abs());
                }
            }
        });
        // The audio stops recording on its own at the end of the track.
        if !engine.shared.recording.load(Ordering::Relaxed) {
            if engine.shared.overflow.load(Ordering::Relaxed) {
                self.notice = Some(Notice {
                    kind: NoticeKind::Error,
                    text: t(T::Overflow).to_string(),
                    folder: None,
                });
            }
            self.recording = None;
            self.has_take = true;
            self.send(Command::Take(Some(Arc::new(self.take.clone()))));
        }
    }

    fn clear_take(&mut self) {
        self.take.iter_mut().for_each(|s| *s = 0.0);
        self.take_peaks.iter_mut().for_each(|s| *s = 0.0);
        self.has_take = false;
        self.send(Command::Take(None));
    }

    // ---- Export -----------------------------------------------------------------------

    fn export(&mut self) {
        let Some(song) = &self.song else { return };
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter("MP3", &["mp3"])
            .add_filter("WAV", &["wav"])
            .set_file_name(format!("{} (SharkTune).mp3", song.name))
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("mp3");
        }
        let track = song.track.clone();
        let take = self.take.clone();
        let mix = Mix {
            track_volume: self.settings.track_volume,
            voice_volume: self.settings.voice_volume,
            tuning: tuner::Settings {
                mask: self.key.mask(),
                speed: self.settings.speed,
                enabled: true,
            },
            range: self.range(),
        };
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let song = mix::render(&track, &take, &mix);
            let result = mix::save(&song, &path, Format::of(&path)).map(|()| path);
            let _ = sender.send(result);
        });
        self.exporting = Some(receiver);
        self.notice = None;
    }

    // ---- Every frame ------------------------------------------------------------------

    fn poll(&mut self) {
        if let Some(receiver) = &self.loading {
            if let Ok(result) = receiver.try_recv() {
                self.loading = None;
                match result {
                    Ok(song) => self.loaded(song),
                    Err(error) => {
                        self.notice = Some(Notice {
                            kind: NoticeKind::Error,
                            text: read_error_text(&error),
                            folder: None,
                        })
                    }
                }
            }
        }
        if let Some(receiver) = &self.exporting {
            if let Ok(result) = receiver.try_recv() {
                self.exporting = None;
                self.notice = Some(match result {
                    Ok(path) => Notice {
                        kind: NoticeKind::Info,
                        text: tf(T::Saved, &[&path.display().to_string()]),
                        folder: path.parent().map(Path::to_path_buf),
                    },
                    Err(error) => {
                        let reason = match error {
                            SaveError::Write(error) => error.to_string(),
                            SaveError::Encode => t(T::Mp3Failed).to_string(),
                        };
                        Notice {
                            kind: NoticeKind::Error,
                            text: tf(T::SaveFailed, &[&reason]),
                            folder: None,
                        }
                    }
                });
            }
        }
        if self
            .engine
            .as_ref()
            .is_some_and(|engine| engine.shared.device_lost.load(Ordering::Relaxed))
        {
            // Windows often recreates a device (a format change, headphones plugged in):
            // open it again by itself, and only ask if that keeps failing.
            let recent = self
                .last_restart
                .is_some_and(|at| at.elapsed() < Duration::from_secs(5));
            if recent {
                self.engine = None;
                self.recording = None;
                self.engine_error = Some(t(T::DeviceLost).to_string());
            } else {
                self.last_restart = Some(std::time::Instant::now());
                self.start_engine();
            }
        }
        self.collect();
        self.push_settings();
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_settings || ctx.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let (space, record, home) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Space),
                input.key_pressed(egui::Key::R),
                input.key_pressed(egui::Key::Home),
            )
        });
        if space {
            self.toggle_play();
        }
        if record {
            self.toggle_record();
        }
        if home && self.recording.is_none() {
            self.send(Command::Seek(0));
        }
    }

    // ---- Drawing ----------------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("SharkTune").font(theme::bold(theme::TAM_TITULO)));
            widgets::chip(ui, t(T::EarlyAccess), theme::ANTICIPADO);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::gear_button(ui, self.show_settings)
                    .on_hover_text(t(T::Settings))
                    .clicked()
                {
                    self.devices = engine::device_names();
                    self.show_settings = true;
                }
            });
        });
    }

    fn banners(&mut self, ui: &mut Ui) {
        if let Some(error) = self.engine_error.clone() {
            widgets::section(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(error).color(theme::AVISO));
                    if widgets::button(ui, t(T::Retry), ButtonKind::Plain, true).clicked() {
                        self.start_engine();
                    }
                });
            });
            ui.add_space(8.0);
        }
        if let Some(notice) = self.notice.clone() {
            widgets::section(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let color = if notice.kind == NoticeKind::Error {
                        theme::ERROR
                    } else {
                        theme::OK
                    };
                    ui.label(egui::RichText::new(&notice.text).color(color));
                    if let Some(folder) = &notice.folder {
                        if widgets::text_button(ui, t(T::OpenFolder), theme::ACENTO).clicked() {
                            open_externally(&folder.display().to_string());
                        }
                    }
                    if widgets::text_button(ui, t(T::Close), theme::TEXTO_SECUNDARIO).clicked() {
                        self.notice = None;
                    }
                });
            });
            ui.add_space(8.0);
        }
    }

    fn empty_state(&mut self, ui: &mut Ui) {
        ui.add_space((ui.available_height() * 0.25).max(24.0));
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(t(T::ChooseTrack)).font(theme::bold(theme::TAM_TITULO)));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(t(T::ChooseTrackHint)).color(theme::TEXTO_SECUNDARIO));
            ui.add_space(16.0);
            if self.loading.is_some() {
                widgets::progress(ui, 220.0, None, theme::ACENTO);
                ui.add_space(6.0);
                ui.label(egui::RichText::new(t(T::Reading)).color(theme::TEXTO_SECUNDARIO));
            } else if widgets::button(ui, t(T::OpenTrack), ButtonKind::Primary, true).clicked() {
                self.open_track();
            }
        });
    }

    fn key_section(&mut self, ui: &mut Ui) {
        let Some(song) = &self.song else { return };
        let guesses = song.guesses.clone();
        let live_class = self.engine.as_ref().and_then(|engine| {
            let hz = engine.shared.detected_hz.get();
            (hz > 0.0).then(|| (scale::hz_to_midi(hz).round() as i32).rem_euclid(12))
        });
        widgets::section(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 330.0).max(260.0));
                    widgets::caption(ui, t(T::KeyCaption));
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(i18n::key_name(self.key)).font(theme::bold(22.0)),
                        );
                        let (text, color) = if self.key_manual {
                            (t(T::ChosenByYou), theme::TEXTO_SECUNDARIO)
                        } else {
                            (t(T::Detected), theme::ACENTO)
                        };
                        widgets::chip(ui, text, color);
                    });
                    ui.add_space(4.0);
                    let mut key = self.key;
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("tonica")
                            .width(80.0)
                            .selected_text(i18n::note_name(key.tonic as i32))
                            .show_ui(ui, |ui| {
                                for class in 0..12u8 {
                                    ui.selectable_value(
                                        &mut key.tonic,
                                        class,
                                        i18n::note_name(class as i32),
                                    );
                                }
                            });
                        let mode_name = |mode: Mode| match mode {
                            Mode::Major => t(T::ModeMajor),
                            Mode::Minor => t(T::ModeMinor),
                            Mode::Chromatic => t(T::ModeChromatic),
                        };
                        egui::ComboBox::from_id_salt("modo")
                            .width(120.0)
                            .selected_text(mode_name(key.mode))
                            .show_ui(ui, |ui| {
                                for mode in Mode::ALL {
                                    ui.selectable_value(&mut key.mode, mode, mode_name(mode));
                                }
                            });
                    });
                    if key != self.key {
                        self.key = key;
                        self.key_manual = guesses.first().is_none_or(|guess| guess.key != key);
                    }
                    ui.add_space(4.0);
                    if self.key_manual {
                        if let Some(first) = guesses.first() {
                            if widgets::text_button(ui, t(T::BackToDetected), theme::ACENTO)
                                .clicked()
                            {
                                self.key = first.key;
                                self.key_manual = false;
                            }
                        }
                    } else if guesses.len() > 2 {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(t(T::AlsoFits))
                                    .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                                    .color(theme::TEXTO_SECUNDARIO),
                            );
                            for guess in &guesses[1..3] {
                                if widgets::text_button(
                                    ui,
                                    &i18n::key_name(guess.key),
                                    theme::ACENTO,
                                )
                                .clicked()
                                {
                                    self.key = guess.key;
                                    self.key_manual = true;
                                }
                            }
                        });
                    }
                });
                ui.vertical(|ui| {
                    keyboard(ui, self.key, live_class);
                    ui.label(
                        egui::RichText::new(t(T::KeyHint))
                            .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                            .color(theme::TEXTO_SECUNDARIO),
                    );
                });
            });
        });
    }

    fn track_section(&mut self, ui: &mut Ui) {
        let Some(song) = &self.song else { return };
        let rate = song.track.rate;
        let frames = song.track.frames();
        let name = song.name.clone();
        let recording = self.recording.is_some();
        let playing = self.playing();
        let position = self.position().min(frames);
        let can_record = self
            .engine
            .as_ref()
            .is_some_and(|engine| engine.input_error.is_none());
        let has_engine = self.engine.is_some();
        let mut seek = None;
        widgets::section(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&name).font(theme::bold(theme::TAM_TEXTO)));
                ui.label(
                    egui::RichText::new(clock(frames as f32 / rate as f32))
                        .color(theme::TEXTO_SECUNDARIO),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.loading.is_some() {
                        widgets::progress(ui, 120.0, None, theme::ACENTO);
                    } else if !recording
                        && widgets::text_button(ui, t(T::ChangeTrack), theme::ACENTO).clicked()
                    {
                        self.open_track();
                    }
                });
            });
            ui.add_space(4.0);
            if let Some(song) = &self.song {
                seek = waveform(ui, song, &self.take_peaks, position, recording);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if widgets::icon_button(
                    ui,
                    Icon::Rewind,
                    t(T::Rewind),
                    false,
                    theme::ACENTO,
                    has_engine && !recording,
                )
                .clicked()
                {
                    self.send(Command::Seek(0));
                }
                let (icon, tip) = if playing && !recording {
                    (Icon::Pause, t(T::Pause))
                } else {
                    (Icon::Play, t(T::Play))
                };
                if widgets::icon_button(
                    ui,
                    icon,
                    tip,
                    playing && !recording,
                    theme::ACENTO,
                    has_engine && !recording,
                )
                .clicked()
                {
                    self.toggle_play();
                }
                let (icon, tip) = if recording {
                    (Icon::Stop, t(T::StopRecordTip))
                } else {
                    (Icon::Record, t(T::RecordTip))
                };
                if widgets::icon_button(ui, icon, tip, recording, theme::ERROR, can_record)
                    .clicked()
                {
                    self.toggle_record();
                }
                ui.add_space(6.0);
                let time = format!(
                    "{} / {}",
                    clock(position as f32 / rate as f32),
                    clock(frames as f32 / rate as f32)
                );
                ui.label(
                    egui::RichText::new(time)
                        .font(egui::FontId::monospace(12.0))
                        .color(theme::TEXTO),
                );
                if recording {
                    widgets::chip(ui, t(T::Recording), theme::ERROR);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.has_take {
                        if !recording
                            && widgets::text_button(ui, t(T::ClearTake), theme::TEXTO_SECUNDARIO)
                                .clicked()
                        {
                            self.clear_take();
                        }
                    } else if !recording {
                        ui.label(
                            egui::RichText::new(t(T::NoTake))
                                .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                                .color(theme::TEXTO_SECUNDARIO),
                        );
                    }
                });
            });
        });
        if let Some(frame) = seek {
            self.send(Command::Seek(frame as u64));
        }
    }

    fn autotune_section(&mut self, ui: &mut Ui) {
        widgets::section(ui, |ui| {
            widgets::caption(ui, t(T::Autotune));
            ui.add_space(2.0);
            let shown = format!("{:.0} %", self.settings.speed * 100.0);
            if widgets::slider(
                ui,
                t(T::Correction),
                &mut self.settings.speed,
                0.0..=1.0,
                &shown,
                Some((t(T::Natural), t(T::Robotic))),
            )
            .drag_stopped()
            {
                self.settings.save();
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if widgets::switch(ui, &mut self.settings.monitor, self.engine.is_some()).changed()
                {
                    self.settings.save();
                }
                ui.label(t(T::Monitor));
            });
            ui.label(
                egui::RichText::new(t(T::MonitorHint))
                    .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                    .color(theme::TEXTO_SECUNDARIO),
            );
            ui.add_space(10.0);
            widgets::caption(ui, t(T::YourVoice));
            let (level, hz) = self.engine.as_ref().map_or((0.0, 0.0), |engine| {
                (
                    engine.shared.mic_level.get(),
                    engine.shared.detected_hz.get(),
                )
            });
            widgets::meter(ui, ui.available_width(), level);
            ui.add_space(4.0);
            if hz > 0.0 {
                let midi = scale::hz_to_midi(hz);
                let target = scale::nearest_note(midi, self.key.mask());
                let cents = (midi - target as f32) * 100.0;
                ui.horizontal(|ui| {
                    let sung = i18n::note_with_octave(midi.round() as i32);
                    ui.label(
                        egui::RichText::new(format!(
                            "{sung}  →  {}",
                            i18n::note_with_octave(target)
                        ))
                        .font(theme::bold(theme::TAM_TEXTO)),
                    );
                    let verdict = if cents.abs() < 10.0 {
                        t(T::InTune)
                    } else if cents < 0.0 {
                        t(T::Flat)
                    } else {
                        t(T::Sharp)
                    };
                    ui.label(egui::RichText::new(verdict).color(theme::TEXTO_SECUNDARIO));
                });
                cents_gauge(ui, cents);
            } else {
                ui.label(egui::RichText::new(t(T::Silent)).color(theme::TEXTO_DESACTIVADO));
                cents_gauge(ui, f32::NAN);
            }
        });
    }

    fn mix_section(&mut self, ui: &mut Ui) {
        let can_export =
            self.song.is_some() && self.recording.is_none() && self.exporting.is_none();
        widgets::section(ui, |ui| {
            widgets::caption(ui, t(T::MixCaption));
            ui.add_space(2.0);
            let shown = format!("{:.0} %", self.settings.track_volume * 100.0);
            if widgets::slider(
                ui,
                t(T::TrackVolume),
                &mut self.settings.track_volume,
                0.0..=1.5,
                &shown,
                None,
            )
            .drag_stopped()
            {
                self.settings.save();
            }
            ui.add_space(6.0);
            let shown = format!("{:.0} %", self.settings.voice_volume * 100.0);
            if widgets::slider(
                ui,
                t(T::VoiceVolume),
                &mut self.settings.voice_volume,
                0.0..=1.5,
                &shown,
                None,
            )
            .drag_stopped()
            {
                self.settings.save();
            }
            ui.add_space(14.0);
            if widgets::button(ui, t(T::Export), ButtonKind::Primary, can_export).clicked() {
                self.export();
            }
            if self.exporting.is_some() {
                ui.horizontal(|ui| {
                    widgets::progress(ui, 120.0, None, theme::ACENTO);
                    ui.label(egui::RichText::new(t(T::Exporting)).color(theme::TEXTO_SECUNDARIO));
                });
            } else {
                ui.label(
                    egui::RichText::new(t(T::ExportHint))
                        .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                        .color(theme::TEXTO_SECUNDARIO),
                );
            }
        });
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(22.0);
        let mut close = false;
        let mut restart = false;
        let mut language_changed = None;
        let response = egui::Modal::new(egui::Id::unique("ajustes"))
            .frame(frame)
            .backdrop_color(theme::VELO)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(egui::RichText::new(t(T::Settings)).font(theme::bold(theme::TAM_TITULO)));
                ui.add_space(10.0);

                widgets::caption(ui, t(T::Language));
                let current = self.settings.language;
                let shown = current.map_or(t(T::SystemDefault), Language::name);
                let mut chosen = current;
                egui::ComboBox::from_id_salt("idioma")
                    .width(260.0)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut chosen, None, t(T::SystemDefault));
                        for language in Language::ALL {
                            ui.selectable_value(&mut chosen, Some(language), language.name());
                        }
                    });
                if chosen != current {
                    self.settings.language = chosen;
                    language_changed = Some(chosen.unwrap_or_else(i18n::system_language));
                }
                ui.add_space(8.0);

                for (caption, is_input) in [(t(T::Microphone), true), (t(T::Output), false)] {
                    widgets::caption(ui, caption);
                    let names = if is_input {
                        &self.devices.0
                    } else {
                        &self.devices.1
                    };
                    let slot = if is_input {
                        &mut self.settings.input
                    } else {
                        &mut self.settings.output
                    };
                    let before = slot.clone();
                    egui::ComboBox::from_id_salt(caption)
                        .width(400.0)
                        .selected_text(
                            slot.clone()
                                .unwrap_or_else(|| t(T::SystemDefault).to_string()),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(slot, None, t(T::SystemDefault));
                            for name in names {
                                ui.selectable_value(slot, Some(name.clone()), name);
                            }
                        });
                    restart |= *slot != before;
                    ui.add_space(8.0);
                }

                ui.horizontal(|ui| {
                    restart |= widgets::switch(ui, &mut self.settings.low_voice, true).changed();
                    ui.label(t(T::LowVoice));
                });
                ui.label(
                    egui::RichText::new(t(T::LowVoiceHint))
                        .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                        .color(theme::TEXTO_SECUNDARIO),
                );
                ui.add_space(10.0);

                let mut sync = self.settings.sync_ms as f32;
                let shown = format!("{:+} ms", self.settings.sync_ms);
                widgets::slider(ui, t(T::Sync), &mut sync, -200.0..=200.0, &shown, None);
                self.settings.sync_ms = sync.round() as i32;
                ui.label(
                    egui::RichText::new(t(T::SyncHint))
                        .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                        .color(theme::TEXTO_SECUNDARIO),
                );
                if let Some(engine) = &self.engine {
                    let shared = &engine.shared;
                    let us = shared.input_delay_us.load(Ordering::Relaxed)
                        + shared.output_delay_us.load(Ordering::Relaxed);
                    let frames =
                        engine.tuner_latency + shared.cushion.load(Ordering::Relaxed) as usize;
                    let ms = us as f32 / 1000.0 + frames as f32 * 1000.0 / engine.rate as f32;
                    ui.label(
                        egui::RichText::new(tf(T::Delay, &[&format!("{ms:.0}")]))
                            .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                            .color(theme::TEXTO_SECUNDARIO),
                    );
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                widgets::caption(ui, t(T::About));
                ui.label(egui::RichText::new("SharkTune").font(theme::bold(22.0)));
                ui.label(
                    egui::RichText::new(tf(T::Version, &[VERSION])).color(theme::TEXTO_SECUNDARIO),
                );
                ui.label(t(T::Tagline));
                ui.add_space(4.0);
                let small = |text: &str| {
                    egui::RichText::new(text)
                        .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                        .color(theme::TEXTO_SECUNDARIO)
                };
                ui.label(small("© 2026 KyoSumiVT"));
                ui.label(small(t(T::Legal)));
                ui.label(small(t(T::Credits)));
                ui.horizontal(|ui| {
                    if widgets::text_button(ui, t(T::Licenses), theme::ACENTO).clicked() {
                        if let Some(folder) = std::env::current_exe()
                            .ok()
                            .and_then(|exe| exe.parent().map(|dir| dir.join("licenses")))
                        {
                            open_externally(&folder.display().to_string());
                        }
                    }
                    if widgets::text_button(ui, t(T::SourceCode), theme::ACENTO).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
                    }
                });
                ui.add_space(12.0);
                close |= widgets::button(ui, t(T::Close), ButtonKind::Plain, true).clicked();
            });
        if let Some(language) = language_changed {
            i18n::set_language(language);
            theme::install(ctx, language);
        }
        if restart {
            self.start_engine();
        }
        if close || response.should_close() {
            self.show_settings = false;
            self.settings.save();
        }
    }
}

/// One octave of a keyboard with the notes of `key` lit, the tonic marked and the
/// note being sung outlined.
fn keyboard(ui: &mut Ui, key: Key, live: Option<i32>) {
    const WHITE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    // Each black key and the white key it sits after.
    const BLACK: [(i32, usize); 5] = [(1, 0), (3, 1), (6, 3), (8, 4), (10, 5)];
    let (rect, _) = ui.allocate_exact_size(vec2(320.0, 100.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let mask = key.mask();
    let width = rect.width() / 7.0;
    let lit = |class: i32| scale::in_mask(mask, class);
    let mark = |rect: Rect, class: i32| {
        if class == key.tonic as i32 && key.mode != Mode::Chromatic {
            painter.circle_filled(
                pos2(rect.center().x, rect.bottom() - 26.0),
                3.5,
                theme::CABEZAL,
            );
        }
        if live == Some(class) {
            painter.rect_stroke(
                rect.shrink(1.5),
                3.0,
                Stroke::new(2.0, theme::TEXTO),
                StrokeKind::Inside,
            );
        }
    };
    for (i, class) in WHITE.iter().enumerate() {
        let key_rect = Rect::from_min_size(
            pos2(rect.left() + i as f32 * width, rect.top()),
            vec2(width - 2.0, rect.height()),
        );
        let fill = if lit(*class) {
            theme::ACENTO.gamma_multiply(0.45)
        } else {
            theme::PANEL_ELEVADO
        };
        painter.rect(
            key_rect,
            3.0,
            fill,
            Stroke::new(1.0, theme::BORDE),
            StrokeKind::Inside,
        );
        let color = if lit(*class) {
            theme::TEXTO
        } else {
            theme::TEXTO_DESACTIVADO
        };
        painter.text(
            pos2(key_rect.center().x, key_rect.bottom() - 10.0),
            egui::Align2::CENTER_CENTER,
            i18n::note_name(*class),
            theme::body(theme::TAM_TEXTO_PEQUENO),
            color,
        );
        mark(key_rect, *class);
    }
    for (class, after) in BLACK {
        let x = rect.left() + (after + 1) as f32 * width - width * 0.32 - 1.0;
        let key_rect =
            Rect::from_min_size(pos2(x, rect.top()), vec2(width * 0.64, rect.height() * 0.6));
        let fill = if lit(class) {
            theme::ACENTO.gamma_multiply(0.8)
        } else {
            theme::VISOR_FONDO
        };
        painter.rect(
            key_rect,
            3.0,
            fill,
            Stroke::new(1.0, theme::BORDE),
            StrokeKind::Inside,
        );
        if class == key.tonic as i32 && key.mode != Mode::Chromatic {
            painter.circle_filled(
                pos2(key_rect.center().x, key_rect.bottom() - 10.0),
                3.5,
                theme::CABEZAL,
            );
        }
        if live == Some(class) {
            painter.rect_stroke(
                key_rect.shrink(1.5),
                3.0,
                Stroke::new(2.0, theme::TEXTO),
                StrokeKind::Inside,
            );
        }
    }
}

/// How far the voice is from its note: a dot on a line from −50 to +50 cents.
fn cents_gauge(ui: &mut Ui, cents: f32) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width().min(260.0), 16.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let y = rect.center().y;
    painter.line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0, theme::BORDE),
    );
    painter.line_segment(
        [
            pos2(rect.center().x, rect.top()),
            pos2(rect.center().x, rect.bottom()),
        ],
        Stroke::new(1.0, theme::TEXTO_SECUNDARIO),
    );
    if cents.is_finite() {
        let x = rect.center().x + (cents / 50.0).clamp(-1.0, 1.0) * rect.width() / 2.0;
        let color = if cents.abs() < 10.0 {
            theme::OK
        } else {
            theme::AVISO
        };
        painter.circle_filled(pos2(x, y), 5.0, color);
    }
}

/// The track (grey) with the recorded voice over it (accent) and the playhead; a click
/// or a drag returns the frame to go to.
fn waveform(
    ui: &mut Ui,
    song: &Song,
    take_peaks: &[f32],
    position: usize,
    recording: bool,
) -> Option<usize> {
    let sense = if recording {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), sense);
    let frames = song.track.frames().max(1);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            theme::RADIO,
            theme::VISOR_FONDO,
            Stroke::new(1.0, theme::BORDE),
            StrokeKind::Inside,
        );
        let inner = rect.shrink(6.0);
        let middle = inner.center().y;
        let half = inner.height() / 2.0;
        let columns = inner.width().max(1.0) as usize;
        let peaks_count = song.peaks.len().max(1);
        let track_color = theme::TEXTO_SECUNDARIO.gamma_multiply(0.45);
        let voice_color = if recording {
            theme::ERROR
        } else {
            theme::ACENTO
        };
        for column in 0..columns {
            let from = column * peaks_count / columns;
            let to = ((column + 1) * peaks_count / columns)
                .max(from + 1)
                .min(peaks_count);
            let peak_in = |peaks: &[f32]| {
                peaks
                    .get(from..to.min(peaks.len()))
                    .map_or(0.0, |s| s.iter().fold(0f32, |a, b| a.max(*b)))
            };
            let x = inner.left() + column as f32 + 0.5;
            let track = peak_in(&song.peaks).min(1.0);
            if track > 0.0 {
                painter.line_segment(
                    [
                        pos2(x, middle - track * half),
                        pos2(x, middle + track * half),
                    ],
                    Stroke::new(1.0, track_color),
                );
            }
            let voice = peak_in(take_peaks).min(1.0);
            if voice > 0.002 {
                let height = (voice * half).max(1.0);
                painter.line_segment(
                    [pos2(x, middle - height), pos2(x, middle + height)],
                    Stroke::new(1.0, voice_color),
                );
            }
        }
        let x = inner.left() + inner.width() * position as f32 / frames as f32;
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(2.0, theme::CABEZAL),
        );
    }
    let pointer = response.interact_pointer_pos()?;
    let fraction = ((pointer.x - rect.left() - 6.0) / (rect.width() - 12.0)).clamp(0.0, 1.0);
    Some((fraction * frames as f32) as usize)
}

impl eframe::App for SharkTuneApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.shortcuts(ctx);
        let busy = self.loading.is_some()
            || self.exporting.is_some()
            || self.recording.is_some()
            || self.playing()
            || self.settings.monitor;
        // The meter and the note keep moving while there is sound to show.
        ctx.request_repaint_after(Duration::from_millis(if busy { 16 } else { 60 }));
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::FONDO);
        egui::Panel::top("cabecera")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 12)))
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 0,
                bottom: 16,
            }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.banners(ui);
                        if self.song.is_none() {
                            self.empty_state(ui);
                            return;
                        }
                        self.key_section(ui);
                        ui.add_space(8.0);
                        self.track_section(ui);
                        ui.add_space(8.0);
                        ui.columns(2, |columns| {
                            self.autotune_section(&mut columns[0]);
                            self.mix_section(&mut columns[1]);
                        });
                    });
            });
        self.settings_dialog(ui.ctx());
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::FONDO.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        self.settings.save();
    }
}
