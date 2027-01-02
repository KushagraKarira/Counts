use crate::backend::DataBackend;
use crate::theme::{
    Palette, apply_theme, brand_header, install_fonts, os_theme_label, sidebar_nav_button,
};
use crate::updater::{
    AUTHOR_URL, UpdateEvent, Updater, UpdaterState, open_folder, open_url,
    restart_application,
};
use crate::views;
use crate::views::ageing::{AgeingAction, AgeingState};
use crate::views::connect::{ConnectAction, ConnectState};
use crate::views::crates::{CratesAction, CratesState};
use crate::views::credit_notes::{CreditNotesAction, CreditNotesState};
use crate::views::dispatch::{DispatchAction, DispatchState};
use crate::views::help::HelpState;
use crate::views::journal::{JournalAction, JournalState};
use crate::views::login::{LoginAction, LoginState};
use crate::views::masters::{MastersAction, MastersState};
use crate::views::mis::{MisAction, MisState};
use crate::views::parties::{PartiesAction, PartiesState};
use crate::views::reports::{ReportsAction, ReportsState};
use crate::views::settings::{SettingsAction, SettingsState};
use crate::views::staff::{StaffAction, StaffState};
use crate::views::storage::{StorageAction, StorageState};
use crate::views::trading::{TradeSection, TradeSectionState, TradeViewAction};
use crate::views::vouchers::{VoucherSection, VoucherSectionState, VoucherViewAction};
use chrono::{Local, NaiveDate};
use counts_core::{
    AgeingReport, BillSide, Commodity, CreditNote, DaySummaryReport, Dispatch,
    FinancialReportsBundle, LastFruitRate, PartyBalanceSummary, PartyStatement, StorageLot,
    StorageMovement, Trade, UserAccount, UserRole, Voucher, VoucherType, export_ageing_csv,
    export_crate_balances_csv, export_credit_notes_csv, export_day_summary_csv,
    export_dispatches_csv, export_mis_batches_csv, export_party_statement_csv, export_trades_csv,
    export_trial_balance_csv, export_vouchers_csv, format_balance_inr, whatsapp_ledger_url,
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
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};


mod actions_admin;
mod actions_ledger;
mod sync;
mod ui;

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
    Storage,
    Dispatch,
    Mis,
    Reports,
    Staff,
    Masters,
    Settings,
    Help,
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
    storage_state: StorageState,
    storage_lots: Vec<StorageLot>,
    storage_movements: Vec<StorageMovement>,
    mis_state: MisState,
    mis_snapshot: Option<MisSnapshot>,
    reports_state: ReportsState,
    day_summary_report: Option<DaySummaryReport>,
    financial_bundle: Option<FinancialReportsBundle>,
    staff_state: StaffState,
    users: Vec<UserAccount>,
    masters_state: MastersState,
    all_commodities: Vec<Commodity>,
    inventory_lots: Vec<counts_core::InventoryLot>,
    last_party_rates: BTreeMap<(uuid::Uuid, bool, String), LastFruitRate>,
    financial_years: Vec<counts_core::FinancialYear>,
    narration_presets: Vec<String>,
    settings_firm_draft: Option<counts_core::Firm>,
    settings_state: SettingsState,
    help_state: HelpState,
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

    // Multi-firm / branch switcher
    pub(super) firms: Vec<counts_core::Firm>,
    pub(super) new_firm_modal_open: bool,
    pub(super) new_firm_name: String,
    pub(super) new_firm_mandi: String,
    pub(super) new_firm_error: Option<String>,

    // Hourly scheduled auto-backup
    pub(super) last_auto_backup_check: Option<Instant>,
    pub(super) last_auto_backup_at: Option<chrono::DateTime<Local>>,
    pub(super) last_auto_backup_status: Option<String>,

    // Confirm before quitting
    pub(super) confirm_quit_open: bool,
    pub(super) allow_quit: bool,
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
        let login_state = LoginState::from_config(&config);
        let mut app = Self {
            config,
            backend: None,
            connect_state,
            pending_connect: None,
            current_user: None,
            needs_root_bootstrap: false,
            login_state,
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
            storage_state: StorageState::new(today),
            storage_lots: Vec::new(),
            storage_movements: Vec::new(),
            mis_state: MisState::default(),
            mis_snapshot: None,
            reports_state: ReportsState::default(),
            day_summary_report: None,
            financial_bundle: None,
            staff_state: StaffState::default(),
            users: Vec::new(),
            masters_state: MastersState::default(),
            all_commodities: Vec::new(),
            inventory_lots: Vec::new(),
            last_party_rates: BTreeMap::new(),
            financial_years: Vec::new(),
            narration_presets: Vec::new(),
            settings_firm_draft: None,
            settings_state: SettingsState::default(),
            help_state: HelpState::default(),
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
            firms: Vec::new(),
            new_firm_modal_open: false,
            new_firm_name: String::new(),
            new_firm_mandi: String::new(),
            new_firm_error: None,
            last_auto_backup_check: None,
            last_auto_backup_at: None,
            last_auto_backup_status: None,
            confirm_quit_open: false,
            allow_quit: false,
        };

        // Automatically connect in the background if COUNTS_DATABASE_URL or saved credentials exist.
        if let Some(url) = app.config.auto_connect_url() {
            app.start_connect_async(url, false, cc.egui_ctx.clone());
        }

        app
    }

    pub(super) fn start_connect_async(&mut self, url: String, save_on_success: bool, ctx: egui::Context) {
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

        let preferred_firm = self.config.active_firm_id;
        thread::spawn(move || {
            let result = DataBackend::connect_postgres_with_firm(&url, preferred_firm).map(|backend| {
                let needs_bootstrap = !backend.has_any_users().unwrap_or(true);
                (backend, needs_bootstrap)
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_connect(&mut self, ctx: &egui::Context) {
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
                    self.config.active_firm_id = Some(backend.firm_id());
                    let _ = self.config.save();
                }
                let (rx, connected) = backend.spawn_live_listener(ctx.clone());
                self.live_rx = Some(rx);
                self.live_connected = Some(connected);
                self.live_dirty_tables.clear();
                self.firms = backend.list_firms().unwrap_or_default();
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

    pub(super) fn current_role(&self) -> Option<UserRole> {
        self.current_user.as_ref().map(|u| u.role)
    }

    pub(super) fn current_actor(&self) -> String {
        self.current_user
            .as_ref()
            .map(|u| u.username.clone())
            .unwrap_or_else(|| self.config.operator_name.clone())
    }

    pub(super) fn can_write(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_write())
    }

    pub(super) fn can_view_mis(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_view_mis())
    }

    pub(super) fn can_view_reports(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_view_reports())
    }

    pub(super) fn can_manage_staff(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_manage_staff())
    }

    pub(super) fn can_manage_masters(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_manage_masters())
    }

    pub(super) fn is_root(&self) -> bool {
        self.current_role().is_some_and(|r| r.can_manage_settings())
    }

    pub(super) fn notify(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(5),
        });
    }

    pub(super) fn require_write(&mut self) -> bool {
        if self.can_write() {
            true
        } else {
            self.notify("Permission denied: `emp` role is read-only.", true);
            false
        }
    }

    pub(super) fn require_masters(&mut self) -> bool {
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

    pub(super) fn require_root(&mut self) -> bool {
        if self.is_root() {
            true
        } else {
            self.notify("Permission denied: restricted system setting.", true);
            false
        }
    }

    pub(super) fn clear_session_data(&mut self) {
        self.current_user = None;
        self.login_state.clear_secrets();
        self.login_state
            .apply_default_username(self.config.default_login_username.as_deref());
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
        self.inventory_lots.clear();
        self.last_party_rates.clear();
        self.financial_years.clear();
        self.settings_firm_draft = None;
        self.settings_state = SettingsState::default();
        self.active_tab = NavTab::Receipts;
    }

    pub(super) fn sign_out(&mut self) {
        self.clear_session_data();
        if let Some(ref backend) = self.backend {
            self.needs_root_bootstrap = !backend.has_any_users().unwrap_or(true);
        }
        self.notify("Signed out.", false);
    }

    pub(super) fn disconnect_db(&mut self) {
        self.clear_session_data();
        self.backend = None;
        self.firms.clear();
        self.live_rx = None;
        self.live_connected = None;
        self.live_dirty_tables.clear();
        self.live_last_event = None;
        self.live_last_refresh = None;
        self.needs_root_bootstrap = false;
    }

    pub(super) fn switch_firm(&mut self, firm_id: uuid::Uuid) {
        let was_root = self.is_root();
        let ws = self.config.workstation_label.clone();
        let (firms, needs_bootstrap, root_user) = {
            let Some(ref mut backend) = self.backend else {
                return;
            };
            if backend.firm_id() == firm_id {
                return;
            }
            if let Err(e) = backend.switch_firm(firm_id) {
                self.notify(format!("Could not switch branch: {e}"), true);
                return;
            }
            let firms = backend.list_firms().unwrap_or_default();
            let needs_bootstrap = !backend.has_any_users().unwrap_or(true);
            let root_user = if was_root {
                backend.authenticate("root", "toor", Some(&ws)).ok()
            } else {
                None
            };
            (firms, needs_bootstrap, root_user)
        };

        self.firms = firms;
        self.config.active_firm_id = Some(firm_id);
        let _ = self.config.save();
        self.clear_session_data();
        self.needs_root_bootstrap = needs_bootstrap;

        if let Some(user) = root_user {
            self.current_user = Some(user);
            self.refresh_snapshot();
            let fname = self
                .firms
                .iter()
                .find(|f| f.id == firm_id)
                .map(|f| f.name.as_str())
                .unwrap_or("Branch");
            self.notify(format!("Switched to {fname}"), false);
            return;
        }
        self.current_user = None;
        self.login_state.clear_secrets();
        self.login_state
            .apply_default_username(self.config.default_login_username.as_deref());
        self.notify(
            if needs_bootstrap {
                "Switched branch — create the initial admin account."
            } else {
                "Switched branch — please sign in."
            },
            false,
        );
    }

    pub(super) fn create_and_switch_firm(&mut self, name: &str, mandi_name: Option<&str>) {
        let created = match self.backend.as_ref() {
            Some(b) => b.create_firm(name, mandi_name),
            None => return,
        };
        match created {
            Ok(firm) => {
                self.new_firm_modal_open = false;
                self.new_firm_name.clear();
                self.new_firm_mandi.clear();
                self.new_firm_error = None;
                self.switch_firm(firm.id);
                self.notify(format!("Created & switched to '{}'", firm.name), false);
            }
            Err(e) => {
                self.new_firm_error = Some(e.to_string());
            }
        }
    }


    pub(super) fn save_bytes_dialog(&mut self, file_name: &str, bytes: &[u8], filter_name: &str, ext: &str) {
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

    pub(super) fn print_pdf_bytes(&mut self, file_name: &str, bytes: &[u8]) {
        let path = std::env::temp_dir().join(file_name);
        if let Err(e) = fs::write(&path, bytes) {
            self.notify(format!("Failed to prepare PDF for printing: {e}"), true);
            return;
        }
        match print_pdf_file(&path) {
            Ok(msg) => self.notify(msg, false),
            Err(e) => self.notify(e, true),
        }
    }
}

pub(super) fn print_pdf_file(path: &std::path::Path) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = Command::new("lp").arg(path).status()
            && status.success()
        {
            return Ok("Sent to default printer.".into());
        }
        if Command::new("xdg-open").arg(path).spawn().is_ok() {
            return Ok("No default printer configured — opened PDF (press Ctrl+P to print).".into());
        }
        Err("Could not print or open PDF.".into())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        // 1. Try SumatraPDF silent print if installed (fast, reliable on Windows 11).
        for candidate in [
            r"C:\Program Files\SumatraPDF\SumatraPDF.exe",
            r"C:\Program Files (x86)\SumatraPDF\SumatraPDF.exe",
        ] {
            if std::path::Path::new(candidate).exists()
                && let Ok(status) = Command::new(candidate)
                    .args(["-print-to-default", "-silent"])
                    .arg(path)
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                && status.success()
            {
                return Ok("Sent to default printer.".into());
            }
        }
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let user_sumatra = std::path::Path::new(&local_app)
                .join("SumatraPDF")
                .join("SumatraPDF.exe");
            if user_sumatra.exists()
                && let Ok(status) = Command::new(&user_sumatra)
                    .args(["-print-to-default", "-silent"])
                    .arg(path)
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                && status.success()
            {
                return Ok("Sent to default printer.".into());
            }
        }

        // 2. Try registered shell Print verb (works with Adobe Reader / Foxit / etc.).
        let p = path.to_string_lossy().replace('\'', "''");
        let cmd = format!("Start-Process -FilePath '{p}' -Verb Print");
        if let Ok(status) = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            && status.success()
        {
            return Ok("Sent to default printer.".into());
        }

        // 3. Fallback: open in default PDF viewer (Edge on Windows 11 has no Print verb).
        if Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
        {
            return Ok(
                "Opened PDF in viewer — press Ctrl+P to print (default viewer does not support direct print)."
                    .into(),
            );
        }
        Err("Could not print or open PDF.".into())
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(status) = Command::new("lp").arg(path).status()
            && status.success()
        {
            return Ok("Sent to default printer.".into());
        }
        if Command::new("open").arg(path).spawn().is_ok() {
            return Ok("No default printer configured — opened PDF (press Cmd+P to print).".into());
        }
        Err("Could not print or open PDF.".into())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        Err(format!(
            "Prepared PDF at {} — please print from your viewer.",
            path.display()
        ))
    }
}
