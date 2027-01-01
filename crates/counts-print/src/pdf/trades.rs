use super::*;

/// Renders a Commission Agency Patti, Direct Purchase Bill, or Direct Sale Invoice PDF (A4 or A5).
pub fn render_trade_pdf(firm: &Firm, trade: &Trade, size: PageSize) -> Vec<u8> {
    let (w, h) = size.dims_pt();
    let margin = if size == PageSize::A4 { 38.0 } else { 24.0 };
    let usable = w - 2.0 * margin;
    let totals = trade.totals();
    let row_h = 18.0;

    let c_item = margin + 4.0;
    let c_bags = margin + usable * 0.43;
    let c_wt = margin + usable * 0.58;
    let c_rate = margin + usable * 0.77;
    let c_amt = w - margin - 4.0;

    let draw_frame = |c: &mut Canvas| {
        c.rect(
            margin - 6.0,
            margin - 6.0,
            usable + 12.0,
            h - 2.0 * (margin - 6.0),
            0.7,
        );
    };

    let draw_table_header = |c: &mut Canvas, y: &mut f32| {
        c.filled_rect(margin, *y - row_h, usable, row_h, 0.88);
        c.rect(margin, *y - row_h, usable, row_h, 0.6);
        c.text_bold(c_item, *y - 12.0, 8.0, "Commodity / Lot");
        c.text_right_bold(c_bags, *y - 12.0, 8.0, "Pkg");
        c.text_right_bold(c_wt, *y - 12.0, 8.0, "Net Wt");
        c.text_right_bold(c_rate, *y - 12.0, 8.0, "Rate (Rs)");
        c.text_right_bold(c_amt, *y - 12.0, 8.0, "Amount (Rs)");
        *y -= row_h;
    };

    let mut pages = Vec::new();
    let mut page_no = 1usize;
    let mut c = Canvas::new(w, h);
    let mut y = h - margin;

    draw_frame(&mut c);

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

    if let Some(s) = trade.seller_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y, 9.2, &format!("Seller / Farmer: {s}"));
        y -= 14.0;
    }
    if let Some(b) = trade.buyer_name.as_deref().filter(|s| !s.is_empty()) {
        c.text(margin, y, 9.2, &format!("Buyer / Party: {b}"));
        y -= 14.0;
    }
    y -= 6.0;

    draw_table_header(&mut c, &mut y);

    let start_continuation_page = |pages: &mut Vec<(f32, f32, String)>,
                                   c: &mut Canvas,
                                   page_no: &mut usize,
                                   y: &mut f32,
                                   with_table_header: bool| {
        c.text(
            margin,
            margin + 6.0,
            7.3,
            &format!("Page {}  |  Counts by Kushagra Karira (kushagrakarira.com)", *page_no),
        );
        let finished = std::mem::replace(c, Canvas::new(w, h));
        pages.push(finished.finish());
        *page_no += 1;
        *y = h - margin;
        draw_frame(c);
        c.text_bold(
            margin,
            *y - 10.0,
            10.5,
            &format!("{} — {} (contd.)", firm.name, trade.display_number()),
        );
        c.text_right(
            w - margin,
            *y - 10.0,
            8.5,
            &format!("Page {}  |  {}", *page_no, trade.trade_date.format("%d-%m-%Y")),
        );
        *y -= 18.0;
        c.line(margin, *y, w - margin, *y, 0.7);
        *y -= 10.0;
        if with_table_header {
            draw_table_header(c, y);
        }
    };

    for line in &trade.lines {
        if y - row_h < margin + 26.0 {
            start_continuation_page(&mut pages, &mut c, &mut page_no, &mut y, true);
        }
        c.rect(margin, y - row_h, usable, row_h, 0.3);
        let mut label = line.commodity_name.clone();
        if let Some(lot) = line.lot_no.as_deref().filter(|s| !s.is_empty()) {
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

    let extra_charges = trade
        .charges
        .iter()
        .filter(|ch| ch.side != ChargeSide::FirmExpense)
        .count() as f32;
    let net_block_h = if trade.trade_mode == TradeMode::CommissionAgency {
        46.0
    } else {
        28.0
    };
    let notes_h = if trade.notes.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        14.0
    } else {
        0.0
    };
    let footer_needed = 10.0 + 15.0 + extra_charges * 13.0 + 6.0 + net_block_h + 18.0 + notes_h + 52.0;
    if y - footer_needed < margin + 6.0 {
        start_continuation_page(&mut pages, &mut c, &mut page_no, &mut y, false);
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

    let footer_label = if page_no > 1 {
        format!("Page {page_no}  |  Counts by Kushagra Karira (kushagrakarira.com)")
    } else {
        "Counts by Kushagra Karira (kushagrakarira.com)".to_string()
    };
    c.text(margin, margin + 6.0, 7.3, &footer_label);

    pages.push(c.finish());
    build_pdf(pages)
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
            "Counts by Kushagra Karira (kushagrakarira.com)  |  Op: {}  |  Station: {}",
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
            "Counts by Kushagra Karira (kushagrakarira.com)  |  Op: {}  |  Station: {}",
            d.created_by,
            d.workstation.as_deref().unwrap_or("-")
        ),
    );

    build_pdf(vec![c.finish()])
}

