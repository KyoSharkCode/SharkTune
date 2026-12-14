//! Look of SharkTune: the "Marea Profunda" theme of SharkCut.
//!
//! Neutral charcoal greys with a very slight blue tint, and the brand only in
//! accents (focus, selection, the main action). The values are the ones of
//! `Theme.qml` in SharkCut, so the applications look like one family.

use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};

use sharktune::i18n::Language;

// Surfaces, from deepest to most raised.
pub const FONDO: Color32 = Color32::from_rgb(0x14, 0x16, 0x1C);
pub const PANEL: Color32 = Color32::from_rgb(0x1B, 0x1E, 0x26);
pub const PANEL_ELEVADO: Color32 = Color32::from_rgb(0x23, 0x27, 0x33);
pub const BORDE: Color32 = Color32::from_rgb(0x2C, 0x31, 0x40);

// Text (never pure white: easier on the eyes).
pub const TEXTO: Color32 = Color32::from_rgb(0xE6, 0xE8, 0xEE);
pub const TEXTO_SECUNDARIO: Color32 = Color32::from_rgb(0x9A, 0xA3, 0xB5);
pub const TEXTO_DESACTIVADO: Color32 = Color32::from_rgb(0x5F, 0x67, 0x78);

/// Around the waveform: almost black and neutral, the content rules.
pub const VISOR_FONDO: Color32 = Color32::from_rgb(0x0B, 0x0C, 0x10);

// Accents derived from the brand, with restrained saturation.
pub const ACENTO: Color32 = Color32::from_rgb(0x4F, 0xC3, 0xD1);
/// The most important indicator: the playhead (pure Bioluz).
pub const CABEZAL: Color32 = Color32::from_rgb(0x6F, 0xE3, 0xF0);

// States.
pub const OK: Color32 = Color32::from_rgb(0x4F, 0xBF, 0x8F);
pub const AVISO: Color32 = Color32::from_rgb(0xE0, 0xB4, 0x40);
/// Applications in early access.
pub const ANTICIPADO: Color32 = Color32::from_rgb(0xBD, 0xB0, 0xE6);
pub const ERROR: Color32 = Color32::from_rgb(0xD0, 0x46, 0x5F);
/// Behind a dialog: black at 60 %.
pub const VELO: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 0x99);

// Measures.
pub const RADIO: f32 = 6.0;
pub const TAM_TEXTO: f32 = 13.0;
pub const TAM_TEXTO_PEQUENO: f32 = 11.0;
pub const TAM_TITULO: f32 = 18.0;

const BOLD: &str = "negrita";

/// Running text.
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Bold text: names, headings, labels.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// The font of the system (Segoe UI on Windows, as in SharkCut), if it is
/// there: the first file of the list that can be read.
fn system_font(files: &[&str]) -> Option<Vec<u8>> {
    files.iter().find_map(|file| std::fs::read(file).ok())
}

/// A font of Windows for the languages Segoe UI does not cover.
fn cjk_font(windows: &str, language: Language) -> Option<Vec<u8>> {
    let files: &[&str] = match language {
        Language::Japanese => &["YuGothR.ttc", "YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
        Language::Korean => &["malgun.ttf", "gulim.ttc"],
        Language::Chinese => &["msyh.ttc", "msyh.ttf", "simsun.ttc"],
        _ => return None,
    };
    let paths: Vec<String> = files
        .iter()
        .map(|file| format!("{windows}\\Fonts\\{file}"))
        .chain(["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_string()])
        .collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    system_font(&paths)
}

/// Sets fonts, colours and measures. Called again when the language changes, because
/// Japanese, Korean and Chinese need a font of their own behind Segoe UI.
pub fn install(ctx: &egui::Context, language: Language) {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let regular = system_font(&[
        &format!("{windows}\\Fonts\\segoeui.ttf"),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]);
    let bold = system_font(&[
        &format!("{windows}\\Fonts\\segoeuib.ttf"),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ]);

    let mut fonts = FontDefinitions::default();
    // The fonts that come with egui stay behind as a fallback.
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut family = |name: &str, bytes: Option<Vec<u8>>| {
        let mut names = fallback.clone();
        if let Some(bytes) = bytes {
            fonts
                .font_data
                .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
            names.insert(0, name.to_string());
        }
        names
    };
    let mut regular = family("sistema", regular);
    let mut bold = family("sistema-negrita", bold);
    if let Some(bytes) = cjk_font(&windows, language) {
        fonts
            .font_data
            .insert("cjk".to_string(), Arc::new(FontData::from_owned(bytes)));
        regular.insert(1.min(regular.len()), "cjk".to_string());
        bold.insert(1.min(bold.len()), "cjk".to_string());
    }
    fonts.families.insert(FontFamily::Proportional, regular);
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::dark();
        visuals.panel_fill = FONDO;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = FONDO;
        visuals.override_text_color = Some(TEXTO);
        visuals.hyperlink_color = ACENTO;
        visuals.selection.bg_fill = ACENTO.gamma_multiply(0.35);
        visuals.selection.stroke.color = TEXTO;
        visuals.window_stroke = egui::Stroke::new(1.0, BORDE);
        visuals.window_corner_radius = RADIO.into();
        visuals.menu_corner_radius = RADIO.into();
        visuals.window_shadow = egui::Shadow::NONE;
        visuals.popup_shadow = egui::Shadow::NONE;
        visuals.widgets.noninteractive.bg_stroke.color = BORDE;
        visuals.widgets.hovered.weak_bg_fill = PANEL_ELEVADO;
        visuals.widgets.active.weak_bg_fill = BORDE;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.scroll.bar_width = 8.0;
        for (text_style, font) in style.text_styles.iter_mut() {
            font.size = match text_style {
                egui::TextStyle::Small => TAM_TEXTO_PEQUENO,
                egui::TextStyle::Heading => TAM_TITULO,
                _ => TAM_TEXTO,
            };
        }
    });
}
