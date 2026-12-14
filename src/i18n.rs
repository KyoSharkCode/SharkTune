//! The language of the interface: the six languages of the Shark family.
//!
//! Every text has a key and its six translations side by side, in the table at the end
//! of this file: `t(T::OpenTrack)`. A `{}` in a text is filled in with `tf`.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Spanish = 0,
    English = 1,
    Japanese = 2,
    German = 3,
    Korean = 4,
    Chinese = 5,
}

impl Language {
    pub const ALL: [Language; 6] = [
        Language::Spanish,
        Language::English,
        Language::Japanese,
        Language::German,
        Language::Korean,
        Language::Chinese,
    ];

    pub fn code(self) -> &'static str {
        ["es", "en", "ja", "de", "ko", "zh"][self as usize]
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Language::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    /// The name of the language in itself, as it is shown in the settings.
    pub fn name(self) -> &'static str {
        ["Español", "English", "日本語", "Deutsch", "한국어", "中文"][self as usize]
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn language() -> Language {
    Language::ALL[CURRENT.load(Ordering::Relaxed) as usize % 6]
}

pub fn set_language(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

/// The language of Windows if it is one of the six, English otherwise.
pub fn system_language() -> Language {
    #[cfg(windows)]
    let primary = {
        // SAFETY: a call without arguments that only reads a setting.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        // The low ten bits of a language identifier are the language itself.
        match id & 0x3FF {
            0x0A => "es",
            0x11 => "ja",
            0x07 => "de",
            0x12 => "ko",
            0x04 => "zh",
            _ => "en",
        }
    };
    #[cfg(not(windows))]
    let primary = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .map(|value| value.chars().take(2).collect::<String>())
        .unwrap_or_default();
    Language::from_code(&primary).unwrap_or(Language::English)
}

/// The name of pitch class `class` (C = 0) in the current language.
pub fn note_name(class: i32) -> &'static str {
    const SOLFEGE: [&str; 12] = [
        "Do", "Do♯", "Re", "Re♯", "Mi", "Fa", "Fa♯", "Sol", "Sol♯", "La", "La♯", "Si",
    ];
    const GERMAN: [&str; 12] = [
        "C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "Ais", "H",
    ];
    const LETTERS: [&str; 12] = [
        "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
    ];
    let class = class.rem_euclid(12) as usize;
    match language() {
        Language::Spanish => SOLFEGE[class],
        Language::German => GERMAN[class],
        _ => LETTERS[class],
    }
}

/// The name of a black key written with a flat (D♭ rather than C♯), as some keys are.
fn flat_name(class: usize) -> &'static str {
    match (language(), class) {
        (Language::Spanish, 1) => "Re♭",
        (Language::Spanish, 3) => "Mi♭",
        (Language::Spanish, 8) => "La♭",
        (Language::Spanish, 10) => "Si♭",
        (Language::German, 1) => "Des",
        (Language::German, 3) => "Es",
        (Language::German, 8) => "As",
        (Language::German, 10) => "B",
        (_, 1) => "D♭",
        (_, 3) => "E♭",
        (_, 8) => "A♭",
        (_, 10) => "B♭",
        _ => note_name(class as i32),
    }
}

/// A note with its octave, as in "La4" or "A4" (MIDI 69).
pub fn note_with_octave(midi: i32) -> String {
    format!("{}{}", note_name(midi), midi.div_euclid(12) - 1)
}

/// The name of a key: "La menor", "A minor", "a-Moll"…
pub fn key_name(key: crate::scale::Key) -> String {
    use crate::scale::Mode;
    // Keys are written as musicians write them: E♭ major, but C♯ minor.
    let flat = match key.mode {
        Mode::Major => [1, 3, 8, 10].contains(&key.tonic),
        _ => [3, 10].contains(&key.tonic),
    };
    let note = if flat {
        flat_name(key.tonic as usize)
    } else {
        note_name(key.tonic as i32)
    };
    match key.mode {
        Mode::Major => tf(T::MajorKey, &[note]),
        Mode::Minor => tf(T::MinorKey, &[note]),
        Mode::Chromatic => t(T::ChromaticKey).to_string(),
    }
}

/// Like [`t`], putting each of `values` in place of the next `{}`.
pub fn tf(key: T, values: &[&str]) -> String {
    let mut text = String::new();
    let mut values = values.iter();
    let mut rest = t(key);
    while let Some(at) = rest.find("{}") {
        text.push_str(&rest[..at]);
        text.push_str(values.next().copied().unwrap_or(""));
        rest = &rest[at + 2..];
    }
    text + rest
}

macro_rules! texts {
    ($($key:ident => [$es:expr, $en:expr, $ja:expr, $de:expr, $ko:expr, $zh:expr $(,)?]),* $(,)?) => {
        /// The texts of the interface.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum T { $($key),* }

        /// The text in the current language.
        pub fn t(key: T) -> &'static str {
            let index = language() as usize;
            match key { $(T::$key => [$es, $en, $ja, $de, $ko, $zh][index]),* }
        }

        #[cfg(test)]
        const EVERY_TEXT: &[T] = &[$(T::$key),*];
    };
}

texts! {
    EarlyAccess => ["Acceso anticipado", "Early access", "早期アクセス", "Vorabversion", "앞서 해보기", "抢先体验"],
    Settings => ["Ajustes", "Settings", "設定", "Einstellungen", "설정", "设置"],
    ChooseTrack => ["Elige una pista para empezar", "Choose a track to begin", "トラックを選んで始めましょう", "Wähle eine Spur, um zu beginnen", "트랙을 골라 시작하세요", "选择一首伴奏开始"],
    ChooseTrackHint => [
        "MP3, WAV, FLAC u OGG. SharkTune encuentra su tonalidad sola y ajusta tu voz a ella.",
        "MP3, WAV, FLAC or OGG. SharkTune finds its key by itself and tunes your voice to it.",
        "MP3・WAV・FLAC・OGG に対応。SharkTune がキーを自動で見つけ、声をそのキーに合わせます。",
        "MP3, WAV, FLAC oder OGG. SharkTune erkennt die Tonart selbst und stimmt deine Stimme darauf ab.",
        "MP3, WAV, FLAC, OGG를 지원해요. SharkTune이 조를 스스로 찾아 목소리를 맞춰 줘요.",
        "支持 MP3、WAV、FLAC 和 OGG。SharkTune 会自动找出调性，并把你的声音调到这个调上。",
    ],
    OpenTrack => ["Abrir pista", "Open track", "トラックを開く", "Spur öffnen", "트랙 열기", "打开伴奏"],
    ChangeTrack => ["Cambiar pista", "Change track", "トラックを変更", "Spur wechseln", "트랙 바꾸기", "更换伴奏"],
    AudioFiles => ["Audio", "Audio", "オーディオ", "Audio", "오디오", "音频"],
    Reading => ["Leyendo la pista y buscando su tonalidad…", "Reading the track and finding its key…", "トラックを読み込み、キーを探しています…", "Spur wird gelesen und die Tonart gesucht …", "트랙을 읽고 조를 찾는 중…", "正在读取伴奏并寻找调性…"],
    ErrOpen => ["No se pudo abrir el archivo: {}", "The file could not be opened: {}", "ファイルを開けませんでした: {}", "Die Datei konnte nicht geöffnet werden: {}", "파일을 열 수 없어요: {}", "无法打开文件：{}"],
    ErrFormat => [
        "Ese archivo no es un audio que SharkTune sepa leer. Prueba con un MP3 o un WAV.",
        "That file is not audio SharkTune can read. Try an MP3 or a WAV.",
        "SharkTune では読めない形式です。MP3 か WAV を試してください。",
        "Diese Datei kann SharkTune nicht lesen. Versuche es mit MP3 oder WAV.",
        "SharkTune이 읽을 수 없는 파일이에요. MP3나 WAV로 해 보세요.",
        "SharkTune 无法读取这个文件。请试试 MP3 或 WAV。",
    ],
    ErrEmpty => ["El archivo no tiene sonido.", "The file has no sound in it.", "ファイルに音が入っていません。", "Die Datei enthält keinen Ton.", "파일에 소리가 없어요.", "这个文件里没有声音。"],
    KeyCaption => ["Tonalidad", "Key", "キー", "Tonart", "조", "调性"],
    Detected => ["Detectada", "Detected", "自動検出", "Erkannt", "자동 감지", "自动识别"],
    ChosenByYou => ["Elegida por ti", "Chosen by you", "手動で選択", "Von dir gewählt", "직접 선택", "手动选择"],
    MajorKey => ["{} mayor", "{} major", "{} メジャー", "{}-Dur", "{} 장조", "{} 大调"],
    MinorKey => ["{} menor", "{} minor", "{} マイナー", "{}-Moll", "{} 단조", "{} 小调"],
    ChromaticKey => ["Cromática (todas las notas)", "Chromatic (every note)", "クロマチック（全音）", "Chromatisch (alle Töne)", "크로매틱 (모든 음)", "半音阶（所有音）"],
    ModeMajor => ["Mayor", "Major", "メジャー", "Dur", "장조", "大调"],
    ModeMinor => ["Menor", "Minor", "マイナー", "Moll", "단조", "小调"],
    ModeChromatic => ["Cromática", "Chromatic", "クロマチック", "Chromatisch", "크로매틱", "半音阶"],
    KeyHint => [
        "Las teclas iluminadas son las notas a las que se ajusta tu voz.",
        "The lit keys are the notes your voice is tuned to.",
        "光っている鍵盤が、声を合わせる音です。",
        "Die leuchtenden Tasten sind die Töne, auf die deine Stimme gestimmt wird.",
        "불이 켜진 건반이 목소리를 맞추는 음이에요.",
        "亮起的琴键就是你的声音会被校准到的音。",
    ],
    AlsoFits => ["¿No te encaja? Prueba:", "Doesn't sound right? Try:", "しっくりこない？ こちらも:", "Passt nicht? Versuche:", "어색한가요? 이것도 해 보세요:", "听着不对？试试："],
    BackToDetected => ["Volver a la detectada", "Back to the detected one", "検出したキーに戻す", "Zurück zur erkannten", "감지된 조로 돌아가기", "恢复自动识别的调性"],
    Play => ["Reproducir (Espacio)", "Play (Space)", "再生 (Space)", "Abspielen (Leertaste)", "재생 (Space)", "播放（空格）"],
    Pause => ["Pausa (Espacio)", "Pause (Space)", "一時停止 (Space)", "Pause (Leertaste)", "일시 정지 (Space)", "暂停（空格）"],
    Rewind => ["Volver al principio (Inicio)", "Back to the start (Home)", "最初に戻る (Home)", "Zum Anfang (Pos1)", "처음으로 (Home)", "回到开头（Home）"],
    RecordTip => ["Grabar tu voz desde aquí (R)", "Record your voice from here (R)", "ここから声を録音 (R)", "Stimme ab hier aufnehmen (R)", "여기부터 목소리 녹음 (R)", "从这里开始录音（R）"],
    StopRecordTip => ["Terminar la grabación (R)", "Finish recording (R)", "録音を終える (R)", "Aufnahme beenden (R)", "녹음 끝내기 (R)", "结束录音（R）"],
    Recording => ["Grabando", "Recording", "録音中", "Aufnahme", "녹음 중", "录音中"],
    NoTake => ["Aún no has grabado tu voz.", "You haven't recorded your voice yet.", "まだ声を録音していません。", "Du hast deine Stimme noch nicht aufgenommen.", "아직 목소리를 녹음하지 않았어요.", "你还没有录下自己的声音。"],
    ClearTake => ["Borrar la voz", "Delete the voice", "声を消す", "Stimme löschen", "목소리 지우기", "删除人声"],
    Autotune => ["Autotune", "Autotune", "オートチューン", "Autotune", "오토튠", "自动修音"],
    TuneOn => ["Corregir la afinación", "Correct the pitch", "音程を補正する", "Tonhöhe korrigieren", "음정 보정", "校正音准"],
    Correction => ["Corrección", "Correction", "補正の強さ", "Korrektur", "보정", "校正"],
    Natural => ["Natural", "Natural", "ナチュラル", "Natürlich", "자연스럽게", "自然"],
    Robotic => ["Robótica", "Robotic", "ロボット風", "Roboterhaft", "로봇처럼", "机械感"],
    Monitor => ["Oírme mientras canto", "Hear myself while singing", "歌いながら自分の声を聴く", "Mich beim Singen hören", "노래하면서 내 목소리 듣기", "唱歌时监听自己"],
    MonitorHint => [
        "Usa auriculares: con altavoces, la pista se cuela en el micro y puede acoplarse.",
        "Use headphones: with speakers the track leaks into the mic and may howl.",
        "ヘッドホンを使ってください。スピーカーだと伴奏がマイクに入り、ハウリングすることがあります。",
        "Nutze Kopfhörer: Mit Lautsprechern gelangt die Spur ins Mikrofon und kann rückkoppeln.",
        "헤드폰을 쓰세요. 스피커로 들으면 반주가 마이크에 들어가 하울링이 날 수 있어요.",
        "请戴耳机：用音箱的话，伴奏会漏进麦克风，还可能啸叫。",
    ],
    YourVoice => ["Tu voz", "Your voice", "あなたの声", "Deine Stimme", "내 목소리", "你的声音"],
    Silent => ["Canta algo…", "Sing something…", "何か歌ってみて…", "Sing etwas …", "뭔가 불러 보세요…", "唱点什么吧…"],
    Flat => ["un poco bajo", "a bit flat", "少し低め", "etwas zu tief", "조금 낮음", "有点偏低"],
    Sharp => ["un poco alto", "a bit sharp", "少し高め", "etwas zu hoch", "조금 높음", "有点偏高"],
    InTune => ["afinado", "in tune", "ぴったり", "sauber", "정확함", "很准"],
    MixCaption => ["Mezcla", "Mix", "ミックス", "Mischung", "믹스", "混音"],
    TrackVolume => ["Pista", "Track", "伴奏", "Spur", "반주", "伴奏"],
    VoiceVolume => ["Voz", "Voice", "ボーカル", "Stimme", "목소리", "人声"],
    Export => ["Exportar canción", "Export song", "曲を書き出す", "Song exportieren", "노래 내보내기", "导出歌曲"],
    ExportHint => ["Guarda la pista y tu voz afinada en un MP3 o un WAV.", "Saves the track and your tuned voice as an MP3 or a WAV.", "伴奏と補正した声を MP3 または WAV で保存します。", "Speichert die Spur und deine gestimmte Stimme als MP3 oder WAV.", "반주와 보정된 목소리를 MP3나 WAV로 저장해요.", "把伴奏和校正后的人声保存为 MP3 或 WAV。"],
    Exporting => ["Exportando…", "Exporting…", "書き出し中…", "Wird exportiert …", "내보내는 중…", "正在导出…"],
    Saved => ["Canción guardada en {}", "Song saved to {}", "曲を保存しました: {}", "Song gespeichert unter {}", "노래를 저장했어요: {}", "歌曲已保存到 {}"],
    SaveFailed => ["No se pudo guardar la canción: {}", "The song could not be saved: {}", "曲を保存できませんでした: {}", "Der Song konnte nicht gespeichert werden: {}", "노래를 저장할 수 없어요: {}", "无法保存歌曲：{}"],
    Mp3Failed => ["no se pudo crear el MP3; prueba a guardarla como WAV", "the MP3 could not be made; try saving it as WAV", "MP3 を作れませんでした。WAV で保存してみてください", "die MP3 ließ sich nicht erstellen; speichere sie als WAV", "MP3를 만들 수 없어요. WAV로 저장해 보세요", "无法生成 MP3，请尝试保存为 WAV"],
    OpenFolder => ["Abrir carpeta", "Open folder", "フォルダーを開く", "Ordner öffnen", "폴더 열기", "打开文件夹"],
    NoOutput => [
        "No hay nada por donde sonar. Conecta unos auriculares o altavoces y pulsa Reintentar.",
        "There is nothing to play sound on. Plug in headphones or speakers and press Retry.",
        "音を出す機器がありません。ヘッドホンかスピーカーをつないで「再試行」を押してください。",
        "Kein Gerät zur Tonausgabe. Schließe Kopfhörer oder Lautsprecher an und tippe auf Erneut versuchen.",
        "소리를 낼 장치가 없어요. 헤드폰이나 스피커를 연결하고 다시 시도를 누르세요.",
        "没有可以发声的设备。请接上耳机或音箱，然后点“重试”。",
    ],
    OutputFailed => ["No se pudo abrir la salida de sonido: {}", "The sound output could not be opened: {}", "音声出力を開けませんでした: {}", "Die Tonausgabe ließ sich nicht öffnen: {}", "소리 출력을 열 수 없어요: {}", "无法打开声音输出：{}"],
    NoMic => ["No se encuentra ningún micrófono: puedes escuchar, pero no grabar.", "No microphone found: you can listen, but not record.", "マイクが見つかりません。再生はできますが、録音はできません。", "Kein Mikrofon gefunden: Du kannst hören, aber nicht aufnehmen.", "마이크가 없어요. 들을 수는 있지만 녹음은 안 돼요.", "找不到麦克风：可以播放，但不能录音。"],
    MicFailed => ["No se pudo abrir el micrófono: {}", "The microphone could not be opened: {}", "マイクを開けませんでした: {}", "Das Mikrofon ließ sich nicht öffnen: {}", "마이크를 열 수 없어요: {}", "无法打开麦克风：{}"],
    DeviceLost => ["Se ha desconectado un dispositivo de sonido.", "A sound device was disconnected.", "オーディオ機器が切断されました。", "Ein Audiogerät wurde getrennt.", "오디오 장치 연결이 끊겼어요.", "有音频设备断开了。"],
    Retry => ["Reintentar", "Retry", "再試行", "Erneut versuchen", "다시 시도", "重试"],
    Overflow => [
        "Se perdió un trozo de la grabación porque el equipo iba muy cargado. Prueba a grabar de nuevo.",
        "A bit of the recording was lost because the computer was very busy. Try recording again.",
        "パソコンの負荷が高く、録音の一部が失われました。もう一度録音してみてください。",
        "Ein Stück der Aufnahme ging verloren, weil der Computer sehr ausgelastet war. Nimm noch einmal auf.",
        "컴퓨터가 너무 바빠서 녹음 일부가 사라졌어요. 다시 녹음해 보세요.",
        "电脑太忙，丢失了一小段录音。请再录一次。",
    ],
    Language => ["Idioma", "Language", "言語", "Sprache", "언어", "语言"],
    Microphone => ["Micrófono", "Microphone", "マイク", "Mikrofon", "마이크", "麦克风"],
    Output => ["Salida (auriculares)", "Output (headphones)", "出力（ヘッドホン）", "Ausgabe (Kopfhörer)", "출력 (헤드폰)", "输出（耳机）"],
    SystemDefault => ["El de Windows", "Windows default", "Windows の既定", "Windows-Standard", "Windows 기본값", "Windows 默认"],
    LowVoice => ["Mi voz es muy grave", "My voice is very low", "声がとても低い", "Meine Stimme ist sehr tief", "목소리가 아주 낮아요", "我的声音很低沉"],
    LowVoiceHint => [
        "Hace que el autotune siga notas más graves, a cambio de un poco más de retraso al oírte.",
        "Lets the autotune follow lower notes, at the cost of a little more delay when you hear yourself.",
        "より低い音まで補正しますが、自分の声のモニターが少し遅れます。",
        "Das Autotune folgt auch tieferen Tönen, dafür hörst du dich etwas später.",
        "더 낮은 음까지 따라가지만, 내 목소리가 조금 더 늦게 들려요.",
        "让自动修音能跟上更低的音，但监听时的延迟会稍微变长。",
    ],
    Sync => ["Sincronía de la voz", "Voice timing", "声のタイミング", "Timing der Stimme", "목소리 싱크", "人声对齐"],
    SyncHint => [
        "Si al escuchar lo grabado tu voz va adelantada o retrasada respecto a la pista, corrígelo aquí y vuelve a grabar.",
        "If, when you play it back, your voice is early or late against the track, adjust it here and record again.",
        "再生したとき声が伴奏より早い・遅い場合は、ここで調整して録音し直してください。",
        "Wenn deine Stimme beim Abspielen vor oder hinter der Spur liegt, stell es hier ein und nimm neu auf.",
        "다시 들었을 때 목소리가 반주보다 빠르거나 느리면 여기서 맞추고 다시 녹음하세요.",
        "回放时如果人声比伴奏早或晚，在这里调整后重新录音。",
    ],
    Delay => ["Retraso al oírte: {} ms", "Delay when hearing yourself: {} ms", "モニターの遅れ: {} ms", "Verzögerung beim Mithören: {} ms", "모니터 지연: {} ms", "监听延迟：{} 毫秒"],
    About => ["Acerca de", "About", "このアプリについて", "Über", "정보", "关于"],
    Version => ["Versión {}", "Version {}", "バージョン {}", "Version {}", "버전 {}", "版本 {}"],
    Tagline => ["Canta sobre tus pistas con autotune a su tonalidad.", "Sing over your tracks with autotune set to their key.", "トラックに合わせ、キーに沿ったオートチューンで歌おう。", "Sing zu deinen Spuren mit Autotune in ihrer Tonart.", "트랙의 조에 맞춘 오토튠으로 노래하세요.", "跟着伴奏唱歌，自动修音对准它的调。"],
    Legal => [
        "Software libre bajo la licencia GPL 3.0. El nombre, el logotipo y el icono son marca de KyoSumiVT y no están cubiertos por la GPL.",
        "Free software under the GPL 3.0 license. The name, logo and icon are trademarks of KyoSumiVT and are not covered by the GPL.",
        "GPL 3.0 ライセンスのフリーソフトウェアです。名前・ロゴ・アイコンは KyoSumiVT の商標で、GPL の対象外です。",
        "Freie Software unter der GPL 3.0. Name, Logo und Symbol sind Marken von KyoSumiVT und fallen nicht unter die GPL.",
        "GPL 3.0 라이선스의 자유 소프트웨어예요. 이름, 로고, 아이콘은 KyoSumiVT의 상표이며 GPL에 포함되지 않아요.",
        "本软件为 GPL 3.0 许可下的自由软件。名称、标志和图标是 KyoSumiVT 的商标，不在 GPL 范围内。",
    ],
    Credits => ["Hecha con egui, cpal, Symphonia, LAME, RustFFT y hound.", "Made with egui, cpal, Symphonia, LAME, RustFFT and hound.", "egui・cpal・Symphonia・LAME・RustFFT・hound を使用しています。", "Erstellt mit egui, cpal, Symphonia, LAME, RustFFT und hound.", "egui, cpal, Symphonia, LAME, RustFFT, hound로 만들었어요.", "使用 egui、cpal、Symphonia、LAME、RustFFT 和 hound 制作。"],
    Licenses => ["Licencias", "Licenses", "ライセンス", "Lizenzen", "라이선스", "许可证"],
    SourceCode => ["Código", "Source code", "ソースコード", "Quellcode", "소스 코드", "源代码"],
    Close => ["Cerrar", "Close", "閉じる", "Schließen", "닫기", "关闭"],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_exists_in_every_language_and_keys_have_names() {
        for language in Language::ALL {
            set_language(language);
            for key in EVERY_TEXT {
                assert!(
                    !t(*key).trim().is_empty(),
                    "{key:?} is empty in {}",
                    language.code()
                );
            }
        }
        // Keys and notes, in the same test: the language is shared by the whole program.
        use crate::scale::{Key, Mode};
        set_language(Language::Spanish);
        assert_eq!(key_name(Key::new(9, Mode::Minor)), "La menor");
        assert_eq!(note_with_octave(69), "La4");
        set_language(Language::German);
        assert_eq!(key_name(Key::new(11, Mode::Major)), "H-Dur");
        set_language(Language::English);
        assert_eq!(key_name(Key::new(3, Mode::Major)), "E♭ major");
        assert_eq!(key_name(Key::new(1, Mode::Minor)), "C♯ minor");
        set_language(Language::Spanish);
    }
}
