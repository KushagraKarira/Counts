use crate::theme::Palette;
use chrono::{Datelike, Duration, Local, NaiveDate};
use counts_core::{CrateMovementStatus, TradeStatus, format_inr};
use counts_db::MisSnapshot;
use counts_print::PageSize;
use eframe::egui::{self, RichText};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MisSubTab {
    Batches,
    Crates,
    AuditTrail,
}

pub enum MisAction {
    None,
    Refresh,
    ApplyDateRange { from: NaiveDate, to: NaiveDate },
    ExportBatchesPdf(PageSize),
}

pub struct MisState {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub active_sub_tab: MisSubTab,
    pub search: String,
    pub show_voided: bool,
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
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("MIS Dashboard").size(22.0).strong());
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
            if ui.button("Export A4 PDF").clicked() {
                action = MisAction::ExportBatchesPdf(PageSize::A4);
            }
            if ui.button("Export A5 PDF").clicked() {
                action = MisAction::ExportBatchesPdf(PageSize::A5);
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
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(220.0)
                .hint_text("Search bill, lot, fruit, party, actor..."),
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
            "Patti Gross",
            &format_inr(s.commission_gross),
            &format!("Charges/Arhat: {}", format_inr(s.total_charges_arhat)),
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

    // Sub-tabs
    ui.horizontal(|ui| {
        for (tab, label) in [
            (
                MisSubTab::Batches,
                format!("All Batches / Lots ({})", snap.batches.len()),
            ),
            (
                MisSubTab::Crates,
                format!("Crate / Bardana Log ({})", snap.crate_movements.len()),
            ),
            (
                MisSubTab::AuditTrail,
                format!("Audit Trail ({})", snap.audit_logs.len()),
            ),
        ] {
            let selected = state.active_sub_tab == tab;
            let text = if selected {
                RichText::new(label).strong().color(p.accent)
            } else {
                RichText::new(label)
            };
            if ui.selectable_label(selected, text).clicked() {
                state.active_sub_tab = tab;
            }
        }
    });
    ui.separator();
    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();

    match state.active_sub_tab {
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
                                    RichText::new(b.seller_name.as_deref().unwrap_or("JJ Fruits"))
                                        .color(c)
                                        .size(12.0),
                                );
                                ui.label(
                                    RichText::new(b.buyer_name.as_deref().unwrap_or("JJ Fruits"))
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
