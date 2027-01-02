use crate::theme::Palette;
use crate::widgets::kpi_card;
use chrono::{Datelike, Duration, Local, NaiveDate};
use counts_core::{
    BalanceSide, CreditLimitStatus, Party, PartyBalanceSummary, PartyStatement, PartyType,
    VoucherStatus, credit_limit_whatsapp_url, format_balance_inr, format_inr, format_inr_plain,
    parse_amount,
};
use counts_db::PartyFormRequest;
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use uuid::Uuid;

pub enum PartiesAction {
    None,
    RefreshList,
    ToggleIncludeArchived,
    SelectParty(Uuid),
    ApplyDateRange { from: NaiveDate, to: NaiveDate },
    SaveParty {
        id: Option<Uuid>,
        req: PartyFormRequest,
    },
    SetPartyActive {
        party_id: Uuid,
        active: bool,
    },
    SaveStatementPdf {
        only_purchase_sale: bool,
        detailed: bool,
    },
    PrintStatementPdf {
        only_purchase_sale: bool,
        detailed: bool,
    },
    ShareWhatsApp {
        only_purchase_sale: bool,
        detailed: bool,
    },
    ExportStatementCsv {
        only_purchase_sale: bool,
    },
    OpenUrl(String),
}

pub struct PartiesState {
    pub search: String,
    pub filter_type: Option<PartyType>,
    pub include_archived: bool,
    pub selected_party_id: Option<Uuid>,
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub from_text: String,
    pub to_text: String,
    pub date_error: Option<String>,
    pub only_purchase_sale: bool,
    pub detailed_view: bool,

    // Add / Edit Party modal
    pub form_open: bool,
    pub editing_id: Option<Uuid>,
    pub form_code: String,
    pub form_name: String,
    pub form_type: PartyType,
    pub form_village: String,
    pub form_phone: String,
    pub form_gstin: String,
    pub form_opening_text: String,
    pub form_opening_side: BalanceSide,
    pub form_credit_limit_text: String,
    pub form_notes: String,
    pub form_error: Option<String>,
}

impl Default for PartiesState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        let from = current_indian_fy_start(today);
        Self {
            search: String::new(),
            filter_type: None,
            include_archived: false,
            selected_party_id: None,
            from_date: from,
            to_date: today,
            from_text: from.format("%Y-%m-%d").to_string(),
            to_text: today.format("%Y-%m-%d").to_string(),
            date_error: None,
            only_purchase_sale: false,
            detailed_view: false,
            form_open: false,
            editing_id: None,
            form_code: String::new(),
            form_name: String::new(),
            form_type: PartyType::Farmer,
            form_village: String::new(),
            form_phone: String::new(),
            form_gstin: String::new(),
            form_opening_text: "0.00".to_string(),
            form_opening_side: BalanceSide::Dr,
            form_credit_limit_text: String::new(),
            form_notes: String::new(),
            form_error: None,
        }
    }
}

impl PartiesState {
    pub fn open_new(&mut self) {
        self.editing_id = None;
        self.form_code.clear();
        self.form_name.clear();
        self.form_type = PartyType::Farmer;
        self.form_village.clear();
        self.form_phone.clear();
        self.form_gstin.clear();
        self.form_opening_text = "0.00".to_string();
        self.form_opening_side = BalanceSide::Dr;
        self.form_credit_limit_text.clear();
        self.form_notes.clear();
        self.form_error = None;
        self.form_open = true;
    }

    pub fn open_edit(&mut self, party: &Party) {
        self.editing_id = Some(party.id);
        self.form_code = party.code.clone().unwrap_or_default();
        self.form_name = party.name.clone();
        self.form_type = party.party_type;
        self.form_village = party.village_or_city.clone().unwrap_or_default();
        self.form_phone = party.phone.clone().unwrap_or_default();
        self.form_gstin = party.gstin.clone().unwrap_or_default();
        self.form_opening_text = format!("{:.2}", party.opening_balance);
        self.form_opening_side = party.opening_side;
        self.form_credit_limit_text = party
            .credit_limit
            .map(|d| format!("{d:.2}"))
            .unwrap_or_default();
        self.form_notes = party.notes.clone().unwrap_or_default();
        self.form_error = None;
        self.form_open = true;
    }

    pub fn set_dates(&mut self, from: NaiveDate, to: NaiveDate) {
        self.from_date = from;
        self.to_date = to;
        self.from_text = from.format("%Y-%m-%d").to_string();
        self.to_text = to.format("%Y-%m-%d").to_string();
        self.date_error = None;
    }
}

fn current_indian_fy_start(today: NaiveDate) -> NaiveDate {
    let year = if today.month() >= 4 {
        today.year()
    } else {
        today.year() - 1
    };
    NaiveDate::from_ymd_opt(year, 4, 1).unwrap_or(today)
}

pub fn show(
    ui: &mut egui::Ui,
    summaries: &[PartyBalanceSummary],
    statement: Option<&PartyStatement>,
    state: &mut PartiesState,
    can_manage_masters: bool,
    p: Palette,
) -> PartiesAction {
    if !can_manage_masters {
        state.form_open = false;
    }
    let mut action = PartiesAction::None;

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ledger").size(22.0).strong());
                if !can_manage_masters {
                    ui.label(
                        RichText::new("  •  View / Export (party edits: admin only)")
                            .size(11.5)
                            .color(p.text_muted),
                    );
                }
            });
            ui.label(
                RichText::new(
                    "Running Dr/Cr statements for customers, suppliers, transporters & expenses — filter, export PDF, print or send via WhatsApp",
                )
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if can_manage_masters
                && ui
                    .add(crate::theme::primary_button("+ New Party", p))
                    .clicked()
            {
                state.open_new();
            }
            if ui.button("Refresh").clicked() {
                action = PartiesAction::RefreshList;
            }
        });
    });

    ui.add_space(10.0);

    // Overall Party KPI Strip (active parties only)
    let mut total_receivable = Decimal::ZERO;
    let mut total_payable = Decimal::ZERO;
    let mut active_count = 0usize;
    let mut over_limit_count = 0usize;
    for s in summaries {
        if !s.party.is_active {
            continue;
        }
        active_count += 1;
        if s.over_credit_limit {
            over_limit_count += 1;
        }
        match s.closing_side {
            BalanceSide::Dr => total_receivable += s.closing_balance,
            BalanceSide::Cr => total_payable += s.closing_balance,
        }
    }
    let net_signed = total_receivable - total_payable;
    let (net_amt, net_side) = counts_core::unsigned_with_side(net_signed);

    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            "Total Receivables (Dr)",
            &format_inr(total_receivable),
            "Parties owe the firm",
            p.udhaar,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Total Payables (Cr)",
            &format_inr(total_payable),
            "Firm owes parties",
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Net Party Position",
            &format_balance_inr(net_amt, net_side),
            "Receivable minus payable",
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Active Parties",
            &active_count.to_string(),
            &format!("{over_limit_count} over credit limit"),
            if over_limit_count > 0 {
                p.outflow
            } else {
                p.text_primary
            },
            p,
        );
    });

    ui.add_space(10.0);

    // Search & filter bar
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(220.0)
                .hint_text("Search name, village, phone..."),
        );
        ui.separator();
        if ui
            .selectable_label(state.filter_type.is_none(), "All")
            .clicked()
        {
            state.filter_type = None;
        }
        for pt in PartyType::ALL {
            let short = match pt {
                PartyType::Customer => "Customer",
                PartyType::Supplier => "Supplier",
                PartyType::Transporter => "Transporter",
                PartyType::Expenses => "Expenses",
                PartyType::Farmer => "Farmer",
                PartyType::Buyer => "Buyer",
                PartyType::Trader => "Trader",
                PartyType::Staff => "Staff",
                PartyType::Bank => "Bank",
                PartyType::Other => "Other",
            };
            if ui
                .selectable_label(state.filter_type == Some(pt), short)
                .clicked()
            {
                state.filter_type = Some(pt);
            }
        }
        ui.separator();
        let mut inc = state.include_archived;
        if ui.checkbox(&mut inc, "Show archived").changed() {
            state.include_archived = inc;
            action = PartiesAction::ToggleIncludeArchived;
        }
    });

    ui.add_space(8.0);

    let q = state.search.trim();
    let filtered: Vec<&PartyBalanceSummary> = summaries
        .iter()
        .filter(|s| {
            if let Some(ft) = state.filter_type
                && s.party.party_type != ft
            {
                return false;
            }
            if !q.is_empty() {
                let ql = q.to_lowercase();
                let extra_hit = s
                    .party
                    .village_or_city
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&ql)
                    || s.party
                        .phone
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&ql);
                if !counts_core::matches_query(q, &s.party.name, s.party.code.as_deref())
                    && !extra_hit
                {
                    return false;
                }
            }
            true
        })
        .collect();

    // Master-detail split
    let total_w = ui.available_width();
    let list_w = (total_w * 0.28).clamp(220.0, 320.0);
    let body_h = ui.available_height().max(260.0);

    ui.horizontal_top(|ui| {
        // Left: Party list
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(list_w - 16.0);
                ui.set_min_height(body_h - 16.0);

                ui.label(
                    RichText::new(format!("{} account(s)", filtered.len()))
                        .size(11.5)
                        .color(p.text_muted),
                );
                ui.add_space(4.0);

                if filtered.is_empty() {
                    ui.add_space(20.0);
                    ui.label(
                        RichText::new("No matching parties. Click '+ New Party' to add one.")
                            .color(p.text_muted)
                            .size(12.5),
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .id_salt("parties_list_scroll")
                    .max_height((body_h - 48.0).max(200.0))
                    .show(ui, |ui| {
                        for s in filtered {
                            let is_sel = state.selected_party_id == Some(s.party.id);
                            let bg = if is_sel {
                                Color32::from_rgba_unmultiplied(
                                    p.accent.r(),
                                    p.accent.g(),
                                    p.accent.b(),
                                    32,
                                )
                            } else {
                                Color32::TRANSPARENT
                            };
                            let border = if is_sel { p.accent } else { p.border };

                            let resp = egui::Frame::new()
                                .fill(bg)
                                .stroke(egui::Stroke::new(1.0, border))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            let mut name_rt = RichText::new(&s.party.name)
                                                .strong()
                                                .size(13.0);
                                            if !s.party.is_active {
                                                name_rt = name_rt.color(p.text_muted).strikethrough();
                                            }
                                            ui.label(name_rt);
                                            let sub = [
                                                Some(s.party.party_type.label()),
                                                s.party.village_or_city.as_deref(),
                                            ]
                                            .into_iter()
                                            .flatten()
                                            .filter(|t| !t.is_empty())
                                            .collect::<Vec<_>>()
                                            .join(" • ");
                                            ui.label(
                                                RichText::new(sub)
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.vertical(|ui| {
                                                    let bal_color = if s.closing_balance.is_zero() {
                                                        p.text_muted
                                                    } else if s.closing_side == BalanceSide::Dr {
                                                        p.udhaar
                                                    } else {
                                                        p.inflow
                                                    };
                                                    ui.label(
                                                        RichText::new(format_balance_inr(
                                                            s.closing_balance,
                                                            s.closing_side,
                                                        ))
                                                        .strong()
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(bal_color),
                                                    );
                                                    match s.credit_limit_status() {
                                                        CreditLimitStatus::OverLimit { .. } => {
                                                            ui.label(
                                                                RichText::new("OVER LIMIT")
                                                                    .size(9.5)
                                                                    .strong()
                                                                    .color(p.outflow),
                                                            );
                                                        }
                                                        CreditLimitStatus::NearLimit { pct, .. } => {
                                                            ui.label(
                                                                RichText::new(format!("LIMIT {pct}%"))
                                                                    .size(9.5)
                                                                    .strong()
                                                                    .color(p.warning_fg),
                                                            );
                                                        }
                                                        CreditLimitStatus::Ok if !s.party.is_active => {
                                                            ui.label(
                                                                RichText::new("ARCHIVED")
                                                                    .size(9.5)
                                                                    .color(p.text_muted),
                                                            );
                                                        }
                                                        CreditLimitStatus::Ok => {}
                                                    }
                                                });
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());

                            if resp.clicked() {
                                state.selected_party_id = Some(s.party.id);
                                action = PartiesAction::SelectParty(s.party.id);
                            }
                            ui.add_space(4.0);
                        }
                    });
            });

        ui.add_space(10.0);

        // Right: Selected Party Ledger Statement
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width((ui.available_width() - 4.0).max(320.0));
                ui.set_min_height(body_h - 24.0);

                let Some(stmt) = statement else {
                    ui.add_space(48.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Select a party on the left to view their ledger statement.")
                                .color(p.text_muted)
                                .size(14.0),
                        );
                    });
                    return;
                };

                let party = &stmt.party;

                // Party header + actions
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&party.name).size(18.0).strong());
                        ui.label(
                            RichText::new(party.party_type.label())
                                .size(11.5)
                                .color(p.accent),
                        );
                        if !party.is_active {
                            ui.label(
                                RichText::new("[ARCHIVED]")
                                    .size(11.0)
                                    .color(p.outflow)
                                    .strong(),
                            );
                        }
                    });
                    let meta = [
                        party.village_or_city.as_deref(),
                        party.phone.as_deref(),
                        party.gstin.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("  •  ");
                    if !meta.is_empty() {
                        ui.label(RichText::new(meta).size(12.0).color(p.text_muted));
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(crate::theme::primary_button("Save", p))
                            .on_hover_text("Save PDF")
                            .clicked()
                        {
                            action = PartiesAction::SaveStatementPdf {
                                only_purchase_sale: state.only_purchase_sale,
                                detailed: state.detailed_view,
                            };
                        }
                        if ui
                            .button("Print")
                            .on_hover_text("Print half-A4 (A5) across pages")
                            .clicked()
                        {
                            action = PartiesAction::PrintStatementPdf {
                                only_purchase_sale: state.only_purchase_sale,
                                detailed: state.detailed_view,
                            };
                        }
                        if ui
                            .button("CSV")
                            .on_hover_text("Export ledger statement to CSV (Excel)")
                            .clicked()
                        {
                            action = PartiesAction::ExportStatementCsv {
                                only_purchase_sale: state.only_purchase_sale,
                            };
                        }
                        if ui
                            .add(crate::theme::filled_button("WhatsApp", p.inflow))
                            .on_hover_text("Save PDF and open WhatsApp chat with party summary")
                            .clicked()
                        {
                            action = PartiesAction::ShareWhatsApp {
                                only_purchase_sale: state.only_purchase_sale,
                                detailed: state.detailed_view,
                            };
                        }
                        if can_manage_masters {
                            if ui.button("Edit").clicked() {
                                state.open_edit(party);
                            }
                            if party.is_active {
                                if ui.button("Archive").clicked() {
                                    action = PartiesAction::SetPartyActive {
                                        party_id: party.id,
                                        active: false,
                                    };
                                }
                            } else if ui.button("Restore").clicked() {
                                action = PartiesAction::SetPartyActive {
                                    party_id: party.id,
                                    active: true,
                                };
                            }
                        }
                    });
                });

                if let Some(limit) = party.credit_limit
                    && limit > Decimal::ZERO
                    && stmt.closing_side == BalanceSide::Dr
                    && stmt.closing_balance > Decimal::ZERO
                {
                    let pct = ((stmt.closing_balance * Decimal::from(100)) / limit).round_dp(0);
                    let over = stmt.closing_balance > limit;
                    if over || pct >= Decimal::from(80) {
                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(p.warning_bg)
                            .corner_radius(egui::CornerRadius::same(5))
                            .inner_margin(egui::Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let msg = if over {
                                        format!(
                                            "Credit limit exceeded: {} vs limit {} (over by {})",
                                            format_inr(stmt.closing_balance),
                                            format_inr(limit),
                                            format_inr((stmt.closing_balance - limit).round_dp(2)),
                                        )
                                    } else {
                                        format!(
                                            "Approaching credit limit ({pct}%): {} vs limit {}",
                                            format_inr(stmt.closing_balance),
                                            format_inr(limit),
                                        )
                                    };
                                    ui.label(RichText::new(msg).color(p.warning_fg).size(11.5).strong());
                                    if let Some(url) = credit_limit_whatsapp_url(
                                        "our firm",
                                        party,
                                        stmt.closing_balance,
                                        limit,
                                    ) && ui.small_button("Send Limit Reminder (WhatsApp)").clicked()
                                    {
                                        action = PartiesAction::OpenUrl(url);
                                    }
                                });
                            });
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                // Date range presets + custom inputs
                let today = Local::now().date_naive();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Period:").size(12.0).color(p.text_muted));
                    if ui.small_button("This Month").clicked() {
                        let start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
                            .unwrap_or(today);
                        state.set_dates(start, today);
                        action = PartiesAction::ApplyDateRange { from: start, to: today };
                    }
                    if ui.small_button("Last 30 Days").clicked() {
                        let start = today - Duration::days(30);
                        state.set_dates(start, today);
                        action = PartiesAction::ApplyDateRange { from: start, to: today };
                    }
                    if ui.small_button("This FY").clicked() {
                        let start = current_indian_fy_start(today);
                        state.set_dates(start, today);
                        action = PartiesAction::ApplyDateRange { from: start, to: today };
                    }
                    if ui.small_button("All Time").clicked() {
                        let start = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap_or(today);
                        state.set_dates(start, today);
                        action = PartiesAction::ApplyDateRange { from: start, to: today };
                    }
                    ui.separator();
                    ui.add(
                        egui::TextEdit::singleline(&mut state.from_text)
                            .desired_width(88.0)
                            .hint_text("YYYY-MM-DD"),
                    );
                    ui.label("to");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.to_text)
                            .desired_width(88.0)
                            .hint_text("YYYY-MM-DD"),
                    );
                    if ui.small_button("Apply").clicked() {
                        match (
                            NaiveDate::parse_from_str(state.from_text.trim(), "%Y-%m-%d"),
                            NaiveDate::parse_from_str(state.to_text.trim(), "%Y-%m-%d"),
                        ) {
                            (Ok(f), Ok(t)) if f <= t => {
                                state.from_date = f;
                                state.to_date = t;
                                state.date_error = None;
                                action = PartiesAction::ApplyDateRange { from: f, to: t };
                            }
                            _ => {
                                state.date_error =
                                    Some("Use valid YYYY-MM-DD dates (From <= To).".into());
                            }
                        }
                    }
                });

                ui.add_space(6.0);
                // Ledger View Mode: All vs Purchase & Sale Only + Detail toggle
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("View:").size(12.0).color(p.text_muted));
                    ui.selectable_value(&mut state.only_purchase_sale, false, "All Entries");
                    ui.selectable_value(
                        &mut state.only_purchase_sale,
                        true,
                        "Purchase & Sale Only",
                    );
                    ui.separator();
                    ui.checkbox(&mut state.detailed_view, "Detailed View (items, charges & notes)");
                });

                if let Some(ref err) = state.date_error {
                    ui.label(RichText::new(err).color(p.outflow).size(11.5));
                }

                ui.add_space(8.0);

                let filtered_stmt = stmt.filtered(state.only_purchase_sale);
                let filtered_rows = &filtered_stmt.rows;
                let mut disp_dr = Decimal::ZERO;
                let mut disp_cr = Decimal::ZERO;
                for r in filtered_rows {
                    if r.status != VoucherStatus::Voided {
                        disp_dr += r.debit;
                        disp_cr += r.credit;
                    }
                }

                // Statement KPI strip
                ui.columns(4, |cols| {
                    let cw = cols[0].available_width();
                    mini_stat(
                        &mut cols[0],
                        cw,
                        "Opening Bal.",
                        &format_balance_inr(stmt.opening_balance, stmt.opening_side),
                        p.text_primary,
                        p,
                    );
                    mini_stat(
                        &mut cols[1],
                        cw,
                        if state.only_purchase_sale {
                            "Pur./Sale Dr"
                        } else {
                            "Period Debit (Dr)"
                        },
                        &format_inr(disp_dr),
                        p.udhaar,
                        p,
                    );
                    mini_stat(
                        &mut cols[2],
                        cw,
                        if state.only_purchase_sale {
                            "Pur./Sale Cr"
                        } else {
                            "Period Credit (Cr)"
                        },
                        &format_inr(disp_cr),
                        p.inflow,
                        p,
                    );
                    let close_col = if stmt.closing_side == BalanceSide::Dr {
                        p.udhaar
                    } else {
                        p.inflow
                    };
                    mini_stat(
                        &mut cols[3],
                        cw,
                        if state.only_purchase_sale {
                            "Overall Bal. (All)"
                        } else {
                            "Closing Bal."
                        },
                        &format_balance_inr(stmt.closing_balance, stmt.closing_side),
                        close_col,
                        p,
                    );
                });

                ui.add_space(8.0);

                // Ledger rows
                if filtered_rows.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        let msg = if state.only_purchase_sale {
                            "No purchase or sale entries for this party in the selected range."
                        } else {
                            "No voucher entries for this party in the selected range."
                        };
                        ui.label(RichText::new(msg).color(p.text_muted));
                    });
                } else if state.detailed_view {
                    // Detailed card list showing line items, charges, and notes under every entry
                    egui::ScrollArea::vertical()
                        .id_salt("party_statement_detailed_scroll")
                        .show(ui, |ui| {
                            for row in filtered_rows {
                                let voided = row.status == VoucherStatus::Voided;
                                egui::Frame::new()
                                    .fill(p.bg_subtle)
                                    .stroke(egui::Stroke::new(0.6, p.border))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(row.date.format("%d-%m-%Y").to_string())
                                                    .size(11.5)
                                                    .color(p.text_muted),
                                            );
                                            ui.label(
                                                RichText::new(&row.voucher_no)
                                                    .monospace()
                                                    .strong()
                                                    .size(11.5),
                                            );
                                            let mode_lbl = if let Some(ref td) = row.trade_details {
                                                td.trade_mode.label()
                                            } else {
                                                row.voucher_type.label()
                                            };
                                            let title = if voided {
                                                format!("[VOIDED] {mode_lbl}")
                                            } else {
                                                mode_lbl.to_string()
                                            };
                                            ui.label(
                                                RichText::new(title)
                                                    .size(11.5)
                                                    .strong()
                                                    .color(if voided { p.text_muted } else { p.accent }),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format_balance_inr(
                                                            row.running_balance,
                                                            row.running_side,
                                                        ))
                                                        .monospace()
                                                        .strong()
                                                        .size(11.5),
                                                    );
                                                    if row.credit > Decimal::ZERO {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Cr {}",
                                                                format_inr_plain(row.credit)
                                                            ))
                                                            .monospace()
                                                            .color(p.inflow)
                                                            .size(11.5),
                                                        );
                                                    }
                                                    if row.debit > Decimal::ZERO {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Dr {}",
                                                                format_inr_plain(row.debit)
                                                            ))
                                                            .monospace()
                                                            .color(p.udhaar)
                                                            .size(11.5),
                                                        );
                                                    }
                                                },
                                            );
                                        });

                                        let mut meta = format!("Mode: {}", row.payment_mode.label());
                                        if let Some(ref rf) = row
                                            .reference_no
                                            .as_deref()
                                            .filter(|s| !s.is_empty())
                                        {
                                            meta.push_str(&format!("  •  Ref: {rf}"));
                                        }
                                        if !row.narration.trim().is_empty() {
                                            meta.push_str(&format!("  •  {}", row.narration.trim()));
                                        }
                                        ui.label(RichText::new(meta).size(11.0).color(p.text_muted));

                                        if let Some(ref td) = row.trade_details {
                                            for line in &td.lines {
                                                let lot = line
                                                    .lot_no
                                                    .as_deref()
                                                    .filter(|s| !s.is_empty())
                                                    .map(|l| format!(" [Lot {l}]"))
                                                    .unwrap_or_default();
                                                let wt = if line.net_weight > Decimal::ZERO {
                                                    format!(" | {} kg", line.net_weight.normalize())
                                                } else {
                                                    String::new()
                                                };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "  • {}{} — {} pkg{} @ {} = {}",
                                                        line.commodity_name,
                                                        lot,
                                                        line.bags_or_crates,
                                                        wt,
                                                        format_inr_plain(line.rate),
                                                        format_inr(line.amount),
                                                    ))
                                                    .monospace()
                                                    .size(11.0),
                                                );
                                            }
                                            for ch in &td.charges {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "  + {}: {}",
                                                        ch.label,
                                                        format_inr(ch.amount)
                                                    ))
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                                );
                                            }
                                            if let Some(ref tn) =
                                                td.notes.as_deref().filter(|s| !s.trim().is_empty())
                                            {
                                                ui.label(
                                                    RichText::new(format!("  Bill note: {tn}"))
                                                        .size(11.0)
                                                        .italics()
                                                        .color(p.text_muted),
                                                );
                                            }
                                        }
                                        if !row.notes.trim().is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "  Note: {}",
                                                    row.notes.trim()
                                                ))
                                                .size(11.0)
                                                .italics()
                                                .color(p.text_muted),
                                            );
                                        }
                                    });
                                ui.add_space(5.0);
                            }
                        });
                } else {
                    egui::ScrollArea::horizontal()
                        .id_salt("party_statement_hscroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            TableBuilder::new(ui)
                                .id_salt("party_statement_table")
                                .striped(true)
                                .resizable(true)
                                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                                .column(Column::initial(80.0).at_least(72.0)) // Date
                                .column(Column::initial(78.0).at_least(68.0)) // Voucher
                                .column(Column::remainder().at_least(140.0)) // Particulars
                                .column(Column::initial(92.0).at_least(76.0)) // Debit
                                .column(Column::initial(92.0).at_least(76.0)) // Credit
                                .column(Column::initial(114.0).at_least(96.0)) // Running Balance
                        .header(24.0, |mut header| {
                            for lbl in [
                                "Date",
                                "Voucher",
                                "Particulars / Mode",
                                "Debit (₹)",
                                "Credit (₹)",
                                "Balance",
                            ] {
                                header.col(|ui| {
                                    ui.label(RichText::new(lbl).strong().size(11.5));
                                });
                            }
                        })
                        .body(|mut body| {
                            for row in filtered_rows {
                                let voided = row.status == VoucherStatus::Voided;
                                body.row(28.0, |mut r| {
                                    r.col(|ui| {
                                        let rt = RichText::new(
                                            row.date.format("%d-%m-%Y").to_string(),
                                        )
                                        .size(11.5);
                                        ui.label(if voided {
                                            rt.color(p.text_muted).strikethrough()
                                        } else {
                                            rt
                                        });
                                    });
                                    r.col(|ui| {
                                        let rt = RichText::new(&row.voucher_no)
                                            .monospace()
                                            .size(11.5);
                                        ui.label(if voided {
                                            rt.color(p.text_muted).strikethrough()
                                        } else {
                                            rt
                                        });
                                    });
                                    r.col(|ui| {
                                        let mut text = format!(
                                            "{} ({})",
                                            row.voucher_type.short_label(),
                                            row.payment_mode.label()
                                        );
                                        if let Some(ref rf) = row
                                            .reference_no
                                            .as_deref()
                                            .filter(|s| !s.is_empty())
                                        {
                                            text.push_str(&format!(" • Ref: {rf}"));
                                        }
                                        if !row.narration.trim().is_empty() {
                                            text.push_str(&format!(" — {}", row.narration.trim()));
                                        }
                                        if !row.notes.trim().is_empty() {
                                            text.push_str(&format!(" | Note: {}", row.notes.trim()));
                                        }
                                        if voided {
                                            text = format!("[VOIDED] {text}");
                                        }
                                        ui.label(
                                            RichText::new(text).color(p.text_muted).size(11.5),
                                        );
                                    });
                                    r.col(|ui| {
                                        if row.debit > Decimal::ZERO {
                                            let rt = RichText::new(format_inr_plain(row.debit))
                                                .monospace()
                                                .color(if voided {
                                                    p.text_muted
                                                } else {
                                                    p.udhaar
                                                });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(if voided {
                                                        rt.strikethrough()
                                                    } else {
                                                        rt
                                                    });
                                                },
                                            );
                                        }
                                    });
                                    r.col(|ui| {
                                        if row.credit > Decimal::ZERO {
                                            let rt = RichText::new(format_inr_plain(row.credit))
                                                .monospace()
                                                .color(if voided {
                                                    p.text_muted
                                                } else {
                                                    p.inflow
                                                });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(if voided {
                                                        rt.strikethrough()
                                                    } else {
                                                        rt
                                                    });
                                                },
                                            );
                                        }
                                    });
                                    r.col(|ui| {
                                        let col = if row.running_balance.is_zero() {
                                            p.text_muted
                                        } else if row.running_side == BalanceSide::Dr {
                                            p.udhaar
                                        } else {
                                            p.inflow
                                        };
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format_balance_inr(
                                                        row.running_balance,
                                                        row.running_side,
                                                    ))
                                                    .monospace()
                                                    .strong()
                                                    .size(11.5)
                                                    .color(col),
                                                );
                                            },
                                        );
                                    });
                                });
                            }
                        });
                        });
                }

                if let Some(ref notes) = party.notes.as_deref().filter(|s| !s.trim().is_empty()) {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("Notes: {notes}"))
                            .size(11.5)
                            .color(p.text_muted),
                    );
                }
            });
    });

    // Add / Edit Party modal
    if state.form_open {
        let title = if state.editing_id.is_some() {
            "Edit Party"
        } else {
            "New Party"
        };
        let mut open = true;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("party_form_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Short Form / Code");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_code)
                                .desired_width(140.0)
                                .hint_text("e.g. FM, RKP"),
                        );
                        ui.end_row();

                        ui.label("Name *");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_name).desired_width(250.0),
                        );
                        ui.end_row();

                        ui.label("Type");
                        egui::ComboBox::from_id_salt("pf_type")
                            .selected_text(state.form_type.label())
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for pt in PartyType::ALL {
                                    ui.selectable_value(&mut state.form_type, pt, pt.label());
                                }
                            });
                        ui.end_row();

                        ui.label("Village / City");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_village)
                                .desired_width(250.0),
                        );
                        ui.end_row();

                        ui.label("Phone");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_phone).desired_width(250.0),
                        );
                        ui.end_row();

                        ui.label("GSTIN");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_gstin)
                                .desired_width(250.0)
                                .hint_text("Optional"),
                        );
                        ui.end_row();

                        ui.label("Opening Balance (₹)");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.form_opening_text)
                                    .desired_width(130.0)
                                    .hint_text("0.00"),
                            );
                            ui.radio_value(&mut state.form_opening_side, BalanceSide::Dr, "Dr");
                            ui.radio_value(&mut state.form_opening_side, BalanceSide::Cr, "Cr");
                        });
                        ui.end_row();

                        ui.label("Credit Limit (₹)");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.form_credit_limit_text)
                                .desired_width(160.0)
                                .hint_text("Optional (receivables)"),
                        );
                        ui.end_row();

                        ui.label("Notes");
                        ui.add(
                            egui::TextEdit::multiline(&mut state.form_notes)
                                .desired_width(250.0)
                                .desired_rows(2),
                        );
                        ui.end_row();
                    });

                if let Some(ref err) = state.form_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Save Party", p))
                        .clicked()
                    {
                        if state.form_name.trim().is_empty() {
                            state.form_error = Some("Party name is required.".into());
                        } else {
                            let opening_res = if state.form_opening_text.trim().is_empty() {
                                Ok(Decimal::ZERO)
                            } else {
                                parse_amount(&state.form_opening_text)
                            };
                            let limit_res = if state.form_credit_limit_text.trim().is_empty() {
                                Ok(None)
                            } else {
                                parse_amount(&state.form_credit_limit_text).map(Some)
                            };
                            match (opening_res, limit_res) {
                                (Ok(opening), Ok(limit)) => {
                                    let opt = |s: &str| {
                                        let t = s.trim();
                                        if t.is_empty() {
                                            None
                                        } else {
                                            Some(t.to_string())
                                        }
                                    };
                                    action = PartiesAction::SaveParty {
                                        id: state.editing_id,
                                        req: PartyFormRequest {
                                            code: opt(&state.form_code),
                                            name: state.form_name.trim().to_string(),
                                            party_type: state.form_type,
                                            village_or_city: opt(&state.form_village),
                                            phone: opt(&state.form_phone),
                                            gstin: opt(&state.form_gstin),
                                            opening_balance: opening,
                                            opening_side: state.form_opening_side,
                                            credit_limit: limit,
                                            notes: opt(&state.form_notes),
                                        },
                                    };
                                    state.form_open = false;
                                }
                                (Err(e), _) => {
                                    state.form_error =
                                        Some(format!("Invalid opening balance: {e}"));
                                }
                                (_, Err(e)) => {
                                    state.form_error = Some(format!("Invalid credit limit: {e}"));
                                }
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.form_open = false;
                    }
                });
            });
        if !open {
            state.form_open = false;
        }
    }

    action
}



fn mini_stat(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    value: &str,
    accent: Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_canvas)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(90.0));
            ui.label(RichText::new(label).size(10.5).color(p.text_muted));
            ui.label(RichText::new(value).size(14.0).strong().color(accent));
        });
}
