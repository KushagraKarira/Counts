use counts_core::{
    ChargeSide, DaySummaryReport, Dispatch, Firm, Trade, TradeMode, TradeStatus, Voucher,
    amount_in_words_inr, format_inr_plain,
};

/// Supported thermal receipt paper widths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalWidth {
    Mm58,
    Mm80,
}

impl ThermalWidth {
    pub fn from_mm(mm: u16) -> Self {
        if mm <= 60 { Self::Mm58 } else { Self::Mm80 }
    }

    pub fn columns(self) -> usize {
        match self {
            Self::Mm58 => 32,
            Self::Mm80 => 48,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mm58 => "58mm Thermal (32 cols)",
            Self::Mm80 => "80mm Thermal (48 cols)",
        }
    }
}

/// Renders an ASCII-safe plain-text thermal slip preview (matches ESC/POS column layout).
pub fn render_voucher_text(firm: &Firm, voucher: &Voucher, width: ThermalWidth) -> String {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let mut lines: Vec<String> = Vec::new();

    lines.push(center(&firm.name, cols));
    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(m, cols));
    }
    if let Some(phone) = firm.phone.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(&format!("Ph: {phone}"), cols));
    }
    if let Some(lic) = firm.license_no.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(&format!("Lic: {lic}"), cols));
    }

    lines.push(dsep.clone());
    lines.push(center(&voucher.voucher_type.label().to_uppercase(), cols));
    lines.push(sep.clone());

    lines.push(two_col(
        &format!("No: {}", voucher.display_number()),
        &format!("Dt: {}", voucher.voucher_date.format("%d-%m-%Y")),
        cols,
    ));
    lines.push(two_col(
        &format!("Mode: {}", voucher.payment_mode.label()),
        &format!("By: {}", voucher.created_by),
        cols,
    ));

    if let Some(ref party) = voucher.party_name_snap {
        lines.push(sep.clone());
        for l in wrap(&format!("Party: {party}"), cols) {
            lines.push(l);
        }
    }

    if let Some(ref r) = voucher.reference_no.as_deref().filter(|s| !s.is_empty()) {
        for l in wrap(&format!("Ref: {r}"), cols) {
            lines.push(l);
        }
    }

    if !voucher.narration.trim().is_empty() {
        for l in wrap(&format!("Note: {}", voucher.narration.trim()), cols) {
            lines.push(l);
        }
    }

    lines.push(dsep.clone());
    lines.push(two_col(
        "AMOUNT",
        &format!("Rs. {}", format_inr_plain(voucher.amount)),
        cols,
    ));
    lines.push(dsep);

    for l in wrap(&amount_in_words_inr(voucher.amount), cols) {
        lines.push(l);
    }

    lines.push(String::new());
    lines.push(two_col("Receiver Sign", "Auth. Sign", cols));
    lines.push(sep);
    lines.push(center("Counts by Kushagra Karira", cols));
    lines.push(center("kushagrakarira.com | JJ Fruits", cols));

    lines.join("\n")
}

/// Renders raw ESC/POS bytes suitable for `/dev/usb/lp0`, TCP port 9100, or Windows raw spooler.
pub fn render_voucher_escpos(firm: &Firm, voucher: &Voucher, width: ThermalWidth) -> Vec<u8> {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let mut out: Vec<u8> = Vec::with_capacity(512);

    // Initialize printer
    out.extend_from_slice(&[0x1B, 0x40]);

    // Header (centered, bold)
    out.extend_from_slice(&[0x1B, 0x61, 0x01]); // align center
    out.extend_from_slice(&[0x1B, 0x45, 0x01]); // bold on
    push_line(&mut out, &firm.name);
    out.extend_from_slice(&[0x1B, 0x45, 0x00]); // bold off

    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        push_line(&mut out, m);
    }
    if let Some(phone) = firm.phone.as_deref().filter(|s| !s.is_empty()) {
        push_line(&mut out, &format!("Ph: {phone}"));
    }

    out.extend_from_slice(&[0x1B, 0x61, 0x00]); // align left
    push_line(&mut out, &dsep);
    out.extend_from_slice(&[0x1B, 0x61, 0x01]);
    out.extend_from_slice(&[0x1B, 0x45, 0x01]);
    push_line(&mut out, &voucher.voucher_type.label().to_uppercase());
    out.extend_from_slice(&[0x1B, 0x45, 0x00]);
    out.extend_from_slice(&[0x1B, 0x61, 0x00]);
    push_line(&mut out, &sep);

    push_line(
        &mut out,
        &two_col(
            &format!("No: {}", voucher.display_number()),
            &format!("Dt: {}", voucher.voucher_date.format("%d-%m-%Y")),
            cols,
        ),
    );
    push_line(
        &mut out,
        &two_col(
            &format!("Mode: {}", voucher.payment_mode.label()),
            &format!("By: {}", voucher.created_by),
            cols,
        ),
    );

    if let Some(ref party) = voucher.party_name_snap {
        for l in wrap(&format!("Party: {party}"), cols) {
            push_line(&mut out, &l);
        }
    }
    if let Some(ref r) = voucher.reference_no.as_deref().filter(|s| !s.is_empty()) {
        for l in wrap(&format!("Ref: {r}"), cols) {
            push_line(&mut out, &l);
        }
    }
    if !voucher.narration.trim().is_empty() {
        for l in wrap(&format!("Note: {}", voucher.narration.trim()), cols) {
            push_line(&mut out, &l);
        }
    }

    push_line(&mut out, &dsep);
    // Bold + double-height total
    out.extend_from_slice(&[0x1B, 0x45, 0x01]);
    out.extend_from_slice(&[0x1D, 0x21, 0x01]);
    push_line(
        &mut out,
        &two_col(
            "AMOUNT",
            &format!("Rs. {}", format_inr_plain(voucher.amount)),
            cols,
        ),
    );
    out.extend_from_slice(&[0x1D, 0x21, 0x00]);
    out.extend_from_slice(&[0x1B, 0x45, 0x00]);
    push_line(&mut out, &dsep);

    for l in wrap(&amount_in_words_inr(voucher.amount), cols) {
        push_line(&mut out, &l);
    }

    push_line(&mut out, "");
    push_line(&mut out, &two_col("Receiver Sign", "Auth. Sign", cols));
    push_line(&mut out, &sep);
    out.extend_from_slice(&[0x1B, 0x61, 0x01]);
    push_line(&mut out, "Counts by Kushagra Karira");
    push_line(&mut out, "kushagrakarira.com | JJ Fruits");
    out.extend_from_slice(&[0x1B, 0x61, 0x00]);

    // Feed 4 lines & partial cut (GS V 66 0)
    out.extend_from_slice(b"\n\n\n\n");
    out.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]);
    out
}

/// Renders an ASCII-safe thermal slip / commission bill / invoice preview for 58mm or 80mm printers.
pub fn render_trade_text(firm: &Firm, trade: &Trade, width: ThermalWidth) -> String {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let totals = trade.totals();
    let mut lines: Vec<String> = Vec::new();

    lines.push(center(&firm.name, cols));
    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(m, cols));
    }
    if let Some(phone) = firm.phone.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(&format!("Ph: {phone}"), cols));
    }
    lines.push(dsep.clone());
    lines.push(center(&trade.trade_mode.label().to_uppercase(), cols));
    if trade.status == TradeStatus::Voided {
        lines.push(center("*** VOIDED ***", cols));
    }
    lines.push(sep.clone());

    lines.push(two_col(
        &format!("Bill: {}", trade.display_number()),
        &format!("Dt: {}", trade.trade_date.format("%d-%m-%Y")),
        cols,
    ));
    if let Some(ref s) = trade.seller_name.as_deref().filter(|s| !s.is_empty()) {
        for l in wrap(&format!("Seller: {s}"), cols) {
            lines.push(l);
        }
    }
    if let Some(ref b) = trade.buyer_name.as_deref().filter(|s| !s.is_empty()) {
        for l in wrap(&format!("Buyer: {b}"), cols) {
            lines.push(l);
        }
    }

    lines.push(sep.clone());
    for line in &trade.lines {
        let mut head = line.commodity_name.clone();
        if let Some(ref lot) = line.lot_no.as_deref().filter(|s| !s.is_empty()) {
            head.push_str(&format!(" [{lot}]"));
        }
        for l in wrap(&head, cols) {
            lines.push(l);
        }
        let qty_str = if line.net_weight > rust_decimal::Decimal::ZERO {
            format!("{}b/{}kg @ {}", line.bags_or_crates, line.net_weight.normalize(), line.rate)
        } else {
            format!("{} pkg @ {}", line.bags_or_crates, line.rate)
        };
        lines.push(two_col(
            &format!("  {qty_str}"),
            &format_inr_plain(line.amount),
            cols,
        ));
    }

    lines.push(sep.clone());
    lines.push(two_col(
        "GROSS",
        &format!("Rs. {}", format_inr_plain(totals.gross_amount)),
        cols,
    ));
    for c in &trade.charges {
        if c.side == ChargeSide::FirmExpense {
            continue;
        }
        let sign = match c.side {
            ChargeSide::DeductFromSeller => "-",
            ChargeSide::AddToBuyer => "+",
            ChargeSide::FirmExpense => "",
        };
        lines.push(two_col(
            &format!("{sign} {}", c.label),
            &format_inr_plain(c.amount),
            cols,
        ));
    }

    lines.push(dsep.clone());
    match trade.trade_mode {
        TradeMode::CommissionAgency => {
            lines.push(two_col(
                "SELLER NET PAY",
                &format!("Rs. {}", format_inr_plain(totals.seller_net)),
                cols,
            ));
            lines.push(two_col(
                "BUYER TOTAL",
                &format!("Rs. {}", format_inr_plain(totals.buyer_net)),
                cols,
            ));
        }
        TradeMode::DirectPurchase => {
            lines.push(two_col(
                "NET PAYABLE",
                &format!("Rs. {}", format_inr_plain(totals.seller_net)),
                cols,
            ));
        }
        TradeMode::DirectSale => {
            lines.push(two_col(
                "NET RECEIVABLE",
                &format!("Rs. {}", format_inr_plain(totals.buyer_net)),
                cols,
            ));
        }
    }
    lines.push(dsep);
    for l in wrap(&amount_in_words_inr(totals.net_amount), cols) {
        lines.push(l);
    }
    lines.push(String::new());
    lines.push(two_col("Party Sign", "Auth. Sign", cols));
    lines.push(sep);
    lines.push(center("Counts by Kushagra Karira", cols));
    lines.push(center("kushagrakarira.com | JJ Fruits", cols));
    lines.join("\n")
}

/// Renders raw ESC/POS bytes for a commission bill / invoice / purchase bill.
pub fn render_trade_escpos(firm: &Firm, trade: &Trade, width: ThermalWidth) -> Vec<u8> {
    let text = render_trade_text(firm, trade, width);
    let mut out = Vec::with_capacity(text.len() + 32);
    out.extend_from_slice(&[0x1B, 0x40]); // init
    for line in text.lines() {
        push_line(&mut out, line);
    }
    out.extend_from_slice(b"\n\n\n\n");
    out.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]); // partial cut
    out
}

/// Renders an ASCII-safe plain-text 58/80mm End-of-Day Purchase & Sale Z-Report slip.
pub fn render_day_summary_text(
    firm: &Firm,
    report: &DaySummaryReport,
    width: ThermalWidth,
) -> String {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let s = &report.summary;
    let mut lines = Vec::new();

    lines.push(center(&firm.name, cols));
    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(m, cols));
    }
    lines.push(dsep.clone());
    lines.push(center("DAY SUMMARY / Z-REPORT", cols));
    lines.push(center(&report.date.format("%d-%m-%Y").to_string(), cols));
    lines.push(sep.clone());

    lines.push("PURCHASES (INWARD)".to_string());
    lines.push(two_col(
        &format!("Direct ({})", s.direct_purchase_count),
        &format!("Rs. {}", format_inr_plain(s.direct_purchase_net)),
        cols,
    ));
    lines.push(two_col(
        &format!("Comm. Seller ({})", s.patti_count),
        &format!("Rs. {}", format_inr_plain(s.patti_seller_net)),
        cols,
    ));
    lines.push(two_col(
        "TOTAL INWARD",
        &format!("Rs. {}", format_inr_plain(s.total_purchase_value)),
        cols,
    ));
    lines.push(sep.clone());

    lines.push("SALES (OUTWARD)".to_string());
    lines.push(two_col(
        &format!("Direct ({})", s.direct_sale_count),
        &format!("Rs. {}", format_inr_plain(s.direct_sale_net)),
        cols,
    ));
    lines.push(two_col(
        &format!("Comm. Buyer ({})", s.patti_count),
        &format!("Rs. {}", format_inr_plain(s.patti_buyer_net)),
        cols,
    ));
    lines.push(two_col(
        "TOTAL OUTWARD",
        &format!("Rs. {}", format_inr_plain(s.total_sale_value)),
        cols,
    ));
    lines.push(sep.clone());

    lines.push(two_col(
        "Comm. Spread/Chg",
        &format!("Rs. {}", format_inr_plain(s.patti_commission_spread)),
        cols,
    ));
    lines.push(two_col(
        "Voided Bills",
        &s.voided_trade_count.to_string(),
        cols,
    ));
    lines.push(sep.clone());

    lines.push("CASH RECAP".to_string());
    lines.push(two_col(
        "Opening",
        &format!("Rs. {}", format_inr_plain(s.opening_balance)),
        cols,
    ));
    lines.push(two_col(
        "Receipts (+)",
        &format!("Rs. {}", format_inr_plain(s.total_receipts)),
        cols,
    ));
    lines.push(two_col(
        "Payments (-)",
        &format!("Rs. {}", format_inr_plain(s.total_payments)),
        cols,
    ));
    lines.push(two_col(
        "Advances (-)",
        &format!("Rs. {}", format_inr_plain(s.total_advances)),
        cols,
    ));
    lines.push(two_col(
        "CLOSING BAL",
        &format!("Rs. {}", format_inr_plain(s.closing_balance)),
        cols,
    ));
    lines.push(sep.clone());

    lines.push(two_col(
        "Crates Iss / Ret",
        &format!("+{} / -{}", s.crates_issued, s.crates_returned),
        cols,
    ));
    lines.push(two_col(
        "Crates Pending",
        &format!("{} pcs", s.crates_pending_total),
        cols,
    ));
    lines.push(dsep);
    lines.push(center("Counts by Kushagra Karira", cols));
    lines.push(center("kushagrakarira.com | JJ Fruits", cols));

    lines.join("\n")
}

/// Renders raw ESC/POS bytes for the End-of-Day Purchase & Sale Z-Report.
pub fn render_day_summary_escpos(
    firm: &Firm,
    report: &DaySummaryReport,
    width: ThermalWidth,
) -> Vec<u8> {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let s = &report.summary;
    let mut out = Vec::with_capacity(768);

    out.extend_from_slice(&[0x1B, 0x40]); // init
    out.extend_from_slice(&[0x1B, 0x61, 0x01]); // center
    out.extend_from_slice(&[0x1B, 0x45, 0x01]); // bold on
    push_line(&mut out, &firm.name);
    out.extend_from_slice(&[0x1B, 0x45, 0x00]); // bold off
    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        push_line(&mut out, m);
    }
    push_line(&mut out, "DAY SUMMARY / Z-REPORT");
    push_line(&mut out, &report.date.format("%d-%m-%Y").to_string());

    out.extend_from_slice(&[0x1B, 0x61, 0x00]); // left
    push_line(&mut out, &dsep);
    push_line(
        &mut out,
        &two_col(
            "TOTAL PURCHASES",
            &format!("Rs. {}", format_inr_plain(s.total_purchase_value)),
            cols,
        ),
    );
    push_line(
        &mut out,
        &two_col(
            "TOTAL SALES",
            &format!("Rs. {}", format_inr_plain(s.total_sale_value)),
            cols,
        ),
    );
    push_line(
        &mut out,
        &two_col(
            "Comm. Spread",
            &format!("Rs. {}", format_inr_plain(s.patti_commission_spread)),
            cols,
        ),
    );
    push_line(&mut out, &sep);
    push_line(
        &mut out,
        &two_col(
            "Receipts (+)",
            &format!("Rs. {}", format_inr_plain(s.total_receipts)),
            cols,
        ),
    );
    push_line(
        &mut out,
        &two_col(
            "Payments/Adv (-)",
            &format!("Rs. {}", format_inr_plain(s.total_payments + s.total_advances)),
            cols,
        ),
    );
    out.extend_from_slice(&[0x1B, 0x45, 0x01]);
    push_line(
        &mut out,
        &two_col(
            "CLOSING BAL",
            &format!("Rs. {}", format_inr_plain(s.closing_balance)),
            cols,
        ),
    );
    out.extend_from_slice(&[0x1B, 0x45, 0x00]);
    push_line(&mut out, &sep);
    push_line(
        &mut out,
        &two_col(
            "Crates Iss/Ret",
            &format!("+{} / -{}", s.crates_issued, s.crates_returned),
            cols,
        ),
    );
    push_line(&mut out, &dsep);
    out.extend_from_slice(&[0x1B, 0x61, 0x01]); // center
    push_line(&mut out, "Counts by Kushagra Karira");
    push_line(&mut out, "kushagrakarira.com | JJ Fruits");
    out.extend_from_slice(&[0x0A, 0x0A, 0x0A, 0x1D, 0x56, 0x42, 0x00]); // feed & cut
    out
}

fn push_line(out: &mut Vec<u8>, text: &str) {
    for ch in text.chars() {
        if ch.is_ascii() {
            out.push(ch as u8);
        } else {
            out.push(b'?');
        }
    }
    out.push(b'\n');
}

fn center(text: &str, width: usize) -> String {
    let trimmed = if text.len() > width {
        &text[..width]
    } else {
        text
    };
    let pad = width.saturating_sub(trimmed.len()) / 2;
    format!("{}{}", " ".repeat(pad), trimmed)
}

fn two_col(left: &str, right: &str, width: usize) -> String {
    let space = width.saturating_sub(left.len() + right.len());
    if space >= 1 {
        format!("{left}{}{right}", " ".repeat(space))
    } else {
        format!("{left} {right}")
    }
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Renders a plain-text thermal Gate Pass / Dispatch LR slip (58mm/80mm).
pub fn render_dispatch_text(firm: &Firm, d: &Dispatch, width: ThermalWidth) -> String {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let mut lines = Vec::new();
    lines.push(center(&firm.name, cols));
    if let Some(m) = firm.mandi_name.as_deref().filter(|s| !s.is_empty()) {
        lines.push(center(m, cols));
    }
    lines.push(dsep.clone());
    lines.push(center("DISPATCH / LR GATE PASS", cols));
    lines.push(sep.clone());
    lines.push(two_col(
        &format!("LR: {}", d.display_number()),
        &format!("Dt: {}", d.dispatch_date.format("%d-%m-%y")),
        cols,
    ));
    lines.push(format!("Vehicle: {}", d.vehicle_no));
    if let Some(t) = d.transporter_name.as_deref().filter(|s| !s.is_empty()) {
        for l in wrap(&format!("Transporter: {t}"), cols) {
            lines.push(l);
        }
    }
    if !d.driver_name.is_empty() || !d.driver_phone.is_empty() {
        for l in wrap(
            &format!("Driver: {} {}", d.driver_name, d.driver_phone).trim().to_string(),
            cols,
        ) {
            lines.push(l);
        }
    }
    lines.push(format!(
        "Route: {} -> {}",
        if d.origin.is_empty() { "-" } else { &d.origin },
        if d.destination.is_empty() { "-" } else { &d.destination }
    ));
    if let Some(b) = d.linked_bill_no.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("Bill Ref: {b}"));
    }
    lines.push(sep.clone());
    lines.push(two_col(
        &format!("Pkgs: {}", d.pkgs_count),
        &format!("Wt: {} kg", d.weight_kg.normalize()),
        cols,
    ));
    lines.push(two_col("Freight", &format!("Rs. {}", format_inr_plain(d.freight_amount)), cols));
    if d.hamali_amount > rust_decimal::Decimal::ZERO {
        lines.push(two_col("Loading", &format!("Rs. {}", format_inr_plain(d.hamali_amount)), cols));
    }
    lines.push(two_col("Advance", &format!("Rs. {}", format_inr_plain(d.advance_paid)), cols));
    lines.push(dsep.clone());
    lines.push(two_col(
        "BALANCE PAYABLE",
        &format!("Rs. {}", format_inr_plain(d.balance_payable())),
        cols,
    ));
    lines.push(dsep);
    if !d.notes.trim().is_empty() {
        for l in wrap(&format!("Note: {}", d.notes.trim()), cols) {
            lines.push(l);
        }
    }
    lines.push(String::new());
    lines.push(two_col("Driver Sign", "Auth. Sign", cols));
    lines.push(sep);
    lines.push(center("Counts by Kushagra Karira", cols));
    lines.join("\n")
}

/// Renders raw ESC/POS bytes for a Dispatch / LR Gate Pass slip.
pub fn render_dispatch_escpos(firm: &Firm, d: &Dispatch, width: ThermalWidth) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(&[0x1B, 0x40]); // init
    out.extend_from_slice(&[0x1B, 0x61, 0x00]); // left align
    let text = render_dispatch_text(firm, d, width);
    for line in text.lines() {
        push_line(&mut out, line);
    }
    out.extend_from_slice(b"\n\n\n");
    out.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]); // partial cut (stripped for manual tear)
    out
}

/// Renders a crisp ESC/POS alignment & width test slip for **Seznik DEV** / 58mm / 80mm printers.
pub fn render_test_slip_escpos(
    firm: &Firm,
    width: ThermalWidth,
    printer_label: &str,
) -> Vec<u8> {
    let cols = width.columns();
    let sep = "-".repeat(cols);
    let dsep = "=".repeat(cols);
    let mut out = Vec::with_capacity(384);
    out.extend_from_slice(&[0x1B, 0x40]); // init
    out.extend_from_slice(&[0x1B, 0x61, 0x01]); // center
    out.extend_from_slice(&[0x1B, 0x45, 0x01]); // bold on
    push_line(&mut out, &firm.name);
    push_line(&mut out, "THERMAL PRINTER TEST");
    out.extend_from_slice(&[0x1B, 0x45, 0x00]); // bold off
    push_line(&mut out, width.label());
    out.extend_from_slice(&[0x1B, 0x61, 0x00]); // left
    push_line(&mut out, &dsep);
    push_line(&mut out, &format!("Printer: {}", if printer_label.trim().is_empty() { "Default" } else { printer_label.trim() }));
    push_line(&mut out, &two_col("Left Edge", "Right Edge", cols));
    push_line(&mut out, &sep);
    let ruler: String = (1..=cols).map(|i| char::from_digit((i % 10) as u32, 10).unwrap()).collect();
    push_line(&mut out, &ruler);
    push_line(&mut out, &sep);
    push_line(&mut out, "If edges align cleanly, your");
    push_line(&mut out, "Seznik DEV / ESC-POS setup OK!");
    push_line(&mut out, &dsep);
    push_line(&mut out, &center("Counts by Kushagra Karira", cols));
    push_line(&mut out, &center("kushagrakarira.com | JJ Fruits", cols));
    out.extend_from_slice(b"\n\n\n");
    out.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use counts_core::{PaymentMode, VoucherStatus, VoucherType};
    use rust_decimal::Decimal;
    use uuid::Uuid;

    #[test]
    fn generates_thermal_text_and_escpos() {
        let firm = Firm {
            id: Uuid::new_v4(),
            name: "Test Mandi Firm".into(),
            legal_name: None,
            mandi_name: Some("APMC Yard".into()),
            address: None,
            city: None,
            state: None,
            phone: Some("9999999999".into()),
            gstin: None,
            license_no: Some("LIC-01".into()),
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };
        let voucher = Voucher {
            id: Uuid::new_v4(),
            firm_id: firm.id,
            voucher_no: 42,
            voucher_prefix: "RC".into(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            voucher_type: VoucherType::Receipt,
            payment_mode: PaymentMode::Cash,
            party_id: None,
            party_name_snap: Some("Ramesh Patil".into()),
            amount: Decimal::from(12500),
            reference_no: Some("PT-10".into()),
            narration: "Onion payment".into(),
            notes: String::new(),
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: "Owner".into(),
            workstation: Some("counter-1".into()),
            created_at: chrono::Utc::now(),
            entries: Vec::new(),
        };

        let txt = render_voucher_text(&firm, &voucher, ThermalWidth::Mm58);
        assert!(txt.contains("RC-00042"));
        assert!(txt.contains("Rs. 12,500.00"));

        let bytes = render_voucher_escpos(&firm, &voucher, ThermalWidth::Mm80);
        assert!(bytes.starts_with(&[0x1B, 0x40]));
        assert!(bytes.ends_with(&[0x1D, 0x56, 0x42, 0x00]));
    }

    #[test]
    fn renders_day_summary_thermal() {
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
                total_purchase_value: Decimal::from(36320),
                total_sale_value: Decimal::from(44720),
                closing_balance: Decimal::from(255050),
                ..Default::default()
            },
            purchases: Vec::new(),
            sales: Vec::new(),
            commodities: Vec::new(),
        };
        let txt = render_day_summary_text(&firm, &report, ThermalWidth::Mm58);
        assert!(txt.contains("DAY SUMMARY / Z-REPORT"));
        assert!(txt.contains("36,320.00"));
        assert!(txt.contains("44,720.00"));

        let bin = render_day_summary_escpos(&firm, &report, ThermalWidth::Mm80);
        assert!(bin.starts_with(&[0x1B, 0x40]));
        assert!(bin.ends_with(&[0x1D, 0x56, 0x42, 0x00]));
    }
}
