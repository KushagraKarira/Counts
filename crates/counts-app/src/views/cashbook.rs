use crate::theme::Palette;
use counts_core::{
    Account, AccountSubtype, PartyType, PaymentMode, Voucher, VoucherStatus, VoucherType,
    format_inr, format_inr_plain,
};
use counts_db::DaybookSnapshot;
use counts_print::{PageSize, ThermalWidth, render_voucher_text};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use uuid::Uuid;

pub enum CashbookAction {
    None,
    ChangeDate(chrono::NaiveDate),
    Refresh,
    PostVoucher {
        voucher_type: VoucherType,
        payment_mode: PaymentMode,
        cash_or_bank_account_id: Uuid,
        counter_account_id: Uuid,
        party_id: Option<Uuid>,
        party_name: Option<String>,
        amount_text: String,
        reference_no: String,
        narration: String,
    },
    CreateQuickParty {
        name: String,
        party_type: PartyType,
        village: String,
        phone: String,
    },
    VoidVoucher {
        voucher_id: Uuid,
        reason: String,
    },
    SaveThermalEscpos(Voucher),
    SaveVoucherPdf(Voucher, PageSize),
    SaveDaybookPdf(PageSize),
}

pub struct CashbookState {
    pub search: String,
    pub filter_type: Option<VoucherType>,
    pub show_voided: bool,

    // New entry form
    pub entry_open: bool,
    pub voucher_type: VoucherType,
    pub payment_mode: PaymentMode,
    pub cash_account_id: Option<Uuid>,
    pub counter_account_id: Option<Uuid>,
    pub party_id: Option<Uuid>,
    pub amount_text: String,
    pub reference_no: String,
    pub narration: String,
    pub form_error: Option<String>,

    // Quick add party modal
    pub quick_party_open: bool,
    pub new_party_name: String,
    pub new_party_type: PartyType,
    pub new_party_village: String,
    pub new_party_phone: String,

    // Thermal slip preview modal
    pub preview_voucher: Option<Voucher>,

    // Void confirmation modal
    pub void_target: Option<Voucher>,
    pub void_reason: String,
}

impl Default for CashbookState {
    fn default() -> Self {
        Self {
            search: String::new(),
            filter_type: None,
            show_voided: true,
            entry_open: true,
            voucher_type: VoucherType::Receipt,
            payment_mode: PaymentMode::Cash,
            cash_account_id: None,
            counter_account_id: None,
            party_id: None,
            amount_text: String::new(),
            reference_no: String::new(),
            narration: String::new(),
            form_error: None,
            quick_party_open: false,
            new_party_name: String::new(),
            new_party_type: PartyType::Farmer,
            new_party_village: String::new(),
            new_party_phone: String::new(),
            preview_voucher: None,
            void_target: None,
            void_reason: String::new(),
        }
    }
}

impl CashbookState {
    pub fn ensure_default_accounts(&mut self, accounts: &[Account]) {
        if self.cash_account_id.is_none() {
            self.cash_account_id = find_account_for_mode(accounts, self.payment_mode);
        }
        if self.counter_account_id.is_none() {
            self.counter_account_id = find_counter_account(accounts, self.voucher_type);
        }
    }

    pub fn clear_entry_fields(&mut self) {
        self.amount_text.clear();
        self.reference_no.clear();
        self.narration.clear();
        self.form_error = None;
    }
}

fn find_account_for_mode(accounts: &[Account], mode: PaymentMode) -> Option<Uuid> {
    let target = match mode {
        PaymentMode::Cash => AccountSubtype::Cash,
        PaymentMode::Upi => AccountSubtype::Upi,
        PaymentMode::BankTransfer | PaymentMode::Cheque | PaymentMode::Mixed => AccountSubtype::Bank,
    };
    accounts
        .iter()
        .find(|a| a.subtype == target)
        .or_else(|| accounts.iter().find(|a| a.subtype == AccountSubtype::Cash))
        .map(|a| a.id)
}

fn find_counter_account(accounts: &[Account], vt: VoucherType) -> Option<Uuid> {
    let target = match vt {
        VoucherType::Receipt => AccountSubtype::Receivable,
        VoucherType::Payment => AccountSubtype::Payable,
        VoucherType::AdvanceUdhaar => AccountSubtype::AdvanceUdhaar,
        VoucherType::Contra => AccountSubtype::Bank,
        VoucherType::Journal => AccountSubtype::General,
    };
    accounts
        .iter()
        .find(|a| a.subtype == target)
        .or_else(|| accounts.first())
        .map(|a| a.id)
}

pub fn show(
    ui: &mut egui::Ui,
    snap: &DaybookSnapshot,
    state: &mut CashbookState,
    thermal_width: ThermalWidth,
    can_write: bool,
    p: Palette,
) -> CashbookAction {
    state.ensure_default_accounts(&snap.accounts);
    if !can_write {
        state.entry_open = false;
        state.quick_party_open = false;
        state.void_target = None;
    }
    let mut action = CashbookAction::None;

    // Header bar: Title, Date navigation, Export PDF
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Cashbook & Daybook").size(22.0).strong());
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
                RichText::new(format!(
                    "{}  •  {} posted entry/entries",
                    snap.firm.name, snap.summary.posted_count
                ))
                .size(12.0)
                .color(p.text_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export A4 PDF").clicked() {
                action = CashbookAction::SaveDaybookPdf(PageSize::A4);
            }
            if ui.button("Refresh").clicked() {
                action = CashbookAction::Refresh;
            }
            ui.separator();
            if ui.button("Next >").clicked() {
                if let Some(d) = snap.date.succ_opt() {
                    action = CashbookAction::ChangeDate(d);
                }
            }
            let today = chrono::Local::now().date_naive();
            if ui
                .button(RichText::new(format!("  {}  ", snap.date.format("%d %b %Y"))).strong())
                .on_hover_text("Click to jump to Today")
                .clicked()
            {
                action = CashbookAction::ChangeDate(today);
            }
            if ui.button("< Prev").clicked() {
                if let Some(d) = snap.date.pred_opt() {
                    action = CashbookAction::ChangeDate(d);
                }
            }
        });
    });

    ui.add_space(10.0);

    // KPI Summary cards
    let available = ui.available_width();
    let gap = 10.0;
    let card_w = ((available - gap * 4.0) / 5.0).max(140.0);
    ui.horizontal(|ui| {
        kpi_card(
            ui,
            card_w,
            "Opening Balance",
            &format_inr(snap.summary.opening_balance),
            "Cash + Bank + UPI",
            p.text_primary,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Receipts (Jama)",
            &format_inr(snap.summary.total_receipts),
            "Today's inflow",
            p.inflow,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Payments (Bhugtan)",
            &format_inr(snap.summary.total_payments),
            "Farmer & supplier payouts",
            p.outflow,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Advances (Udhaar)",
            &format_inr(snap.summary.total_advances),
            "Advances issued",
            p.udhaar,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Closing Balance",
            &format_inr(snap.summary.closing_balance),
            &format!(
                "Cash {} | UPI {}",
                format_inr_plain(snap.summary.cash_net),
                format_inr_plain(snap.summary.upi_net)
            ),
            p.accent,
            p,
        );
    });

    ui.add_space(10.0);

    // Collapsible Quick Entry card (write roles only)
    if can_write {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let toggle_label = if state.entry_open {
                        "▼ New Cashbook Entry"
                    } else {
                        "▶ New Cashbook Entry"
                    };
                    if ui
                        .selectable_label(false, RichText::new(toggle_label).strong().size(14.0))
                        .clicked()
                    {
                        state.entry_open = !state.entry_open;
                    }
                    ui.label(
                        RichText::new("F2 Receipt  •  F3 Payment  •  F4 Udhaar  •  Enter saves")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                });

            if state.entry_open {
                ui.add_space(8.0);

                // Row 1: Voucher type selector & payment mode
                ui.horizontal(|ui| {
                    for vt in VoucherType::CASHBOOK_TYPES {
                        let active = state.voucher_type == vt;
                        if ui.selectable_label(active, vt.label()).clicked() {
                            state.voucher_type = vt;
                            state.counter_account_id = find_counter_account(&snap.accounts, vt);
                        }
                    }

                    ui.separator();
                    ui.label("Mode:");
                    egui::ComboBox::from_id_salt("cb_payment_mode")
                        .selected_text(state.payment_mode.label())
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for mode in PaymentMode::ALL {
                                if ui
                                    .selectable_value(
                                        &mut state.payment_mode,
                                        mode,
                                        mode.label(),
                                    )
                                    .clicked()
                                {
                                    state.cash_account_id =
                                        find_account_for_mode(&snap.accounts, mode);
                                }
                            }
                        });
                });

                ui.add_space(6.0);

                // Row 2: Party, Accounts, Amount, Reference, Narration, Submit
                ui.horizontal_wrapped(|ui| {
                    if state.voucher_type != VoucherType::Contra {
                        ui.label("Party:");
                        let current_party_label = state
                            .party_id
                            .and_then(|id| snap.parties.iter().find(|pt| pt.id == id))
                            .map(|pt| pt.name.as_str())
                            .unwrap_or("Select party...");

                        egui::ComboBox::from_id_salt("cb_party")
                            .selected_text(current_party_label)
                            .width(190.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.party_id, None, "— None —");
                                for party in &snap.parties {
                                    ui.selectable_value(
                                        &mut state.party_id,
                                        Some(party.id),
                                        format!(
                                            "{} ({})",
                                            party.name,
                                            party.party_type.label()
                                        ),
                                    );
                                }
                            });

                        if ui.small_button("+ Party").clicked() {
                            state.quick_party_open = true;
                        }
                    } else {
                        ui.label("From:");
                        account_combo(ui, "cb_from_acc", &snap.accounts, &mut state.cash_account_id);
                        ui.label("To:");
                        account_combo(
                            ui,
                            "cb_to_acc",
                            &snap.accounts,
                            &mut state.counter_account_id,
                        );
                    }

                    ui.label("Amount (₹):");
                    let amt_resp = ui.add(
                        egui::TextEdit::singleline(&mut state.amount_text)
                            .desired_width(115.0)
                            .hint_text("0.00"),
                    );

                    ui.label("Ref:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.reference_no)
                            .desired_width(110.0)
                            .hint_text("UTR / Parchi"),
                    );

                    ui.label("Note:");
                    let note_resp = ui.add(
                        egui::TextEdit::singleline(&mut state.narration)
                            .desired_width(210.0)
                            .hint_text("Narration / particulars"),
                    );

                    let submit_clicked = ui
                        .add(egui::Button::new(RichText::new("Post Entry").strong()).fill(p.accent))
                        .clicked();
                    let enter_pressed = (amt_resp.lost_focus() || note_resp.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    if submit_clicked || enter_pressed {
                        if let (Some(cash_acc), Some(counter_acc)) =
                            (state.cash_account_id, state.counter_account_id)
                        {
                            let party_name = state.party_id.and_then(|id| {
                                snap.parties
                                    .iter()
                                    .find(|pt| pt.id == id)
                                    .map(|pt| pt.name.clone())
                            });
                            action = CashbookAction::PostVoucher {
                                voucher_type: state.voucher_type,
                                payment_mode: state.payment_mode,
                                cash_or_bank_account_id: cash_acc,
                                counter_account_id: counter_acc,
                                party_id: state.party_id,
                                party_name,
                                amount_text: state.amount_text.clone(),
                                reference_no: state.reference_no.clone(),
                                narration: state.narration.clone(),
                            };
                        } else {
                            state.form_error =
                                Some("Required cash/counter accounts are missing.".into());
                        }
                    }
                });

                if let Some(ref err) = state.form_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
            }
        });
    }

    ui.add_space(10.0);

    // Filter toolbar
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(240.0)
                .hint_text("Search party, voucher no., ref, note..."),
        );
        ui.separator();
        if ui
            .selectable_label(state.filter_type.is_none(), "All")
            .clicked()
        {
            state.filter_type = None;
        }
        for vt in VoucherType::CASHBOOK_TYPES {
            if ui
                .selectable_label(state.filter_type == Some(vt), vt.short_label())
                .clicked()
            {
                state.filter_type = Some(vt);
            }
        }
        ui.separator();
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(6.0);

    // Filter rows
    let q = state.search.trim().to_lowercase();
    let filtered: Vec<&Voucher> = snap
        .vouchers
        .iter()
        .filter(|v| {
            if !state.show_voided && v.status == VoucherStatus::Voided {
                return false;
            }
            if let Some(ft) = state.filter_type
                && v.voucher_type != ft
            {
                return false;
            }
            if !q.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    v.display_number(),
                    v.party_name_snap.as_deref().unwrap_or(""),
                    v.reference_no.as_deref().unwrap_or(""),
                    v.narration
                )
                .to_lowercase();
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect();

    // Ledger table
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            if filtered.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No cashbook entries match this view.")
                            .color(p.text_muted)
                            .size(14.0),
                    );
                });
                ui.add_space(28.0);
                return;
            }

            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(92.0).at_least(80.0)) // Voucher No
                .column(Column::initial(84.0).at_least(72.0)) // Type
                .column(Column::initial(165.0).at_least(110.0)) // Party
                .column(Column::remainder().at_least(150.0)) // Narration / Ref
                .column(Column::initial(96.0).at_least(78.0)) // Mode
                .column(Column::initial(118.0).at_least(96.0)) // Inflow
                .column(Column::initial(118.0).at_least(96.0)) // Outflow
                .column(Column::initial(175.0).at_least(155.0)) // Actions
                .header(26.0, |mut header| {
                    for label in [
                        "Voucher",
                        "Type",
                        "Party",
                        "Particulars / Ref",
                        "Mode",
                        "Inflow (₹)",
                        "Outflow (₹)",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(label).strong().size(12.0));
                        });
                    }
                })
                .body(|mut body| {
                    for v in filtered {
                        let voided = v.status == VoucherStatus::Voided;
                        body.row(30.0, |mut row| {
                            row.col(|ui| {
                                let txt = RichText::new(v.display_number()).monospace().size(12.0);
                                ui.label(if voided {
                                    txt.strikethrough().color(p.text_muted)
                                } else {
                                    txt
                                });
                            });
                            row.col(|ui| {
                                let col = match v.voucher_type {
                                    VoucherType::Receipt => p.inflow,
                                    VoucherType::Payment => p.outflow,
                                    VoucherType::AdvanceUdhaar => p.udhaar,
                                    _ => p.text_muted,
                                };
                                ui.label(
                                    RichText::new(v.voucher_type.short_label())
                                        .color(if voided { p.text_muted } else { col })
                                        .strong()
                                        .size(12.0),
                                );
                            });
                            row.col(|ui| {
                                let name = v.party_name_snap.as_deref().unwrap_or("—");
                                ui.label(
                                    RichText::new(name)
                                        .color(if voided { p.text_muted } else { p.text_primary })
                                        .size(12.5),
                                );
                            });
                            row.col(|ui| {
                                let mut desc = v.narration.clone();
                                if let Some(ref r) = v.reference_no.as_deref().filter(|s| !s.is_empty()) {
                                    if !desc.is_empty() {
                                        desc.push_str("  •  ");
                                    }
                                    desc.push_str(&format!("Ref: {r}"));
                                }
                                if voided {
                                    desc = format!("[VOIDED] {desc}");
                                }
                                ui.label(RichText::new(desc).color(p.text_muted).size(12.0));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(v.payment_mode.label()).size(12.0));
                            });
                            row.col(|ui| {
                                if v.is_inflow() {
                                    let txt = RichText::new(format_inr_plain(v.amount))
                                        .monospace()
                                        .strong()
                                        .color(if voided { p.text_muted } else { p.inflow });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(if voided { txt.strikethrough() } else { txt });
                                        },
                                    );
                                }
                            });
                            row.col(|ui| {
                                if v.is_outflow() {
                                    let col = if v.voucher_type == VoucherType::AdvanceUdhaar {
                                        p.udhaar
                                    } else {
                                        p.outflow
                                    };
                                    let txt = RichText::new(format_inr_plain(v.amount))
                                        .monospace()
                                        .strong()
                                        .color(if voided { p.text_muted } else { col });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(if voided { txt.strikethrough() } else { txt });
                                        },
                                    );
                                } else if v.voucher_type == VoucherType::Contra {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format_inr_plain(v.amount))
                                                    .monospace()
                                                    .color(p.text_muted),
                                            );
                                        },
                                    );
                                }
                            });
                            row.col(|ui| {
                                if ui.small_button("Slip").on_hover_text("Thermal slip preview").clicked() {
                                    state.preview_voucher = Some(v.clone());
                                }
                                if ui.small_button("PDF").on_hover_text("Export A5 PDF receipt").clicked() {
                                    action = CashbookAction::SaveVoucherPdf(v.clone(), PageSize::A5);
                                }
                                if can_write && !voided && ui.small_button("Void").clicked() {
                                    state.void_target = Some(v.clone());
                                    state.void_reason.clear();
                                }
                            });
                        });
                    }
                });
        });

    // Quick Add Party modal
    if state.quick_party_open {
        let mut open = true;
        egui::Window::new("Add Party")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("quick_party_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Name *");
                        ui.text_edit_singleline(&mut state.new_party_name);
                        ui.end_row();
                        ui.label("Type");
                        egui::ComboBox::from_id_salt("qp_type")
                            .selected_text(state.new_party_type.label())
                            .show_ui(ui, |ui| {
                                for pt in PartyType::ALL {
                                    ui.selectable_value(&mut state.new_party_type, pt, pt.label());
                                }
                            });
                        ui.end_row();
                        ui.label("Village / City");
                        ui.text_edit_singleline(&mut state.new_party_village);
                        ui.end_row();
                        ui.label("Phone");
                        ui.text_edit_singleline(&mut state.new_party_phone);
                        ui.end_row();
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("Save Party").fill(p.accent))
                        .clicked()
                        && !state.new_party_name.trim().is_empty()
                    {
                        action = CashbookAction::CreateQuickParty {
                            name: state.new_party_name.trim().to_string(),
                            party_type: state.new_party_type,
                            village: state.new_party_village.trim().to_string(),
                            phone: state.new_party_phone.trim().to_string(),
                        };
                        state.new_party_name.clear();
                        state.new_party_village.clear();
                        state.new_party_phone.clear();
                        state.quick_party_open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        state.quick_party_open = false;
                    }
                });
            });
        if !open {
            state.quick_party_open = false;
        }
    }

    // Thermal Slip Preview modal
    if let Some(voucher) = state.preview_voucher.clone() {
        let mut open = true;
        egui::Window::new(format!(
            "Thermal Slip Preview — {} ({})",
            voucher.display_number(),
            thermal_width.label()
        ))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .show(ui.ctx(), |ui| {
            let preview = render_voucher_text(&snap.firm, &voucher, thermal_width);
            egui::Frame::new()
                .fill(Color32::from_rgb(252, 252, 248))
                .stroke(egui::Stroke::new(1.0, p.border))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(preview)
                            .monospace()
                            .size(12.0)
                            .color(Color32::from_rgb(25, 25, 25)),
                    );
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new("Save ESC/POS (.bin)").fill(p.accent))
                    .clicked()
                {
                    action = CashbookAction::SaveThermalEscpos(voucher.clone());
                }
                if ui.button("Export A5 PDF").clicked() {
                    action = CashbookAction::SaveVoucherPdf(voucher.clone(), PageSize::A5);
                }
                if ui.button("Export A4 PDF").clicked() {
                    action = CashbookAction::SaveVoucherPdf(voucher.clone(), PageSize::A4);
                }
            });
        });
        if !open {
            state.preview_voucher = None;
        }
    }

    // Void Confirmation modal
    if let Some(target) = state.void_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Void Voucher {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(
                    "Voiding keeps the entry in the audit trail but excludes it from balances.",
                );
                ui.add_space(6.0);
                ui.label("Reason (required):");
                ui.add(
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .desired_width(300.0)
                        .hint_text("e.g. Entered wrong amount"),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("Confirm Void").fill(p.outflow))
                        .clicked()
                        && !state.void_reason.trim().is_empty()
                    {
                        action = CashbookAction::VoidVoucher {
                            voucher_id: target.id,
                            reason: state.void_reason.trim().to_string(),
                        };
                        state.void_target = None;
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

    action
}

fn kpi_card(
    ui: &mut egui::Ui,
    width: f32,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width((width - 24.0).max(110.0));
            ui.label(RichText::new(title).size(11.5).color(p.text_muted));
            ui.add_space(3.0);
            ui.label(RichText::new(value).size(18.0).strong().color(accent));
            ui.add_space(2.0);
            ui.label(RichText::new(subtitle).size(10.5).color(p.text_muted));
        });
}

fn account_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    accounts: &[Account],
    selected: &mut Option<Uuid>,
) {
    let label = selected
        .and_then(|id| accounts.iter().find(|a| a.id == id))
        .map(|a| a.name.as_str())
        .unwrap_or("Select...");
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(170.0)
        .show_ui(ui, |ui| {
            for acc in accounts {
                ui.selectable_value(selected, Some(acc.id), format!("{} — {}", acc.code, acc.name));
            }
        });
}
