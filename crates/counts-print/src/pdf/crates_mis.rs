use super::*;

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

