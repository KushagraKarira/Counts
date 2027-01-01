#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod theme;
mod updater;
mod views;
mod widgets;

use app::CountsApp;
use eframe::egui;

const ICON_RGBA_64: &[u8] = include_bytes!("../assets/icons/counts-64.rgba");

fn main() -> eframe::Result<()> {
    updater::cleanup_old_binary();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Counts — Mandi Accounting")
            .with_app_id("in.counts.Counts")
            .with_icon(build_rupee_note_icon())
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

/// Loads the pre-rendered anti-aliased 64x64 RGBA Rupee note icon asset.
fn build_rupee_note_icon() -> egui::IconData {
    egui::IconData {
        rgba: ICON_RGBA_64.to_vec(),
        width: 64,
        height: 64,
    }
}
