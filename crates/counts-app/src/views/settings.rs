use crate::theme::Palette;
use crate::updater::{
    AUTHOR_URL, CURRENT_VERSION, GITHUB_REPO, RELEASES_PAGE_URL, UpdateInfo, UpdaterState,
};
use counts_core::Firm;
use counts_db::config::{AppConfig, PrinterMode, ThemeMode};
use eframe::egui::{self, RichText};
use rust_decimal::Decimal;
use std::str::FromStr;

pub enum SettingsAction {
    None,
    SaveConfig,
    SaveFirm(Firm),
    Disconnect,
    SignOut,
    TestThermalPrint,
    CheckForUpdates,
    InstallUpdate(UpdateInfo),
    RestartApp,
    OpenUrl(String),
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    config: &mut AppConfig,
    firm: &mut Firm,
    backend_label: &str,
    updater_state: &UpdaterState,
    is_root: bool,
    current_user_label: &str,
    os_theme: &str,
    p: Palette,
) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(crate::theme::bold_text(
                "Settings & Firm Profile",
                22.0,
                p.text_primary,
            ));
            ui.label(
                RichText::new(format!(
                    "Active database: {backend_label}  •  Signed in: {current_user_label}"
                ))
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Sign Out").clicked() {
                action = SettingsAction::SignOut;
            }
        });
    });

    if !is_root {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.warning_bg)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(
                        "Locked — contact the system administrator to change the database pointer, software settings, default tax/commission parameters, or install updates.",
                    )
                    .color(p.warning_fg)
                    .size(12.0),
                );
            });
    }
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                // Firm profile & default parameters
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[0], |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(330.0);
                        ui.label(crate::theme::semibold_text(
                            "Firm & Default Parameters",
                            15.0,
                            p.text_primary,
                        ));
                        ui.add_space(10.0);

                        ui.add_enabled_ui(is_root, |ui| {
                            let input_w = (ui.available_width() - 140.0).max(150.0);
                            egui::Grid::new("firm_settings_grid")
                                .num_columns(2)
                                .spacing([12.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label("Firm Name");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut firm.name)
                                            .desired_width(input_w),
                                    );
                                    ui.end_row();

                                    opt_row(ui, "Market / Yard", &mut firm.mandi_name, input_w);
                                    opt_row(ui, "Address", &mut firm.address, input_w);
                                    opt_row(ui, "City", &mut firm.city, input_w);
                                    opt_row(ui, "Phone", &mut firm.phone, input_w);
                                    opt_row(ui, "License No.", &mut firm.license_no, input_w);
                                    opt_row(ui, "GSTIN", &mut firm.gstin, input_w);

                                    ui.label("Default Commission (%)");
                                    dec_input(ui, &mut firm.default_arhat_pct, 110.0);
                                    ui.end_row();

                                    ui.label("Default Market Fee (%)");
                                    dec_input(ui, &mut firm.default_mandi_tax_pct, 110.0);
                                    ui.end_row();
                                });

                            ui.add_space(12.0);
                            if ui
                                .add(crate::theme::primary_button("Save Firm Profile", p))
                                .clicked()
                            {
                                action = SettingsAction::SaveFirm(firm.clone());
                            }
                        });
                    });

                // Workstation, DB pointer & printer config
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(330.0);
                        ui.label(crate::theme::semibold_text(
                            "Workstation, Printing & DB Pointer",
                            15.0,
                            p.text_primary,
                        ));
                        ui.add_space(10.0);

                        ui.add_enabled_ui(is_root, |ui| {
                            let input_w = (ui.available_width() - 140.0).max(150.0);
                            egui::Grid::new("ws_settings_grid")
                                .num_columns(2)
                                .spacing([12.0, 10.0])
                                .show(ui, |ui| {
                                    ui.label("Counter / PC Label");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut config.workstation_label)
                                            .desired_width(input_w),
                                    );
                                    ui.end_row();

                                    ui.label("Thermal Paper");
                                    ui.horizontal_wrapped(|ui| {
                                        egui::ComboBox::from_id_salt("thermal_width_sel")
                                            .width((input_w - 110.0).max(115.0))
                                            .selected_text(format!("{} mm", config.thermal_width_mm))
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut config.thermal_width_mm,
                                                    58,
                                                    "58 mm (32 cols — Seznik DEV)",
                                                );
                                                ui.selectable_value(
                                                    &mut config.thermal_width_mm,
                                                    80,
                                                    "80 mm (48 cols)",
                                                );
                                            });
                                        if ui
                                            .small_button("Seznik DEV")
                                            .on_hover_text("Apply recommended preset: 58mm, manual tear, OS Queue")
                                            .clicked()
                                        {
                                            config.thermal_width_mm = 58;
                                            config.printer_mode = PrinterMode::SystemQueue;
                                            config.printer_auto_cut = false;
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("Printer Mode");
                                    egui::ComboBox::from_id_salt("printer_mode_sel")
                                        .width(input_w)
                                        .selected_text(config.printer_mode.label())
                                        .show_ui(ui, |ui| {
                                            for m in PrinterMode::ALL {
                                                ui.selectable_value(
                                                    &mut config.printer_mode,
                                                    m,
                                                    m.label(),
                                                );
                                            }
                                        });
                                    ui.end_row();

                                    ui.label("Printer Target");
                                    ui.vertical(|ui| {
                                        let hint = match config.printer_mode {
                                            PrinterMode::SystemQueue => {
                                                "Blank = default, or e.g. SEZNIK DEV"
                                            }
                                            PrinterMode::DevicePath => {
                                                "/dev/usb/lp0, /dev/rfcomm0, or COM3"
                                            }
                                            PrinterMode::RawTcp => "e.g. 192.168.1.50:9100",
                                            PrinterMode::SaveFile => "Not needed for file export",
                                        };
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut config.default_printer_target,
                                                )
                                                .desired_width((input_w - 64.0).max(110.0))
                                                .hint_text(hint),
                                            );
                                            let detect_id = ui.make_persistent_id("detected_printers");
                                            let mut detected: Vec<String> = ui
                                                .data_mut(|d| d.get_temp(detect_id).unwrap_or_default());
                                            if ui.small_button("Scan").clicked() {
                                                detected = counts_print::discover_thermal_printers();
                                                ui.data_mut(|d| {
                                                    d.insert_temp(detect_id, detected.clone())
                                                });
                                            }
                                            if !detected.is_empty() {
                                                egui::ComboBox::from_id_salt("printer_detected_pick")
                                                    .width(60.0)
                                                    .selected_text("Pick")
                                                    .show_ui(ui, |ui| {
                                                        for name in &detected {
                                                            ui.selectable_value(
                                                                &mut config.default_printer_target,
                                                                name.clone(),
                                                                name,
                                                            );
                                                        }
                                                    });
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Copies:").size(11.5).color(p.text_muted));
                                            let mut copies = config.printer_copies.clamp(1, 5);
                                            if ui
                                                .add(egui::DragValue::new(&mut copies).range(1..=5))
                                                .changed()
                                            {
                                                config.printer_copies = copies;
                                            }
                                            ui.checkbox(&mut config.printer_auto_cut, "Auto-cut")
                                                .on_hover_text("Leave unchecked for Seznik DEV (manual tear bar)");
                                            if ui.small_button("Test Print").clicked() {
                                                action = SettingsAction::TestThermalPrint;
                                            }
                                        });
                                    });
                                    ui.end_row();

                                    ui.label("Appearance");
                                    ui.vertical(|ui| {
                                        egui::ComboBox::from_id_salt("theme_mode_sel")
                                            .width(input_w)
                                            .selected_text(config.theme_mode.label())
                                            .show_ui(ui, |ui| {
                                                for mode in ThemeMode::ALL {
                                                    ui.selectable_value(
                                                        &mut config.theme_mode,
                                                        mode,
                                                        mode.label(),
                                                    );
                                                }
                                            });
                                        if config.theme_mode == ThemeMode::Auto {
                                            ui.label(
                                                RichText::new(format!("Detected OS: {os_theme}"))
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                            );
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("DB Pointer");
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}:{}/{}",
                                                config.host, config.port, config.database
                                            ))
                                            .size(11.5)
                                            .color(p.text_muted),
                                        );
                                        ui.checkbox(
                                            &mut config.auto_connect,
                                            "Auto-connect on startup",
                                        );
                                        if config.saved_db_password.is_some()
                                            && ui.small_button("Clear saved DB password").clicked()
                                        {
                                            config.saved_db_password = None;
                                            config.remember_db_password = false;
                                            action = SettingsAction::SaveConfig;
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("Updates");
                                    ui.vertical(|ui| {
                                        ui.checkbox(
                                            &mut config.auto_check_updates,
                                            "Auto-check on startup",
                                        );
                                        ui.checkbox(
                                            &mut config.auto_download_updates,
                                            "Auto-download updates in background",
                                        );
                                    });
                                    ui.end_row();
                                });

                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(crate::theme::primary_button(
                                        "Save Workstation Settings",
                                        p,
                                    ))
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
            });

            ui.add_space(14.0);

            // Updates & About card
            egui::Frame::new()
                .fill(p.bg_card)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(crate::theme::semibold_text(
                                "Updates & About Counts",
                                15.0,
                                p.text_primary,
                            ));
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
                        if is_root
                            && info.asset_url.is_some()
                            && ui
                                .add(
                                    crate::theme::primary_button("Download & Install", p),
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
                            .add(crate::theme::filled_button("Restart Now", p.inflow))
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
        });

    action
}

fn dec_input(ui: &mut egui::Ui, value: &mut Decimal, width: f32) {
    let mut num = value.to_string().parse::<f64>().unwrap_or(0.0);
    let resp = ui.add_sized(
        [width, 22.0],
        egui::DragValue::new(&mut num)
            .range(0.0..=100.0)
            .speed(0.1)
            .fixed_decimals(2)
            .suffix(" %"),
    );
    if resp.changed()
        && let Ok(parsed) = Decimal::from_str(&format!("{num:.2}"))
    {
        *value = parsed;
    }
}

fn opt_row(ui: &mut egui::Ui, label: &str, value: &mut Option<String>, width: f32) {
    ui.label(label);
    let mut buf = value.clone().unwrap_or_default();
    if ui
        .add(egui::TextEdit::singleline(&mut buf).desired_width(width))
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
