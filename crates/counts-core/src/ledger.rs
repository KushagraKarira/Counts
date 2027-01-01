use crate::domain::{BalanceSide, Party};
use crate::voucher::{PaymentMode, VoucherStatus, VoucherType};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Converts an unsigned amount + Dr/Cr side into a signed value (`Dr` = positive, `Cr` = negative).
pub fn signed_amount(amount: Decimal, side: BalanceSide) -> Decimal {
    let abs = amount.abs();
    match side {
        BalanceSide::Dr => abs,
        BalanceSide::Cr => -abs,
    }
}

/// Converts a signed balance back into an unsigned magnitude + Dr/Cr side.
pub fn unsigned_with_side(signed: Decimal) -> (Decimal, BalanceSide) {
    if signed.is_sign_negative() && !signed.is_zero() {
        (signed.abs().round_dp(2), BalanceSide::Cr)
    } else {
        (signed.round_dp(2), BalanceSide::Dr)
    }
}

/// Formats an amount with explicit `Dr` or `Cr` suffix (e.g. `₹ 12,500.00 Dr`).
pub fn format_balance_inr(amount: Decimal, side: BalanceSide) -> String {
    if amount.is_zero() {
        "₹ 0.00".to_string()
    } else {
        let suffix = match side {
            BalanceSide::Dr => "Dr",
            BalanceSide::Cr => "Cr",
        };
        format!("{} {suffix}", crate::money::format_inr(amount.abs()))
    }
}

/// Plain ASCII-safe balance string for PDF statements (`Rs. 12,500.00 Dr`).
pub fn format_balance_plain(amount: Decimal, side: BalanceSide) -> String {
    if amount.is_zero() {
        "0.00".to_string()
    } else {
        let suffix = match side {
            BalanceSide::Dr => "Dr",
            BalanceSide::Cr => "Cr",
        };
        format!("{} {suffix}", crate::money::format_inr_plain(amount.abs()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyBalanceSummary {
    pub party: Party,
    pub total_debit: Decimal,
    pub total_credit: Decimal,
    pub closing_balance: Decimal,
    pub closing_side: BalanceSide,
    pub entry_count: usize,
    pub over_credit_limit: bool,
}

impl PartyBalanceSummary {
    pub fn from_totals(
        party: Party,
        total_debit: Decimal,
        total_credit: Decimal,
        entry_count: usize,
    ) -> Self {
        let opening_signed = signed_amount(party.opening_balance, party.opening_side);
        let closing_signed = opening_signed + total_debit - total_credit;
        let (closing_balance, closing_side) = unsigned_with_side(closing_signed);
        let over_credit_limit = match party.credit_limit {
            Some(limit) if limit > Decimal::ZERO && closing_side == BalanceSide::Dr => {
                closing_balance > limit
            }
            _ => false,
        };

        Self {
            party,
            total_debit: total_debit.round_dp(2),
            total_credit: total_credit.round_dp(2),
            closing_balance,
            closing_side,
            entry_count,
            over_credit_limit,
        }
    }

    pub fn credit_limit_status(&self) -> CreditLimitStatus {
        let Some(limit) = self.party.credit_limit else {
            return CreditLimitStatus::Ok;
        };
        if limit <= Decimal::ZERO || self.closing_side != BalanceSide::Dr || self.closing_balance <= Decimal::ZERO {
            return CreditLimitStatus::Ok;
        }
        if self.closing_balance > limit {
            return CreditLimitStatus::OverLimit {
                used: self.closing_balance,
                limit,
                excess: (self.closing_balance - limit).round_dp(2),
            };
        }
        let pct = ((self.closing_balance * Decimal::from(100)) / limit).round_dp(0);
        if pct >= Decimal::from(80) {
            CreditLimitStatus::NearLimit {
                used: self.closing_balance,
                limit,
                pct,
            }
        } else {
            CreditLimitStatus::Ok
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditLimitStatus {
    Ok,
    NearLimit {
        used: Decimal,
        limit: Decimal,
        pct: Decimal,
    },
    OverLimit {
        used: Decimal,
        limit: Decimal,
        excess: Decimal,
    },
}

/// Builds a `https://wa.me/...` reminder URL for a party approaching or exceeding their credit limit.
pub fn credit_limit_whatsapp_url(
    firm_name: &str,
    party: &Party,
    used: Decimal,
    limit: Decimal,
) -> Option<String> {
    let raw_phone = party.phone.as_deref()?.trim();
    let digits: String = raw_phone.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 10 {
        return None;
    }
    let phone = if digits.len() == 10 {
        format!("91{digits}")
    } else {
        digits
    };
    let msg = if used > limit {
        format!(
            "Namaste {},\nFrom {}: Your current receivable balance is {} against your credit limit of {} (exceeded by {}). Please arrange payment at your earliest convenience.",
            party.name,
            firm_name,
            crate::money::format_inr(used),
            crate::money::format_inr(limit),
            crate::money::format_inr((used - limit).round_dp(2)),
        )
    } else {
        format!(
            "Namaste {},\nFrom {}: Gentle reminder that your current receivable balance is {}, approaching your credit limit of {}.",
            party.name,
            firm_name,
            crate::money::format_inr(used),
            crate::money::format_inr(limit),
        )
    };
    let encoded: String = msg
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "%20".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    Some(format!("https://wa.me/{phone}?text={encoded}"))
}

use crate::trade::{TradeCharge, TradeLine, TradeMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeLedgerDetail {
    pub trade_mode: TradeMode,
    pub bill_no: String,
    pub lines: Vec<TradeLine>,
    pub charges: Vec<TradeCharge>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawPartyEntry {
    pub voucher_id: Uuid,
    pub date: NaiveDate,
    pub voucher_no: String,
    pub voucher_type: VoucherType,
    pub payment_mode: PaymentMode,
    pub reference_no: Option<String>,
    pub narration: String,
    #[serde(default)]
    pub notes: String,
    pub trade_details: Option<TradeLedgerDetail>,
    pub debit: Decimal,
    pub credit: Decimal,
    pub status: VoucherStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyLedgerRow {
    pub voucher_id: Uuid,
    pub date: NaiveDate,
    pub voucher_no: String,
    pub voucher_type: VoucherType,
    pub payment_mode: PaymentMode,
    pub reference_no: Option<String>,
    pub narration: String,
    #[serde(default)]
    pub notes: String,
    pub trade_details: Option<TradeLedgerDetail>,
    pub debit: Decimal,
    pub credit: Decimal,
    pub running_balance: Decimal,
    pub running_side: BalanceSide,
    pub status: VoucherStatus,
}

impl PartyLedgerRow {
    pub fn is_purchase_or_sale(&self) -> bool {
        self.trade_details.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyStatement {
    pub party: Party,
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub opening_balance: Decimal,
    pub opening_side: BalanceSide,
    pub total_debit: Decimal,
    pub total_credit: Decimal,
    pub closing_balance: Decimal,
    pub closing_side: BalanceSide,
    pub rows: Vec<PartyLedgerRow>,
}

impl PartyStatement {
    /// Returns a view of the statement optionally restricted to Purchase/Sale trade entries only.
    pub fn filtered(&self, only_purchase_sale: bool) -> Self {
        if !only_purchase_sale {
            return self.clone();
        }
        let rows: Vec<PartyLedgerRow> = self
            .rows
            .iter()
            .filter(|r| r.is_purchase_or_sale())
            .cloned()
            .collect();
        let total_debit: Decimal = rows
            .iter()
            .filter(|r| r.status == VoucherStatus::Posted)
            .map(|r| r.debit)
            .sum();
        let total_credit: Decimal = rows
            .iter()
            .filter(|r| r.status == VoucherStatus::Posted)
            .map(|r| r.credit)
            .sum();
        Self {
            party: self.party.clone(),
            from_date: self.from_date,
            to_date: self.to_date,
            opening_balance: self.opening_balance,
            opening_side: self.opening_side,
            total_debit: total_debit.round_dp(2),
            total_credit: total_credit.round_dp(2),
            closing_balance: self.closing_balance,
            closing_side: self.closing_side,
            rows,
        }
    }
}

/// Builds a `https://wa.me/...` URL normalized for Indian 10-digit phone numbers.
pub fn whatsapp_ledger_url(phone: &str, message: &str) -> String {
    let digits: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
    let normalized = if digits.len() == 10 {
        format!("91{digits}")
    } else if digits.len() == 11 && digits.starts_with('0') {
        format!("91{}", &digits[1..])
    } else {
        digits
    };
    let encoded = percent_encode_query(message);
    if normalized.is_empty() {
        format!("https://wa.me/?text={encoded}")
    } else {
        format!("https://wa.me/{normalized}?text={encoded}")
    }
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Builds a running-balance statement from a carry-forward opening signed balance and period entries.
/// Voided entries are preserved in `rows` for audit visibility but excluded from totals and balances.
pub fn build_party_statement(
    party: Party,
    from_date: NaiveDate,
    to_date: NaiveDate,
    opening_signed: Decimal,
    raw_entries: Vec<RawPartyEntry>,
) -> PartyStatement {
    let (opening_balance, opening_side) = unsigned_with_side(opening_signed);
    let mut running = opening_signed;
    let mut total_debit = Decimal::ZERO;
    let mut total_credit = Decimal::ZERO;
    let mut rows = Vec::with_capacity(raw_entries.len());

    for entry in raw_entries {
        if entry.status == VoucherStatus::Posted {
            total_debit += entry.debit;
            total_credit += entry.credit;
            running += entry.debit - entry.credit;
        }
        let (running_balance, running_side) = unsigned_with_side(running);
        rows.push(PartyLedgerRow {
            voucher_id: entry.voucher_id,
            date: entry.date,
            voucher_no: entry.voucher_no,
            voucher_type: entry.voucher_type,
            payment_mode: entry.payment_mode,
            reference_no: entry.reference_no,
            narration: entry.narration,
            notes: entry.notes,
            trade_details: entry.trade_details,
            debit: entry.debit.round_dp(2),
            credit: entry.credit.round_dp(2),
            running_balance,
            running_side,
            status: entry.status,
        });
    }

    let (closing_balance, closing_side) = unsigned_with_side(running);
    PartyStatement {
        party,
        from_date,
        to_date,
        opening_balance,
        opening_side,
        total_debit: total_debit.round_dp(2),
        total_credit: total_credit.round_dp(2),
        closing_balance,
        closing_side,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::PartyType;
    use chrono::Utc;

    fn sample_party(opening: i64, side: BalanceSide, credit_limit: Option<i64>) -> Party {
        Party {
            id: Uuid::new_v4(),
            firm_id: Uuid::new_v4(),
            code: None,
            name: "Ramesh Patil".into(),
            party_type: PartyType::Farmer,
            village_or_city: Some("Pimpalgaon".into()),
            phone: None,
            gstin: None,
            opening_balance: Decimal::from(opening),
            opening_side: side,
            credit_limit: credit_limit.map(Decimal::from),
            notes: None,
            is_active: true,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn computes_dr_cr_summary_and_credit_limit() {
        let p = sample_party(10000, BalanceSide::Dr, Some(15000));
        // Dr 10000 + Dr 8000 - Cr 2000 = Dr 16000 (over 15000 limit)
        let s = PartyBalanceSummary::from_totals(p, Decimal::from(8000), Decimal::from(2000), 2);
        assert_eq!(s.closing_balance, Decimal::from(16000));
        assert_eq!(s.closing_side, BalanceSide::Dr);
        assert!(s.over_credit_limit);

        // Cr opening 5000 + Dr 3000 = Cr 2000 (never over receivable limit)
        let p2 = sample_party(5000, BalanceSide::Cr, Some(1000));
        let s2 = PartyBalanceSummary::from_totals(p2, Decimal::from(3000), Decimal::ZERO, 1);
        assert_eq!(s2.closing_balance, Decimal::from(2000));
        assert_eq!(s2.closing_side, BalanceSide::Cr);
        assert!(!s2.over_credit_limit);
    }

    #[test]
    fn statement_excludes_voided_entries_from_running_balance() {
        let party = sample_party(0, BalanceSide::Cr, None);
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let raw = vec![
            RawPartyEntry {
                voucher_id: Uuid::new_v4(),
                date: d1,
                voucher_no: "PM-00001".into(),
                voucher_type: VoucherType::Payment,
                payment_mode: PaymentMode::Cash,
                reference_no: None,
                narration: "Paid farmer".into(),
                notes: String::new(),
                trade_details: None,
                debit: Decimal::from(4000),
                credit: Decimal::ZERO,
                status: VoucherStatus::Posted,
            },
            RawPartyEntry {
                voucher_id: Uuid::new_v4(),
                date: d1,
                voucher_no: "PM-00002".into(),
                voucher_type: VoucherType::Payment,
                payment_mode: PaymentMode::Cash,
                reference_no: None,
                narration: "Mistake".into(),
                notes: String::new(),
                trade_details: None,
                debit: Decimal::from(9999),
                credit: Decimal::ZERO,
                status: VoucherStatus::Voided,
            },
            RawPartyEntry {
                voucher_id: Uuid::new_v4(),
                date: d2,
                voucher_no: "RC-00001".into(),
                voucher_type: VoucherType::Receipt,
                payment_mode: PaymentMode::Upi,
                reference_no: None,
                narration: "Refund".into(),
                notes: String::new(),
                trade_details: None,
                debit: Decimal::ZERO,
                credit: Decimal::from(1500),
                status: VoucherStatus::Posted,
            },
        ];

        // Carry-forward opening = Cr 10,000 (-10000)
        let stmt = build_party_statement(party, d1, d2, Decimal::from(-10000), raw);
        assert_eq!(stmt.opening_balance, Decimal::from(10000));
        assert_eq!(stmt.opening_side, BalanceSide::Cr);
        // -10000 + 4000 = -6000 (Cr 6000); voided skipped; -6000 - 1500 = -7500 (Cr 7500)
        assert_eq!(stmt.rows[0].running_balance, Decimal::from(6000));
        assert_eq!(stmt.rows[0].running_side, BalanceSide::Cr);
        assert_eq!(stmt.rows[1].running_balance, Decimal::from(6000));
        assert_eq!(stmt.rows[2].running_balance, Decimal::from(7500));
        assert_eq!(stmt.rows[2].running_side, BalanceSide::Cr);
        assert_eq!(stmt.total_debit, Decimal::from(4000));
        assert_eq!(stmt.total_credit, Decimal::from(1500));
        assert_eq!(stmt.closing_balance, Decimal::from(7500));
        assert_eq!(stmt.closing_side, BalanceSide::Cr);
    }
}
