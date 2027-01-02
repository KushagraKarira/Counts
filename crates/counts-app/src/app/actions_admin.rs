use super::*;

impl CountsApp {
    pub(super) fn refresh_ageing(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_ageing_report(self.selected_date) {
            Ok(rep) => self.ageing_report = Some(rep),
            Err(e) => self.notify(format!("Failed to load ageing report: {e}"), true),
        }
    }

    pub(super) fn refresh_financials(&mut self) {
        if !self.can_view_reports() {
            self.financial_bundle = None;
            return;
        }
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_financial_reports(self.reports_state.fin_from, self.reports_state.fin_to)
        {
            Ok(b) => self.financial_bundle = Some(b),
            Err(e) => self.notify(format!("Failed to load financial reports: {e}"), true),
        }
    }

    pub(super) fn handle_ageing_action(&mut self, action: AgeingAction) {
        match action {
            AgeingAction::None => {}
            AgeingAction::ChangeDate(d) => {
                self.selected_date = d;
                self.refresh_ageing();
            }
            AgeingAction::Refresh => {
                self.refresh_ageing();
                self.notify("Ageing & Open Bills refreshed", false);
            }
            AgeingAction::SavePdf { side_filter } | AgeingAction::PrintPdf { side_filter } => {
                let is_print = matches!(action, AgeingAction::PrintPdf { .. });
                let (Some(snap), Some(rep)) =
                    (self.snapshot.as_ref(), self.ageing_report.as_ref())
                else {
                    return;
                };
                let size = if is_print { PageSize::A5 } else { PageSize::A4 };
                let bytes = render_ageing_pdf(&snap.firm, rep, side_filter, size);
                let kind = match side_filter {
                    Some(BillSide::Receivable) => "receivables",
                    Some(BillSide::Payable) => "payables",
                    None => "all",
                };
                let name = format!(
                    "ageing-{kind}-{}.pdf",
                    rep.as_of_date.format("%Y-%m-%d"),
                );
                if is_print {
                    self.print_pdf_bytes(&name, &bytes);
                } else {
                    self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
                }
            }
            AgeingAction::ExportCsv => {
                let Some(rep) = self.ageing_report.as_ref() else {
                    return;
                };
                let bytes = export_ageing_csv(rep);
                let name = format!("ageing-{}.csv", rep.as_of_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
            AgeingAction::SettleParty {
                party_id,
                side,
                suggested_amount,
                single_trade_id,
            } => {
                let party_bills: Vec<_> = self
                    .ageing_report
                    .as_ref()
                    .map(|r| {
                        r.open_bills
                            .iter()
                            .filter(|b| b.party_id == party_id && b.side == side)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                match side {
                    BillSide::Receivable => {
                        self.receipts_state.prefill_settlement(
                            party_id,
                            suggested_amount,
                            single_trade_id,
                            &party_bills,
                        );
                        self.active_tab = NavTab::Receipts;
                    }
                    BillSide::Payable => {
                        self.payments_state.prefill_settlement(
                            party_id,
                            suggested_amount,
                            single_trade_id,
                            &party_bills,
                        );
                        self.active_tab = NavTab::Payments;
                    }
                }
            }
            AgeingAction::OpenUrl(url) => open_url(&url),
        }
    }

    pub(super) fn refresh_day_summary(&mut self) {
        if !self.can_view_reports() {
            self.day_summary_report = None;
            return;
        }
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_day_summary(self.selected_date) {
            Ok(rep) => self.day_summary_report = Some(rep),
            Err(e) => self.notify(format!("Failed to load day summary: {e}"), true),
        }
    }

    pub(super) fn handle_reports_action(&mut self, action: ReportsAction) {
        if !self.can_view_reports() {
            return;
        }
        match action {
            ReportsAction::None => {}
            ReportsAction::ChangeDate(d) => {
                self.selected_date = d;
                self.refresh_snapshot();
            }
            ReportsAction::ChangeFinancialRange { from, to } => {
                self.reports_state.fin_from = from;
                self.reports_state.fin_to = to;
                self.refresh_financials();
            }
            ReportsAction::Refresh => {
                self.refresh_snapshot();
                self.notify("Reports refreshed", false);
            }
            ReportsAction::SavePdf | ReportsAction::PrintPdf => {
                let is_print = matches!(action, ReportsAction::PrintPdf);
                let (Some(snap), Some(rep)) =
                    (self.snapshot.as_ref(), self.day_summary_report.as_ref())
                else {
                    return;
                };
                let size = if is_print { PageSize::A5 } else { PageSize::A4 };
                let bytes = render_day_summary_pdf(&snap.firm, rep, size);
                let name = format!("day-summary-{}.pdf", rep.date.format("%Y-%m-%d"));
                if is_print {
                    self.print_pdf_bytes(&name, &bytes);
                } else {
                    self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
                }
            }
            ReportsAction::SaveFinancialPdf(kind) | ReportsAction::PrintFinancialPdf(kind) => {
                let is_print = matches!(action, ReportsAction::PrintFinancialPdf(_));
                let (Some(snap), Some(bundle)) =
                    (self.snapshot.as_ref(), self.financial_bundle.as_ref())
                else {
                    return;
                };
                let size = if is_print { PageSize::A5 } else { PageSize::A4 };
                let bytes = render_financial_report_pdf(&snap.firm, bundle, kind, size);
                let slug = match kind {
                    counts_print::FinancialPdfKind::ProfitAndLoss => "profit-loss",
                    counts_print::FinancialPdfKind::BalanceSheet => "balance-sheet",
                    counts_print::FinancialPdfKind::ScheduleIii => "schedule-iii",
                    counts_print::FinancialPdfKind::CashFlow => "cash-flow",
                    counts_print::FinancialPdfKind::TrialBalance => "trial-balance",
                    counts_print::FinancialPdfKind::ExpenseBreakdown => "expenses",
                };
                let name = format!("{slug}-{}.pdf", bundle.to_date.format("%Y-%m-%d"));
                if is_print {
                    self.print_pdf_bytes(&name, &bytes);
                } else {
                    self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
                }
            }
            ReportsAction::ExportDaySummaryCsv => {
                let Some(rep) = self.day_summary_report.as_ref() else {
                    return;
                };
                let bytes = export_day_summary_csv(rep);
                let name = format!("day-summary-{}.csv", rep.date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
            ReportsAction::ExportTrialBalanceCsv => {
                let Some(bundle) = self.financial_bundle.as_ref() else {
                    return;
                };
                let bytes = export_trial_balance_csv(bundle);
                let name = format!("trial-balance-{}.csv", bundle.to_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
            ReportsAction::SaveThermalEscpos => {
                let (Some(snap), Some(rep)) =
                    (self.snapshot.as_ref(), self.day_summary_report.as_ref())
                else {
                    return;
                };
                let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_day_summary_escpos(&snap.firm, rep, tw);
                let name = format!("day-summary-{}-zreport.bin", rep.date.format("%Y-%m-%d"));
                self.send_thermal_escpos(&name, &bytes);
            }
        }
    }

    pub(super) fn refresh_mis(&mut self) {
        if !self.can_view_mis() {
            self.mis_snapshot = None;
            return;
        }
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_mis_snapshot(self.mis_state.from_date, self.mis_state.to_date) {
            Ok(snap) => self.mis_snapshot = Some(snap),
            Err(e) => self.notify(format!("Failed to load MIS dashboard: {e}"), true),
        }
    }

    pub(super) fn refresh_users(&mut self) {
        if !self.can_manage_staff() {
            self.users.clear();
            return;
        }
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.list_users() {
            Ok(list) => self.users = list,
            Err(e) => self.notify(format!("Failed to load staff accounts: {e}"), true),
        }
    }

    pub(super) fn handle_login_action(&mut self, action: LoginAction) {
        match action {
            LoginAction::None => {}
            LoginAction::BackToConnect => {
                self.disconnect_db();
            }
            LoginAction::BootstrapRoot {
                username,
                display_name,
                password,
            } => {
                let res = self
                    .backend
                    .as_mut()
                    .map(|b| b.bootstrap_root(&username, &display_name, &password));
                match res {
                    Some(Ok(user)) => {
                        self.needs_root_bootstrap = false;
                        self.login_state.clear_secrets();
                        self.current_user = Some(user.clone());
                        self.active_tab = NavTab::Receipts;
                        self.refresh_snapshot();
                        self.notify(
                            format!("Created account '{}' & signed in.", user.username),
                            false,
                        );
                    }
                    Some(Err(e)) => self.login_state.error = Some(e.to_string()),
                    None => {}
                }
            }
            LoginAction::SignIn { username, password } => {
                let ws = self.config.workstation_label.clone();
                let res = self
                    .backend
                    .as_mut()
                    .map(|b| b.authenticate(&username, &password, Some(&ws)));
                match res {
                    Some(Ok(user)) => {
                        self.login_state.clear_secrets();
                        self.current_user = Some(user.clone());
                        self.active_tab = NavTab::Receipts;
                        self.refresh_snapshot();
                        self.notify(
                            format!(
                                "Signed in as {} ({})",
                                user.username,
                                user.role.visible_str()
                            ),
                            false,
                        );
                    }
                    Some(Err(e)) => self.login_state.error = Some(e.to_string()),
                    None => {}
                }
            }
        }
    }

    pub(super) fn handle_mis_action(&mut self, action: MisAction) {
        if !self.can_view_mis() {
            return;
        }
        match action {
            MisAction::None => {}
            MisAction::Refresh => {
                self.refresh_mis();
                self.notify("MIS Dashboard refreshed", false);
            }
            MisAction::ApplyDateRange { from, to } => {
                self.mis_state.from_date = from;
                self.mis_state.to_date = to;
                self.refresh_mis();
            }
            MisAction::SaveBatchesPdf | MisAction::PrintBatchesPdf => {
                let is_print = matches!(action, MisAction::PrintBatchesPdf);
                let (Some(snap), Some(mis)) = (self.snapshot.as_ref(), self.mis_snapshot.as_ref())
                else {
                    return;
                };
                let filtered: Vec<_> = mis
                    .batches
                    .iter()
                    .filter(|b| {
                        self.mis_state.show_voided || b.status == counts_core::TradeStatus::Posted
                    })
                    .cloned()
                    .collect();
                let size = if is_print { PageSize::A5 } else { PageSize::A4 };
                let bytes = render_mis_batches_pdf(
                    &snap.firm,
                    mis.from_date,
                    mis.to_date,
                    &mis.summary,
                    &filtered,
                    size,
                );
                let name = format!("mis-batches-{}.pdf", mis.to_date.format("%Y-%m-%d"));
                if is_print {
                    self.print_pdf_bytes(&name, &bytes);
                } else {
                    self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
                }
            }
            MisAction::ExportBatchesCsv => {
                let Some(mis) = self.mis_snapshot.as_ref() else {
                    return;
                };
                let filtered: Vec<_> = mis
                    .batches
                    .iter()
                    .filter(|b| {
                        self.mis_state.show_voided || b.status == counts_core::TradeStatus::Posted
                    })
                    .cloned()
                    .collect();
                let bytes = export_mis_batches_csv(&filtered);
                let name = format!("mis-batches-{}.csv", mis.to_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
            MisAction::ExportFruitStockCsv => {
                let Some(mis) = self.mis_snapshot.as_ref() else {
                    return;
                };
                let bytes = counts_core::export_fruit_stock_csv(&mis.fruit_stock);
                let name = format!("fruit-stock-{}.csv", mis.to_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    pub(super) fn handle_staff_action(&mut self, action: StaffAction) {
        let Some(actor_role) = self.current_role() else {
            return;
        };
        if !actor_role.can_manage_staff() {
            return;
        }
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();

        match action {
            StaffAction::None => {}
            StaffAction::Refresh => {
                self.refresh_users();
                self.notify("Staff list refreshed", false);
            }
            StaffAction::CreateUser(req) => {
                if !actor_role.can_manage_role(req.role) {
                    self.notify("Permission denied: cannot create user with that role.", true);
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.create_user(req, &actor, Some(&ws)) {
                        Ok(u) => {
                            self.staff_state.clear_add_form();
                            self.refresh_users();
                            self.notify(
                                format!("Created user '{}' ({})", u.username, u.role.visible_str()),
                                false,
                            );
                        }
                        Err(e) => self.staff_state.form_error = Some(e.to_string()),
                    }
                }
            }
            StaffAction::UpdateUser {
                user_id,
                display_name,
                role,
                is_active,
            } => {
                let target = self.users.iter().find(|u| u.id == user_id);
                if let Some(tu) = target {
                    if tu.role == counts_core::UserRole::Root
                        || tu.username.eq_ignore_ascii_case("root")
                    {
                        self.notify("Cannot modify protected system account.", true);
                        return;
                    }
                    if !actor_role.can_manage_role(tu.role) || !actor_role.can_manage_role(role) {
                        self.notify("Permission denied: cannot modify that role.", true);
                        return;
                    }
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.update_user(
                        user_id,
                        &display_name,
                        role,
                        is_active,
                        &actor,
                        Some(&ws),
                    ) {
                        Ok(()) => {
                            self.refresh_users();
                            self.notify("User account updated", false);
                        }
                        Err(e) => self.notify(format!("Update failed: {e}"), true),
                    }
                }
            }
            StaffAction::ResetPassword {
                user_id,
                new_password,
            } => {
                let actor_id = self.current_user.as_ref().map(|u| u.id);
                if let Some(tu) = self.users.iter().find(|u| u.id == user_id) {
                    if tu.role == counts_core::UserRole::Root
                        || tu.username.eq_ignore_ascii_case("root")
                    {
                        self.notify("Cannot modify protected system account.", true);
                        return;
                    }
                    if !actor_role.can_manage_role(tu.role) && Some(user_id) != actor_id {
                        self.notify("Permission denied: cannot reset that user's password.", true);
                        return;
                    }
                }
                if let Some(ref mut backend) = self.backend {
                    let cleared = new_password.is_empty();
                    match backend.reset_user_password(user_id, &new_password, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_users();
                            let msg = if cleared {
                                "Password cleared (no password required)"
                            } else {
                                "Password updated successfully"
                            };
                            self.notify(msg, false);
                        }
                        Err(e) => self.notify(format!("Update failed: {e}"), true),
                    }
                }
            }
            StaffAction::DeleteUser { user_id } => {
                let Some(actor_id) = self.current_user.as_ref().map(|u| u.id) else {
                    return;
                };
                if user_id == actor_id {
                    self.notify("Cannot delete your own currently signed-in account.", true);
                    return;
                }
                if let Some(tu) = self.users.iter().find(|u| u.id == user_id) {
                    if tu.role == counts_core::UserRole::Root
                        || tu.username.eq_ignore_ascii_case("root")
                    {
                        self.notify("Cannot delete protected system account.", true);
                        return;
                    }
                    if !actor_role.can_manage_role(tu.role) {
                        self.notify("Permission denied: cannot delete that user.", true);
                        return;
                    }
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.delete_user(user_id, actor_id, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_users();
                            self.notify("User account deleted", false);
                        }
                        Err(e) => self.notify(format!("Delete failed: {e}"), true),
                    }
                }
            }
        }
    }

    pub(super) fn refresh_crates(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_crate_snapshot(self.selected_date) {
            Ok(snap) => self.crate_snapshot = Some(snap),
            Err(e) => self.notify(format!("Failed to load crates: {e}"), true),
        }
    }

    pub(super) fn handle_crates_action(&mut self, action: CratesAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            CratesAction::None => {}
            CratesAction::Refresh => {
                self.refresh_crates();
                self.notify("Crates & Boxes refreshed", false);
            }
            CratesAction::PostMovement(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_crate_movement(req) {
                        Ok(cm) => {
                            self.crates_state.clear_entry();
                            self.refresh_crates();
                            if self.can_view_mis() {
                                self.refresh_mis();
                            }
                            if self.can_view_reports() {
                                self.refresh_day_summary();
                            }
                            self.notify(format!("Recorded {}", cm.display_number()), false);
                        }
                        Err(e) => self.crates_state.form_error = Some(e.to_string()),
                    }
                }
            }
            CratesAction::CreateCrateType(req) => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.create_crate_type(req) {
                        Ok(ct) => {
                            self.crates_state.crate_type_id = Some(ct.id);
                            self.crates_state.deposit_text = format!("{:.2}", ct.deposit_rate);
                            self.refresh_crates();
                            self.notify(format!("Saved crate type '{}'", ct.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to save crate type: {e}"), true),
                    }
                }
            }
            CratesAction::VoidMovement {
                movement_id,
                reason,
            } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_crate_movement(movement_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_crates();
                            if self.can_view_mis() {
                                self.refresh_mis();
                            }
                            if self.can_view_reports() {
                                self.refresh_day_summary();
                            }
                            self.notify("Movement voided & logged", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            CratesAction::SaveBalancePdf | CratesAction::PrintBalancePdf => {
                let is_print = matches!(action, CratesAction::PrintBalancePdf);
                let (Some(snap), Some(csnap)) =
                    (self.snapshot.as_ref(), self.crate_snapshot.as_ref())
                else {
                    return;
                };
                let pending_only: Vec<_> = csnap
                    .balances
                    .iter()
                    .filter(|b| !self.crates_state.only_pending || b.pending_qty > 0)
                    .cloned()
                    .collect();
                let size = if is_print { PageSize::A5 } else { PageSize::A4 };
                let bytes = render_crate_balance_pdf(
                    &snap.firm,
                    self.selected_date,
                    &csnap.summary,
                    &pending_only,
                    size,
                );
                let name = format!("crates-boxes-{}.pdf", self.selected_date.format("%Y-%m-%d"));
                if is_print {
                    self.print_pdf_bytes(&name, &bytes);
                } else {
                    self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
                }
            }
            CratesAction::ExportCsv => {
                let Some(csnap) = self.crate_snapshot.as_ref() else {
                    return;
                };
                let pending_only: Vec<_> = csnap
                    .balances
                    .iter()
                    .filter(|b| !self.crates_state.only_pending || b.pending_qty > 0)
                    .cloned()
                    .collect();
                let bytes = export_crate_balances_csv(&pending_only);
                let name = format!("crates-boxes-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    pub(super) fn refresh_masters(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        let fruits_res = backend.list_commodities(true);
        let parties_res = backend.fetch_party_summaries(true);
        match fruits_res {
            Ok(list) => self.all_commodities = list,
            Err(e) => self.notify(format!("Failed to load fruits: {e}"), true),
        }
        if let Ok(list) = parties_res
            && (self.parties_state.include_archived || self.active_tab == NavTab::Masters)
        {
            self.party_summaries = list;
        }
    }

    pub(super) fn refresh_narration_presets(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        if let Ok(list) = backend.list_narration_presets() {
            self.narration_presets = list;
        }
    }

    pub(super) fn handle_masters_action(&mut self, action: MastersAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            MastersAction::None => {}
            MastersAction::Refresh => {
                self.refresh_snapshot();
                self.refresh_masters();
                self.notify("Parties & Fruits refreshed", false);
            }
            MastersAction::SaveParty { id, req } => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.upsert_party(id, req, &actor, Some(&ws)) {
                        Ok(saved) => {
                            self.refresh_snapshot();
                            let verb = if id.is_some() { "Updated" } else { "Added" };
                            self.notify(format!("{verb} party '{}'", saved.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to save party: {e}"), true),
                    }
                }
            }
            MastersAction::SetPartyActive { party_id, active } => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.set_party_active(party_id, active, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            let msg = if active { "Party restored" } else { "Party archived" };
                            self.notify(msg, false);
                        }
                        Err(e) => self.notify(format!("Update failed: {e}"), true),
                    }
                }
            }
            MastersAction::SaveCommodity { id, req } => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.upsert_commodity(id, req, &actor, Some(&ws)) {
                        Ok(saved) => {
                            self.refresh_snapshot();
                            let verb = if id.is_some() { "Updated" } else { "Added" };
                            self.notify(format!("{verb} fruit '{}'", saved.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to save fruit: {e}"), true),
                    }
                }
            }
            MastersAction::SetCommodityActive {
                commodity_id,
                active,
            } => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.set_commodity_active(commodity_id, active, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            let msg = if active { "Fruit restored" } else { "Fruit archived" };
                            self.notify(msg, false);
                        }
                        Err(e) => self.notify(format!("Update failed: {e}"), true),
                    }
                }
            }
            MastersAction::SaveCsvTemplate => {
                let tpl = include_str!("../../../../templates/counts_bulk_import_template.csv");
                self.save_bytes_dialog(
                    "counts_bulk_import_template.csv",
                    tpl.as_bytes(),
                    "CSV Spreadsheet",
                    "csv",
                );
            }
            MastersAction::BulkImportCsv => {
                if !self.require_masters() {
                    return;
                }
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV File", &["csv"])
                    .pick_file()
                else {
                    return;
                };
                let text = match fs::read_to_string(&path) {
                    Ok(s) => s,
                    Err(e) => {
                        self.notify(format!("Could not read CSV: {e}"), true);
                        return;
                    }
                };
                let rows = match counts_core::parse_bulk_import_csv(&text) {
                    Ok(r) => r,
                    Err(e) => {
                        self.notify(format!("CSV error: {e}"), true);
                        return;
                    }
                };
                if let Some(ref mut backend) = self.backend {
                    match backend.import_bulk_csv(&rows, &actor, Some(&ws)) {
                        Ok(sum) => {
                            self.refresh_snapshot();
                            self.refresh_masters();
                            self.refresh_narration_presets();
                            self.notify(
                                format!(
                                    "Imported {} fruit(s), {} part(y/ies), {} expense(s), {} narration(s).",
                                    sum.fruits, sum.parties, sum.expenses, sum.narrations
                                ),
                                false,
                            );
                        }
                        Err(e) => self.notify(format!("Bulk import failed: {e}"), true),
                    }
                }
            }
        }
    }

    pub(super) fn refresh_parties(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.fetch_party_summaries(self.parties_state.include_archived) {
            Ok(list) => {
                let valid = self
                    .parties_state
                    .selected_party_id
                    .is_some_and(|id| list.iter().any(|s| s.party.id == id));
                if !valid {
                    self.parties_state.selected_party_id = list.first().map(|s| s.party.id);
                }
                self.party_summaries = list;
            }
            Err(e) => self.notify(format!("Failed to load parties: {e}"), true),
        }
        self.refresh_party_statement();
    }

    pub(super) fn refresh_party_statement(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        let Some(party_id) = self.parties_state.selected_party_id else {
            self.party_statement = None;
            return;
        };
        match backend.load_party_statement(
            party_id,
            self.parties_state.from_date,
            self.parties_state.to_date,
        ) {
            Ok(stmt) => self.party_statement = Some(stmt),
            Err(e) => {
                self.party_statement = None;
                self.notify(format!("Failed to load ledger statement: {e}"), true);
            }
        }
    }

    pub(super) fn ledger_pdf_filename(
        stmt: &PartyStatement,
        only_purchase_sale: bool,
        size: PageSize,
    ) -> String {
        let safe_name: String = stmt
            .party
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let kind = if only_purchase_sale {
            "ledger-ps"
        } else {
            "ledger"
        };
        format!(
            "{kind}-{}-{}-{}.pdf",
            safe_name.trim_matches('-').to_lowercase(),
            stmt.to_date.format("%Y-%m-%d"),
            size.label()
        )
    }

    pub(super) fn handle_parties_action(&mut self, action: PartiesAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            PartiesAction::None => {}
            PartiesAction::RefreshList => {
                self.refresh_parties();
                self.notify("Ledger refreshed", false);
            }
            PartiesAction::ToggleIncludeArchived => {
                self.refresh_parties();
            }
            PartiesAction::SelectParty(id) => {
                self.parties_state.selected_party_id = Some(id);
                self.refresh_party_statement();
            }
            PartiesAction::ApplyDateRange { from, to } => {
                self.parties_state.from_date = from;
                self.parties_state.to_date = to;
                self.refresh_party_statement();
            }
            PartiesAction::SaveParty { id, req } => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.upsert_party(id, req, &actor, Some(&ws)) {
                        Ok(saved) => {
                            self.parties_state.selected_party_id = Some(saved.id);
                            self.refresh_snapshot();
                            let verb = if id.is_some() { "Updated" } else { "Added" };
                            self.notify(format!("{verb} party '{}'", saved.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to save party: {e}"), true),
                    }
                }
            }
            PartiesAction::SetPartyActive { party_id, active } => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.set_party_active(party_id, active, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            let msg = if active { "Party restored" } else { "Party archived" };
                            self.notify(msg, false);
                        }
                        Err(e) => self.notify(format!("Update failed: {e}"), true),
                    }
                }
            }
            PartiesAction::SaveStatementPdf {
                only_purchase_sale,
                detailed,
            } => {
                let (Some(snap), Some(stmt)) = (self.snapshot.as_ref(), self.party_statement.as_ref())
                else {
                    return;
                };
                let bytes = render_party_statement_pdf(
                    &snap.firm,
                    stmt,
                    only_purchase_sale,
                    detailed,
                    PageSize::A4,
                );
                let default_name = Self::ledger_pdf_filename(stmt, only_purchase_sale, PageSize::A4);
                self.save_bytes_dialog(&default_name, &bytes, "PDF Document", "pdf");
            }
            PartiesAction::PrintStatementPdf {
                only_purchase_sale,
                detailed,
            } => {
                let (Some(snap), Some(stmt)) = (self.snapshot.as_ref(), self.party_statement.as_ref())
                else {
                    return;
                };
                let bytes = render_party_statement_pdf(
                    &snap.firm,
                    stmt,
                    only_purchase_sale,
                    detailed,
                    PageSize::A5,
                );
                let default_name =
                    Self::ledger_pdf_filename(stmt, only_purchase_sale, PageSize::A5);
                self.print_pdf_bytes(&default_name, &bytes);
            }
            PartiesAction::ShareWhatsApp {
                only_purchase_sale,
                detailed,
            } => {
                let (Some(snap), Some(stmt)) = (self.snapshot.as_ref(), self.party_statement.as_ref())
                else {
                    return;
                };
                let bytes = render_party_statement_pdf(
                    &snap.firm,
                    stmt,
                    only_purchase_sale,
                    detailed,
                    PageSize::A4,
                );
                let default_name =
                    Self::ledger_pdf_filename(stmt, only_purchase_sale, PageSize::A4);
                let saved_path = rfd::FileDialog::new()
                    .set_file_name(&default_name)
                    .add_filter("PDF Document", &["pdf"])
                    .save_file()
                    .or_else(|| {
                        let home = std::env::var_os("HOME")
                            .or_else(|| std::env::var_os("USERPROFILE"))
                            .map(std::path::PathBuf::from);
                        let base = home
                            .map(|h| h.join("Downloads"))
                            .filter(|d| d.is_dir())
                            .unwrap_or_else(std::env::temp_dir);
                        Some(base.join(&default_name))
                    });
                let Some(path) = saved_path else {
                    return;
                };
                if let Err(e) = fs::write(&path, &bytes) {
                    self.notify(format!("Failed to save ledger PDF: {e}"), true);
                    return;
                }
                let kind = if only_purchase_sale {
                    "Purchase & Sale Ledger"
                } else {
                    "Ledger Statement"
                };
                let message = format!(
                    "{} — {}\nParty: {}\nPeriod: {} to {}\nClosing Balance: {}\n(PDF attached: {})",
                    snap.firm.name,
                    kind,
                    stmt.party.name,
                    stmt.from_date.format("%d-%m-%Y"),
                    stmt.to_date.format("%d-%m-%Y"),
                    format_balance_inr(stmt.closing_balance, stmt.closing_side),
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&default_name),
                );
                let phone = stmt.party.phone.as_deref().unwrap_or("");
                let url = whatsapp_ledger_url(phone, &message);
                open_url(&url);
                self.notify(
                    format!(
                        "Saved {} — WhatsApp opened! Attach this PDF in the chat.",
                        path.display()
                    ),
                    false,
                );
            }
            PartiesAction::ExportStatementCsv { only_purchase_sale } => {
                let Some(stmt) = self.party_statement.as_ref() else {
                    return;
                };
                let bytes = export_party_statement_csv(stmt, only_purchase_sale);
                let slug = stmt
                    .party
                    .name
                    .to_lowercase()
                    .replace(|c: char| !c.is_alphanumeric(), "-");
                let name = format!(
                    "ledger-{slug}-{}.csv",
                    stmt.to_date.format("%Y-%m-%d")
                );
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
            PartiesAction::OpenUrl(url) => open_url(&url),
        }
    }

    pub(super) fn handle_connect(&mut self, action: ConnectAction, ctx: &egui::Context) {
        match action {
            ConnectAction::None => {}
            ConnectAction::ConnectPostgres { password } => {
                let url = self.config.postgres_url(&password);
                self.connect_state.password = password;
                self.start_connect_async(url, true, ctx.clone());
            }
            ConnectAction::ClearSavedPassword => {
                self.config.saved_db_password = None;
                self.config.remember_db_password = false;
                self.connect_state.password.clear();
                let _ = self.config.save();
                self.notify("Saved DB password cleared.", false);
            }
        }
    }

    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.active_tab = NavTab::Receipts;
            self.refresh_receipts();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
            self.active_tab = NavTab::Payments;
            self.refresh_payments();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
            self.active_tab = NavTab::Purchase;
            self.refresh_purchases();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F4)) {
            self.active_tab = NavTab::Sale;
            self.refresh_sales();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.active_tab = NavTab::Journal;
            self.refresh_journals();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F6)) {
            self.active_tab = NavTab::Ledger;
            self.refresh_parties();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F7)) {
            self.active_tab = NavTab::Crates;
            self.refresh_crates();
        }
        if self.can_view_mis() && ctx.input(|i| i.key_pressed(egui::Key::F8)) {
            self.active_tab = NavTab::Mis;
            self.refresh_mis();
        }
        if self.can_manage_staff() && ctx.input(|i| i.key_pressed(egui::Key::F9)) {
            self.active_tab = NavTab::Staff;
            self.refresh_users();
        }
        if self.can_view_reports() && ctx.input(|i| i.key_pressed(egui::Key::F10)) {
            self.active_tab = NavTab::Reports;
            self.refresh_day_summary();
            self.refresh_financials();
        }
        if self.can_manage_masters() && ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.active_tab = NavTab::Masters;
            self.refresh_masters();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
            self.active_tab = NavTab::Ageing;
            self.refresh_ageing();
        }
        if self.can_write() && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) {
            match self.active_tab {
                NavTab::Receipts => self.receipts_state.entry_open = !self.receipts_state.entry_open,
                NavTab::Payments => self.payments_state.entry_open = !self.payments_state.entry_open,
                NavTab::Purchase => self.purchase_state.entry_open = !self.purchase_state.entry_open,
                NavTab::Sale => self.sale_state.entry_open = !self.sale_state.entry_open,
                NavTab::Journal => self.journal_state.entry_open = !self.journal_state.entry_open,
                NavTab::Crates => self.crates_state.entry_open = !self.crates_state.entry_open,
                _ => {}
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::R)) {
            self.refresh_snapshot();
            self.notify("Refreshed", false);
        }
        if self.current_user.is_some()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::P))
        {
            match self.active_tab {
                NavTab::Ledger => self.handle_parties_action(PartiesAction::PrintStatementPdf {
                    only_purchase_sale: self.parties_state.only_purchase_sale,
                    detailed: self.parties_state.detailed_view,
                }),
                NavTab::Reports => {
                    if let Some(kind) = self.reports_state.active_sub_tab.financial_kind() {
                        self.handle_reports_action(ReportsAction::PrintFinancialPdf(kind));
                    } else {
                        self.handle_reports_action(ReportsAction::PrintPdf);
                    }
                }
                NavTab::Ageing => self.handle_ageing_action(AgeingAction::PrintPdf {
                    side_filter: self.ageing_state.side_filter(),
                }),
                NavTab::Crates => self.handle_crates_action(CratesAction::PrintBalancePdf),
                NavTab::Mis if self.can_view_mis() => {
                    self.handle_mis_action(MisAction::PrintBatchesPdf);
                }
                NavTab::Receipts => {
                    let target = self
                        .receipts_state
                        .preview_voucher
                        .clone()
                        .or_else(|| self.receipts.iter().find(|v| v.status != counts_core::VoucherStatus::Voided).cloned());
                    if let Some(v) = target {
                        self.handle_voucher_action(
                            VoucherSection::Receipts,
                            VoucherViewAction::PrintVoucherPdf(v),
                        );
                    }
                }
                NavTab::Payments => {
                    let target = self
                        .payments_state
                        .preview_voucher
                        .clone()
                        .or_else(|| self.payments.iter().find(|v| v.status != counts_core::VoucherStatus::Voided).cloned());
                    if let Some(v) = target {
                        self.handle_voucher_action(
                            VoucherSection::Payments,
                            VoucherViewAction::PrintVoucherPdf(v),
                        );
                    }
                }
                NavTab::Purchase => {
                    let target = self.purchase_state.preview_trade.clone().or_else(|| {
                        self.purchase_trades
                            .iter()
                            .find(|t| t.status != counts_core::TradeStatus::Voided)
                            .cloned()
                    });
                    if let Some(t) = target {
                        self.handle_trade_action(
                            TradeSection::Purchase,
                            TradeViewAction::PrintTradePdf(t),
                        );
                    }
                }
                NavTab::Sale => {
                    let target = self.sale_state.preview_trade.clone().or_else(|| {
                        self.sale_trades
                            .iter()
                            .find(|t| t.status != counts_core::TradeStatus::Voided)
                            .cloned()
                    });
                    if let Some(t) = target {
                        self.handle_trade_action(
                            TradeSection::Sale,
                            TradeViewAction::PrintTradePdf(t),
                        );
                    }
                }
                NavTab::Journal => {
                    if let Some(v) = self
                        .journals
                        .iter()
                        .find(|v| v.status != counts_core::VoucherStatus::Voided)
                        .cloned()
                    {
                        self.handle_journal_action(JournalAction::PrintVoucherPdf(v));
                    }
                }
                NavTab::Dispatch => {
                    if let Some(d) = self
                        .dispatches
                        .iter()
                        .find(|d| d.status != counts_core::DispatchStatus::Voided)
                        .cloned()
                    {
                        self.handle_dispatch_action(DispatchAction::PrintPdf(d));
                    }
                }
                NavTab::CreditNotes => {
                    if let Some(n) = self
                        .credit_notes
                        .iter()
                        .find(|n| n.status != counts_core::CreditNoteStatus::Voided)
                        .cloned()
                    {
                        self.handle_credit_notes_action(CreditNotesAction::PrintPdf(n));
                    }
                }
                _ => {}
            }
        }
    }
}
