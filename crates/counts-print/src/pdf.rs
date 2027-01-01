use chrono::NaiveDate;
use counts_core::{
    AgeingReport, BatchRecord, BillSide, CashbookSummary, ChargeSide, CrateOverviewSummary,
    CreditNote, CreditNoteStatus, DaySummaryReport, DayTradeRow, Dispatch, DispatchStatus,
    FinancialReportsBundle, Firm, MisSummary, PartyCrateBalance, PartyStatement, Trade, TradeMode,
    TradeStatus, Voucher, VoucherStatus, VoucherType, amount_in_words_inr, format_balance_plain,
    format_inr_plain,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSize {
    A4,
    A5,
}

impl PageSize {
    /// Width and height in PDF points (1 pt = 1/72 inch).
    pub fn dims_pt(self) -> (f32, f32) {
        match self {
            Self::A4 => (595.28, 841.89),
            Self::A5 => (419.53, 595.28),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A5 => "A5",
        }
    }
}

/// Renders a single Cashbook voucher receipt/payment slip as a crisp vector PDF 1.4 document.
pub fn render_voucher_pdf(firm: &Firm, voucher: &Voucher, size: PageSize) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 40.0 } else { 28.0 };
    let mut c = Canvas::new(w, h);
    let mut y = h - margin;

    // Outer frame
    c.rect(margin - 8.0, margin - 8.0, w - 2.0 * (margin - 8.0), h - 2.0 * (margin - 8.0), 0.8);

    // Firm header
    c.text_bold(margin, y - 14.0, 15.0, &firm.name);
    c.text_right_bold(
        w - margin,
        y - 14.0,
        12.0,
        &voucher.voucher_type.label().to_uppercase(),
    );
    y -= 28.0;

    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y - 8.0, 9.5, m);
        y -= 13.0;
    }
    let meta = [
        firm.address.as_deref(),
        firm.city.as_deref(),
        firm.phone.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("  |  ");
    if !meta.is_empty() {
        c.text(margin, y - 8.0, 8.5, &meta);
        y -= 13.0;
    }

    y -= 6.0;
    c.line(margin, y, w - margin, y, 1.0);
    y -= 18.0;

    // Voucher details row
    c.text_bold(
        margin,
        y,
        10.0,
        &format!("Voucher No: {}", voucher.display_number()),
    );
    c.text_right(
        w - margin,
        y,
        10.0,
        &format!("Date: {}", voucher.voucher_date.format("%d-%m-%Y")),
    );
    y -= 18.0;

    c.text(
        margin,
        y,
        10.0,
        &format!("Payment Mode: {}", voucher.payment_mode.label()),
    );
    if let Some(ref r) = voucher.reference_no.as_deref().filter(|s| !s.is_empty()) {
        c.text_right(w - margin, y, 9.5, &format!("Ref: {r}"));
    }
    y -= 22.0;

    // Party & Narration box
    let box_h = 84.0;
    c.rect(margin, y - box_h, w - 2.0 * margin, box_h, 0.6);
    c.text_bold(margin + 10.0, y - 18.0, 9.5, "Party:");
    c.text(
        margin + 60.0,
        y - 18.0,
        10.5,
        voucher.party_name_snap.as_deref().unwrap_or("—"),
    );

    c.text_bold(margin + 10.0, y - 40.0, 9.5, "Particulars:");
    c.text(margin + 78.0, y - 40.0, 9.5, &truncate(&voucher.narration, 72));

    c.text_bold(margin + 10.0, y - 64.0, 9.5, "Status:");
    c.text(
        margin + 60.0,
        y - 64.0,
        9.5,
        if voucher.status == VoucherStatus::Voided {
            "VOIDED"
        } else {
            "Posted"
        },
    );
    y -= box_h + 24.0;

    // Highlighted amount band
    c.filled_rect(margin, y - 38.0, w - 2.0 * margin, 38.0, 0.93);
    c.rect(margin, y - 38.0, w - 2.0 * margin, 38.0, 0.9);
    c.text_bold(margin + 12.0, y - 24.0, 12.0, "TOTAL AMOUNT");
    c.text_right_bold(
        w - margin - 12.0,
        y - 24.0,
        14.0,
        &format!("Rs. {}", format_inr_plain(voucher.amount)),
    );
    y -= 58.0;

    c.text(
        margin,
        y,
        9.0,
        &format!("In Words: {}", amount_in_words_inr(voucher.amount)),
    );

    // Signatures at bottom
    let sig_y = margin + 40.0;
    c.line(margin, sig_y + 14.0, margin + 120.0, sig_y + 14.0, 0.6);
    c.text(margin, sig_y, 8.5, "Receiver's Signature");

    c.line(w - margin - 120.0, sig_y + 14.0, w - margin, sig_y + 14.0, 0.6);
    c.text_right(w - margin, sig_y, 8.5, "Authorised Signatory");

    c.text(
        margin,
        margin + 6.0,
        7.5,
        &format!(
            "Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Op: {}  |  Station: {}",
            voucher.created_by,
            voucher.workstation.as_deref().unwrap_or("-")
        ),
    );

    build_pdf(vec![c.finish()])
}

/// Renders a Daily Cashbook / Daybook Statement PDF (supports A4 or A5).
pub fn render_daybook_pdf(
    firm: &Firm,
    date: NaiveDate,
    summary: &CashbookSummary,
    vouchers: &[Voucher],
    size: PageSize,
) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 36.0 } else { 24.0 };
    let usable = w - 2.0 * margin;
    let row_h = 18.0;
    let mut pages = Vec::new();
    let mut idx = 0usize;
    let mut page_num = 1usize;

    loop {
        let mut c = Canvas::new(w, h);
        let mut y = h - margin;

        // Title bar
        c.text_bold(margin, y - 12.0, 14.0, &firm.name);
        c.text_right_bold(
            w - margin,
            y - 12.0,
            11.0,
            &format!("DAYBOOK  |  {}", date.format("%d-%m-%Y")),
        );
        y -= 24.0;
        if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
            c.text(margin, y - 6.0, 8.5, m);
            y -= 12.0;
        }
        c.line(margin, y, w - margin, y, 0.9);
        y -= 12.0;

        // Summary strip on page 1
        if page_num == 1 {
            let box_w = usable / 4.0;
            let cards = [
                ("Opening Bal.", format!("Rs. {}", format_inr_plain(summary.opening_balance))),
                ("Receipts (+)", format!("Rs. {}", format_inr_plain(summary.total_receipts))),
                (
                    "Payments/Adv. (-)",
                    format!(
                        "Rs. {}",
                        format_inr_plain(summary.total_payments + summary.total_advances)
                    ),
                ),
                ("Closing Bal.", format!("Rs. {}", format_inr_plain(summary.closing_balance))),
            ];
            for (i, (label, val)) in cards.iter().enumerate() {
                let x = margin + i as f32 * box_w;
                c.filled_rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.95);
                c.rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.5);
                c.text(x + 6.0, y - 12.0, 7.5, label);
                c.text_bold(x + 6.0, y - 26.0, 9.0, val);
            }
            y -= 48.0;
        }

        // Table header
        c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
        c.rect(margin, y - row_h, usable, row_h, 0.6);

        let col_no = margin + 4.0;
        let col_type = margin + usable * 0.14;
        let col_party = margin + usable * 0.27;
        let col_mode = margin + usable * 0.58;
        let col_in = margin + usable * 0.82;
        let col_out = w - margin - 4.0;

        c.text_bold(col_no, y - 12.0, 8.0, "Voucher");
        c.text_bold(col_type, y - 12.0, 8.0, "Type");
        c.text_bold(col_party, y - 12.0, 8.0, "Party / Narration");
        c.text_bold(col_mode, y - 12.0, 8.0, "Mode");
        c.text_right_bold(col_in, y - 12.0, 8.0, "Inflow (Rs)");
        c.text_right_bold(col_out, y - 12.0, 8.0, "Outflow (Rs)");
        y -= row_h;

        while idx < vouchers.len() && y - row_h > margin + 28.0 {
            let v = &vouchers[idx];
            idx += 1;

            c.rect(margin, y - row_h, usable, row_h, 0.3);
            let mut label = v
                .party_name_snap
                .as_deref()
                .unwrap_or("—")
                .to_string();
            if !v.narration.trim().is_empty() {
                label.push_str(&format!(" — {}", v.narration.trim()));
            }
            if v.status == VoucherStatus::Voided {
                label.push_str(" [VOID]");
            }

            c.text(col_no, y - 12.0, 7.8, &v.display_number());
            c.text(col_type, y - 12.0, 7.8, v.voucher_type.short_label());
            c.text(col_party, y - 12.0, 7.8, &truncate(&label, 34));
            c.text(col_mode, y - 12.0, 7.8, v.payment_mode.label());

            if v.status == VoucherStatus::Posted {
                match v.voucher_type {
                    VoucherType::Receipt => {
                        c.text_right(col_in, y - 12.0, 7.8, &format_inr_plain(v.amount));
                    }
                    VoucherType::Payment | VoucherType::AdvanceUdhaar => {
                        c.text_right(col_out, y - 12.0, 7.8, &format_inr_plain(v.amount));
                    }
                    VoucherType::Contra | VoucherType::Journal => {
                        c.text_right(col_out, y - 12.0, 7.8, "(contra)");
                    }
                }
            }
            y -= row_h;
        }

        if vouchers.is_empty() && page_num == 1 {
            c.text(margin + 10.0, y - 16.0, 9.0, "No entries recorded for this date.");
        }

        // Footer
        c.text(
            margin,
            margin + 6.0,
            7.5,
            &format!("Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Page {page_num}"),
        );
        c.text_right(
            w - margin,
            margin + 6.0,
            7.5,
            &format!(
                "Cash Net: Rs. {}  |  UPI Net: Rs. {}  |  Bank Net: Rs. {}",
                format_inr_plain(summary.cash_net),
                format_inr_plain(summary.upi_net),
                format_inr_plain(summary.bank_net)
            ),
        );

        pages.push(c.finish());
        if idx >= vouchers.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

/// Renders a multi-page Ledger Statement PDF (supports A4 or A5).
/// Supports filtering to Purchase & Sale bills only and expanding line-item details & notes.
pub fn render_party_statement_pdf(
    firm: &Firm,
    statement: &PartyStatement,
    only_purchase_sale: bool,
    detailed: bool,
    size: PageSize,
) -> Vec<u8> {
    let view_stmt = statement.filtered(only_purchase_sale);
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 36.0 } else { 24.0 };
    let usable = w - 2.0 * margin;
    let row_h = 18.0;
    let detail_h = 12.5;
    let mut pages = Vec::new();
    let mut idx = 0usize;
    let mut page_num = 1usize;

    let party = &view_stmt.party;
    let date_range = format!(
        "{} to {}",
        view_stmt.from_date.format("%d-%m-%Y"),
        view_stmt.to_date.format("%d-%m-%Y")
    );
    let title = if only_purchase_sale {
        "PURCHASE & SALE LEDGER"
    } else {
        "LEDGER STATEMENT"
    };

    loop {
        let mut c = Canvas::new(w, h);
        let mut y = h - margin;

        // Header
        c.text_bold(margin, y - 12.0, 14.0, &firm.name);
        c.text_right_bold(w - margin, y - 12.0, 10.5, title);
        y -= 24.0;
        let sub = if detailed {
            format!("Period: {date_range}  |  Detailed View")
        } else {
            format!("Period: {date_range}  |  Summary View")
        };
        c.text(margin, y - 6.0, 8.5, &sub);
        if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
            c.text_right(w - margin, y - 6.0, 8.5, m);
        }
        y -= 12.0;
        c.line(margin, y, w - margin, y, 0.9);
        y -= 12.0;

        if page_num == 1 {
            // Party info box
            let info_h = 36.0;
            c.rect(margin, y - info_h, usable, info_h, 0.5);
            c.text_bold(
                margin + 8.0,
                y - 14.0,
                10.5,
                &format!("{} ({})", party.name, party.party_type.label()),
            );
            let meta = [
                party.village_or_city.as_deref(),
                party.phone.as_deref(),
                party.gstin.as_deref(),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  |  ");
            if !meta.is_empty() {
                c.text(margin + 8.0, y - 27.0, 8.2, &truncate(&meta, 75));
            }
            if let Some(limit) = party.credit_limit {
                c.text_right(
                    w - margin - 8.0,
                    y - 14.0,
                    8.2,
                    &format!("Credit Limit: Rs. {}", format_inr_plain(limit)),
                );
            }
            y -= info_h + 10.0;

            // Summary KPI boxes
            let box_w = usable / 4.0;
            let cards = [
                (
                    "Opening Bal.",
                    format!(
                        "Rs. {}",
                        format_balance_plain(view_stmt.opening_balance, view_stmt.opening_side)
                    ),
                ),
                (
                    "Total Debit (Dr)",
                    format!("Rs. {}", format_inr_plain(view_stmt.total_debit)),
                ),
                (
                    "Total Credit (Cr)",
                    format!("Rs. {}", format_inr_plain(view_stmt.total_credit)),
                ),
                (
                    "Closing Bal.",
                    format!(
                        "Rs. {}",
                        format_balance_plain(view_stmt.closing_balance, view_stmt.closing_side)
                    ),
                ),
            ];
            for (i, (label, val)) in cards.iter().enumerate() {
                let x = margin + i as f32 * box_w;
                c.filled_rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.95);
                c.rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.5);
                c.text(x + 6.0, y - 12.0, 7.5, label);
                c.text_bold(x + 6.0, y - 26.0, 8.6, val);
            }
            y -= 46.0;
        }

        // Table header
        c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
        c.rect(margin, y - row_h, usable, row_h, 0.6);

        let col_date = margin + 4.0;
        let col_no = margin + usable * 0.13;
        let col_part = margin + usable * 0.25;
        let col_dr = margin + usable * 0.68;
        let col_cr = margin + usable * 0.82;
        let col_bal = w - margin - 4.0;

        c.text_bold(col_date, y - 12.0, 7.8, "Date");
        c.text_bold(col_no, y - 12.0, 7.8, "Ref No");
        c.text_bold(col_part, y - 12.0, 7.8, "Particulars / Mode");
        c.text_right_bold(col_dr, y - 12.0, 7.8, "Debit (Rs)");
        c.text_right_bold(col_cr, y - 12.0, 7.8, "Credit (Rs)");
        c.text_right_bold(col_bal, y - 12.0, 7.8, "Balance");
        y -= row_h;

        while idx < view_stmt.rows.len() {
            let row = &view_stmt.rows[idx];
            let mut extra_lines: Vec<String> = Vec::new();
            if detailed {
                if let Some(ref td) = row.trade_details {
                    for line in &td.lines {
                        let wt = if line.net_weight > rust_decimal::Decimal::ZERO {
                            format!("{} kg", line.net_weight.normalize())
                        } else {
                            "-".into()
                        };
                        let lot = line
                            .lot_no
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .map(|l| format!(" [{l}]"))
                            .unwrap_or_default();
                        extra_lines.push(format!(
                            "  - {}{lot}: {} pkg | {wt} @ Rs. {} = Rs. {}",
                            line.commodity_name,
                            line.bags_or_crates,
                            format_inr_plain(line.rate),
                            format_inr_plain(line.amount),
                        ));
                    }
                    if !td.charges.is_empty() {
                        let ch_txt = td
                            .charges
                            .iter()
                            .map(|ch| format!("{}: Rs. {}", ch.label, format_inr_plain(ch.amount)))
                            .collect::<Vec<_>>()
                            .join("  |  ");
                        extra_lines.push(format!("  Charges: {ch_txt}"));
                    }
                }
                if !row.notes.trim().is_empty() {
                    extra_lines.push(format!("  Note: {}", row.notes.trim()));
                }
            }

            let block_h = row_h + extra_lines.len() as f32 * detail_h;
            if y - block_h < margin + 28.0 && y < h - margin - 120.0 {
                break;
            }
            idx += 1;

            c.filled_rect(margin, y - block_h, usable, block_h, 1.0);
            c.rect(margin, y - block_h, usable, block_h, 0.3);
            let mut desc = if let Some(ref td) = row.trade_details {
                td.trade_mode.label().to_string()
            } else {
                format!(
                    "{} ({})",
                    row.voucher_type.short_label(),
                    row.payment_mode.label()
                )
            };
            if !row.narration.trim().is_empty() {
                desc.push_str(&format!(" - {}", row.narration.trim()));
            }
            if row.status == VoucherStatus::Voided {
                desc.push_str(" [VOID]");
            }

            c.text(col_date, y - 12.0, 7.5, &row.date.format("%d-%m-%Y").to_string());
            c.text(col_no, y - 12.0, 7.5, &row.voucher_no);
            let max_desc = if size == PageSize::A4 { 38 } else { 22 };
            c.text(col_part, y - 12.0, 7.5, &truncate(&desc, max_desc));

            if row.status == VoucherStatus::Posted {
                if row.debit > rust_decimal::Decimal::ZERO {
                    c.text_right(col_dr, y - 12.0, 7.5, &format_inr_plain(row.debit));
                }
                if row.credit > rust_decimal::Decimal::ZERO {
                    c.text_right(col_cr, y - 12.0, 7.5, &format_inr_plain(row.credit));
                }
            }
            c.text_right(
                col_bal,
                y - 12.0,
                7.4,
                &format_balance_plain(row.running_balance, row.running_side),
            );

            let mut dy = y - row_h;
            for dl in &extra_lines {
                let max_dl = if size == PageSize::A4 { 82 } else { 52 };
                c.text(col_part, dy - 8.5, 6.7, &truncate(dl, max_dl));
                dy -= detail_h;
            }
            y -= block_h;
        }

        if view_stmt.rows.is_empty() && page_num == 1 {
            c.text(
                margin + 10.0,
                y - 16.0,
                9.0,
                "No transactions in the selected date range.",
            );
        }

        // Footer
        c.text(
            margin,
            margin + 6.0,
            7.5,
            &format!("Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Page {page_num}"),
        );
        c.text_right(
            w - margin,
            margin + 6.0,
            7.5,
            &format!(
                "Closing: Rs. {}",
                format_balance_plain(view_stmt.closing_balance, view_stmt.closing_side)
            ),
        );

        pages.push(c.finish());
        if idx >= view_stmt.rows.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

/// Renders a Commission Agency Patti, Direct Purchase Bill, or Direct Sale Invoice PDF (A4 or A5).
pub fn render_trade_pdf(firm: &Firm, trade: &Trade, size: PageSize) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 38.0 } else { 24.0 };
    let usable = w - 2.0 * margin;
    let totals = trade.totals();
    let mut c = Canvas::new(w, h);
    let mut y = h - margin;

    c.rect(margin - 6.0, margin - 6.0, usable + 12.0, h - 2.0 * (margin - 6.0), 0.7);

    // Header
    c.text_bold(margin, y - 12.0, 14.5, &firm.name);
    c.text_right_bold(
        w - margin,
        y - 12.0,
        10.5,
        &trade.trade_mode.label().to_uppercase(),
    );
    y -= 24.0;
    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y - 6.0, 8.5, m);
    }
    if trade.status == TradeStatus::Voided {
        c.text_right_bold(w - margin, y - 6.0, 9.5, "VOIDED");
    }
    y -= 13.0;
    c.line(margin, y, w - margin, y, 0.9);
    y -= 16.0;

    // Bill metadata
    c.text_bold(margin, y, 9.5, &format!("Bill No: {}", trade.display_number()));
    c.text_right(
        w - margin,
        y,
        9.5,
        &format!("Date: {}", trade.trade_date.format("%d-%m-%Y")),
    );
    y -= 16.0;

    if let Some(ref s) = trade.seller_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y, 9.2, &format!("Seller / Farmer: {s}"));
        y -= 14.0;
    }
    if let Some(ref b) = trade.buyer_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y, 9.2, &format!("Buyer / Party: {b}"));
        y -= 14.0;
    }
    y -= 6.0;

    // Line items table
    let row_h = 18.0;
    c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
    c.rect(margin, y - row_h, usable, row_h, 0.6);

    let c_item = margin + 4.0;
    let c_bags = margin + usable * 0.43;
    let c_wt = margin + usable * 0.58;
    let c_rate = margin + usable * 0.77;
    let c_amt = w - margin - 4.0;

    c.text_bold(c_item, y - 12.0, 8.0, "Commodity / Lot");
    c.text_right_bold(c_bags, y - 12.0, 8.0, "Pkg");
    c.text_right_bold(c_wt, y - 12.0, 8.0, "Net Wt");
    c.text_right_bold(c_rate, y - 12.0, 8.0, "Rate (Rs)");
    c.text_right_bold(c_amt, y - 12.0, 8.0, "Amount (Rs)");
    y -= row_h;

    for line in &trade.lines {
        if y - row_h < margin + 150.0 {
            break;
        }
        c.rect(margin, y - row_h, usable, row_h, 0.3);
        let mut label = line.commodity_name.clone();
        if let Some(ref lot) = line.lot_no.as_deref().filter(|s| !s.is_empty()) {
            label.push_str(&format!(" [{lot}]"));
        }
        c.text(c_item, y - 12.0, 8.0, &truncate(&label, 28));
        c.text_right(c_bags, y - 12.0, 8.0, &line.bags_or_crates.to_string());
        let wt_str = if line.net_weight > rust_decimal::Decimal::ZERO {
            format!("{} kg", line.net_weight.normalize())
        } else {
            "-".into()
        };
        c.text_right(c_wt, y - 12.0, 8.0, &wt_str);
        c.text_right(c_rate, y - 12.0, 8.0, &format_inr_plain(line.rate));
        c.text_right(c_amt, y - 12.0, 8.0, &format_inr_plain(line.amount));
        y -= row_h;
    }

    y -= 10.0;
    // Totals & charges right column
    let label_x = margin + usable * 0.45;
    c.text_bold(label_x, y - 10.0, 9.0, "Gross Amount");
    c.text_right_bold(c_amt, y - 10.0, 9.0, &format!("Rs. {}", format_inr_plain(totals.gross_amount)));
    y -= 15.0;

    for ch in &trade.charges {
        if ch.side == ChargeSide::FirmExpense {
            continue;
        }
        let prefix = match ch.side {
            ChargeSide::DeductFromSeller => "(-) ",
            ChargeSide::AddToBuyer => "(+) ",
            ChargeSide::FirmExpense => "",
        };
        c.text(label_x, y - 10.0, 8.5, &format!("{prefix}{}", ch.label));
        c.text_right(c_amt, y - 10.0, 8.5, &format_inr_plain(ch.amount));
        y -= 13.0;
    }

    y -= 6.0;
    match trade.trade_mode {
        TradeMode::CommissionAgency => {
            c.filled_rect(label_x - 6.0, y - 22.0, w - margin - label_x + 6.0, 22.0, 0.93);
            c.rect(label_x - 6.0, y - 22.0, w - margin - label_x + 6.0, 22.0, 0.7);
            c.text_bold(label_x, y - 14.0, 9.5, "Net Payable to Seller");
            c.text_right_bold(c_amt, y - 14.0, 9.5, &format!("Rs. {}", format_inr_plain(totals.seller_net)));
            y -= 26.0;
            c.text_bold(label_x, y - 12.0, 9.0, "Total Buyer Bill");
            c.text_right_bold(c_amt, y - 12.0, 9.0, &format!("Rs. {}", format_inr_plain(totals.buyer_net)));
            y -= 20.0;
        }
        TradeMode::DirectPurchase => {
            c.filled_rect(label_x - 6.0, y - 22.0, w - margin - label_x + 6.0, 22.0, 0.93);
            c.rect(label_x - 6.0, y - 22.0, w - margin - label_x + 6.0, 22.0, 0.7);
            c.text_bold(label_x, y - 14.0, 9.5, "Net Payable");
            c.text_right_bold(c_amt, y - 14.0, 9.5, &format!("Rs. {}", format_inr_plain(totals.seller_net)));
            y -= 28.0;
        }
        TradeMode::DirectSale => {
            c.filled_rect(label_x - 6.0, y - 22.0, w - margin - label_x + 6.0, 22.0, 0.93);
            c.rect(label_x - 6.0, y - 22.0, w - margin - label_x + 6.0, 22.0, 0.7);
            c.text_bold(label_x, y - 14.0, 9.5, "Net Receivable");
            c.text_right_bold(c_amt, y - 14.0, 9.5, &format!("Rs. {}", format_inr_plain(totals.buyer_net)));
            y -= 28.0;
        }
    }

    c.text(
        margin,
        y,
        8.5,
        &format!("In Words: {}", truncate(&amount_in_words_inr(totals.net_amount), 82)),
    );
    if let Some(notes) = trade.notes.as_deref().filter(|s| !s.trim().is_empty()) {
        c.text(margin, y - 14.0, 8.2, &format!("Notes: {}", truncate(notes, 76)));
    }

    let sig_y = margin + 34.0;
    c.line(margin, sig_y + 12.0, margin + 115.0, sig_y + 12.0, 0.6);
    c.text(margin, sig_y, 8.0, "Party Signature");
    c.line(w - margin - 115.0, sig_y + 12.0, w - margin, sig_y + 12.0, 0.6);
    c.text_right(w - margin, sig_y, 8.0, "Authorised Signatory");

    c.text(
        margin,
        margin + 6.0,
        7.3,
        "Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits",
    );

    build_pdf(vec![c.finish()])
}

/// Renders a multi-page Crate / Box / Bardana Outstanding Balance PDF (A4 or A5).
pub fn render_crate_balance_pdf(
    firm: &Firm,
    as_of: NaiveDate,
    summary: &CrateOverviewSummary,
    balances: &[PartyCrateBalance],
    size: PageSize,
) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 36.0 } else { 24.0 };
    let usable = w - 2.0 * margin;
    let row_h = 18.0;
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
            10.0,
            &format!("CRATE & BOX REPORT  |  {}", as_of.format("%d-%m-%Y")),
        );
        y -= 24.0;
        if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
            c.text(margin, y - 6.0, 8.5, m);
            y -= 12.0;
        }
        c.line(margin, y, w - margin, y, 0.9);
        y -= 12.0;

        if page_num == 1 {
            let box_w = usable / 3.0;
            let cards = [
                ("Pending Empties Out", format!("{} pcs", summary.total_pending)),
                (
                    "Est. Deposit Held",
                    format!("Rs. {}", format_inr_plain(summary.total_deposit_value)),
                ),
                ("Parties Holding", summary.parties_holding.to_string()),
            ];
            for (i, (label, val)) in cards.iter().enumerate() {
                let x = margin + i as f32 * box_w;
                c.filled_rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.95);
                c.rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.5);
                c.text(x + 6.0, y - 12.0, 7.5, label);
                c.text_bold(x + 6.0, y - 26.0, 9.2, val);
            }
            y -= 46.0;
        }

        c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
        c.rect(margin, y - row_h, usable, row_h, 0.6);

        let c_party = margin + 4.0;
        let c_crate = margin + usable * 0.30;
        let c_iss = margin + usable * 0.60;
        let c_ret = margin + usable * 0.70;
        let c_pend = margin + usable * 0.82;
        let c_dep = w - margin - 4.0;

        c.text_bold(c_party, y - 12.0, 7.8, "Party");
        c.text_bold(c_crate, y - 12.0, 7.8, "Crate / Box / Bag");
        c.text_right_bold(c_iss, y - 12.0, 7.8, "Issued");
        c.text_right_bold(c_ret, y - 12.0, 7.8, "Ret.");
        c.text_right_bold(c_pend, y - 12.0, 7.8, "Pending");
        c.text_right_bold(c_dep, y - 12.0, 7.8, "Deposit (Rs)");
        y -= row_h;

        while idx < balances.len() && y - row_h > margin + 28.0 {
            let b = &balances[idx];
            idx += 1;

            c.rect(margin, y - row_h, usable, row_h, 0.3);
            c.text(c_party, y - 12.0, 7.6, &truncate(&b.party_name, 26));
            c.text(c_crate, y - 12.0, 7.6, &truncate(&b.crate_type_name, 22));
            c.text_right(c_iss, y - 12.0, 7.6, &b.issued_qty.to_string());
            c.text_right(c_ret, y - 12.0, 7.6, &b.returned_qty.to_string());
            c.text_right_bold(c_pend, y - 12.0, 7.6, &b.pending_qty.to_string());
            c.text_right(c_dep, y - 12.0, 7.6, &format_inr_plain(b.deposit_value));
            y -= row_h;
        }

        if balances.is_empty() && page_num == 1 {
            c.text(
                margin + 10.0,
                y - 16.0,
                9.0,
                "No pending crate or box balances recorded.",
            );
        }

        c.text(
            margin,
            margin + 6.0,
            7.5,
            &format!("Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Page {page_num}"),
        );
        c.text_right(
            w - margin,
            margin + 6.0,
            7.5,
            &format!(
                "Today: +{} issued / -{} returned",
                summary.issued_today, summary.returned_today
            ),
        );

        pages.push(c.finish());
        if idx >= balances.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

/// Renders a multi-page MIS Batch & Lot Tracking Report PDF (`admin` & `root` only).
pub fn render_mis_batches_pdf(
    firm: &Firm,
    from_date: NaiveDate,
    to_date: NaiveDate,
    summary: &MisSummary,
    batches: &[BatchRecord],
    size: PageSize,
) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 32.0 } else { 22.0 };
    let usable = w - 2.0 * margin;
    let row_h = 17.5;
    let mut pages = Vec::new();
    let mut idx = 0usize;
    let mut page_num = 1usize;

    let range_label = format!(
        "{} to {}",
        from_date.format("%d-%m-%Y"),
        to_date.format("%d-%m-%Y")
    );

    loop {
        let mut c = Canvas::new(w, h);
        let mut y = h - margin;

        c.text_bold(margin, y - 12.0, 14.0, &firm.name);
        c.text_right_bold(
            w - margin,
            y - 12.0,
            10.0,
            &format!("MIS BATCH REPORT  |  {range_label}"),
        );
        y -= 24.0;
        if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
            c.text(margin, y - 6.0, 8.2, m);
        }
        c.text_right(
            w - margin,
            y - 6.0,
            8.0,
            &format!(
                "Voided Bills: {}  |  Pending Crates: {} pcs",
                summary.voided_bills, summary.pending_crates
            ),
        );
        y -= 12.0;
        c.line(margin, y, w - margin, y, 0.9);
        y -= 12.0;

        if page_num == 1 {
            let box_w = usable / 4.0;
            let cards = [
                (
                    "Active Batches / Pkg",
                    format!("{}  ({} pkg)", summary.total_batches, summary.total_pkgs),
                ),
                (
                    "Total Net Weight",
                    format!("{} kg", summary.total_net_weight.normalize()),
                ),
                (
                    "Commission / Charges",
                    format!(
                        "Rs. {} / {}",
                        format_inr_plain(summary.commission_gross),
                        format_inr_plain(summary.total_charges_arhat)
                    ),
                ),
                (
                    "Direct Sales / Pur.",
                    format!(
                        "Rs. {} / {}",
                        format_inr_plain(summary.direct_sales),
                        format_inr_plain(summary.direct_purchases)
                    ),
                ),
            ];
            for (i, (label, val)) in cards.iter().enumerate() {
                let x = margin + i as f32 * box_w;
                c.filled_rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.95);
                c.rect(x + 1.0, y - 34.0, box_w - 2.0, 34.0, 0.5);
                c.text(x + 5.0, y - 12.0, 7.2, label);
                c.text_bold(x + 5.0, y - 26.0, 8.0, val);
            }
            y -= 44.0;
        }

        c.filled_rect(margin, y - row_h, usable, row_h, 0.88);
        c.rect(margin, y - row_h, usable, row_h, 0.6);

        let c_bill = margin + 3.0;
        let c_date = margin + usable * 0.12;
        let c_lot = margin + usable * 0.23;
        let c_comm = margin + usable * 0.32;
        let c_party = margin + usable * 0.52;
        let c_pkg = margin + usable * 0.74;
        let c_wt = margin + usable * 0.85;
        let c_amt = w - margin - 3.0;

        c.text_bold(c_bill, y - 11.5, 7.2, "Bill No");
        c.text_bold(c_date, y - 11.5, 7.2, "Date");
        c.text_bold(c_lot, y - 11.5, 7.2, "Lot");
        c.text_bold(c_comm, y - 11.5, 7.2, "Commodity");
        c.text_bold(c_party, y - 11.5, 7.2, "Seller -> Buyer");
        c.text_right_bold(c_pkg, y - 11.5, 7.2, "Pkg");
        c.text_right_bold(c_wt, y - 11.5, 7.2, "Net Wt");
        c.text_right_bold(c_amt, y - 11.5, 7.2, "Amount (Rs)");
        y -= row_h;

        while idx < batches.len() && y - row_h > margin + 26.0 {
            let b = &batches[idx];
            idx += 1;

            c.rect(margin, y - row_h, usable, row_h, 0.3);
            let mut comm = b.commodity_name.clone();
            if b.status == TradeStatus::Voided {
                comm.push_str(" [VOID]");
            }
            let party_pair = format!(
                "{} -> {}",
                b.seller_name.as_deref().unwrap_or("JJ"),
                b.buyer_name.as_deref().unwrap_or("JJ")
            );
            let wt_str = if b.net_weight > rust_decimal::Decimal::ZERO {
                format!("{}", b.net_weight.normalize())
            } else {
                "-".into()
            };

            c.text(c_bill, y - 11.5, 6.9, &b.bill_no);
            c.text(c_date, y - 11.5, 6.9, &b.trade_date.format("%d-%m-%y").to_string());
            c.text(c_lot, y - 11.5, 6.9, b.lot_no.as_deref().unwrap_or("-"));
            let max_comm = if size == PageSize::A4 { 20 } else { 13 };
            let max_party = if size == PageSize::A4 { 22 } else { 14 };
            c.text(c_comm, y - 11.5, 6.9, &truncate(&comm, max_comm));
            c.text(c_party, y - 11.5, 6.9, &truncate(&party_pair, max_party));
            c.text_right(c_pkg, y - 11.5, 6.9, &b.bags_or_crates.to_string());
            c.text_right(c_wt, y - 11.5, 6.9, &wt_str);
            c.text_right(c_amt, y - 11.5, 6.9, &format_inr_plain(b.line_amount));
            y -= row_h;
        }

        if batches.is_empty() && page_num == 1 {
            c.text(
                margin + 10.0,
                y - 16.0,
                9.0,
                "No batch / lot records in the selected date range.",
            );
        }

        c.text(
            margin,
            margin + 6.0,
            7.2,
            &format!("Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Page {page_num}"),
        );
        c.text_right(
            w - margin,
            margin + 6.0,
            7.2,
            &format!(
                "Receivables Dr: Rs. {}  |  Payables Cr: Rs. {}",
                format_inr_plain(summary.total_receivables_dr),
                format_inr_plain(summary.total_payables_cr)
            ),
        );

        pages.push(c.finish());
        if idx >= batches.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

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
            &format!("Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Page {page_num}"),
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
            "Counts — JJ Fruits  |  Generated by Kushagra Karira (kushagrakarira.com)",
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
        TbRow(&'a counts_core::AccountBalanceRow),
        TbTotal,
        ExpHeader(&'static str),
        ExpRow(&'a counts_core::ExpenseBreakdownRow),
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
        FinancialPdfKind::TrialBalance => {
            rows.push(Row::TbHeader);
            for r in &bundle.trial_balance.rows {
                rows.push(Row::TbRow(r));
            }
            rows.push(Row::TbTotal);
        }
        FinancialPdfKind::ExpenseBreakdown => {
            let ex = &bundle.expense_breakdown;
            rows.push(Row::Section("BY EXPENSE ACCOUNT"));
            rows.push(Row::ExpHeader("Account"));
            for r in &ex.by_account {
                rows.push(Row::ExpRow(r));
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
                rows.push(Row::ExpRow(r));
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
                Row::TbRow(r) => {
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
                Row::ExpRow(r) => {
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
            "Counts — JJ Fruits  |  Generated by Kushagra Karira (kushagrakarira.com)",
        );
        pages.push(c.finish());
        if idx >= rows.len() {
            break;
        }
        page_num += 1;
    }

    build_pdf(pages)
}

struct Canvas {
    width: f32,
    height: f32,
    ops: String,
}

impl Canvas {
    fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            ops: String::with_capacity(2048),
        }
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, lw: f32) {
        self.ops.push_str(&format!(
            "q {lw:.2} w 0.25 0.25 0.25 RG {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S Q\n"
        ));
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, lw: f32) {
        self.ops.push_str(&format!(
            "q {lw:.2} w 0.25 0.25 0.25 RG {x:.2} {y:.2} {w:.2} {h:.2} re S Q\n"
        ));
    }

    fn filled_rect(&mut self, x: f32, y: f32, w: f32, h: f32, gray: f32) {
        self.ops.push_str(&format!(
            "q {gray:.2} {gray:.2} {gray:.2} rg {x:.2} {y:.2} {w:.2} {h:.2} re f Q\n"
        ));
    }

    fn text(&mut self, x: f32, y: f32, size: f32, s: &str) {
        self.emit_text("F1", x, y, size, s);
    }

    fn text_bold(&mut self, x: f32, y: f32, size: f32, s: &str) {
        self.emit_text("F2", x, y, size, s);
    }

    fn text_right(&mut self, x_right: f32, y: f32, size: f32, s: &str) {
        let est = approx_text_width(s, size);
        self.emit_text("F1", x_right - est, y, size, s);
    }

    fn text_right_bold(&mut self, x_right: f32, y: f32, size: f32, s: &str) {
        let est = approx_text_width(s, size) * 1.04;
        self.emit_text("F2", x_right - est, y, size, s);
    }

    fn emit_text(&mut self, font: &str, x: f32, y: f32, size: f32, s: &str) {
        let esc = pdf_escape(s);
        self.ops.push_str(&format!(
            "BT /{font} {size:.2} Tf 0.08 0.08 0.08 rg 1 0 0 1 {x:.2} {y:.2} Tm ({esc}) Tj ET\n"
        ));
    }

    fn finish(self) -> (f32, f32, String) {
        (self.width, self.height, self.ops)
    }
}

fn approx_text_width(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| match c {
            'i' | 'l' | 'I' | '.' | ',' | ':' | ';' | '|' | ' ' => 0.28,
            'm' | 'w' | 'M' | 'W' => 0.78,
            'A'..='Z' => 0.64,
            _ => 0.51,
        })
        .sum::<f32>()
        * size
}

fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let safe = if ch == '₹' {
            out.push_str("Rs.");
            continue;
        } else if ch.is_ascii() {
            ch
        } else if ch == '—' || ch == '–' {
            '-'
        } else {
            '?'
        };
        match safe {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out
}

fn truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars[..max_chars.saturating_sub(3)].iter().collect();
        out.push_str("...");
        out
    }
}

/// Assembles a minimal, standards-compliant PDF 1.4 file with Type1 Helvetica & Helvetica-Bold.
fn build_pdf(pages: Vec<(f32, f32, String)>) -> Vec<u8> {
    let mut objects: Vec<String> = vec![
        // 1: Catalog, 2: Pages, 3: F1 Helvetica, 4: F2 Helvetica-Bold
        String::new(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(),
    ];

    let mut page_ids = Vec::new();
    for (w, h, stream) in pages {
        let content_id = objects.len() + 1;
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
        let page_id = objects.len() + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        page_ids.push(format!("{page_id} 0 R"));
    }

    objects[0] = "<< /Type /Catalog /Pages 2 0 R >>".into();
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        page_ids.join(" "),
        page_ids.len()
    );

    let mut buf = Vec::with_capacity(4096);
    buf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize];
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(buf.len());
        let entry = format!("{} 0 obj\n{obj}\nendobj\n", i + 1);
        buf.extend_from_slice(entry.as_bytes());
    }

    let xref_pos = buf.len();
    buf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    buf.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    buf
}

/// Renders a single Credit Note (`CN`) or Debit Note (`DN`) slip as a crisp vector PDF 1.4 document.
pub fn render_credit_note_pdf(firm: &Firm, note: &CreditNote, size: PageSize) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 40.0 } else { 28.0 };
    let mut c = Canvas::new(w, h);
    let mut y = h - margin;

    let doc_title = if note.note_type.is_sale_side() {
        "CREDIT NOTE"
    } else {
        "DEBIT NOTE"
    };

    c.rect(
        margin - 8.0,
        margin - 8.0,
        w - 2.0 * (margin - 8.0),
        h - 2.0 * (margin - 8.0),
        0.8,
    );

    c.text_bold(margin, y - 14.0, 15.0, &firm.name);
    c.text_right_bold(w - margin, y - 14.0, 13.0, doc_title);
    y -= 28.0;

    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y - 8.0, 9.5, m);
        y -= 13.0;
    }
    let meta = [
        firm.address.as_deref(),
        firm.city.as_deref(),
        firm.phone.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("  |  ");
    if !meta.is_empty() {
        c.text(margin, y - 8.0, 8.5, &meta);
        y -= 13.0;
    }

    y -= 6.0;
    c.line(margin, y, w - margin, y, 1.0);
    y -= 18.0;

    c.text_bold(
        margin,
        y,
        10.0,
        &format!("Note No: {}", note.display_number()),
    );
    c.text_right(
        w - margin,
        y,
        10.0,
        &format!("Date: {}", note.note_date.format("%d-%m-%Y")),
    );
    y -= 18.0;

    c.text(
        margin,
        y,
        9.5,
        &format!("Type: {}", note.note_type.label()),
    );
    if let Some(ref bill) = note.original_bill_no.as_deref().filter(|s| !s.is_empty()) {
        c.text_right(w - margin, y, 9.5, &format!("Original Bill: {bill}"));
    }
    y -= 22.0;

    let box_h = 104.0;
    c.rect(margin, y - box_h, w - 2.0 * margin, box_h, 0.6);
    c.text_bold(margin + 10.0, y - 18.0, 9.5, "Party:");
    c.text(margin + 78.0, y - 18.0, 10.5, &truncate(&note.party_name, 54));

    c.text_bold(margin + 10.0, y - 40.0, 9.5, "Reason:");
    c.text(
        margin + 78.0,
        y - 40.0,
        9.5,
        &truncate(
            if note.reason.is_empty() { "—" } else { &note.reason },
            64,
        ),
    );

    c.text_bold(margin + 10.0, y - 62.0, 9.5, "Notes:");
    c.text(
        margin + 78.0,
        y - 62.0,
        9.0,
        &truncate(if note.notes.is_empty() { "—" } else { &note.notes }, 68),
    );

    c.text_bold(margin + 10.0, y - 84.0, 9.5, "Status:");
    c.text(
        margin + 78.0,
        y - 84.0,
        9.5,
        if note.status == CreditNoteStatus::Voided {
            "VOIDED"
        } else {
            "Posted"
        },
    );
    y -= box_h + 24.0;

    c.filled_rect(margin, y - 38.0, w - 2.0 * margin, 38.0, 0.93);
    c.rect(margin, y - 38.0, w - 2.0 * margin, 38.0, 0.9);
    c.text_bold(
        margin + 12.0,
        y - 24.0,
        11.5,
        if note.note_type.is_sale_side() {
            "TOTAL CREDITED"
        } else {
            "TOTAL DEBITED"
        },
    );
    c.text_right_bold(
        w - margin - 12.0,
        y - 24.0,
        14.0,
        &format!("Rs. {}", format_inr_plain(note.amount)),
    );
    y -= 58.0;

    c.text(
        margin,
        y,
        9.0,
        &format!("In Words: {}", amount_in_words_inr(note.amount)),
    );

    let sig_y = margin + 40.0;
    c.line(margin, sig_y + 14.0, margin + 120.0, sig_y + 14.0, 0.6);
    c.text(margin, sig_y, 8.5, "Party Acknowledgement");

    c.line(w - margin - 120.0, sig_y + 14.0, w - margin, sig_y + 14.0, 0.6);
    c.text_right(w - margin, sig_y, 8.5, "Authorised Signatory");

    c.text(
        margin,
        margin + 6.0,
        7.5,
        &format!(
            "Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Op: {}  |  Station: {}",
            note.created_by,
            note.workstation.as_deref().unwrap_or("-")
        ),
    );

    build_pdf(vec![c.finish()])
}

/// Renders a crisp A4/A5 Lorry Receipt (LR) / Vehicle Dispatch / Freight Bilty PDF.
pub fn render_dispatch_pdf(firm: &Firm, d: &Dispatch, size: PageSize) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 40.0 } else { 28.0 };
    let mut c = Canvas::new(w, h);
    let mut y = h - margin;

    c.rect(
        margin - 8.0,
        margin - 8.0,
        w - 2.0 * (margin - 8.0),
        h - 2.0 * (margin - 8.0),
        0.8,
    );

    c.text_bold(margin, y - 14.0, 15.0, &firm.name);
    c.text_right_bold(w - margin, y - 14.0, 12.0, "LORRY RECEIPT / DISPATCH");
    y -= 28.0;

    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y - 8.0, 9.5, m);
        y -= 13.0;
    }
    c.line(margin, y, w - margin, y, 1.0);
    y -= 18.0;

    c.text_bold(margin, y, 10.5, &format!("LR No: {}", d.display_number()));
    c.text_right(
        w - margin,
        y,
        10.0,
        &format!("Date: {}", d.dispatch_date.format("%d-%m-%Y")),
    );
    y -= 18.0;

    c.text_bold(margin, y, 10.5, &format!("Vehicle No: {}", d.vehicle_no));
    c.text_right(
        w - margin,
        y,
        9.5,
        &format!(
            "Status: {}",
            if d.status == DispatchStatus::Voided {
                "VOIDED"
            } else {
                d.status.label()
            }
        ),
    );
    y -= 22.0;

    let box_h = 116.0;
    c.rect(margin, y - box_h, w - 2.0 * margin, box_h, 0.6);
    c.text_bold(margin + 10.0, y - 18.0, 9.2, "Transporter:");
    c.text(
        margin + 90.0,
        y - 18.0,
        10.0,
        d.transporter_name.as_deref().unwrap_or("—"),
    );

    c.text_bold(margin + 10.0, y - 38.0, 9.2, "Driver:");
    c.text(
        margin + 90.0,
        y - 38.0,
        9.5,
        &format!(
            "{}  {}",
            if d.driver_name.is_empty() { "—" } else { &d.driver_name },
            d.driver_phone
        ),
    );

    c.text_bold(margin + 10.0, y - 58.0, 9.2, "Route:");
    c.text(
        margin + 90.0,
        y - 58.0,
        9.5,
        &format!(
            "{}  ->  {}",
            if d.origin.is_empty() { "—" } else { &d.origin },
            if d.destination.is_empty() { "—" } else { &d.destination }
        ),
    );

    c.text_bold(margin + 10.0, y - 78.0, 9.2, "Load:");
    c.text(
        margin + 90.0,
        y - 78.0,
        9.5,
        &format!(
            "{} packages   |   {} kg{}",
            d.pkgs_count,
            d.weight_kg.normalize(),
            d.linked_bill_no
                .as_deref()
                .map(|b| format!("   |   Bill: {b}"))
                .unwrap_or_default()
        ),
    );

    c.text_bold(margin + 10.0, y - 98.0, 9.2, "Notes:");
    c.text(
        margin + 90.0,
        y - 98.0,
        9.0,
        &truncate(if d.notes.is_empty() { "—" } else { &d.notes }, 62),
    );
    y -= box_h + 20.0;

    let tbl_w = w - 2.0 * margin;
    let row_h = 22.0;
    let rows = [
        ("Freight Charges", format!("Rs. {}", format_inr_plain(d.freight_amount))),
        ("Loading / Hamali", format!("Rs. {}", format_inr_plain(d.hamali_amount))),
        ("Advance Paid", format!("Rs. {}", format_inr_plain(d.advance_paid))),
    ];
    for (lbl, val) in rows {
        c.rect(margin, y - row_h, tbl_w, row_h, 0.4);
        c.text(margin + 10.0, y - 14.0, 9.5, lbl);
        c.text_right(w - margin - 10.0, y - 14.0, 9.5, &val);
        y -= row_h;
    }

    c.filled_rect(margin, y - 34.0, tbl_w, 34.0, 0.93);
    c.rect(margin, y - 34.0, tbl_w, 34.0, 0.9);
    c.text_bold(margin + 12.0, y - 21.0, 11.0, "BALANCE PAYABLE");
    c.text_right_bold(
        w - margin - 12.0,
        y - 21.0,
        13.0,
        &format!("Rs. {}", format_inr_plain(d.balance_payable())),
    );
    y -= 52.0;

    c.text(
        margin,
        y,
        8.8,
        &format!("In Words: {}", amount_in_words_inr(d.balance_payable().max(rust_decimal::Decimal::ZERO))),
    );

    let sig_y = margin + 40.0;
    c.line(margin, sig_y + 14.0, margin + 120.0, sig_y + 14.0, 0.6);
    c.text(margin, sig_y, 8.5, "Driver's Signature");

    c.line(w - margin - 120.0, sig_y + 14.0, w - margin, sig_y + 14.0, 0.6);
    c.text_right(w - margin, sig_y, 8.5, "Authorised Signatory");

    c.text(
        margin,
        margin + 6.0,
        7.5,
        &format!(
            "Counts by Kushagra Karira (kushagrakarira.com) for JJ Fruits  |  Op: {}  |  Station: {}",
            d.created_by,
            d.workstation.as_deref().unwrap_or("-")
        ),
    );

    build_pdf(vec![c.finish()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use counts_core::PaymentMode;
    use rust_decimal::Decimal;
    use uuid::Uuid;

    #[test]
    fn generates_valid_pdf_header_and_eof() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Shree Ganesh Traders".into(),
            legal_name: None,
            mandi_name: Some("APMC Yard".into()),
            address: Some("Shop 14".into()),
            city: Some("Nashik".into()),
            state: None,
            phone: Some("9820000000".into()),
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let v = Voucher {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            voucher_no: 7,
            voucher_prefix: "PM".into(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            voucher_type: VoucherType::Payment,
            payment_mode: PaymentMode::BankTransfer,
            party_id: None,
            party_name_snap: Some("Ramesh Patil".into()),
            amount: Decimal::from(31200),
            reference_no: Some("NEFT123".into()),
            narration: "Farmer commission payout".into(),
            notes: String::new(),
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: "Owner".into(),
            workstation: Some("counter-1".into()),
            created_at: chrono::Utc::now(),
            entries: Vec::new(),
        };

        let a5 = render_voucher_pdf(&firm, &v, PageSize::A5);
        assert!(a5.starts_with(b"%PDF-1.4"));
        assert!(a5.ends_with(b"%%EOF\n"));

        let summary = CashbookSummary {
            opening_balance: Decimal::from(100000),
            total_payments: Decimal::from(31200),
            closing_balance: Decimal::from(68800),
            posted_count: 1,
            ..Default::default()
        };
        let a4 = render_daybook_pdf(&firm, v.voucher_date, &summary, &[v], PageSize::A4);
        assert!(a4.starts_with(b"%PDF-1.4"));
        assert!(a4.ends_with(b"%%EOF\n"));
    }

    #[test]
    fn renders_party_statement_pdf() {
        use counts_core::{
            BalanceSide, Party, PartyType, RawPartyEntry, TradeCharge, TradeLedgerDetail,
            TradeLine, build_party_statement,
        };
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let party = Party {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            code: None,
            name: "Fresh Mart".into(),
            party_type: PartyType::Buyer,
            village_or_city: Some("Pune".into()),
            phone: Some("98220 22202".into()),
            gstin: None,
            opening_balance: Decimal::from(50000),
            opening_side: BalanceSide::Dr,
            credit_limit: Some(Decimal::from(40000)),
            notes: None,
            is_active: true,
            created_at: chrono::Utc::now(),
        };
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let stmt = build_party_statement(
            party,
            d,
            d,
            Decimal::from(50000),
            vec![
                RawPartyEntry {
                    voucher_id: Uuid::new_v4(),
                    date: d,
                    voucher_no: "RC-00001".into(),
                    voucher_type: VoucherType::Receipt,
                    payment_mode: PaymentMode::Cash,
                    reference_no: None,
                    narration: "Partial recovery".into(),
                    notes: "Paid at counter".into(),
                    trade_details: None,
                    debit: Decimal::ZERO,
                    credit: Decimal::from(20000),
                    status: VoucherStatus::Posted,
                },
                RawPartyEntry {
                    voucher_id: Uuid::new_v4(),
                    date: d,
                    voucher_no: "SL-00001".into(),
                    voucher_type: VoucherType::Journal,
                    payment_mode: PaymentMode::BankTransfer,
                    reference_no: Some("SL-00001".into()),
                    narration: "Direct Sale SL-00001".into(),
                    notes: "Morning dispatch".into(),
                    trade_details: Some(TradeLedgerDetail {
                        trade_mode: TradeMode::DirectSale,
                        bill_no: "SL-00001".into(),
                        lines: vec![TradeLine::compute(
                            "Alphonso Mango".into(),
                            Some("L-01".into()),
                            20,
                            Decimal::from(210),
                            Decimal::from(10),
                            Decimal::ZERO,
                            Decimal::from(140),
                        )],
                        charges: vec![TradeCharge {
                            label: "Loading Charges".into(),
                            side: ChargeSide::AddToBuyer,
                            amount: Decimal::from(200),
                        }],
                        notes: Some("Morning dispatch".into()),
                    }),
                    debit: Decimal::from(28000),
                    credit: Decimal::ZERO,
                    status: VoucherStatus::Posted,
                },
            ],
        );
        let bytes = render_party_statement_pdf(&firm, &stmt, false, false, PageSize::A4);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("LEDGER STATEMENT"));

        let detailed = render_party_statement_pdf(&firm, &stmt, true, true, PageSize::A4);
        assert!(detailed.starts_with(b"%PDF-1.4"));
        assert!(detailed.ends_with(b"%%EOF\n"));
        let detailed_text = String::from_utf8_lossy(&detailed);
        assert!(detailed_text.contains("PURCHASE & SALE LEDGER"));
        assert!(detailed_text.contains("Alphonso Mango"));
        assert!(!detailed_text.contains("RC-00001"));
    }

    #[test]
    fn renders_trade_pdf_and_thermal() {
        use counts_core::{Trade, TradeCharge, TradeLine};
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let trade = Trade {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            bill_no: 1,
            bill_prefix: "CB".into(),
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            trade_mode: TradeMode::CommissionAgency,
            seller_party_id: Some(Uuid::new_v4()),
            seller_name: Some("Ramesh Patil".into()),
            buyer_party_id: Some(Uuid::new_v4()),
            buyer_name: Some("Fresh Mart".into()),
            gross_amount: Decimal::from(28000),
            total_charges: Decimal::from(1960),
            net_amount: Decimal::from(26320),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "Alphonso Mango".into(),
                Some("L-01".into()),
                20,
                Decimal::from(210),
                Decimal::from(10),
                Decimal::ZERO,
                Decimal::from(140),
            )],
            charges: vec![
                TradeCharge {
                    label: "Commission (6%)".into(),
                    side: ChargeSide::DeductFromSeller,
                    amount: Decimal::from(1680),
                },
                TradeCharge {
                    label: "Mandi Tax (1%)".into(),
                    side: ChargeSide::AddToBuyer,
                    amount: Decimal::from(280),
                },
            ],
        };
        let pdf_bytes = render_trade_pdf(&firm, &trade, PageSize::A5);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&pdf_bytes).contains("CB-00001"));

        let slip = crate::thermal::render_trade_text(&firm, &trade, crate::ThermalWidth::Mm80);
        assert!(slip.contains("Alphonso Mango"));
        assert!(slip.contains("BUYER TOTAL"));
    }

    #[test]
    fn renders_crate_balance_pdf() {
        use counts_core::PartyType;
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let bal = PartyCrateBalance {
            party_id: Uuid::new_v4(),
            party_name: "Fresh Mart".into(),
            party_type: PartyType::Buyer,
            crate_type_id: Uuid::new_v4(),
            crate_type_name: "Plastic Crate (20 kg)".into(),
            deposit_rate: Decimal::from(150),
            issued_qty: 35,
            returned_qty: 15,
            lost_qty: 0,
            pending_qty: 20,
            deposit_value: Decimal::from(3000),
        };
        let summary = CrateOverviewSummary {
            total_pending: 20,
            total_deposit_value: Decimal::from(3000),
            parties_holding: 1,
            issued_today: 35,
            returned_today: 15,
        };
        let bytes = render_crate_balance_pdf(
            &firm,
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            &summary,
            &[bal],
            PageSize::A4,
        );
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("CRATE & BOX REPORT"));
    }

    #[test]
    fn renders_mis_batches_pdf() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let batch = BatchRecord {
            trade_id: Uuid::new_v4(),
            bill_no: "CB-00001".into(),
            trade_date: d,
            trade_mode: TradeMode::CommissionAgency,
            status: TradeStatus::Posted,
            lot_no: Some("L-01".into()),
            commodity_name: "Alphonso Mango".into(),
            seller_name: Some("Ramesh Patil".into()),
            buyer_name: Some("Fresh Mart".into()),
            bags_or_crates: 20,
            gross_weight: Decimal::from(210),
            tare_weight: Decimal::from(10),
            net_weight: Decimal::from(200),
            rate: Decimal::from(140),
            line_amount: Decimal::from(28000),
        };
        let summary = MisSummary {
            total_batches: 1,
            total_pkgs: 20,
            total_net_weight: Decimal::from(200),
            commission_gross: Decimal::from(28000),
            total_charges_arhat: Decimal::from(1960),
            ..Default::default()
        };
        let bytes = render_mis_batches_pdf(&firm, d, d, &summary, &[batch], PageSize::A4);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("MIS BATCH REPORT"));
    }

    #[test]
    fn renders_day_summary_pdf() {
        use counts_core::DayPurchaseSaleSummary;
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Fruit Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let report = DaySummaryReport {
            date: d,
            summary: DayPurchaseSaleSummary {
                total_purchase_value: Decimal::from(26320),
                total_sale_value: Decimal::from(28280),
                patti_commission_spread: Decimal::from(1960),
                closing_balance: Decimal::from(54000),
                ..Default::default()
            },
            purchases: vec![DayTradeRow {
                trade_id: Uuid::new_v4(),
                bill_no: "CB-00001".into(),
                trade_mode: TradeMode::CommissionAgency,
                party_name: "Ramesh Patil".into(),
                items_summary: "Alphonso Mango (20)".into(),
                total_pkgs: 20,
                total_weight: Decimal::from(200),
                gross_amount: Decimal::from(28000),
                charges_amount: Decimal::from(-1680),
                net_amount: Decimal::from(26320),
                status: TradeStatus::Posted,
            }],
            sales: vec![DayTradeRow {
                trade_id: Uuid::new_v4(),
                bill_no: "CB-00001".into(),
                trade_mode: TradeMode::CommissionAgency,
                party_name: "Fresh Mart".into(),
                items_summary: "Alphonso Mango (20)".into(),
                total_pkgs: 20,
                total_weight: Decimal::from(200),
                gross_amount: Decimal::from(28000),
                charges_amount: Decimal::from(280),
                net_amount: Decimal::from(28280),
                status: TradeStatus::Posted,
            }],
            commodities: Vec::new(),
        };
        let bytes = render_day_summary_pdf(&firm, &report, PageSize::A4);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("DAY SUMMARY"));
    }

    #[test]
    fn renders_ageing_and_financial_pdfs() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let d = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let ageing = counts_core::build_ageing_report(d, &[], &[], &[]);
        let ab = render_ageing_pdf(&firm, &ageing, None, PageSize::A4);
        assert!(ab.starts_with(b"%PDF-1.4") && ab.ends_with(b"%%EOF\n"));

        let fin = counts_core::build_financial_reports(d, d, &[], &[], &[]);
        for kind in [
            FinancialPdfKind::ProfitAndLoss,
            FinancialPdfKind::BalanceSheet,
            FinancialPdfKind::TrialBalance,
            FinancialPdfKind::ExpenseBreakdown,
        ] {
            let b = render_financial_report_pdf(&firm, &fin, kind, PageSize::A4);
            assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        }
    }

    #[test]
    fn renders_credit_note_pdf() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "JJ Fruits".into(),
            legal_name: None,
            mandi_name: Some("Wholesale Mandi".into()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let note = CreditNote {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            note_no: 7,
            note_prefix: "CN".into(),
            note_date: NaiveDate::from_ymd_opt(2027, 1, 2).unwrap(),
            note_type: counts_core::CreditNoteType::SaleReturn,
            party_id: Uuid::new_v4(),
            party_name: "Fresh Mart".into(),
            original_trade_id: None,
            original_bill_no: Some("SL-00012".into()),
            amount: Decimal::from(2400),
            reason: "Spoiled crates".into(),
            notes: "Checked at gate".into(),
            voucher_id: None,
            status: CreditNoteStatus::Posted,
            void_reason: None,
            created_by: "admin".into(),
            workstation: Some("counter-1".into()),
            created_at: chrono::Utc::now(),
        };
        let bytes = render_credit_note_pdf(&firm, &note, PageSize::A5);
        assert!(bytes.starts_with(b"%PDF-1.4") && bytes.ends_with(b"%%EOF\n"));
        let txt = String::from_utf8_lossy(&bytes);
        assert!(txt.contains("CREDIT NOTE"));
        assert!(txt.contains("CN-00007"));
    }
}
