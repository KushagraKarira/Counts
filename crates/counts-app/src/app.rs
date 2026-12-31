use crate::backend::DataBackend;
use crate::theme::{Palette, apply_theme};
use crate::updater::{
    AUTHOR_URL, CURRENT_VERSION, UpdateEvent, Updater, UpdaterState, open_url,
    restart_application,
};
use crate::views;
use crate::views::billing::{BillingAction, BillingState};
use crate::views::cashbook::{CashbookAction, CashbookState};
use crate::views::connect::{ConnectAction, ConnectState};
use crate::views::crates::{CratesAction, CratesState};
use crate::views::parties::{PartiesAction, PartiesState};
use crate::views::settings::SettingsAction;
use chrono::{Local, NaiveDate};
use counts_core::{
    NewVoucherRequest, PartyBalanceSummary, PartyStatement, Trade, VoucherType, parse_amount,
};
use counts_db::config::AppConfig;
use counts_db::{CrateSnapshot, DaybookSnapshot, NewPartyRequest};
use counts_print::{
    ThermalWidth, render_crate_balance_pdf, render_daybook_pdf, render_party_statement_pdf,
    render_trade_escpos, render_trade_pdf, render_voucher_escpos, render_voucher_pdf,
};
use eframe::egui::{self, RichText};
use std::fs;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Cashbook,
    Billing,
    Parties,
    Crates,
    Settings,
}

struct Toast {
    message: String,
    is_error: bool,
    expires_at: Instant,
}

pub struct CountsApp {
    config: AppConfig,
    backend: Option<DataBackend>,
    connect_state: ConnectState,
    active_tab: NavTab,
    selected_date: NaiveDate,
    snapshot: Option<DaybookSnapshot>,
    cashbook_state: CashbookState,
    billing_state: BillingState,
    trades: Vec<Trade>,
    parties_state: PartiesState,
    party_summaries: Vec<PartyBalanceSummary>,
    party_statement: Option<PartyStatement>,
    crates_state: CratesState,
    crate_snapshot: Option<CrateSnapshot>,
    updater: Updater,
    update_banner_dismissed: bool,
    toast: Option<Toast>,
}

impl CountsApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        apply_theme(&cc.egui_ctx, config.dark_mode);
        let today = Local::now().date_naive();

        let mut updater = Updater::default();
        if config.auto_check_updates {
            updater.check_in_background(cc.egui_ctx.clone());
        }

        Self {
            config,
            backend: None,
            connect_state: ConnectState::default(),
            active_tab: NavTab::Cashbook,
            selected_date: today,
            snapshot: None,
            cashbook_state: CashbookState::default(),
            billing_state: BillingState::default(),
            trades: Vec::new(),
            parties_state: PartiesState::default(),
            party_summaries: Vec::new(),
            party_statement: None,
            crates_state: CratesState::default(),
            crate_snapshot: None,
            updater,
            update_banner_dismissed: false,
            toast: None,
        }
    }

    fn notify(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(4),
        });
    }

    fn refresh_snapshot(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_daybook(self.selected_date) {
            Ok(snap) => self.snapshot = Some(snap),
            Err(e) => self.notify(format!("Failed to load daybook: {e}"), true),
        }
        self.refresh_trades();
        self.refresh_parties();
        self.refresh_crates();
    }

    fn refresh_crates(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_crate_snapshot(self.selected_date) {
            Ok(snap) => self.crate_snapshot = Some(snap),
            Err(e) => self.notify(format!("Failed to load crates: {e}"), true),
        }
    }

    fn handle_crates_action(&mut self, action: CratesAction) {
        match action {
            CratesAction::None => {}
            CratesAction::Refresh => {
                self.refresh_crates();
                self.notify("Crates / Bardana refreshed", false);
            }
            CratesAction::PostMovement(req) => {
                if let Some(ref mut backend) = self.backend {
                    match backend.post_crate_movement(req) {
                        Ok(cm) => {
                            self.crates_state.clear_entry();
                            self.refresh_crates();
                            self.notify(format!("Recorded {}", cm.display_number()), false);
                        }
                        Err(e) => self.crates_state.form_error = Some(e.to_string()),
                    }
                }
            }
            CratesAction::CreateCrateType(req) => {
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
                if let Some(ref mut backend) = self.backend {
                    match backend.void_crate_movement(
                        movement_id,
                        &reason,
                        &self.config.operator_name,
                        Some(&self.config.workstation_label),
                    ) {
                        Ok(()) => {
                            self.refresh_crates();
                            self.notify("Movement voided & logged", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            CratesAction::ExportBalancePdf(size) => {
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
                let bytes = render_crate_balance_pdf(
                    &snap.firm,
                    self.selected_date,
                    &csnap.summary,
                    &pending_only,
                    size,
                );
                let name = format!(
                    "crates-bardana-{}-{}.pdf",
                    self.selected_date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
        }
    }

    fn refresh_trades(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_trades(self.selected_date) {
            Ok(list) => self.trades = list,
            Err(e) => self.notify(format!("Failed to load bills: {e}"), true),
        }
    }

    fn handle_billing_action(&mut self, action: BillingAction) {
        match action {
            BillingAction::None => {}
            BillingAction::ChangeDate(d) => {
                self.selected_date = d;
                self.refresh_snapshot();
            }
            BillingAction::Refresh => {
                self.refresh_snapshot();
                self.notify("Bills refreshed", false);
            }
            BillingAction::PostTrade(req) => {
                if let Some(ref mut backend) = self.backend {
                    match backend.post_trade(req) {
                        Ok(trade) => {
                            self.billing_state.clear_entry();
                            self.refresh_snapshot();
                            self.notify(
                                format!("Posted {} (updated Party Khata)", trade.display_number()),
                                false,
                            );
                        }
                        Err(e) => {
                            self.billing_state.form_error = Some(e.to_string());
                        }
                    }
                }
            }
            BillingAction::VoidTrade { trade_id, reason } => {
                if let Some(ref mut backend) = self.backend {
                    match backend.void_trade(
                        trade_id,
                        &reason,
                        &self.config.operator_name,
                        Some(&self.config.workstation_label),
                    ) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Bill voided & Khata journal reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            BillingAction::SaveThermalEscpos(t) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_trade_escpos(&snap.firm, &t, tw);
                let name = format!("{}-thermal.bin", t.display_number());
                self.save_bytes_dialog(&name, &bytes, "ESC/POS Thermal Parchi", "bin");
            }
            BillingAction::SaveTradePdf(t, size) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_trade_pdf(&snap.firm, &t, size);
                let name = format!("{}-{}.pdf", t.display_number(), size.label());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
        }
    }

    fn refresh_parties(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.fetch_party_summaries(self.parties_state.include_archived) {
            Ok(list) => {
                // Auto-select first party if none is selected or the selected one vanished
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

    fn refresh_party_statement(&mut self) {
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
                self.notify(format!("Failed to load party statement: {e}"), true);
            }
        }
    }

    fn handle_parties_action(&mut self, action: PartiesAction) {
        match action {
            PartiesAction::None => {}
            PartiesAction::RefreshList => {
                self.refresh_parties();
                self.notify("Party Khata refreshed", false);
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
                if let Some(ref mut backend) = self.backend {
                    match backend.upsert_party(
                        id,
                        req,
                        &self.config.operator_name,
                        Some(&self.config.workstation_label),
                    ) {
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
                if let Some(ref mut backend) = self.backend {
                    match backend.set_party_active(
                        party_id,
                        active,
                        &self.config.operator_name,
                        Some(&self.config.workstation_label),
                    ) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            let msg = if active {
                                "Party restored"
                            } else {
                                "Party archived"
                            };
                            self.notify(msg, false);
                        }
                        Err(e) => self.notify(format!("Update failed: {e}"), true),
                    }
                }
            }
            PartiesAction::ExportStatementPdf(size) => {
                let (Some(snap), Some(stmt)) = (self.snapshot.as_ref(), self.party_statement.as_ref())
                else {
                    return;
                };
                let bytes = render_party_statement_pdf(&snap.firm, stmt, size);
                let safe_name: String = stmt
                    .party
                    .name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                let default_name = format!(
                    "khata-{}-{}-{}.pdf",
                    safe_name.trim_matches('-').to_lowercase(),
                    stmt.to_date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&default_name, &bytes, "PDF Document", "pdf");
            }
        }
    }

    fn handle_connect(&mut self, action: ConnectAction) {
        match action {
            ConnectAction::None => {}
            ConnectAction::ConnectPostgres { password } => {
                let url = self.config.postgres_url(&password);
                match DataBackend::connect_postgres(&url) {
                    Ok(backend) => {
                        let _ = self.config.save();
                        self.backend = Some(backend);
                        self.connect_state.status_error = None;
                        self.refresh_snapshot();
                        self.notify("Connected to PostgreSQL server", false);
                    }
                    Err(e) => {
                        self.connect_state.status_error =
                            Some(format!("Connection failed: {e}"));
                    }
                }
            }
            ConnectAction::OpenPreview => {
                let backend = DataBackend::preview(self.selected_date);
                self.backend = Some(backend);
                self.refresh_snapshot();
                self.notify("Opened Preview Mode (in-memory sample data)", false);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.active_tab = NavTab::Cashbook;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.active_tab = NavTab::Parties;
            self.refresh_parties();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F6)) {
            self.active_tab = NavTab::Billing;
            self.refresh_trades();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F7)) {
            self.active_tab = NavTab::Crates;
            self.refresh_crates();
        }
        if self.active_tab == NavTab::Cashbook {
            if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                self.cashbook_state.voucher_type = VoucherType::Receipt;
                self.cashbook_state.entry_open = true;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
                self.cashbook_state.voucher_type = VoucherType::Payment;
                self.cashbook_state.entry_open = true;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F4)) {
                self.cashbook_state.voucher_type = VoucherType::AdvanceUdhaar;
                self.cashbook_state.entry_open = true;
            }
        }
    }

    fn handle_cashbook_action(&mut self, action: CashbookAction) {
        match action {
            CashbookAction::None => {}
            CashbookAction::ChangeDate(d) => {
                self.selected_date = d;
                self.refresh_snapshot();
            }
            CashbookAction::Refresh => {
                self.refresh_snapshot();
                self.notify("Daybook refreshed", false);
            }
            CashbookAction::PostVoucher {
                voucher_type,
                payment_mode,
                cash_or_bank_account_id,
                counter_account_id,
                party_id,
                party_name,
                amount_text,
                reference_no,
                narration,
            } => {
                let amount = match parse_amount(&amount_text) {
                    Ok(a) => a,
                    Err(e) => {
                        self.cashbook_state.form_error = Some(e.to_string());
                        return;
                    }
                };
                let req = NewVoucherRequest {
                    voucher_date: self.selected_date,
                    voucher_type,
                    payment_mode,
                    party_id,
                    party_name,
                    cash_or_bank_account_id,
                    counter_account_id,
                    amount,
                    reference_no: if reference_no.trim().is_empty() {
                        None
                    } else {
                        Some(reference_no.trim().to_string())
                    },
                    narration,
                    created_by: self.config.operator_name.clone(),
                    workstation: Some(self.config.workstation_label.clone()),
                };
                if let Some(ref mut backend) = self.backend {
                    match backend.post_voucher(req) {
                        Ok(v) => {
                            self.cashbook_state.clear_entry_fields();
                            self.refresh_snapshot();
                            self.notify(format!("Posted {}", v.display_number()), false);
                        }
                        Err(e) => {
                            self.cashbook_state.form_error = Some(e.to_string());
                        }
                    }
                }
            }
            CashbookAction::CreateQuickParty {
                name,
                party_type,
                village,
                phone,
            } => {
                let req = NewPartyRequest {
                    name,
                    party_type,
                    village_or_city: if village.is_empty() {
                        None
                    } else {
                        Some(village)
                    },
                    phone: if phone.is_empty() { None } else { Some(phone) },
                    gstin: None,
                };
                if let Some(ref mut backend) = self.backend {
                    match backend.create_party(req) {
                        Ok(pt) => {
                            self.cashbook_state.party_id = Some(pt.id);
                            self.refresh_snapshot();
                            self.notify(format!("Added party '{}'", pt.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to add party: {e}"), true),
                    }
                }
            }
            CashbookAction::VoidVoucher { voucher_id, reason } => {
                if let Some(ref mut backend) = self.backend {
                    match backend.void_voucher(
                        voucher_id,
                        &reason,
                        &self.config.operator_name,
                        Some(&self.config.workstation_label),
                    ) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Voucher voided and logged", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            CashbookAction::SaveThermalEscpos(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let width = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_voucher_escpos(&snap.firm, &v, width);
                let default_name = format!("{}-thermal.bin", v.display_number());
                self.save_bytes_dialog(&default_name, &bytes, "ESC/POS Thermal Slip", "bin");
            }
            CashbookAction::SaveVoucherPdf(v, size) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, size);
                let default_name = format!("{}-{}.pdf", v.display_number(), size.label());
                self.save_bytes_dialog(&default_name, &bytes, "PDF Document", "pdf");
            }
            CashbookAction::SaveDaybookPdf(size) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_daybook_pdf(
                    &snap.firm,
                    snap.date,
                    &snap.summary,
                    &snap.vouchers,
                    size,
                );
                let default_name = format!("daybook-{}.pdf", snap.date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&default_name, &bytes, "PDF Document", "pdf");
            }
        }
    }

    fn save_bytes_dialog(&mut self, file_name: &str, bytes: &[u8], filter_name: &str, ext: &str) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(file_name)
            .add_filter(filter_name, &[ext])
            .save_file()
        else {
            return;
        };
        match fs::write(&path, bytes) {
            Ok(()) => self.notify(format!("Saved {}", path.display()), false),
            Err(e) => self.notify(format!("Save failed: {e}"), true),
        }
    }
}

impl eframe::App for CountsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::for_mode(self.config.dark_mode);

        // Poll background GitHub Releases updater
        if let Some(ev) = self.updater.poll() {
            match ev {
                UpdateEvent::Available(info) => {
                    self.update_banner_dismissed = false;
                    self.notify(format!("Counts {} is available!", info.version), false);
                }
                UpdateEvent::Installed { version } => {
                    self.notify(
                        format!("Counts {version} installed — restart to apply."),
                        false,
                    );
                }
                UpdateEvent::Error(err) => {
                    // Only toast errors when the user isn't offline on startup or is in Settings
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

        if self.backend.is_none() {
            egui::CentralPanel::default().show(ui, |ui| {
                let action =
                    views::connect::show(ui, &mut self.config, &mut self.connect_state, p);
                self.handle_connect(action);
            });
            return;
        }

        self.handle_shortcuts(&ctx);

        let is_preview = self
            .backend
            .as_ref()
            .is_some_and(DataBackend::is_preview);
        let backend_label = self
            .backend
            .as_ref()
            .map(DataBackend::label)
            .unwrap_or("Disconnected")
            .to_string();

        // Sidebar navigation
        egui::Panel::left("counts_nav")
            .resizable(false)
            .exact_size(210.0)
            .show(ui, |ui| {
                ui.add_space(10.0);
                ui.label(RichText::new("Counts").size(22.0).strong().color(p.accent));
                ui.label(
                    RichText::new("JJ Fruits  •  Wholesale")
                        .size(11.5)
                        .color(p.text_muted),
                );
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(8.0);

                for (tab, label) in [
                    (NavTab::Cashbook, "Cashbook / Daybook"),
                    (NavTab::Billing, "Billing & Auctions"),
                    (NavTab::Parties, "Party Khata"),
                    (NavTab::Crates, "Crates / Bardana"),
                    (NavTab::Settings, "Settings & Updates"),
                ] {
                    let selected = self.active_tab == tab;
                    let text = if selected {
                        RichText::new(label).strong().color(p.accent)
                    } else {
                        RichText::new(label)
                    };
                    if ui
                        .add_sized([186.0, 32.0], egui::Button::selectable(selected, text))
                        .clicked()
                    {
                        self.active_tab = tab;
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(6.0);
                    ui.hyperlink_to(
                        RichText::new("kushagrakarira.com").size(10.5).color(p.accent),
                        AUTHOR_URL,
                    );
                    ui.label(
                        RichText::new(format!("By Kushagra Karira  •  v{CURRENT_VERSION}"))
                            .size(10.5)
                            .color(p.text_muted),
                    );
                    ui.add_space(4.0);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("PC: {}", self.config.workstation_label))
                            .size(11.0)
                            .color(p.text_muted),
                    );
                    ui.label(
                        RichText::new(format!("User: {}", self.config.operator_name))
                            .size(11.0)
                            .color(p.text_muted),
                    );
                    let badge_color = if is_preview { p.udhaar } else { p.inflow };
                    ui.label(RichText::new(&backend_label).size(11.0).strong().color(badge_color));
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
            // Non-intrusive auto-update banner
            if !self.update_banner_dismissed {
                match self.updater.state.clone() {
                    UpdaterState::Available(info) => {
                        egui::Frame::new()
                            .fill(p.bg_card)
                            .stroke(egui::Stroke::new(1.0, p.accent))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "New update available: Counts {}",
                                            info.version
                                        ))
                                        .strong()
                                        .color(p.accent),
                                    );
                                    if info.asset_url.is_some()
                                        && ui.small_button("Update Now").clicked()
                                    {
                                        self.updater
                                            .install_in_background(info.clone(), ctx.clone());
                                    }
                                    if ui.small_button("Release Notes").clicked() {
                                        open_url(&info.html_url);
                                    }
                                    if ui.small_button("Later").clicked() {
                                        self.update_banner_dismissed = true;
                                    }
                                });
                            });
                        ui.add_space(6.0);
                    }
                    UpdaterState::Installed { version } => {
                        egui::Frame::new()
                            .fill(p.bg_card)
                            .stroke(egui::Stroke::new(1.0, p.inflow))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Counts {version} is installed and ready."
                                        ))
                                        .strong()
                                        .color(p.inflow),
                                    );
                                    if ui.small_button("Restart Now").clicked()
                                        && let Err(e) = restart_application()
                                    {
                                        self.notify(e, true);
                                    }
                                });
                            });
                        ui.add_space(6.0);
                    }
                    _ => {}
                }
            }

            if is_preview {
                egui::Frame::new()
                    .fill(p.warning_bg)
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(
                                    "Preview Mode — changes are kept in memory only. Connect PostgreSQL in Settings for multi-PC saving.",
                                )
                                .color(p.warning_fg)
                                .size(12.0),
                            );
                        });
                    });
                ui.add_space(8.0);
            }

            match self.active_tab {
                NavTab::Cashbook => {
                    if let Some(snap) = self.snapshot.clone() {
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::cashbook::show(
                            ui,
                            &snap,
                            &mut self.cashbook_state,
                            tw,
                            p,
                        );
                        self.handle_cashbook_action(action);
                    }
                }
                NavTab::Billing => {
                    if let Some(snap) = self.snapshot.clone() {
                        let trades = self.trades.clone();
                        let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                        let action = views::billing::show(
                            ui,
                            self.selected_date,
                            &snap.firm,
                            &snap.parties,
                            &trades,
                            &mut self.billing_state,
                            &self.config.operator_name,
                            &self.config.workstation_label,
                            tw,
                            p,
                        );
                        self.handle_billing_action(action);
                    }
                }
                NavTab::Parties => {
                    let summaries = self.party_summaries.clone();
                    let stmt = self.party_statement.clone();
                    let action = views::parties::show(
                        ui,
                        &summaries,
                        stmt.as_ref(),
                        &mut self.parties_state,
                        p,
                    );
                    self.handle_parties_action(action);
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
                            &self.config.operator_name,
                            &self.config.workstation_label,
                            p,
                        );
                        self.handle_crates_action(action);
                    }
                }
                NavTab::Settings => {
                    if let Some(mut firm) = self.snapshot.as_ref().map(|s| s.firm.clone()) {
                        let action = views::settings::show(
                            ui,
                            &mut self.config,
                            &mut firm,
                            &backend_label,
                            &self.updater.state,
                            p,
                        );
                        match action {
                            SettingsAction::None => {}
                            SettingsAction::SaveConfig => {
                                apply_theme(&ctx, self.config.dark_mode);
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
                            SettingsAction::SaveFirm(updated) => {
                                if let Some(ref mut backend) = self.backend {
                                    match backend.update_firm(&updated) {
                                        Ok(()) => {
                                            self.refresh_snapshot();
                                            self.notify("Firm profile saved", false);
                                        }
                                        Err(e) => self.notify(format!("Save failed: {e}"), true),
                                    }
                                }
                            }
                            SettingsAction::Disconnect => {
                                self.backend = None;
                                self.snapshot = None;
                                self.trades.clear();
                                self.party_summaries.clear();
                                self.party_statement = None;
                                self.parties_state.selected_party_id = None;
                                self.crate_snapshot = None;
                                self.active_tab = NavTab::Cashbook;
                            }
                            SettingsAction::CheckForUpdates => {
                                self.updater.check_in_background(ctx.clone());
                            }
                            SettingsAction::InstallUpdate(info) => {
                                self.updater.install_in_background(info, ctx.clone());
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
            }
        });
    }
}
