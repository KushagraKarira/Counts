use super::*;

/// Renders a multi-page Daily Purchase & Sale Summary Report PDF (`admin` & `root` only).
pub fn render_day_summary_pdf(
    firm: &Firm,
    report: &DaySummaryReport,
    size: PageSize,
) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 32.0 } else { 22.0 };
    let usable = w - 2.0 * margin;
    let row_h = 16.5;
    let s = &report.summary;

    // Flatten sections into drawable entries so pagination is exact across Purchases, Sales, and Commodities.
    enum Item<'a> {
        Section(&'static str),
        TradeHeader(&'static str),
        Trade(&'a DayTradeRow),
        Empty(&'static str),
        CommodityHeader,
        Commodity(&'a counts_core::CommodityDayRow),
        CashRecap,
    }

    let mut items: Vec<Item<'_>> = Vec::new();
    items.push(Item::Section("ALL PURCHASES (INWARD — DIRECT + COMMISSION SELLER)"));
    items.push(Item::TradeHeader("Seller / Vendor"));
    if report.purchases.is_empty() {
        items.push(Item::Empty("No purchases recorded for this date."));
    } else {
        for r in &report.purchases {
            items.push(Item::Trade(r));
        }
    }

    items.push(Item::Section("ALL SALES (OUTWARD — DIRECT + COMMISSION BUYER)"));
    items.push(Item::TradeHeader("Buyer / Customer"));
    if report.sales.is_empty() {
        items.push(Item::Empty("No sales recorded for this date."));
    } else {
        for r in &report.sales {
            items.push(Item::Trade(r));
        }
    }

    items.push(Item::Section("COMMODITY BREAKDOWN (POSTED TRADES)"));
    items.push(Item::CommodityHeader);
    if report.commodities.is_empty() {
        items.push(Item::Empty("No commodities traded on this date."));
    } else {
        for cm in &report.commodities {
            items.push(Item::Commodity(cm));
        }
    }
    items.push(Item::CashRecap);

    let mut pages = Vec::new();
    let mut idx = 0usize;
    let mut page_num = 1usize;

    loop {
        let mut c = Canvas::new(w, h);
        let mut y = h - margin;

        c.text_bold(margin, y - 12.0, 14.0, &firm.name);
        c.text_right_bold(
            w - margin,
            y - 12.0,
            10.5,
            &format!("DAY SUMMARY  |  {}", report.date.format("%d-%m-%Y")),
        );
        y -= 23.0;
        if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
            c.text(margin, y - 6.0, 8.2, m);
        }
        c.text_right(
            w - margin,
            y - 6.0,
            7.8,
            &format!(
                "Voided Bills: {}  |  Crates Today: +{} / -{} (Pending: {})",
                s.voided_trade_count, s.crates_issued, s.crates_returned, s.crates_pending_total
            ),
        );
        y -= 11.0;
        c.line(margin, y, w - margin, y, 0.9);
        y -= 10.0;

        if page_num == 1 {
            let box_w = usable / 4.0;
            let cards = [
                (
                    "Total Purchases (Inward)",
                    format!("Rs. {}", format_inr_plain(s.total_purchase_value)),
                ),
                (
                    "Total Sales (Outward)",
                    format!("Rs. {}", format_inr_plain(s.total_sale_value)),
                ),
                (
                    "Commission Spread",
                    format!("Rs. {}", format_inr_plain(s.patti_commission_spread)),
                ),
                (
                    "Cash/Bank Closing",
                    format!("Rs. {}", format_inr_plain(s.closing_balance)),
                ),
            ];
            for (i, (label, val)) in cards.iter().enumerate() {
                let x = margin + i as f32 * box_w;
                c.filled_rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.95);
                c.rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.5);
                c.text(x + 5.0, y - 12.0, 7.2, label);
                c.text_bold(x + 5.0, y - 26.0, 8.4, val);
            }
            y -= 42.0;
        }

        while idx < items.len() {
            let needed = match items[idx] {
                Item::Section(_) => 24.0,
                Item::CashRecap => 46.0,
                _ => row_h,
            };
            if y - needed < margin + 24.0 {
                break;
            }
            let item = &items[idx];
            idx += 1;

            match item {
                Item::Section(title) => {
                    y -= 6.0;
                    c.text_bold(margin, y - 10.0, 8.4, title);
                    y -= 15.0;
                }
                Item::TradeHeader(party_label) => {
                    c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
                    c.rect(margin, y - row_h, usable, row_h, 0.5);
                    c.text_bold(margin + 3.0, y - 11.0, 7.2, "Bill No");
                    c.text_bold(margin + usable * 0.13, y - 11.0, 7.2, "Mode");
                    c.text_bold(margin + usable * 0.24, y - 11.0, 7.2, party_label);
                    c.text_bold(margin + usable * 0.48, y - 11.0, 7.2, "Items (Pkg)");
                    c.text_right_bold(margin + usable * 0.77, y - 11.0, 7.2, "Gross");
                    c.text_right_bold(margin + usable * 0.87, y - 11.0, 7.2, "Chg");
                    c.text_right_bold(w - margin - 3.0, y - 11.0, 7.2, "Net (Rs)");
                    y -= row_h;
                }
                Item::Trade(r) => {
                    c.rect(margin, y - row_h, usable, row_h, 0.3);
                    let max_party = if size == PageSize::A4 { 22 } else { 14 };
                    let max_items = if size == PageSize::A4 { 26 } else { 15 };
                    let mut bill_lbl = r.bill_no.clone();
                    if r.status == TradeStatus::Voided {
                        bill_lbl.push_str(" [V]");
                    }
                    c.text(margin + 3.0, y - 11.0, 7.0, &bill_lbl);
                    c.text(margin + usable * 0.13, y - 11.0, 7.0, r.trade_mode.short_label());
                    c.text(
                        margin + usable * 0.24,
                        y - 11.0,
                        7.0,
                        &truncate(&r.party_name, max_party),
                    );
                    c.text(
                        margin + usable * 0.48,
                        y - 11.0,
                        6.8,
                        &truncate(&r.items_summary, max_items),
                    );
                    c.text_right(
                        margin + usable * 0.77,
                        y - 11.0,
                        7.0,
                        &format_inr_plain(r.gross_amount),
                    );
                    c.text_right(
                        margin + usable * 0.87,
                        y - 11.0,
                        7.0,
                        &format_inr_plain(r.charges_amount),
                    );
                    c.text_right_bold(
                        w - margin - 3.0,
                        y - 11.0,
                        7.0,
                        &format_inr_plain(r.net_amount),
                    );
                    y -= row_h;
                }
                Item::Empty(msg) => {
                    c.rect(margin, y - row_h, usable, row_h, 0.3);
                    c.text(margin + 6.0, y - 11.0, 7.5, msg);
                    y -= row_h;
                }
                Item::CommodityHeader => {
                    c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
                    c.rect(margin, y - row_h, usable, row_h, 0.5);
                    c.text_bold(margin + 3.0, y - 11.0, 7.2, "Commodity");
                    c.text_right_bold(margin + usable * 0.36, y - 11.0, 7.2, "Pur. Pkg");
                    c.text_right_bold(margin + usable * 0.54, y - 11.0, 7.2, "Pur. Amt (Rs)");
                    c.text_right_bold(margin + usable * 0.68, y - 11.0, 7.2, "Sale Pkg");
                    c.text_right_bold(margin + usable * 0.88, y - 11.0, 7.2, "Sale Amt (Rs)");
                    c.text_right_bold(w - margin - 3.0, y - 11.0, 7.2, "Lots");
                    y -= row_h;
                }
                Item::Commodity(cm) => {
                    c.rect(margin, y - row_h, usable, row_h, 0.3);
                    c.text(margin + 3.0, y - 11.0, 7.0, &truncate(&cm.commodity_name, 22));
                    c.text_right(
                        margin + usable * 0.36,
                        y - 11.0,
                        7.0,
                        &cm.purchase_pkgs.to_string(),
                    );
                    c.text_right(
                        margin + usable * 0.54,
                        y - 11.0,
                        7.0,
                        &format_inr_plain(cm.purchase_amount),
                    );
                    c.text_right(
                        margin + usable * 0.68,
                        y - 11.0,
                        7.0,
                        &cm.sale_pkgs.to_string(),
                    );
                    c.text_right(
                        margin + usable * 0.88,
                        y - 11.0,
                        7.0,
                        &format_inr_plain(cm.sale_amount),
                    );
                    c.text_right(w - margin - 3.0, y - 11.0, 7.0, &cm.lot_count.to_string());
                    y -= row_h;
                }
                Item::CashRecap => {
                    y -= 6.0;
                    c.filled_rect(margin, y - 34.0, usable, 34.0, 0.96);
                    c.rect(margin, y - 34.0, usable, 34.0, 0.5);
                    c.text_bold(
                        margin + 6.0,
                        y - 13.0,
                        7.5,
                        &format!(
                            "Cash Recap:  Opening Rs. {}  |  Receipts +Rs. {}  |  Payments -Rs. {}  |  Advances -Rs. {}  |  Closing Rs. {}",
                            format_inr_plain(s.opening_balance),
                            format_inr_plain(s.total_receipts),
                            format_inr_plain(s.total_payments),
                            format_inr_plain(s.total_advances),
                            format_inr_plain(s.closing_balance),
                        ),
                    );
                    c.text(
                        margin + 6.0,
                        y - 26.0,
                        7.2,
                        &format!(
                            "Net by Mode: Cash Rs. {}  |  UPI Rs. {}  |  Bank Rs. {}   •   Direct Spread: Rs. {}   •   Comm. Spread: Rs. {}",
                            format_inr_plain(s.cash_net),
                            format_inr_plain(s.upi_net),
                            format_inr_plain(s.bank_net),
                            format_inr_plain(s.direct_trade_spread),
                            format_inr_plain(s.patti_commission_spread),
                        ),
                    );
                    y -= 38.0;
                }
            }
        }

        c.text(
            margin,
            margin + 6.0,
            7.2,
            &format!("Counts by Kushagra Karira  |  Page {page_num}"),
        );
        c.text_right(
            w - margin,
            margin + 6.0,
            7.2,
            &format!(
                "Purchases: Rs. {}  |  Sales: Rs. {}",
                format_inr_plain(s.total_purchase_value),
                format_inr_plain(s.total_sale_value)
            ),
        );

        pages.push(c.finish());
        if idx >= items.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinancialPdfKind {
    ProfitAndLoss,
    BalanceSheet,
    ScheduleIii,
    CashFlow,
    TrialBalance,
    ExpenseBreakdown,
}

/// Renders an Overdue Ageing Report PDF (`Receivables`, `Payables`, or both).
pub fn render_ageing_pdf(
    firm: &Firm,
    report: &AgeingReport,
    side_filter: Option<BillSide>,
    size: PageSize,
) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 32.0 } else { 22.0 };
    let usable = w - 2.0 * margin;
    let row_h = 15.5;
    let s = &report.summary;

    enum Item<'a> {
        Section(&'static str),
        Header,
        Row(&'a counts_core::PartyAgeingRow),
        Empty(&'static str),
    }

    let mut items: Vec<Item<'_>> = Vec::new();
    if side_filter != Some(BillSide::Payable) {
        items.push(Item::Section("RECEIVABLES AGEING (CUSTOMERS)"));
        items.push(Item::Header);
        if report.receivable_parties.is_empty() {
            items.push(Item::Empty("No open customer bills."));
        } else {
            for r in &report.receivable_parties {
                items.push(Item::Row(r));
            }
        }
    }
    if side_filter != Some(BillSide::Receivable) {
        items.push(Item::Section("PAYABLES AGEING (SUPPLIERS / FARMERS)"));
        items.push(Item::Header);
        if report.payable_parties.is_empty() {
            items.push(Item::Empty("No open supplier bills."));
        } else {
            for r in &report.payable_parties {
                items.push(Item::Row(r));
            }
        }
    }

    let c_name = margin + 4.0;
    let c_0_7 = margin + usable * 0.41;
    let c_8_15 = margin + usable * 0.53;
    let c_16_30 = margin + usable * 0.65;
    let c_31_60 = margin + usable * 0.77;
    let c_60 = margin + usable * 0.88;
    let c_tot = w - margin - 4.0;

    let mut pages = Vec::new();
    let mut idx = 0usize;
    let mut page_num = 1usize;

    loop {
        let mut c = Canvas::new(w, h);
        c.text_bold(margin, h - margin - 14.0, 14.0, &firm.name);
        c.text_right_bold(
            w - margin,
            h - margin - 14.0,
            10.5,
            "OVERDUE AGEING REPORT",
        );
        c.text(
            margin,
            h - margin - 27.0,
            8.0,
            &format!(
                "As of {}  |  Receivables: Rs. {} ({} bills)  |  Payables: Rs. {} ({} bills)  |  Page {}",
                report.as_of_date.format("%d-%m-%Y"),
                format_inr_plain(s.total_receivable),
                s.open_receivable_bills,
                format_inr_plain(s.total_payable),
                s.open_payable_bills,
                page_num
            ),
        );
        c.line(margin, h - margin - 34.0, w - margin, h - margin - 34.0, 0.8);

        let mut y = h - margin - 52.0;
        let floor_y = margin + 28.0;

        while idx < items.len() && y > floor_y {
            match &items[idx] {
                Item::Section(title) => {
                    if y - 34.0 < floor_y {
                        break;
                    }
                    c.text_bold(margin, y, 9.0, title);
                    y -= 14.0;
                }
                Item::Header => {
                    c.filled_rect(margin, y - 4.0, usable, row_h, 0.90);
                    c.text_bold(c_name, y, 7.2, "Party (Bills)");
                    c.text_right_bold(c_0_7, y, 7.0, "0-7d");
                    c.text_right_bold(c_8_15, y, 7.0, "8-15d");
                    c.text_right_bold(c_16_30, y, 7.0, "16-30d");
                    c.text_right_bold(c_31_60, y, 7.0, "31-60d");
                    c.text_right_bold(c_60, y, 7.0, "60+d");
                    c.text_right_bold(c_tot, y, 7.2, "Total Due");
                    y -= row_h;
                }
                Item::Empty(msg) => {
                    c.text(c_name, y, 7.6, msg);
                    y -= row_h;
                }
                Item::Row(r) => {
                    let label = format!(
                        "{} ({}, {}d)",
                        truncate(&r.party_name, 26),
                        r.open_bill_count,
                        r.max_age_days
                    );
                    c.text(c_name, y, 7.2, &label);
                    c.text_right(c_0_7, y, 7.0, &format_inr_plain(r.bucket_0_7));
                    c.text_right(c_8_15, y, 7.0, &format_inr_plain(r.bucket_8_15));
                    c.text_right(c_16_30, y, 7.0, &format_inr_plain(r.bucket_16_30));
                    c.text_right(c_31_60, y, 7.0, &format_inr_plain(r.bucket_31_60));
                    c.text_right(c_60, y, 7.0, &format_inr_plain(r.bucket_60_plus));
                    c.text_right_bold(c_tot, y, 7.2, &format_inr_plain(r.total_outstanding));
                    c.line(margin, y - 4.0, w - margin, y - 4.0, 0.25);
                    y -= row_h;
                }
            }
            idx += 1;
        }

        c.line(margin, margin + 16.0, w - margin, margin + 16.0, 0.5);
        c.text(
            margin,
            margin + 6.0,
            7.0,
            "Counts by Kushagra Karira",
        );
        pages.push(c.finish());
        if idx >= items.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

/// Renders Profit & Loss, Balance Sheet, Trial Balance, or Expense Breakdown PDF.
pub fn render_financial_report_pdf(
    firm: &Firm,
    bundle: &FinancialReportsBundle,
    kind: FinancialPdfKind,
    size: PageSize,
) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 32.0 } else { 22.0 };
    let usable = w - 2.0 * margin;
    let row_h = 16.0;

    let (title, subtitle) = match kind {
        FinancialPdfKind::ProfitAndLoss => (
            "PROFIT & LOSS STATEMENT",
            format!(
                "Period: {} to {}",
                bundle.from_date.format("%d-%m-%Y"),
                bundle.to_date.format("%d-%m-%Y")
            ),
        ),
        FinancialPdfKind::BalanceSheet => (
            "BALANCE SHEET",
            format!("As of {}", bundle.balance_sheet.as_of_date.format("%d-%m-%Y")),
        ),
        FinancialPdfKind::ScheduleIii => (
            "SCHEDULE III STATEMENTS",
            format!(
                "Period: {} to {}",
                bundle.from_date.format("%d-%m-%Y"),
                bundle.to_date.format("%d-%m-%Y")
            ),
        ),
        FinancialPdfKind::CashFlow => (
            "CASH FLOW STATEMENT (AS-3)",
            format!(
                "Period: {} to {}",
                bundle.from_date.format("%d-%m-%Y"),
                bundle.to_date.format("%d-%m-%Y")
            ),
        ),
        FinancialPdfKind::TrialBalance => (
            "TRIAL BALANCE",
            format!(
                "Period: {} to {}",
                bundle.from_date.format("%d-%m-%Y"),
                bundle.to_date.format("%d-%m-%Y")
            ),
        ),
        FinancialPdfKind::ExpenseBreakdown => (
            "EXPENSE BREAKDOWN REPORT",
            format!(
                "Period: {} to {}",
                bundle.from_date.format("%d-%m-%Y"),
                bundle.to_date.format("%d-%m-%Y")
            ),
        ),
    };

    enum Row<'a> {
        Section(&'static str),
        Pair { label: String, amount: String, bold: bool },
        TbHeader,
        TbLine(&'a counts_core::AccountBalanceRow),
        TbTotal,
        ExpHeader(&'static str),
        ExpLine(&'a counts_core::ExpenseBreakdownRow),
        Spacer,
    }

    let mut rows: Vec<Row<'_>> = Vec::new();
    match kind {
        FinancialPdfKind::ProfitAndLoss => {
            let pnl = &bundle.profit_and_loss;
            rows.push(Row::Section("INCOME"));
            for l in &pnl.income_lines {
                rows.push(Row::Pair {
                    label: format!("{}  {}", l.code, l.name),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            rows.push(Row::Pair {
                label: "Total Income".into(),
                amount: format!("Rs. {}", format_inr_plain(pnl.total_income)),
                bold: true,
            });
            rows.push(Row::Spacer);
            rows.push(Row::Section("DIRECT PURCHASES"));
            for l in &pnl.direct_purchase_lines {
                rows.push(Row::Pair {
                    label: format!("{}  {}", l.code, l.name),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            rows.push(Row::Pair {
                label: "Gross Profit (Income - Direct Purchases)".into(),
                amount: format!("Rs. {}", format_inr_plain(pnl.gross_profit)),
                bold: true,
            });
            rows.push(Row::Spacer);
            rows.push(Row::Section("OPERATING EXPENSES"));
            for l in &pnl.operating_expense_lines {
                rows.push(Row::Pair {
                    label: format!("{}  {}", l.code, l.name),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            rows.push(Row::Pair {
                label: "Total Operating Expenses".into(),
                amount: format!("Rs. {}", format_inr_plain(pnl.total_operating_expenses)),
                bold: true,
            });
            rows.push(Row::Spacer);
            rows.push(Row::Pair {
                label: if pnl.net_profit >= rust_decimal::Decimal::ZERO {
                    "NET PROFIT".into()
                } else {
                    "NET LOSS".into()
                },
                amount: format!("Rs. {}", format_inr_plain(pnl.net_profit)),
                bold: true,
            });
        }
        FinancialPdfKind::BalanceSheet => {
            let bs = &bundle.balance_sheet;
            rows.push(Row::Section("ASSETS"));
            for l in &bs.assets {
                rows.push(Row::Pair {
                    label: format!("{}  {}", l.code, l.name),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            rows.push(Row::Pair {
                label: "Total Assets".into(),
                amount: format!("Rs. {}", format_inr_plain(bs.total_assets)),
                bold: true,
            });
            rows.push(Row::Spacer);
            rows.push(Row::Section("LIABILITIES & EQUITY"));
            for l in &bs.liabilities {
                rows.push(Row::Pair {
                    label: format!("{}  {}", l.code, l.name),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            for l in &bs.equity {
                rows.push(Row::Pair {
                    label: format!("{}  {}", l.code, l.name),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            rows.push(Row::Pair {
                label: "Current / Retained Profit (Income - Expenses)".into(),
                amount: format!("Rs. {}", format_inr_plain(bs.retained_earnings)),
                bold: false,
            });
            rows.push(Row::Pair {
                label: "Total Liabilities & Equity".into(),
                amount: format!("Rs. {}", format_inr_plain(bs.total_liabilities_and_equity)),
                bold: true,
            });
            if bs.difference != rust_decimal::Decimal::ZERO {
                rows.push(Row::Pair {
                    label: "Opening Difference (Check Opening Balances)".into(),
                    amount: format!("Rs. {}", format_inr_plain(bs.difference)),
                    bold: true,
                });
            }
        }
        FinancialPdfKind::ScheduleIii => {
            let s3 = &bundle.schedule_iii;
            rows.push(Row::Section("PART I - BALANCE SHEET: EQUITY & LIABILITIES"));
            for g in &s3.equity_and_liabilities {
                rows.push(Row::Pair {
                    label: format!("{}  {}", g.code, g.heading),
                    amount: format!("Rs. {}", format_inr_plain(g.total)),
                    bold: true,
                });
                for l in &g.lines {
                    rows.push(Row::Pair {
                        label: format!("    {} - {}", l.code, l.name),
                        amount: format!("Rs. {}", format_inr_plain(l.amount)),
                        bold: false,
                    });
                }
            }
            rows.push(Row::Pair {
                label: "Total Equity & Liabilities".into(),
                amount: format!("Rs. {}", format_inr_plain(s3.total_equity_and_liabilities)),
                bold: true,
            });
            rows.push(Row::Spacer);

            rows.push(Row::Section("PART I - BALANCE SHEET: ASSETS"));
            for g in &s3.assets {
                rows.push(Row::Pair {
                    label: format!("{}  {}", g.code, g.heading),
                    amount: format!("Rs. {}", format_inr_plain(g.total)),
                    bold: true,
                });
                for l in &g.lines {
                    rows.push(Row::Pair {
                        label: format!("    {} - {}", l.code, l.name),
                        amount: format!("Rs. {}", format_inr_plain(l.amount)),
                        bold: false,
                    });
                }
            }
            rows.push(Row::Pair {
                label: "Total Assets".into(),
                amount: format!("Rs. {}", format_inr_plain(s3.total_assets)),
                bold: true,
            });
            rows.push(Row::Spacer);

            rows.push(Row::Section("PART II - STATEMENT OF PROFIT & LOSS"));
            for g in &s3.revenue {
                rows.push(Row::Pair {
                    label: format!("{}  {}", g.code, g.heading),
                    amount: format!("Rs. {}", format_inr_plain(g.total)),
                    bold: true,
                });
            }
            rows.push(Row::Pair {
                label: "Total Revenue".into(),
                amount: format!("Rs. {}", format_inr_plain(s3.total_revenue)),
                bold: true,
            });
            for g in &s3.expenses {
                rows.push(Row::Pair {
                    label: format!("{}  {}", g.code, g.heading),
                    amount: format!("Rs. {}", format_inr_plain(g.total)),
                    bold: true,
                });
            }
            rows.push(Row::Pair {
                label: "Total Expenses".into(),
                amount: format!("Rs. {}", format_inr_plain(s3.total_expenses)),
                bold: true,
            });
            rows.push(Row::Pair {
                label: "Profit before Tax".into(),
                amount: format!("Rs. {}", format_inr_plain(s3.profit_before_tax)),
                bold: true,
            });
        }
        FinancialPdfKind::CashFlow => {
            let cf = &bundle.cash_flow;
            rows.push(Row::Section("A. CASH FLOW FROM OPERATING ACTIVITIES"));
            for l in &cf.operating_lines {
                rows.push(Row::Pair {
                    label: l.label.clone(),
                    amount: format!("Rs. {}", format_inr_plain(l.amount)),
                    bold: false,
                });
            }
            rows.push(Row::Pair {
                label: "Net Cash from Operating Activities (A)".into(),
                amount: format!("Rs. {}", format_inr_plain(cf.net_operating)),
                bold: true,
            });
            rows.push(Row::Spacer);

            rows.push(Row::Section("B. CASH FLOW FROM INVESTING ACTIVITIES"));
            if cf.investing_lines.is_empty() {
                rows.push(Row::Pair {
                    label: "No investing cash flows".into(),
                    amount: "Rs. 0.00".into(),
                    bold: false,
                });
            } else {
                for l in &cf.investing_lines {
                    rows.push(Row::Pair {
                        label: l.label.clone(),
                        amount: format!("Rs. {}", format_inr_plain(l.amount)),
                        bold: false,
                    });
                }
            }
            rows.push(Row::Pair {
                label: "Net Cash from Investing Activities (B)".into(),
                amount: format!("Rs. {}", format_inr_plain(cf.net_investing)),
                bold: true,
            });
            rows.push(Row::Spacer);

            rows.push(Row::Section("C. CASH FLOW FROM FINANCING ACTIVITIES"));
            if cf.financing_lines.is_empty() {
                rows.push(Row::Pair {
                    label: "No financing cash flows".into(),
                    amount: "Rs. 0.00".into(),
                    bold: false,
                });
            } else {
                for l in &cf.financing_lines {
                    rows.push(Row::Pair {
                        label: l.label.clone(),
                        amount: format!("Rs. {}", format_inr_plain(l.amount)),
                        bold: false,
                    });
                }
            }
            rows.push(Row::Pair {
                label: "Net Cash from Financing Activities (C)".into(),
                amount: format!("Rs. {}", format_inr_plain(cf.net_financing)),
                bold: true,
            });
            rows.push(Row::Spacer);

            rows.push(Row::Section("CASH & CASH EQUIVALENTS RECONCILIATION"));
            rows.push(Row::Pair {
                label: "Net Increase / (Decrease) in Cash (A + B + C)".into(),
                amount: format!("Rs. {}", format_inr_plain(cf.net_change_in_cash)),
                bold: true,
            });
            rows.push(Row::Pair {
                label: "Opening Cash & Bank".into(),
                amount: format!("Rs. {}", format_inr_plain(cf.opening_cash)),
                bold: false,
            });
            rows.push(Row::Pair {
                label: "Closing Cash & Bank".into(),
                amount: format!("Rs. {}", format_inr_plain(cf.closing_cash)),
                bold: true,
            });
        }
        FinancialPdfKind::TrialBalance => {
            rows.push(Row::TbHeader);
            for r in &bundle.trial_balance.rows {
                rows.push(Row::TbLine(r));
            }
            rows.push(Row::TbTotal);
        }
        FinancialPdfKind::ExpenseBreakdown => {
            let ex = &bundle.expense_breakdown;
            rows.push(Row::Section("BY EXPENSE ACCOUNT"));
            rows.push(Row::ExpHeader("Account"));
            for r in &ex.by_account {
                rows.push(Row::ExpLine(r));
            }
            rows.push(Row::Pair {
                label: "Total Operating Account Expenses".into(),
                amount: format!("Rs. {}", format_inr_plain(ex.total_account_expenses)),
                bold: true,
            });
            rows.push(Row::Spacer);
            rows.push(Row::Section("BY EXPENSE / TRANSPORTER PARTY"));
            rows.push(Row::ExpHeader("Party"));
            for r in &ex.by_party {
                rows.push(Row::ExpLine(r));
            }
            rows.push(Row::Pair {
                label: "Total Expense / Transporter Party Debits".into(),
                amount: format!("Rs. {}", format_inr_plain(ex.total_party_expenses)),
                bold: true,
            });
        }
    }

    let mut pages = Vec::new();
    let mut idx = 0usize;
    let mut page_num = 1usize;

    loop {
        let mut c = Canvas::new(w, h);
        c.text_bold(margin, h - margin - 14.0, 14.0, &firm.name);
        c.text_right_bold(w - margin, h - margin - 14.0, 10.5, title);
        c.text(
            margin,
            h - margin - 27.0,
            8.0,
            &format!("{subtitle}  |  Page {page_num}"),
        );
        c.line(margin, h - margin - 34.0, w - margin, h - margin - 34.0, 0.8);

        let mut y = h - margin - 52.0;
        let floor_y = margin + 28.0;

        while idx < rows.len() && y > floor_y {
            match &rows[idx] {
                Row::Spacer => {
                    y -= 8.0;
                }
                Row::Section(s) => {
                    c.filled_rect(margin, y - 4.0, usable, row_h, 0.90);
                    c.text_bold(margin + 4.0, y, 8.2, s);
                    y -= row_h + 2.0;
                }
                Row::Pair {
                    label,
                    amount,
                    bold,
                } => {
                    if *bold {
                        c.text_bold(margin + 4.0, y, 8.2, &truncate(label, 52));
                        c.text_right_bold(w - margin - 4.0, y, 8.2, amount);
                        c.line(margin, y - 4.0, w - margin, y - 4.0, 0.55);
                    } else {
                        c.text(margin + 8.0, y, 8.0, &truncate(label, 54));
                        c.text_right(w - margin - 4.0, y, 8.0, amount);
                        c.line(margin, y - 4.0, w - margin, y - 4.0, 0.2);
                    }
                    y -= row_h;
                }
                Row::TbHeader => {
                    c.filled_rect(margin, y - 4.0, usable, row_h, 0.90);
                    c.text_bold(margin + 4.0, y, 7.2, "Code / Account");
                    c.text_right_bold(margin + usable * 0.52, y, 7.0, "Open Dr/Cr");
                    c.text_right_bold(margin + usable * 0.68, y, 7.0, "Period Dr");
                    c.text_right_bold(margin + usable * 0.80, y, 7.0, "Period Cr");
                    c.text_right_bold(margin + usable * 0.90, y, 7.0, "Close Dr");
                    c.text_right_bold(w - margin - 4.0, y, 7.0, "Close Cr");
                    y -= row_h;
                }
                Row::TbLine(r) => {
                    let op = if r.opening_dr > rust_decimal::Decimal::ZERO {
                        format!("{} Dr", format_inr_plain(r.opening_dr))
                    } else if r.opening_cr > rust_decimal::Decimal::ZERO {
                        format!("{} Cr", format_inr_plain(r.opening_cr))
                    } else {
                        "-".into()
                    };
                    c.text(
                        margin + 4.0,
                        y,
                        7.0,
                        &truncate(&format!("{} {}", r.code, r.name), 30),
                    );
                    c.text_right(margin + usable * 0.52, y, 6.8, &op);
                    c.text_right(
                        margin + usable * 0.68,
                        y,
                        6.8,
                        &format_inr_plain(r.period_dr),
                    );
                    c.text_right(
                        margin + usable * 0.80,
                        y,
                        6.8,
                        &format_inr_plain(r.period_cr),
                    );
                    c.text_right(
                        margin + usable * 0.90,
                        y,
                        6.8,
                        &format_inr_plain(r.closing_dr),
                    );
                    c.text_right(
                        w - margin - 4.0,
                        y,
                        6.8,
                        &format_inr_plain(r.closing_cr),
                    );
                    c.line(margin, y - 4.0, w - margin, y - 4.0, 0.2);
                    y -= row_h;
                }
                Row::TbTotal => {
                    let tb = &bundle.trial_balance;
                    c.filled_rect(margin, y - 4.0, usable, row_h, 0.92);
                    c.text_bold(margin + 4.0, y, 7.4, "TOTAL");
                    c.text_right_bold(
                        margin + usable * 0.68,
                        y,
                        7.0,
                        &format_inr_plain(tb.total_period_dr),
                    );
                    c.text_right_bold(
                        margin + usable * 0.80,
                        y,
                        7.0,
                        &format_inr_plain(tb.total_period_cr),
                    );
                    c.text_right_bold(
                        margin + usable * 0.90,
                        y,
                        7.0,
                        &format_inr_plain(tb.total_closing_dr),
                    );
                    c.text_right_bold(
                        w - margin - 4.0,
                        y,
                        7.0,
                        &format_inr_plain(tb.total_closing_cr),
                    );
                    y -= row_h;
                }
                Row::ExpHeader(col) => {
                    c.filled_rect(margin, y - 4.0, usable, row_h, 0.90);
                    c.text_bold(margin + 4.0, y, 7.4, col);
                    c.text_right_bold(margin + usable * 0.65, y, 7.2, "Entries");
                    c.text_right_bold(margin + usable * 0.80, y, 7.2, "Share %");
                    c.text_right_bold(w - margin - 4.0, y, 7.2, "Amount");
                    y -= row_h;
                }
                Row::ExpLine(r) => {
                    c.text(margin + 4.0, y, 7.5, &truncate(&r.category, 36));
                    c.text_right(margin + usable * 0.65, y, 7.3, &r.entry_count.to_string());
                    c.text_right(
                        margin + usable * 0.80,
                        y,
                        7.3,
                        &format!("{}%", r.share_pct),
                    );
                    c.text_right(
                        w - margin - 4.0,
                        y,
                        7.5,
                        &format!("Rs. {}", format_inr_plain(r.amount)),
                    );
                    c.line(margin, y - 4.0, w - margin, y - 4.0, 0.2);
                    y -= row_h;
                }
            }
            idx += 1;
        }

        c.line(margin, margin + 16.0, w - margin, margin + 16.0, 0.5);
        c.text(
            margin,
            margin + 6.0,
            7.0,
            "Counts by Kushagra Karira",
        );
        pages.push(c.finish());
        if idx >= rows.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

