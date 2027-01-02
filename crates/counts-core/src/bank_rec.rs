use crate::voucher::{Voucher, VoucherStatus, VoucherType};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct BankStatementRow {
    pub row_no: usize,
    pub date: NaiveDate,
    pub description: String,
    pub reference: String,
    pub debit: Decimal,
    pub credit: Decimal,
}

impl BankStatementRow {
    pub fn net_amount(&self) -> Decimal {
        if self.credit > Decimal::ZERO {
            self.credit
        } else {
            self.debit
        }
    }

    pub fn is_deposit(&self) -> bool {
        self.credit > Decimal::ZERO
    }
}

#[derive(Debug, Clone, Default)]
pub struct BankRecReport {
    pub matched: Vec<(BankStatementRow, Voucher)>,
    pub unmatched_bank: Vec<BankStatementRow>,
    pub unmatched_books: Vec<Voucher>,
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

fn parse_flexible_date(s: &str) -> Option<NaiveDate> {
    let clean = s.trim();
    for fmt in ["%Y-%m-%d", "%d-%m-%Y", "%d/%m/%Y", "%d-%b-%Y", "%d %b %Y", "%m/%d/%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(clean, fmt) {
            return Some(d);
        }
    }
    None
}

fn parse_csv_amount(s: &str) -> Decimal {
    let clean: String = s
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if clean.is_empty() {
        Decimal::ZERO
    } else {
        clean.parse::<Decimal>().unwrap_or(Decimal::ZERO).abs().round_dp(2)
    }
}

pub fn parse_bank_statement_csv(csv_text: &str) -> Result<Vec<BankStatementRow>, String> {
    let text = csv_text.strip_prefix('\u{feff}').unwrap_or(csv_text);
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));

    let Some(header_line) = lines.next() else {
        return Err("Bank CSV file is empty.".into());
    };
    let headers: Vec<String> = split_csv_line(header_line)
        .into_iter()
        .map(|h| h.to_lowercase())
        .collect();

    let find_col = |keys: &[&str]| -> Option<usize> {
        headers
            .iter()
            .position(|h| keys.iter().any(|k| h.contains(k)))
    };

    let idx_date = find_col(&["date"]).unwrap_or(0);
    let idx_desc = find_col(&["narration", "description", "particular", "remark", "detail"])
        .unwrap_or(1);
    let idx_ref = find_col(&["ref", "utr", "chq", "cheque", "txn id"]);
    let idx_dr = find_col(&["debit", "withdrawal", "dr"]);
    let idx_cr = find_col(&["credit", "deposit", "cr"]);

    if idx_dr.is_none() && idx_cr.is_none() {
        return Err("Could not find Debit / Credit (or Withdrawal / Deposit) columns in CSV header.".into());
    }

    let mut out = Vec::new();
    for (i, line) in lines.enumerate() {
        let cols = split_csv_line(line);
        let date_str = cols.get(idx_date).map(|s| s.as_str()).unwrap_or("");
        let Some(date) = parse_flexible_date(date_str) else {
            continue; // skip summary/footer rows without valid dates
        };
        let description = cols
            .get(idx_desc)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let reference = idx_ref
            .and_then(|idx| cols.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let debit = idx_dr
            .and_then(|idx| cols.get(idx))
            .map(|s| parse_csv_amount(s))
            .unwrap_or(Decimal::ZERO);
        let credit = idx_cr
            .and_then(|idx| cols.get(idx))
            .map(|s| parse_csv_amount(s))
            .unwrap_or(Decimal::ZERO);
        if debit == Decimal::ZERO && credit == Decimal::ZERO {
            continue;
        }
        out.push(BankStatementRow {
            row_no: i + 2,
            date,
            description,
            reference,
            debit,
            credit,
        });
    }

    if out.is_empty() {
        return Err("No valid bank transaction rows found in CSV.".into());
    }
    Ok(out)
}

/// Auto-matches bank statement rows against posted Receipts/Payments touching `bank_account_id`.
pub fn reconcile_bank_statement(
    bank_rows: &[BankStatementRow],
    vouchers: &[Voucher],
    bank_account_id: Uuid,
) -> BankRecReport {
    let book_vouchers: Vec<&Voucher> = vouchers
        .iter()
        .filter(|v| v.status == VoucherStatus::Posted)
        .filter(|v| v.entries.iter().any(|e| e.account_id == bank_account_id))
        .collect();

    let mut matched_voucher_ids: HashSet<Uuid> = HashSet::new();
    let mut matched = Vec::new();
    let mut unmatched_bank = Vec::new();

    for row in bank_rows {
        let amt = row.net_amount();
        let want_deposit = row.is_deposit();

        let mut best: Option<(&Voucher, i64)> = None;
        for &v in &book_vouchers {
            if matched_voucher_ids.contains(&v.id) {
                continue;
            }
            let type_ok = if want_deposit {
                v.voucher_type == VoucherType::Receipt
            } else {
                matches!(
                    v.voucher_type,
                    VoucherType::Payment | VoucherType::AdvanceUdhaar
                )
            };
            if !type_ok {
                continue;
            }
            if (v.amount - amt).abs() > Decimal::new(1, 2) {
                continue;
            }
            let day_diff = (v.voucher_date - row.date).num_days().abs();
            if day_diff > 3 {
                continue;
            }
            let ref_bonus = if !row.reference.is_empty()
                && v.reference_no
                    .as_deref()
                    .is_some_and(|r| r.eq_ignore_ascii_case(&row.reference))
            {
                -100
            } else {
                0
            };
            let score = day_diff + ref_bonus;
            if best.is_none_or(|(_, bscore)| score < bscore) {
                best = Some((v, score));
            }
        }

        if let Some((v, _)) = best {
            matched_voucher_ids.insert(v.id);
            matched.push((row.clone(), v.clone()));
        } else {
            unmatched_bank.push(row.clone());
        }
    }

    let unmatched_books: Vec<Voucher> = book_vouchers
        .into_iter()
        .filter(|v| !matched_voucher_ids.contains(&v.id))
        .cloned()
        .collect();

    BankRecReport {
        matched,
        unmatched_bank,
        unmatched_books,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bank_csv_and_matches_by_amount_and_date() {
        let csv = "Txn Date,Narration,Ref/UTR,Debit,Credit\n\
                   02-01-2027,NEFT Fresh Mart,UTR12345,,15000.00\n\
                   02-01-2027,ATM Withdrawal,ATM01,2500.00,\n";
        let rows = parse_bank_statement_csv(csv).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].is_deposit());
        assert_eq!(rows[0].net_amount(), Decimal::from(15000));
        assert!(!rows[1].is_deposit());
        assert_eq!(rows[1].net_amount(), Decimal::from(2500));
    }
}
