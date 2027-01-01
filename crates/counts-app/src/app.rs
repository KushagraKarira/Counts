use crate::backend::DataBackend;
use crate::theme::{
    Palette, apply_theme, brand_header, install_fonts, os_theme_label, sidebar_nav_button,
};
use crate::updater::{
    AUTHOR_URL, CURRENT_VERSION, UpdateEvent, Updater, UpdaterState, open_url,
    restart_application,
};
use crate::views;
use crate::views::ageing::{AgeingAction, AgeingState};
use crate::views::connect::{ConnectAction, ConnectState};
use crate::views::crates::{CratesAction, CratesState};
use crate::views::credit_notes::{CreditNotesAction, CreditNotesState};
use crate::views::dispatch::{DispatchAction, DispatchState};
use crate::views::journal::{JournalAction, JournalState};
use crate::views::login::{LoginAction, LoginState};
use crate::views::masters::{MastersAction, MastersState};
use crate::views::mis::{MisAction, MisState};
use crate::views::parties::{PartiesAction, PartiesState};
use crate::views::reports::{ReportsAction, ReportsState};
use crate::views::settings::SettingsAction;
use crate::views::staff::{StaffAction, StaffState};
use crate::views::trading::{TradeSection, TradeSectionState, TradeViewAction};
use crate::views::vouchers::{VoucherSection, VoucherSectionState, VoucherViewAction};
use chrono::{Local, NaiveDate};
use counts_core::{
    AgeingReport, BillSide, Commodity, CreditNote, DaySummaryReport, Dispatch,
    FinancialReportsBundle, PartyBalanceSummary, PartyStatement, Trade, UserAccount, UserRole,
    Voucher, VoucherType, export_ageing_csv, export_crate_balances_csv, export_credit_notes_csv,
    export_day_summary_csv, export_dispatches_csv, export_mis_batches_csv,
    export_party_statement_csv, export_trades_csv, export_trial_balance_csv, export_vouchers_csv,
    format_balance_inr, whatsapp_ledger_url,
};
use counts_db::config::{AppConfig, PrinterMode};
use counts_db::{CrateSnapshot, DaybookSnapshot, DbError, MisSnapshot};
use counts_print::{
    PageSize, ThermalTransport, ThermalWidth, render_ageing_pdf, render_crate_balance_pdf,
    render_credit_note_pdf, render_day_summary_escpos, render_day_summary_pdf,
    render_dispatch_escpos, render_dispatch_pdf, render_financial_report_pdf,
    render_mis_batches_pdf, render_party_statement_pdf, render_test_slip_escpos,
    render_trade_escpos, render_trade_pdf, render_voucher_escpos, render_voucher_pdf,
    send_escpos_raw,
};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Receipts,
    Payments,
    Purchase,
    Sale,
    CreditNotes,
    Journal,
    Ledger,
    Ageing,
    Crates,
    Dispatch,
    Mis,
    Reports,
    Staff,
    Masters,
    Settings,
}

struct Toast {
    message: String,
    is_error: bool,
    expires_at: Instant,
}

struct PendingConnect {
    rx: Receiver<Result<(DataBackend, bool), DbError>>,
    save_on_success: bool,
}

pub struct CountsApp {
    config: AppConfig,
    backend: Option<DataBackend>,
    connect_state: ConnectState,
    pending_connect: Option<PendingConnect>,
    current_user: Option<UserAccount>,
    needs_root_bootstrap: bool,
    login_state: LoginState,
    active_tab: NavTab,
    selected_date: NaiveDate,
    snapshot: Option<DaybookSnapshot>,

    // Voucher & Trade sections
    receipts_state: VoucherSectionState,
    receipts: Vec<Voucher>,
    payments_state: VoucherSectionState,
    payments: Vec<Voucher>,
    purchase_state: TradeSectionState,
    purchase_trades: Vec<Trade>,
    sale_state: TradeSectionState,
    sale_trades: Vec<Trade>,
    credit_notes_state: CreditNotesState,
    credit_notes: Vec<CreditNote>,
    dispatch_state: DispatchState,
    dispatches: Vec<Dispatch>,
    recent_trades: Vec<Trade>,
    journal_state: JournalState,
    journals: Vec<Voucher>,

    // Ledger, Crates, MIS, Reports, Staff, Masters, Settings
    parties_state: PartiesState,
    party_summaries: Vec<PartyBalanceSummary>,
    party_statement: Option<PartyStatement>,
    ageing_state: AgeingState,
    ageing_report: Option<AgeingReport>,
    crates_state: CratesState,
    crate_snapshot: Option<CrateSnapshot>,
    mis_state: MisState,
    mis_snapshot: Option<MisSnapshot>,
    reports_state: ReportsState,
    day_summary_report: Option<DaySummaryReport>,
    financial_bundle: Option<FinancialReportsBundle>,
    staff_state: StaffState,
    users: Vec<UserAccount>,
    masters_state: MastersState,
    all_commodities: Vec<Commodity>,
    settings_firm_draft: Option<counts_core::Firm>,
    updater: Updater,
    update_banner_dismissed: bool,
    toast: Option<Toast>,

    // Async thermal printer spooler channel
    egui_ctx: egui::Context,
    pending_print: Option<Receiver<Result<String, String>>>,

    // Multi-PC live auto-refresh via PostgreSQL LISTEN/NOTIFY
    live_rx: Option<Receiver<String>>,
    live_connected: Option<Arc<AtomicBool>>,
    live_dirty_tables: HashSet<String>,
    live_last_event: Option<Instant>,
    live_last_refresh: Option<Instant>,
}

impl CountsApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, config.theme_mode);
        let today = Local::now().date_naive();

        let mut updater = Updater::default();
        if config.auto_check_updates {
            updater.check_in_background(cc.egui_ctx.clone());
        }

        let connect_state = ConnectState::from_config(&config);
        let mut app = Self {
            config,
            backend: None,
            connect_state,
            pending_connect: None,
            current_user: None,
            needs_root_bootstrap: false,
            login_state: LoginState::default(),
            active_tab: NavTab::Receipts,
            selected_date: today,
            snapshot: None,
            receipts_state: VoucherSectionState::new(VoucherSection::Receipts, today),
            receipts: Vec::new(),
            payments_state: VoucherSectionState::new(VoucherSection::Payments, today),
            payments: Vec::new(),
            purchase_state: TradeSectionState::new(TradeSection::Purchase, today),
            purchase_trades: Vec::new(),
            sale_state: TradeSectionState::new(TradeSection::Sale, today),
            sale_trades: Vec::new(),
            credit_notes_state: CreditNotesState::new(today),
            credit_notes: Vec::new(),
            dispatch_state: DispatchState::new(today),
            dispatches: Vec::new(),
            recent_trades: Vec::new(),
            journal_state: JournalState::default(),
            journals: Vec::new(),
            parties_state: PartiesState::default(),
            party_summaries: Vec::new(),
            party_statement: None,
            ageing_state: AgeingState::default(),
            ageing_report: None,
            crates_state: CratesState::default(),
            crate_snapshot: None,
            mis_state: MisState::default(),
            mis_snapshot: None,
            reports_state: ReportsState::default(),
            day_summary_report: None,
            financial_bundle: None,
            staff_state: StaffState::default(),
            users: Vec::new(),
            masters_state: MastersState::default(),
            all_commodities: Vec::new(),
            settings_firm_draft: None,
            updater,
            update_banner_dismissed: false,
            toast: None,
            egui_ctx: cc.egui_ctx.clone(),
            pending_print: None,
            live_rx: None,
            live_connected: None,
            live_dirty_tables: HashSet::new(),
            live_last_event: None,
            live_last_refresh: None,
        };

        // Automatically connect in the background if COUNTS_DATABASE_URL or saved credentials exist.
        if let Some(url) = app.config.auto_connect_url() {
            app.start_connect_async(url, false, cc.egui_ctx.clone());
        }

        app
    }

    fn start_connect_async(&mut self, url: String, save_on_success: bool, ctx: egui::Context) {
        if self.pending_connect.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.connect_state.connecting = true;
        self.connect_state.status_error = None;
        self.pending_connect = Some(PendingConnect {
            rx,
            save_on_success,
        });

        thread::spawn(move || {
            let result = DataBackend::connect_postgres(&url).map(|backend| {
                let needs_bootstrap = !backend.has_any_users().unwrap_or(true);
                (backend, needs_bootstrap)
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn poll_connect(&mut self, ctx: &egui::Context) {
        let Some(ref pending) = self.pending_connect else {
            return;
        };
        let Ok(res) = pending.rx.try_recv() else {
            return;
        };
        let save_on_success = pending.save_on_success;
        self.pending_connect = None;
        self.connect_state.connecting = false;

        match res {
            Ok((backend, needs_bootstrap)) => {
                if save_on_success {
                    if self.config.remember_db_password && !self.connect_state.password.is_empty() {
                        self.config.saved_db_password = Some(self.connect_state.password.clone());
                    } else if !self.config.remember_db_password {
                        self.config.saved_db_password = None;
                    }
                    let _ = self.config.save();
                }
                let (rx, connected) = backend.spawn_live_listener(ctx.clone());
                self.live_rx = Some(rx);
                self.live_connected = Some(connected);
                self.live_dirty_tables.clear();
                self.needs_root_bootstrap = needs_bootstrap;
                self.backend = Some(backend);
                self.current_user = None;
                self.login_state.clear_secrets();
                self.connect_state.status_error = None;
                if needs_bootstrap {
                    self.notify("Connected — create the initial admin account.", false);
                } else {
                    self.notify("Connected to PostgreSQL — please sign in.", false);
                }
            }
            Err(e) => {
                self.connect_state.status_error = Some(format!("Connection failed: {e}"));
            }
        }
    }

    fn current_role(&self) -> Option<UserRole> {
        self.current_user.as_ref().map(|u| u.role)
    }

    fn current_actor(&self) -> String {
        self.current_user
            .as_ref()
            .map(|u| u.username.clone())
            .unwrap_or_else(|| self.config.operator_name.clone())
    }

    fn can_write(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_write())
    }

    fn can_view_mis(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_view_mis())
    }

    fn can_view_reports(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_view_reports())
    }

    fn can_manage_staff(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_manage_staff())
    }

    fn can_manage_masters(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_manage_masters())
    }

    fn is_root(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_manage_settings())
    }

    fn notify(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(5),
        });
    }

    fn require_write(&mut self) -> bool {
        if self.can_write() {
            true
        } else {
            self.notify("Permission denied: `emp` role is read-only.", true);
            false
        }
    }

    fn require_masters(&mut self) -> bool {
        if self.can_manage_masters() {
            true
        } else {
            self.notify(
                "Permission denied: only admin accounts can edit parties or fruits.",
                true,
            );
            false
        }
    }

    fn require_root(&mut self) -> bool {
        if self.is_root() {
            true
        } else {
            self.notify("Permission denied: restricted system setting.", true);
            false
        }
    }

    fn clear_session_data(&mut self) {
        self.current_user = None;
        self.login_state.clear_secrets();
        self.snapshot = None;
        self.receipts.clear();
        self.payments.clear();
        self.purchase_trades.clear();
        self.sale_trades.clear();
        self.credit_notes.clear();
        self.dispatches.clear();
        self.recent_trades.clear();
        self.journals.clear();
        self.party_summaries.clear();
        self.party_statement = None;
        self.parties_state.selected_party_id = None;
        self.ageing_report = None;
        self.crate_snapshot = None;
        self.mis_snapshot = None;
        self.day_summary_report = None;
        self.financial_bundle = None;
        self.users.clear();
        self.staff_state = StaffState::default();
        self.masters_state = MastersState::default();
        self.all_commodities.clear();
        self.settings_firm_draft = None;
        self.active_tab = NavTab::Receipts;
    }

    fn sign_out(&mut self) {
        self.clear_session_data();
        if let Some(ref backend) = self.backend {
            self.needs_root_bootstrap = !backend.has_any_users().unwrap_or(true);
        }
        self.notify("Signed out.", false);
    }

    fn disconnect_db(&mut self) {
        self.clear_session_data();
        self.backend = None;
        self.live_rx = None;
        self.live_connected = None;
        self.live_dirty_tables.clear();
        self.live_last_event = None;
        self.live_last_refresh = None;
        self.needs_root_bootstrap = false;
    }

    fn poll_print(&mut self) {
        let done = self.pending_print.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(Some(res)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
        });
        if let Some(outcome) = done {
            self.pending_print = None;
            match outcome {
                Some(Ok(msg)) => self.notify(msg, false),
                Some(Err(err)) => self.notify(err, true),
                None => self.notify("Print job exited unexpectedly.", true),
            }
        }
    }

    fn poll_live_updates(&mut self, ctx: &egui::Context) {
        let mut got_change = false;
        if let Some(ref rx) = self.live_rx {
            while let Ok(payload) = rx.try_recv() {
                let tbl = payload.trim();
                if !tbl.is_empty() {
                    self.live_dirty_tables.insert(tbl.to_string());
                    got_change = true;
                }
            }
        }
        if got_change && self.current_user.is_some() {
            self.live_last_event = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(420));
        }

        if !self.live_dirty_tables.is_empty()
            && self.current_user.is_some()
            && let Some(last_ev) = self.live_last_event
        {
            let now = Instant::now();
            let debounced = now.duration_since(last_ev) >= Duration::from_millis(400);
            let cooled = self
                .live_last_refresh
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(800));
            if debounced && cooled {
                let tables = std::mem::take(&mut self.live_dirty_tables);
                self.live_last_refresh = Some(now);
                self.refresh_for_tables(&tables);
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    fn refresh_for_tables(&mut self, tables: &HashSet<String>) {
        let has = |name: &str| tables.contains(name);
        let vouchers_changed = has("vouchers") || has("voucher_bill_allocations");
        let trades_changed = has("trades");
        let cn_changed = has("credit_notes");
        let disp_changed = has("dispatches");
        let crates_changed = has("crate_movements") || has("crate_types");
        let parties_changed = has("parties");
        let commodities_changed = has("commodities");
        let firms_changed = has("firms");
        let users_changed = has("users");

        let ledger_changed = vouchers_changed || trades_changed || cn_changed || disp_changed;
        let known_any = ledger_changed
            || crates_changed
            || parties_changed
            || commodities_changed
            || firms_changed
            || users_changed;
        if !known_any {
            // Unknown table payload: safely refresh everything.
            self.refresh_snapshot();
            return;
        }

        if ledger_changed || parties_changed || commodities_changed || firms_changed {
            self.refresh_daybook();
        }
        if vouchers_changed || trades_changed || cn_changed || disp_changed {
            self.refresh_receipts();
            self.refresh_payments();
            self.refresh_journals();
        }
        if trades_changed || cn_changed {
            self.refresh_purchases();
            self.refresh_sales();
            self.refresh_recent_trades();
        }
        if cn_changed || trades_changed {
            self.refresh_credit_notes();
        }
        if disp_changed || trades_changed {
            self.refresh_dispatches();
        }
        if ledger_changed || parties_changed {
            self.refresh_parties();
            self.refresh_ageing();
        }
        if crates_changed || parties_changed {
            self.refresh_crates();
        }
        if (ledger_changed || parties_changed || commodities_changed) && self.can_view_mis() {
            self.refresh_mis();
        }
        if (ledger_changed || parties_changed) && self.can_view_reports() {
            self.refresh_day_summary();
            self.refresh_financials();
        }
        if users_changed && self.can_manage_staff() {
            self.refresh_users();
        }
        if (parties_changed || commodities_changed) && self.can_manage_masters() {
            self.refresh_masters();
        }
    }

    fn refresh_daybook(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_daybook(self.selected_date) {
            Ok(snap) => {
                self.settings_firm_draft = Some(snap.firm.clone());
                self.snapshot = Some(snap);
            }
            Err(e) => self.notify(format!("Failed to load firm data: {e}"), true),
        }
    }

    fn refresh_recent_trades(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        let bill_from = self.selected_date - chrono::Duration::days(180);
        if let Ok(trades) = backend.load_trades_range(bill_from, self.selected_date) {
            self.recent_trades = trades;
        }
    }

    fn refresh_snapshot(&mut self) {
        if self.backend.is_none() {
            return;
        }
        self.refresh_daybook();
        self.refresh_receipts();
        self.refresh_payments();
        self.refresh_purchases();
        self.refresh_sales();
        self.refresh_recent_trades();
        self.refresh_credit_notes();
        self.refresh_dispatches();
        self.refresh_journals();
        self.refresh_parties();
        self.refresh_ageing();
        self.refresh_crates();
        if self.can_view_mis() {
            self.refresh_mis();
        }
        if self.can_view_reports() {
            self.refresh_day_summary();
            self.refresh_financials();
        }
        if self.can_manage_staff() {
            self.refresh_users();
        }
        if self.can_manage_masters() {
            self.refresh_masters();
        }
    }

    fn send_thermal_escpos(&mut self, fallback_filename: &str, bytes: &[u8]) {
        let transport = match self.config.printer_mode {
            PrinterMode::SystemQueue => ThermalTransport::SystemQueue,
            PrinterMode::DevicePath => ThermalTransport::DevicePath,
            PrinterMode::RawTcp => ThermalTransport::RawTcp,
            PrinterMode::SaveFile => {
                self.save_bytes_dialog(fallback_filename, bytes, "ESC/POS Thermal Slip", "bin");
                return;
            }
        };
        if self.pending_print.is_some() {
            self.notify("Another thermal print job is still sending...", true);
            return;
        }
        let target = self.config.default_printer_target.clone();
        let copies = self.config.printer_copies;
        let auto_cut = self.config.printer_auto_cut;
        let data = bytes.to_vec();
        let ctx = self.egui_ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending_print = Some(rx);
        self.notify("Sending to thermal printer...", false);
        thread::spawn(move || {
            let res = send_escpos_raw(transport, &target, &data, copies, auto_cut);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn refresh_dispatches(&mut self) {
        let disp_res = {
            let Some(ref backend) = self.backend else {
                return;
            };
            backend.load_dispatches_range(
                self.dispatch_state.from_date,
                self.dispatch_state.to_date,
            )
        };
        match disp_res {
            Ok(list) => self.dispatches = list,
            Err(e) => self.notify(format!("Failed to load dispatches: {e}"), true),
        }
    }

    fn handle_dispatch_action(&mut self, action: DispatchAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            DispatchAction::None => {}
            DispatchAction::Refresh => self.refresh_dispatches(),
            DispatchAction::Post(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_dispatch(req) {
                        Ok(d) => {
                            self.dispatch_state.clear_form(self.selected_date);
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify(
                                format!("Saved {} (Vehicle {})", d.display_number(), d.vehicle_no),
                                false,
                            );
                        }
                        Err(e) => self.dispatch_state.form_error = Some(e.to_string()),
                    }
                }
            }
            DispatchAction::UpdateStatus {
                dispatch_id,
                status,
            } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.update_dispatch_status(dispatch_id, status, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_dispatches();
                            self.notify(format!("Dispatch marked {}", status.label()), false);
                        }
                        Err(e) => self.notify(format!("Status update failed: {e}"), true),
                    }
                }
            }
            DispatchAction::Void {
                dispatch_id,
                reason,
            } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_dispatch(dispatch_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify("Dispatch voided & linked freight reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            DispatchAction::ExportPdf { dispatch, size } => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_dispatch_pdf(&snap.firm, &dispatch, size);
                let name = format!("{}-{}.pdf", dispatch.display_number(), size.label());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            DispatchAction::PrintThermal(dispatch) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_dispatch_escpos(&snap.firm, &dispatch, tw);
                let name = format!("{}-gatepass.bin", dispatch.display_number());
                self.send_thermal_escpos(&name, &bytes);
            }
            DispatchAction::ExportCsv(rows) => {
                let bytes = export_dispatches_csv(&rows);
                let name = format!("dispatches-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    fn refresh_credit_notes(&mut self) {
        let cn_res = {
            let Some(ref backend) = self.backend else {
                return;
            };
            backend.load_credit_notes_range(
                self.credit_notes_state.from_date,
                self.credit_notes_state.to_date,
            )
        };
        match cn_res {
            Ok(list) => self.credit_notes = list,
            Err(e) => self.notify(format!("Failed to load credit notes: {e}"), true),
        }
    }

    fn handle_credit_notes_action(&mut self, action: CreditNotesAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            CreditNotesAction::None => {}
            CreditNotesAction::Refresh => {
                self.refresh_credit_notes();
            }
            CreditNotesAction::Post(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_credit_note(req) {
                        Ok(note) => {
                            self.credit_notes_state.clear_form(self.selected_date);
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify(
                                format!(
                                    "Issued {} for {} (ledger & P&L updated)",
                                    note.display_number(),
                                    note.party_name
                                ),
                                false,
                            );
                        }
                        Err(e) => self.credit_notes_state.form_error = Some(e.to_string()),
                    }
                }
            }
            CreditNotesAction::Void { note_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_credit_note(note_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify("Note voided and ledger entry reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            CreditNotesAction::ExportPdf { note, size } => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_credit_note_pdf(&snap.firm, &note, size);
                let name = format!("{}-{}.pdf", note.display_number(), size.label());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            CreditNotesAction::ExportCsv(rows) => {
                let bytes = export_credit_notes_csv(&rows);
                let name = format!("credit-notes-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    fn refresh_receipts(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_vouchers_range(
            VoucherSection::Receipts.voucher_types(),
            self.receipts_state.from_date,
            self.receipts_state.to_date,
        ) {
            Ok(list) => self.receipts = list,
            Err(e) => self.notify(format!("Failed to load receipts: {e}"), true),
        }
    }

    fn refresh_payments(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_vouchers_range(
            VoucherSection::Payments.voucher_types(),
            self.payments_state.from_date,
            self.payments_state.to_date,
        ) {
            Ok(list) => self.payments = list,
            Err(e) => self.notify(format!("Failed to load payments: {e}"), true),
        }
    }

    fn refresh_purchases(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_trades_range(self.purchase_state.from_date, self.purchase_state.to_date)
        {
            Ok(list) => self.purchase_trades = list,
            Err(e) => self.notify(format!("Failed to load purchases: {e}"), true),
        }
    }

    fn refresh_sales(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_trades_range(self.sale_state.from_date, self.sale_state.to_date) {
            Ok(list) => self.sale_trades = list,
            Err(e) => self.notify(format!("Failed to load sales: {e}"), true),
        }
    }

    fn refresh_journals(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_vouchers_range(
            &[VoucherType::Journal],
            self.journal_state.from_date,
            self.journal_state.to_date,
        ) {
            Ok(list) => self.journals = list,
            Err(e) => self.notify(format!("Failed to load journals: {e}"), true),
        }
    }

    fn handle_voucher_action(&mut self, section: VoucherSection, action: VoucherViewAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            VoucherViewAction::None => {}
            VoucherViewAction::ChangeDateRange { from, to } => match section {
                VoucherSection::Receipts => {
                    self.receipts_state.from_date = from;
                    self.receipts_state.to_date = to;
                    self.refresh_receipts();
                }
                VoucherSection::Payments => {
                    self.payments_state.from_date = from;
                    self.payments_state.to_date = to;
                    self.refresh_payments();
                }
            },
            VoucherViewAction::Refresh => {
                self.refresh_snapshot();
                self.notify(format!("{} refreshed", section.title()), false);
            }
            VoucherViewAction::PostVoucher(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_voucher(req) {
                        Ok(v) => {
                            match section {
                                VoucherSection::Receipts => self.receipts_state.clear_entry(),
                                VoucherSection::Payments => self.payments_state.clear_entry(),
                            }
                            self.refresh_snapshot();
                            self.notify(
                                format!("Posted {} (updated ledger)", v.display_number()),
                                false,
                            );
                        }
                        Err(e) => match section {
                            VoucherSection::Receipts => {
                                self.receipts_state.form_error = Some(e.to_string())
                            }
                            VoucherSection::Payments => {
                                self.payments_state.form_error = Some(e.to_string())
                            }
                        },
                    }
                }
            }
            VoucherViewAction::CreateParty(req) => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.create_party(req) {
                        Ok(pt) => {
                            match section {
                                VoucherSection::Receipts => {
                                    self.receipts_state.party_id = Some(pt.id)
                                }
                                VoucherSection::Payments => {
                                    self.payments_state.party_id = Some(pt.id)
                                }
                            }
                            self.refresh_snapshot();
                            self.notify(format!("Added party '{}'", pt.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to add party: {e}"), true),
                    }
                }
            }
            VoucherViewAction::VoidVoucher { voucher_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_voucher(voucher_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Voucher voided & ledger reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            VoucherViewAction::SaveThermalEscpos(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let width = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_voucher_escpos(&snap.firm, &v, width);
                let name = format!("{}-thermal.bin", v.display_number());
                self.send_thermal_escpos(&name, &bytes);
            }
            VoucherViewAction::SaveVoucherPdf(v, size) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, size);
                let name = format!("{}-{}.pdf", v.display_number(), size.label());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            VoucherViewAction::ExportCsv(rows) => {
                let kind = match section {
                    VoucherSection::Receipts => "receipts",
                    VoucherSection::Payments => "payments",
                };
                let bytes = export_vouchers_csv(&rows);
                let name = format!("{kind}-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    fn handle_trade_action(&mut self, section: TradeSection, action: TradeViewAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            TradeViewAction::None => {}
            TradeViewAction::ChangeDateRange { from, to } => match section {
                TradeSection::Purchase => {
                    self.purchase_state.from_date = from;
                    self.purchase_state.to_date = to;
                    self.refresh_purchases();
                }
                TradeSection::Sale => {
                    self.sale_state.from_date = from;
                    self.sale_state.to_date = to;
                    self.refresh_sales();
                }
            },
            TradeViewAction::Refresh => {
                self.refresh_snapshot();
                self.notify(format!("{} refreshed", section.title()), false);
            }
            TradeViewAction::PostTrade(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_trade(req) {
                        Ok(trade) => {
                            match section {
                                TradeSection::Purchase => self.purchase_state.clear_single(),
                                TradeSection::Sale => self.sale_state.clear_single(),
                            }
                            self.refresh_snapshot();
                            self.notify(
                                format!("Posted {} (updated ledger)", trade.display_number()),
                                false,
                            );
                        }
                        Err(e) => match section {
                            TradeSection::Purchase => {
                                self.purchase_state.form_error = Some(e.to_string())
                            }
                            TradeSection::Sale => {
                                self.sale_state.form_error = Some(e.to_string())
                            }
                        },
                    }
                }
            }
            TradeViewAction::PostBulkTrades(reqs) => {
                if !self.require_write() {
                    return;
                }
                let mut posted = 0usize;
                let mut grand_total = rust_decimal::Decimal::ZERO;
                let mut err_msg: Option<String> = None;
                if let Some(ref mut backend) = self.backend {
                    for mut req in reqs {
                        req.created_by = actor.clone();
                        req.workstation = Some(ws.clone());
                        match backend.post_trade(req) {
                            Ok(t) => {
                                posted += 1;
                                grand_total += t.gross_amount;
                            }
                            Err(e) => {
                                err_msg = Some(e.to_string());
                                break;
                            }
                        }
                    }
                }
                if let Some(err) = err_msg {
                    match section {
                        TradeSection::Purchase => self.purchase_state.form_error = Some(err.clone()),
                        TradeSection::Sale => self.sale_state.form_error = Some(err.clone()),
                    }
                    if posted > 0 {
                        self.refresh_snapshot();
                    }
                    self.notify(
                        format!("Posted {posted} bill(s), stopped on error: {err}"),
                        true,
                    );
                } else {
                    match section {
                        TradeSection::Purchase => self.purchase_state.clear_bulk(),
                        TradeSection::Sale => self.sale_state.clear_bulk(),
                    }
                    self.refresh_snapshot();
                    self.notify(
                        format!(
                            "Bulk posted {posted} {} bill(s) totaling {}",
                            section.title().to_lowercase(),
                            counts_core::format_inr(grand_total)
                        ),
                        false,
                    );
                }
            }
            TradeViewAction::VoidTrade { trade_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_trade(trade_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Bill voided & ledger journal reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            TradeViewAction::SaveThermalEscpos(t) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_trade_escpos(&snap.firm, &t, tw);
                let name = format!("{}-thermal.bin", t.display_number());
                self.send_thermal_escpos(&name, &bytes);
            }
            TradeViewAction::SaveTradePdf(t, size) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_trade_pdf(&snap.firm, &t, size);
                let name = format!("{}-{}.pdf", t.display_number(), size.label());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            TradeViewAction::ExportCsv(rows) => {
                let kind = match section {
                    TradeSection::Purchase => "purchases",
                    TradeSection::Sale => "sales",
                };
                let bytes = export_trades_csv(&rows);
                let name = format!("{kind}-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    fn handle_journal_action(&mut self, action: JournalAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            JournalAction::None => {}
            JournalAction::ChangeDateRange { from, to } => {
                self.journal_state.from_date = from;
                self.journal_state.to_date = to;
                self.refresh_journals();
            }
            JournalAction::Refresh => {
                self.refresh_snapshot();
                self.notify("Journal refreshed", false);
            }
            JournalAction::PostJournal(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_manual_journal(req) {
                        Ok(v) => {
                            self.journal_state.clear_entry();
                            self.refresh_snapshot();
                            self.notify(
                                format!("Posted manual journal {}", v.display_number()),
                                false,
                            );
                        }
                        Err(e) => self.journal_state.form_error = Some(e.to_string()),
                    }
                }
            }
            JournalAction::VoidVoucher { voucher_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_voucher(voucher_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Journal voided and reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            JournalAction::SaveVoucherPdf(v, size) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, size);
                let name = format!("{}-{}.pdf", v.display_number(), size.label());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
        }
    }

    fn refresh_ageing(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_ageing_report(self.selected_date) {
            Ok(rep) => self.ageing_report = Some(rep),
            Err(e) => self.notify(format!("Failed to load ageing report: {e}"), true),
        }
    }

    fn refresh_financials(&mut self) {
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

    fn handle_ageing_action(&mut self, action: AgeingAction) {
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
            AgeingAction::ExportPdf { side_filter, size } => {
                let (Some(snap), Some(rep)) =
                    (self.snapshot.as_ref(), self.ageing_report.as_ref())
                else {
                    return;
                };
                let bytes = render_ageing_pdf(&snap.firm, rep, side_filter, size);
                let kind = match side_filter {
                    Some(BillSide::Receivable) => "receivables",
                    Some(BillSide::Payable) => "payables",
                    None => "all",
                };
                let name = format!(
                    "ageing-{kind}-{}-{}.pdf",
                    rep.as_of_date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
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

    fn refresh_day_summary(&mut self) {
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

    fn handle_reports_action(&mut self, action: ReportsAction) {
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
            ReportsAction::ExportPdf(size) => {
                let (Some(snap), Some(rep)) =
                    (self.snapshot.as_ref(), self.day_summary_report.as_ref())
                else {
                    return;
                };
                let bytes = render_day_summary_pdf(&snap.firm, rep, size);
                let name = format!(
                    "day-summary-{}-{}.pdf",
                    rep.date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            ReportsAction::ExportFinancialPdf(kind, size) => {
                let (Some(snap), Some(bundle)) =
                    (self.snapshot.as_ref(), self.financial_bundle.as_ref())
                else {
                    return;
                };
                let bytes = render_financial_report_pdf(&snap.firm, bundle, kind, size);
                let slug = match kind {
                    counts_print::FinancialPdfKind::ProfitAndLoss => "profit-loss",
                    counts_print::FinancialPdfKind::BalanceSheet => "balance-sheet",
                    counts_print::FinancialPdfKind::TrialBalance => "trial-balance",
                    counts_print::FinancialPdfKind::ExpenseBreakdown => "expenses",
                };
                let name = format!(
                    "{slug}-{}-{}.pdf",
                    bundle.to_date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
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

    fn refresh_mis(&mut self) {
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

    fn refresh_users(&mut self) {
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

    fn handle_login_action(&mut self, action: LoginAction) {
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

    fn handle_mis_action(&mut self, action: MisAction) {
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
            MisAction::ExportBatchesPdf(size) => {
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
                let bytes = render_mis_batches_pdf(
                    &snap.firm,
                    mis.from_date,
                    mis.to_date,
                    &mis.summary,
                    &filtered,
                    size,
                );
                let name = format!(
                    "mis-batches-{}-{}.pdf",
                    mis.to_date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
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
        }
    }

    fn handle_staff_action(&mut self, action: StaffAction) {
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
                let target_role = self.users.iter().find(|u| u.id == user_id).map(|u| u.role);
                if let Some(tr) = target_role
                    && (!actor_role.can_manage_role(tr) || !actor_role.can_manage_role(role))
                {
                    self.notify("Permission denied: cannot modify that role.", true);
                    return;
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
                let target_role = self.users.iter().find(|u| u.id == user_id).map(|u| u.role);
                if let Some(tr) = target_role
                    && !actor_role.can_manage_role(tr)
                {
                    self.notify("Permission denied: cannot reset that user's password.", true);
                    return;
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
        }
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
                    "crates-boxes-{}-{}.pdf",
                    self.selected_date.format("%Y-%m-%d"),
                    size.label()
                );
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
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

    fn refresh_masters(&mut self) {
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

    fn handle_masters_action(&mut self, action: MastersAction) {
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
        }
    }

    fn refresh_parties(&mut self) {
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
                self.notify(format!("Failed to load ledger statement: {e}"), true);
            }
        }
    }

    fn ledger_pdf_filename(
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

    fn handle_parties_action(&mut self, action: PartiesAction) {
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
            PartiesAction::ExportStatementPdf {
                size,
                only_purchase_sale,
                detailed,
            } => {
                let (Some(snap), Some(stmt)) = (self.snapshot.as_ref(), self.party_statement.as_ref())
                else {
                    return;
                };
                let bytes =
                    render_party_statement_pdf(&snap.firm, stmt, only_purchase_sale, detailed, size);
                let default_name = Self::ledger_pdf_filename(stmt, only_purchase_sale, size);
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
                    PageSize::A4,
                );
                let default_name =
                    Self::ledger_pdf_filename(stmt, only_purchase_sale, PageSize::A4);
                let path = std::env::temp_dir().join(default_name);
                if let Err(e) = fs::write(&path, &bytes) {
                    self.notify(format!("Failed to prepare PDF for printing: {e}"), true);
                    return;
                }
                match print_pdf_file(&path) {
                    Ok(msg) => self.notify(msg, false),
                    Err(e) => self.notify(e, true),
                }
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
        }
    }

    fn handle_connect(&mut self, action: ConnectAction, ctx: &egui::Context) {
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

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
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

fn print_pdf_file(path: &std::path::Path) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = Command::new("lp").arg(path).status()
            && status.success()
        {
            return Ok(format!("Sent {} to default printer.", path.display()));
        }
        if Command::new("xdg-open").arg(path).spawn().is_ok() {
            return Ok(format!(
                "No default printer responded — opened {} in PDF viewer.",
                path.display()
            ));
        }
        Err(format!("Could not print or open {}.", path.display()))
    }
    #[cfg(target_os = "windows")]
    {
        let p = path.to_string_lossy().replace('\'', "''");
        let cmd = format!("Start-Process -FilePath '{p}' -Verb Print");
        if let Ok(status) = Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .status()
            && status.success()
        {
            return Ok(format!("Sent {} to default printer.", path.display()));
        }
        let open_cmd = format!("Start-Process -FilePath '{p}'");
        if Command::new("powershell")
            .args(["-NoProfile", "-Command", &open_cmd])
            .spawn()
            .is_ok()
        {
            return Ok(format!(
                "Opened {} in PDF viewer (use Ctrl+P to print).",
                path.display()
            ));
        }
        Err(format!("Could not print or open {}.", path.display()))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err(format!(
            "Saved PDF at {} — please print from your viewer.",
            path.display()
        ))
    }
}

impl eframe::App for CountsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::for_context(&ctx, self.config.theme_mode);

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
                brand_header(ui, 30.0, 20.0, "JJ Fruits  •  Wholesale", p);
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                let mut items: Vec<(NavTab, &str, Option<&str>)> = vec![
                    (NavTab::Receipts, "Receipts", Some("F1")),
                    (NavTab::Payments, "Payments", Some("F2")),
                    (NavTab::Purchase, "Purchase", Some("F3")),
                    (NavTab::Sale, "Sale", Some("F4")),
                    (NavTab::CreditNotes, "Credit Notes", None),
                    (NavTab::Journal, "Journal", Some("F5")),
                    (NavTab::Ledger, "Ledger", Some("F6")),
                    (NavTab::Ageing, "Ageing & Bills", Some("F12")),
                    (NavTab::Crates, "Crates & Boxes", Some("F7")),
                    (NavTab::Dispatch, "Dispatch & LR", None),
                ];
                if can_view_mis {
                    items.push((NavTab::Mis, "MIS Dashboard", Some("F8")));
                }
                if can_manage_staff {
                    items.push((NavTab::Staff, "Staff & Roles", Some("F9")));
                }
                if can_view_reports {
                    items.push((NavTab::Reports, "Reports & Fin.", Some("F10")));
                }
                if can_manage_masters {
                    items.push((NavTab::Masters, "Parties & Fruits", Some("F11")));
                }
                items.push((NavTab::Settings, "Settings & Updates", None));

                ui.spacing_mut().item_spacing.y = 3.0;
                let btn_w = ui.available_width();
                for (tab, label, shortcut) in items {
                    let selected = self.active_tab == tab;
                    if sidebar_nav_button(ui, btn_w, selected, label, shortcut, p).clicked() {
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
                            NavTab::Dispatch => self.refresh_dispatches(),
                            NavTab::Mis => self.refresh_mis(),
                            NavTab::Reports => {
                                self.refresh_day_summary();
                                self.refresh_financials();
                            }
                            NavTab::Staff => self.refresh_users(),
                            NavTab::Masters => self.refresh_masters(),
                            NavTab::Settings => {}
                        }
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
                    if ui.small_button("Sign Out").clicked() {
                        self.sign_out();
                    }
                    ui.label(
                        RichText::new(format!("PC: {}", self.config.workstation_label))
                            .size(11.0)
                            .color(p.text_muted),
                    );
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
                            .on_hover_text("Multi-PC live auto-refresh active (PostgreSQL LISTEN/NOTIFY)");
                        } else {
                            ui.label(
                                RichText::new("○ Syncing...")
                                    .size(10.0)
                                    .color(p.text_muted),
                            )
                            .on_hover_text("Reconnecting to live change stream...");
                        }
                    });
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
                                    if is_root
                                        && info.asset_url.is_some()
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
                    UpdaterState::Downloading { version } => {
                        egui::Frame::new()
                            .fill(p.bg_card)
                            .stroke(egui::Stroke::new(1.0, p.accent))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(egui::Spinner::new().size(14.0).color(p.accent));
                                    ui.label(
                                        RichText::new(format!(
                                            "Downloading Counts {version} in background..."
                                        ))
                                        .color(p.accent),
                                    );
                                    if ui.small_button("Hide").clicked() {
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
                                            "Counts {version} is downloaded and ready."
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
                            &snap.commodities,
                            &list,
                            &mut self.purchase_state,
                            &actor_name,
                            &self.config.workstation_label,
                            tw,
                            can_write,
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
                            &snap.commodities,
                            &list,
                            &mut self.sale_state,
                            &actor_name,
                            &self.config.workstation_label,
                            tw,
                            can_write,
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
                        let action = views::journal::show(
                            ui,
                            &snap.accounts,
                            &snap.parties,
                            &list,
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
                        .unwrap_or_else(|| "JJ Fruits".into());
                    let rep = self.ageing_report.clone();
                    let action = views::ageing::show(
                        ui,
                        self.selected_date,
                        &firm_name,
                        rep.as_ref(),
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
                    if let Some(ref mut firm) = self.settings_firm_draft {
                        let action = views::settings::show(
                            ui,
                            &mut self.config,
                            firm,
                            &backend_label,
                            &self.updater.state,
                            is_root,
                            &current_user_label,
                            os_theme_label(&ctx),
                            p,
                        );
                        match action {
                            SettingsAction::None => {}
                            SettingsAction::SignOut => self.sign_out(),
                            SettingsAction::SaveConfig => {
                                if self.require_root() {
                                    apply_theme(&ctx, self.config.theme_mode);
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
            }
        });
    }
}
