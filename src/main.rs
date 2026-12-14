// Release builds on Windows run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod theme;
mod widgets;

fn main() -> eframe::Result {
    // A track can be opened straight away: "Open with SharkTune" passes its path.
    let track = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file());
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/sharktune.png"))
        .expect("icono incrustado válido");
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("SharkTune")
            .with_app_id("sharktune")
            .with_icon(icon)
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([820.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SharkTune",
        options,
        Box::new(|cc| Ok(Box::new(app::SharkTuneApp::new(cc, track)))),
    )
}
