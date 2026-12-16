#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod markup;
mod model;
mod storage;
mod theme;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ClonNotes")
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
