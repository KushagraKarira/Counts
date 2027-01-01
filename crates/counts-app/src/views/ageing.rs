use crate::theme::{Palette, semibold_text, sub_tab_button};
use chrono::{Local, NaiveDate};
use counts_core::{
    AgeingReport, BillSide, OpenBillRow, PartyAgeingRow, format_inr, whatsapp_reminder_url,
};
use counts_print::PageSize;
use eframe::egui::{self, RichText};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeingTab {
    Receivables,
    Payables,
    OpenBills,
}

pub enum AgeingAction {
    None,
    ChangeDate(NaiveDate),
    Refresh,
    ExportPdf {
        side_filter: Option<BillSide>,
        size: PageSize,
    },
    ExportCsv,
    SettleParty {
        party_id: Uuid,
        side: BillSide,
        suggested_amount: Decimal,
        single_trade_id: Option<Uuid>,
    },
    OpenUrl(String),
}

pub struct AgeingState {
    pub active_tab: AgeingTab,
    pub search: String,
    pub min_age_days: i64,
    pub bills_side_filter: Option<BillSide>,
}

impl Default for AgeingState {
    fn default() -> Self {
        Self {
            active_tab: AgeingTab::Receivables,
            search: String::new(),
            min_age_days: 0,
            bills_side_filter: None,
        }
    }
}

pub fn show(
    ui: &mut egui::Ui,
    as_of_date: NaiveDate,
    firm_name: &str,
    report: Option<&AgeingReport>,
    state: &mut AgeingState,
    can_write: bool,
    p: Palette,
) -> AgeingAction {
    let mut action = AgeingAction::None;
    let today = Local::now().date_naive();

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Ageing & Open Bills").size(22.0).strong());
            ui.label(
                RichText::new(format!(
                    "Bill-wise pending balances & overdue ageing as of {}",
                    as_of_date.format("%d %b %Y")
                ))
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let side_filter = match state.active_tab {
                AgeingTab::Receivables => Some(BillSide::Receivable),
                AgeingTab::Payables => Some(BillSide::Payable),
                AgeingTab::OpenBills => state.bills_side_filter,
            };
            if ui
                .add(crate::theme::primary_button("Export A4 PDF", p))
                .clicked()
            {
                action = AgeingAction::ExportPdf {
                    side_filter,
                    size: PageSize::A4,
                };
            }
            if ui.button("A5 PDF").clicked() {
                action = AgeingAction::ExportPdf {
                    side_filter,
                    size: PageSize::A5,
                };
            }
            if ui.button("CSV").clicked() {
                action = AgeingAction::ExportCsv;
            }
            if ui.button("Refresh").clicked() {
                action = AgeingAction::Refresh;
            }
            ui.separator();
            if ui.button("Next >").clicked()
                && let Some(d) = as_of_date.succ_opt()
            {
                action = AgeingAction::ChangeDate(d);
            }
            if ui
                .button(RichText::new(format!("  {}  ", as_of_date.format("%d %b %Y"))).strong())
                .on_hover_text("Click to jump to Today")
                .clicked()
            {
                action = AgeingAction::ChangeDate(today);
            }
            if ui.button("< Prev").clicked()
                && let Some(d) = as_of_date.pred_opt()
            {
                action = AgeingAction::ChangeDate(d);
            }
        });
    });

    ui.add_space(10.0);

    let Some(rep) = report else {
        ui.label(RichText::new("Loading ageing report...").color(p.text_muted));
        return action;
    };
    let s = &rep.summary;
    let rec_over_30 = s.rec_31_60 + s.rec_60_plus;
    let pay_over_30 = s.pay_31_60 + s.pay_60_plus;

    // 5-card KPI strip
    ui.columns(5, |cols| {
        kpi_card(
            &mut cols[0],
            "Total Receivables",
            &format_inr(s.total_receivable),
            &format!("{} open customer bill(s)", s.open_receivable_bills),
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Overdue > 30d (Rec.)",
            &format_inr(rec_over_30),
            &format!("60+d: {}", format_inr(s.rec_60_plus)),
            if rec_over_30 > Decimal::ZERO {
                p.outflow
            } else {
                p.text_primary
            },
            p,
        );
        kpi_card(
            &mut cols[2],
            "Total Payables",
            &format_inr(s.total_payable),
            &format!("{} open supplier bill(s)", s.open_payable_bills),
            p.udhaar,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Overdue > 30d (Pay.)",
            &format_inr(pay_over_30),
            &format!("60+d: {}", format_inr(s.pay_60_plus)),
            if pay_over_30 > Decimal::ZERO {
                p.outflow
            } else {
                p.text_primary
            },
            p,
        );
        let net_pos = s.total_receivable - s.total_payable;
        kpi_card(
            &mut cols[4],
            "Net Open Position",
            &format_inr(net_pos),
            &format!("{} total open bill(s)", rep.open_bills.len()),
            if net_pos >= Decimal::ZERO {
                p.accent
            } else {
                p.outflow
            },
            p,
        );
    });

    ui.add_space(10.0);

    // Sub-tabs + filters
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (
                AgeingTab::Receivables,
                format!("Receivables ({})", rep.receivable_parties.len()),
            ),
            (
                AgeingTab::Payables,
                format!("Payables ({})", rep.payable_parties.len()),
            ),
            (
                AgeingTab::OpenBills,
                format!("All Open Bills ({})", rep.open_bills.len()),
            ),
        ] {
            if sub_tab_button(ui, state.active_tab == tab, &label, p).clicked() {
                state.active_tab = tab;
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(200.0)
                .hint_text("Filter party or bill #..."),
        );
        ui.label(RichText::new("Age:").size(11.5).color(p.text_muted));
        for (days, lbl) in [(0, "All"), (8, ">7d"), (16, ">15d"), (31, ">30d"), (61, ">60d")] {
            if ui
                .selectable_label(state.min_age_days == days, lbl)
                .clicked()
            {
                state.min_age_days = days;
            }
        }
        if state.active_tab == AgeingTab::OpenBills {
            ui.separator();
            if ui
                .selectable_label(state.bills_side_filter.is_none(), "Both")
                .clicked()
            {
                state.bills_side_filter = None;
            }
            if ui
                .selectable_label(state.bills_side_filter == Some(BillSide::Receivable), "Rec.")
                .clicked()
            {
                state.bills_side_filter = Some(BillSide::Receivable);
            }
            if ui
                .selectable_label(state.bills_side_filter == Some(BillSide::Payable), "Pay.")
                .clicked()
            {
                state.bills_side_filter = Some(BillSide::Payable);
            }
        }
    });

    ui.separator();
    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();

    match state.active_tab {
        AgeingTab::Receivables => {
            if let Some(a) = render_party_ageing_table(
                ui,
                "rec_ageing_grid",
                firm_name,
                &rep.receivable_parties,
                &rep.open_bills,
                &q,
                state.min_age_days,
                can_write,
                p,
            ) {
                action = a;
            }
        }
        AgeingTab::Payables => {
            if let Some(a) = render_party_ageing_table(
                ui,
                "pay_ageing_grid",
                firm_name,
                &rep.payable_parties,
                &rep.open_bills,
                &q,
                state.min_age_days,
                can_write,
                p,
            ) {
                action = a;
            }
        }
        AgeingTab::OpenBills => {
            if let Some(a) = render_open_bills_table(
                ui,
                &rep.open_bills,
                &q,
                state.min_age_days,
                state.bills_side_filter,
                can_write,
                p,
            ) {
                action = a;
            }
        }
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn render_party_ageing_table(
    ui: &mut egui::Ui,
    id_salt: &str,
    firm_name: &str,
    rows: &[PartyAgeingRow],
    all_bills: &[OpenBillRow],
    query: &str,
    min_age: i64,
    can_write: bool,
    p: Palette,
) -> Option<AgeingAction> {
    let mut action = None;
    let filtered: Vec<&PartyAgeingRow> = rows
        .iter()
        .filter(|r| r.max_age_days >= min_age)
        .filter(|r| {
            query.is_empty() || counts_core::matches_query(query, &r.party_name, None)
        })
        .collect();

    if filtered.is_empty() {
        ui.label(RichText::new("No matching open party balances.").color(p.text_muted));
        return None;
    }

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new(id_salt)
                .striped(true)
                .min_col_width(68.0)
                .spacing([12.0, 7.0])
                .show(ui, |ui| {
                    for h in [
                        "Party",
                        "Bills",
                        "0-7d",
                        "8-15d",
                        "16-30d",
                        "31-60d",
                        "60+d",
                        "Total Due",
                        "Oldest",
                        "Actions",
                    ] {
                        ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                    }
                    ui.end_row();

                    for r in filtered {
                        ui.label(RichText::new(&r.party_name).strong());
                        ui.label(format!("{} ({}d)", r.open_bill_count, r.max_age_days));
                        amt_cell(ui, r.bucket_0_7, p.text_primary, p);
                        amt_cell(ui, r.bucket_8_15, p.text_primary, p);
                        amt_cell(ui, r.bucket_16_30, p.accent, p);
                        amt_cell(ui, r.bucket_31_60, p.udhaar, p);
                        amt_cell(ui, r.bucket_60_plus, p.outflow, p);
                        ui.label(
                            RichText::new(format_inr(r.total_outstanding))
                                .strong()
                                .color(if r.bucket_60_plus > Decimal::ZERO {
                                    p.outflow
                                } else {
                                    p.text_primary
                                }),
                        );
                        ui.label(
                            RichText::new(r.oldest_bill_date.format("%d-%m-%Y").to_string())
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        ui.horizontal(|ui| {
                            if can_write {
                                let lbl = match r.side {
                                    BillSide::Receivable => "Receive",
                                    BillSide::Payable => "Pay",
                                };
                                if ui.small_button(lbl).clicked() {
                                    action = Some(AgeingAction::SettleParty {
                                        party_id: r.party_id,
                                        side: r.side,
                                        suggested_amount: r.total_outstanding,
                                        single_trade_id: None,
                                    });
                                }
                            }
                            if r.side == BillSide::Receivable
                                && ui.small_button("WhatsApp").clicked()
                            {
                                let party_bills: Vec<&OpenBillRow> = all_bills
                                    .iter()
                                    .filter(|b| b.party_id == r.party_id && b.side == r.side)
                                    .collect();
                                let url = whatsapp_reminder_url(firm_name, r, &party_bills);
                                action = Some(AgeingAction::OpenUrl(url));
                            }
                        });
                        ui.end_row();
                    }
                });
        });

    action
}

fn render_open_bills_table(
    ui: &mut egui::Ui,
    bills: &[OpenBillRow],
    query: &str,
    min_age: i64,
    side_filter: Option<BillSide>,
    can_write: bool,
    p: Palette,
) -> Option<AgeingAction> {
    let mut action = None;
    let filtered: Vec<&OpenBillRow> = bills
        .iter()
        .filter(|b| b.age_days >= min_age)
        .filter(|b| side_filter.is_none_or(|s| b.side == s))
        .filter(|b| {
            query.is_empty()
                || counts_core::matches_query(query, &b.party_name, None)
                || b.bill_no.to_lowercase().contains(query)
        })
        .collect();

    if filtered.is_empty() {
        ui.label(RichText::new("No matching open bills.").color(p.text_muted));
        return None;
    }

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("all_open_bills_grid")
                .striped(true)
                .min_col_width(68.0)
                .spacing([12.0, 7.0])
                .show(ui, |ui| {
                    for h in [
                        "Bill #",
                        "Date",
                        "Side",
                        "Party",
                        "Bill Amt",
                        "Paid",
                        "Outstanding",
                        "Age",
                        "Action",
                    ] {
                        ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                    }
                    ui.end_row();

                    for b in filtered {
                        ui.label(RichText::new(&b.bill_no).monospace().strong());
                        ui.label(b.bill_date.format("%d-%m-%Y").to_string());
                        let side_col = match b.side {
                            BillSide::Receivable => p.inflow,
                            BillSide::Payable => p.udhaar,
                        };
                        ui.label(RichText::new(b.side.label()).color(side_col).size(11.5));
                        ui.label(&b.party_name);
                        ui.label(format_inr(b.bill_amount));
                        ui.label(
                            RichText::new(format_inr(b.allocated_amount)).color(p.text_muted),
                        );
                        ui.label(RichText::new(format_inr(b.outstanding_amount)).strong());
                        let age_col = if b.age_days > 60 {
                            p.outflow
                        } else if b.age_days > 30 {
                            p.udhaar
                        } else {
                            p.text_muted
                        };
                        ui.label(
                            RichText::new(format!("{}d ({})", b.age_days, b.bucket.label()))
                                .color(age_col)
                                .size(11.5),
                        );
                        if can_write {
                            if ui.small_button("Settle").clicked() {
                                action = Some(AgeingAction::SettleParty {
                                    party_id: b.party_id,
                                    side: b.side,
                                    suggested_amount: b.outstanding_amount,
                                    single_trade_id: Some(b.trade_id),
                                });
                            }
                        } else {
                            ui.label(RichText::new("—").color(p.text_muted));
                        }
                        ui.end_row();
                    }
                });
        });

    action
}

fn amt_cell(ui: &mut egui::Ui, val: Decimal, color: egui::Color32, p: Palette) {
    if val <= Decimal::ZERO {
        ui.label(RichText::new("—").color(p.text_muted));
    } else {
        ui.label(RichText::new(format_inr(val)).color(color));
    }
}

fn kpi_card(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    subtitle: &str,
    val_color: egui::Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(11.5).color(p.text_muted));
            ui.add_space(2.0);
            ui.label(semibold_text(value, 17.0, val_color));
            ui.label(RichText::new(subtitle).size(10.5).color(p.text_muted));
        });
}
