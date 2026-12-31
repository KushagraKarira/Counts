use crate::theme::Palette;
use counts_db::config::AppConfig;
use eframe::egui::{self, RichText};

pub enum ConnectAction {
    None,
    ConnectPostgres { password: String },
    ClearSavedPassword,
}

pub struct ConnectState {
    pub password: String,
    pub connecting: bool,
    pub status_error: Option<String>,
}

impl ConnectState {
    pub fn from_config(config: &AppConfig) -> Self {
        Self {
            password: config.saved_db_password.clone().unwrap_or_default(),
            connecting: false,
            status_error: None,
        }
    }
}

pub fn show(
    ui: &mut egui::Ui,
    config: &mut AppConfig,
    state: &mut ConnectState,
    p: Palette,
) -> ConnectAction {
    let mut action = ConnectAction::None;

    egui::Area::new(egui::Id::unique("connect_card_center"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(p.bg_card)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(28))
                .show(ui, |ui| {
                    ui.set_width(460.0);
                    ui.vertical(|ui| {
                        ui.label(crate::theme::bold_text("Counts", 28.0, p.accent));
                        ui.label(
                            RichText::new("Wholesale Fruit Accounting for JJ Fruits")
                                .size(13.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);

                        if state.connecting {
                            ui.add_space(16.0);
                            ui.vertical_centered(|ui| {
                                ui.add(egui::Spinner::new().size(28.0).color(p.accent));
                                ui.add_space(10.0);
                                ui.label(crate::theme::semibold_text(
                                    "Connecting to PostgreSQL Server...",
                                    15.0,
                                    p.text_primary,
                                ));
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{}:{}/{}",
                                        config.host, config.port, config.database
                                    ))
                                    .monospace()
                                    .size(12.0)
                                    .color(p.text_muted),
                                );
                            });
                            ui.add_space(20.0);
                            return;
                        }

                        ui.label(crate::theme::semibold_text(
                            "Connect to PostgreSQL Server",
                            15.0,
                            p.text_primary,
                        ));
                        ui.label(
                            RichText::new(
                                "All billing and cash counters share one live PostgreSQL database.",
                            )
                            .size(12.0)
                            .color(p.text_muted),
                        );
                        ui.add_space(12.0);

                        let input_w = 296.0;
                        let mut submitted = false;
                        egui::Grid::new("pg_connect_grid")
                            .num_columns(2)
                            .spacing([14.0, 10.0])
                            .show(ui, |ui| {
                                ui.label("Host / Server IP");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.host)
                                        .desired_width(input_w)
                                        .hint_text("192.168.1.31"),
                                );
                                ui.end_row();

                                ui.label("Port");
                                let mut port_str = config.port.to_string();
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut port_str)
                                            .desired_width(110.0),
                                    )
                                    .changed()
                                    && let Ok(parsed) = port_str.trim().parse::<u16>()
                                {
                                    config.port = parsed;
                                }
                                ui.end_row();

                                ui.label("Database");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.database)
                                        .desired_width(input_w),
                                );
                                ui.end_row();

                                ui.label("Username");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.username)
                                        .desired_width(input_w),
                                );
                                ui.end_row();

                                ui.label("Password");
                                let pass_resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.password)
                                        .password(true)
                                        .desired_width(input_w)
                                        .hint_text(if AppConfig::has_env_database_url() {
                                            "Using COUNTS_DATABASE_URL"
                                        } else {
                                            "PostgreSQL password"
                                        }),
                                );
                                if pass_resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    submitted = true;
                                }
                                ui.end_row();

                                ui.label("Station / Counter");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.workstation_label)
                                        .desired_width(input_w),
                                );
                                ui.end_row();
                            });

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.checkbox(
                                &mut config.remember_db_password,
                                "Save password & auto-connect on startup",
                            );
                            if config.saved_db_password.is_some()
                                && ui.small_button("Clear Saved").clicked()
                            {
                                action = ConnectAction::ClearSavedPassword;
                            }
                        });
                        if !config.remember_db_password {
                            ui.checkbox(
                                &mut config.auto_connect,
                                "Auto-connect using COUNTS_DATABASE_URL if set",
                            );
                        }

                        if let Some(ref err) = state.status_error {
                            ui.add_space(10.0);
                            egui::Frame::new()
                                .fill(p.warning_bg)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(err).color(p.outflow).size(11.5),
                                    );
                                });
                        }

                        ui.add_space(16.0);
                        let btn = crate::theme::primary_button("Connect to PostgreSQL", p);
                        if ui
                            .add_sized([ui.available_width(), 36.0], btn)
                            .clicked()
                            || submitted
                        {
                            action = ConnectAction::ConnectPostgres {
                                password: state.password.clone(),
                            };
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Made by Kushagra Karira (")
                                    .size(11.0)
                                    .color(p.text_muted),
                            );
                            ui.hyperlink_to(
                                RichText::new("kushagrakarira.com")
                                    .size(11.0)
                                    .color(p.accent),
                                crate::updater::AUTHOR_URL,
                            );
                            ui.label(
                                RichText::new(format!(
                                    ") for JJ Fruits  •  v{}",
                                    crate::updater::CURRENT_VERSION
                                ))
                                .size(11.0)
                                .color(p.text_muted),
                            );
                        });
                    });
                });
        });

    action
}
