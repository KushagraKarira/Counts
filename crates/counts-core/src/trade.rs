use crate::CoreError;
use crate::voucher::{PaymentMode, Voucher, VoucherEntry, VoucherStatus, VoucherType};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unified trade model covering both Commission Agency (Arhtiya) and Direct Wholesale Trading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeMode {
    CommissionAgency,
    DirectPurchase,
    DirectSale,
}

impl TradeMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::CommissionAgency => "Commission Bill",
            Self::DirectPurchase => "Direct Purchase",
            Self::DirectSale => "Direct Sale",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::CommissionAgency => "Commission",
            Self::DirectPurchase => "Purchase",
            Self::DirectSale => "Sale",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::CommissionAgency => "PT",
            Self::DirectPurchase => "PUR",
            Self::DirectSale => "INV",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CommissionAgency => "commission_agency",
            Self::DirectPurchase => "direct_purchase",
            Self::DirectSale => "direct_sale",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "direct_purchase" => Self::DirectPurchase,
            "direct_sale" => Self::DirectSale,
            _ => Self::CommissionAgency,
        }
    }

    pub const ALL: [TradeMode; 3] = [
        Self::CommissionAgency,
        Self::DirectPurchase,
        Self::DirectSale,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeStatus {
    Draft,
    Posted,
    Voided,
}

impl TradeStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Posted => "posted",
            Self::Voided => "voided",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "draft" => Self::Draft,
            "voided" => Self::Voided,
            _ => Self::Posted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeMode {
    Percent,
    PerUnit,
    PerBag,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeSide {
    AddToBuyer,
    DeductFromSeller,
    FirmExpense,
}

impl ChargeSide {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AddToBuyer => "add_to_buyer",
            Self::DeductFromSeller => "deduct_from_seller",
            Self::FirmExpense => "firm_expense",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "add_to_buyer" => Self::AddToBuyer,
            "firm_expense" => Self::FirmExpense,
            _ => Self::DeductFromSeller,
        }
    }

    pub fn label_for(&self, mode: TradeMode) -> &'static str {
        match (mode, self) {
            (TradeMode::CommissionAgency, Self::DeductFromSeller) => "Deduct from Seller (-)",
            (TradeMode::CommissionAgency, Self::AddToBuyer) => "Add to Buyer (+)",
            (_, Self::DeductFromSeller) => "Less Deduction (-)",
            (_, Self::AddToBuyer) => "Add to Bill (+)",
            (_, Self::FirmExpense) => "Firm Expense",
        }
    }

    pub const ALL: [ChargeSide; 3] = [
        Self::DeductFromSeller,
        Self::AddToBuyer,
        Self::FirmExpense,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeLine {
    pub commodity_name: String,
    pub lot_no: Option<String>,
    pub bags_or_crates: i32,
    pub gross_weight: Decimal,
    pub tare_weight: Decimal,
    pub net_weight: Decimal,
    pub rate: Decimal,
    pub amount: Decimal,
}

impl TradeLine {
    /// Computes net weight from gross - tare (when gross > 0) and line amount.
    /// Bills by net weight when positive, otherwise by bags/crates count.
    pub fn compute(
        commodity_name: String,
        lot_no: Option<String>,
        bags_or_crates: i32,
        gross_weight: Decimal,
        tare_weight: Decimal,
        net_weight_override: Decimal,
        rate: Decimal,
    ) -> Self {
        let net_weight = if gross_weight > Decimal::ZERO {
            (gross_weight - tare_weight).max(Decimal::ZERO).round_dp(3)
        } else {
            net_weight_override.max(Decimal::ZERO).round_dp(3)
        };
        let qty = if net_weight > Decimal::ZERO {
            net_weight
        } else {
            Decimal::from(bags_or_crates.max(0))
        };
        let amount = (qty * rate).round_dp(2);
        Self {
            commodity_name,
            lot_no,
            bags_or_crates: bags_or_crates.max(0),
            gross_weight: gross_weight.max(Decimal::ZERO).round_dp(3),
            tare_weight: tare_weight.max(Decimal::ZERO).round_dp(3),
            net_weight,
            rate: rate.max(Decimal::ZERO).round_dp(2),
            amount,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeCharge {
    pub label: String,
    pub side: ChargeSide,
    pub amount: Decimal,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TradeTotals {
    pub gross_amount: Decimal,
    pub seller_deductions: Decimal,
    pub buyer_additions: Decimal,
    pub firm_expenses: Decimal,
    pub total_charges: Decimal,
    /// For CommissionAgency: `gross - seller_deductions`.
    /// For DirectPurchase: `gross + buyer_additions - seller_deductions`.
    pub seller_net: Decimal,
    /// For CommissionAgency: `gross + buyer_additions`.
    /// For DirectSale: `gross + buyer_additions - seller_deductions`.
    pub buyer_net: Decimal,
    /// Canonical single net figure stored on `trades.net_amount`.
    pub net_amount: Decimal,
    pub total_bags: i32,
    pub total_net_weight: Decimal,
}

pub fn compute_trade_totals(
    mode: TradeMode,
    lines: &[TradeLine],
    charges: &[TradeCharge],
) -> TradeTotals {
    let gross_amount: Decimal = lines.iter().map(|l| l.amount).sum();
    let total_bags: i32 = lines.iter().map(|l| l.bags_or_crates).sum();
    let total_net_weight: Decimal = lines.iter().map(|l| l.net_weight).sum();

    let mut seller_deductions = Decimal::ZERO;
    let mut buyer_additions = Decimal::ZERO;
    let mut firm_expenses = Decimal::ZERO;

    for c in charges {
        let amt = c.amount.max(Decimal::ZERO).round_dp(2);
        match c.side {
            ChargeSide::DeductFromSeller => seller_deductions += amt,
            ChargeSide::AddToBuyer => buyer_additions += amt,
            ChargeSide::FirmExpense => firm_expenses += amt,
        }
    }

    let (seller_net, buyer_net, net_amount) = match mode {
        TradeMode::CommissionAgency => {
            let s = (gross_amount - seller_deductions).round_dp(2);
            let b = (gross_amount + buyer_additions).round_dp(2);
            (s, b, s)
        }
        TradeMode::DirectPurchase => {
            let payable = (gross_amount + buyer_additions - seller_deductions).round_dp(2);
            (payable, Decimal::ZERO, payable)
        }
        TradeMode::DirectSale => {
            let receivable = (gross_amount + buyer_additions - seller_deductions).round_dp(2);
            (Decimal::ZERO, receivable, receivable)
        }
    };

    TradeTotals {
        gross_amount: gross_amount.round_dp(2),
        seller_deductions: seller_deductions.round_dp(2),
        buyer_additions: buyer_additions.round_dp(2),
        firm_expenses: firm_expenses.round_dp(2),
        total_charges: (seller_deductions + buyer_additions + firm_expenses).round_dp(2),
        seller_net,
        buyer_net,
        net_amount,
        total_bags,
        total_net_weight: total_net_weight.round_dp(3),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trade {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub bill_no: i64,
    pub bill_prefix: String,
    pub trade_date: NaiveDate,
    pub trade_mode: TradeMode,
    pub seller_party_id: Option<Uuid>,
    pub seller_name: Option<String>,
    pub buyer_party_id: Option<Uuid>,
    pub buyer_name: Option<String>,
    pub gross_amount: Decimal,
    pub total_charges: Decimal,
    pub net_amount: Decimal,
    pub voucher_id: Option<Uuid>,
    pub status: TradeStatus,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<TradeLine>,
    pub charges: Vec<TradeCharge>,
}

impl Trade {
    pub fn display_number(&self) -> String {
        format!("{}-{:05}", self.bill_prefix, self.bill_no)
    }

    pub fn totals(&self) -> TradeTotals {
        compute_trade_totals(self.trade_mode, &self.lines, &self.charges)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTradeRequest {
    pub trade_date: NaiveDate,
    pub trade_mode: TradeMode,
    pub seller_party_id: Option<Uuid>,
    pub seller_name: Option<String>,
    pub buyer_party_id: Option<Uuid>,
    pub buyer_name: Option<String>,
    pub lines: Vec<TradeLine>,
    pub charges: Vec<TradeCharge>,
    pub notes: Option<String>,
    pub created_by: String,
    pub workstation: Option<String>,
}

/// Accounts required to auto-post a trade's balanced double-entry journal voucher.
#[derive(Debug, Clone, Copy)]
pub struct TradeAccounts {
    pub receivable_account_id: Uuid,
    pub payable_account_id: Uuid,
    pub commission_account_id: Uuid,
    pub sales_account_id: Uuid,
    pub purchase_account_id: Uuid,
}

/// Validates a trade request and produces a balanced double-entry `Voucher` (type `Journal`)
/// whose postings keep Cashbook, Party Khata, and Income/Expense accounts reconciled.
pub fn build_trade_voucher(
    firm_id: Uuid,
    voucher_no: i64,
    bill_number: &str,
    req: &NewTradeRequest,
    accs: TradeAccounts,
) -> Result<(Voucher, TradeTotals), CoreError> {
    if req.lines.is_empty() {
        return Err(CoreError::InvalidVoucher(
            "Add at least one commodity/lot line item.".into(),
        ));
    }

    let totals = compute_trade_totals(req.trade_mode, &req.lines, &req.charges);
    if totals.gross_amount <= Decimal::ZERO {
        return Err(CoreError::NonPositiveAmount);
    }
    if totals.firm_expenses > Decimal::ZERO {
        return Err(CoreError::InvalidVoucher(
            "Record firm expenses in Payments or Journal so Cash/Bank or the vendor payable is booked properly."
                .into(),
        ));
    }

    match req.trade_mode {
        TradeMode::CommissionAgency => {
            if req.seller_party_id.is_none() || req.buyer_party_id.is_none() {
                return Err(CoreError::MissingField(
                    "both seller (farmer) and buyer for commission agency patti",
                ));
            }
            if totals.seller_net < Decimal::ZERO {
                return Err(CoreError::InvalidVoucher(
                    "Seller deductions cannot exceed gross amount.".into(),
                ));
            }
        }
        TradeMode::DirectPurchase => {
            if req.seller_party_id.is_none() {
                return Err(CoreError::MissingField("supplier / farmer party"));
            }
            if totals.seller_net <= Decimal::ZERO {
                return Err(CoreError::NonPositiveAmount);
            }
        }
        TradeMode::DirectSale => {
            if req.buyer_party_id.is_none() {
                return Err(CoreError::MissingField("buyer party"));
            }
            if totals.buyer_net <= Decimal::ZERO {
                return Err(CoreError::NonPositiveAmount);
            }
        }
    }

    let voucher_id = Uuid::new_v4();
    let memo = req
        .notes
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("{bill_number}: {}", s.trim()))
        .unwrap_or_else(|| format!("{bill_number} ({})", req.trade_mode.label()));

    let mut entries = Vec::new();
    let mut push_entry =
        |account_id: Uuid, party_id: Option<Uuid>, debit: Decimal, credit: Decimal| {
            if debit == Decimal::ZERO && credit == Decimal::ZERO {
                return;
            }
            let line_no = (entries.len() + 1) as i32;
            entries.push(VoucherEntry {
                id: Uuid::new_v4(),
                voucher_id,
                line_no,
                account_id,
                party_id,
                debit: debit.round_dp(2),
                credit: credit.round_dp(2),
                memo: Some(memo.clone()),
            });
        };

    let (primary_party_id, primary_party_name, voucher_amount) = match req.trade_mode {
        TradeMode::CommissionAgency => {
            // Dr Buyer = gross + buyer_add
            push_entry(
                accs.receivable_account_id,
                req.buyer_party_id,
                totals.buyer_net,
                Decimal::ZERO,
            );
            // Cr Seller = gross - seller_ded
            push_entry(
                accs.payable_account_id,
                req.seller_party_id,
                Decimal::ZERO,
                totals.seller_net,
            );
            // Cr Commission & recoveries = seller_ded + buyer_add
            let comm = totals.seller_deductions + totals.buyer_additions;
            if comm > Decimal::ZERO {
                push_entry(accs.commission_account_id, None, Decimal::ZERO, comm);
            }
            (
                req.seller_party_id,
                req.seller_name.clone(),
                totals.buyer_net,
            )
        }
        TradeMode::DirectPurchase => {
            push_entry(
                accs.purchase_account_id,
                None,
                totals.seller_net,
                Decimal::ZERO,
            );
            push_entry(
                accs.payable_account_id,
                req.seller_party_id,
                Decimal::ZERO,
                totals.seller_net,
            );
            (
                req.seller_party_id,
                req.seller_name.clone(),
                totals.seller_net,
            )
        }
        TradeMode::DirectSale => {
            push_entry(
                accs.receivable_account_id,
                req.buyer_party_id,
                totals.buyer_net,
                Decimal::ZERO,
            );
            push_entry(accs.sales_account_id, None, Decimal::ZERO, totals.buyer_net);
            (req.buyer_party_id, req.buyer_name.clone(), totals.buyer_net)
        }
    };

    let total_dr: Decimal = entries.iter().map(|e| e.debit).sum();
    let total_cr: Decimal = entries.iter().map(|e| e.credit).sum();
    if total_dr != total_cr {
        return Err(CoreError::UnbalancedVoucher {
            debit: total_dr,
            credit: total_cr,
        });
    }

    let voucher = Voucher {
        id: voucher_id,
        firm_id,
        voucher_no,
        voucher_prefix: req.trade_mode.prefix().to_string(),
        voucher_date: req.trade_date,
        voucher_type: VoucherType::Journal,
        payment_mode: PaymentMode::Mixed,
        party_id: primary_party_id,
        party_name_snap: primary_party_name,
        amount: voucher_amount,
        reference_no: Some(bill_number.to_string()),
        narration: memo,
        notes: req.notes.clone().unwrap_or_default(),
        status: VoucherStatus::Posted,
        void_reason: None,
        created_by: req.created_by.clone(),
        workstation: req.workstation.clone(),
        created_at: Utc::now(),
        entries,
    };

    Ok((voucher, totals))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_accs() -> TradeAccounts {
        TradeAccounts {
            receivable_account_id: Uuid::new_v4(),
            payable_account_id: Uuid::new_v4(),
            commission_account_id: Uuid::new_v4(),
            sales_account_id: Uuid::new_v4(),
            purchase_account_id: Uuid::new_v4(),
        }
    }

    #[test]
    fn commission_agency_patti_balances_seller_buyer_and_arhat() {
        let line = TradeLine::compute(
            "Alphonso Mango".into(),
            Some("L-12".into()),
            20,
            Decimal::from(420),
            Decimal::from(20),
            Decimal::ZERO,
            Decimal::from(100),
        );
        // Net wt = 400 kg * 100 = 40,000
        assert_eq!(line.net_weight, Decimal::from(400));
        assert_eq!(line.amount, Decimal::from(40000));

        let req = NewTradeRequest {
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            trade_mode: TradeMode::CommissionAgency,
            seller_party_id: Some(Uuid::new_v4()),
            seller_name: Some("Ramesh Patil".into()),
            buyer_party_id: Some(Uuid::new_v4()),
            buyer_name: Some("Kisan Fresh Mart".into()),
            lines: vec![line],
            charges: vec![
                TradeCharge {
                    label: "Arhat (6%)".into(),
                    side: ChargeSide::DeductFromSeller,
                    amount: Decimal::from(2400),
                },
                TradeCharge {
                    label: "Hamali".into(),
                    side: ChargeSide::DeductFromSeller,
                    amount: Decimal::from(400),
                },
                TradeCharge {
                    label: "Mandi Tax (1%)".into(),
                    side: ChargeSide::AddToBuyer,
                    amount: Decimal::from(400),
                },
            ],
            notes: None,
            created_by: "Owner".into(),
            workstation: Some("counter-1".into()),
        };

        let accs = sample_accs();
        let (v, totals) = build_trade_voucher(Uuid::new_v4(), 1, "PT-00001", &req, accs).unwrap();
        assert_eq!(totals.gross_amount, Decimal::from(40000));
        assert_eq!(totals.seller_net, Decimal::from(37200)); // 40000 - 2800
        assert_eq!(totals.buyer_net, Decimal::from(40400)); // 40000 + 400

        let sum_dr: Decimal = v.entries.iter().map(|e| e.debit).sum();
        let sum_cr: Decimal = v.entries.iter().map(|e| e.credit).sum();
        assert_eq!(sum_dr, sum_cr);
        assert_eq!(sum_dr, Decimal::from(40400));
        assert_eq!(v.entries.len(), 3);
    }

    #[test]
    fn direct_sale_bills_by_crates_when_weight_is_zero() {
        let line = TradeLine::compute(
            "Shimla Apple".into(),
            None,
            15,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::from(1200),
        );
        assert_eq!(line.amount, Decimal::from(18000));

        let req = NewTradeRequest {
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: Some(Uuid::new_v4()),
            buyer_name: Some("Mahesh Agro".into()),
            lines: vec![line],
            charges: vec![TradeCharge {
                label: "Freight".into(),
                side: ChargeSide::AddToBuyer,
                amount: Decimal::from(500),
            }],
            notes: Some("Crate delivery".into()),
            created_by: "Owner".into(),
            workstation: None,
        };
        let (v, totals) =
            build_trade_voucher(Uuid::new_v4(), 1, "INV-00001", &req, sample_accs()).unwrap();
        assert_eq!(totals.buyer_net, Decimal::from(18500));
        assert_eq!(v.entries.len(), 2);
    }

    #[test]
    fn firm_expense_charge_is_rejected_in_trade_voucher() {
        let req = NewTradeRequest {
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            trade_mode: TradeMode::CommissionAgency,
            seller_party_id: Some(Uuid::new_v4()),
            seller_name: Some("Farmer".into()),
            buyer_party_id: Some(Uuid::new_v4()),
            buyer_name: Some("Buyer".into()),
            lines: vec![TradeLine::compute(
                "Mango".into(),
                None,
                10,
                Decimal::from(100),
                Decimal::ZERO,
                Decimal::from(100),
                Decimal::from(50),
            )],
            charges: vec![TradeCharge {
                label: "Tea".into(),
                side: ChargeSide::FirmExpense,
                amount: Decimal::from(100),
            }],
            notes: None,
            created_by: "Owner".into(),
            workstation: None,
        };
        assert!(build_trade_voucher(Uuid::new_v4(), 1, "PT-00001", &req, sample_accs()).is_err());
    }
}
