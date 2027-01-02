use crate::theme::Palette;
use crate::updater::{
    AUTHOR_URL, CURRENT_VERSION, GITHUB_REPO, RELEASES_PAGE_URL, UpdateInfo, UpdaterState,
};
use counts_core::{FinancialYear, Firm};
use counts_db::config::{AppConfig, PrinterMode, ThemeMode};
use counts_db::postgres::{BackupSummaryInfo, inspect_backup_bytes};
use eframe::egui::{self, RichText};
use rust_decimal::Decimal;
use std::str::FromStr;

#[derive(Default)]
pub struct SettingsState {
    pub confirm_close_fy: Option<FinancialYear>,
    pub confirm_restore: Option<(BackupSummaryInfo, Vec<u8>)>,
    pub restore_error: Option<String>,
}

pub enum SettingsAction {
    None,
    SaveConfig,
    SaveFirm(Firm),
    Disconnect,
    SignOut,
    TestThermalPrint,
    CloseFinancialYear(uuid::Uuid),
    BackupDatabase,
    RunAutoBackupNow,
    RestoreDatabase(Vec<u8>),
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
    financial_years: &[FinancialYear],
    state: &mut SettingsState,
    backend_label: &str,
    updater_state: &UpdaterState,
    last_auto_backup_status: Option<&str>,
    is_root: bool,
    can_admin: bool,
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
                            let input_w = (ui.available_width() - 150.0).max(140.0);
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

                            ui.add_space(14.0);
                            if ui
                                .add(crate::theme::primary_button("Save Firm Profile", p))
                                .clicked()
                            {
                                action = SettingsAction::SaveFirm(firm.clone());
                            }
                        });
                    });

                // Workstation, Appearance & DB Pointer
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(330.0);
                        ui.label(crate::theme::semibold_text(
                            "Workstation, Appearance & Database",
                            15.0,
                            p.text_primary,
                        ));
                        ui.add_space(10.0);

                        ui.add_enabled_ui(is_root, |ui| {
                            let input_w = (ui.available_width() - 140.0).max(140.0);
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

                                    ui.label("Default Login User");
                                    ui.horizontal(|ui| {
                                        let mut buf = config
                                            .default_login_username
                                            .clone()
                                            .unwrap_or_default();
                                        let field_w = if buf.is_empty() {
                                            input_w
                                        } else {
                                            (input_w - 52.0).max(100.0)
                                        };
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut buf)
                                                    .desired_width(field_w)
                                                    .hint_text("Optional (e.g. admin, rajesh)"),
                                            )
                                            .changed()
                                        {
                                            config.default_login_username =
                                                if buf.trim().is_empty() {
                                                    None
                                                } else {
                                                    Some(buf.trim().to_string())
                                                };
                                        }
                                        if config.default_login_username.is_some()
                                            && ui.small_button("Clear").clicked()
                                        {
                                            config.default_login_username = None;
                                        }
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
                                            .size(12.0)
                                            .color(p.text_primary),
                                        );
                                        ui.add_space(2.0);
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

            // Dedicated Thermal Printer card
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
                                "Thermal Printer (ESC/POS)",
                                15.0,
                                p.text_primary,
                            ));
                            ui.label(
                                RichText::new(
                                    "Configure 58mm or 80mm receipt & slip printing via OS queue, USB/COM port, or raw TCP.",
                                )
                                .size(12.0)
                                .color(p.text_muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(is_root, egui::Button::new("Test Print"))
                                .clicked()
                            {
                                action = SettingsAction::TestThermalPrint;
                            }
                        });
                    });

                    ui.add_space(10.0);
                    ui.add_enabled_ui(is_root, |ui| {
                        let input_w = (ui.available_width() - 260.0).clamp(200.0, 420.0);
                        egui::Grid::new("thermal_printer_grid")
                            .num_columns(2)
                            .spacing([14.0, 10.0])
                            .show(ui, |ui| {
                                ui.label("Paper Width");
                                egui::ComboBox::from_id_salt("thermal_width_sel")
                                    .width(220.0)
                                    .selected_text(if config.thermal_width_mm >= 80 {
                                        "80 mm (48 cols)"
                                    } else {
                                        "58 mm (32 cols)"
                                    })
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

                                ui.label("Printer Mode");
                                egui::ComboBox::from_id_salt("printer_mode_sel")
                                    .width(input_w.max(280.0))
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
                                let hint = match config.printer_mode {
                                    PrinterMode::SystemQueue => {
                                        "Blank = default, or printer queue name"
                                    }
                                    PrinterMode::DevicePath => "/dev/usb/lp0, /dev/rfcomm0, or COM3",
                                    PrinterMode::RawTcp => "e.g. 192.168.1.50:9100",
                                    PrinterMode::SaveFile => "Not needed for file export",
                                };
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut config.default_printer_target,
                                        )
                                        .desired_width(input_w)
                                        .hint_text(hint),
                                    );
                                    let detect_id = ui.make_persistent_id("detected_printers");
                                    let mut detected: Vec<String> = ui
                                        .data_mut(|d| d.get_temp(detect_id).unwrap_or_default());
                                    if ui.button("Scan").clicked() {
                                        detected = counts_print::discover_thermal_printers();
                                        ui.data_mut(|d| {
                                            d.insert_temp(detect_id, detected.clone())
                                        });
                                    }
                                    if !detected.is_empty() {
                                        egui::ComboBox::from_id_salt("printer_detected_pick")
                                            .width(140.0)
                                            .selected_text("Pick detected…")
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
                                ui.end_row();

                                ui.label("Print Options");
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Copies:").size(12.0).color(p.text_muted));
                                    let mut copies = config.printer_copies.clamp(1, 5);
                                    if ui
                                        .add(egui::DragValue::new(&mut copies).range(1..=5))
                                        .changed()
                                    {
                                        config.printer_copies = copies;
                                    }
                                    ui.add_space(8.0);
                                    ui.checkbox(&mut config.printer_auto_cut, "Auto-cut paper")
                                        .on_hover_text(
                                            "Uncheck for manual tear-bar thermal printers",
                                        );
                                });
                                ui.end_row();
                            });

                        ui.add_space(12.0);
                        if ui
                            .add(crate::theme::primary_button("Save Printer Settings", p))
                            .clicked()
                        {
                            action = SettingsAction::SaveConfig;
                        }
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
                    ui.add_enabled_ui(is_root, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .checkbox(&mut config.auto_check_updates, "Auto-check on startup")
                                .changed()
                            {
                                action = SettingsAction::SaveConfig;
                            }
                            ui.add_space(12.0);
                            if ui
                                .checkbox(
                                    &mut config.auto_download_updates,
                                    "Auto-download updates in background",
                                )
                                .changed()
                            {
                                action = SettingsAction::SaveConfig;
                            }
                        });
                    });

                    match updater_state {
                        UpdaterState::Idle => {}
                        UpdaterState::Checking => {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(14.0).color(p.accent));
                                ui.label(
                                    RichText::new("Checking GitHub Releases…").color(p.text_muted),
                                );
                            });
                        }
                        UpdaterState::UpToDate => {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "You are on the latest version (v{CURRENT_VERSION})."
                                ))
                                .color(p.inflow),
                            );
                        }
                        UpdaterState::NoReleasesYet => {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("No published GitHub releases yet.")
                                    .color(p.text_muted),
                            );
                        }
                        UpdaterState::Available(info) => {
                            ui.add_space(8.0);
                            egui::Frame::new()
                                .fill(p.bg_subtle)
                                .stroke(egui::Stroke::new(1.0, p.accent))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Update {} is available!",
                                                info.version
                                            ))
                                            .strong()
                                            .color(p.accent),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button("Open Release").clicked() {
                                                    action = SettingsAction::OpenUrl(
                                                        info.html_url.clone(),
                                                    );
                                                }
                                                if is_root
                                                    && info.asset_url.is_some()
                                                    && ui
                                                        .add(crate::theme::primary_button(
                                                            "Download & Install",
                                                            p,
                                                        ))
                                                        .clicked()
                                                {
                                                    action = SettingsAction::InstallUpdate(
                                                        info.clone(),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                    if !info.notes.is_empty() {
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    info.notes
                                                        .chars()
                                                        .take(400)
                                                        .collect::<String>(),
                                                )
                                                .size(12.0)
                                                .color(p.text_muted),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                        }
                        UpdaterState::Downloading { version } => {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(14.0).color(p.accent));
                                ui.label(
                                    RichText::new(format!(
                                        "Downloading & verifying Counts {version}…"
                                    ))
                                    .color(p.accent),
                                );
                            });
                        }
                        UpdaterState::Installed { version } => {
                            ui.add_space(8.0);
                            egui::Frame::new()
                                .fill(p.bg_subtle)
                                .stroke(egui::Stroke::new(1.0, p.inflow))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Updated to {version}. Restart to apply."
                                            ))
                                            .strong()
                                            .color(p.inflow),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(crate::theme::filled_button(
                                                        "Restart Now",
                                                        p.inflow,
                                                    ))
                                                    .clicked()
                                                {
                                                    action = SettingsAction::RestartApp;
                                                }
                                            },
                                        );
                                    });
                                });
                        }
                        UpdaterState::Error(err) => {
                            ui.add_space(8.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(err).color(p.outflow).size(12.0),
                                )
                                .wrap(),
                            );
                        }
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(
                            RichText::new("Made by Kushagra Karira")
                                .size(12.0)
                                .color(p.accent),
                            AUTHOR_URL,
                        );
                    });
                });

            if can_admin {
                ui.add_space(14.0);

                // Financial Years (1 April - 31 March)
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(crate::theme::semibold_text(
                            "Financial Years (1 April – 31 March)",
                            15.0,
                            p.text_primary,
                        ));
                        ui.label(
                            RichText::new(
                                "Closing a financial year locks all entries in that year and opens the next year starting 1 April.",
                            )
                            .size(12.0)
                            .color(p.text_muted),
                        );
                        ui.add_space(8.0);
                        egui::Grid::new("settings_fy_grid")
                            .striped(true)
                            .spacing([18.0, 6.0])
                            .show(ui, |ui| {
                                for h in ["Financial Year", "Start Date", "End Date", "Status", "Action"] {
                                    ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                                }
                                ui.end_row();
                                for fy in financial_years {
                                    ui.label(RichText::new(&fy.label).strong().size(12.5));
                                    ui.label(fy.start_date.format("%d-%m-%Y").to_string());
                                    ui.label(fy.end_date.format("%d-%m-%Y").to_string());
                                    let (st_lbl, st_col) = if fy.is_closed {
                                        ("Closed (Locked)", p.text_muted)
                                    } else {
                                        ("Open", p.inflow)
                                    };
                                    ui.label(RichText::new(st_lbl).strong().color(st_col));
                                    if !fy.is_closed
                                        && ui.small_button("Close FY & Open 1 April").clicked()
                                    {
                                        state.confirm_close_fy = Some(fy.clone());
                                    } else if fy.is_closed {
                                        ui.label(RichText::new("—").color(p.text_muted));
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                ui.add_space(14.0);

                // One-Click Backup & Confirmed Restore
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
                                    "Database Backup & Restore",
                                    15.0,
                                    p.text_primary,
                                ));
                                ui.label(
                                    RichText::new(
                                        "Export a complete snapshot of all parties, bills, vouchers, crates, and dispatches, or restore from a saved backup.",
                                    )
                                    .size(12.0)
                                    .color(p.text_muted),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Restore from Backup…").clicked() {
                                    state.restore_error = None;
                                    if let Some(path) = rfd::FileDialog::new()
                                        .add_filter("Counts Backup JSON", &["json"])
                                        .pick_file()
                                    {
                                        match std::fs::read(&path) {
                                            Ok(bytes) => match inspect_backup_bytes(&bytes) {
                                                Ok(info) => {
                                                    state.confirm_restore = Some((info, bytes));
                                                }
                                                Err(e) => {
                                                    state.restore_error = Some(e.to_string());
                                                }
                                            },
                                            Err(e) => {
                                                state.restore_error =
                                                    Some(format!("Could not read file: {e}"));
                                            }
                                        }
                                    }
                                }
                                if ui
                                    .add(crate::theme::primary_button("One-Click Backup", p))
                                    .clicked()
                                {
                                    action = SettingsAction::BackupDatabase;
                                }
                            });
                        });
                        if let Some(ref err) = state.restore_error {
                            ui.add_space(6.0);
                            ui.label(RichText::new(err).color(p.outflow).size(12.0));
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .checkbox(
                                    &mut config.auto_backup_enabled,
                                    "Scheduled auto-backup every hour",
                                )
                                .changed()
                            {
                                let _ = config.save();
                            }
                            ui.separator();
                            ui.label(RichText::new("Keep last:").size(12.0).color(p.text_muted));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut config.auto_backup_keep_count)
                                        .range(1..=168)
                                        .suffix(" backups"),
                                )
                                .changed()
                            {
                                let _ = config.save();
                            }
                            if ui.small_button("Backup Now").clicked() {
                                action = SettingsAction::RunAutoBackupNow;
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Auto-backup folder:").size(12.0).color(p.text_muted));
                            let mut dir_text = if config.auto_backup_dir.trim().is_empty() {
                                config.effective_backup_dir().to_string_lossy().to_string()
                            } else {
                                config.auto_backup_dir.clone()
                            };
                            let dir_w = (ui.available_width() - 90.0).clamp(180.0, 420.0);
                            if ui
                                .add(egui::TextEdit::singleline(&mut dir_text).desired_width(dir_w))
                                .changed()
                            {
                                config.auto_backup_dir = dir_text;
                                let _ = config.save();
                            }
                            if ui.small_button("Browse…").clicked()
                                && let Some(folder) = rfd::FileDialog::new().pick_folder()
                            {
                                config.auto_backup_dir = folder.to_string_lossy().to_string();
                                let _ = config.save();
                            }
                        });
                        if let Some(status) = last_auto_backup_status {
                            ui.add_space(4.0);
                            ui.label(RichText::new(status).size(11.5).color(p.text_muted));
                        }
                    });
            }
        });

    // Confirmation modal for closing Financial Year
    if let Some(fy) = state.confirm_close_fy.clone() {
        let mut open = true;
        egui::Window::new("Confirm Close Financial Year")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.label(
                    RichText::new(format!(
                        "Close Financial Year {} ({} to {})?",
                        fy.label,
                        fy.start_date.format("%d-%m-%Y"),
                        fy.end_date.format("%d-%m-%Y")
                    ))
                    .strong(),
                );
                ui.add_space(4.0);
                ui.label(
                    "This will lock all postings and voids inside this year and open the next financial year starting 1 April.",
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Confirm Close FY", p.outflow))
                        .clicked()
                    {
                        action = SettingsAction::CloseFinancialYear(fy.id);
                        state.confirm_close_fy = None;
                    }
                    if ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        state.confirm_close_fy = None;
                    }
                });
            });
        if !open {
            state.confirm_close_fy = None;
        }
    }

    // Confirmation modal BEFORE restoring backup
    if let Some((info, bytes)) = state.confirm_restore.clone() {
        let mut open = true;
        egui::Window::new("Confirm Database Restore")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.label(
                    RichText::new("WARNING: This will replace ALL current firm data!")
                        .strong()
                        .color(p.outflow),
                );
                ui.add_space(6.0);
                ui.label(format!("Backup Firm: {}", info.firm_name));
                ui.label(format!(
                    "Exported At: {}",
                    info.exported_at.format("%d-%m-%Y %H:%M UTC")
                ));
                ui.label(format!(
                    "Contents: {} parties, {} vouchers, {} bills",
                    info.parties_count, info.vouchers_count, info.trades_count
                ));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Confirm Restore", p.outflow))
                        .clicked()
                    {
                        action = SettingsAction::RestoreDatabase(bytes);
                        state.confirm_restore = None;
                    }
                    if ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        state.confirm_restore = None;
                    }
                });
            });
        if !open {
            state.confirm_restore = None;
        }
    }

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
