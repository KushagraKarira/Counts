use crate::theme::Palette;
use crate::widgets::kpi_card;
use chrono::{Datelike, Duration, Local, NaiveDate};
use counts_core::{
    ChargeSide, Firm, LastFruitRate, NewTradeRequest, Party, Trade, TradeCharge, TradeLine,
    TradeMode, TradeStatus, compute_trade_totals, format_inr, format_inr_plain, parse_amount,
};
use counts_print::{ThermalWidth, render_trade_text};
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeSection {
    Purchase,
    Sale,
}

impl TradeSection {
    pub fn title(self) -> &'static str {
        match self {
            Self::Purchase => "Purchase",
            Self::Sale => "Sale",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Purchase => {
                "Single & bulk purchase entries for multiple fruits and vendors, plus commission bills"
            }
            Self::Sale => {
                "Single & bulk sale entries to multiple customers and fruits, plus commission bills"
            }
        }
    }

    pub fn party_label(self) -> &'static str {
        match self {
            Self::Purchase => "Vendor",
            Self::Sale => "Customer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryMode {
    Single,
    Bulk,
    Commission,
}

pub enum TradeViewAction {
    None,
    ChangeDateRange { from: NaiveDate, to: NaiveDate },
    Refresh,
    PostTrade(NewTradeRequest),
    PostTradeAndPrint(NewTradeRequest),
    PostTradeAndWhatsApp(NewTradeRequest),
    PostBulkTrades(Vec<NewTradeRequest>),
    VoidTrade { trade_id: Uuid, reason: String },
    DeleteTrade(Uuid),
    SaveThermalEscpos(Trade),
    SaveTradePdf(Trade),
    PrintTradePdf(Trade),
    ShareWhatsApp(Trade),
    ExportCsv(Vec<Trade>),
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
            bags: "1".into(),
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
pub struct BulkDraftRow {
    pub party_id: Option<Uuid>,
    pub commodity: String,
    pub lot_no: String,
    pub bags: String,
    pub gross_wt: String,
    pub tare_wt: String,
    pub rate: String,
    pub notes: String,
}

impl Default for BulkDraftRow {
    fn default() -> Self {
        Self {
            party_id: None,
            commodity: String::new(),
            lot_no: String::new(),
            bags: "1".into(),
            gross_wt: String::new(),
            tare_wt: String::new(),
            rate: String::new(),
            notes: String::new(),
        }
    }
}

impl BulkDraftRow {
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

    pub fn is_empty(&self) -> bool {
        self.party_id.is_none()
            && self.commodity.trim().is_empty()
            && self.gross_wt.trim().is_empty()
            && self.rate.trim().is_empty()
    }
}

#[derive(Clone)]
pub struct DraftCharge {
    pub label: String,
    pub side: ChargeSide,
    pub amount: String,
}

pub struct TradeSectionState {
    pub section: TradeSection,
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub from_text: String,
    pub to_text: String,
    pub date_error: Option<String>,
    pub search: String,
    pub show_voided: bool,

    // Entry panel
    pub entry_open: bool,
    pub entry_mode: EntryMode,
    pub entry_date_text: String,
    pub seller_party_id: Option<Uuid>,
    pub buyer_party_id: Option<Uuid>,
    pub lines: Vec<DraftLine>,
    pub charges: Vec<DraftCharge>,
    pub notes: String,

    // Bulk grid
    pub bulk_rows: Vec<BulkDraftRow>,
    pub bulk_notes: String,

    pub form_error: Option<String>,
    pub preview_trade: Option<Trade>,
    pub void_target: Option<Trade>,
    pub void_reason: String,
    pub delete_target: Option<Trade>,
}

impl TradeSectionState {
    pub fn new(section: TradeSection, today: NaiveDate) -> Self {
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
            entry_mode: EntryMode::Single,
            entry_date_text: today.format("%Y-%m-%d").to_string(),
            seller_party_id: None,
            buyer_party_id: None,
            lines: vec![DraftLine::default()],
            charges: Vec::new(),
            notes: String::new(),
            bulk_rows: vec![
                BulkDraftRow::default(),
                BulkDraftRow::default(),
                BulkDraftRow::default(),
            ],
            bulk_notes: String::new(),
            form_error: None,
            preview_trade: None,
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

    pub fn clear_single(&mut self) {
        self.lines = vec![DraftLine::default()];
        self.charges.clear();
        self.notes.clear();
        self.form_error = None;
    }

    pub fn clear_bulk(&mut self) {
        self.bulk_rows = vec![
            BulkDraftRow::default(),
            BulkDraftRow::default(),
            BulkDraftRow::default(),
        ];
        self.bulk_notes.clear();
        self.form_error = None;
    }

    pub fn prefill_from_trade(&mut self, t: &Trade, today: NaiveDate) {
        self.entry_open = true;
        self.entry_mode = match t.trade_mode {
            TradeMode::CommissionAgency => EntryMode::Commission,
            TradeMode::DirectPurchase | TradeMode::DirectSale => EntryMode::Single,
        };
        self.entry_date_text = today.format("%Y-%m-%d").to_string();
        self.seller_party_id = t.seller_party_id;
        self.buyer_party_id = t.buyer_party_id;
        self.lines = if t.lines.is_empty() {
            vec![DraftLine::default()]
        } else {
            t.lines
                .iter()
                .map(|l| DraftLine {
                    commodity: l.commodity_name.clone(),
                    lot_no: l.lot_no.clone().unwrap_or_default(),
                    bags: l.bags_or_crates.to_string(),
                    gross_wt: if l.gross_weight > Decimal::ZERO {
                        l.gross_weight.normalize().to_string()
                    } else {
                        String::new()
                    },
                    tare_wt: if l.tare_weight > Decimal::ZERO {
                        l.tare_weight.normalize().to_string()
                    } else {
                        String::new()
                    },
                    rate: format!("{:.2}", l.rate),
                })
                .collect()
        };
        self.charges = t
            .charges
            .iter()
            .map(|c| DraftCharge {
                label: c.label.clone(),
                side: c.side,
                amount: format!("{:.2}", c.amount),
            })
            .collect();
        self.notes = t.notes.clone().unwrap_or_default();
        self.form_error = None;
    }
}

fn parse_dec(raw: &str) -> Decimal {
    let cleaned = raw.trim().replace(',', "");
    if cleaned.is_empty() {
        return Decimal::ZERO;
    }
    Decimal::from_str(&cleaned).unwrap_or(Decimal::ZERO)
}

fn trade_matches_section(t: &Trade, section: TradeSection) -> bool {
    match section {
        TradeSection::Purchase => {
            matches!(t.trade_mode, TradeMode::DirectPurchase | TradeMode::CommissionAgency)
        }
        TradeSection::Sale => {
            matches!(t.trade_mode, TradeMode::DirectSale | TradeMode::CommissionAgency)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    firm: &Firm,
    parties: &[Party],
    party_summaries: &[counts_core::PartyBalanceSummary],
    commodities: &[counts_core::Commodity],
    inventory_lots: &[counts_core::InventoryLot],
    last_party_rates: &BTreeMap<(Uuid, bool, String), LastFruitRate>,
    trades: &[Trade],
    state: &mut TradeSectionState,
    operator_name: &str,
    workstation: &str,
    thermal_width: ThermalWidth,
    can_write: bool,
    can_delete: bool,
    p: Palette,
) -> TradeViewAction {
    if !can_write {
        state.entry_open = false;
        state.void_target = None;
    }
    if !can_delete {
        state.delete_target = None;
    }

    let mut action = TradeViewAction::None;
    let section_trades: Vec<&Trade> = trades
        .iter()
        .filter(|t| trade_matches_section(t, state.section))
        .collect();
    let rows = filter_trades(&section_trades, state);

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
                action = TradeViewAction::ExportCsv(rows.iter().copied().cloned().collect());
            }
            if ui.button("Refresh").clicked() {
                action = TradeViewAction::Refresh;
            }
            if can_write {
                let lbl = if state.entry_open {
                    "Hide Form"
                } else {
                    match state.section {
                        TradeSection::Purchase => "+ New Purchase",
                        TradeSection::Sale => "+ New Sale",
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

    // Date presets
    let today = Local::now().date_naive();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Period:").size(12.0).color(p.text_muted));
        if ui.small_button("Today").clicked() {
            state.set_dates(today, today);
            action = TradeViewAction::ChangeDateRange { from: today, to: today };
        }
        if ui.small_button("7 Days").clicked() {
            let from = today - Duration::days(6);
            state.set_dates(from, today);
            action = TradeViewAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("This Month").clicked() {
            let from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
            state.set_dates(from, today);
            action = TradeViewAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("This FY").clicked() {
            let yr = if today.month() >= 4 {
                today.year()
            } else {
                today.year() - 1
            };
            let from = NaiveDate::from_ymd_opt(yr, 4, 1).unwrap_or(today);
            state.set_dates(from, today);
            action = TradeViewAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("All Time").clicked() {
            let from = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap_or(today);
            state.set_dates(from, today);
            action = TradeViewAction::ChangeDateRange { from, to: today };
        }
        ui.separator();
        let mut c_from = state.from_date;
        let mut c_to = state.to_date;
        if crate::theme::mandi_cycle_buttons(ui, today, &mut c_from, &mut c_to) {
            state.set_dates(c_from, c_to);
            action = TradeViewAction::ChangeDateRange { from: c_from, to: c_to };
        }
        ui.separator();
        let mut from = state.from_date;
        let mut to = state.to_date;
        if crate::theme::date_range_selectors(ui, ("trade_range", state.section as u8), &mut from, &mut to)
        {
            state.set_dates(from, to);
            action = TradeViewAction::ChangeDateRange { from, to };
        }
    });

    ui.add_space(10.0);

    // KPI Cards
    let mut posted_count = 0usize;
    let mut gross_total = Decimal::ZERO;
    let mut net_total = Decimal::ZERO;
    let mut total_pkgs = 0i64;
    for t in &section_trades {
        if t.status == TradeStatus::Voided {
            continue;
        }
        posted_count += 1;
        gross_total += t.gross_amount;
        let totals = t.totals();
        net_total += match state.section {
            TradeSection::Purchase => totals.seller_net,
            TradeSection::Sale => totals.buyer_net,
        };
        total_pkgs += t.lines.iter().map(|l| l.bags_or_crates as i64).sum::<i64>();
    }
    let accent_color = match state.section {
        TradeSection::Purchase => p.outflow,
        TradeSection::Sale => p.inflow,
    };

    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            &format!("{} Bills", state.section.title()),
            &posted_count.to_string(),
            &format!("{} incl. voided", section_trades.len()),
            p.text_primary,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Gross Value",
            &format_inr(gross_total),
            "Before charges / commission",
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[2],
            match state.section {
                TradeSection::Purchase => "Net Payable",
                TradeSection::Sale => "Net Receivable",
            },
            &format_inr(net_total),
            "Posted total incl. charges",
            accent_color,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Total Packages",
            &total_pkgs.to_string(),
            "Boxes / crates / bags",
            p.text_primary,
            p,
        );
    });

    ui.add_space(10.0);

    // Entry Card
    if can_write && state.entry_open {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let single_lbl = match state.section {
                        TradeSection::Purchase => "Single Purchase",
                        TradeSection::Sale => "Single Sale",
                    };
                    let bulk_lbl = match state.section {
                        TradeSection::Purchase => "Bulk Purchase (Multi-Vendor / Fruit)",
                        TradeSection::Sale => "Bulk Sale (Multi-Customer / Fruit)",
                    };
                    ui.selectable_value(&mut state.entry_mode, EntryMode::Single, single_lbl);
                    ui.selectable_value(&mut state.entry_mode, EntryMode::Bulk, bulk_lbl);
                    ui.selectable_value(
                        &mut state.entry_mode,
                        EntryMode::Commission,
                        "Commission Bill",
                    );

                    ui.separator();
                    ui.label(RichText::new("Date:").size(11.5).color(p.text_muted));
                    crate::theme::date_input_with_picker(
                        ui,
                        ("trade_entry_date", state.section as u8),
                        &mut state.entry_date_text,
                        96.0,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let shortcut = match state.section {
                            TradeSection::Purchase => "F3 Purchase  •  Ctrl+S Save",
                            TradeSection::Sale => "F4 Sale  •  Ctrl+S Save",
                        };
                        ui.label(
                            RichText::new(shortcut)
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);

                match state.entry_mode {
                    EntryMode::Single | EntryMode::Commission => {
                        if let Some(act) = show_single_form(
                            ui,
                            firm,
                            parties,
                            party_summaries,
                            commodities,
                            inventory_lots,
                            last_party_rates,
                            state,
                            operator_name,
                            workstation,
                            p,
                        ) {
                            action = act;
                        }
                    }
                    EntryMode::Bulk => {
                        if let Some(reqs) = show_bulk_form(
                            ui,
                            parties,
                            commodities,
                            inventory_lots,
                            last_party_rates,
                            state,
                            operator_name,
                            workstation,
                            p,
                        ) {
                            action = TradeViewAction::PostBulkTrades(reqs);
                        }
                    }
                }

                if let Some(ref err) = state.form_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
            });

        ui.add_space(10.0);
    }

    // Filter bar for previous bills
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Previous {} Bills", state.section.title()))
                .size(14.5)
                .strong(),
        );
        ui.add_space(12.0);
        crate::theme::search_input(
            ui,
            &mut state.search,
            240.0,
            "Search bill #, party, fruit, notes...",
        );
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(6.0);

    // Previous trades table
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
                            "No {} bills recorded in this date range.",
                            state.section.title().to_lowercase()
                        ))
                        .color(p.text_muted),
                    );
                });
                ui.add_space(24.0);
                return;
            }

            egui::ScrollArea::horizontal()
                .id_salt(("trades_hscroll", state.section as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
            TableBuilder::new(ui)
                .id_salt(("trades_table", state.section as u8))
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(84.0).at_least(76.0)) // Date
                .column(Column::initial(82.0).at_least(72.0)) // Bill #
                .column(Column::initial(84.0).at_least(68.0)) // Type
                .column(Column::initial(155.0).at_least(115.0)) // Party
                .column(Column::remainder().at_least(150.0)) // Fruits & Notes
                .column(Column::initial(104.0).at_least(86.0)) // Net Amount
                .column(Column::initial(268.0).at_least(240.0)) // Actions
                .header(24.0, |mut header| {
                    for lbl in [
                        "Date",
                        "Bill No.",
                        "Type",
                        match state.section {
                            TradeSection::Purchase => "Vendor / Pair",
                            TradeSection::Sale => "Customer / Pair",
                        },
                        "Items / Notes",
                        "Net (₹)",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(lbl).strong().size(11.5));
                        });
                    }
                })
                .body(|mut body| {
                    for t in rows {
                        let voided = t.status == TradeStatus::Voided;
                        let totals = t.totals();
                        let net = match state.section {
                            TradeSection::Purchase => totals.seller_net,
                            TradeSection::Sale => totals.buyer_net,
                        };
                        body.row(30.0, |mut r| {
                            r.col(|ui| {
                                let rt = RichText::new(t.trade_date.format("%d-%m-%Y").to_string())
                                    .size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                let rt = RichText::new(t.display_number()).monospace().size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(t.trade_mode.short_label())
                                        .size(11.5)
                                        .color(if voided { p.text_muted } else { p.accent }),
                                );
                            });
                            r.col(|ui| {
                                let party_txt = match t.trade_mode {
                                    TradeMode::CommissionAgency => format!(
                                        "{} -> {}",
                                        t.seller_name.as_deref().unwrap_or("-"),
                                        t.buyer_name.as_deref().unwrap_or("-")
                                    ),
                                    TradeMode::DirectPurchase => {
                                        t.seller_name.as_deref().unwrap_or("-").to_string()
                                    }
                                    TradeMode::DirectSale => {
                                        t.buyer_name.as_deref().unwrap_or("-").to_string()
                                    }
                                };
                                ui.label(
                                    RichText::new(party_txt)
                                        .size(11.5)
                                        .color(if voided { p.text_muted } else { p.text_primary }),
                                );
                            });
                            r.col(|ui| {
                                let mut summary = t
                                    .lines
                                    .iter()
                                    .map(|l| format!("{} ({})", l.commodity_name, l.bags_or_crates))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                if let Some(ref nt) =
                                    t.notes.as_deref().filter(|s| !s.trim().is_empty())
                                {
                                    summary.push_str(&format!("  |  {nt}"));
                                }
                                if voided {
                                    summary = format!("[VOIDED] {summary}");
                                }
                                ui.label(RichText::new(summary).size(11.5).color(p.text_muted));
                            });
                            r.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let rt = RichText::new(format_inr_plain(net))
                                            .monospace()
                                            .strong()
                                            .color(if voided {
                                                p.text_muted
                                            } else {
                                                accent_color
                                            });
                                        ui.label(if voided { rt.strikethrough() } else { rt });
                                    },
                                );
                            });
                            r.col(|ui| {
                                ui.horizontal(|ui| {
                                    if ui.small_button("Slip").clicked() {
                                        state.preview_trade = Some(t.clone());
                                    }
                                    if ui
                                        .small_button("Save")
                                        .on_hover_text("Save PDF")
                                        .clicked()
                                    {
                                        action = TradeViewAction::SaveTradePdf(t.clone());
                                    }
                                    if ui
                                        .small_button("Print")
                                        .on_hover_text("Print half-A4 (A5) across pages")
                                        .clicked()
                                    {
                                        action = TradeViewAction::PrintTradePdf(t.clone());
                                    }
                                    if ui
                                        .small_button(RichText::new("WA").color(p.inflow))
                                        .on_hover_text("Save PDF & send invoice on WhatsApp")
                                        .clicked()
                                    {
                                        action = TradeViewAction::ShareWhatsApp(t.clone());
                                    }
                                    if can_write
                                        && ui
                                            .small_button("Repeat")
                                            .on_hover_text("Copy into a new bill with today's date")
                                            .clicked()
                                    {
                                        state.prefill_from_trade(t, today);
                                    }
                                    if can_write && !voided && ui.small_button("Void").clicked() {
                                        state.void_target = Some(t.clone());
                                        state.void_reason.clear();
                                    }
                                    if can_delete
                                        && ui
                                            .small_button(RichText::new("Del").color(p.outflow))
                                            .on_hover_text("Permanently delete this bill (admin only)")
                                            .clicked()
                                    {
                                        state.delete_target = Some(t.clone());
                                    }
                                });
                            });
                        });
                    }
                });
                });
        });

    // Thermal Slip Modal
    if let Some(target) = state.preview_trade.clone() {
        let mut open = true;
        egui::Window::new(format!("Thermal Slip — {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(440.0)
            .show(ui.ctx(), |ui| {
                let text = render_trade_text(firm, &target, thermal_width);
                egui::ScrollArea::vertical()
                    .max_height(420.0)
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
                        action = TradeViewAction::SaveThermalEscpos(target.clone());
                    }
                    if ui.button("Save").on_hover_text("Save PDF").clicked() {
                        action = TradeViewAction::SaveTradePdf(target.clone());
                    }
                    if ui
                        .button("Print")
                        .on_hover_text("Print half-A4 (A5) across pages")
                        .clicked()
                    {
                        action = TradeViewAction::PrintTradePdf(target.clone());
                    }
                    if ui
                        .add(crate::theme::filled_button("WhatsApp", p.inflow))
                        .on_hover_text("Save PDF & send invoice on WhatsApp")
                        .clicked()
                    {
                        action = TradeViewAction::ShareWhatsApp(target.clone());
                    }
                    if ui.button("Close").clicked() {
                        state.preview_trade = None;
                    }
                });
            });
        if !open {
            state.preview_trade = None;
        }
    }

    // Void Modal
    if let Some(target) = state.void_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Void {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "Voiding {} reverses its linked ledger journal.",
                    target.display_number()
                ));
                ui.add_space(6.0);
                ui.label("Reason *");
                ui.add(
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .desired_width(300.0)
                        .hint_text("e.g. Cancelled deal or wrong rate"),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Confirm Void", p.outflow))
                        .clicked()
                    {
                        let reason = state.void_reason.trim();
                        if !reason.is_empty() {
                            action = TradeViewAction::VoidTrade {
                                trade_id: target.id,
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
                        format_inr(target.net_amount)
                    ))
                    .strong()
                    .color(p.outflow),
                );
                ui.add_space(4.0);
                ui.label("This removes the bill, its item lines, charges, and linked ledger journal. This cannot be undone.");
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Delete Permanently", p.outflow))
                        .clicked()
                    {
                        action = TradeViewAction::DeleteTrade(target.id);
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

#[allow(clippy::too_many_arguments)]
fn show_single_form(
    ui: &mut egui::Ui,
    firm: &Firm,
    parties: &[Party],
    party_summaries: &[counts_core::PartyBalanceSummary],
    commodities: &[counts_core::Commodity],
    inventory_lots: &[counts_core::InventoryLot],
    last_party_rates: &BTreeMap<(Uuid, bool, String), LastFruitRate>,
    state: &mut TradeSectionState,
    operator_name: &str,
    workstation: &str,
    p: Palette,
) -> Option<TradeViewAction> {
    let trade_mode = match (state.section, state.entry_mode) {
        (_, EntryMode::Commission) => TradeMode::CommissionAgency,
        (TradeSection::Purchase, _) => TradeMode::DirectPurchase,
        (TradeSection::Sale, _) => TradeMode::DirectSale,
    };

    // Party selectors
    ui.horizontal_wrapped(|ui| {
        if matches!(trade_mode, TradeMode::DirectPurchase | TradeMode::CommissionAgency) {
            ui.label(RichText::new("Vendor / Seller *").size(12.0));
            crate::widgets::searchable_party_picker(
                ui,
                &format!("single_seller_{}", state.section as u8),
                &mut state.seller_party_id,
                parties,
                false,
                "Select vendor...",
                230.0,
                p,
            );
        }
        if matches!(trade_mode, TradeMode::DirectSale | TradeMode::CommissionAgency) {
            ui.add_space(8.0);
            ui.label(RichText::new("Customer / Buyer *").size(12.0));
            crate::widgets::searchable_party_picker(
                ui,
                &format!("single_buyer_{}", state.section as u8),
                &mut state.buyer_party_id,
                parties,
                false,
                "Select customer...",
                230.0,
                p,
            );
        }
    });

    if matches!(trade_mode, TradeMode::DirectSale | TradeMode::CommissionAgency)
        && let Some(buyer_id) = state.buyer_party_id
        && let Some(ps) = party_summaries.iter().find(|s| s.party.id == buyer_id)
    {
        match ps.credit_limit_status() {
            counts_core::CreditLimitStatus::OverLimit { used, limit, excess } => {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(p.warning_bg)
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Credit Limit Reminder: {} owes {} against limit {} (OVER by {})",
                                ps.party.name,
                                format_inr(used),
                                format_inr(limit),
                                format_inr(excess)
                            ))
                            .color(p.outflow)
                            .strong()
                            .size(11.5),
                        );
                    });
            }
            counts_core::CreditLimitStatus::NearLimit { used, limit, pct } => {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(p.warning_bg)
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Credit Limit Reminder: {} is at {pct}% of limit ({} / {})",
                                ps.party.name,
                                format_inr(used),
                                format_inr(limit)
                            ))
                            .color(p.warning_fg)
                            .strong()
                            .size(11.5),
                        );
                    });
            }
            counts_core::CreditLimitStatus::Ok => {}
        }
    }

    ui.add_space(8.0);

    // Quick fruit preset chips from managed Fruits catalog
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Quick fruit:").size(11.0).color(p.text_muted));
        let active_fruits: Vec<&counts_core::Commodity> =
            commodities.iter().filter(|c| c.is_active).collect();
        if active_fruits.is_empty() {
            ui.label(
                RichText::new("No fruits configured yet (add under Parties & Fruits)")
                    .size(11.0)
                    .color(p.text_muted),
            );
        }
        for fruit in active_fruits {
            if ui.small_button(&fruit.name).clicked() {
                let rate_prefill = if fruit.default_rate > Decimal::ZERO {
                    format!("{:.2}", fruit.default_rate)
                } else {
                    String::new()
                };
                if let Some(last) = state.lines.last_mut()
                    && last.commodity.trim().is_empty()
                {
                    last.commodity = fruit.name.clone();
                    if last.rate.trim().is_empty() && !rate_prefill.is_empty() {
                        last.rate = rate_prefill;
                    }
                } else {
                    state.lines.push(DraftLine {
                        commodity: fruit.name.clone(),
                        rate: rate_prefill,
                        ..Default::default()
                    });
                }
            }
        }
    });

    ui.add_space(6.0);

    // Fruit line items grid
    let mut remove_line = None;
    egui::Grid::new(("single_trade_lines", state.section as u8))
        .num_columns(9)
        .spacing([6.0, 5.0])
        .show(ui, |ui| {
            for h in [
                "Fruit / Commodity *",
                "Lot",
                "Qty",
                "Gross (kg)",
                "Tare (kg)",
                "Net (kg)",
                "Rate (₹)",
                "Amount (₹)",
                "",
            ] {
                ui.label(RichText::new(h).size(11.0).strong().color(p.text_muted));
            }
            ui.end_row();

            let line_count = state.lines.len();
            for (idx, line) in state.lines.iter_mut().enumerate() {
                let computed = line.to_trade_line();
                if trade_mode == TradeMode::DirectSale {
                    crate::widgets::inventory_fruit_picker(
                        ui,
                        &format!("single_inv_fruit_{}_{idx}", state.section as u8),
                        &mut line.commodity,
                        &mut line.lot_no,
                        inventory_lots,
                        170.0,
                        p,
                    );
                } else {
                    crate::widgets::searchable_fruit_picker(
                        ui,
                        &format!("single_fruit_{}_{idx}", state.section as u8),
                        &mut line.commodity,
                        Some(&mut line.rate),
                        commodities,
                        170.0,
                        p,
                    );
                }
                ui.add(
                    egui::TextEdit::singleline(&mut line.lot_no)
                        .desired_width(64.0)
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
                        .desired_width(64.0)
                        .hint_text("0"),
                );
                ui.label(
                    RichText::new(format!("{}", computed.net_weight.normalize()))
                        .monospace()
                        .size(11.5)
                        .color(p.text_muted),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut line.rate)
                            .desired_width(76.0)
                            .hint_text("0.00"),
                    );
                    let rate_party = match trade_mode {
                        TradeMode::DirectPurchase => state.seller_party_id.map(|id| (id, false)),
                        TradeMode::DirectSale | TradeMode::CommissionAgency => {
                            state.buyer_party_id.map(|id| (id, true))
                        }
                    };
                    if let Some((pid, is_cust)) = rate_party
                        && !line.commodity.trim().is_empty()
                        && let Some(last) = last_party_rates.get(&(
                            pid,
                            is_cust,
                            line.commodity.trim().to_lowercase(),
                        ))
                    {
                        let role_lbl = if is_cust { "to customer" } else { "from vendor" };
                        if ui
                            .small_button(
                                RichText::new(format!("Last: ₹{}", format_inr_plain(last.rate)))
                                    .size(10.5)
                                    .color(p.accent),
                            )
                            .on_hover_text(format!(
                                "Last rate {role_lbl} on {} (click to apply)",
                                last.date.format("%d-%m-%Y")
                            ))
                            .clicked()
                        {
                            line.rate = format!("{:.2}", last.rate);
                        }
                    }
                    if trade_mode == TradeMode::DirectSale
                        && let Some(lot) =
                            matching_inventory_lot(inventory_lots, &line.commodity, &line.lot_no)
                        && computed.rate > Decimal::ZERO
                        && computed.rate < lot.purchase_rate
                    {
                        ui.label(
                            RichText::new(format!("⚠ < ₹{}", format_inr_plain(lot.purchase_rate)))
                                .size(10.5)
                                .strong()
                                .color(p.outflow),
                        )
                        .on_hover_text(format!(
                            "Below purchase price ₹{} from {}",
                            format_inr_plain(lot.purchase_rate),
                            lot.supplier_name
                        ));
                    }
                });
                ui.label(
                    RichText::new(format_inr_plain(computed.amount))
                        .monospace()
                        .strong()
                        .size(11.5),
                );
                if line_count > 1 && ui.small_button("X").clicked() {
                    remove_line = Some(idx);
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove_line {
        state.lines.remove(i);
    }

    ui.horizontal(|ui| {
        if ui.small_button("+ Add Fruit Line").clicked() {
            state.lines.push(DraftLine::default());
        }
        if ui.small_button("+ Add Charge").clicked() {
            let side = match trade_mode {
                TradeMode::DirectPurchase | TradeMode::CommissionAgency => {
                    ChargeSide::DeductFromSeller
                }
                TradeMode::DirectSale => ChargeSide::AddToBuyer,
            };
            state.charges.push(DraftCharge {
                label: "Loading Charges".into(),
                side,
                amount: "0".into(),
            });
        }
        let gross: Decimal = state.lines.iter().map(|l| l.to_trade_line().amount).sum();
        if trade_mode == TradeMode::CommissionAgency
            && ui.small_button("Auto Commission & Tax").clicked()
            && gross > Decimal::ZERO
        {
            state.charges.clear();
            if firm.default_arhat_pct > Decimal::ZERO {
                let amt = (gross * firm.default_arhat_pct / Decimal::from(100)).round_dp(2);
                state.charges.push(DraftCharge {
                    label: format!("Commission ({}%)", firm.default_arhat_pct.normalize()),
                    side: ChargeSide::DeductFromSeller,
                    amount: format!("{amt:.2}"),
                });
            }
            if firm.default_mandi_tax_pct > Decimal::ZERO {
                let amt = (gross * firm.default_mandi_tax_pct / Decimal::from(100)).round_dp(2);
                state.charges.push(DraftCharge {
                    label: format!("Market Fee ({}%)", firm.default_mandi_tax_pct.normalize()),
                    side: ChargeSide::AddToBuyer,
                    amount: format!("{amt:.2}"),
                });
            }
        }
    });

    // Optional charges list
    let mut remove_charge = None;
    for (idx, ch) in state.charges.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut ch.label).desired_width(170.0));
            egui::ComboBox::from_id_salt(("charge_side", state.section as u8, idx))
                .width(150.0)
                .selected_text(charge_side_label(ch.side))
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut ch.side,
                        ChargeSide::DeductFromSeller,
                        charge_side_label(ChargeSide::DeductFromSeller),
                    );
                    ui.selectable_value(
                        &mut ch.side,
                        ChargeSide::AddToBuyer,
                        charge_side_label(ChargeSide::AddToBuyer),
                    );
                });
            ui.add(egui::TextEdit::singleline(&mut ch.amount).desired_width(90.0));
            if ui.small_button("X").clicked() {
                remove_charge = Some(idx);
            }
        });
    }
    if let Some(i) = remove_charge {
        state.charges.remove(i);
    }

    ui.add_space(6.0);

    let computed_lines: Vec<TradeLine> = state.lines.iter().map(DraftLine::to_trade_line).collect();
    let computed_charges: Vec<TradeCharge> = state
        .charges
        .iter()
        .filter_map(|c| {
            let amt = parse_amount(&c.amount).ok().unwrap_or(Decimal::ZERO);
            if amt > Decimal::ZERO && !c.label.trim().is_empty() {
                Some(TradeCharge {
                    label: c.label.trim().to_string(),
                    side: c.side,
                    amount: amt,
                })
            } else {
                None
            }
        })
        .collect();
    let totals = compute_trade_totals(trade_mode, &computed_lines, &computed_charges);
    let mut posted: Option<TradeViewAction> = None;
    let ctrl_s = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Notes:").size(11.5).color(p.text_muted));
        ui.add(
            egui::TextEdit::singleline(&mut state.notes)
                .desired_width(240.0)
                .hint_text("Optional bill notes / vehicle no."),
        );
        ui.separator();
        ui.label(
            RichText::new(format!("Gross: {}", format_inr(totals.gross_amount)))
                .monospace()
                .size(12.0),
        );
        let net_txt = match trade_mode {
            TradeMode::DirectPurchase => {
                format!("Vendor Net: {}", format_inr(totals.seller_net))
            }
            TradeMode::DirectSale => {
                format!("Customer Net: {}", format_inr(totals.buyer_net))
            }
            TradeMode::CommissionAgency => format!(
                "Seller: {}  |  Buyer: {}",
                format_inr(totals.seller_net),
                format_inr(totals.buyer_net)
            ),
        };
        ui.label(RichText::new(net_txt).monospace().strong().color(p.accent));

        let post_lbl = match trade_mode {
            TradeMode::DirectPurchase => "Post Purchase",
            TradeMode::DirectSale => "Post Sale",
            TradeMode::CommissionAgency => "Post Commission Bill",
        };
        let submit_kind = if ui
            .add(
                crate::theme::primary_button(post_lbl, p)
                    .min_size(egui::vec2(120.0, 28.0)),
            )
            .clicked()
            || ctrl_s
        {
            Some(0u8)
        } else if ui
            .button("Save & Print")
            .on_hover_text("Post bill and immediately print half-A4 slip")
            .clicked()
        {
            Some(1u8)
        } else if ui
            .button(RichText::new("Save & WA").color(p.inflow))
            .on_hover_text("Post bill, save invoice PDF, and open WhatsApp")
            .clicked()
        {
            Some(2u8)
        } else {
            None
        };

        if let Some(kind) = submit_kind {
            match validate_single_trade(
                trade_mode,
                state,
                parties,
                computed_lines,
                computed_charges,
                operator_name,
                workstation,
            ) {
                Ok(req) => {
                    state.form_error = None;
                    posted = Some(match kind {
                        1 => TradeViewAction::PostTradeAndPrint(req),
                        2 => TradeViewAction::PostTradeAndWhatsApp(req),
                        _ => TradeViewAction::PostTrade(req),
                    });
                }
                Err(err) => state.form_error = Some(err),
            }
        }
        if ui.button("Clear").clicked() {
            state.clear_single();
        }
    });

    posted
}

#[allow(clippy::too_many_arguments)]
fn show_bulk_form(
    ui: &mut egui::Ui,
    parties: &[Party],
    commodities: &[counts_core::Commodity],
    inventory_lots: &[counts_core::InventoryLot],
    last_party_rates: &BTreeMap<(Uuid, bool, String), LastFruitRate>,
    state: &mut TradeSectionState,
    operator_name: &str,
    workstation: &str,
    p: Palette,
) -> Option<Vec<NewTradeRequest>> {
    let party_col = state.section.party_label();
    ui.label(
        RichText::new(format!(
            "Add multiple fruits and {party_col}s in one grid. Rows for the same {party_col} are grouped into one balanced bill automatically."
        ))
        .size(11.5)
        .color(p.text_muted),
    );
    ui.add_space(6.0);

    let mut remove_idx = None;
    let mut dup_idx = None;
    let mut grand_total = Decimal::ZERO;
    let mut active_rows = 0usize;
    let mut below_cost_count = 0usize;

    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new(("bulk_trade_grid", state.section as u8))
            .num_columns(11)
            .spacing([5.0, 5.0])
            .show(ui, |ui| {
                for h in [
                    "#",
                    party_col,
                    "Fruit / Commodity *",
                    "Lot",
                    "Qty",
                    "Gross (kg)",
                    "Tare (kg)",
                    "Net",
                    "Rate (₹)",
                    "Amount (₹)",
                    "",
                ] {
                    ui.label(RichText::new(h).size(11.0).strong().color(p.text_muted));
                }
                ui.end_row();

                let row_count = state.bulk_rows.len();
                for (idx, row) in state.bulk_rows.iter_mut().enumerate() {
                    let computed = row.to_trade_line();
                    if !row.is_empty() {
                        active_rows += 1;
                        grand_total += computed.amount;
                    }
                    ui.label(RichText::new(format!("{}", idx + 1)).size(11.0).color(p.text_muted));

                    crate::widgets::searchable_party_picker(
                        ui,
                        &format!("bulk_party_{}_{idx}", state.section as u8),
                        &mut row.party_id,
                        parties,
                        false,
                        "Select...",
                        160.0,
                        p,
                    );

                    if state.section == TradeSection::Sale {
                        crate::widgets::inventory_fruit_picker(
                            ui,
                            &format!("bulk_inv_fruit_{}_{idx}", state.section as u8),
                            &mut row.commodity,
                            &mut row.lot_no,
                            inventory_lots,
                            155.0,
                            p,
                        );
                    } else {
                        crate::widgets::searchable_fruit_picker(
                            ui,
                            &format!("bulk_fruit_{}_{idx}", state.section as u8),
                            &mut row.commodity,
                            Some(&mut row.rate),
                            commodities,
                            155.0,
                            p,
                        );
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut row.lot_no)
                            .desired_width(52.0)
                            .hint_text("Lot"),
                    );
                    ui.add(egui::TextEdit::singleline(&mut row.bags).desired_width(42.0));
                    ui.add(egui::TextEdit::singleline(&mut row.gross_wt).desired_width(60.0));
                    ui.add(egui::TextEdit::singleline(&mut row.tare_wt).desired_width(54.0));
                    ui.label(
                        RichText::new(format!("{}", computed.net_weight.normalize()))
                            .monospace()
                            .size(11.0)
                            .color(p.text_muted),
                    );
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut row.rate).desired_width(64.0));
                        let is_cust = state.section == TradeSection::Sale;
                        if let Some(pid) = row.party_id
                            && !row.commodity.trim().is_empty()
                            && let Some(last) = last_party_rates.get(&(
                                pid,
                                is_cust,
                                row.commodity.trim().to_lowercase(),
                            ))
                        {
                            let role_lbl = if is_cust { "to customer" } else { "from vendor" };
                            if ui
                                .small_button(
                                    RichText::new(format!("Last: ₹{}", format_inr_plain(last.rate)))
                                        .size(10.0)
                                        .color(p.accent),
                                )
                                .on_hover_text(format!(
                                    "Last rate {role_lbl} on {} (click to apply)",
                                    last.date.format("%d-%m-%Y")
                                ))
                                .clicked()
                            {
                                row.rate = format!("{:.2}", last.rate);
                            }
                        }
                        if state.section == TradeSection::Sale
                            && let Some(lot) = matching_inventory_lot(
                                inventory_lots,
                                &row.commodity,
                                &row.lot_no,
                            )
                            && computed.rate > Decimal::ZERO
                            && computed.rate < lot.purchase_rate
                        {
                            below_cost_count += 1;
                            ui.label(
                                RichText::new(format!(
                                    "⚠ < ₹{}",
                                    format_inr_plain(lot.purchase_rate)
                                ))
                                .size(10.5)
                                .strong()
                                .color(p.outflow),
                            )
                            .on_hover_text(format!(
                                "Below purchase price ₹{} from {}",
                                format_inr_plain(lot.purchase_rate),
                                lot.supplier_name
                            ));
                        }
                    });
                    ui.label(
                        RichText::new(format_inr_plain(computed.amount))
                            .monospace()
                            .strong()
                            .size(11.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.small_button("Dup").clicked() {
                            dup_idx = Some(idx);
                        }
                        if row_count > 1 && ui.small_button("X").clicked() {
                            remove_idx = Some(idx);
                        }
                    });
                    ui.end_row();
                }
            });
    });

    if below_cost_count > 0 {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.warning_bg)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Warning: {below_cost_count} row(s) are priced lower than their purchase rate."
                    ))
                    .size(12.0)
                    .strong()
                    .color(p.warning_fg),
                );
            });
    }

    if let Some(i) = dup_idx {
        let cloned = state.bulk_rows[i].clone();
        state.bulk_rows.insert(i + 1, cloned);
    } else if let Some(i) = remove_idx {
        state.bulk_rows.remove(i);
    }

    let mut posted: Option<Vec<NewTradeRequest>> = None;
    let ctrl_s = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.small_button("+ Add Row").clicked() {
            state.bulk_rows.push(BulkDraftRow::default());
        }
        if ui.small_button("+ 5 Rows").clicked() {
            for _ in 0..5 {
                state.bulk_rows.push(BulkDraftRow::default());
            }
        }
        ui.separator();
        ui.label(RichText::new("Batch Notes:").size(11.5).color(p.text_muted));
        ui.add(
            egui::TextEdit::singleline(&mut state.bulk_notes)
                .desired_width(220.0)
                .hint_text("Applied to posted bills"),
        );
        ui.separator();
        ui.label(
            RichText::new(format!(
                "{active_rows} row(s)  •  Total: {}",
                format_inr(grand_total)
            ))
            .monospace()
            .strong()
            .color(p.accent),
        );

        let btn_lbl = match state.section {
            TradeSection::Purchase => "Post Bulk Purchases",
            TradeSection::Sale => "Post Bulk Sales",
        };
        if ui
            .add(
                crate::theme::primary_button(btn_lbl, p)
                    .min_size(egui::vec2(145.0, 28.0)),
            )
            .clicked()
            || ctrl_s
        {
            match build_bulk_requests(state, parties, operator_name, workstation) {
                Ok(reqs) => {
                    state.form_error = None;
                    posted = Some(reqs);
                }
                Err(err) => state.form_error = Some(err),
            }
        }
        if ui.button("Clear Grid").clicked() {
            state.clear_bulk();
        }
    });

    posted
}

fn validate_single_trade(
    trade_mode: TradeMode,
    state: &TradeSectionState,
    parties: &[Party],
    lines: Vec<TradeLine>,
    charges: Vec<TradeCharge>,
    operator_name: &str,
    workstation: &str,
) -> Result<NewTradeRequest, String> {
    let trade_date = NaiveDate::parse_from_str(state.entry_date_text.trim(), "%Y-%m-%d")
        .map_err(|_| "Enter a valid date in YYYY-MM-DD format.".to_string())?;

    let valid_lines: Vec<TradeLine> = lines
        .into_iter()
        .filter(|l| !l.commodity_name.trim().is_empty() && l.amount > Decimal::ZERO)
        .collect();
    if valid_lines.is_empty() {
        return Err("Add at least one fruit line with commodity name, weight/qty, and rate.".into());
    }

    let seller_name = state
        .seller_party_id
        .and_then(|id| parties.iter().find(|pt| pt.id == id))
        .map(|pt| pt.name.clone());
    let buyer_name = state
        .buyer_party_id
        .and_then(|id| parties.iter().find(|pt| pt.id == id))
        .map(|pt| pt.name.clone());

    match trade_mode {
        TradeMode::DirectPurchase => {
            if state.seller_party_id.is_none() {
                return Err("Select a Vendor for Direct Purchase.".into());
            }
        }
        TradeMode::DirectSale => {
            if state.buyer_party_id.is_none() {
                return Err("Select a Customer for Direct Sale.".into());
            }
        }
        TradeMode::CommissionAgency => {
            if state.seller_party_id.is_none() || state.buyer_party_id.is_none() {
                return Err("Select both Vendor and Customer for a Commission Bill.".into());
            }
        }
    }

    let notes = {
        let t = state.notes.trim();
        if t.is_empty() { None } else { Some(t.to_string()) }
    };

    Ok(NewTradeRequest {
        trade_date,
        trade_mode,
        seller_party_id: if trade_mode == TradeMode::DirectSale {
            None
        } else {
            state.seller_party_id
        },
        seller_name: if trade_mode == TradeMode::DirectSale {
            None
        } else {
            seller_name
        },
        buyer_party_id: if trade_mode == TradeMode::DirectPurchase {
            None
        } else {
            state.buyer_party_id
        },
        buyer_name: if trade_mode == TradeMode::DirectPurchase {
            None
        } else {
            buyer_name
        },
        lines: valid_lines,
        charges,
        notes,
        created_by: operator_name.to_string(),
        workstation: Some(workstation.to_string()),
    })
}

fn build_bulk_requests(
    state: &TradeSectionState,
    parties: &[Party],
    operator_name: &str,
    workstation: &str,
) -> Result<Vec<NewTradeRequest>, String> {
    let trade_date = NaiveDate::parse_from_str(state.entry_date_text.trim(), "%Y-%m-%d")
        .map_err(|_| "Enter a valid date in YYYY-MM-DD format.".to_string())?;

    // Group non-empty rows by party_id while preserving insertion order.
    let mut order: Vec<Uuid> = Vec::new();
    let mut grouped: std::collections::HashMap<Uuid, Vec<(TradeLine, String)>> =
        std::collections::HashMap::new();

    for (idx, row) in state.bulk_rows.iter().enumerate() {
        if row.is_empty() {
            continue;
        }
        let party_id = row.party_id.ok_or_else(|| {
            format!(
                "Row {}: select a {}.",
                idx + 1,
                state.section.party_label()
            )
        })?;
        let line = row.to_trade_line();
        if line.commodity_name.trim().is_empty() {
            return Err(format!("Row {}: enter a fruit / commodity name.", idx + 1));
        }
        if line.amount <= Decimal::ZERO {
            return Err(format!(
                "Row {}: amount must be greater than zero (check qty/weight and rate).",
                idx + 1
            ));
        }
        if !grouped.contains_key(&party_id) {
            order.push(party_id);
        }
        grouped
            .entry(party_id)
            .or_default()
            .push((line, row.notes.trim().to_string()));
    }

    if order.is_empty() {
        return Err("Enter at least one valid row in the bulk grid.".into());
    }

    let trade_mode = match state.section {
        TradeSection::Purchase => TradeMode::DirectPurchase,
        TradeSection::Sale => TradeMode::DirectSale,
    };

    let mut reqs = Vec::with_capacity(order.len());
    for party_id in order {
        let party_name = parties
            .iter()
            .find(|pt| pt.id == party_id)
            .map(|pt| pt.name.clone());
        let items = grouped.remove(&party_id).unwrap_or_default();
        let mut lines = Vec::with_capacity(items.len());
        let mut notes_parts = Vec::new();
        if !state.bulk_notes.trim().is_empty() {
            notes_parts.push(state.bulk_notes.trim().to_string());
        }
        for (line, row_note) in items {
            if !row_note.is_empty() && !notes_parts.contains(&row_note) {
                notes_parts.push(row_note);
            }
            lines.push(line);
        }
        let notes = if notes_parts.is_empty() {
            None
        } else {
            Some(notes_parts.join(" | "))
        };
        reqs.push(NewTradeRequest {
            trade_date,
            trade_mode,
            seller_party_id: if trade_mode == TradeMode::DirectPurchase {
                Some(party_id)
            } else {
                None
            },
            seller_name: if trade_mode == TradeMode::DirectPurchase {
                party_name.clone()
            } else {
                None
            },
            buyer_party_id: if trade_mode == TradeMode::DirectSale {
                Some(party_id)
            } else {
                None
            },
            buyer_name: if trade_mode == TradeMode::DirectSale {
                party_name
            } else {
                None
            },
            lines,
            charges: Vec::new(),
            notes,
            created_by: operator_name.to_string(),
            workstation: Some(workstation.to_string()),
        });
    }

    Ok(reqs)
}

fn charge_side_label(side: ChargeSide) -> &'static str {
    match side {
        ChargeSide::DeductFromSeller => "Deduct from Vendor",
        ChargeSide::AddToBuyer => "Add to Customer",
        ChargeSide::FirmExpense => "Firm Expense",
    }
}

fn filter_trades<'a>(section_trades: &[&'a Trade], state: &TradeSectionState) -> Vec<&'a Trade> {
    let q = state.search.trim().to_lowercase();
    section_trades
        .iter()
        .copied()
        .filter(|t| state.show_voided || t.status == TradeStatus::Posted)
        .filter(|t| {
            if q.is_empty() {
                return true;
            }
            t.display_number().to_lowercase().contains(&q)
                || t.seller_name
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
                || t.buyer_name
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
                || t.notes
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
                || t.lines
                    .iter()
                    .any(|l| l.commodity_name.to_lowercase().contains(&q))
        })
        .collect()
}

fn matching_inventory_lot<'a>(
    lots: &'a [counts_core::InventoryLot],
    commodity: &str,
    lot_no: &str,
) -> Option<&'a counts_core::InventoryLot> {
    let c = commodity.trim();
    if c.is_empty() {
        return None;
    }
    let l = lot_no.trim();
    if !l.is_empty()
        && let Some(found) = lots.iter().find(|x| {
            x.commodity_name.eq_ignore_ascii_case(c)
                && x.lot_no.as_deref().unwrap_or("").eq_ignore_ascii_case(l)
        })
    {
        return Some(found);
    }
    lots.iter().find(|x| x.commodity_name.eq_ignore_ascii_case(c))
}



