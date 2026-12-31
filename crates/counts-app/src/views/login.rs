use crate::theme::Palette;
use crate::updater::{AUTHOR_URL, CURRENT_VERSION};
use eframe::egui::{self, RichText};

pub enum LoginAction {
    None,
    SignIn {
        username: String,
        password: String,
    },
    BootstrapRoot {
        username: String,
        display_name: String,
        password: String,
    },
    BackToConnect,
}

#[derive(Default)]
pub struct LoginState {
    pub username: String,
    pub display_name: String,
    pub password: String,
    pub confirm_password: String,
    pub error: Option<String>,
}

impl LoginState {
    pub fn clear_secrets(&mut self) {
        self.password.clear();
        self.confirm_password.clear();
        self.error = None;
    }
}

pub fn show(
    ui: &mut egui::Ui,
    state: &mut LoginState,
    needs_root_bootstrap: bool,
    backend_label: &str,
    p: Palette,
) -> LoginAction {
    let mut action = LoginAction::None;

    egui::Area::new(egui::Id::unique("login_card_center"))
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
                            RichText::new(format!("JJ Fruits  •  {backend_label}"))
                                .size(12.5)
                                .color(p.text_muted),
                        );
                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(12.0);

                        if needs_root_bootstrap {
                            ui.label(crate::theme::semibold_text(
                                "First-Run Setup: Create Root Account",
                                15.0,
                                p.text_primary,
                            ));
                            ui.label(
                                RichText::new(
                                    "No users exist in this database yet. Create the `root` owner account (no default password is used).",
                                )
                                .size(12.0)
                                .color(p.text_muted),
                            );
                            ui.add_space(12.0);

                            let mut submitted = false;
                            let input_w = 296.0;
                            egui::Grid::new("bootstrap_root_grid")
                                .num_columns(2)
                                .spacing([14.0, 10.0])
                                .show(ui, |ui| {
                                    ui.label("Username");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.username)
                                            .desired_width(input_w)
                                            .hint_text("root"),
                                    );
                                    ui.end_row();

                                    ui.label("Display Name");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.display_name)
                                            .desired_width(input_w)
                                            .hint_text("Owner / JJ Fruits"),
                                    );
                                    ui.end_row();

                                    ui.label("Password");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.password)
                                            .password(true)
                                            .desired_width(input_w)
                                            .hint_text("Min 4 characters"),
                                    );
                                    ui.end_row();

                                    ui.label("Confirm Password");
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut state.confirm_password)
                                            .password(true)
                                            .desired_width(input_w),
                                    );
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        submitted = true;
                                    }
                                    ui.end_row();
                                });

                            if let Some(ref err) = state.error {
                                ui.add_space(8.0);
                                ui.label(RichText::new(err).color(p.outflow).size(12.0));
                            }

                            ui.add_space(16.0);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 36.0],
                                    crate::theme::primary_button("Create Root & Sign In", p),
                                )
                                .clicked()
                                || submitted
                            {
                                if state.username.trim().is_empty() {
                                    state.error = Some("Enter a root username.".into());
                                } else if state.password.len() < 4 {
                                    state.error =
                                        Some("Password must be at least 4 characters.".into());
                                } else if state.password != state.confirm_password {
                                    state.error = Some("Passwords do not match.".into());
                                } else {
                                    state.error = None;
                                    action = LoginAction::BootstrapRoot {
                                        username: state.username.trim().to_string(),
                                        display_name: state.display_name.trim().to_string(),
                                        password: state.password.clone(),
                                    };
                                }
                            }
                        } else {
                            ui.label(crate::theme::semibold_text(
                                "Staff Sign In",
                                15.0,
                                p.text_primary,
                            ));
                            ui.label(
                                RichText::new(
                                    "Sign in with your assigned JJ Fruits account to continue.",
                                )
                                .size(12.0)
                                .color(p.text_muted),
                            );
                            ui.add_space(12.0);
                            if let Some(a) = sign_in_form(ui, state, p) {
                                action = a;
                            }
                        }

                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("← Server Connection").clicked() {
                                action = LoginAction::BackToConnect;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("v{CURRENT_VERSION}"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                    ui.hyperlink_to(
                                        RichText::new("kushagrakarira.com")
                                            .size(10.5)
                                            .color(p.accent),
                                        AUTHOR_URL,
                                    );
                                },
                            );
                        });
                    });
                });
        });

    action
}

fn sign_in_form(
    ui: &mut egui::Ui,
    state: &mut LoginState,
    p: Palette,
) -> Option<LoginAction> {
    let mut submitted = false;
    let input_w = 296.0;
    egui::Grid::new("login_grid_main")
        .num_columns(2)
        .spacing([14.0, 10.0])
        .show(ui, |ui| {
            ui.label("Username");
            ui.add(
                egui::TextEdit::singleline(&mut state.username)
                    .desired_width(input_w)
                    .hint_text("e.g. root, admin, rajesh"),
            );
            ui.end_row();

            ui.label("Password");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.password)
                    .password(true)
                    .desired_width(input_w),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submitted = true;
            }
            ui.end_row();
        });

    if let Some(ref err) = state.error {
        ui.add_space(6.0);
        ui.label(RichText::new(err).color(p.outflow).size(12.0));
    }

    ui.add_space(16.0);
    if ui
        .add_sized(
            [ui.available_width(), 36.0],
            crate::theme::primary_button("Sign In", p),
        )
        .clicked()
        || submitted
    {
        if state.username.trim().is_empty() || state.password.is_empty() {
            state.error = Some("Enter both username and password.".into());
        } else {
            state.error = None;
            return Some(LoginAction::SignIn {
                username: state.username.trim().to_string(),
                password: state.password.clone(),
            });
        }
    }
    None
}
