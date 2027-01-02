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
    pub fn from_config(config: &counts_db::config::AppConfig) -> Self {
        Self {
            username: config.default_login_username.clone().unwrap_or_default(),
            ..Default::default()
        }
    }

    pub fn apply_default_username(&mut self, default_user: Option<&str>) {
        self.username = default_user
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("")
            .to_string();
    }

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
                        let subtitle = format!("Mandi Wholesale Accounting  •  {backend_label}");
                        crate::theme::brand_header(ui, 38.0, 26.0, &subtitle, p);
                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(12.0);

                        if needs_root_bootstrap {
                            ui.label(crate::theme::semibold_text(
                                "Create Admin Account",
                                15.0,
                                p.text_primary,
                            ));
                            ui.label(
                                RichText::new(
                                    "No users exist yet. Create the initial account (password is optional).",
                                )
                                .size(12.0)
                                .color(p.text_muted),
                            );
                            ui.add_space(12.0);

                            let mut submitted = false;
                            let input_w = 296.0;
                            egui::Grid::new("bootstrap_admin_grid")
                                .num_columns(2)
                                .spacing([14.0, 10.0])
                                .show(ui, |ui| {
                                    ui.label("Username");
                                    let u_resp = ui.add(
                                        egui::TextEdit::singleline(&mut state.username)
                                            .desired_width(input_w)
                                            .hint_text("admin"),
                                    );
                                    if u_resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        submitted = true;
                                    }
                                    ui.end_row();

                                    ui.label("Display Name");
                                    let d_resp = ui.add(
                                        egui::TextEdit::singleline(&mut state.display_name)
                                            .desired_width(input_w)
                                            .hint_text("Owner / Manager"),
                                    );
                                    if d_resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        submitted = true;
                                    }
                                    ui.end_row();

                                    ui.label("Password");
                                    let p_resp = ui.add(
                                        egui::TextEdit::singleline(&mut state.password)
                                            .password(true)
                                            .desired_width(input_w)
                                            .hint_text("Optional (or min 4 chars)"),
                                    );
                                    if p_resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        submitted = true;
                                    }
                                    ui.end_row();

                                    ui.label("Confirm Password");
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut state.confirm_password)
                                            .password(true)
                                            .desired_width(input_w)
                                            .hint_text("Leave blank if no password"),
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
                                    crate::theme::primary_button("Create & Sign In", p),
                                )
                                .clicked()
                                || submitted
                            {
                                if state.username.trim().is_empty() {
                                    state.error = Some("Enter a username.".into());
                                } else if !state.password.is_empty() && state.password.len() < 4 {
                                    state.error = Some(
                                        "Password must be empty or at least 4 characters.".into(),
                                    );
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
                                "Sign In",
                                15.0,
                                p.text_primary,
                            ));
                            ui.label(
                                RichText::new(
                                    "Enter your username (leave password blank if none).",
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
                            if ui.small_button("← Server").clicked() {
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
                                        RichText::new("Made by Kushagra Karira")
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
            let user_resp = ui.add(
                egui::TextEdit::singleline(&mut state.username)
                    .desired_width(input_w)
                    .hint_text("e.g. admin, rajesh"),
            );
            if user_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submitted = true;
            }
            ui.end_row();

            ui.label("Password");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.password)
                    .password(true)
                    .desired_width(input_w)
                    .hint_text("Optional (leave blank if none)"),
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
        if state.username.trim().is_empty() {
            state.error = Some("Enter your username.".into());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_default_username_sets_trims_and_clears() {
        let mut st = LoginState::default();
        st.apply_default_username(Some("  admin  "));
        assert_eq!(st.username, "admin");

        st.apply_default_username(Some("accountant"));
        assert_eq!(st.username, "accountant");

        st.apply_default_username(Some("   "));
        assert_eq!(st.username, "");

        st.apply_default_username(Some("rajesh"));
        assert_eq!(st.username, "rajesh");

        st.apply_default_username(None);
        assert_eq!(st.username, "");
    }
}
