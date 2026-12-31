use crate::theme::Palette;
use crate::updater::{
    AUTHOR_URL, CURRENT_VERSION, GITHUB_REPO, RELEASES_PAGE_URL, UpdateInfo, UpdaterState,
};
use counts_core::Firm;
use counts_db::config::AppConfig;
use eframe::egui::{self, RichText};

pub enum SettingsAction {
    None,
    SaveConfig,
    SaveFirm(Firm),
    Disconnect,
    CheckForUpdates,
    InstallUpdate(UpdateInfo),
    RestartApp,
    OpenUrl(String),
}

pub fn show(
    ui: &mut egui::Ui,
    config: &mut AppConfig,
    firm: &mut Firm,
    backend_label: &str,
    updater_state: &UpdaterState,
    p: Palette,
) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.label(RichText::new("Settings & Firm Profile").size(22.0).strong());
    ui.label(
        RichText::new(format!("Active database: {backend_label}"))
            .size(12.0)
            .color(p.text_muted),
    );
    ui.add_space(12.0);

    ui.horizontal_top(|ui| {
        // Firm profile
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(420.0);
                ui.label(RichText::new("Firm & Mandi Details").strong().size(15.0));
                ui.add_space(8.0);

                egui::Grid::new("firm_settings_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Firm Name");
                        ui.add(egui::TextEdit::singleline(&mut firm.name).desired_width(240.0));
                        ui.end_row();

                        opt_row(ui, "Mandi / Yard", &mut firm.mandi_name);
                        opt_row(ui, "Address", &mut firm.address);
                        opt_row(ui, "City", &mut firm.city);
                        opt_row(ui, "Phone", &mut firm.phone);
                        opt_row(ui, "APMC License", &mut firm.license_no);
                        opt_row(ui, "GSTIN", &mut firm.gstin);
                    });

                ui.add_space(12.0);
                if ui
                    .add(egui::Button::new("Save Firm Profile").fill(p.accent))
                    .clicked()
                {
                    action = SettingsAction::SaveFirm(firm.clone());
                }
            });

        ui.add_space(12.0);

        // Workstation & printer config
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(380.0);
                ui.label(
                    RichText::new("Workstation & Printing")
                        .strong()
                        .size(15.0),
                );
                ui.add_space(8.0);

                egui::Grid::new("ws_settings_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Operator Name");
                        ui.add(
                            egui::TextEdit::singleline(&mut config.operator_name)
                                .desired_width(210.0),
                        );
                        ui.end_row();

                        ui.label("Counter / PC Label");
                        ui.add(
                            egui::TextEdit::singleline(&mut config.workstation_label)
                                .desired_width(210.0),
                        );
                        ui.end_row();

                        ui.label("Thermal Paper");
                        egui::ComboBox::from_id_salt("thermal_width_sel")
                            .selected_text(format!("{} mm", config.thermal_width_mm))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut config.thermal_width_mm,
                                    58,
                                    "58 mm (32 cols)",
                                );
                                ui.selectable_value(
                                    &mut config.thermal_width_mm,
                                    80,
                                    "80 mm (48 cols)",
                                );
                            });
                        ui.end_row();

                        ui.label("Theme");
                        ui.checkbox(&mut config.dark_mode, "Dark mode");
                        ui.end_row();

                        ui.label("Updates");
                        ui.checkbox(&mut config.auto_check_updates, "Auto-check on startup");
                        ui.end_row();
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("Save Workstation Settings").fill(p.accent))
                        .clicked()
                    {
                        action = SettingsAction::SaveConfig;
                    }
                    if ui.button("Switch DB / Disconnect").clicked() {
                        action = SettingsAction::Disconnect;
                    }
                });
            });
    });

    ui.add_space(14.0);

    // Updates & About card
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(812.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Updates & About Counts").strong().size(15.0));
                    ui.label(
                        RichText::new(format!(
                            "Installed version: v{CURRENT_VERSION}  •  Source: github.com/{GITHUB_REPO}"
                        ))
                        .size(12.0)
                        .color(p.text_muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Releases Page").clicked() {
                        action = SettingsAction::OpenUrl(RELEASES_PAGE_URL.to_string());
                    }
                    let checking = matches!(
                        updater_state,
                        UpdaterState::Checking | UpdaterState::Downloading { .. }
                    );
                    if ui
                        .add_enabled(!checking, egui::Button::new("Check for Updates"))
                        .clicked()
                    {
                        action = SettingsAction::CheckForUpdates;
                    }
                });
            });

            ui.add_space(8.0);
            match updater_state {
                UpdaterState::Idle => {}
                UpdaterState::Checking => {
                    ui.label(RichText::new("Checking GitHub Releases...").color(p.text_muted));
                }
                UpdaterState::UpToDate => {
                    ui.label(RichText::new("You are on the latest version.").color(p.inflow));
                }
                UpdaterState::NoReleasesYet => {
                    ui.label(
                        RichText::new("No published GitHub releases yet.")
                            .color(p.text_muted),
                    );
                }
                UpdaterState::Available(info) => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Update {} is available!", info.version))
                                .strong()
                                .color(p.accent),
                        );
                        if info.asset_url.is_some()
                            && ui
                                .add(
                                    egui::Button::new(RichText::new("Download & Install").strong())
                                        .fill(p.accent),
                                )
                                .clicked()
                        {
                            action = SettingsAction::InstallUpdate(info.clone());
                        }
                        if ui.button("Open Release").clicked() {
                            action = SettingsAction::OpenUrl(info.html_url.clone());
                        }
                    });
                    if !info.notes.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(info.notes.chars().take(400).collect::<String>())
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    }
                }
                UpdaterState::Downloading { version } => {
                    ui.label(
                        RichText::new(format!(
                            "Downloading & verifying Counts {version}..."
                        ))
                        .color(p.accent),
                    );
                }
                UpdaterState::Installed { version } => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Updated to {version}. Restart to apply."
                            ))
                            .strong()
                            .color(p.inflow),
                        );
                        if ui
                            .add(egui::Button::new("Restart Now").fill(p.inflow))
                            .clicked()
                        {
                            action = SettingsAction::RestartApp;
                        }
                    });
                }
                UpdaterState::Error(err) => {
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Made by Kushagra Karira (")
                        .size(12.0)
                        .color(p.text_muted),
                );
                ui.hyperlink_to(
                    RichText::new("kushagrakarira.com").size(12.0).color(p.accent),
                    AUTHOR_URL,
                );
                ui.label(
                    RichText::new(") for JJ Fruits")
                        .size(12.0)
                        .color(p.text_muted),
                );
            });
        });

    action
}

fn opt_row(ui: &mut egui::Ui, label: &str, value: &mut Option<String>) {
    ui.label(label);
    let mut buf = value.clone().unwrap_or_default();
    if ui
        .add(egui::TextEdit::singleline(&mut buf).desired_width(240.0))
        .changed()
    {
        *value = if buf.trim().is_empty() {
            None
        } else {
            Some(buf)
        };
    }
    ui.end_row();
}
