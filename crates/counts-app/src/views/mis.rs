use crate::theme::Palette;
use crate::widgets::kpi_card;
use chrono::{Datelike, Duration, Local, NaiveDate};
use counts_core::{
    CrateMovementStatus, TradeStatus, build_batch_lot_summaries, build_party_fruit_prices,
    format_inr,
};
use counts_db::MisSnapshot;
use eframe::egui::{self, RichText};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MisSubTab {
    FruitStock,
    BatchSummary,
    PriceByCustomer,
    Batches,
    Crates,
    AuditTrail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceSideFilter {
    All,
    Customers,
    Suppliers,
}

pub enum MisAction {
    None,
    Refresh,
    ApplyDateRange { from: NaiveDate, to: NaiveDate },
    SaveBatchesPdf,
    PrintBatchesPdf,
    ExportBatchesCsv,
    ExportFruitStockCsv,
}

pub struct MisState {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub active_sub_tab: MisSubTab,
    pub search: String,
    pub show_voided: bool,
    pub price_side_filter: PriceSideFilter,
}

impl Default for MisState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            from_date: today - Duration::days(30),
            to_date: today,
            active_sub_tab: MisSubTab::Batches,
            search: String::new(),
            show_voided: true,
            price_side_filter: PriceSideFilter::All,
        }
    }
}

pub fn show(
    ui: &mut egui::Ui,
    snapshot: Option<&MisSnapshot>,
    state: &mut MisState,
    p: Palette,
) -> MisAction {
    let mut action = MisAction::None;
    let today = Local::now().date_naive();

    // Header
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("MIS").size(22.0).strong());
            ui.label(
                RichText::new(format!(
                    "Full batch, crate & audit tracking  •  {} to {}",
                    state.from_date.format("%d-%m-%Y"),
                    state.to_date.format("%d-%m-%Y")
                ))
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Print")
                .on_hover_text("Print half-A4 (A5) across pages")
                .clicked()
            {
                action = MisAction::PrintBatchesPdf;
            }
            if ui
                .add(crate::theme::primary_button("Save", p))
                .on_hover_text("Save PDF")
                .clicked()
            {
                action = MisAction::SaveBatchesPdf;
            }
            if ui.button("Export CSV").clicked() {
                action = match state.active_sub_tab {
                    MisSubTab::FruitStock => MisAction::ExportFruitStockCsv,
                    _ => MisAction::ExportBatchesCsv,
                };
            }
            if ui.button("Refresh").clicked() {
                action = MisAction::Refresh;
            }
        });
    });

    ui.add_space(8.0);

    // Date range preset bar
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Range:").size(12.0).color(p.text_muted));
        if ui.small_button("Today").clicked() {
            action = MisAction::ApplyDateRange {
                from: today,
                to: today,
            };
        }
        if ui.small_button("Last 7 Days").clicked() {
            action = MisAction::ApplyDateRange {
                from: today - Duration::days(6),
                to: today,
            };
        }
        if ui.small_button("This Month").clicked() {
            let from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
            action = MisAction::ApplyDateRange { from, to: today };
        }
        if ui.small_button("This FY").clicked() {
            let fy_year = if today.month() >= 4 {
                today.year()
            } else {
                today.year() - 1
            };
            let from = NaiveDate::from_ymd_opt(fy_year, 4, 1).unwrap_or(today);
            action = MisAction::ApplyDateRange { from, to: today };
        }
        if ui.small_button("All Time").clicked() {
            let from = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap_or(today);
            action = MisAction::ApplyDateRange { from, to: today };
        }
        ui.separator();
        let mut from = state.from_date;
        let mut to = state.to_date;
        if crate::theme::mandi_cycle_buttons(ui, today, &mut from, &mut to) {
            action = MisAction::ApplyDateRange { from, to };
        }
        ui.separator();
        if crate::theme::date_range_selectors(ui, "mis_range", &mut from, &mut to) {
            action = MisAction::ApplyDateRange { from, to };
        }
        ui.separator();
        crate::theme::search_input(
            ui,
            &mut state.search,
            220.0,
            "Search bill, lot, fruit, party, actor...",
        );
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(10.0);

    let Some(snap) = snapshot else {
        ui.label(RichText::new("Loading MIS snapshot...").color(p.text_muted));
        return action;
    };

    // KPI strip (2 clean rows of 5 cards)
    let s = &snap.summary;
    ui.columns(5, |cols| {
        kpi_card(
            &mut cols[0],
            "Active Batches",
            &s.total_batches.to_string(),
            &format!("{} pkg / {} kg", s.total_pkgs, s.total_net_weight.normalize()),
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Commission Gross",
            &format_inr(s.commission_gross),
            &format!("Charges: {}", format_inr(s.total_charges_arhat)),
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Direct Sales",
            &format_inr(s.direct_sales),
            &format!("Direct Pur.: {}", format_inr(s.direct_purchases)),
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Receivables / Payables",
            &format!("{} Dr", format_inr(s.total_receivables_dr)),
            &format!("{} Cr", format_inr(s.total_payables_cr)),
            p.udhaar,
            p,
        );
        kpi_card(
            &mut cols[4],
            "Crates Out / Voided",
            &format!("{} pcs", s.pending_crates),
            &format!("{} voided  •  {} audits", s.voided_bills, s.audit_event_count),
            if s.voided_bills > 0 { p.outflow } else { p.text_primary },
            p,
        );
    });

    ui.add_space(12.0);

    let lot_summaries = build_batch_lot_summaries(&snap.batches);
    let party_prices = build_party_fruit_prices(&snap.batches);

    // Sub-tabs
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (
                MisSubTab::FruitStock,
                format!("Live Fruit Stock ({})", snap.fruit_stock.len()),
            ),
            (
                MisSubTab::BatchSummary,
                format!("Batch Summary ({})", lot_summaries.len()),
            ),
            (
                MisSubTab::PriceByCustomer,
                format!("Prices by Customer ({})", party_prices.len()),
            ),
            (
                MisSubTab::Batches,
                format!("All Batches / Lots ({})", snap.batches.len()),
            ),
            (
                MisSubTab::Crates,
                format!("Crates & Boxes Log ({})", snap.crate_movements.len()),
            ),
            (
                MisSubTab::AuditTrail,
                format!("Audit Trail ({})", snap.audit_logs.len()),
            ),
        ] {
            let selected = state.active_sub_tab == tab;
            if crate::theme::sub_tab_button(ui, selected, &label, p).clicked() {
                state.active_sub_tab = tab;
            }
        }
    });
    ui.separator();
    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();

    match state.active_sub_tab {
        MisSubTab::FruitStock => {
            ui.label(
                RichText::new(format!(
                    "Live inventory as of {} (Direct Purchase Inward - Direct Sale Outward; Commission Agency pass-through shown for reference).",
                    snap.to_date.format("%d-%m-%Y")
                ))
                .size(11.5)
                .color(p.text_muted),
            );
            ui.add_space(6.0);
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("mis_fruit_stock_grid")
                        .striped(true)
                        .min_col_width(64.0)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                "Fruit",
                                "Unit",
                                "Bought Pkg",
                                "Bought Wt",
                                "Sold Pkg",
                                "Sold Wt",
                                "Live Bal Pkg",
                                "Live Bal Wt",
                                "Avg Buy",
                                "Avg Sale",
                                "Est. Stock Value",
                                "Patti Vol (Pkg/Wt)",
                            ] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for r in &snap.fruit_stock {
                                if !q.is_empty()
                                    && !r.commodity_name.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let bal_color = if r.balance_pkgs > 0
                                    || r.balance_weight > rust_decimal::Decimal::ZERO
                                {
                                    p.inflow
                                } else if r.balance_pkgs < 0
                                    || r.balance_weight < rust_decimal::Decimal::ZERO
                                {
                                    p.outflow
                                } else {
                                    p.text_muted
                                };
                                ui.label(RichText::new(&r.commodity_name).strong().size(12.0));
                                ui.label(RichText::new(&r.unit).color(p.text_muted).size(11.5));
                                ui.label(RichText::new(r.purchased_pkgs.to_string()).size(12.0));
                                ui.label(
                                    RichText::new(r.purchased_weight.normalize().to_string())
                                        .size(12.0),
                                );
                                ui.label(RichText::new(r.sold_pkgs.to_string()).size(12.0));
                                ui.label(
                                    RichText::new(r.sold_weight.normalize().to_string())
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(r.balance_pkgs.to_string())
                                        .strong()
                                        .color(bal_color)
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(r.balance_weight.normalize().to_string())
                                        .strong()
                                        .color(bal_color)
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.avg_purchase_rate))
                                        .color(p.text_muted)
                                        .size(11.5),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.avg_sale_rate))
                                        .color(p.text_muted)
                                        .size(11.5),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.est_stock_value))
                                        .strong()
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} / {} kg",
                                        r.commission_pkgs,
                                        r.commission_weight.normalize()
                                    ))
                                    .color(p.text_muted)
                                    .size(11.5),
                                );
                                ui.end_row();
                            }
                        });
                });
        }
        MisSubTab::BatchSummary => {
            ui.label(
                RichText::new(
                    "Lot / Batch-wise purchase price, sale price, remaining balance, and margin per unit (posted bills with a Lot No).",
                )
                .size(11.5)
                .color(p.text_muted),
            );
            ui.add_space(6.0);
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("mis_batch_summary_grid")
                        .striped(true)
                        .min_col_width(60.0)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                "Lot",
                                "Fruit",
                                "Supplier(s)",
                                "Customer(s)",
                                "Buy Pkg",
                                "Buy Wt",
                                "Buy Price",
                                "Sold Pkg",
                                "Sold Wt",
                                "Sale Price",
                                "Bal Pkg",
                                "Bal Wt",
                                "Margin/Unit",
                            ] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for l in &lot_summaries {
                                if !q.is_empty() {
                                    let hay = format!(
                                        "{} {} {} {}",
                                        l.lot_no, l.commodity_name, l.suppliers, l.customers
                                    )
                                    .to_lowercase();
                                    if !hay.contains(&q) {
                                        continue;
                                    }
                                }
                                ui.label(RichText::new(&l.lot_no).strong().size(12.0));
                                ui.label(RichText::new(&l.commodity_name).size(12.0));
                                ui.label(
                                    RichText::new(if l.suppliers.is_empty() {
                                        "-"
                                    } else {
                                        &l.suppliers
                                    })
                                    .color(p.text_muted)
                                    .size(11.5),
                                );
                                ui.label(
                                    RichText::new(if l.customers.is_empty() {
                                        "-"
                                    } else {
                                        &l.customers
                                    })
                                    .color(p.text_muted)
                                    .size(11.5),
                                );
                                ui.label(RichText::new(l.purchased_pkgs.to_string()).size(12.0));
                                ui.label(
                                    RichText::new(l.purchased_weight.normalize().to_string())
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(format_inr(l.avg_purchase_price))
                                        .color(p.outflow)
                                        .size(12.0),
                                );
                                ui.label(RichText::new(l.sold_pkgs.to_string()).size(12.0));
                                ui.label(
                                    RichText::new(l.sold_weight.normalize().to_string()).size(12.0),
                                );
                                ui.label(
                                    RichText::new(format_inr(l.avg_sale_price))
                                        .color(p.inflow)
                                        .size(12.0),
                                );
                                let bal_col = if l.balance_pkgs > 0
                                    || l.balance_weight > rust_decimal::Decimal::ZERO
                                {
                                    p.inflow
                                } else if l.balance_pkgs < 0
                                    || l.balance_weight < rust_decimal::Decimal::ZERO
                                {
                                    p.outflow
                                } else {
                                    p.text_muted
                                };
                                ui.label(
                                    RichText::new(l.balance_pkgs.to_string())
                                        .strong()
                                        .color(bal_col)
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(l.balance_weight.normalize().to_string())
                                        .strong()
                                        .color(bal_col)
                                        .size(12.0),
                                );
                                let m_col = if l.margin_per_unit > rust_decimal::Decimal::ZERO {
                                    p.inflow
                                } else if l.margin_per_unit < rust_decimal::Decimal::ZERO {
                                    p.outflow
                                } else {
                                    p.text_muted
                                };
                                ui.label(
                                    RichText::new(format_inr(l.margin_per_unit))
                                        .strong()
                                        .color(m_col)
                                        .size(12.0),
                                );
                                ui.end_row();
                            }
                        });
                });
        }
        MisSubTab::PriceByCustomer => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Show:").size(12.0).color(p.text_muted));
                ui.selectable_value(&mut state.price_side_filter, PriceSideFilter::All, "All");
                ui.selectable_value(
                    &mut state.price_side_filter,
                    PriceSideFilter::Customers,
                    "Customers (Sale)",
                );
                ui.selectable_value(
                    &mut state.price_side_filter,
                    PriceSideFilter::Suppliers,
                    "Suppliers (Purchase)",
                );
            });
            ui.add_space(6.0);
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("mis_customer_prices_grid")
                        .striped(true)
                        .min_col_width(60.0)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                "Party",
                                "Side",
                                "Fruit",
                                "Bills",
                                "Pkg",
                                "Net Wt",
                                "Last Price",
                                "Min",
                                "Max",
                                "Avg Price",
                                "Last Date",
                                "Total Amount",
                            ] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for r in &party_prices {
                                match state.price_side_filter {
                                    PriceSideFilter::Customers if !r.is_customer => continue,
                                    PriceSideFilter::Suppliers if r.is_customer => continue,
                                    _ => {}
                                }
                                if !q.is_empty() {
                                    let hay = format!("{} {}", r.party_name, r.commodity_name)
                                        .to_lowercase();
                                    if !hay.contains(&q) {
                                        continue;
                                    }
                                }
                                ui.label(RichText::new(&r.party_name).strong().size(12.0));
                                let (side_lbl, side_col) = if r.is_customer {
                                    ("Customer", p.inflow)
                                } else {
                                    ("Supplier", p.outflow)
                                };
                                ui.label(RichText::new(side_lbl).color(side_col).size(11.5));
                                ui.label(RichText::new(&r.commodity_name).size(12.0));
                                ui.label(RichText::new(r.bill_count.to_string()).size(12.0));
                                ui.label(RichText::new(r.total_pkgs.to_string()).size(12.0));
                                ui.label(
                                    RichText::new(r.total_weight.normalize().to_string())
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.last_price))
                                        .strong()
                                        .color(p.accent)
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.min_price))
                                        .color(p.text_muted)
                                        .size(11.5),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.max_price))
                                        .color(p.text_muted)
                                        .size(11.5),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.avg_price)).strong().size(12.0),
                                );
                                ui.label(
                                    RichText::new(r.last_date.format("%d-%m-%Y").to_string())
                                        .color(p.text_muted)
                                        .size(11.5),
                                );
                                ui.label(
                                    RichText::new(format_inr(r.total_amount))
                                        .strong()
                                        .size(12.0),
                                );
                                ui.end_row();
                            }
                        });
                });
        }
        MisSubTab::Batches => {
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("mis_batches_grid")
                        .striped(true)
                        .min_col_width(58.0)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                "Bill No",
                                "Date",
                                "Mode",
                                "Lot",
                                "Commodity",
                                "Seller",
                                "Buyer",
                                "Pkg",
                                "Net Wt (kg)",
                                "Rate",
                                "Amount",
                                "Status",
                            ] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for b in &snap.batches {
                                if !state.show_voided && b.status == TradeStatus::Voided {
                                    continue;
                                }
                                if !q.is_empty() {
                                    let hay = format!(
                                        "{} {} {} {} {}",
                                        b.bill_no,
                                        b.lot_no.as_deref().unwrap_or(""),
                                        b.commodity_name,
                                        b.seller_name.as_deref().unwrap_or(""),
                                        b.buyer_name.as_deref().unwrap_or("")
                                    )
                                    .to_lowercase();
                                    if !hay.contains(&q) {
                                        continue;
                                    }
                                }
                                let voided = b.status == TradeStatus::Voided;
                                let c = if voided { p.text_muted } else { p.text_primary };
                                ui.label(RichText::new(&b.bill_no).color(c).strong().size(12.0));
                                ui.label(
                                    RichText::new(b.trade_date.format("%d-%m-%Y").to_string())
                                        .color(c)
                                        .size(12.0),
                                );
                                ui.label(RichText::new(b.trade_mode.short_label()).color(c).size(11.5));
                                ui.label(
                                    RichText::new(b.lot_no.as_deref().unwrap_or("-"))
                                        .color(c)
                                        .size(12.0),
                                );
                                ui.label(RichText::new(&b.commodity_name).color(c).size(12.0));
                                ui.label(
                                    RichText::new(b.seller_name.as_deref().unwrap_or("Self / Firm"))
                                        .color(c)
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(b.buyer_name.as_deref().unwrap_or("Self / Firm"))
                                        .color(c)
                                        .size(12.0),
                                );
                                ui.label(RichText::new(b.bags_or_crates.to_string()).color(c).size(12.0));
                                let wt = if b.net_weight > rust_decimal::Decimal::ZERO {
                                    b.net_weight.normalize().to_string()
                                } else {
                                    "-".into()
                                };
                                ui.label(RichText::new(wt).color(c).size(12.0));
                                ui.label(RichText::new(format_inr(b.rate)).color(c).size(12.0));
                                ui.label(
                                    RichText::new(format_inr(b.line_amount))
                                        .color(if voided { p.text_muted } else { p.accent })
                                        .strong()
                                        .size(12.0),
                                );
                                let (st_txt, st_col) = if voided {
                                    ("VOID", p.outflow)
                                } else {
                                    ("Posted", p.inflow)
                                };
                                ui.label(RichText::new(st_txt).color(st_col).size(11.5));
                                ui.end_row();
                            }
                        });
                });
        }
        MisSubTab::Crates => {
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("mis_crates_grid")
                        .striped(true)
                        .min_col_width(64.0)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                "Ref No",
                                "Date",
                                "Type",
                                "Party",
                                "Crate / Box",
                                "Qty",
                                "Actor",
                                "PC",
                                "Status",
                                "Notes",
                            ] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for m in &snap.crate_movements {
                                if !state.show_voided && m.status == CrateMovementStatus::Voided {
                                    continue;
                                }
                                if !q.is_empty() {
                                    let hay = format!(
                                        "{} {} {} {} {}",
                                        m.display_number(),
                                        m.party_name,
                                        m.crate_type_name,
                                        m.created_by,
                                        m.notes
                                    )
                                    .to_lowercase();
                                    if !hay.contains(&q) {
                                        continue;
                                    }
                                }
                                let voided = m.status == CrateMovementStatus::Voided;
                                let c = if voided { p.text_muted } else { p.text_primary };
                                ui.label(RichText::new(m.display_number()).color(c).strong().size(12.0));
                                ui.label(
                                    RichText::new(m.movement_date.format("%d-%m-%Y").to_string())
                                        .color(c)
                                        .size(12.0),
                                );
                                ui.label(RichText::new(m.movement_type.label()).color(c).size(11.5));
                                ui.label(RichText::new(&m.party_name).color(c).size(12.0));
                                ui.label(RichText::new(&m.crate_type_name).color(c).size(12.0));
                                ui.label(RichText::new(m.quantity.to_string()).color(c).strong().size(12.0));
                                ui.label(RichText::new(&m.created_by).color(c).size(11.5));
                                ui.label(
                                    RichText::new(m.workstation.as_deref().unwrap_or("-"))
                                        .color(p.text_muted)
                                        .size(11.5),
                                );
                                ui.label(
                                    RichText::new(if voided { "VOID" } else { "Posted" })
                                        .color(if voided { p.outflow } else { p.inflow })
                                        .size(11.5),
                                );
                                ui.label(RichText::new(&m.notes).color(p.text_muted).size(11.5));
                                ui.end_row();
                            }
                        });
                });
        }
        MisSubTab::AuditTrail => {
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("mis_audit_grid")
                        .striped(true)
                        .min_col_width(64.0)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in ["Time (UTC)", "Entity", "Action", "Actor", "PC / Station", "Details"] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for a in &snap.audit_logs {
                                if !q.is_empty() {
                                    let hay = format!(
                                        "{} {} {} {} {}",
                                        a.entity_type,
                                        a.action,
                                        a.actor,
                                        a.workstation.as_deref().unwrap_or(""),
                                        a.details_json
                                    )
                                    .to_lowercase();
                                    if !hay.contains(&q) {
                                        continue;
                                    }
                                }
                                ui.label(
                                    RichText::new(a.created_at.format("%d-%m-%y %H:%M:%S").to_string())
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                                ui.label(RichText::new(&a.entity_type).strong().size(12.0));
                                let action_color = if a.action.contains("void") {
                                    p.outflow
                                } else {
                                    p.accent
                                };
                                ui.label(RichText::new(&a.action).color(action_color).size(12.0));
                                ui.label(RichText::new(&a.actor).size(12.0));
                                ui.label(
                                    RichText::new(a.workstation.as_deref().unwrap_or("-"))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                                ui.label(RichText::new(&a.details_json).size(11.0).color(p.text_muted));
                                ui.end_row();
                            }
                        });
                });
        }
    }

    action
}


