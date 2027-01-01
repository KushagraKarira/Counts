use crate::theme::Palette;
use counts_core::{UserAccount, UserRole};
use counts_db::CreateUserRequest;
use eframe::egui::{self, RichText};
use uuid::Uuid;

pub enum StaffAction {
    None,
    Refresh,
    CreateUser(CreateUserRequest),
    UpdateUser {
        user_id: Uuid,
        display_name: String,
        role: UserRole,
        is_active: bool,
    },
    ResetPassword {
        user_id: Uuid,
        new_password: String,
    },
    DeleteUser {
        user_id: Uuid,
    },
}

pub struct StaffState {
    pub add_open: bool,
    pub new_username: String,
    pub new_display_name: String,
    pub new_role: UserRole,
    pub new_password: String,
    pub form_error: Option<String>,

    pub edit_user: Option<UserAccount>,
    pub edit_display_name: String,
    pub edit_role: UserRole,
    pub edit_active: bool,

    pub reset_target: Option<UserAccount>,
    pub reset_password: String,

    pub delete_target: Option<UserAccount>,
}

impl Default for StaffState {
    fn default() -> Self {
        Self {
            add_open: false,
            new_username: String::new(),
            new_display_name: String::new(),
            new_role: UserRole::Emp,
            new_password: String::new(),
            form_error: None,
            edit_user: None,
            edit_display_name: String::new(),
            edit_role: UserRole::Emp,
            edit_active: true,
            reset_target: None,
            reset_password: String::new(),
            delete_target: None,
        }
    }
}

impl StaffState {
    pub fn clear_add_form(&mut self) {
        self.add_open = false;
        self.new_username.clear();
        self.new_display_name.clear();
        self.new_role = UserRole::Emp;
        self.new_password.clear();
        self.form_error = None;
    }
}

pub fn show(
    ui: &mut egui::Ui,
    current_user: &UserAccount,
    users: &[UserAccount],
    state: &mut StaffState,
    p: Palette,
) -> StaffAction {
    let mut action = StaffAction::None;
    let actor_role = current_user.role;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Staff & Roles").size(22.0).strong());
            let scope_note = if actor_role == UserRole::Root {
                "Manage emp, accountant, and admin accounts."
            } else {
                "Manage emp and accountant accounts."
            };
            ui.label(RichText::new(scope_note).size(12.0).color(p.text_muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(crate::theme::primary_button("+ Add Staff User", p))
                .clicked()
            {
                state.add_open = !state.add_open;
                state.form_error = None;
            }
            if ui.button("Refresh").clicked() {
                action = StaffAction::Refresh;
            }
        });
    });

    ui.add_space(10.0);

    // Role legend card (only visible roles: emp, accountant, admin)
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                role_pill(ui, "emp", "Read-only", p.text_muted);
                role_pill(ui, "accountant", "Read & Write", p.accent);
                role_pill(ui, "admin", "R/W + MIS + Reports + Masters + Staff", p.inflow);
            });
        });

    ui.add_space(10.0);

    // Add Staff User form
    if state.add_open {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.accent))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.label(RichText::new("Create New User Account").strong().size(14.0));
                ui.add_space(6.0);
                egui::Grid::new("add_user_grid")
                    .num_columns(4)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Username");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_username)
                                .desired_width(170.0)
                                .hint_text("e.g. rajesh"),
                        );
                        ui.label("Display Name");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_display_name)
                                .desired_width(190.0)
                                .hint_text("Rajesh Kumar"),
                        );
                        ui.end_row();

                        ui.label("Role");
                        egui::ComboBox::from_id_salt("new_user_role_sel")
                            .selected_text(state.new_role.visible_label())
                            .show_ui(ui, |ui| {
                                for r in UserRole::VISIBLE_ALL {
                                    if actor_role.can_manage_role(r) {
                                        ui.selectable_value(
                                            &mut state.new_role,
                                            r,
                                            r.visible_label(),
                                        );
                                    }
                                }
                            });
                        ui.label("Password");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_password)
                                .password(true)
                                .desired_width(190.0)
                                .hint_text("Optional (or min 4 chars)"),
                        );
                        ui.end_row();
                    });

                if let Some(ref err) = state.form_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Create User", p))
                        .clicked()
                    {
                        if state.new_username.trim().is_empty()
                            || state.new_display_name.trim().is_empty()
                        {
                            state.form_error =
                                Some("Username and display name are required.".into());
                        } else if !state.new_password.is_empty() && state.new_password.len() < 4 {
                            state.form_error =
                                Some("Password must be empty or at least 4 characters.".into());
                        } else if !actor_role.can_manage_role(state.new_role) {
                            state.form_error = Some("You cannot assign that role.".into());
                        } else {
                            state.form_error = None;
                            action = StaffAction::CreateUser(CreateUserRequest {
                                username: state.new_username.trim().to_string(),
                                display_name: state.new_display_name.trim().to_string(),
                                role: state.new_role,
                                password: state.new_password.clone(),
                            });
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.clear_add_form();
                    }
                });
            });
        ui.add_space(10.0);
    }

    // Users table — only displays emp, accountant, and admin accounts.
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("staff_users_grid")
                .striped(true)
                .min_col_width(80.0)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    for h in ["Username", "Display Name", "Role", "Status", "Last Login", "Actions"] {
                        ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                    }
                    ui.end_row();

                    for u in users
                        .iter()
                        .filter(|u| u.role != UserRole::Root && !u.username.eq_ignore_ascii_case("root"))
                    {
                        let role_color = match u.role {
                            UserRole::Admin | UserRole::Root => p.inflow,
                            UserRole::Accountant => p.accent,
                            UserRole::Emp => p.text_muted,
                        };
                        ui.label(RichText::new(&u.username).strong());
                        ui.label(&u.display_name);
                        ui.label(
                            RichText::new(u.role.visible_str())
                                .strong()
                                .color(role_color),
                        );
                        ui.label(
                            RichText::new(if u.is_active { "Active" } else { "Disabled" }).color(
                                if u.is_active { p.inflow } else { p.outflow },
                            ),
                        );
                        let last = u
                            .last_login_at
                            .map(|t| t.format("%d-%m-%Y %H:%M").to_string())
                            .unwrap_or_else(|| "Never".into());
                        ui.label(RichText::new(last).size(11.5).color(p.text_muted));

                        let can_edit = actor_role.can_manage_role(u.role);
                        let can_change_pw = can_edit || u.id == current_user.id;
                        let can_delete = can_edit && u.id != current_user.id;
                        ui.horizontal(|ui| {
                            if can_edit && ui.small_button("Edit").clicked() {
                                state.edit_user = Some(u.clone());
                                state.edit_display_name = u.display_name.clone();
                                state.edit_role = u.role;
                                state.edit_active = u.is_active;
                            }
                            if can_change_pw && ui.small_button("Password").clicked() {
                                state.reset_target = Some(u.clone());
                                state.reset_password.clear();
                            }
                            if can_delete
                                && ui
                                    .small_button(RichText::new("Delete").color(p.outflow))
                                    .clicked()
                            {
                                state.delete_target = Some(u.clone());
                            }
                            if !can_edit && !can_change_pw {
                                ui.label(
                                    RichText::new("Restricted")
                                        .size(11.0)
                                        .color(p.text_muted),
                                );
                            }
                        });
                        ui.end_row();
                    }
                });
        });

    // Edit user modal
    if let Some(target) = state.edit_user.clone() {
        egui::Window::new(format!("Edit User '{}'", target.username))
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("edit_user_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Display Name");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.edit_display_name)
                                .desired_width(220.0),
                        );
                        ui.end_row();

                        ui.label("Role");
                        egui::ComboBox::from_id_salt("edit_user_role_sel")
                            .selected_text(state.edit_role.visible_label())
                            .show_ui(ui, |ui| {
                                for r in UserRole::VISIBLE_ALL {
                                    if actor_role.can_manage_role(r) {
                                        ui.selectable_value(
                                            &mut state.edit_role,
                                            r,
                                            r.visible_label(),
                                        );
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("Account");
                        ui.checkbox(&mut state.edit_active, "Active (can sign in)");
                        ui.end_row();
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Save Changes", p))
                        .clicked()
                    {
                        action = StaffAction::UpdateUser {
                            user_id: target.id,
                            display_name: state.edit_display_name.trim().to_string(),
                            role: state.edit_role,
                            is_active: state.edit_active,
                        };
                        state.edit_user = None;
                    }
                    if ui.button("Cancel").clicked() {
                        state.edit_user = None;
                    }
                });
            });
    }

    // Set / clear password modal
    if let Some(target) = state.reset_target.clone() {
        egui::Window::new(format!("Set Password for '{}'", target.username))
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label("New password (min 4 characters), or leave blank for no password:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.reset_password)
                        .password(true)
                        .desired_width(240.0)
                        .hint_text("Optional (leave blank to clear)"),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let valid = state.reset_password.is_empty() || state.reset_password.len() >= 4;
                    let save_label = if state.reset_password.is_empty() {
                        "Clear Password"
                    } else {
                        "Save Password"
                    };
                    if ui
                        .add_enabled(valid, crate::theme::primary_button(save_label, p))
                        .clicked()
                    {
                        action = StaffAction::ResetPassword {
                            user_id: target.id,
                            new_password: state.reset_password.clone(),
                        };
                        state.reset_target = None;
                        state.reset_password.clear();
                    }
                    if !state.reset_password.is_empty()
                        && ui.button("Remove Password").clicked()
                    {
                        action = StaffAction::ResetPassword {
                            user_id: target.id,
                            new_password: String::new(),
                        };
                        state.reset_target = None;
                        state.reset_password.clear();
                    }
                    if ui.button("Cancel").clicked() {
                        state.reset_target = None;
                        state.reset_password.clear();
                    }
                });
            });
    }

    // Confirm delete user modal
    if let Some(target) = state.delete_target.clone() {
        let mut cancel_delete = ui.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Window::new(format!("Delete User '{}'?", target.username))
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "Permanently delete '{}' ({}, {})?",
                    target.display_name,
                    target.username,
                    target.role.visible_str()
                ));
                ui.label(
                    RichText::new("This action cannot be undone.")
                        .size(11.5)
                        .color(p.text_muted),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Delete User")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(p.outflow),
                        )
                        .clicked()
                    {
                        action = StaffAction::DeleteUser { user_id: target.id };
                        state.delete_target = None;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel_delete = true;
                    }
                });
            });
        if cancel_delete {
            state.delete_target = None;
        }
    }

    action
}

fn role_pill(ui: &mut egui::Ui, role: &str, desc: &str, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(role).strong().color(color).size(11.5));
        ui.label(RichText::new(format!("= {desc}")).size(11.5));
    });
    ui.add_space(10.0);
}
