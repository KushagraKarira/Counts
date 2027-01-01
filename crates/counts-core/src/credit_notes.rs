use crate::CoreError;
use crate::ageing::BillSide;
use crate::voucher::VoucherEntry;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreditNoteType {
    /// Customer returns goods — reduces receivable (Credit Note `CN`).
    SaleReturn,
    /// Firm returns goods to supplier — reduces payable (Debit Note `DN`).
    PurchaseReturn,
    /// Post-sale rate reduction / allowance — reduces receivable (Credit Note `CN`).
    RateDiffSale,
    /// Post-purchase rate reduction / claim — reduces payable (Debit Note `DN`).
    RateDiffPurchase,
}

impl CreditNoteType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SaleReturn => "sale_return",
            Self::PurchaseReturn => "purchase_return",
            Self::RateDiffSale => "rate_diff_sale",
            Self::RateDiffPurchase => "rate_diff_purchase",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "purchase_return" => Self::PurchaseReturn,
            "rate_diff_sale" => Self::RateDiffSale,
            "rate_diff_purchase" => Self::RateDiffPurchase,
            _ => Self::SaleReturn,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SaleReturn => "Sale Return (CN)",
            Self::PurchaseReturn => "Purchase Return (DN)",
            Self::RateDiffSale => "Rate Diff — Sale (CN)",
            Self::RateDiffPurchase => "Rate Diff — Purchase (DN)",
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Self::SaleReturn | Self::RateDiffSale => "CN",
            Self::PurchaseReturn | Self::RateDiffPurchase => "DN",
        }
    }

    pub fn bill_side(self) -> BillSide {
        match self {
            Self::SaleReturn | Self::RateDiffSale => BillSide::Receivable,
            Self::PurchaseReturn | Self::RateDiffPurchase => BillSide::Payable,
        }
    }

    pub fn is_sale_side(self) -> bool {
        matches!(self, Self::SaleReturn | Self::RateDiffSale)
    }

    pub const ALL: [CreditNoteType; 4] = [
        Self::SaleReturn,
        Self::PurchaseReturn,
        Self::RateDiffSale,
        Self::RateDiffPurchase,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreditNoteStatus {
    Posted,
    Voided,
}

impl CreditNoteStatus {
    pub fn as_str(self) -> &'static str {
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
pub struct CreditNote {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub note_no: i64,
    pub note_prefix: String,
    pub note_date: NaiveDate,
    pub note_type: CreditNoteType,
    pub party_id: Uuid,
    pub party_name: String,
    pub original_trade_id: Option<Uuid>,
    pub original_bill_no: Option<String>,
    pub amount: Decimal,
    pub reason: String,
    pub notes: String,
    pub voucher_id: Option<Uuid>,
    pub status: CreditNoteStatus,
    pub void_reason: Option<String>,
    pub created_by: String,
    pub workstation: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl CreditNote {
    pub fn display_number(&self) -> String {
        format!("{}-{:05}", self.note_prefix, self.note_no)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCreditNoteRequest {
    pub note_date: NaiveDate,
    pub note_type: CreditNoteType,
    pub party_id: Uuid,
    pub party_name: String,
    pub original_trade_id: Option<Uuid>,
    pub original_bill_no: Option<String>,
    pub amount: Decimal,
    pub reason: String,
    pub notes: String,
    pub created_by: String,
    pub workstation: Option<String>,
}

/// Builds the balanced double-entry journal lines for a Credit Note / Debit Note.
/// - Sale side (`CN`): Dr Sales Income, Cr Party Receivable (reduces customer balance & revenue).
/// - Purchase side (`DN`): Dr Party Payable, Cr Direct Purchases (reduces supplier balance & cost).
pub fn build_credit_note_entries(
    voucher_id: Uuid,
    req: &NewCreditNoteRequest,
    sales_account_id: Uuid,
    receivable_account_id: Uuid,
    purchase_account_id: Uuid,
    payable_account_id: Uuid,
) -> Result<Vec<VoucherEntry>, CoreError> {
    let amt = req.amount.round_dp(2);
    if amt <= Decimal::ZERO {
        return Err(CoreError::NonPositiveAmount);
    }
    let memo = Some(if req.reason.trim().is_empty() {
        req.note_type.label().to_string()
    } else {
        req.reason.trim().to_string()
    });

    let entries = match req.note_type.bill_side() {
        BillSide::Receivable => vec![
            VoucherEntry {
                id: Uuid::new_v4(),
                voucher_id,
                line_no: 1,
                account_id: sales_account_id,
                party_id: None,
                debit: amt,
                credit: Decimal::ZERO,
                memo: memo.clone(),
            },
            VoucherEntry {
                id: Uuid::new_v4(),
                voucher_id,
                line_no: 2,
                account_id: receivable_account_id,
                party_id: Some(req.party_id),
                debit: Decimal::ZERO,
                credit: amt,
                memo,
            },
        ],
        BillSide::Payable => vec![
            VoucherEntry {
                id: Uuid::new_v4(),
                voucher_id,
                line_no: 1,
                account_id: payable_account_id,
                party_id: Some(req.party_id),
                debit: amt,
                credit: Decimal::ZERO,
                memo: memo.clone(),
            },
            VoucherEntry {
                id: Uuid::new_v4(),
                voucher_id,
                line_no: 2,
                account_id: purchase_account_id,
                party_id: None,
                debit: Decimal::ZERO,
                credit: amt,
                memo,
            },
        ],
    };

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_balanced_credit_and_debit_note_entries() {
        let vid = Uuid::new_v4();
        let pid = Uuid::new_v4();
        let sales = Uuid::new_v4();
        let recv = Uuid::new_v4();
        let pur = Uuid::new_v4();
        let pay = Uuid::new_v4();

        let cn_req = NewCreditNoteRequest {
            note_date: NaiveDate::from_ymd_opt(2027, 1, 2).unwrap(),
            note_type: CreditNoteType::SaleReturn,
            party_id: pid,
            party_name: "Fresh Mart".into(),
            original_trade_id: None,
            original_bill_no: None,
            amount: Decimal::from(2500),
            reason: "Damaged crates".into(),
            notes: String::new(),
            created_by: "admin".into(),
            workstation: None,
        };
        let cn_entries = build_credit_note_entries(vid, &cn_req, sales, recv, pur, pay).unwrap();
        assert_eq!(cn_entries[0].account_id, sales);
        assert_eq!(cn_entries[0].debit, Decimal::from(2500));
        assert_eq!(cn_entries[1].account_id, recv);
        assert_eq!(cn_entries[1].credit, Decimal::from(2500));
        assert_eq!(cn_entries[1].party_id, Some(pid));

        let dn_req = NewCreditNoteRequest {
            note_type: CreditNoteType::PurchaseReturn,
            ..cn_req
        };
        let dn_entries = build_credit_note_entries(vid, &dn_req, sales, recv, pur, pay).unwrap();
        assert_eq!(dn_entries[0].account_id, pay);
        assert_eq!(dn_entries[0].debit, Decimal::from(2500));
        assert_eq!(dn_entries[1].account_id, pur);
        assert_eq!(dn_entries[1].credit, Decimal::from(2500));
    }
}
