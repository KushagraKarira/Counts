use chrono::NaiveDate;
use counts_core::{
    AgeingReport, BatchRecord, BillSide, CashbookSummary, ChargeSide, CrateOverviewSummary,
    CreditNote, CreditNoteStatus, DaySummaryReport, DayTradeRow, Dispatch, DispatchStatus,
    FinancialReportsBundle, Firm, MisSummary, PartyCrateBalance, PartyStatement, Trade, TradeMode,
    TradeStatus, Voucher, VoucherStatus, VoucherType, amount_in_words_inr, format_balance_plain,
    format_inr_plain,
};


mod crates_mis;
mod reports;
mod statements;
mod trades;
mod vouchers;

#[cfg(test)]
mod tests;

pub use crates_mis::{render_crate_balance_pdf, render_mis_batches_pdf};
pub use reports::{
    FinancialPdfKind, render_ageing_pdf, render_day_summary_pdf, render_financial_report_pdf,
};
pub use statements::render_party_statement_pdf;
pub use trades::{render_credit_note_pdf, render_dispatch_pdf, render_trade_pdf};
pub use vouchers::{render_daybook_pdf, render_voucher_pdf};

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

