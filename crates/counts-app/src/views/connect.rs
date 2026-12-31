use crate::theme::Palette;
use counts_db::config::AppConfig;
use eframe::egui::{self, RichText};

pub enum ConnectAction {
    None,
    ConnectPostgres { password: String },
    OpenPreview,
}

pub struct ConnectState {
    pub password: String,
    pub status_error: Option<String>,
}

impl Default for ConnectState {
    fn default() -> Self {
        Self {
            password: String::new(),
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
                    ui.set_width(440.0);
                    ui.vertical(|ui| {
                        ui.label(crate::theme::bold_text("Counts", 28.0, p.accent));
                        ui.label(
                            RichText::new("Mandi Wholesale Accounting for JJ Fruits")
                                .size(13.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);

                        ui.label(crate::theme::semibold_text(
                            "Connect to PostgreSQL Server",
                            15.0,
                            p.text_primary,
                        ));
                        ui.label(
                            RichText::new(
                                "Multi-PC mode shares one PostgreSQL database across billing and cash counters.",
                            )
                            .size(12.0)
                            .color(p.text_muted),
                        );
                        ui.add_space(12.0);

                        egui::Grid::new("pg_connect_grid")
                            .num_columns(2)
                            .spacing([14.0, 10.0])
                            .show(ui, |ui| {
                                ui.label("Host / Server IP");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.host)
                                        .desired_width(290.0)
                                        .hint_text("192.168.1.10 or 127.0.0.1"),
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
                                        .desired_width(290.0),
                                );
                                ui.end_row();

                                ui.label("Username");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.username)
                                        .desired_width(290.0),
                                );
                                ui.end_row();

                                ui.label("Password");
                                let pass_resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.password)
                                        .password(true)
                                        .desired_width(290.0)
                                        .hint_text("Not saved to disk"),
                                );
                                if pass_resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    action = ConnectAction::ConnectPostgres {
                                        password: state.password.clone(),
                                    };
                                }
                                ui.end_row();

                                ui.label("Station / Counter");
                                ui.add(
                                    egui::TextEdit::singleline(&mut config.workstation_label)
                                        .desired_width(290.0),
                                );
                                ui.end_row();
                            });

                        if let Some(ref err) = state.status_error {
                            ui.add_space(10.0);
                            ui.label(RichText::new(err).color(p.outflow).size(12.0));
                        }

                        ui.add_space(18.0);
                        ui.columns(2, |cols| {
                            let btn = egui::Button::new(
                                RichText::new("Connect to PostgreSQL")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(p.accent);
                            if cols[0]
                                .add_sized([cols[0].available_width(), 36.0], btn)
                                .clicked()
                            {
                                action = ConnectAction::ConnectPostgres {
                                    password: state.password.clone(),
                                };
                            }
                            if cols[1]
                                .add_sized(
                                    [cols[1].available_width(), 36.0],
                                    egui::Button::new("Open Preview Mode"),
                                )
                                .clicked()
                            {
                                action = ConnectAction::OpenPreview;
                            }
                        });

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(
                                "Tip: You can also set COUNTS_DATABASE_URL in your environment. Preview Mode loads sample mandi entries in memory without saving.",
                            )
                            .size(11.0)
                            .color(p.text_muted),
                        );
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
