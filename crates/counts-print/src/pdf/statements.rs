use super::*;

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

