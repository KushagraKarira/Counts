use crate::theme::Palette;
use chrono::NaiveDate;
use counts_core::{
    ChargeSide, Firm, NewTradeRequest, Party, Trade, TradeCharge, TradeLine, TradeMode,
    TradeStatus, compute_trade_totals, format_inr, format_inr_plain, parse_amount,
};
use counts_print::{PageSize, ThermalWidth, render_trade_text};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

pub enum BillingAction {
    None,
    ChangeDate(NaiveDate),
    Refresh,
    PostTrade(NewTradeRequest),
    VoidTrade { trade_id: Uuid, reason: String },
    SaveThermalEscpos(Trade),
    SaveTradePdf(Trade, PageSize),
}

#[derive(Clone)]
pub struct DraftLine {
    pub commodity: String,
    pub lot_no: String,
    pub bags: String,
    pub gross_wt: String,
    pub tare_wt: String,
    pub rate: String,
}

impl Default for DraftLine {
    fn default() -> Self {
        Self {
            commodity: String::new(),
            lot_no: String::new(),
            bags: "1".to_string(),
            gross_wt: String::new(),
            tare_wt: String::new(),
            rate: String::new(),
        }
    }
}

impl DraftLine {
    pub fn to_trade_line(&self) -> TradeLine {
        let bags = self.bags.trim().parse::<i32>().unwrap_or(0);
        let gross = parse_dec(&self.gross_wt);
        let tare = parse_dec(&self.tare_wt);
        let rate = parse_dec(&self.rate);
        let lot = if self.lot_no.trim().is_empty() {
            None
        } else {
            Some(self.lot_no.trim().to_string())
        };
        TradeLine::compute(
            self.commodity.trim().to_string(),
            lot,
            bags,
            gross,
            tare,
            Decimal::ZERO,
            rate,
        )
    }
}

#[derive(Clone)]
pub struct DraftCharge {
    pub label: String,
    pub side: ChargeSide,
    pub amount: String,
}

pub struct BillingState {
    pub search: String,
    pub filter_mode: Option<TradeMode>,
    pub show_voided: bool,

    // New bill form
    pub entry_open: bool,
    pub mode: TradeMode,
    pub seller_party_id: Option<Uuid>,
    pub buyer_party_id: Option<Uuid>,
    pub lines: Vec<DraftLine>,
    pub charges: Vec<DraftCharge>,
    pub notes: String,
    pub form_error: Option<String>,

    // Thermal slip preview modal
    pub preview_trade: Option<Trade>,

    // Void modal
    pub void_target: Option<Trade>,
    pub void_reason: String,
}

impl Default for BillingState {
    fn default() -> Self {
        Self {
            search: String::new(),
            filter_mode: None,
            show_voided: true,
            entry_open: true,
            mode: TradeMode::CommissionAgency,
            seller_party_id: None,
            buyer_party_id: None,
            lines: vec![DraftLine::default()],
            charges: Vec::new(),
            notes: String::new(),
            form_error: None,
            preview_trade: None,
            void_target: None,
            void_reason: String::new(),
        }
    }
}

impl BillingState {
    pub fn clear_entry(&mut self) {
        self.lines = vec![DraftLine::default()];
        self.charges.clear();
        self.notes.clear();
        self.form_error = None;
    }
}

const FRUIT_PRESETS: [&str; 6] = [
    "Alphonso Mango",
    "Nashik Grapes",
    "Shimla Apple",
    "Banana",
    "Pomegranate",
    "Kinnow",
];

fn parse_dec(raw: &str) -> Decimal {
    let cleaned = raw.trim().replace(',', "");
    if cleaned.is_empty() {
        return Decimal::ZERO;
    }
    Decimal::from_str(&cleaned).unwrap_or(Decimal::ZERO)
}

pub fn show(
    ui: &mut egui::Ui,
    date: NaiveDate,
    firm: &Firm,
    parties: &[Party],
    trades: &[Trade],
    state: &mut BillingState,
    operator_name: &str,
    workstation: &str,
    thermal_width: ThermalWidth,
    can_write: bool,
    p: Palette,
) -> BillingAction {
    if !can_write {
        state.entry_open = false;
        state.void_target = None;
    }
    let mut action = BillingAction::None;

    // Header bar
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Billing & Auctions").size(22.0).strong());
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
                RichText::new(
                    "Commission Agency (Patti) & Direct Wholesale Trading  •  Auto-posts to Party Khata",
                )
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh").clicked() {
                action = BillingAction::Refresh;
            }
            ui.separator();
            if ui.button("Next >").clicked()
                && let Some(d) = date.succ_opt()
            {
                action = BillingAction::ChangeDate(d);
            }
            let today = chrono::Local::now().date_naive();
            if ui
                .button(RichText::new(format!("  {}  ", date.format("%d %b %Y"))).strong())
                .on_hover_text("Click to jump to Today")
                .clicked()
            {
                action = BillingAction::ChangeDate(today);
            }
            if ui.button("< Prev").clicked()
                && let Some(d) = date.pred_opt()
            {
                action = BillingAction::ChangeDate(d);
            }
        });
    });

    ui.add_space(10.0);

    // KPI strip
    let mut posted_count = 0usize;
    let mut patti_gross = Decimal::ZERO;
    let mut direct_sales = Decimal::ZERO;
    let mut direct_purchases = Decimal::ZERO;
    let mut total_charges = Decimal::ZERO;

    for t in trades {
        if t.status == TradeStatus::Voided {
            continue;
        }
        posted_count += 1;
        total_charges += t.total_charges;
        match t.trade_mode {
            TradeMode::CommissionAgency => patti_gross += t.gross_amount,
            TradeMode::DirectSale => direct_sales += t.net_amount,
            TradeMode::DirectPurchase => direct_purchases += t.net_amount,
        }
    }

    let card_w = ((ui.available_width() - 40.0) / 5.0).max(135.0);
    ui.horizontal(|ui| {
        kpi_card(
            ui,
            card_w,
            "Bills Posted",
            &posted_count.to_string(),
            "For selected date",
            p.text_primary,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Auction Patti Gross",
            &format_inr(patti_gross),
            "Commission agency",
            p.accent,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Direct Sales",
            &format_inr(direct_sales),
            "Wholesale invoices",
            p.inflow,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Direct Purchases",
            &format_inr(direct_purchases),
            "Supplier bills",
            p.outflow,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Charges / Arhat",
            &format_inr(total_charges),
            "Commission, tax & fees",
            p.udhaar,
            p,
        );
    });

    ui.add_space(10.0);

    // Collapsible New Bill / Auction Entry (write roles only)
    if can_write {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let lbl = if state.entry_open {
                        "▼ New Bill / Auction Patti"
                    } else {
                        "▶ New Bill / Auction Patti"
                    };
                    if ui
                        .selectable_label(false, RichText::new(lbl).strong().size(14.0))
                        .clicked()
                    {
                        state.entry_open = !state.entry_open;
                    }
                    ui.label(
                        RichText::new("F6 Billing  •  Auto-updates Party Khata on post")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                });

            if state.entry_open {
                ui.add_space(8.0);

                // Mode selector + parties
                ui.horizontal_wrapped(|ui| {
                    for mode in TradeMode::ALL {
                        if ui
                            .selectable_label(state.mode == mode, mode.label())
                            .clicked()
                        {
                            state.mode = mode;
                            state.form_error = None;
                        }
                    }
                    ui.separator();

                    if matches!(
                        state.mode,
                        TradeMode::CommissionAgency | TradeMode::DirectPurchase
                    ) {
                        ui.label("Seller / Farmer:");
                        party_combo(
                            ui,
                            "bill_seller",
                            parties,
                            &mut state.seller_party_id,
                            "Select seller...",
                        );
                    }
                    if matches!(
                        state.mode,
                        TradeMode::CommissionAgency | TradeMode::DirectSale
                    ) {
                        ui.label("Buyer:");
                        party_combo(
                            ui,
                            "bill_buyer",
                            parties,
                            &mut state.buyer_party_id,
                            "Select buyer...",
                        );
                    }
                });

                ui.add_space(6.0);

                // Fruit quick-picks
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Quick fruit:")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                    for fruit in FRUIT_PRESETS {
                        if ui.small_button(fruit).clicked() {
                            if let Some(last) = state.lines.last_mut()
                                && last.commodity.trim().is_empty()
                            {
                                last.commodity = fruit.to_string();
                            } else {
                                state.lines.push(DraftLine {
                                    commodity: fruit.to_string(),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                });

                ui.add_space(6.0);

                // Dynamic line items grid
                let mut remove_line_idx = None;
                egui::Grid::new("bill_lines_grid")
                    .num_columns(8)
                    .spacing([6.0, 5.0])
                    .show(ui, |ui| {
                        for h in [
                            "Commodity *",
                            "Lot #",
                            "Pkg",
                            "Gross (kg)",
                            "Tare (kg)",
                            "Net (kg)",
                            "Rate (₹)",
                            "Amount (₹)",
                        ] {
                            ui.label(RichText::new(h).strong().size(11.5));
                        }
                        ui.end_row();

                        let line_count = state.lines.len();
                        for (i, line) in state.lines.iter_mut().enumerate() {
                            let computed = line.to_trade_line();
                            ui.add(
                                egui::TextEdit::singleline(&mut line.commodity)
                                    .desired_width(155.0)
                                    .hint_text("e.g. Alphonso Mango"),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut line.lot_no)
                                    .desired_width(60.0)
                                    .hint_text("L-01"),
                            );
                            ui.add(egui::TextEdit::singleline(&mut line.bags).desired_width(48.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut line.gross_wt)
                                    .desired_width(72.0)
                                    .hint_text("0"),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut line.tare_wt)
                                    .desired_width(62.0)
                                    .hint_text("0"),
                            );
                            ui.label(
                                RichText::new(if computed.net_weight > Decimal::ZERO {
                                    format!("{}", computed.net_weight.normalize())
                                } else {
                                    "—".into()
                                })
                                .monospace()
                                .size(11.5),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut line.rate)
                                    .desired_width(78.0)
                                    .hint_text("0.00"),
                            );
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format_inr_plain(computed.amount))
                                        .monospace()
                                        .strong()
                                        .size(12.0),
                                );
                                if line_count > 1 && ui.small_button("×").clicked() {
                                    remove_line_idx = Some(i);
                                }
                            });
                            ui.end_row();
                        }
                    });

                if let Some(i) = remove_line_idx {
                    state.lines.remove(i);
                }

                // Build live preview lines & totals for charge preset calculations
                let preview_lines: Vec<TradeLine> = state
                    .lines
                    .iter()
                    .filter(|l| !l.commodity.trim().is_empty())
                    .map(DraftLine::to_trade_line)
                    .collect();
                let gross_now: Decimal = preview_lines.iter().map(|l| l.amount).sum();
                let total_pkgs: i32 = preview_lines.iter().map(|l| l.bags_or_crates).sum();

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("+ Add Line").clicked() {
                        state.lines.push(DraftLine::default());
                    }
                    ui.separator();
                    ui.label(
                        RichText::new("Add charge:")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                    let arhat_pct = if firm.default_arhat_pct > Decimal::ZERO {
                        firm.default_arhat_pct
                    } else {
                        Decimal::from(6)
                    };
                    let tax_pct = if firm.default_mandi_tax_pct > Decimal::ZERO {
                        firm.default_mandi_tax_pct
                    } else {
                        Decimal::from(1)
                    };
                    if ui
                        .small_button(format!("Arhat {arhat_pct}%"))
                        .clicked()
                    {
                        let amt = (gross_now * arhat_pct / Decimal::from(100)).round_dp(2);
                        state.charges.push(DraftCharge {
                            label: format!("Arhat ({arhat_pct}%)"),
                            side: ChargeSide::DeductFromSeller,
                            amount: format!("{amt:.2}"),
                        });
                    }
                    if ui
                        .small_button(format!("Mandi Tax {tax_pct}%"))
                        .clicked()
                    {
                        let amt = (gross_now * tax_pct / Decimal::from(100)).round_dp(2);
                        state.charges.push(DraftCharge {
                            label: format!("Mandi Tax ({tax_pct}%)"),
                            side: ChargeSide::AddToBuyer,
                            amount: format!("{amt:.2}"),
                        });
                    }
                    if ui.small_button("Hamali (₹10/pkg)").clicked() {
                        let amt = Decimal::from(total_pkgs.max(1) * 10);
                        state.charges.push(DraftCharge {
                            label: "Hamali".into(),
                            side: ChargeSide::DeductFromSeller,
                            amount: format!("{amt:.2}"),
                        });
                    }
                    if ui.small_button("Tulai (₹50)").clicked() {
                        state.charges.push(DraftCharge {
                            label: "Tulai / Weighing".into(),
                            side: ChargeSide::DeductFromSeller,
                            amount: "50.00".into(),
                        });
                    }
                    if ui.small_button("+ Custom Charge").clicked() {
                        state.charges.push(DraftCharge {
                            label: "Freight".into(),
                            side: ChargeSide::AddToBuyer,
                            amount: "0.00".into(),
                        });
                    }
                });

                // Charges list
                let mut remove_charge_idx = None;
                if !state.charges.is_empty() {
                    ui.add_space(4.0);
                    for (i, ch) in state.charges.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ch.label)
                                    .desired_width(150.0)
                                    .hint_text("Charge label"),
                            );
                            egui::ComboBox::from_id_salt(("bill_charge_side", i))
                                .selected_text(ch.side.label_for(state.mode))
                                .width(175.0)
                                .show_ui(ui, |ui| {
                                    for side in ChargeSide::ALL {
                                        ui.selectable_value(
                                            &mut ch.side,
                                            side,
                                            side.label_for(state.mode),
                                        );
                                    }
                                });
                            ui.label("₹");
                            ui.add(
                                egui::TextEdit::singleline(&mut ch.amount)
                                    .desired_width(90.0)
                                    .hint_text("0.00"),
                            );
                            if ui.small_button("×").clicked() {
                                remove_charge_idx = Some(i);
                            }
                        });
                    }
                }
                if let Some(i) = remove_charge_idx {
                    state.charges.remove(i);
                }

                let preview_charges: Vec<TradeCharge> = state
                    .charges
                    .iter()
                    .filter(|c| !c.label.trim().is_empty())
                    .map(|c| TradeCharge {
                        label: c.label.trim().to_string(),
                        side: c.side,
                        amount: parse_dec(&c.amount),
                    })
                    .collect();
                let totals = compute_trade_totals(state.mode, &preview_lines, &preview_charges);

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Notes + live totals + Post button
                ui.horizontal_wrapped(|ui| {
                    ui.label("Notes:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notes)
                            .desired_width(210.0)
                            .hint_text("Vehicle no. / remark"),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Gross: {}", format_inr(totals.gross_amount)))
                            .strong(),
                    );
                    match state.mode {
                        TradeMode::CommissionAgency => {
                            ui.label(
                                RichText::new(format!(
                                    "Seller Net: {}",
                                    format_inr(totals.seller_net)
                                ))
                                .color(p.inflow)
                                .strong(),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Buyer Total: {}",
                                    format_inr(totals.buyer_net)
                                ))
                                .color(p.udhaar)
                                .strong(),
                            );
                        }
                        TradeMode::DirectPurchase => {
                            ui.label(
                                RichText::new(format!(
                                    "Net Payable: {}",
                                    format_inr(totals.seller_net)
                                ))
                                .color(p.outflow)
                                .strong(),
                            );
                        }
                        TradeMode::DirectSale => {
                            ui.label(
                                RichText::new(format!(
                                    "Net Receivable: {}",
                                    format_inr(totals.buyer_net)
                                ))
                                .color(p.inflow)
                                .strong(),
                            );
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("Post Bill").strong()).fill(p.accent))
                            .clicked()
                        {
                            let mut parsed_charges = Vec::new();
                            let mut charge_err = None;
                            for c in &state.charges {
                                if c.label.trim().is_empty() {
                                    continue;
                                }
                                match if c.amount.trim().is_empty() {
                                    Ok(Decimal::ZERO)
                                } else {
                                    parse_amount(&c.amount)
                                } {
                                    Ok(amt) if amt > Decimal::ZERO => parsed_charges.push(TradeCharge {
                                        label: c.label.trim().to_string(),
                                        side: c.side,
                                        amount: amt,
                                    }),
                                    Ok(_) => {}
                                    Err(e) => {
                                        charge_err = Some(format!("Invalid charge '{}': {e}", c.label));
                                        break;
                                    }
                                }
                            }
                            if let Some(err) = charge_err {
                                state.form_error = Some(err);
                            } else {
                                let seller_name = state.seller_party_id.and_then(|id| {
                                    parties.iter().find(|pt| pt.id == id).map(|pt| pt.name.clone())
                                });
                                let buyer_name = state.buyer_party_id.and_then(|id| {
                                    parties.iter().find(|pt| pt.id == id).map(|pt| pt.name.clone())
                                });
                                action = BillingAction::PostTrade(NewTradeRequest {
                                    trade_date: date,
                                    trade_mode: state.mode,
                                    seller_party_id: if state.mode == TradeMode::DirectSale {
                                        None
                                    } else {
                                        state.seller_party_id
                                    },
                                    seller_name: if state.mode == TradeMode::DirectSale {
                                        None
                                    } else {
                                        seller_name
                                    },
                                    buyer_party_id: if state.mode == TradeMode::DirectPurchase {
                                        None
                                    } else {
                                        state.buyer_party_id
                                    },
                                    buyer_name: if state.mode == TradeMode::DirectPurchase {
                                        None
                                    } else {
                                        buyer_name
                                    },
                                    lines: preview_lines,
                                    charges: parsed_charges,
                                    notes: if state.notes.trim().is_empty() {
                                        None
                                    } else {
                                        Some(state.notes.trim().to_string())
                                    },
                                    created_by: operator_name.to_string(),
                                    workstation: Some(workstation.to_string()),
                                });
                            }
                        }
                        if ui.button("Clear").clicked() {
                            state.clear_entry();
                        }
                    });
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
                .hint_text("Search bill no., party, commodity..."),
        );
        ui.separator();
        if ui
            .selectable_label(state.filter_mode.is_none(), "All")
            .clicked()
        {
            state.filter_mode = None;
        }
        for mode in TradeMode::ALL {
            if ui
                .selectable_label(state.filter_mode == Some(mode), mode.short_label())
                .clicked()
            {
                state.filter_mode = Some(mode);
            }
        }
        ui.separator();
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();
    let filtered: Vec<&Trade> = trades
        .iter()
        .filter(|t| {
            if !state.show_voided && t.status == TradeStatus::Voided {
                return false;
            }
            if let Some(fm) = state.filter_mode
                && t.trade_mode != fm
            {
                return false;
            }
            if !q.is_empty() {
                let items: String = t
                    .lines
                    .iter()
                    .map(|l| l.commodity_name.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let hay = format!(
                    "{} {} {} {}",
                    t.display_number(),
                    t.seller_name.as_deref().unwrap_or(""),
                    t.buyer_name.as_deref().unwrap_or(""),
                    items
                )
                .to_lowercase();
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect();

    // Posted Bills table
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
                        RichText::new("No bills or auction entries for this date.")
                            .color(p.text_muted)
                            .size(14.0),
                    );
                });
                ui.add_space(28.0);
                return;
            }

            TableBuilder::new(ui)
                .id_salt("billing_trades_table")
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(92.0).at_least(80.0)) // Bill No
                .column(Column::initial(74.0).at_least(66.0)) // Mode
                .column(Column::initial(180.0).at_least(120.0)) // Parties
                .column(Column::remainder().at_least(140.0)) // Items summary
                .column(Column::initial(104.0).at_least(84.0)) // Gross
                .column(Column::initial(90.0).at_least(72.0)) // Charges
                .column(Column::initial(108.0).at_least(88.0)) // Net
                .column(Column::initial(185.0).at_least(165.0)) // Actions
                .header(26.0, |mut header| {
                    for h in [
                        "Bill No",
                        "Mode",
                        "Seller / Buyer",
                        "Items",
                        "Gross (₹)",
                        "Charges (₹)",
                        "Net (₹)",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(h).strong().size(12.0));
                        });
                    }
                })
                .body(|mut body| {
                    for t in filtered {
                        let voided = t.status == TradeStatus::Voided;
                        body.row(30.0, |mut row| {
                            row.col(|ui| {
                                let rt = RichText::new(t.display_number()).monospace().size(12.0);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            row.col(|ui| {
                                let col = match t.trade_mode {
                                    TradeMode::CommissionAgency => p.accent,
                                    TradeMode::DirectSale => p.inflow,
                                    TradeMode::DirectPurchase => p.outflow,
                                };
                                ui.label(
                                    RichText::new(t.trade_mode.short_label())
                                        .color(if voided { p.text_muted } else { col })
                                        .strong()
                                        .size(12.0),
                                );
                            });
                            row.col(|ui| {
                                let parties_str = match t.trade_mode {
                                    TradeMode::CommissionAgency => format!(
                                        "{} → {}",
                                        t.seller_name.as_deref().unwrap_or("—"),
                                        t.buyer_name.as_deref().unwrap_or("—")
                                    ),
                                    TradeMode::DirectPurchase => {
                                        t.seller_name.as_deref().unwrap_or("—").to_string()
                                    }
                                    TradeMode::DirectSale => {
                                        t.buyer_name.as_deref().unwrap_or("—").to_string()
                                    }
                                };
                                ui.label(RichText::new(parties_str).size(12.0));
                            });
                            row.col(|ui| {
                                let mut summary = t
                                    .lines
                                    .iter()
                                    .map(|l| format!("{} ({})", l.commodity_name, l.bags_or_crates))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                if voided {
                                    summary = format!("[VOIDED] {summary}");
                                }
                                ui.label(RichText::new(summary).color(p.text_muted).size(11.5));
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format_inr_plain(t.gross_amount))
                                                .monospace()
                                                .color(if voided {
                                                    p.text_muted
                                                } else {
                                                    p.text_primary
                                                }),
                                        );
                                    },
                                );
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format_inr_plain(t.total_charges))
                                                .monospace()
                                                .color(p.text_muted),
                                        );
                                    },
                                );
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let rt = RichText::new(format_inr_plain(t.net_amount))
                                            .monospace()
                                            .strong()
                                            .color(if voided { p.text_muted } else { p.inflow });
                                        ui.label(if voided { rt.strikethrough() } else { rt });
                                    },
                                );
                            });
                            row.col(|ui| {
                                if ui.small_button("Slip").clicked() {
                                    state.preview_trade = Some(t.clone());
                                }
                                if ui.small_button("A5").on_hover_text("Export A5 PDF").clicked() {
                                    action = BillingAction::SaveTradePdf(t.clone(), PageSize::A5);
                                }
                                if ui.small_button("A4").on_hover_text("Export A4 PDF").clicked() {
                                    action = BillingAction::SaveTradePdf(t.clone(), PageSize::A4);
                                }
                                if can_write && !voided && ui.small_button("Void").clicked() {
                                    state.void_target = Some(t.clone());
                                    state.void_reason.clear();
                                }
                            });
                        });
                    }
                });
        });

    // Thermal Slip preview modal
    if let Some(trade) = state.preview_trade.clone() {
        let mut open = true;
        egui::Window::new(format!(
            "Thermal Parchi Preview — {} ({})",
            trade.display_number(),
            thermal_width.label()
        ))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .show(ui.ctx(), |ui| {
            let preview = render_trade_text(firm, &trade, thermal_width);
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
                    action = BillingAction::SaveThermalEscpos(trade.clone());
                }
                if ui.button("Export A5 PDF").clicked() {
                    action = BillingAction::SaveTradePdf(trade.clone(), PageSize::A5);
                }
                if ui.button("Export A4 PDF").clicked() {
                    action = BillingAction::SaveTradePdf(trade.clone(), PageSize::A4);
                }
            });
        });
        if !open {
            state.preview_trade = None;
        }
    }

    // Void modal
    if let Some(target) = state.void_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Void Bill {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(
                    "Voiding reverses the linked Party Khata journal entry while keeping an audit record.",
                );
                ui.add_space(6.0);
                ui.label("Reason (required):");
                ui.add(
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .desired_width(300.0)
                        .hint_text("e.g. Auction cancelled / wrong rate"),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("Confirm Void").fill(p.outflow))
                        .clicked()
                        && !state.void_reason.trim().is_empty()
                    {
                        action = BillingAction::VoidTrade {
                            trade_id: target.id,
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

fn party_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    parties: &[Party],
    selected: &mut Option<Uuid>,
    placeholder: &str,
) {
    let label = selected
        .and_then(|id| parties.iter().find(|pt| pt.id == id))
        .map(|pt| pt.name.as_str())
        .unwrap_or(placeholder);
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(175.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, None, "— None —");
            for pt in parties {
                ui.selectable_value(
                    selected,
                    Some(pt.id),
                    format!("{} ({})", pt.name, pt.party_type.label()),
                );
            }
        });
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
            ui.set_width((width - 24.0).max(105.0));
            ui.label(RichText::new(title).size(11.5).color(p.text_muted));
            ui.add_space(3.0);
            ui.label(RichText::new(value).size(17.0).strong().color(accent));
            ui.add_space(2.0);
            ui.label(RichText::new(subtitle).size(10.5).color(p.text_muted));
        });
}
