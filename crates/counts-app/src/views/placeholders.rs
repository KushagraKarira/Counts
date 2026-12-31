use crate::theme::Palette;
use eframe::egui::{self, RichText};

pub fn show_roadmap_module(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    bullets: &[&str],
    schema_tables: &str,
    p: Palette,
) {
    ui.label(RichText::new(title).size(22.0).strong());
    ui.label(RichText::new(subtitle).size(13.0).color(p.text_muted));
    ui.add_space(16.0);

    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(20))
        .show(ui, |ui| {
            ui.set_max_width(640.0);
            ui.label(RichText::new("Ready for Next Milestone").strong().color(p.accent));
            ui.add_space(8.0);
            for b in bullets {
                ui.label(format!("•  {b}"));
            }
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("PostgreSQL tables already provisioned: {schema_tables}"))
                    .size(12.0)
                    .color(p.text_muted)
                    .monospace(),
            );
        });
}
