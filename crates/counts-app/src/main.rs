#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod theme;
mod updater;
mod views;

use app::CountsApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    updater::cleanup_old_binary();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Counts — JJ Fruits")
            .with_inner_size(egui::vec2(1280.0, 800.0))
            .with_min_inner_size(egui::vec2(960.0, 620.0)),
        ..Default::default()
    };

    eframe::run_native(
        "Counts",
        options,
        Box::new(|cc| Ok(Box::new(CountsApp::new(cc)))),
    )
}
