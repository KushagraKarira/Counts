use crate::theme::{Palette, semibold_text};
use counts_core::{
    ExpenseBreakdownRow, FinancialReportsBundle, StatementLine, format_inr,
};
use eframe::egui::{self, RichText};
use rust_decimal::Decimal;

pub fn show_profit_and_loss(ui: &mut egui::Ui, bundle: &FinancialReportsBundle, p: Palette) {
    let pnl = &bundle.profit_and_loss;

    ui.columns(4, |cols| {
        fin_kpi(&mut cols[0], "Total Income", &format_inr(pnl.total_income), p.inflow, p);
        fin_kpi(
            &mut cols[1],
            "Direct Purchases",
            &format_inr(pnl.total_direct_purchases),
            p.outflow,
            p,
        );
        fin_kpi(
            &mut cols[2],
            "Operating Expenses",
            &format_inr(pnl.total_operating_expenses),
            p.udhaar,
            p,
        );
        let net_lbl = if pnl.net_profit >= Decimal::ZERO {
            "Net Profit"
        } else {
            "Net Loss"
        };
        let net_col = if pnl.net_profit >= Decimal::ZERO {
            p.inflow
        } else {
            p.outflow
        };
        fin_kpi(&mut cols[3], net_lbl, &format_inr(pnl.net_profit), net_col, p);
    });

    ui.add_space(12.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                // Income card
                statement_card(
                    &mut cols[0],
                    "Income",
                    "pnl_income_grid",
                    &pnl.income_lines,
                    "Total Income",
                    pnl.total_income,
                    p.inflow,
                    None,
                    p,
                );

                // Expenses card
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semibold_text("Purchases & Expenses", 15.0, p.text_primary));
                        ui.add_space(8.0);
                        statement_lines_grid(
                            ui,
                            "pnl_pur_grid",
                            &pnl.direct_purchase_lines,
                            "No direct purchases in this period.",
                            p,
                        );
                        ui.add_space(6.0);
                        pair_total_row(ui, "Gross Profit (Income − Purchases)", pnl.gross_profit, p.accent);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(RichText::new("Operating Expenses").strong().size(12.0).color(p.text_muted));
                        statement_lines_grid(
                            ui,
                            "pnl_opex_grid",
                            &pnl.operating_expense_lines,
                            "No operating expenses in this period.",
                            p,
                        );
                        ui.add_space(6.0);
                        pair_total_row(ui, "Total Operating Expenses", pnl.total_operating_expenses, p.outflow);
                        ui.separator();
                        let lbl = if pnl.net_profit >= Decimal::ZERO {
                            "NET PROFIT"
                        } else {
                            "NET LOSS"
                        };
                        let col = if pnl.net_profit >= Decimal::ZERO {
                            p.inflow
                        } else {
                            p.outflow
                        };
                        pair_total_row(ui, lbl, pnl.net_profit, col);
                    });
            });
        });
}

pub fn show_balance_sheet(ui: &mut egui::Ui, bundle: &FinancialReportsBundle, p: Palette) {
    let bs = &bundle.balance_sheet;
    let is_balanced = bs.difference == Decimal::ZERO;

    ui.columns(4, |cols| {
        fin_kpi(&mut cols[0], "Total Assets", &format_inr(bs.total_assets), p.accent, p);
        fin_kpi(
            &mut cols[1],
            "Total Liabilities",
            &format_inr(bs.total_liabilities),
            p.udhaar,
            p,
        );
        fin_kpi(
            &mut cols[2],
            "Retained Profit",
            &format_inr(bs.retained_earnings),
            if bs.retained_earnings >= Decimal::ZERO {
                p.inflow
            } else {
                p.outflow
            },
            p,
        );
        let status_val = if is_balanced {
            "Balanced ✓".to_string()
        } else {
            format_inr(bs.difference)
        };
        fin_kpi(
            &mut cols[3],
            if is_balanced { "Balance Check" } else { "Difference" },
            &status_val,
            if is_balanced { p.inflow } else { p.outflow },
            p,
        );
    });

    if !is_balanced {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.warning_bg)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "Note: Assets differ from Liabilities + Equity by {}. This usually means account opening balances need a matching equity entry.",
                        format_inr(bs.difference)
                    ))
                    .size(11.5)
                    .color(p.warning_fg),
                );
            });
    }

    if bs.party_opening_diff != Decimal::ZERO {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.warning_bg)
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "Opening Reconciliation: Individual party opening balances differ from control accounts (1100/2100) by {}. Post an opening balance adjustment journal to keep Party Ledger and Balance Sheet aligned.",
                        format_inr(bs.party_opening_diff)
                    ))
                    .size(11.5)
                    .color(p.warning_fg),
                );
            });
    }

    ui.add_space(12.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                statement_card(
                    &mut cols[0],
                    &format!("Assets (as of {})", bs.as_of_date.format("%d %b %Y")),
                    "bs_assets_grid",
                    &bs.assets,
                    "Total Assets",
                    bs.total_assets,
                    p.accent,
                    None,
                    p,
                );

                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semibold_text("Liabilities & Equity", 15.0, p.text_primary));
                        ui.add_space(8.0);
                        ui.label(RichText::new("Liabilities").strong().size(12.0).color(p.text_muted));
                        statement_lines_grid(
                            ui,
                            "bs_liab_grid",
                            &bs.liabilities,
                            "No liability balances.",
                            p,
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Equity").strong().size(12.0).color(p.text_muted));
                        statement_lines_grid(
                            ui,
                            "bs_eq_grid",
                            &bs.equity,
                            "No equity accounts with balance.",
                            p,
                        );
                        pair_total_row(
                            ui,
                            "Current / Retained Profit",
                            bs.retained_earnings,
                            if bs.retained_earnings >= Decimal::ZERO {
                                p.inflow
                            } else {
                                p.outflow
                            },
                        );
                        ui.separator();
                        pair_total_row(
                            ui,
                            "Total Liabilities & Equity",
                            bs.total_liabilities_and_equity,
                            p.text_primary,
                        );
                    });
            });
        });
}

pub fn show_trial_balance(ui: &mut egui::Ui, bundle: &FinancialReportsBundle, p: Palette) {
    let tb = &bundle.trial_balance;

    ui.horizontal(|ui| {
        let badge = if tb.is_balanced {
            RichText::new("✓ Closing Dr = Cr (Balanced)").strong().color(p.inflow)
        } else {
            RichText::new(format!(
                "Difference: {}",
                format_inr(tb.total_closing_dr - tb.total_closing_cr)
            ))
            .strong()
            .color(p.outflow)
        };
        ui.label(badge);
        ui.label(
            RichText::new(format!(
                "  •  {} account(s) with activity",
                tb.rows.len()
            ))
            .size(12.0)
            .color(p.text_muted),
        );
    });
    ui.add_space(8.0);

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("trial_balance_grid")
                .striped(true)
                .min_col_width(82.0)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        "Code",
                        "Account Name",
                        "Type",
                        "Opening Dr",
                        "Opening Cr",
                        "Period Dr",
                        "Period Cr",
                        "Closing Dr",
                        "Closing Cr",
                    ] {
                        ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                    }
                    ui.end_row();

                    for r in &tb.rows {
                        ui.label(RichText::new(&r.code).monospace().color(p.text_muted));
                        ui.label(RichText::new(&r.name).strong());
                        ui.label(RichText::new(r.account_type.as_str()).size(11.5).color(p.text_muted));
                        amt_opt(ui, r.opening_dr, p.text_primary, p);
                        amt_opt(ui, r.opening_cr, p.text_primary, p);
                        amt_opt(ui, r.period_dr, p.inflow, p);
                        amt_opt(ui, r.period_cr, p.outflow, p);
                        amt_opt(ui, r.closing_dr, p.text_primary, p);
                        amt_opt(ui, r.closing_cr, p.text_primary, p);
                        ui.end_row();
                    }

                    ui.label("");
                    ui.label(RichText::new("TOTAL").strong());
                    ui.label("");
                    ui.label(RichText::new(format_inr(tb.total_opening_dr)).strong());
                    ui.label(RichText::new(format_inr(tb.total_opening_cr)).strong());
                    ui.label(RichText::new(format_inr(tb.total_period_dr)).strong());
                    ui.label(RichText::new(format_inr(tb.total_period_cr)).strong());
                    ui.label(RichText::new(format_inr(tb.total_closing_dr)).strong().color(p.accent));
                    ui.label(RichText::new(format_inr(tb.total_closing_cr)).strong().color(p.accent));
                    ui.end_row();
                });
        });
}

pub fn show_expense_breakdown(ui: &mut egui::Ui, bundle: &FinancialReportsBundle, p: Palette) {
    let ex = &bundle.expense_breakdown;
    ui.columns(2, |cols| {
        fin_kpi(
            &mut cols[0],
            "Operating Expense Accounts",
            &format_inr(ex.total_account_expenses),
            p.outflow,
            p,
        );
        fin_kpi(
            &mut cols[1],
            "Expenses / Transporter Party Debits",
            &format_inr(ex.total_party_expenses),
            p.udhaar,
            p,
        );
    });
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                expense_card(
                    &mut cols[0],
                    "By Expense Account",
                    "exp_acc_grid",
                    &ex.by_account,
                    p.outflow,
                    p,
                );
                expense_card(
                    &mut cols[1],
                    "By Expense / Transporter Party",
                    "exp_party_grid",
                    &ex.by_party,
                    p.udhaar,
                    p,
                );
            });
        });
}

fn expense_card(
    ui: &mut egui::Ui,
    title: &str,
    salt: &str,
    rows: &[ExpenseBreakdownRow],
    bar_color: egui::Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semibold_text(title, 15.0, p.text_primary));
            ui.add_space(8.0);
            if rows.is_empty() {
                ui.label(RichText::new("No expense entries in this period.").color(p.text_muted));
                return;
            }
            egui::Grid::new(salt)
                .striped(true)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    for h in ["Category", "Entries", "Share", "Amount"] {
                        ui.label(RichText::new(h).strong().size(11.5).color(p.text_muted));
                    }
                    ui.end_row();
                    for r in rows {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&r.category).strong());
                            let frac = (r.share_pct.to_string().parse::<f32>().unwrap_or(0.0) / 100.0)
                                .clamp(0.0, 1.0);
                            let (bar_rect, _) = ui.allocate_exact_size(
                                egui::vec2(140.0, 5.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                bar_rect,
                                egui::CornerRadius::same(3),
                                p.bg_subtle,
                            );
                            let fill_rect = egui::Rect::from_min_size(
                                bar_rect.min,
                                egui::vec2(bar_rect.width() * frac, bar_rect.height()),
                            );
                            ui.painter().rect_filled(
                                fill_rect,
                                egui::CornerRadius::same(3),
                                bar_color,
                            );
                        });
                        ui.label(r.entry_count.to_string());
                        ui.label(format!("{}%", r.share_pct));
                        ui.label(RichText::new(format_inr(r.amount)).strong());
                        ui.end_row();
                    }
                });
        });
}

#[allow(clippy::too_many_arguments)]
fn statement_card(
    ui: &mut egui::Ui,
    title: &str,
    salt: &str,
    lines: &[StatementLine],
    total_label: &str,
    total: Decimal,
    total_color: egui::Color32,
    extra: Option<(&str, Decimal)>,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semibold_text(title, 15.0, p.text_primary));
            ui.add_space(8.0);
            statement_lines_grid(ui, salt, lines, "No balances for this period.", p);
            if let Some((lbl, amt)) = extra {
                pair_total_row(ui, lbl, amt, p.text_muted);
            }
            ui.add_space(6.0);
            ui.separator();
            pair_total_row(ui, total_label, total, total_color);
        });
}

fn statement_lines_grid(
    ui: &mut egui::Ui,
    salt: &str,
    lines: &[StatementLine],
    empty_msg: &str,
    p: Palette,
) {
    if lines.is_empty() {
        ui.label(RichText::new(empty_msg).size(12.0).color(p.text_muted));
        return;
    }
    egui::Grid::new(salt)
        .num_columns(2)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for l in lines {
                ui.label(format!("{}  {}", l.code, l.name));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format_inr(l.amount)).monospace());
                });
                ui.end_row();
            }
        });
}

fn pair_total_row(ui: &mut egui::Ui, label: &str, amount: Decimal, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format_inr(amount)).strong().monospace().color(color));
        });
    });
}

fn amt_opt(ui: &mut egui::Ui, v: Decimal, col: egui::Color32, p: Palette) {
    if v == Decimal::ZERO {
        ui.label(RichText::new("—").color(p.text_muted));
    } else {
        ui.label(RichText::new(format_inr(v)).color(col));
    }
}

fn fin_kpi(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    color: egui::Color32,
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
            ui.label(semibold_text(value, 17.0, color));
        });
}

pub fn show_schedule_iii(ui: &mut egui::Ui, bundle: &FinancialReportsBundle, p: Palette) {
    let s3 = &bundle.schedule_iii;

    ui.columns(4, |cols| {
        fin_kpi(&mut cols[0], "Total Assets", &format_inr(s3.total_assets), p.accent, p);
        fin_kpi(
            &mut cols[1],
            "Equity & Liabilities",
            &format_inr(s3.total_equity_and_liabilities),
            p.text_primary,
            p,
        );
        fin_kpi(&mut cols[2], "Total Revenue", &format_inr(s3.total_revenue), p.inflow, p);
        fin_kpi(
            &mut cols[3],
            "Profit before Tax",
            &format_inr(s3.profit_before_tax),
            if s3.profit_before_tax >= Decimal::ZERO {
                p.inflow
            } else {
                p.outflow
            },
            p,
        );
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(14))
                    .show(&mut cols[0], |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semibold_text(
                            "Part I — Equity & Liabilities",
                            15.0,
                            p.text_primary,
                        ));
                        ui.add_space(8.0);
                        for g in &s3.equity_and_liabilities {
                            schedule_group_block(ui, g, p);
                        }
                        ui.separator();
                        pair_total_row(
                            ui,
                            "Total Equity & Liabilities",
                            s3.total_equity_and_liabilities,
                            p.text_primary,
                        );
                    });

                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(14))
                    .show(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semibold_text("Part I — Assets", 15.0, p.text_primary));
                        ui.add_space(8.0);
                        for g in &s3.assets {
                            schedule_group_block(ui, g, p);
                        }
                        ui.separator();
                        pair_total_row(ui, "Total Assets", s3.total_assets, p.accent);
                    });
            });

            ui.add_space(12.0);
            egui::Frame::new()
                .fill(p.bg_card)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(semibold_text(
                        "Part II — Statement of Profit & Loss",
                        15.0,
                        p.text_primary,
                    ));
                    ui.add_space(8.0);
                    for g in &s3.revenue {
                        schedule_group_block(ui, g, p);
                    }
                    pair_total_row(ui, "Total Revenue", s3.total_revenue, p.inflow);
                    ui.add_space(8.0);
                    for g in &s3.expenses {
                        schedule_group_block(ui, g, p);
                    }
                    pair_total_row(ui, "Total Expenses", s3.total_expenses, p.outflow);
                    ui.separator();
                    pair_total_row(
                        ui,
                        "Profit before Tax",
                        s3.profit_before_tax,
                        if s3.profit_before_tax >= Decimal::ZERO {
                            p.inflow
                        } else {
                            p.outflow
                        },
                    );
                });
        });
}

fn schedule_group_block(
    ui: &mut egui::Ui,
    g: &counts_core::ScheduleGroup,
    p: Palette,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  {}", g.code, g.heading)).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format_inr(g.total))
                    .strong()
                    .monospace()
                    .color(p.text_primary),
            );
        });
    });
    for l in &g.lines {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(
                RichText::new(format!("{} — {}", l.code, l.name))
                    .size(12.0)
                    .color(p.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format_inr(l.amount))
                        .size(12.0)
                        .monospace()
                        .color(p.text_muted),
                );
            });
        });
    }
    ui.add_space(4.0);
}

pub fn show_cash_flow(ui: &mut egui::Ui, bundle: &FinancialReportsBundle, p: Palette) {
    let cf = &bundle.cash_flow;

    ui.columns(4, |cols| {
        fin_kpi(
            &mut cols[0],
            "Operating (A)",
            &format_inr(cf.net_operating),
            if cf.net_operating >= Decimal::ZERO {
                p.inflow
            } else {
                p.outflow
            },
            p,
        );
        fin_kpi(
            &mut cols[1],
            "Investing (B)",
            &format_inr(cf.net_investing),
            p.text_primary,
            p,
        );
        fin_kpi(
            &mut cols[2],
            "Financing (C)",
            &format_inr(cf.net_financing),
            p.text_primary,
            p,
        );
        fin_kpi(
            &mut cols[3],
            "Closing Cash & Bank",
            &format_inr(cf.closing_cash),
            p.accent,
            p,
        );
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(p.bg_card)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(semibold_text(
                        "Cash Flow Statement (AS-3 Indirect Method)",
                        15.0,
                        p.text_primary,
                    ));
                    ui.add_space(10.0);

                    cash_flow_section(
                        ui,
                        "A. Cash Flow from Operating Activities",
                        &cf.operating_lines,
                        "Net Cash from Operating Activities (A)",
                        cf.net_operating,
                        p,
                    );
                    ui.add_space(8.0);
                    cash_flow_section(
                        ui,
                        "B. Cash Flow from Investing Activities",
                        &cf.investing_lines,
                        "Net Cash from Investing Activities (B)",
                        cf.net_investing,
                        p,
                    );
                    ui.add_space(8.0);
                    cash_flow_section(
                        ui,
                        "C. Cash Flow from Financing Activities",
                        &cf.financing_lines,
                        "Net Cash from Financing Activities (C)",
                        cf.net_financing,
                        p,
                    );
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    pair_total_row(
                        ui,
                        "Net Increase / (Decrease) in Cash (A + B + C)",
                        cf.net_change_in_cash,
                        p.text_primary,
                    );
                    pair_total_row(
                        ui,
                        "Opening Cash & Bank",
                        cf.opening_cash,
                        p.text_muted,
                    );
                    pair_total_row(ui, "Closing Cash & Bank", cf.closing_cash, p.accent);
                });
        });
}

fn cash_flow_section(
    ui: &mut egui::Ui,
    title: &str,
    lines: &[counts_core::CashFlowLine],
    total_label: &str,
    total: Decimal,
    p: Palette,
) {
    ui.label(RichText::new(title).strong().color(p.text_primary));
    ui.add_space(4.0);
    if lines.is_empty() {
        ui.label(RichText::new("  No activity in period").size(12.0).color(p.text_muted));
    } else {
        for l in lines {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(&l.label).size(12.5).color(p.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format_inr(l.amount))
                            .size(12.5)
                            .monospace()
                            .color(p.text_primary),
                    );
                });
            });
        }
    }
    pair_total_row(
        ui,
        total_label,
        total,
        if total >= Decimal::ZERO {
            p.inflow
        } else {
            p.outflow
        },
    );
}

