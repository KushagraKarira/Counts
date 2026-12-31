use chrono::NaiveDate;
use counts_core::{
    CashbookSummary, Firm, Voucher, VoucherStatus, VoucherType, amount_in_words_inr,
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
                    "Payments/Udhaar (-)",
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
    let mut objects: Vec<String> = Vec::new();
    // 1: Catalog, 2: Pages, 3: F1 Helvetica, 4: F2 Helvetica-Bold
    objects.push(String::new());
    objects.push(String::new());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into());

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
            narration: "Kisan patti payout".into(),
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
}
