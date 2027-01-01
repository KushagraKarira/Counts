use crate::CoreError;
use crate::voucher::{PaymentMode, VoucherEntry};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchStatus {
    Dispatched,
    InTransit,
    Delivered,
    Voided,
}

impl DispatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dispatched => "dispatched",
            Self::InTransit => "in_transit",
            Self::Delivered => "delivered",
            Self::Voided => "voided",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dispatched => "Dispatched",
            Self::InTransit => "In Transit",
            Self::Delivered => "Delivered",
            Self::Voided => "Voided",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "in_transit" => Self::InTransit,
            "delivered" => Self::Delivered,
            "voided" => Self::Voided,
            _ => Self::Dispatched,
        }
    }

    pub const ACTIVE_STATES: [DispatchStatus; 3] = [
        Self::Dispatched,
        Self::InTransit,
        Self::Delivered,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dispatch {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub dispatch_no: i64,
    pub dispatch_prefix: String,
    pub dispatch_date: NaiveDate,
    pub vehicle_no: String,
    pub transporter_party_id: Option<Uuid>,
    pub transporter_name: Option<String>,
    pub driver_name: String,
    pub driver_phone: String,
    pub origin: String,
    pub destination: String,
    pub linked_trade_id: Option<Uuid>,
    pub linked_bill_no: Option<String>,
    pub pkgs_count: i32,
    pub weight_kg: Decimal,
    pub freight_amount: Decimal,
    pub hamali_amount: Decimal,
    pub advance_paid: Decimal,
    pub payment_mode: PaymentMode,
    pub voucher_id: Option<Uuid>,
    pub notes: String,
    pub status: DispatchStatus,
    pub void_reason: Option<String>,
    pub created_by: String,
    pub workstation: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Dispatch {
    pub fn display_number(&self) -> String {
        format!("{}-{:05}", self.dispatch_prefix, self.dispatch_no)
    }

    pub fn total_charges(&self) -> Decimal {
        (self.freight_amount + self.hamali_amount).round_dp(2)
    }

    pub fn balance_payable(&self) -> Decimal {
        (self.total_charges() - self.advance_paid).round_dp(2)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewDispatchRequest {
    pub dispatch_date: NaiveDate,
    pub vehicle_no: String,
    pub transporter_party_id: Option<Uuid>,
    pub transporter_name: Option<String>,
    pub driver_name: String,
    pub driver_phone: String,
    pub origin: String,
    pub destination: String,
    pub linked_trade_id: Option<Uuid>,
    pub linked_bill_no: Option<String>,
    pub pkgs_count: i32,
    pub weight_kg: Decimal,
    pub freight_amount: Decimal,
    pub hamali_amount: Decimal,
    pub advance_paid: Decimal,
    pub payment_mode: PaymentMode,
    pub post_to_ledger: bool,
    pub notes: String,
    pub created_by: String,
    pub workstation: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DispatchSummary {
    pub total_dispatches: usize,
    pub in_transit_count: usize,
    pub delivered_count: usize,
    pub total_pkgs: i64,
    pub total_weight_kg: Decimal,
    pub total_freight: Decimal,
    pub total_hamali: Decimal,
    pub total_advance_paid: Decimal,
    pub total_balance_payable: Decimal,
}

pub fn summarize_dispatches(list: &[Dispatch]) -> DispatchSummary {
    let mut s = DispatchSummary::default();
    for d in list {
        if d.status == DispatchStatus::Voided {
            continue;
        }
        s.total_dispatches += 1;
        match d.status {
            DispatchStatus::InTransit => s.in_transit_count += 1,
            DispatchStatus::Delivered => s.delivered_count += 1,
            DispatchStatus::Dispatched | DispatchStatus::Voided => {}
        }
        s.total_pkgs += d.pkgs_count.max(0) as i64;
        s.total_weight_kg += d.weight_kg;
        s.total_freight += d.freight_amount;
        s.total_hamali += d.hamali_amount;
        s.total_advance_paid += d.advance_paid;
        s.total_balance_payable += d.balance_payable();
    }
    s.total_weight_kg = s.total_weight_kg.round_dp(3);
    s.total_freight = s.total_freight.round_dp(2);
    s.total_hamali = s.total_hamali.round_dp(2);
    s.total_advance_paid = s.total_advance_paid.round_dp(2);
    s.total_balance_payable = s.total_balance_payable.round_dp(2);
    s
}

/// Builds balanced double-entry journal lines for a vehicle dispatch when `post_to_ledger` is true.
/// - Dr Freight & Transport Expense = `freight_amount` (if > 0)
/// - Dr Loading Charges = `hamali_amount` (if > 0)
/// - Cr Cash/Bank/UPI = `advance_paid` (if > 0)
/// - Cr Transporter Payable = `balance` (if > 0, or Dr Payable if advance exceeds total)
pub fn build_dispatch_entries(
    voucher_id: Uuid,
    req: &NewDispatchRequest,
    freight_account_id: Uuid,
    hamali_account_id: Uuid,
    cash_or_bank_account_id: Uuid,
    payable_account_id: Uuid,
) -> Result<(Vec<VoucherEntry>, Decimal), CoreError> {
    let freight = req.freight_amount.max(Decimal::ZERO).round_dp(2);
    let hamali = req.hamali_amount.max(Decimal::ZERO).round_dp(2);
    let advance = req.advance_paid.max(Decimal::ZERO).round_dp(2);
    let total_cost = (freight + hamali).round_dp(2);

    if total_cost <= Decimal::ZERO && advance <= Decimal::ZERO {
        return Ok((Vec::new(), Decimal::ZERO));
    }

    let memo = Some(format!(
        "Vehicle {} ({} -> {})",
        req.vehicle_no.trim().to_uppercase(),
        req.origin.trim(),
        req.destination.trim()
    ));

    let mut entries = Vec::new();
    let mut line_no = 1i32;

    if freight > Decimal::ZERO {
        entries.push(VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no,
            account_id: freight_account_id,
            party_id: None,
            debit: freight,
            credit: Decimal::ZERO,
            memo: memo.clone(),
        });
        line_no += 1;
    }

    if hamali > Decimal::ZERO {
        entries.push(VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no,
            account_id: hamali_account_id,
            party_id: None,
            debit: hamali,
            credit: Decimal::ZERO,
            memo: Some(format!("Loading — {}", req.vehicle_no.trim().to_uppercase())),
        });
        line_no += 1;
    }

    if advance > Decimal::ZERO {
        entries.push(VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no,
            account_id: cash_or_bank_account_id,
            party_id: None,
            debit: Decimal::ZERO,
            credit: advance,
            memo: Some(format!("Advance paid — {}", req.vehicle_no.trim().to_uppercase())),
        });
        line_no += 1;
    }

    let balance = (total_cost - advance).round_dp(2);
    if balance > Decimal::ZERO {
        entries.push(VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no,
            account_id: payable_account_id,
            party_id: req.transporter_party_id,
            debit: Decimal::ZERO,
            credit: balance,
            memo,
        });
    } else if balance < Decimal::ZERO {
        entries.push(VoucherEntry {
            id: Uuid::new_v4(),
            voucher_id,
            line_no,
            account_id: payable_account_id,
            party_id: req.transporter_party_id,
            debit: -balance,
            credit: Decimal::ZERO,
            memo,
        });
    }

    let dr_sum: Decimal = entries.iter().map(|e| e.debit).sum();
    let cr_sum: Decimal = entries.iter().map(|e| e.credit).sum();
    if dr_sum != cr_sum {
        return Err(CoreError::UnbalancedVoucher {
            debit: dr_sum,
            credit: cr_sum,
        });
    }

    Ok((entries, dr_sum))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_balanced_dispatch_entries_with_partial_advance() {
        let vid = Uuid::new_v4();
        let tid = Uuid::new_v4();
        let freight_acc = Uuid::new_v4();
        let hamali_acc = Uuid::new_v4();
        let cash_acc = Uuid::new_v4();
        let pay_acc = Uuid::new_v4();

        let req = NewDispatchRequest {
            dispatch_date: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            vehicle_no: "mh-15-ab-1234".into(),
            transporter_party_id: Some(tid),
            transporter_name: Some("Speed Cargo".into()),
            driver_name: "Raju".into(),
            driver_phone: "9800012345".into(),
            origin: "Nashik".into(),
            destination: "Mumbai".into(),
            linked_trade_id: None,
            linked_bill_no: None,
            pkgs_count: 120,
            weight_kg: Decimal::from(2400),
            freight_amount: Decimal::from(8000),
            hamali_amount: Decimal::from(500),
            advance_paid: Decimal::from(3000),
            payment_mode: PaymentMode::Cash,
            post_to_ledger: true,
            notes: String::new(),
            created_by: "admin".into(),
            workstation: None,
        };

        let (entries, total) =
            build_dispatch_entries(vid, &req, freight_acc, hamali_acc, cash_acc, pay_acc).unwrap();
        assert_eq!(total, Decimal::from(8500));
        let dr: Decimal = entries.iter().map(|e| e.debit).sum();
        let cr: Decimal = entries.iter().map(|e| e.credit).sum();
        assert_eq!(dr, cr);
        assert_eq!(entries.last().unwrap().credit, Decimal::from(5500));
        assert_eq!(entries.last().unwrap().party_id, Some(tid));
    }
}
