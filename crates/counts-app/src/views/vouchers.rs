use crate::theme::Palette;
use crate::widgets::kpi_card;
use chrono::{Datelike, Duration, Local, NaiveDate};
use counts_core::{
    Account, AccountSubtype, BillAllocationInput, BillSide, Firm, NewVoucherRequest, OpenBillRow,
    Party, PartyType, PaymentMode, Voucher, VoucherStatus, VoucherType, fifo_allocate, format_inr,
    format_inr_plain, parse_amount,
};
use counts_db::NewPartyRequest;
use counts_print::{ThermalWidth, render_voucher_text};
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoucherSection {
    Receipts,
    Payments,
}

impl VoucherSection {
    pub fn title(self) -> &'static str {
        match self {
            Self::Receipts => "Receipts",
            Self::Payments => "Payments",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Receipts => {
                "View previous receipts and record incoming cash, bank or UPI collections"
            }
            Self::Payments => {
                "View previous payments & advances and record outgoing cash, bank or UPI payouts"
            }
        }
    }

    pub fn voucher_types(self) -> &'static [VoucherType] {
        match self {
            Self::Receipts => &[VoucherType::Receipt],
            Self::Payments => &[VoucherType::Payment, VoucherType::AdvanceUdhaar],
        }
    }
}

pub enum VoucherViewAction {
    None,
    ChangeDateRange { from: NaiveDate, to: NaiveDate },
    Refresh,
    PostVoucher(NewVoucherRequest),
    PostVoucherAndPrint(NewVoucherRequest),
    PostBulkVouchers(Vec<NewVoucherRequest>),
    CreateParty(NewPartyRequest),
    VoidVoucher { voucher_id: Uuid, reason: String },
    DeleteVoucher(Uuid),
    SaveThermalEscpos(Voucher),
    SaveVoucherPdf(Voucher),
    PrintVoucherPdf(Voucher),
    ExportCsv(Vec<Voucher>),
}

#[derive(Clone)]
pub struct BulkReceiptRow {
    pub party_id: Option<Uuid>,
    pub bank_cash_account_id: Option<Uuid>,
    pub date_text: String,
    pub amount_text: String,
    pub reference_no: String,
    pub narration: String,
    pub notes: String,
}

impl BulkReceiptRow {
    pub fn new(today: NaiveDate, default_acc: Option<Uuid>) -> Self {
        Self {
            party_id: None,
            bank_cash_account_id: default_acc,
            date_text: today.format("%Y-%m-%d").to_string(),
            amount_text: String::new(),
            reference_no: String::new(),
            narration: String::new(),
            notes: String::new(),
        }
    }
}

pub struct VoucherSectionState {
    pub section: VoucherSection,
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub from_text: String,
    pub to_text: String,
    pub date_error: Option<String>,
    pub search: String,
    pub show_voided: bool,

    // Add New form
    pub entry_open: bool,
    pub bulk_mode: bool,
    pub bulk_rows: Vec<BulkReceiptRow>,
    pub entry_date_text: String,
    pub is_advance: bool,
    pub party_id: Option<Uuid>,
    pub bank_cash_account_id: Option<Uuid>,
    pub amount_text: String,
    pub reference_no: String,
    pub narration: String,
    pub notes: String,
    pub form_error: Option<String>,
    /// Bill-wise allocation draft amounts keyed by `trade_id`.
    pub alloc_party_id: Option<Uuid>,
    pub alloc_drafts: BTreeMap<Uuid, String>,

    // Quick add party modal
    pub add_party_open: bool,
    pub new_party_name: String,
    pub new_party_type: PartyType,
    pub new_party_city: String,
    pub new_party_phone: String,

    // Slip preview, Void & Delete modals
    pub preview_voucher: Option<Voucher>,
    pub void_target: Option<Voucher>,
    pub void_reason: String,
    pub delete_target: Option<Voucher>,
}

impl VoucherSectionState {
    pub fn new(section: VoucherSection, today: NaiveDate) -> Self {
        let from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
        Self {
            section,
            from_date: from,
            to_date: today,
            from_text: from.format("%Y-%m-%d").to_string(),
            to_text: today.format("%Y-%m-%d").to_string(),
            date_error: None,
            search: String::new(),
            show_voided: true,
            entry_open: true,
            bulk_mode: false,
            bulk_rows: vec![
                BulkReceiptRow::new(today, None),
                BulkReceiptRow::new(today, None),
                BulkReceiptRow::new(today, None),
            ],
            entry_date_text: today.format("%Y-%m-%d").to_string(),
            is_advance: false,
            party_id: None,
            bank_cash_account_id: None,
            amount_text: String::new(),
            reference_no: String::new(),
            narration: String::new(),
            notes: String::new(),
            form_error: None,
            alloc_party_id: None,
            alloc_drafts: BTreeMap::new(),
            add_party_open: false,
            new_party_name: String::new(),
            new_party_type: match section {
                VoucherSection::Receipts => PartyType::Buyer,
                VoucherSection::Payments => PartyType::Farmer,
            },
            new_party_city: String::new(),
            new_party_phone: String::new(),
            preview_voucher: None,
            void_target: None,
            void_reason: String::new(),
            delete_target: None,
        }
    }

    pub fn set_dates(&mut self, from: NaiveDate, to: NaiveDate) {
        self.from_date = from;
        self.to_date = to;
        self.from_text = from.format("%Y-%m-%d").to_string();
        self.to_text = to.format("%Y-%m-%d").to_string();
        self.date_error = None;
    }

    pub fn clear_entry(&mut self) {
        self.amount_text.clear();
        self.reference_no.clear();
        self.narration.clear();
        self.notes.clear();
        self.alloc_drafts.clear();
        self.form_error = None;
    }

    pub fn clear_bulk(&mut self, today: NaiveDate, default_acc: Option<Uuid>) {
        self.bulk_rows = vec![
            BulkReceiptRow::new(today, default_acc),
            BulkReceiptRow::new(today, default_acc),
            BulkReceiptRow::new(today, default_acc),
        ];
        self.form_error = None;
    }

    pub fn prefill_settlement(
        &mut self,
        party_id: Uuid,
        amount: Decimal,
        single_trade_id: Option<Uuid>,
        party_open_bills: &[OpenBillRow],
    ) {
        self.entry_open = true;
        self.is_advance = false;
        self.party_id = Some(party_id);
        self.alloc_party_id = Some(party_id);
        self.amount_text = format!("{amount:.2}");
        self.alloc_drafts.clear();
        self.form_error = None;
        if let Some(tid) = single_trade_id {
            self.alloc_drafts.insert(tid, format!("{amount:.2}"));
            if let Some(b) = party_open_bills.iter().find(|b| b.trade_id == tid) {
                self.narration = format!("Settlement against {}", b.bill_no);
            }
        } else {
            for a in fifo_allocate(party_open_bills, amount) {
                self.alloc_drafts
                    .insert(a.trade_id, format!("{:.2}", a.amount));
            }
            self.narration = "Bill-wise settlement".into();
        }
    }

    pub fn prefill_from_voucher(
        &mut self,
        v: &Voucher,
        cash_bank_accs: &[&Account],
        today: NaiveDate,
    ) {
        self.entry_open = true;
        self.bulk_mode = false;
        self.entry_date_text = today.format("%Y-%m-%d").to_string();
        self.is_advance = v.voucher_type == VoucherType::AdvanceUdhaar;
        self.party_id = v.party_id;
        self.alloc_party_id = v.party_id;
        if let Some(acc) = v
            .entries
            .iter()
            .find_map(|e| cash_bank_accs.iter().find(|a| a.id == e.account_id))
        {
            self.bank_cash_account_id = Some(acc.id);
        }
        self.amount_text = format!("{:.2}", v.amount);
        self.reference_no.clear();
        self.narration = v.narration.clone();
        self.notes = v.notes.clone();
        self.alloc_drafts.clear();
        self.form_error = None;
    }
}

fn find_cash_bank_accounts(accounts: &[Account]) -> Vec<&Account> {
    accounts
        .iter()
        .filter(|a| {
            matches!(
                a.subtype,
                AccountSubtype::Cash | AccountSubtype::Bank | AccountSubtype::Upi
            )
        })
        .collect()
}

fn payment_mode_for_account(acc: &Account) -> PaymentMode {
    match acc.subtype {
        AccountSubtype::Cash => PaymentMode::Cash,
        AccountSubtype::Upi => PaymentMode::Upi,
        AccountSubtype::Bank => PaymentMode::BankTransfer,
        _ => PaymentMode::Cash,
    }
}

fn find_account_id(accounts: &[Account], subtype: AccountSubtype) -> Option<Uuid> {
    accounts.iter().find(|a| a.subtype == subtype).map(|a| a.id)
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    firm: &Firm,
    accounts: &[Account],
    parties: &[Party],
    vouchers: &[Voucher],
    open_bills: &[OpenBillRow],
    narration_presets: &[String],
    state: &mut VoucherSectionState,
    operator_name: &str,
    workstation: &str,
    thermal_width: ThermalWidth,
    can_write: bool,
    can_manage_masters: bool,
    p: Palette,
) -> VoucherViewAction {
    if !can_write {
        state.entry_open = false;
        state.void_target = None;
    }
    if !can_manage_masters {
        state.add_party_open = false;
    }

    let mut action = VoucherViewAction::None;
    let rows = filter_vouchers(vouchers, state);
    let cash_bank_accs = find_cash_bank_accounts(accounts);
    if state.bank_cash_account_id.is_none() {
        state.bank_cash_account_id = cash_bank_accs.first().map(|a| a.id);
    }
    let accent_color = match state.section {
        VoucherSection::Receipts => p.inflow,
        VoucherSection::Payments => p.outflow,
    };

    // Header
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(state.section.title()).size(22.0).strong());
                if !can_write {
                    ui.label(
                        RichText::new("  •  Read-only (emp)")
                            .size(12.0)
                            .strong()
                            .color(p.udhaar),
                    );
                }
            });
            ui.label(
                RichText::new(state.section.subtitle())
                    .size(12.0)
                    .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export CSV").clicked() {
                action = VoucherViewAction::ExportCsv(rows.iter().copied().cloned().collect());
            }
            if ui.button("Refresh").clicked() {
                action = VoucherViewAction::Refresh;
            }
            if can_write {
                let lbl = if state.entry_open {
                    "Hide Form"
                } else {
                    match state.section {
                        VoucherSection::Receipts => "+ Add Receipt",
                        VoucherSection::Payments => "+ Add Payment",
                    }
                };
                if ui
                    .add(crate::theme::primary_button(lbl, p))
                    .clicked()
                {
                    state.entry_open = !state.entry_open;
                }
            }
        });
    });

    ui.add_space(10.0);

    // Date range presets & search
    let today = Local::now().date_naive();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Period:").size(12.0).color(p.text_muted));
        if ui.small_button("Today").clicked() {
            state.set_dates(today, today);
            action = VoucherViewAction::ChangeDateRange { from: today, to: today };
        }
        if ui.small_button("7 Days").clicked() {
            let from = today - Duration::days(6);
            state.set_dates(from, today);
            action = VoucherViewAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("This Month").clicked() {
            let from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
            state.set_dates(from, today);
            action = VoucherViewAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("This FY").clicked() {
            let yr = if today.month() >= 4 {
                today.year()
            } else {
                today.year() - 1
            };
            let from = NaiveDate::from_ymd_opt(yr, 4, 1).unwrap_or(today);
            state.set_dates(from, today);
            action = VoucherViewAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("All Time").clicked() {
            let from = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap_or(today);
            state.set_dates(from, today);
            action = VoucherViewAction::ChangeDateRange { from, to: today };
        }
        ui.separator();
        let mut c_from = state.from_date;
        let mut c_to = state.to_date;
        if crate::theme::mandi_cycle_buttons(ui, today, &mut c_from, &mut c_to) {
            state.set_dates(c_from, c_to);
            action = VoucherViewAction::ChangeDateRange { from: c_from, to: c_to };
        }
        ui.separator();
        let mut from = state.from_date;
        let mut to = state.to_date;
        if crate::theme::date_range_selectors(ui, ("voucher_range", state.section as u8), &mut from, &mut to)
        {
            state.set_dates(from, to);
            action = VoucherViewAction::ChangeDateRange { from, to };
        }
    });

    ui.add_space(10.0);

    // KPI Summary
    let mut total = Decimal::ZERO;
    let mut cash_total = Decimal::ZERO;
    let mut bank_upi_total = Decimal::ZERO;
    let mut posted_count = 0usize;
    for v in vouchers {
        if v.status == VoucherStatus::Voided {
            continue;
        }
        posted_count += 1;
        total += v.amount;
        if v.payment_mode == PaymentMode::Cash {
            cash_total += v.amount;
        } else {
            bank_upi_total += v.amount;
        }
    }

    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            &format!("Total {}", state.section.title()),
            &format_inr(total),
            "Posted in selected period",
            accent_color,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Cash",
            &format_inr(cash_total),
            "Cash in Hand",
            p.text_primary,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Bank / UPI",
            &format_inr(bank_upi_total),
            "Bank transfer, UPI & cheque",
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Posted Entries",
            &posted_count.to_string(),
            &format!("{} total shown", vouchers.len()),
            p.text_primary,
            p,
        );
    });

    ui.add_space(10.0);

    // Add New Voucher Card
    if can_write && state.entry_open {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let heading = match (state.section, state.bulk_mode) {
                        (VoucherSection::Receipts, false) => "Add New Receipt",
                        (VoucherSection::Receipts, true) => "Bulk Receipts Entry",
                        (VoucherSection::Payments, _) => "Add New Payment / Advance",
                    };
                    ui.label(RichText::new(heading).size(15.0).strong());
                    if state.section == VoucherSection::Receipts {
                        ui.separator();
                        ui.selectable_value(&mut state.bulk_mode, false, "Single Receipt");
                        ui.selectable_value(&mut state.bulk_mode, true, "Bulk Receipts");
                    } else {
                        ui.separator();
                        ui.selectable_value(&mut state.is_advance, false, "Payment");
                        ui.selectable_value(&mut state.is_advance, true, "Advance");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let shortcut = match state.section {
                            VoucherSection::Receipts => "F1 Receipts  •  Ctrl+S Save",
                            VoucherSection::Payments => "F2 Payments  •  Ctrl+S Save",
                        };
                        ui.label(
                            RichText::new(shortcut)
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });
                ui.add_space(8.0);

                let ctrl_s = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));

                if state.section == VoucherSection::Receipts && state.bulk_mode {
                    let default_acc = state.bank_cash_account_id;
                    for row in &mut state.bulk_rows {
                        if row.bank_cash_account_id.is_none() {
                            row.bank_cash_account_id = default_acc;
                        }
                    }
                    let mut remove_idx: Option<usize> = None;
                    egui::ScrollArea::horizontal()
                        .id_salt("bulk_receipts_scroll")
                        .show(ui, |ui| {
                            egui::Grid::new("bulk_receipts_grid")
                                .striped(true)
                                .spacing([8.0, 6.0])
                                .show(ui, |ui| {
                                    for h in [
                                        "#",
                                        "Party Name *",
                                        "Bank / Cash *",
                                        "Date *",
                                        "Amount (₹) *",
                                        "Ref #",
                                        "Narration",
                                        "Notes",
                                        "",
                                    ] {
                                        ui.label(
                                            RichText::new(h).strong().size(11.5).color(p.text_muted),
                                        );
                                    }
                                    ui.end_row();

                                    for (idx, row) in state.bulk_rows.iter_mut().enumerate() {
                                        ui.label(
                                            RichText::new(format!("{}", idx + 1))
                                                .size(11.5)
                                                .color(p.text_muted),
                                        );
                                        crate::widgets::searchable_party_picker(
                                            ui,
                                            &format!("bulk_rcp_party_{idx}"),
                                            &mut row.party_id,
                                            parties,
                                            true,
                                            "-- Walk-in / General --",
                                            200.0,
                                            p,
                                        );
                                        let acc_lbl = row
                                            .bank_cash_account_id
                                            .and_then(|id| {
                                                cash_bank_accs.iter().find(|a| a.id == id)
                                            })
                                            .map(|a| a.name.as_str())
                                            .unwrap_or("Account...");
                                        egui::ComboBox::from_id_salt(("bulk_rcp_acc", idx))
                                            .width(150.0)
                                            .selected_text(acc_lbl)
                                            .show_ui(ui, |ui| {
                                                for acc in &cash_bank_accs {
                                                    ui.selectable_value(
                                                        &mut row.bank_cash_account_id,
                                                        Some(acc.id),
                                                        format!("{} ({})", acc.name, acc.code),
                                                    );
                                                }
                                            });
                                        crate::theme::date_input_with_picker(
                                            ui,
                                            ("bulk_voucher_date", idx),
                                            &mut row.date_text,
                                            88.0,
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut row.amount_text)
                                                .desired_width(100.0)
                                                .hint_text("0.00"),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut row.reference_no)
                                                .desired_width(95.0)
                                                .hint_text("UTR/Ref"),
                                        );
                                        crate::widgets::narration_picker(
                                            ui,
                                            &format!("bulk_rcp_narr_{idx}"),
                                            &mut row.narration,
                                            narration_presets,
                                            175.0,
                                            "Narration",
                                            p,
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut row.notes)
                                                .desired_width(130.0)
                                                .hint_text("Notes"),
                                        );
                                        if ui.small_button("✕").clicked() {
                                            remove_idx = Some(idx);
                                        }
                                        ui.end_row();
                                    }
                                });
                        });

                    if let Some(i) = remove_idx
                        && state.bulk_rows.len() > 1
                    {
                        state.bulk_rows.remove(i);
                    }

                    let bulk_total: Decimal = state
                        .bulk_rows
                        .iter()
                        .filter_map(|r| parse_amount(&r.amount_text).ok())
                        .filter(|a| *a > Decimal::ZERO)
                        .sum();

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("+ Add Row").clicked() {
                            state.bulk_rows.push(BulkReceiptRow::new(today, default_acc));
                        }
                        if ui.button("Clear Rows").clicked() {
                            state.clear_bulk(today, default_acc);
                        }
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(format!("Total: {}", format_inr(bulk_total)))
                                .strong()
                                .color(p.inflow),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    crate::theme::filled_button("Post All Receipts", accent_color)
                                        .min_size(egui::vec2(140.0, 28.0)),
                                )
                                .clicked()
                                || ctrl_s
                            {
                                match build_bulk_receipt_requests(
                                    &state.bulk_rows,
                                    accounts,
                                    parties,
                                    &cash_bank_accs,
                                    operator_name,
                                    workstation,
                                ) {
                                    Ok(reqs) => {
                                        state.form_error = None;
                                        action = VoucherViewAction::PostBulkVouchers(reqs);
                                    }
                                    Err(err) => state.form_error = Some(err),
                                }
                            }
                        });
                    });
                } else {

                // Row 1: Party, Bank/Cash, Date, Amount
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Party Name *").size(11.5).color(p.text_muted));
                        ui.horizontal(|ui| {
                            crate::widgets::searchable_party_picker(
                                ui,
                                &format!("voucher_party_{}", state.section as u8),
                                &mut state.party_id,
                                parties,
                                true,
                                "-- Walk-in / General --",
                                240.0,
                                p,
                            );
                            if can_manage_masters && ui.small_button("+ Party").clicked() {
                                state.new_party_name.clear();
                                state.new_party_city.clear();
                                state.new_party_phone.clear();
                                state.add_party_open = true;
                            }
                        });
                    });

                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Bank / Cash *").size(11.5).color(p.text_muted));
                        let sel_acc_name = state
                            .bank_cash_account_id
                            .and_then(|id| cash_bank_accs.iter().find(|a| a.id == id))
                            .map(|a| a.name.as_str())
                            .unwrap_or("Select account...");
                        egui::ComboBox::from_id_salt(("voucher_acc", state.section as u8))
                            .width(190.0)
                            .selected_text(sel_acc_name)
                            .show_ui(ui, |ui| {
                                for acc in &cash_bank_accs {
                                    ui.selectable_value(
                                        &mut state.bank_cash_account_id,
                                        Some(acc.id),
                                        format!("{} ({})", acc.name, acc.code),
                                    );
                                }
                            });
                    });

                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Date *").size(11.5).color(p.text_muted));
                        crate::theme::date_input_with_picker(
                            ui,
                            ("single_voucher_date", state.section as u8),
                            &mut state.entry_date_text,
                            96.0,
                        );
                    });

                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Amount (₹) *").size(11.5).color(p.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.amount_text)
                                .desired_width(130.0)
                                .hint_text("0.00"),
                        );
                    });

                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Reference #").size(11.5).color(p.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.reference_no)
                                .desired_width(120.0)
                                .hint_text("UTR / Cheque / Slip"),
                        );
                    });
                });

                ui.add_space(8.0);

                // Row 2: Narration, Notes, Save button
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Narration").size(11.5).color(p.text_muted));
                        crate::widgets::narration_picker(
                            ui,
                            &format!("single_narr_picker_{}", state.section as u8),
                            &mut state.narration,
                            narration_presets,
                            310.0,
                            "Type or pick (Tab autofills)",
                            p,
                        );
                    });
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Notes").size(11.5).color(p.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.notes)
                                .desired_width(290.0)
                                .hint_text("Optional internal notes or remarks"),
                        );
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            let save_label = match (state.section, state.is_advance) {
                                (VoucherSection::Receipts, _) => "Save Receipt",
                                (VoucherSection::Payments, false) => "Save Payment",
                                (VoucherSection::Payments, true) => "Save Advance",
                            };
                            if ui
                                .add(
                                    crate::theme::filled_button(save_label, accent_color)
                                        .min_size(egui::vec2(120.0, 28.0)),
                                )
                                .clicked()
                                || ctrl_s
                            {
                                match build_voucher_request(
                                    state,
                                    accounts,
                                    parties,
                                    &cash_bank_accs,
                                    operator_name,
                                    workstation,
                                ) {
                                    Ok(req) => {
                                        state.form_error = None;
                                        action = VoucherViewAction::PostVoucher(req);
                                    }
                                    Err(err) => state.form_error = Some(err),
                                }
                            }
                            if ui
                                .button("Save & Print")
                                .on_hover_text("Post voucher and immediately print half-A4 slip")
                                .clicked()
                            {
                                match build_voucher_request(
                                    state,
                                    accounts,
                                    parties,
                                    &cash_bank_accs,
                                    operator_name,
                                    workstation,
                                ) {
                                    Ok(req) => {
                                        state.form_error = None;
                                        action = VoucherViewAction::PostVoucherAndPrint(req);
                                    }
                                    Err(err) => state.form_error = Some(err),
                                }
                            }
                            if ui.button("Clear").clicked() {
                                state.clear_entry();
                            }
                        });
                    });
                });

                // Optional bill-wise allocation panel for the selected party
                let target_side = match state.section {
                    VoucherSection::Receipts => BillSide::Receivable,
                    VoucherSection::Payments => BillSide::Payable,
                };
                if state.alloc_party_id != state.party_id {
                    state.alloc_party_id = state.party_id;
                    state.alloc_drafts.clear();
                }
                let party_bills: Vec<OpenBillRow> = state
                    .party_id
                    .map(|pid| {
                        open_bills
                            .iter()
                            .filter(|b| b.party_id == pid && b.side == target_side)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();

                if !party_bills.is_empty() && !state.is_advance {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(p.bg_subtle)
                        .stroke(egui::Stroke::new(1.0, p.border))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let total_due: Decimal =
                                party_bills.iter().map(|b| b.outstanding_amount).sum();
                            let entered_amt = parse_amount(&state.amount_text)
                                .unwrap_or(Decimal::ZERO);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Allocate to Open Bills (optional — {} open, {} due)",
                                        party_bills.len(),
                                        format_inr(total_due)
                                    ))
                                    .strong()
                                    .size(12.0),
                                );
                                if ui.small_button("Auto-Fill Oldest First").clicked() {
                                    let target = if entered_amt > Decimal::ZERO {
                                        entered_amt
                                    } else {
                                        state.amount_text = format!("{total_due:.2}");
                                        total_due
                                    };
                                    state.alloc_drafts.clear();
                                    for a in fifo_allocate(&party_bills, target) {
                                        state
                                            .alloc_drafts
                                            .insert(a.trade_id, format!("{:.2}", a.amount));
                                    }
                                }
                                if !state.alloc_drafts.is_empty()
                                    && ui.small_button("Clear Allocations").clicked()
                                {
                                    state.alloc_drafts.clear();
                                }
                            });
                            ui.add_space(4.0);
                            egui::Grid::new(("voucher_bill_alloc_grid", state.section as u8))
                                .striped(true)
                                .spacing([12.0, 4.0])
                                .show(ui, |ui| {
                                    for h in ["Bill #", "Date", "Age", "Bill Amt", "Due", "Allocate (₹)", ""] {
                                        ui.label(
                                            RichText::new(h)
                                                .strong()
                                                .size(11.0)
                                                .color(p.text_muted),
                                        );
                                    }
                                    ui.end_row();
                                    for b in party_bills.iter().take(10) {
                                        ui.label(RichText::new(&b.bill_no).monospace().size(11.5));
                                        ui.label(
                                            RichText::new(b.bill_date.format("%d-%m-%Y").to_string())
                                                .size(11.5),
                                        );
                                        let age_col = if b.age_days > 60 {
                                            p.outflow
                                        } else if b.age_days > 30 {
                                            p.udhaar
                                        } else {
                                            p.text_muted
                                        };
                                        ui.label(
                                            RichText::new(format!("{}d", b.age_days))
                                                .size(11.5)
                                                .color(age_col),
                                        );
                                        ui.label(
                                            RichText::new(format_inr(b.bill_amount)).size(11.5),
                                        );
                                        ui.label(
                                            RichText::new(format_inr(b.outstanding_amount))
                                                .strong()
                                                .size(11.5),
                                        );
                                        let entry = state
                                            .alloc_drafts
                                            .entry(b.trade_id)
                                            .or_default();
                                        ui.add(
                                            egui::TextEdit::singleline(entry)
                                                .desired_width(96.0)
                                                .hint_text("0.00"),
                                        );
                                        if ui.small_button("Full").clicked() {
                                            state.alloc_drafts.insert(
                                                b.trade_id,
                                                format!("{:.2}", b.outstanding_amount),
                                            );
                                            let sum: Decimal = state
                                                .alloc_drafts
                                                .values()
                                                .filter_map(|v| parse_amount(v).ok())
                                                .filter(|v| *v > Decimal::ZERO)
                                                .sum();
                                            if sum > entered_amt {
                                                state.amount_text = format!("{sum:.2}");
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });

                            let alloc_sum: Decimal = state
                                .alloc_drafts
                                .values()
                                .filter_map(|v| parse_amount(v).ok())
                                .filter(|v| *v > Decimal::ZERO)
                                .sum();
                            if alloc_sum > Decimal::ZERO {
                                let rem = entered_amt - alloc_sum;
                                ui.add_space(4.0);
                                let summary_txt = if rem < Decimal::ZERO {
                                    format!(
                                        "Allocated {} exceeds voucher amount by {}!",
                                        format_inr(alloc_sum),
                                        format_inr(-rem)
                                    )
                                } else {
                                    format!(
                                        "Allocated: {}   •   On account (unallocated): {}",
                                        format_inr(alloc_sum),
                                        format_inr(rem)
                                    )
                                };
                                let col = if rem < Decimal::ZERO {
                                    p.outflow
                                } else {
                                    p.inflow
                                };
                                ui.label(RichText::new(summary_txt).size(11.5).strong().color(col));
                            }
                        });
                }
                }

                if let Some(ref err) = state.form_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
            });

        ui.add_space(10.0);
    }

    // Filter bar for previous entries table
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Previous {}", state.section.title()))
                .size(14.5)
                .strong(),
        );
        ui.add_space(12.0);
        crate::theme::search_input(
            ui,
            &mut state.search,
            240.0,
            "Search party, narration, notes, ref...",
        );
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(6.0);

    // Table of previous vouchers
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "No {} found in this date range.",
                            state.section.title().to_lowercase()
                        ))
                        .color(p.text_muted),
                    );
                });
                ui.add_space(24.0);
                return;
            }

            egui::ScrollArea::horizontal()
                .id_salt(("vouchers_hscroll", state.section as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
            TableBuilder::new(ui)
                .id_salt(("vouchers_table", state.section as u8))
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(84.0).at_least(76.0)) // Date
                .column(Column::initial(82.0).at_least(72.0)) // Voucher #
                .column(Column::initial(74.0).at_least(62.0)) // Type
                .column(Column::initial(145.0).at_least(110.0)) // Party
                .column(Column::initial(90.0).at_least(74.0)) // Bank/Cash
                .column(Column::remainder().at_least(160.0)) // Narration & Notes
                .column(Column::initial(104.0).at_least(86.0)) // Amount
                .column(Column::initial(238.0).at_least(214.0)) // Actions
                .header(24.0, |mut header| {
                    for lbl in [
                        "Date",
                        "No.",
                        "Type",
                        "Party",
                        "Mode",
                        "Narration / Notes",
                        "Amount (₹)",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(lbl).strong().size(11.5));
                        });
                    }
                })
                .body(|mut body| {
                    for v in rows {
                        let voided = v.status == VoucherStatus::Voided;
                        body.row(30.0, |mut r| {
                            r.col(|ui| {
                                let rt =
                                    RichText::new(v.voucher_date.format("%d-%m-%Y").to_string())
                                        .size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                let rt = RichText::new(v.display_number()).monospace().size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                let col = if voided {
                                    p.text_muted
                                } else if v.voucher_type == VoucherType::AdvanceUdhaar {
                                    p.udhaar
                                } else {
                                    accent_color
                                };
                                ui.label(
                                    RichText::new(v.voucher_type.short_label())
                                        .size(11.5)
                                        .strong()
                                        .color(col),
                                );
                            });
                            r.col(|ui| {
                                let name = v.party_name_snap.as_deref().unwrap_or("General / Walk-in");
                                let rt = RichText::new(name).size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted)
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(v.payment_mode.label())
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            r.col(|ui| {
                                let mut text = v.narration.clone();
                                if let Some(ref rf) =
                                    v.reference_no.as_deref().filter(|s| !s.is_empty())
                                {
                                    if !text.is_empty() {
                                        text.push_str("  •  ");
                                    }
                                    text.push_str(&format!("Ref: {rf}"));
                                }
                                if !v.notes.trim().is_empty() {
                                    if !text.is_empty() {
                                        text.push_str("  |  ");
                                    }
                                    text.push_str(&format!("Note: {}", v.notes.trim()));
                                }
                                if voided {
                                    text = format!("[VOIDED] {text}");
                                }
                                ui.label(RichText::new(text).size(11.5).color(p.text_muted));
                            });
                            r.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let col = if voided {
                                            p.text_muted
                                        } else if v.voucher_type == VoucherType::AdvanceUdhaar {
                                            p.udhaar
                                        } else {
                                            accent_color
                                        };
                                        let rt = RichText::new(format_inr_plain(v.amount))
                                            .monospace()
                                            .strong()
                                            .color(col);
                                        ui.label(if voided { rt.strikethrough() } else { rt });
                                    },
                                );
                            });
                            r.col(|ui| {
                                ui.horizontal(|ui| {
                                    if ui.small_button("Slip").clicked() {
                                        state.preview_voucher = Some(v.clone());
                                    }
                                    if ui
                                        .small_button("Save")
                                        .on_hover_text("Save PDF")
                                        .clicked()
                                    {
                                        action = VoucherViewAction::SaveVoucherPdf(v.clone());
                                    }
                                    if ui
                                        .small_button("Print")
                                        .on_hover_text("Print half-A4 (A5) across pages")
                                        .clicked()
                                    {
                                        action = VoucherViewAction::PrintVoucherPdf(v.clone());
                                    }
                                    if can_write
                                        && ui
                                            .small_button("Repeat")
                                            .on_hover_text("Copy into a new entry with today's date")
                                            .clicked()
                                    {
                                        state.prefill_from_voucher(v, &cash_bank_accs, today);
                                    }
                                    if can_write && !voided && ui.small_button("Void").clicked() {
                                        state.void_target = Some(v.clone());
                                        state.void_reason.clear();
                                    }
                                    if can_manage_masters
                                        && ui
                                            .small_button(RichText::new("Del").color(p.outflow))
                                            .on_hover_text("Permanently delete this entry (admin only)")
                                            .clicked()
                                    {
                                        state.delete_target = Some(v.clone());
                                    }
                                });
                            });
                        });
                    }
                });
                });
        });

    // Quick add party modal
    if state.add_party_open {
        let mut open = true;
        egui::Window::new("Quick Add Party")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("voucher_quick_party_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Party Name *");
                        ui.text_edit_singleline(&mut state.new_party_name);
                        ui.end_row();

                        ui.label("Type");
                        egui::ComboBox::from_id_salt("quick_party_type")
                            .selected_text(state.new_party_type.label())
                            .show_ui(ui, |ui| {
                                for pt in PartyType::ALL {
                                    ui.selectable_value(&mut state.new_party_type, pt, pt.label());
                                }
                            });
                        ui.end_row();

                        ui.label("City / Village");
                        ui.text_edit_singleline(&mut state.new_party_city);
                        ui.end_row();

                        ui.label("Phone");
                        ui.text_edit_singleline(&mut state.new_party_phone);
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Save Party", p))
                        .clicked()
                        && !state.new_party_name.trim().is_empty()
                    {
                        let city = state.new_party_city.trim();
                        let phone = state.new_party_phone.trim();
                        action = VoucherViewAction::CreateParty(NewPartyRequest {
                            code: None,
                            name: state.new_party_name.trim().to_string(),
                            party_type: state.new_party_type,
                            village_or_city: if city.is_empty() {
                                None
                            } else {
                                Some(city.to_string())
                            },
                            phone: if phone.is_empty() {
                                None
                            } else {
                                Some(phone.to_string())
                            },
                            gstin: None,
                        });
                        state.add_party_open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        state.add_party_open = false;
                    }
                });
            });
        if !open {
            state.add_party_open = false;
        }
    }

    // Thermal slip preview modal
    if let Some(target) = state.preview_voucher.clone() {
        let mut open = true;
        egui::Window::new(format!("Thermal Slip — {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(420.0)
            .show(ui.ctx(), |ui| {
                let text = render_voucher_text(firm, &target, thermal_width);
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut text.as_str())
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save ESC/POS").clicked() {
                        action = VoucherViewAction::SaveThermalEscpos(target.clone());
                    }
                    if ui.button("Save").on_hover_text("Save PDF").clicked() {
                        action = VoucherViewAction::SaveVoucherPdf(target.clone());
                    }
                    if ui
                        .button("Print")
                        .on_hover_text("Print half-A4 (A5) across pages")
                        .clicked()
                    {
                        action = VoucherViewAction::PrintVoucherPdf(target.clone());
                    }
                    if ui.button("Close").clicked() {
                        state.preview_voucher = None;
                    }
                });
            });
        if !open {
            state.preview_voucher = None;
        }
    }

    // Void modal
    if let Some(target) = state.void_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Void {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "Voiding {} ({}) reverses its ledger entries.",
                    target.display_number(),
                    format_inr(target.amount)
                ));
                ui.add_space(6.0);
                ui.label("Reason *");
                ui.add(
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .desired_width(300.0)
                        .hint_text("e.g. Wrong amount or duplicate entry"),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Confirm Void", p.outflow))
                        .clicked()
                    {
                        let reason = state.void_reason.trim();
                        if !reason.is_empty() {
                            action = VoucherViewAction::VoidVoucher {
                                voucher_id: target.id,
                                reason: reason.to_string(),
                            };
                            state.void_target = None;
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.void_target = None;
                    }
                });
            });
        if !open {
            state.void_target = None;
        }
    }

    // Permanent Delete confirmation modal (admin/root only)
    if let Some(target) = state.delete_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Delete {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.label(
                    RichText::new(format!(
                        "Permanently delete {} ({})?",
                        target.display_number(),
                        format_inr(target.amount)
                    ))
                    .strong()
                    .color(p.outflow),
                );
                ui.add_space(4.0);
                ui.label("This removes the entry, its ledger postings, and any bill allocations. This cannot be undone.");
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Delete Permanently", p.outflow))
                        .clicked()
                    {
                        action = VoucherViewAction::DeleteVoucher(target.id);
                        state.delete_target = None;
                    }
                    if ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        state.delete_target = None;
                    }
                });
            });
        if !open {
            state.delete_target = None;
        }
    }

    action
}

fn build_voucher_request(
    state: &VoucherSectionState,
    accounts: &[Account],
    parties: &[Party],
    cash_bank_accs: &[&Account],
    operator_name: &str,
    workstation: &str,
) -> Result<NewVoucherRequest, String> {
    let date = NaiveDate::parse_from_str(state.entry_date_text.trim(), "%Y-%m-%d")
        .map_err(|_| "Enter a valid date in YYYY-MM-DD format.".to_string())?;
    let amount = parse_amount(&state.amount_text)
        .map_err(|e| format!("Invalid amount: {e}"))?;
    if amount <= Decimal::ZERO {
        return Err("Amount must be greater than zero.".into());
    }

    let bank_cash_id = state
        .bank_cash_account_id
        .ok_or_else(|| "Select a Bank / Cash account.".to_string())?;
    let bank_cash_acc = cash_bank_accs
        .iter()
        .find(|a| a.id == bank_cash_id)
        .ok_or_else(|| "Selected Bank / Cash account is not available.".to_string())?;

    let voucher_type = match state.section {
        VoucherSection::Receipts => VoucherType::Receipt,
        VoucherSection::Payments => {
            if state.is_advance {
                VoucherType::AdvanceUdhaar
            } else {
                VoucherType::Payment
            }
        }
    };

    let counter_subtype = match voucher_type {
        VoucherType::Receipt => AccountSubtype::Receivable,
        VoucherType::Payment => AccountSubtype::Payable,
        VoucherType::AdvanceUdhaar => AccountSubtype::AdvanceUdhaar,
        _ => AccountSubtype::Receivable,
    };
    let counter_account_id = find_account_id(accounts, counter_subtype)
        .ok_or_else(|| "Counterpart account is missing in the chart of accounts.".to_string())?;

    let party_name = state
        .party_id
        .and_then(|id| parties.iter().find(|pt| pt.id == id))
        .map(|pt| pt.name.clone());

    let reference_no = {
        let trimmed = state.reference_no.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    };

    let narration = if state.narration.trim().is_empty() {
        format!(
            "{} — {}",
            voucher_type.label(),
            party_name.as_deref().unwrap_or("General")
        )
    } else {
        state.narration.trim().to_string()
    };

    let mut allocations = Vec::new();
    if state.party_id.is_some() && !state.is_advance {
        for (trade_id, text) in &state.alloc_drafts {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let val = parse_amount(trimmed)
                .map_err(|_| format!("Invalid bill allocation amount '{trimmed}'."))?;
            if val > Decimal::ZERO {
                allocations.push(BillAllocationInput {
                    trade_id: *trade_id,
                    amount: val.round_dp(2),
                });
            }
        }
        counts_core::validate_bill_allocations(amount, &allocations).map_err(|e| e.to_string())?;
    }

    Ok(NewVoucherRequest {
        voucher_date: date,
        voucher_type,
        payment_mode: payment_mode_for_account(bank_cash_acc),
        party_id: state.party_id,
        party_name,
        cash_or_bank_account_id: bank_cash_id,
        counter_account_id,
        amount,
        reference_no,
        narration,
        notes: state.notes.trim().to_string(),
        allocations,
        created_by: operator_name.to_string(),
        workstation: Some(workstation.to_string()),
    })
}

fn build_bulk_receipt_requests(
    rows: &[BulkReceiptRow],
    accounts: &[Account],
    parties: &[Party],
    cash_bank_accs: &[&Account],
    operator_name: &str,
    workstation: &str,
) -> Result<Vec<NewVoucherRequest>, String> {
    let counter_account_id = find_account_id(accounts, AccountSubtype::Receivable)
        .ok_or_else(|| "System Receivables account (1100) is missing.".to_string())?;
    let mut out = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        let amt_str = row.amount_text.trim();
        if amt_str.is_empty() && row.party_id.is_none() && row.narration.trim().is_empty() {
            continue;
        }
        let row_num = idx + 1;
        let date = NaiveDate::parse_from_str(row.date_text.trim(), "%Y-%m-%d")
            .map_err(|_| format!("Row {row_num}: enter a valid date (YYYY-MM-DD)."))?;
        let amount = parse_amount(amt_str)
            .map_err(|_| format!("Row {row_num}: enter a valid receipt amount."))?;
        if amount <= Decimal::ZERO {
            return Err(format!("Row {row_num}: receipt amount must be greater than zero."));
        }
        let bank_cash_id = row
            .bank_cash_account_id
            .ok_or_else(|| format!("Row {row_num}: select a Bank / Cash account."))?;
        let bank_cash_acc = cash_bank_accs
            .iter()
            .find(|a| a.id == bank_cash_id)
            .copied()
            .ok_or_else(|| format!("Row {row_num}: selected Bank / Cash account not found."))?;
        let party_name = row
            .party_id
            .and_then(|id| parties.iter().find(|pt| pt.id == id))
            .map(|pt| pt.name.clone());
        let reference_no = {
            let t = row.reference_no.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        };
        let narration = if row.narration.trim().is_empty() {
            format!("Receipt — {}", party_name.as_deref().unwrap_or("General"))
        } else {
            row.narration.trim().to_string()
        };
        out.push(NewVoucherRequest {
            voucher_date: date,
            voucher_type: VoucherType::Receipt,
            payment_mode: payment_mode_for_account(bank_cash_acc),
            party_id: row.party_id,
            party_name,
            cash_or_bank_account_id: bank_cash_id,
            counter_account_id,
            amount,
            reference_no,
            narration,
            notes: row.notes.trim().to_string(),
            allocations: Vec::new(),
            created_by: operator_name.to_string(),
            workstation: Some(workstation.to_string()),
        });
    }
    if out.is_empty() {
        return Err("Enter at least one receipt row with an amount.".into());
    }
    Ok(out)
}

fn filter_vouchers<'a>(vouchers: &'a [Voucher], state: &VoucherSectionState) -> Vec<&'a Voucher> {
    let q = state.search.trim().to_lowercase();
    vouchers
        .iter()
        .filter(|v| state.show_voided || v.status == VoucherStatus::Posted)
        .filter(|v| {
            if q.is_empty() {
                return true;
            }
            v.display_number().to_lowercase().contains(&q)
                || v.party_name_snap
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
                || v.narration.to_lowercase().contains(&q)
                || v.notes.to_lowercase().contains(&q)
                || v.reference_no
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
        })
        .collect()
}


