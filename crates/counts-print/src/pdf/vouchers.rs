use super::*;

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

