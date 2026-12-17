#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod images;
mod markup;
mod model;
mod storage;
mod theme;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo5.ico"))
        .expect("Icono de ClonNotes inválido");
    let options = eframe::NativeOptions {
        #[cfg(windows)]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::windows::EventLoopBuilderExtWindows;
            builder.with_msg_hook(images::observe_paste);
        })),
        viewport: egui::ViewportBuilder::default()
            .with_title("ClonNotes")
            .with_icon(icon)
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([720.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ClonNotes",
        options,
        Box::new(|cc| Ok(Box::new(app::NotesApp::new(cc)))),
    )
}
