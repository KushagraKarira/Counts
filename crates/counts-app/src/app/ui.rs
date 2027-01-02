use super::*;

impl eframe::App for CountsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::for_context(&ctx, self.config.theme_mode);

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_quit_open = true;
        }
        self.show_confirm_quit_modal(&ctx, p);

        // Poll background PostgreSQL connection attempt
        self.poll_connect(&ctx);
        // Poll background thermal print job completion
        self.poll_print();
        // Poll background LISTEN/NOTIFY events for multi-PC live auto-refresh
        self.poll_live_updates(&ctx);

        // Poll background GitHub Releases updater
        if let Some(ev) = self.updater.poll() {
            match ev {
                UpdateEvent::Available(info) => {
                    self.update_banner_dismissed = false;
                    if self.config.auto_download_updates && info.asset_url.is_some() {
                        self.notify(
                            format!("Downloading update {} in background...", info.version),
                            false,
                        );
                        self.updater.install_in_background(info, ctx.clone());
                    } else {
                        self.notify(format!("Counts {} is available!", info.version), false);
                    }
                }
                UpdateEvent::Installed { version } => {
                    self.update_banner_dismissed = false;
                    self.notify(
                        format!("Counts {version} downloaded — restart to apply."),
                        false,
                    );
                }
                UpdateEvent::Error(err) => {
                    if self.active_tab == NavTab::Settings {
                        self.notify(err, true);
                    }
                }
                UpdateEvent::UpToDate | UpdateEvent::NoReleasesYet => {}
            }
        }

        // Expire toast notification
        if let Some(ref toast) = self.toast
            && Instant::now() >= toast.expires_at
        {
            self.toast = None;
        }

        // 1. Database connection screen (shows spinner while auto-connecting)
        if self.backend.is_none() {
            egui::CentralPanel::default().show(ui, |ui| {
                self.show_update_banner(ui, &ctx, p, true);
                let action =
                    views::connect::show(ui, &mut self.config, &mut self.connect_state, p);
                self.handle_connect(action, &ctx);
            });
            return;
        }

        let backend_label = self
            .backend
            .as_ref()
            .map(DataBackend::label)
            .unwrap_or("Disconnected")
            .to_string();

        // 2. Authentication / first-run root bootstrap
        if self.current_user.is_none() {
            egui::CentralPanel::default().show(ui, |ui| {
                let action = views::login::show(
                    ui,
                    &mut self.login_state,
                    self.needs_root_bootstrap,
                    &backend_label,
                    p,
                );
                self.handle_login_action(action);
            });
            return;
        }

        let can_write = self.can_write();
        let can_view_mis = self.can_view_mis();
        let can_view_reports = self.can_view_reports();
        let can_manage_staff = self.can_manage_staff();
        let can_manage_masters = self.can_manage_masters();
        let is_root = self.is_root();
        let actor_name = self.current_actor();
        let user_role = self.current_role().unwrap_or(UserRole::Emp);
        let current_user_label = format!("{} ({})", actor_name, user_role.visible_str());

        // Guard against stale tab if user switched role
        if (self.active_tab == NavTab::Mis && !can_view_mis)
            || (self.active_tab == NavTab::Reports && !can_view_reports)
            || (self.active_tab == NavTab::Staff && !can_manage_staff)
            || (self.active_tab == NavTab::Masters && !can_manage_masters)
        {
            self.active_tab = NavTab::Receipts;
        }

        self.handle_shortcuts(&ctx);

        // Sidebar navigation
        egui::Panel::left("counts_nav")
            .resizable(false)
            .exact_size(228.0)
            .show(ui, |ui| {
                ui.add_space(10.0);
                let firm_sub = self
                    .snapshot
                    .as_ref()
                    .map(|s| format!("{}  •  Wholesale", s.firm.name))
                    .unwrap_or_else(|| "Mandi Wholesale".into());
                brand_header(ui, 30.0, 20.0, &firm_sub, p);
                ui.add_space(6.0);
                if !self.firms.is_empty() {
                    let active_id = self
                        .backend
                        .as_ref()
                        .map(|b| b.firm_id())
                        .or_else(|| self.snapshot.as_ref().map(|s| s.firm.id));
                    let active_name = self
                        .firms
                        .iter()
                        .find(|f| Some(f.id) == active_id)
                        .map(|f| f.name.clone())
                        .unwrap_or_else(|| "Select Branch".into());
                    let mut switch_to: Option<uuid::Uuid> = None;
                    ui.horizontal(|ui| {
                        let combo_w = if can_manage_masters { 172.0 } else { 206.0 };
                        egui::ComboBox::from_id_salt("firm_branch_switcher")
                            .width(combo_w)
                            .selected_text(RichText::new(&active_name).size(11.5).strong())
                            .show_ui(ui, |ui| {
                                for f in &self.firms {
                                    let selected = Some(f.id) == active_id;
                                    let label = match f.mandi_name.as_deref().filter(|s| !s.is_empty()) {
                                        Some(m) => format!("{} ({m})", f.name),
                                        None => f.name.clone(),
                                    };
                                    if ui.selectable_label(selected, label).clicked() && !selected {
                                        switch_to = Some(f.id);
                                    }
                                }
                            });
                        if can_manage_masters
                            && ui
                                .small_button("+")
                                .on_hover_text("Create new firm / branch")
                                .clicked()
                        {
                            self.new_firm_error = None;
                            self.new_firm_modal_open = true;
                        }
                    });
                    if let Some(fid) = switch_to {
                        self.switch_firm(fid);
                    }
                }
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                egui::Panel::bottom("counts_nav_footer")
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        let live_ok = self
                            .live_connected
                            .as_ref()
                            .is_some_and(|f| f.load(Ordering::Relaxed));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new(&backend_label)
                                    .size(10.5)
                                    .strong()
                                    .color(p.inflow),
                            );
                            if live_ok {
                                ui.label(
                                    RichText::new("● Live")
                                        .size(10.5)
                                        .strong()
                                        .color(p.inflow),
                                )
                                .on_hover_text(
                                    "Multi-PC live auto-refresh active (PostgreSQL LISTEN/NOTIFY)",
                                );
                            } else {
                                ui.label(
                                    RichText::new("○ Syncing...")
                                        .size(10.0)
                                        .color(p.text_muted),
                                )
                                .on_hover_text("Reconnecting to live change stream...");
                            }
                        });
                        let role_color = match user_role {
                            UserRole::Admin | UserRole::Root => p.inflow,
                            UserRole::Accountant => p.accent,
                            UserRole::Emp => p.text_muted,
                        };
                        ui.label(
                            RichText::new(format!("{}  [{}]", actor_name, user_role.visible_str()))
                                .size(11.5)
                                .strong()
                                .color(role_color),
                        );
                        ui.label(
                            RichText::new(format!("PC: {}", self.config.workstation_label))
                                .size(11.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(2.0);
                        if ui.small_button("Sign Out").clicked() {
                            self.sign_out();
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(2.0);
                        ui.hyperlink_to(
                            RichText::new("Made by Kushagra Karira")
                                .size(10.5)
                                .color(p.accent),
                            AUTHOR_URL,
                        );
                        ui.add_space(6.0);
                    });

                let mut items: Vec<(NavTab, &str, Option<&str>)> = vec![
                    (NavTab::Receipts, "Receipts", Some("F1")),
                    (NavTab::Payments, "Payments", Some("F2")),
                    (NavTab::Purchase, "Purchase", Some("F3")),
                    (NavTab::Sale, "Sale", Some("F4")),
                    (NavTab::CreditNotes, "Credit Notes", None),
                    (NavTab::Journal, "Journal", Some("F5")),
                    (NavTab::Ledger, "Ledger", Some("F6")),
                    (NavTab::Ageing, "Ageing", Some("F12")),
                    (NavTab::Crates, "Crates", Some("F7")),
                    (NavTab::Storage, "Cold Store", None),
                    (NavTab::Dispatch, "Dispatch", None),
                ];
                if can_view_mis {
                    items.push((NavTab::Mis, "MIS", Some("F8")));
                }
                if can_manage_staff {
                    items.push((NavTab::Staff, "Staff", Some("F9")));
                }
                if can_view_reports {
                    items.push((NavTab::Reports, "Reports", Some("F10")));
                }
                if can_manage_masters {
                    items.push((NavTab::Masters, "Parties & Fruits", Some("F11")));
                }
                items.push((NavTab::Settings, "Settings", None));
                items.push((NavTab::Help, "Help", None));

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let btn_w = ui.available_width();
                        for (tab, label, shortcut) in items {
                            let selected = self.active_tab == tab;
                            if sidebar_nav_button(ui, btn_w, selected, label, shortcut, p).clicked()
                            {
                                self.active_tab = tab;
                                match tab {
                                    NavTab::Receipts => self.refresh_receipts(),
                                    NavTab::Payments => self.refresh_payments(),
                                    NavTab::Purchase => self.refresh_purchases(),
                                    NavTab::Sale => self.refresh_sales(),
                                    NavTab::CreditNotes => self.refresh_credit_notes(),
                                    NavTab::Journal => self.refresh_journals(),
                                    NavTab::Ledger => self.refresh_parties(),
                                    NavTab::Ageing => self.refresh_ageing(),
                                    NavTab::Crates => self.refresh_crates(),
                                    NavTab::Storage => self.refresh_storage(),
                                    NavTab::Dispatch => self.refresh_dispatches(),
                                    NavTab::Mis => self.refresh_mis(),
                                    NavTab::Reports => {
                                        self.refresh_day_summary();
                                        self.refresh_financials();
                                    }
                                    NavTab::Staff => self.refresh_users(),
                                    NavTab::Masters => self.refresh_masters(),
                                    NavTab::Settings | NavTab::Help => {}
                                }
                            }
                        }
                    });
            });

        // Bottom status / toast bar
        if let Some(ref toast) = self.toast {
            let fg = if toast.is_error { p.outflow } else { p.inflow };
            egui::Panel::bottom("counts_toast").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&toast.message).strong().color(fg));
                });
            });
        }

        // Main workspace
        egui::CentralPanel::default().show(ui, |ui| {
            self.show_update_banner(ui, &ctx, p, is_root);

            match self.active_tab {
                NavTab::Receipts => {
                    if let Some(snap) = self.snapshot.clone() {
                        let list = self.receipts.clone();
                        let open_bills = self
                            .ageing_report
                            .as_ref()
                            .map(|r| r.open_bills.clone())
                            .unwrap_or_default();
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::vouchers::show(
                            ui,
                            &snap.firm,
                            &snap.accounts,
                            &snap.parties,
                            &list,
                            &open_bills,
                            &self.narration_presets,
                            &mut self.receipts_state,
                            &actor_name,
                            &self.config.workstation_label,
                            tw,
                            can_write,
                            can_manage_masters,
                            p,
                        );
                        self.handle_voucher_action(VoucherSection::Receipts, action);
                    }
                }
                NavTab::Payments => {
                    if let Some(snap) = self.snapshot.clone() {
                        let list = self.payments.clone();
                        let open_bills = self
                            .ageing_report
                            .as_ref()
                            .map(|r| r.open_bills.clone())
                            .unwrap_or_default();
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::vouchers::show(
                            ui,
                            &snap.firm,
                            &snap.accounts,
                            &snap.parties,
                            &list,
                            &open_bills,
                            &self.narration_presets,
                            &mut self.payments_state,
                            &actor_name,
                            &self.config.workstation_label,
                            tw,
                            can_write,
                            can_manage_masters,
                            p,
                        );
                        self.handle_voucher_action(VoucherSection::Payments, action);
                    }
                }
                NavTab::Purchase => {
                    if let Some(snap) = self.snapshot.clone() {
                        let list = self.purchase_trades.clone();
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::trading::show(
                            ui,
                            &snap.firm,
                            &snap.parties,
                            &self.party_summaries,
                            &snap.commodities,
                            &self.inventory_lots,
                            &self.last_party_rates,
                            &list,
                            &mut self.purchase_state,
                            &actor_name,
                            &self.config.workstation_label,
                            tw,
                            can_write,
                            can_manage_masters,
                            p,
                        );
                        self.handle_trade_action(TradeSection::Purchase, action);
                    }
                }
                NavTab::Sale => {
                    if let Some(snap) = self.snapshot.clone() {
                        let list = self.sale_trades.clone();
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::trading::show(
                            ui,
                            &snap.firm,
                            &snap.parties,
                            &self.party_summaries,
                            &snap.commodities,
                            &self.inventory_lots,
                            &self.last_party_rates,
                            &list,
                            &mut self.sale_state,
                            &actor_name,
                            &self.config.workstation_label,
                            tw,
                            can_write,
                            can_manage_masters,
                            p,
                        );
                        self.handle_trade_action(TradeSection::Sale, action);
                    }
                }
                NavTab::CreditNotes => {
                    if let Some(snap) = self.snapshot.clone() {
                        let notes = self.credit_notes.clone();
                        let trades = self.recent_trades.clone();
                        let action = views::credit_notes::show(
                            ui,
                            self.selected_date,
                            &snap.parties,
                            &trades,
                            &notes,
                            &mut self.credit_notes_state,
                            &actor_name,
                            &self.config.workstation_label,
                            can_write,
                            p,
                        );
                        self.handle_credit_notes_action(action);
                    }
                }
                NavTab::Journal => {
                    if let Some(snap) = self.snapshot.clone() {
                        let list = self.journals.clone();
                        let mut bank_vouchers = Vec::with_capacity(
                            self.receipts.len() + self.payments.len() + list.len(),
                        );
                        bank_vouchers.extend_from_slice(&self.receipts);
                        bank_vouchers.extend_from_slice(&self.payments);
                        bank_vouchers.extend_from_slice(&list);
                        let action = views::journal::show(
                            ui,
                            &snap.accounts,
                            &snap.parties,
                            &list,
                            &bank_vouchers,
                            &self.narration_presets,
                            &mut self.journal_state,
                            &actor_name,
                            &self.config.workstation_label,
                            can_write,
                            p,
                        );
                        self.handle_journal_action(action);
                    }
                }
                NavTab::Ledger => {
                    let summaries = self.party_summaries.clone();
                    let stmt = self.party_statement.clone();
                    let action = views::parties::show(
                        ui,
                        &summaries,
                        stmt.as_ref(),
                        &mut self.parties_state,
                        can_manage_masters,
                        p,
                    );
                    self.handle_parties_action(action);
                }
                NavTab::Ageing => {
                    let firm_name = self
                        .snapshot
                        .as_ref()
                        .map(|s| s.firm.name.clone())
                        .unwrap_or_else(|| "Our Firm".into());
                    let rep = self.ageing_report.clone();
                    let action = views::ageing::show(
                        ui,
                        self.selected_date,
                        &firm_name,
                        rep.as_ref(),
                        &self.party_summaries,
                        &mut self.ageing_state,
                        can_write,
                        p,
                    );
                    self.handle_ageing_action(action);
                }
                NavTab::Crates => {
                    if let (Some(snap), Some(csnap)) =
                        (self.snapshot.as_ref(), self.crate_snapshot.clone())
                    {
                        let action = views::crates::show(
                            ui,
                            self.selected_date,
                            &snap.parties,
                            &csnap,
                            &mut self.crates_state,
                            &actor_name,
                            &self.config.workstation_label,
                            can_write,
                            p,
                        );
                        self.handle_crates_action(action);
                    }
                }
                NavTab::Storage => {
                    if let Some(snap) = self.snapshot.clone() {
                        let lots = self.storage_lots.clone();
                        let movs = self.storage_movements.clone();
                        let action = views::storage::show(
                            ui,
                            self.selected_date,
                            &snap.parties,
                            &snap.commodities,
                            &lots,
                            &movs,
                            &mut self.storage_state,
                            &actor_name,
                            can_write,
                            p,
                        );
                        self.handle_storage_action(action);
                    }
                }
                NavTab::Dispatch => {
                    if let Some(snap) = self.snapshot.clone() {
                        let list = self.dispatches.clone();
                        let trades = self.recent_trades.clone();
                        let action = views::dispatch::show(
                            ui,
                            self.selected_date,
                            &snap.parties,
                            &trades,
                            &list,
                            &mut self.dispatch_state,
                            &actor_name,
                            &self.config.workstation_label,
                            can_write,
                            p,
                        );
                        self.handle_dispatch_action(action);
                    }
                }
                NavTab::Mis => {
                    if can_view_mis {
                        let mis_snap = self.mis_snapshot.clone();
                        let action = views::mis::show(
                            ui,
                            mis_snap.as_ref(),
                            &mut self.mis_state,
                            p,
                        );
                        self.handle_mis_action(action);
                    }
                }
                NavTab::Reports => {
                    if can_view_reports
                        && let Some(snap) = self.snapshot.as_ref()
                    {
                        let rep = self.day_summary_report.clone();
                        let fin = self.financial_bundle.clone();
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::reports::show(
                            ui,
                            self.selected_date,
                            &snap.firm,
                            rep.as_ref(),
                            fin.as_ref(),
                            &mut self.reports_state,
                            tw,
                            p,
                        );
                        self.handle_reports_action(action);
                    }
                }
                NavTab::Staff => {
                    if can_manage_staff
                        && let Some(cur) = self.current_user.clone()
                    {
                        let users = self.users.clone();
                        let action = views::staff::show(
                            ui,
                            &cur,
                            &users,
                            &mut self.staff_state,
                            p,
                        );
                        self.handle_staff_action(action);
                    }
                }
                NavTab::Masters => {
                    if can_manage_masters {
                        let parties: Vec<counts_core::Party> = self
                            .party_summaries
                            .iter()
                            .map(|s| s.party.clone())
                            .collect();
                        let fruits = self.all_commodities.clone();
                        let action = views::masters::show(
                            ui,
                            &parties,
                            &fruits,
                            &mut self.masters_state,
                            p,
                        );
                        self.handle_masters_action(action);
                    }
                }
                NavTab::Settings => {
                    if self.settings_firm_draft.is_none() {
                        self.settings_firm_draft = self.snapshot.as_ref().map(|s| s.firm.clone());
                    }
                    let can_admin = self.can_manage_staff();
                    if let Some(ref mut firm) = self.settings_firm_draft {
                        let backup_status = self.last_auto_backup_status.clone();
                        let action = views::settings::show(
                            ui,
                            &mut self.config,
                            firm,
                            &self.financial_years,
                            &mut self.settings_state,
                            &backend_label,
                            &self.updater.state,
                            backup_status.as_deref(),
                            is_root,
                            can_admin,
                            &current_user_label,
                            os_theme_label(&ctx),
                            p,
                        );
                        match action {
                            SettingsAction::None => {}
                            SettingsAction::ApplyTheme => {
                                apply_theme(&ctx, self.config.theme_mode);
                                let _ = self.config.save();
                            }
                            SettingsAction::ApplyDefaultUser => {
                                self.login_state.apply_default_username(
                                    self.config.default_login_username.as_deref(),
                                );
                                let _ = self.config.save();
                            }
                            SettingsAction::SaveConfig => {
                                if self.require_root() {
                                    apply_theme(&ctx, self.config.theme_mode);
                                    self.login_state.apply_default_username(
                                        self.config.default_login_username.as_deref(),
                                    );
                                    match self.config.save() {
                                        Ok(path) => {
                                            self.notify(
                                                format!("Saved config to {}", path.display()),
                                                false,
                                            );
                                        }
                                        Err(e) => self.notify(format!("Config save failed: {e}"), true),
                                    }
                                }
                            }
                            SettingsAction::SaveFirm(updated) => {
                                if self.require_root()
                                    && let Some(ref mut backend) = self.backend
                                {
                                    let ws = self.config.workstation_label.clone();
                                    match backend.update_firm(&updated, &actor_name, Some(&ws)) {
                                        Ok(()) => {
                                            self.firms = backend.list_firms().unwrap_or_default();
                                            self.refresh_snapshot();
                                            self.notify("Firm profile & parameters saved", false);
                                        }
                                        Err(e) => self.notify(format!("Save failed: {e}"), true),
                                    }
                                }
                            }
                            SettingsAction::Disconnect => {
                                if self.require_root() {
                                    self.disconnect_db();
                                }
                            }
                            SettingsAction::TestThermalPrint => {
                                let firm_snap = self.snapshot.as_ref().map(|s| s.firm.clone());
                                if let Some(f) = firm_snap {
                                    let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                                    let bytes = render_test_slip_escpos(
                                        &f,
                                        tw,
                                        &self.config.default_printer_target,
                                    );
                                    self.send_thermal_escpos("counts-test-slip.bin", &bytes);
                                }
                            }
                            SettingsAction::CloseFinancialYear(fy_id) => {
                                if can_admin && let Some(ref mut backend) = self.backend {
                                    let ws = self.config.workstation_label.clone();
                                    match backend.close_financial_year(fy_id, &actor_name, Some(&ws))
                                    {
                                        Ok(next_fy) => {
                                            self.refresh_financial_years();
                                            self.notify(
                                                format!(
                                                    "Closed FY & opened {} starting {}",
                                                    next_fy.label,
                                                    next_fy.start_date.format("%d-%m-%Y")
                                                ),
                                                false,
                                            );
                                        }
                                        Err(e) => self.notify(format!("FY close failed: {e}"), true),
                                    }
                                }
                            }
                            SettingsAction::BackupDatabase => {
                                if can_admin && let Some(ref backend) = self.backend {
                                    match backend.export_firm_backup() {
                                        Ok(bytes) => {
                                            let fname = format!(
                                                "counts-backup-{}.json",
                                                self.selected_date.format("%Y-%m-%d")
                                            );
                                            self.save_bytes_dialog(
                                                &fname,
                                                &bytes,
                                                "Counts Backup JSON",
                                                "json",
                                            );
                                        }
                                        Err(e) => self.notify(format!("Backup failed: {e}"), true),
                                    }
                                }
                            }
                            SettingsAction::RunAutoBackupNow => {
                                if can_admin {
                                    self.run_auto_backup_now(true);
                                }
                            }
                            SettingsAction::OpenBackupFolder => {
                                if can_admin {
                                    let dir = self.config.effective_backup_dir();
                                    if let Err(e) = open_folder(&dir) {
                                        self.notify(e, true);
                                    }
                                }
                            }
                            SettingsAction::RestoreDatabase(bytes) => {
                                if can_admin && let Some(ref mut backend) = self.backend {
                                    let ws = self.config.workstation_label.clone();
                                    match backend.restore_firm_backup(&bytes, &actor_name, Some(&ws))
                                    {
                                        Ok(msg) => {
                                            self.refresh_snapshot();
                                            self.notify(msg, false);
                                        }
                                        Err(e) => self.notify(format!("Restore failed: {e}"), true),
                                    }
                                }
                            }
                            SettingsAction::CheckForUpdates => {
                                self.updater.check_in_background(ctx.clone());
                            }
                            SettingsAction::InstallUpdate(info) => {
                                if self.require_root() {
                                    self.updater.install_in_background(info, ctx.clone());
                                }
                            }
                            SettingsAction::RestartApp => {
                                if let Err(e) = restart_application() {
                                    self.notify(e, true);
                                }
                            }
                            SettingsAction::OpenUrl(url) => open_url(&url),
                        }
                    }
                }
                NavTab::Help => {
                    views::help::show(ui, &mut self.help_state, p);
                }
            }
        });

        if self.new_firm_modal_open {
            let mut open = true;
            let mut create_now = false;
            egui::Window::new("New Firm / Branch")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label("Create an isolated branch or sister firm in this database:");
                    ui.add_space(6.0);
                    egui::Grid::new("new_firm_grid")
                        .num_columns(2)
                        .spacing([10.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Firm / Branch Name *");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_firm_name)
                                    .desired_width(220.0)
                                    .hint_text("e.g. Azadpur Branch"),
                            );
                            ui.end_row();

                            ui.label("Mandi Name");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_firm_mandi)
                                    .desired_width(220.0)
                                    .hint_text("e.g. Azadpur Fruit Mandi"),
                            );
                            ui.end_row();
                        });
                    if let Some(ref err) = self.new_firm_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).color(p.outflow).size(12.0));
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let valid = !self.new_firm_name.trim().is_empty();
                        if ui
                            .add_enabled(valid, crate::theme::primary_button("Create & Switch", p))
                            .clicked()
                        {
                            create_now = true;
                        }
                        if ui.button("Cancel").clicked() {
                            self.new_firm_modal_open = false;
                            self.new_firm_error = None;
                        }
                    });
                });
            if !open {
                self.new_firm_modal_open = false;
                self.new_firm_error = None;
            }
            if create_now {
                let name = self.new_firm_name.clone();
                let mandi = self.new_firm_mandi.clone();
                self.create_and_switch_firm(&name, Some(&mandi));
            }
        }
    }
}

impl CountsApp {
    fn show_confirm_quit_modal(&mut self, ctx: &egui::Context, _p: Palette) {
        if !self.confirm_quit_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.confirm_quit_open = false;
            return;
        }

        let mut open = self.confirm_quit_open;
        let mut quit_now = false;
        let mut cancel_now = false;

        egui::Window::new("Confirm Quit")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(300.0);
                ui.label("Are you sure you want to quit Counts?");
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Quit").clicked() {
                        quit_now = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel_now = true;
                    }
                });
            });

        if quit_now {
            self.allow_quit = true;
            self.confirm_quit_open = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if cancel_now || !open {
            self.confirm_quit_open = false;
        }
    }

    fn show_update_banner(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: Palette,
        allow_install: bool,
    ) {
        if self.update_banner_dismissed {
            return;
        }
        match self.updater.state.clone() {
            UpdaterState::Available(info) => {
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.accent))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "New update available: Counts {}",
                                    info.version
                                ))
                                .strong()
                                .color(p.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Later").clicked() {
                                        self.update_banner_dismissed = true;
                                    }
                                    if ui.small_button("Release Notes").clicked() {
                                        open_url(&info.html_url);
                                    }
                                    if allow_install
                                        && info.asset_url.is_some()
                                        && ui
                                            .add(crate::theme::primary_button("Update Now", p))
                                            .clicked()
                                    {
                                        self.updater
                                            .install_in_background(info.clone(), ctx.clone());
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
            UpdaterState::Downloading { version } => {
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.accent))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(14.0).color(p.accent));
                            ui.label(
                                RichText::new(format!(
                                    "Downloading Counts {version} in background…"
                                ))
                                .color(p.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Hide").clicked() {
                                        self.update_banner_dismissed = true;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
            UpdaterState::Installed { version } => {
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.inflow))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Counts {version} is downloaded and ready."
                                ))
                                .strong()
                                .color(p.inflow),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(crate::theme::filled_button("Restart Now", p.inflow))
                                        .clicked()
                                        && let Err(e) = restart_application()
                                    {
                                        self.notify(e, true);
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
            _ => {}
        }
    }
}
