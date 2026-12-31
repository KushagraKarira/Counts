use crate::theme::Palette;
use crate::updater::{AUTHOR_URL, CURRENT_VERSION};
use counts_core::UserRole;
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
    PreviewLogin(UserRole),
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
    is_preview: bool,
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
                    ui.set_width(440.0);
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
                            ui.add_space(10.0);

                            egui::Grid::new("bootstrap_root_grid")
                                .num_columns(2)
                                .spacing([12.0, 10.0])
                                .show(ui, |ui| {
                                    ui.label("Username");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.username)
                                            .desired_width(280.0)
                                            .hint_text("root"),
                                    );
                                    ui.end_row();

                                    ui.label("Display Name");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.display_name)
                                            .desired_width(280.0)
                                            .hint_text("Owner / JJ Fruits"),
                                    );
                                    ui.end_row();

                                    ui.label("Password");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.password)
                                            .password(true)
                                            .desired_width(280.0)
                                            .hint_text("Min 4 characters"),
                                    );
                                    ui.end_row();

                                    ui.label("Confirm Password");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.confirm_password)
                                            .password(true)
                                            .desired_width(280.0),
                                    );
                                    ui.end_row();
                                });

                            if let Some(ref err) = state.error {
                                ui.add_space(8.0);
                                ui.label(RichText::new(err).color(p.outflow).size(12.0));
                            }

                            ui.add_space(14.0);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 36.0],
                                    egui::Button::new(
                                        RichText::new("Create Root & Sign In")
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(p.accent),
                                )
                                .clicked()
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
                        } else if is_preview {
                            egui::Frame::new()
                                .fill(p.warning_bg)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(
                                            "PREVIEW ONLY — pick any role to test permissions (in-memory sample data).",
                                        )
                                        .color(p.warning_fg)
                                        .size(11.5),
                                    );
                                });
                            ui.add_space(12.0);
                            ui.label(crate::theme::semibold_text(
                                "Quick Role Switcher (Preview Only)",
                                13.5,
                                p.text_primary,
                            ));
                            ui.add_space(8.0);

                            for (role, desc) in [
                                (UserRole::Root, "Full control + DB pointer + Settings"),
                                (UserRole::Admin, "R/W + MIS + Reports + Emp/Acct Staff"),
                                (UserRole::Accountant, "Read & Write (no MIS / Reports / Settings)"),
                                (UserRole::Emp, "Read-only access & PDF/slip viewing"),
                            ] {
                                let btn = egui::Button::new(
                                    RichText::new(format!("{}  —  {desc}", role.as_str()))
                                        .size(12.5),
                                );
                                if ui
                                    .add_sized([ui.available_width(), 34.0], btn)
                                    .clicked()
                                {
                                    action = LoginAction::PreviewLogin(role);
                                }
                                ui.add_space(4.0);
                            }

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Or sign in with a user created inside Preview:")
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                            ui.add_space(6.0);
                            if let Some(a) = sign_in_form(ui, state, p, false) {
                                action = a;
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
                            ui.add_space(10.0);
                            if let Some(a) = sign_in_form(ui, state, p, true) {
                                action = a;
                            }
                        }

                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("← Back to DB Connection").clicked() {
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
    primary: bool,
) -> Option<LoginAction> {
    let mut submitted = false;
    egui::Grid::new(if primary {
        "login_grid_main"
    } else {
        "login_grid_preview"
    })
    .num_columns(2)
    .spacing([12.0, 10.0])
    .show(ui, |ui| {
        ui.label("Username");
        ui.add(
            egui::TextEdit::singleline(&mut state.username)
                .desired_width(290.0)
                .hint_text("e.g. root, admin, rajesh"),
        );
        ui.end_row();

        ui.label("Password");
        let resp = ui.add(
            egui::TextEdit::singleline(&mut state.password)
                .password(true)
                .desired_width(290.0),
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

    ui.add_space(12.0);
    let label = if primary {
        RichText::new("Sign In").strong().color(egui::Color32::WHITE)
    } else {
        RichText::new("Sign In").strong()
    };
    let btn = egui::Button::new(label);
    let btn = if primary { btn.fill(p.accent) } else { btn };
    if ui.add_sized([ui.available_width(), 34.0], btn).clicked() || submitted {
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
