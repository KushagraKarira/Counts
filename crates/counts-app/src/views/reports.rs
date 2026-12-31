use crate::theme::Palette;
use chrono::{Local, NaiveDate};
use counts_core::{DaySummaryReport, DayTradeRow, Firm, TradeStatus, format_inr, format_inr_plain};
use counts_print::{PageSize, ThermalWidth, render_day_summary_text};
use eframe::egui::{self, RichText};
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportsSubTab {
    PurchaseAndSale,
    ByCommodity,
    CashAndBardana,
}

pub enum ReportsAction {
    None,
    ChangeDate(NaiveDate),
    Refresh,
    ExportPdf(PageSize),
    SaveThermalEscpos,
}

pub struct ReportsState {
    pub active_sub_tab: ReportsSubTab,
    pub search: String,
    pub show_voided: bool,
    pub thermal_preview_open: bool,
}

impl Default for ReportsState {
    fn default() -> Self {
        Self {
            active_sub_tab: ReportsSubTab::PurchaseAndSale,
            search: String::new(),
            show_voided: true,
            thermal_preview_open: false,
        }
    }
}

pub fn show(
    ui: &mut egui::Ui,
    date: NaiveDate,
    firm: &Firm,
    report: Option<&DaySummaryReport>,
    state: &mut ReportsState,
    thermal_width: ThermalWidth,
    p: Palette,
) -> ReportsAction {
    let mut action = ReportsAction::None;
    let today = Local::now().date_naive();

    // Header bar
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Reports & Day Summary").size(22.0).strong());
            ui.label(
                RichText::new(format!(
                    "All purchases & sales for {}  •  Admin & root only",
                    date.format("%d %b %Y")
                ))
                .size(12.0)
                .color(p.text_muted),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(egui::Button::new("Export A4 PDF").fill(p.accent))
                .clicked()
            {
                action = ReportsAction::ExportPdf(PageSize::A4);
            }
            if ui.button("A5 PDF").clicked() {
                action = ReportsAction::ExportPdf(PageSize::A5);
            }
            if ui.button("Z-Report Slip").clicked() {
                state.thermal_preview_open = true;
            }
            if ui.button("Refresh").clicked() {
                action = ReportsAction::Refresh;
            }
            ui.separator();
            if ui.button("Next >").clicked()
                && let Some(d) = date.succ_opt()
            {
                action = ReportsAction::ChangeDate(d);
            }
            if ui
                .button(RichText::new(format!("  {}  ", date.format("%d %b %Y"))).strong())
                .on_hover_text("Click to jump to Today")
                .clicked()
            {
                action = ReportsAction::ChangeDate(today);
            }
            if ui.button("< Prev").clicked()
                && let Some(d) = date.pred_opt()
            {
                action = ReportsAction::ChangeDate(d);
            }
        });
    });

    ui.add_space(10.0);

    let Some(rep) = report else {
        ui.label(RichText::new("Loading Day Summary report...").color(p.text_muted));
        return action;
    };
    let s = &rep.summary;

    // 5-card KPI strip
    ui.columns(5, |cols| {
        kpi_card(
            &mut cols[0],
            "Total Purchases (Inward)",
            &format_inr(s.total_purchase_value),
            &format!(
                "Direct: {}  •  Patti: {}",
                format_inr_plain(s.direct_purchase_net),
                format_inr_plain(s.patti_seller_net)
            ),
            p.outflow,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Total Sales (Outward)",
            &format_inr(s.total_sale_value),
            &format!(
                "Direct: {}  •  Patti: {}",
                format_inr_plain(s.direct_sale_net),
                format_inr_plain(s.patti_buyer_net)
            ),
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Patti Spread / Charges",
            &format_inr(s.patti_commission_spread),
            &format!("Direct Spread: {}", format_inr(s.direct_trade_spread)),
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Cash / Bank Closing",
            &format_inr(s.closing_balance),
            &format!(
                "Cash {} | UPI {}",
                format_inr_plain(s.cash_net),
                format_inr_plain(s.upi_net)
            ),
            p.text_primary,
            p,
        );
        kpi_card(
            &mut cols[4],
            "Crates & Voids",
            &format!("+{} / -{}", s.crates_issued, s.crates_returned),
            &format!(
                "Pending: {} pcs  •  Voided: {}",
                s.crates_pending_total, s.voided_trade_count
            ),
            if s.voided_trade_count > 0 {
                p.outflow
            } else {
                p.udhaar
            },
            p,
        );
    });

    ui.add_space(10.0);

    // Sub-tabs + search bar
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (
                ReportsSubTab::PurchaseAndSale,
                format!(
                    "All Purchases ({}) & Sales ({})",
                    rep.purchases.len(),
                    rep.sales.len()
                ),
            ),
            (
                ReportsSubTab::ByCommodity,
                format!("By Commodity ({})", rep.commodities.len()),
            ),
            (ReportsSubTab::CashAndBardana, "Cash & Bardana Recap".into()),
        ] {
            let selected = state.active_sub_tab == tab;
            let txt = if selected {
                RichText::new(label).strong().color(p.accent)
            } else {
                RichText::new(label)
            };
            if ui.selectable_label(selected, txt).clicked() {
                state.active_sub_tab = tab;
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(210.0)
                .hint_text("Filter bill, party, fruit..."),
        );
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.separator();
    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();

    match state.active_sub_tab {
        ReportsSubTab::PurchaseAndSale => {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    trade_section_card(
                        ui,
                        "All Purchases (Inward — Direct Purchases + Patti Seller)",
                        "Seller / Farmer",
                        "purchases_day_grid",
                        &rep.purchases,
                        s.total_purchase_pkgs,
                        s.total_purchase_weight,
                        s.total_purchase_value,
                        &q,
                        state.show_voided,
                        p.outflow,
                        p,
                    );
                    ui.add_space(12.0);
                    trade_section_card(
                        ui,
                        "All Sales (Outward — Direct Sales + Patti Buyer)",
                        "Buyer / Party",
                        "sales_day_grid",
                        &rep.sales,
                        s.total_sale_pkgs,
                        s.total_sale_weight,
                        s.total_sale_value,
                        &q,
                        state.show_voided,
                        p.inflow,
                        p,
                    );
                });
        }
        ReportsSubTab::ByCommodity => {
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("reports_commodity_grid")
                        .striped(true)
                        .min_col_width(72.0)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            for h in [
                                "Commodity",
                                "Pur. Pkg",
                                "Pur. Wt (kg)",
                                "Pur. Amount",
                                "Sale Pkg",
                                "Sale Wt (kg)",
                                "Sale Amount",
                                "Lots",
                            ] {
                                ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                            }
                            ui.end_row();

                            for cm in &rep.commodities {
                                if !q.is_empty() && !cm.commodity_name.to_lowercase().contains(&q) {
                                    continue;
                                }
                                ui.label(RichText::new(&cm.commodity_name).strong());
                                ui.label(cm.purchase_pkgs.to_string());
                                ui.label(fmt_wt(cm.purchase_weight));
                                ui.label(
                                    RichText::new(format_inr(cm.purchase_amount)).color(p.outflow),
                                );
                                ui.label(cm.sale_pkgs.to_string());
                                ui.label(fmt_wt(cm.sale_weight));
                                ui.label(
                                    RichText::new(format_inr(cm.sale_amount)).color(p.inflow),
                                );
                                ui.label(cm.lot_count.to_string());
                                ui.end_row();
                            }
                        });
                    if rep.commodities.is_empty() {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("No posted commodities for this date.")
                                .color(p.text_muted),
                        );
                    }
                });
        }
        ReportsSubTab::CashAndBardana => {
            ui.columns(2, |cols| {
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[0], |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(260.0);
                        ui.label(crate::theme::semibold_text(
                            "Cashbook Reconciliation",
                            15.0,
                            p.text_primary,
                        ));
                        ui.add_space(10.0);
                        egui::Grid::new("recap_cash_grid")
                            .num_columns(2)
                            .spacing([24.0, 8.0])
                            .show(ui, |ui| {
                                recap_row(ui, "Opening Balance", format_inr(s.opening_balance), p.text_primary);
                                recap_row(ui, "Receipts (+ Jama)", format_inr(s.total_receipts), p.inflow);
                                recap_row(ui, "Payments (- Bhugtan)", format_inr(s.total_payments), p.outflow);
                                recap_row(ui, "Advances (- Udhaar)", format_inr(s.total_advances), p.udhaar);
                                recap_row(ui, "Closing Balance", format_inr(s.closing_balance), p.accent);
                                recap_row(ui, "Net Cash (Galla)", format_inr(s.cash_net), p.text_primary);
                                recap_row(ui, "Net UPI / QR", format_inr(s.upi_net), p.text_primary);
                                recap_row(ui, "Net Bank Transfer", format_inr(s.bank_net), p.text_primary);
                            });
                    });

                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(260.0);
                        ui.label(crate::theme::semibold_text(
                            "Crates, Trade Spreads & Bills",
                            15.0,
                            p.text_primary,
                        ));
                        ui.add_space(10.0);
                        egui::Grid::new("recap_crates_grid")
                            .num_columns(2)
                            .spacing([24.0, 7.0])
                            .show(ui, |ui| {
                                recap_row(
                                    ui,
                                    "Direct Purchase Bills",
                                    format!("{} ({})", s.direct_purchase_count, format_inr(s.direct_purchase_net)),
                                    p.outflow,
                                );
                                recap_row(
                                    ui,
                                    "Direct Sale Bills",
                                    format!("{} ({})", s.direct_sale_count, format_inr(s.direct_sale_net)),
                                    p.inflow,
                                );
                                recap_row(
                                    ui,
                                    "Auction Pattis",
                                    format!("{} (Gross {})", s.patti_count, format_inr(s.patti_gross)),
                                    p.accent,
                                );
                                recap_row(ui, "Patti Spread / Charges", format_inr(s.patti_commission_spread), p.accent);
                                recap_row(ui, "Direct Trade Spread", format_inr(s.direct_trade_spread), p.text_primary);
                                recap_row(ui, "Voided Bills", s.voided_trade_count.to_string(), if s.voided_trade_count > 0 { p.outflow } else { p.text_muted });
                                recap_row(ui, "Crates Issued Today", format!("+{} pcs", s.crates_issued), p.outflow);
                                recap_row(ui, "Crates Returned Today", format!("-{} pcs", s.crates_returned), p.inflow);
                                recap_row(ui, "Crates Lost / Damaged", format!("{} pcs", s.crates_lost), p.udhaar);
                                recap_row(ui, "Total Pending Out", format!("{} pcs", s.crates_pending_total), p.udhaar);
                            });
                    });
            });
        }
    }

    // Thermal Z-Report Preview modal
    if state.thermal_preview_open {
        let mut open = true;
        egui::Window::new(format!(
            "Day Summary Z-Report — {} ({})",
            date.format("%d-%m-%Y"),
            thermal_width.label()
        ))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ui.ctx(), |ui| {
            let text = render_day_summary_text(firm, rep, thermal_width);
            egui::Frame::new()
                .fill(p.bg_card)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.label(RichText::new(text).monospace().size(12.0));
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new("Save ESC/POS (.bin)").fill(p.accent))
                    .clicked()
                {
                    action = ReportsAction::SaveThermalEscpos;
                }
                if ui.button("Export A5 PDF").clicked() {
                    action = ReportsAction::ExportPdf(PageSize::A5);
                }
                if ui.button("Export A4 PDF").clicked() {
                    action = ReportsAction::ExportPdf(PageSize::A4);
                }
            });
        });
        if !open {
            state.thermal_preview_open = false;
        }
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn trade_section_card(
    ui: &mut egui::Ui,
    title: &str,
    party_col_label: &str,
    grid_id: &str,
    rows: &[DayTradeRow],
    total_pkgs: i64,
    total_weight: Decimal,
    total_net: Decimal,
    query: &str,
    show_voided: bool,
    accent: egui::Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong().size(14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Total: {}  •  {} pkg  •  {} kg",
                            format_inr(total_net),
                            total_pkgs,
                            total_weight.normalize()
                        ))
                        .strong()
                        .color(accent)
                        .size(12.5),
                    );
                });
            });
            ui.add_space(6.0);

            let mut visible = 0usize;
            egui::Grid::new(grid_id)
                .striped(true)
                .min_col_width(58.0)
                .spacing([12.0, 5.0])
                .show(ui, |ui| {
                    for h in [
                        "Bill No",
                        "Mode",
                        party_col_label,
                        "Items (Pkg)",
                        "Pkg",
                        "Wt (kg)",
                        "Gross",
                        "Charges",
                        "Net (Rs)",
                        "Status",
                    ] {
                        ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                    }
                    ui.end_row();

                    for r in rows {
                        if !show_voided && r.status == TradeStatus::Voided {
                            continue;
                        }
                        if !query.is_empty() {
                            let hay = format!(
                                "{} {} {}",
                                r.bill_no, r.party_name, r.items_summary
                            )
                            .to_lowercase();
                            if !hay.contains(query) {
                                continue;
                            }
                        }
                        visible += 1;
                        let voided = r.status == TradeStatus::Voided;
                        let c = if voided { p.text_muted } else { p.text_primary };
                        ui.label(RichText::new(&r.bill_no).strong().color(c).size(12.0));
                        ui.label(RichText::new(r.trade_mode.short_label()).color(c).size(11.5));
                        ui.label(RichText::new(&r.party_name).color(c).size(12.0));
                        ui.label(RichText::new(&r.items_summary).color(p.text_muted).size(11.5));
                        ui.label(RichText::new(r.total_pkgs.to_string()).color(c).size(12.0));
                        ui.label(RichText::new(fmt_wt(r.total_weight)).color(c).size(12.0));
                        ui.label(
                            RichText::new(format_inr_plain(r.gross_amount))
                                .monospace()
                                .color(c)
                                .size(11.8),
                        );
                        ui.label(
                            RichText::new(format_inr_plain(r.charges_amount))
                                .monospace()
                                .color(p.text_muted)
                                .size(11.8),
                        );
                        let net_rt = RichText::new(format_inr_plain(r.net_amount))
                            .monospace()
                            .strong()
                            .color(if voided { p.text_muted } else { accent })
                            .size(12.0);
                        ui.label(if voided { net_rt.strikethrough() } else { net_rt });
                        ui.label(
                            RichText::new(if voided { "VOID" } else { "Posted" })
                                .color(if voided { p.outflow } else { p.inflow })
                                .size(11.5),
                        );
                        ui.end_row();
                    }
                });

            if visible == 0 {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("No matching entries for this date.").color(p.text_muted),
                );
            }
        });
}

fn kpi_card(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: egui::Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(66.0);
            ui.label(RichText::new(title).size(11.0).color(p.text_muted));
            ui.add_space(2.0);
            ui.label(crate::theme::semibold_text(value, 16.5, accent));
            ui.label(RichText::new(subtitle).size(10.5).color(p.text_muted));
        });
}

fn recap_row(ui: &mut egui::Ui, label: &str, value: String, color: egui::Color32) {
    ui.label(label);
    ui.label(RichText::new(value).strong().color(color));
    ui.end_row();
}

fn fmt_wt(w: Decimal) -> String {
    if w > Decimal::ZERO {
        w.normalize().to_string()
    } else {
        "-".into()
    }
}
