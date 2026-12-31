use crate::CoreError;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
            Self::Receipt => "Receipt (Jama)",
            Self::Payment => "Payment (Bhugtan)",
            Self::AdvanceUdhaar => "Advance / Udhaar",
            Self::Contra => "Contra (Cash ↔ Bank)",
            Self::Journal => "Journal",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Receipt => "Receipt",
            Self::Payment => "Payment",
            Self::AdvanceUdhaar => "Udhaar",
            Self::Contra => "Contra",
            Self::Journal => "Journal",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::Receipt => "RC",
            Self::Payment => "PM",
            Self::AdvanceUdhaar => "UD",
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
    /// Counterpart account (party receivable/payable, advance/udhaar, or destination bank for contra).
    pub counter_account_id: Uuid,
    pub amount: Decimal,
    pub reference_no: Option<String>,
    pub narration: String,
    pub created_by: String,
    pub workstation: Option<String>,
}

/// Validates and builds balanced double-entry lines for a Cashbook/Daybook voucher.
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
            created_by: "owner".into(),
            workstation: Some("counter-1".into()),
        }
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
