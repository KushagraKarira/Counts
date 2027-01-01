use crate::{
    AgeingReport, BatchRecord, CreditNote, DaySummaryReport, Dispatch, FinancialReportsBundle,
    PartyCrateBalance, PartyStatement, Trade, Voucher,
};

/// RFC 4180 CSV builder with UTF-8 BOM so Microsoft Excel opens ₹ symbols properly.
pub struct CsvBuilder {
    buf: String,
}

impl Default for CsvBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl CsvBuilder {
    pub fn new() -> Self {
        // UTF-8 BOM ensures Excel/LibreOffice recognize UTF-8 (for ₹ and em-dashes).
        let mut buf = String::with_capacity(1024);
        buf.push('\u{FEFF}');
        Self { buf }
    }

    pub fn row<I, S>(&mut self, cells: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut first = true;
        for cell in cells {
            if !first {
                self.buf.push(',');
            }
            first = false;
            push_escaped(&mut self.buf, cell.as_ref());
        }
        self.buf.push_str("\r\n");
        self
    }

    pub fn finish(self) -> Vec<u8> {
        self.buf.into_bytes()
    }
}

fn push_escaped(out: &mut String, val: &str) {
    let needs_quote = val.contains([',', '"', '\n', '\r']);
    if needs_quote {
        out.push('"');
        for ch in val.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    } else {
        out.push_str(val);
    }
}

pub fn export_vouchers_csv(vouchers: &[Voucher]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Voucher #",
        "Date",
        "Type",
        "Party",
        "Payment Mode",
        "Reference",
        "Narration",
        "Notes",
        "Amount (INR)",
        "Status",
        "Created By",
        "Workstation",
    ]);
    for v in vouchers {
        c.row([
            v.display_number(),
            v.voucher_date.format("%Y-%m-%d").to_string(),
            v.voucher_type.label().to_string(),
            v.party_name_snap.clone().unwrap_or_default(),
            v.payment_mode.label().to_string(),
            v.reference_no.clone().unwrap_or_default(),
            v.narration.clone(),
            v.notes.clone(),
            format!("{:.2}", v.amount),
            v.status.as_str().to_string(),
            v.created_by.clone(),
            v.workstation.clone().unwrap_or_default(),
        ]);
    }
    c.finish()
}

pub fn export_trades_csv(trades: &[Trade]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Bill #",
        "Date",
        "Mode",
        "Seller / Vendor",
        "Buyer / Customer",
        "Fruit Items",
        "Packages",
        "Net Weight (kg)",
        "Gross (INR)",
        "Charges (INR)",
        "Net Amount (INR)",
        "Status",
        "Notes",
    ]);
    for t in trades {
        let items = t
            .lines
            .iter()
            .map(|l| format!("{} ({})", l.commodity_name, l.bags_or_crates))
            .collect::<Vec<_>>()
            .join("; ");
        let pkgs: i32 = t.lines.iter().map(|l| l.bags_or_crates).sum();
        let wt: rust_decimal::Decimal = t.lines.iter().map(|l| l.net_weight).sum();
        c.row([
            t.display_number(),
            t.trade_date.format("%Y-%m-%d").to_string(),
            t.trade_mode.label().to_string(),
            t.seller_name.clone().unwrap_or_default(),
            t.buyer_name.clone().unwrap_or_default(),
            items,
            pkgs.to_string(),
            wt.normalize().to_string(),
            format!("{:.2}", t.gross_amount),
            format!("{:.2}", t.total_charges),
            format!("{:.2}", t.net_amount),
            t.status.as_str().to_string(),
            t.notes.clone().unwrap_or_default(),
        ]);
    }
    c.finish()
}

pub fn export_party_statement_csv(stmt: &PartyStatement, only_purchase_sale: bool) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Party",
        &stmt.party.name,
        "Period",
        &format!(
            "{} to {}",
            stmt.from_date.format("%Y-%m-%d"),
            stmt.to_date.format("%Y-%m-%d")
        ),
    ]);
    c.row([
        "Date",
        "Voucher / Bill #",
        "Type",
        "Narration",
        "Debit (INR)",
        "Credit (INR)",
        "Running Balance (INR)",
        "Side",
        "Status",
    ]);
    c.row([
        stmt.from_date.format("%Y-%m-%d").to_string(),
        String::new(),
        "Opening Balance".to_string(),
        String::new(),
        String::new(),
        String::new(),
        format!("{:.2}", stmt.opening_balance),
        stmt.opening_side.as_str().to_uppercase(),
        String::new(),
    ]);
    let mut f_dr = rust_decimal::Decimal::ZERO;
    let mut f_cr = rust_decimal::Decimal::ZERO;
    for r in stmt
        .rows
        .iter()
        .filter(|r| !only_purchase_sale || r.is_purchase_or_sale())
    {
        if r.status == crate::VoucherStatus::Posted {
            f_dr += r.debit;
            f_cr += r.credit;
        }
        c.row([
            r.date.format("%Y-%m-%d").to_string(),
            r.voucher_no.clone(),
            r.voucher_type.label().to_string(),
            r.narration.clone(),
            format!("{:.2}", r.debit),
            format!("{:.2}", r.credit),
            if only_purchase_sale {
                String::new()
            } else {
                format!("{:.2}", r.running_balance)
            },
            if only_purchase_sale {
                String::new()
            } else {
                r.running_side.as_str().to_uppercase()
            },
            r.status.as_str().to_string(),
        ]);
    }
    let closing_lbl = if only_purchase_sale {
        "Overall Closing Balance (all vouchers)"
    } else {
        "Closing Balance"
    };
    c.row([
        stmt.to_date.format("%Y-%m-%d").to_string(),
        String::new(),
        closing_lbl.to_string(),
        String::new(),
        format!("{:.2}", f_dr),
        format!("{:.2}", f_cr),
        format!("{:.2}", stmt.closing_balance),
        stmt.closing_side.as_str().to_uppercase(),
        String::new(),
    ]);
    c.finish()
}

pub fn export_credit_notes_csv(notes: &[CreditNote]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Note #",
        "Date",
        "Type",
        "Party",
        "Original Bill #",
        "Reason",
        "Notes",
        "Amount (INR)",
        "Status",
        "Created By",
    ]);
    for n in notes {
        c.row([
            n.display_number(),
            n.note_date.format("%Y-%m-%d").to_string(),
            n.note_type.label().to_string(),
            n.party_name.clone(),
            n.original_bill_no.clone().unwrap_or_default(),
            n.reason.clone(),
            n.notes.clone(),
            format!("{:.2}", n.amount),
            n.status.as_str().to_string(),
            n.created_by.clone(),
        ]);
    }
    c.finish()
}

pub fn export_dispatches_csv(dispatches: &[Dispatch]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "LR / Dispatch #",
        "Date",
        "Vehicle No",
        "Transporter",
        "Driver Name",
        "Driver Phone",
        "Origin",
        "Destination",
        "Bill #",
        "Packages",
        "Weight (kg)",
        "Freight (INR)",
        "Loading (INR)",
        "Advance Paid (INR)",
        "Balance Payable (INR)",
        "Status",
        "Notes",
    ]);
    for d in dispatches {
        c.row([
            d.display_number(),
            d.dispatch_date.format("%Y-%m-%d").to_string(),
            d.vehicle_no.clone(),
            d.transporter_name.clone().unwrap_or_default(),
            d.driver_name.clone(),
            d.driver_phone.clone(),
            d.origin.clone(),
            d.destination.clone(),
            d.linked_bill_no.clone().unwrap_or_default(),
            d.pkgs_count.to_string(),
            d.weight_kg.normalize().to_string(),
            format!("{:.2}", d.freight_amount),
            format!("{:.2}", d.hamali_amount),
            format!("{:.2}", d.advance_paid),
            format!("{:.2}", d.balance_payable()),
            d.status.label().to_string(),
            d.notes.clone(),
        ]);
    }
    c.finish()
}

pub fn export_ageing_csv(rep: &AgeingReport) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Side",
        "Party",
        "Open Bills",
        "0-7 Days",
        "8-15 Days",
        "16-30 Days",
        "31-60 Days",
        "60+ Days",
        "Total Outstanding (INR)",
        "Max Age (Days)",
        "Oldest Bill Date",
    ]);
    for r in rep
        .receivable_parties
        .iter()
        .chain(rep.payable_parties.iter())
    {
        c.row([
            r.side.label().to_string(),
            r.party_name.clone(),
            r.open_bill_count.to_string(),
            format!("{:.2}", r.bucket_0_7),
            format!("{:.2}", r.bucket_8_15),
            format!("{:.2}", r.bucket_16_30),
            format!("{:.2}", r.bucket_31_60),
            format!("{:.2}", r.bucket_60_plus),
            format!("{:.2}", r.total_outstanding),
            r.max_age_days.to_string(),
            r.oldest_bill_date.format("%Y-%m-%d").to_string(),
        ]);
    }
    c.finish()
}

pub fn export_crate_balances_csv(balances: &[PartyCrateBalance]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Party",
        "Crate / Box Type",
        "Issued",
        "Returned",
        "Pending",
        "Deposit Value (INR)",
    ]);
    for b in balances {
        c.row([
            b.party_name.clone(),
            b.crate_type_name.clone(),
            b.issued_qty.to_string(),
            b.returned_qty.to_string(),
            b.pending_qty.to_string(),
            format!("{:.2}", b.deposit_value),
        ]);
    }
    c.finish()
}

pub fn export_mis_batches_csv(batches: &[BatchRecord]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Bill #",
        "Date",
        "Mode",
        "Lot",
        "Commodity",
        "Seller",
        "Buyer",
        "Packages",
        "Gross Wt",
        "Tare Wt",
        "Net Wt",
        "Rate",
        "Amount (INR)",
        "Status",
    ]);
    for b in batches {
        c.row([
            b.bill_no.clone(),
            b.trade_date.format("%Y-%m-%d").to_string(),
            b.trade_mode.label().to_string(),
            b.lot_no.clone().unwrap_or_default(),
            b.commodity_name.clone(),
            b.seller_name.clone().unwrap_or_default(),
            b.buyer_name.clone().unwrap_or_default(),
            b.bags_or_crates.to_string(),
            b.gross_weight.normalize().to_string(),
            b.tare_weight.normalize().to_string(),
            b.net_weight.normalize().to_string(),
            format!("{:.2}", b.rate),
            format!("{:.2}", b.line_amount),
            b.status.as_str().to_string(),
        ]);
    }
    c.finish()
}

pub fn export_day_summary_csv(rep: &DaySummaryReport) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row(["Side", "Bill #", "Mode", "Party", "Items", "Packages", "Weight (kg)", "Gross", "Charges", "Net", "Status"]);
    for r in &rep.purchases {
        c.row([
            "Purchase".to_string(),
            r.bill_no.clone(),
            r.trade_mode.label().to_string(),
            r.party_name.clone(),
            r.items_summary.clone(),
            r.total_pkgs.to_string(),
            r.total_weight.normalize().to_string(),
            format!("{:.2}", r.gross_amount),
            format!("{:.2}", r.charges_amount),
            format!("{:.2}", r.net_amount),
            r.status.as_str().to_string(),
        ]);
    }
    for r in &rep.sales {
        c.row([
            "Sale".to_string(),
            r.bill_no.clone(),
            r.trade_mode.label().to_string(),
            r.party_name.clone(),
            r.items_summary.clone(),
            r.total_pkgs.to_string(),
            r.total_weight.normalize().to_string(),
            format!("{:.2}", r.gross_amount),
            format!("{:.2}", r.charges_amount),
            format!("{:.2}", r.net_amount),
            r.status.as_str().to_string(),
        ]);
    }
    c.finish()
}

pub fn export_trial_balance_csv(fin: &FinancialReportsBundle) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row(["Code", "Account", "Type", "Closing Debit (INR)", "Closing Credit (INR)"]);
    for row in &fin.trial_balance.rows {
        c.row([
            row.code.clone(),
            row.name.clone(),
            row.account_type.as_str().to_string(),
            format!("{:.2}", row.closing_dr),
            format!("{:.2}", row.closing_cr),
        ]);
    }
    c.row([
        String::new(),
        "TOTAL".to_string(),
        String::new(),
        format!("{:.2}", fin.trial_balance.total_closing_dr),
        format!("{:.2}", fin.trial_balance.total_closing_cr),
    ]);
    c.finish()
}

pub fn export_fruit_stock_csv(rows: &[crate::FruitStockRow]) -> Vec<u8> {
    let mut c = CsvBuilder::new();
    c.row([
        "Fruit",
        "Unit",
        "Purchased Pkgs",
        "Purchased Wt (kg)",
        "Purchased Value (INR)",
        "Sold Pkgs",
        "Sold Wt (kg)",
        "Sold Value (INR)",
        "Commission Pkgs",
        "Commission Wt (kg)",
        "Live Balance Pkgs",
        "Live Balance Wt (kg)",
        "Avg Buy Rate",
        "Avg Sale Rate",
        "Est. Stock Value (INR)",
    ]);
    for r in rows {
        c.row([
            r.commodity_name.clone(),
            r.unit.clone(),
            r.purchased_pkgs.to_string(),
            r.purchased_weight.normalize().to_string(),
            format!("{:.2}", r.purchased_value),
            r.sold_pkgs.to_string(),
            r.sold_weight.normalize().to_string(),
            format!("{:.2}", r.sold_value),
            r.commission_pkgs.to_string(),
            r.commission_weight.normalize().to_string(),
            r.balance_pkgs.to_string(),
            r.balance_weight.normalize().to_string(),
            format!("{:.2}", r.avg_purchase_rate),
            format!("{:.2}", r.avg_sale_rate),
            format!("{:.2}", r.est_stock_value),
        ]);
    }
    c.finish()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkImportKind {
    Fruit,
    Customer,
    Supplier,
    Transporter,
    DirectExpense,
    IndirectExpense,
    Narration,
}

impl BulkImportKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "fruit" | "fruits" | "commodity" => Some(Self::Fruit),
            "customer" | "customers" | "buyer" => Some(Self::Customer),
            "supplier" | "suppliers" | "vendor" | "farmer" => Some(Self::Supplier),
            "transporter" | "transporters" => Some(Self::Transporter),
            "direct_expense" | "direct expense" | "direct" => Some(Self::DirectExpense),
            "indirect_expense" | "indirect expense" | "indirect" | "expense" | "expenses" => {
                Some(Self::IndirectExpense)
            }
            "narration" | "narrations" => Some(Self::Narration),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BulkImportRow {
    pub kind: BulkImportKind,
    pub code: Option<String>,
    pub name: String,
    pub unit_or_side: String,
    pub rate_or_opening: rust_decimal::Decimal,
    pub credit_limit: Option<rust_decimal::Decimal>,
    pub phone: Option<String>,
    pub city: Option<String>,
    pub notes: Option<String>,
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            cols.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    cols.push(cur.trim().to_string());
    cols
}

pub fn parse_bulk_import_csv(csv_text: &str) -> Result<Vec<BulkImportRow>, String> {
    let text = csv_text.strip_prefix('\u{feff}').unwrap_or(csv_text);
    let mut out = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols = split_csv_line(line);
        let first = cols.first().map(|s| s.as_str()).unwrap_or("");
        if idx == 0 && first.eq_ignore_ascii_case("kind") {
            continue;
        }
        let Some(kind) = BulkImportKind::parse(first) else {
            return Err(format!(
                "Line {}: unknown kind '{}'. Expected fruit, customer, supplier, transporter, direct_expense, indirect_expense, or narration.",
                idx + 1,
                first
            ));
        };
        let get = |i: usize| cols.get(i).map(|s| s.trim()).unwrap_or("");
        let opt = |i: usize| {
            let s = get(i);
            if s.is_empty() { None } else { Some(s.to_string()) }
        };
        let name = get(2).to_string();
        if name.is_empty() {
            return Err(format!("Line {}: missing name/text in column 3.", idx + 1));
        }
        let rate_or_opening = if get(4).is_empty() {
            rust_decimal::Decimal::ZERO
        } else {
            crate::money::parse_amount(get(4)).map_err(|e| {
                format!("Line {}: invalid rate/opening '{}': {e}", idx + 1, get(4))
            })?
        };
        let credit_limit = if get(5).is_empty() {
            None
        } else {
            Some(crate::money::parse_amount(get(5)).map_err(|e| {
                format!("Line {}: invalid credit limit '{}': {e}", idx + 1, get(5))
            })?)
        };
        out.push(BulkImportRow {
            kind,
            code: opt(1),
            name,
            unit_or_side: get(3).to_string(),
            rate_or_opening,
            credit_limit,
            phone: opt(6),
            city: opt(7),
            notes: opt(8),
        });
    }
    if out.is_empty() {
        return Err("CSV file has no data rows.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_rfc4180_cells_and_prefixes_utf8_bom() {
        let mut c = CsvBuilder::new();
        c.row(["Header", "Notes"]);
        c.row(["JJ, \"Fruits\"", "Line1\nLine2"]);
        let bytes = c.finish();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = std::str::from_utf8(&bytes[3..]).unwrap();
        assert_eq!(text, "Header,Notes\r\n\"JJ, \"\"Fruits\"\"\",\"Line1\nLine2\"\r\n");
    }

    #[test]
    fn parses_repo_bulk_import_template() {
        let tpl = include_str!("../../../templates/counts_bulk_import_template.csv");
        let rows = parse_bulk_import_csv(tpl).unwrap();
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::Fruit));
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::Customer));
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::Supplier));
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::Transporter));
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::DirectExpense));
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::IndirectExpense));
        assert!(rows.iter().any(|r| r.kind == BulkImportKind::Narration));
    }
}
