//! What SharkTune remembers between sessions, in `ajustes.txt` (key=value lines) in
//! `%APPDATA%\KyoSumiVT\SharkTune`.

use std::path::PathBuf;

use crate::i18n::Language;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `None`: the language of Windows.
    pub language: Option<Language>,
    /// Device names; `None`: the ones of Windows.
    pub input: Option<String>,
    pub output: Option<String>,
    pub low_voice: bool,
    /// Moves the recorded voice earlier (+) or later (−), in milliseconds.
    pub sync_ms: i32,
    pub speed: f32,
    pub track_volume: f32,
    pub voice_volume: f32,
    pub monitor: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            language: None,
            input: None,
            output: None,
            low_voice: false,
            sync_ms: 0,
            speed: 0.5,
            track_volume: 0.8,
            voice_volume: 1.0,
            monitor: false,
        }
    }
}

/// The folder of the settings.
pub fn folder() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    base.map(|base| base.join("KyoSumiVT").join("SharkTune"))
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut settings = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let number = || value.parse::<f32>().ok().filter(|n| n.is_finite());
            match key.trim() {
                "idioma" => settings.language = Language::from_code(value),
                "microfono" if !value.is_empty() => settings.input = Some(value.to_string()),
                "salida" if !value.is_empty() => settings.output = Some(value.to_string()),
                "voz_grave" => settings.low_voice = value == "si",
                "sincronia_ms" => {
                    settings.sync_ms = value.parse::<i32>().unwrap_or(0).clamp(-300, 300)
                }
                "correccion" => settings.speed = number().unwrap_or(settings.speed).clamp(0.0, 1.0),
                "volumen_pista" => {
                    settings.track_volume =
                        number().unwrap_or(settings.track_volume).clamp(0.0, 1.5)
                }
                "volumen_voz" => {
                    settings.voice_volume =
                        number().unwrap_or(settings.voice_volume).clamp(0.0, 1.5)
                }
                "oirme" => settings.monitor = value == "si",
                _ => {}
            }
        }
        settings
    }

    pub fn to_text(&self) -> String {
        let yes_no = |value: bool| if value { "si" } else { "no" };
        format!(
            "idioma={}\nmicrofono={}\nsalida={}\nvoz_grave={}\nsincronia_ms={}\ncorreccion={:.3}\nvolumen_pista={:.3}\nvolumen_voz={:.3}\noirme={}\n",
            self.language.map_or("", Language::code),
            self.input.as_deref().unwrap_or(""),
            self.output.as_deref().unwrap_or(""),
            yes_no(self.low_voice),
            self.sync_ms,
            self.speed,
            self.track_volume,
            self.voice_volume,
            yes_no(self.monitor),
        )
    }

    pub fn load() -> Settings {
        folder()
            .and_then(|folder| std::fs::read_to_string(folder.join("ajustes.txt")).ok())
            .map(|text| Settings::parse(&text))
            .unwrap_or_default()
    }

    /// Saves them; a failure only means they are not remembered next time.
    pub fn save(&self) {
        if let Some(folder) = folder() {
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(folder.join("ajustes.txt"), self.to_text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_reads_back_the_same() {
        let settings = Settings {
            language: Some(Language::Korean),
            input: Some("Micrófono (USB)".into()),
            output: None,
            low_voice: true,
            sync_ms: -25,
            speed: 0.25,
            track_volume: 0.5,
            voice_volume: 1.25,
            monitor: true,
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn nonsense_falls_back_to_the_defaults() {
        let settings =
            Settings::parse("idioma=xx\ncorreccion=muchisima\nsincronia_ms=99999\nbasura");
        assert_eq!(settings.language, None);
        assert_eq!(settings.speed, 0.5);
        assert_eq!(settings.sync_ms, 300);
    }
}
