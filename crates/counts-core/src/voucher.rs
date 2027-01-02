use crate::CoreError;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Built-in premade narrations available for fast counter entry and autofill.
pub const DEFAULT_NARRATION_PRESETS: &[&str] = &[
    "Cash received against sales bill",
    "UPI / QR settlement received",
    "NEFT / RTGS bank receipt",
    "Part payment received on account",
    "Full & final bill settlement",
    "Crate deposit / bardana refund",
    "Payment to farmer / supplier",
    "Advance paid to grower (Udhaar)",
    "Freight & transport charges paid",
    "Loading / unloading & hamali paid",
    "Mandi fee & market cess paid",
    "Cold storage rent paid",
    "Rate difference / quality allowance",
    "Shortage / weight loss adjustment",
    "Commission & arhat adjustment",
    "Round-off / opening adjustment",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoucherType {
    Receipt,
    Payment,
    AdvanceUdhaar,
    Contra,
    Journal,
}

impl VoucherType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Receipt => "Receipt",
            Self::Payment => "Payment",
            Self::AdvanceUdhaar => "Advance",
            Self::Contra => "Contra (Cash / Bank)",
            Self::Journal => "Journal",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Receipt => "Receipt",
            Self::Payment => "Payment",
            Self::AdvanceUdhaar => "Advance",
            Self::Contra => "Contra",
            Self::Journal => "Journal",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::Receipt => "RC",
            Self::Payment => "PM",
            Self::AdvanceUdhaar => "AD",
            Self::Contra => "CT",
            Self::Journal => "JV",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Receipt => "receipt",
            Self::Payment => "payment",
            Self::AdvanceUdhaar => "advance_udhaar",
            Self::Contra => "contra",
            Self::Journal => "journal",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "receipt" => Self::Receipt,
            "payment" => Self::Payment,
            "advance_udhaar" => Self::AdvanceUdhaar,
            "contra" => Self::Contra,
            _ => Self::Journal,
        }
    }

    pub const CASHBOOK_TYPES: [VoucherType; 4] = [
        Self::Receipt,
        Self::Payment,
        Self::AdvanceUdhaar,
        Self::Contra,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMode {
    Cash,
    Upi,
    BankTransfer,
    Cheque,
    Mixed,
}

impl PaymentMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Cash => "Cash",
            Self::Upi => "UPI",
            Self::BankTransfer => "Bank Transfer",
            Self::Cheque => "Cheque",
            Self::Mixed => "Mixed",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::Upi => "upi",
            Self::BankTransfer => "bank_transfer",
            Self::Cheque => "cheque",
            Self::Mixed => "mixed",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "upi" => Self::Upi,
            "bank_transfer" => Self::BankTransfer,
            "cheque" => Self::Cheque,
            "mixed" => Self::Mixed,
            _ => Self::Cash,
        }
    }

    pub const ALL: [PaymentMode; 4] = [
        Self::Cash,
        Self::Upi,
        Self::BankTransfer,
        Self::Cheque,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoucherStatus {
    Posted,
    Voided,
}

impl VoucherStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Posted => "posted",
            Self::Voided => "voided",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "voided" => Self::Voided,
            _ => Self::Posted,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoucherEntry {
    pub id: Uuid,
    pub voucher_id: Uuid,
    pub line_no: i32,
    pub account_id: Uuid,
    pub party_id: Option<Uuid>,
    pub debit: Decimal,
    pub credit: Decimal,
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Voucher {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub voucher_no: i64,
    pub voucher_prefix: String,
    pub voucher_date: NaiveDate,
    pub voucher_type: VoucherType,
    pub payment_mode: PaymentMode,
    pub party_id: Option<Uuid>,
    pub party_name_snap: Option<String>,
    pub amount: Decimal,
    pub reference_no: Option<String>,
    pub narration: String,
    #[serde(default)]
    pub notes: String,
    pub status: VoucherStatus,
    pub void_reason: Option<String>,
    pub created_by: String,
    pub workstation: Option<String>,
    pub created_at: DateTime<Utc>,
    pub entries: Vec<VoucherEntry>,
}

impl Voucher {
    pub fn display_number(&self) -> String {
        format!("{}-{:05}", self.voucher_prefix, self.voucher_no)
    }

    pub fn is_inflow(&self) -> bool {
        matches!(self.voucher_type, VoucherType::Receipt)
    }

    pub fn is_outflow(&self) -> bool {
        matches!(
            self.voucher_type,
            VoucherType::Payment | VoucherType::AdvanceUdhaar
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewVoucherRequest {
    pub voucher_date: NaiveDate,
    pub voucher_type: VoucherType,
    pub payment_mode: PaymentMode,
    pub party_id: Option<Uuid>,
    pub party_name: Option<String>,
    /// Primary cash/bank/UPI account on the firm side.
    pub cash_or_bank_account_id: Uuid,
    /// Counterpart account (party receivable/payable, advance, or destination bank for contra).
    pub counter_account_id: Uuid,
    pub amount: Decimal,
    pub reference_no: Option<String>,
    pub narration: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub allocations: Vec<crate::ageing::BillAllocationInput>,
    pub created_by: String,
    pub workstation: Option<String>,
}

/// Single line inside a manually entered multi-line Journal voucher.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalLineRequest {
    pub account_id: Uuid,
    pub party_id: Option<Uuid>,
    pub debit: Decimal,
    pub credit: Decimal,
    pub memo: Option<String>,
}

/// Request to post a manual balanced Journal voucher (`total debit == total credit`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualJournalRequest {
    pub voucher_date: NaiveDate,
    pub narration: String,
    #[serde(default)]
    pub notes: String,
    pub reference_no: Option<String>,
    pub lines: Vec<JournalLineRequest>,
    pub created_by: String,
    pub workstation: Option<String>,
}

/// Validates and builds balanced double-entry lines for a manual Journal voucher.
pub fn build_manual_journal_entries(
    voucher_id: Uuid,
    req: &ManualJournalRequest,
) -> Result<(Vec<VoucherEntry>, Decimal), CoreError> {
    if req.lines.len() < 2 {
        return Err(CoreError::InvalidVoucher(
            "Manual journal requires at least 2 lines (debit and credit).".into(),
        ));
    }

    let mut total_dr = Decimal::ZERO;
    let mut total_cr = Decimal::ZERO;
    let mut entries = Vec::with_capacity(req.lines.len());

    for (idx, line) in req.lines.iter().enumerate() {
        let dr = line.debit.round_dp(2);
        let cr = line.credit.round_dp(2);
        if dr < Decimal::ZERO || cr < Decimal::ZERO {
            return Err(CoreError::InvalidVoucher(
                "Debit and credit amounts cannot be negative.".into(),
            ));
        }
        if dr > Decimal::ZERO && cr > Decimal::ZERO {
            return Err(CoreError::InvalidVoucher(
                "Each journal line should have either Debit or Credit, not both.".into(),
            ));
        }
        if dr.is_zero() && cr.is_zero() {
            return Err(CoreError::InvalidVoucher(
                "Remove empty journal lines (zero debit and credit).".into(),
            ));
        }
        total_dr += dr;
        total_cr += cr;
        entries.push(VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no: (idx + 1) as i32,
            account_id: line.account_id,
            party_id: line.party_id,
            debit: dr,
            credit: cr,
            memo: line.memo.as_ref().and_then(|s| {
                let t = s.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                }
            }),
        });
    }

    if total_dr <= Decimal::ZERO {
        return Err(CoreError::NonPositiveAmount);
    }
    if total_dr != total_cr {
        return Err(CoreError::UnbalancedVoucher {
            debit: total_dr,
            credit: total_cr,
        });
    }

    Ok((entries, total_dr.round_dp(2)))
}

/// Validates and builds balanced double-entry lines for a Receipt, Payment, Advance, or Contra voucher.
pub fn build_balanced_entries(
    voucher_id: Uuid,
    req: &NewVoucherRequest,
) -> Result<Vec<VoucherEntry>, CoreError> {
    if req.amount <= Decimal::ZERO {
        return Err(CoreError::NonPositiveAmount);
    }
    if req.cash_or_bank_account_id == req.counter_account_id {
        return Err(CoreError::InvalidVoucher(
            "Source and destination accounts cannot be the same".to_string(),
        ));
    }

    let (dr_account, cr_account, dr_party, cr_party) = match req.voucher_type {
        VoucherType::Receipt => (
            req.cash_or_bank_account_id,
            req.counter_account_id,
            None,
            req.party_id,
        ),
        VoucherType::Payment | VoucherType::AdvanceUdhaar => (
            req.counter_account_id,
            req.cash_or_bank_account_id,
            req.party_id,
            None,
        ),
        VoucherType::Contra | VoucherType::Journal => (
            req.counter_account_id,
            req.cash_or_bank_account_id,
            None,
            None,
        ),
    };

    let memo = if req.narration.trim().is_empty() {
        None
    } else {
        Some(req.narration.trim().to_string())
    };

    let entries = vec![
        VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no: 1,
            account_id: dr_account,
            party_id: dr_party,
            debit: req.amount,
            credit: Decimal::ZERO,
            memo: memo.clone(),
        },
        VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no: 2,
            account_id: cr_account,
            party_id: cr_party,
            debit: Decimal::ZERO,
            credit: req.amount,
            memo,
        },
    ];

    let total_dr: Decimal = entries.iter().map(|e| e.debit).sum();
    let total_cr: Decimal = entries.iter().map(|e| e.credit).sum();
    if total_dr != total_cr {
        return Err(CoreError::UnbalancedVoucher {
            debit: total_dr,
            credit: total_cr,
        });
    }

    Ok(entries)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CashbookSummary {
    pub opening_balance: Decimal,
    pub total_receipts: Decimal,
    pub total_payments: Decimal,
    pub total_advances: Decimal,
    pub closing_balance: Decimal,
    pub cash_net: Decimal,
    pub upi_net: Decimal,
    pub bank_net: Decimal,
    pub posted_count: usize,
    pub voided_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    fn sample_req(vtype: VoucherType, amount: i64) -> NewVoucherRequest {
        NewVoucherRequest {
            voucher_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            voucher_type: vtype,
            payment_mode: PaymentMode::Cash,
            party_id: Some(Uuid::new_v4()),
            party_name: Some("Ramesh Patel".into()),
            cash_or_bank_account_id: Uuid::new_v4(),
            counter_account_id: Uuid::new_v4(),
            amount: Decimal::from(amount),
            reference_no: None,
            narration: "Test entry".into(),
            notes: String::new(),
            allocations: Vec::new(),
            created_by: "owner".into(),
            workstation: Some("counter-1".into()),
        }
    }

    #[test]
    fn manual_journal_requires_balance() {
        let vid = Uuid::new_v4();
        let a1 = Uuid::new_v4();
        let a2 = Uuid::new_v4();
        let req = ManualJournalRequest {
            voucher_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            narration: "Year-end adjustment".into(),
            notes: "Verified".into(),
            reference_no: None,
            lines: vec![
                JournalLineRequest {
                    account_id: a1,
                    party_id: None,
                    debit: Decimal::from(2500),
                    credit: Decimal::ZERO,
                    memo: Some("Adjustment Dr".into()),
                },
                JournalLineRequest {
                    account_id: a2,
                    party_id: None,
                    debit: Decimal::ZERO,
                    credit: Decimal::from(2500),
                    memo: Some("Adjustment Cr".into()),
                },
            ],
            created_by: "admin".into(),
            workstation: None,
        };
        let (entries, total) = build_manual_journal_entries(vid, &req).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(total, Decimal::from(2500));

        let mut bad = req;
        bad.lines[1].credit = Decimal::from(2000);
        assert!(build_manual_journal_entries(vid, &bad).is_err());
    }

    #[test]
    fn receipt_debits_cash_and_credits_party() {
        let req = sample_req(VoucherType::Receipt, 5000);
        let entries = build_balanced_entries(Uuid::new_v4(), &req).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].account_id, req.cash_or_bank_account_id);
        assert_eq!(entries[0].debit, Decimal::from(5000));
        assert_eq!(entries[1].account_id, req.counter_account_id);
        assert_eq!(entries[1].credit, Decimal::from(5000));
        assert_eq!(entries[1].party_id, req.party_id);
    }

    #[test]
    fn rejects_non_positive_or_same_account() {
        let zero_req = sample_req(VoucherType::Payment, 0);
        assert!(matches!(
            build_balanced_entries(Uuid::new_v4(), &zero_req),
            Err(CoreError::NonPositiveAmount)
        ));

        let mut same = sample_req(VoucherType::Contra, 1000);
        same.counter_account_id = same.cash_or_bank_account_id;
        assert!(matches!(
            build_balanced_entries(Uuid::new_v4(), &same),
            Err(CoreError::InvalidVoucher(_))
        ));
    }
}
