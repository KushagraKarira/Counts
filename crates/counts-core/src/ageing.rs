use crate::CoreError;
use crate::domain::{Party, PartyType};
use crate::money::format_inr;
use crate::trade::{Trade, TradeMode, TradeStatus};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillSide {
    /// Customer / buyer owes money to the firm.
    Receivable,
    /// Firm owes money to a supplier / farmer.
    Payable,
}

impl BillSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Receivable => "receivable",
            Self::Payable => "payable",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "payable" => Self::Payable,
            _ => Self::Receivable,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Receivable => "Receivable",
            Self::Payable => "Payable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgeingBucket {
    Days0To7,
    Days8To15,
    Days16To30,
    Days31To60,
    Days60Plus,
}

impl AgeingBucket {
    pub fn from_age_days(age_days: i64) -> Self {
        if age_days <= 7 {
            Self::Days0To7
        } else if age_days <= 15 {
            Self::Days8To15
        } else if age_days <= 30 {
            Self::Days16To30
        } else if age_days <= 60 {
            Self::Days31To60
        } else {
            Self::Days60Plus
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Days0To7 => "0-7d",
            Self::Days8To15 => "8-15d",
            Self::Days16To30 => "16-30d",
            Self::Days31To60 => "31-60d",
            Self::Days60Plus => "60+d",
        }
    }
}

/// Requested allocation of a Receipt/Payment voucher toward a specific trade bill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillAllocationInput {
    pub trade_id: Uuid,
    pub amount: Decimal,
}

/// Posted bill-allocation record (used when computing remaining bill balances).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillAllocationRecord {
    pub voucher_id: Uuid,
    pub trade_id: Uuid,
    pub party_id: Uuid,
    pub side: BillSide,
    pub amount: Decimal,
}

/// A single trade bill with unpaid balance and ageing details.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenBillRow {
    pub trade_id: Uuid,
    pub bill_no: String,
    pub bill_date: NaiveDate,
    pub trade_mode: TradeMode,
    pub party_id: Uuid,
    pub party_name: String,
    pub party_phone: Option<String>,
    pub side: BillSide,
    pub bill_amount: Decimal,
    pub allocated_amount: Decimal,
    pub outstanding_amount: Decimal,
    pub age_days: i64,
    pub bucket: AgeingBucket,
}

/// Party-level ageing rollup across all open bills for one side (Receivable or Payable).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyAgeingRow {
    pub party_id: Uuid,
    pub party_name: String,
    pub party_phone: Option<String>,
    pub party_type: PartyType,
    pub side: BillSide,
    pub open_bill_count: usize,
    pub bucket_0_7: Decimal,
    pub bucket_8_15: Decimal,
    pub bucket_16_30: Decimal,
    pub bucket_31_60: Decimal,
    pub bucket_60_plus: Decimal,
    pub total_outstanding: Decimal,
    pub max_age_days: i64,
    pub oldest_bill_date: NaiveDate,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgeingSummary {
    pub total_receivable: Decimal,
    pub rec_0_7: Decimal,
    pub rec_8_15: Decimal,
    pub rec_16_30: Decimal,
    pub rec_31_60: Decimal,
    pub rec_60_plus: Decimal,
    pub open_receivable_bills: usize,

    pub total_payable: Decimal,
    pub pay_0_7: Decimal,
    pub pay_8_15: Decimal,
    pub pay_16_30: Decimal,
    pub pay_31_60: Decimal,
    pub pay_60_plus: Decimal,
    pub open_payable_bills: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgeingReport {
    pub as_of_date: NaiveDate,
    pub summary: AgeingSummary,
    pub receivable_parties: Vec<PartyAgeingRow>,
    pub payable_parties: Vec<PartyAgeingRow>,
    pub open_bills: Vec<OpenBillRow>,
}

/// Validates bill allocations submitted with a Receipt or Payment voucher.
pub fn validate_bill_allocations(
    voucher_amount: Decimal,
    allocations: &[BillAllocationInput],
) -> Result<(), CoreError> {
    if allocations.is_empty() {
        return Ok(());
    }
    let mut seen = HashSet::new();
    let mut total = Decimal::ZERO;
    for a in allocations {
        if a.amount <= Decimal::ZERO {
            return Err(CoreError::InvalidVoucher(
                "Bill allocation amount must be greater than zero.".into(),
            ));
        }
        if !seen.insert(a.trade_id) {
            return Err(CoreError::InvalidVoucher(
                "Duplicate bill selected in allocation list.".into(),
            ));
        }
        total += a.amount;
    }
    if total > voucher_amount {
        return Err(CoreError::InvalidVoucher(format!(
            "Total allocated ({}) exceeds voucher amount ({}).",
            format_inr(total),
            format_inr(voucher_amount)
        )));
    }
    Ok(())
}

/// Computes all open bill obligations for a single trade (a Commission bill has both Receivable & Payable).
pub fn trade_obligations(trade: &Trade) -> Vec<(Uuid, BillSide, Decimal)> {
    if trade.status != TradeStatus::Posted {
        return Vec::new();
    }
    let totals = trade.totals();
    let mut out = Vec::new();
    match trade.trade_mode {
        TradeMode::DirectSale => {
            if let Some(buyer_id) = trade.buyer_party_id
                && totals.buyer_net > Decimal::ZERO
            {
                out.push((buyer_id, BillSide::Receivable, totals.buyer_net));
            }
        }
        TradeMode::DirectPurchase => {
            if let Some(seller_id) = trade.seller_party_id
                && totals.seller_net > Decimal::ZERO
            {
                out.push((seller_id, BillSide::Payable, totals.seller_net));
            }
        }
        TradeMode::CommissionAgency => {
            if let Some(buyer_id) = trade.buyer_party_id
                && totals.buyer_net > Decimal::ZERO
            {
                out.push((buyer_id, BillSide::Receivable, totals.buyer_net));
            }
            if let Some(seller_id) = trade.seller_party_id
                && totals.seller_net > Decimal::ZERO
            {
                out.push((seller_id, BillSide::Payable, totals.seller_net));
            }
        }
    }
    out
}

/// Builds an overdue ageing report from posted trades, parties, and posted bill allocations.
pub fn build_ageing_report(
    as_of_date: NaiveDate,
    trades: &[Trade],
    parties: &[Party],
    allocations: &[BillAllocationRecord],
) -> AgeingReport {
    let party_map: HashMap<Uuid, &Party> = parties.iter().map(|p| (p.id, p)).collect();
    let mut alloc_totals: HashMap<(Uuid, BillSide), Decimal> = HashMap::new();
    for a in allocations {
        *alloc_totals.entry((a.trade_id, a.side)).or_insert(Decimal::ZERO) += a.amount;
    }

    let mut summary = AgeingSummary::default();
    let mut open_bills = Vec::new();
    let mut rec_map: BTreeMap<Uuid, PartyAgeingRow> = BTreeMap::new();
    let mut pay_map: BTreeMap<Uuid, PartyAgeingRow> = BTreeMap::new();

    for trade in trades {
        if trade.status != TradeStatus::Posted || trade.trade_date > as_of_date {
            continue;
        }
        let bill_no = trade.display_number();
        for (party_id, side, bill_amount) in trade_obligations(trade) {
            let allocated = alloc_totals
                .get(&(trade.id, side))
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let outstanding = (bill_amount - allocated).round_dp(2);
            if outstanding <= Decimal::ZERO {
                continue;
            }
            let age_days = (as_of_date - trade.trade_date).num_days().max(0);
            let bucket = AgeingBucket::from_age_days(age_days);
            let party = party_map.get(&party_id).copied();
            let party_name = party
                .map(|p| p.name.clone())
                .or_else(|| match side {
                    BillSide::Receivable => trade.buyer_name.clone(),
                    BillSide::Payable => trade.seller_name.clone(),
                })
                .unwrap_or_else(|| "Unknown Party".into());
            let party_phone = party.and_then(|p| p.phone.clone());
            let party_type = party.map(|p| p.party_type).unwrap_or(PartyType::Other);

            open_bills.push(OpenBillRow {
                trade_id: trade.id,
                bill_no: bill_no.clone(),
                bill_date: trade.trade_date,
                trade_mode: trade.trade_mode,
                party_id,
                party_name: party_name.clone(),
                party_phone: party_phone.clone(),
                side,
                bill_amount,
                allocated_amount: allocated,
                outstanding_amount: outstanding,
                age_days,
                bucket,
            });

            let target_map = match side {
                BillSide::Receivable => {
                    summary.total_receivable += outstanding;
                    summary.open_receivable_bills += 1;
                    match bucket {
                        AgeingBucket::Days0To7 => summary.rec_0_7 += outstanding,
                        AgeingBucket::Days8To15 => summary.rec_8_15 += outstanding,
                        AgeingBucket::Days16To30 => summary.rec_16_30 += outstanding,
                        AgeingBucket::Days31To60 => summary.rec_31_60 += outstanding,
                        AgeingBucket::Days60Plus => summary.rec_60_plus += outstanding,
                    }
                    &mut rec_map
                }
                BillSide::Payable => {
                    summary.total_payable += outstanding;
                    summary.open_payable_bills += 1;
                    match bucket {
                        AgeingBucket::Days0To7 => summary.pay_0_7 += outstanding,
                        AgeingBucket::Days8To15 => summary.pay_8_15 += outstanding,
                        AgeingBucket::Days16To30 => summary.pay_16_30 += outstanding,
                        AgeingBucket::Days31To60 => summary.pay_31_60 += outstanding,
                        AgeingBucket::Days60Plus => summary.pay_60_plus += outstanding,
                    }
                    &mut pay_map
                }
            };

            let row = target_map.entry(party_id).or_insert_with(|| PartyAgeingRow {
                party_id,
                party_name,
                party_phone,
                party_type,
                side,
                open_bill_count: 0,
                bucket_0_7: Decimal::ZERO,
                bucket_8_15: Decimal::ZERO,
                bucket_16_30: Decimal::ZERO,
                bucket_31_60: Decimal::ZERO,
                bucket_60_plus: Decimal::ZERO,
                total_outstanding: Decimal::ZERO,
                max_age_days: age_days,
                oldest_bill_date: trade.trade_date,
            });
            row.open_bill_count += 1;
            row.total_outstanding += outstanding;
            if age_days > row.max_age_days {
                row.max_age_days = age_days;
            }
            if trade.trade_date < row.oldest_bill_date {
                row.oldest_bill_date = trade.trade_date;
            }
            match bucket {
                AgeingBucket::Days0To7 => row.bucket_0_7 += outstanding,
                AgeingBucket::Days8To15 => row.bucket_8_15 += outstanding,
                AgeingBucket::Days16To30 => row.bucket_16_30 += outstanding,
                AgeingBucket::Days31To60 => row.bucket_31_60 += outstanding,
                AgeingBucket::Days60Plus => row.bucket_60_plus += outstanding,
            }
        }
    }

    open_bills.sort_by_key(|b| (b.bill_date, b.bill_no.clone()));
    let mut receivable_parties: Vec<PartyAgeingRow> = rec_map.into_values().collect();
    receivable_parties.sort_by(|a, b| {
        b.max_age_days
            .cmp(&a.max_age_days)
            .then_with(|| b.total_outstanding.cmp(&a.total_outstanding))
    });
    let mut payable_parties: Vec<PartyAgeingRow> = pay_map.into_values().collect();
    payable_parties.sort_by(|a, b| {
        b.max_age_days
            .cmp(&a.max_age_days)
            .then_with(|| b.total_outstanding.cmp(&a.total_outstanding))
    });

    AgeingReport {
        as_of_date,
        summary,
        receivable_parties,
        payable_parties,
        open_bills,
    }
}

/// Builds a FIFO allocation plan across open bills (oldest first) for the given amount.
pub fn fifo_allocate(open_bills: &[OpenBillRow], voucher_amount: Decimal) -> Vec<BillAllocationInput> {
    let mut remaining = voucher_amount.round_dp(2);
    let mut out = Vec::new();
    let mut sorted: Vec<&OpenBillRow> = open_bills.iter().collect();
    sorted.sort_by_key(|b| (b.bill_date, b.bill_no.clone()));

    for bill in sorted {
        if remaining <= Decimal::ZERO {
            break;
        }
        let alloc = remaining.min(bill.outstanding_amount).round_dp(2);
        if alloc > Decimal::ZERO {
            out.push(BillAllocationInput {
                trade_id: bill.trade_id,
                amount: alloc,
            });
            remaining -= alloc;
        }
    }
    out
}

/// Builds a WhatsApp `wa.me` payment reminder URL with bill summary and total overdue amount.
pub fn whatsapp_reminder_url(
    firm_name: &str,
    row: &PartyAgeingRow,
    party_bills: &[&OpenBillRow],
) -> String {
    let mut lines = vec![
        format!("Payment Reminder — {firm_name}"),
        format!("Party: {}", row.party_name),
        format!(
            "Total Pending: {} ({} bill(s))",
            format_inr(row.total_outstanding),
            row.open_bill_count
        ),
    ];
    for b in party_bills.iter().take(6) {
        lines.push(format!(
            "• {} ({}) — {} due ({}d)",
            b.bill_no,
            b.bill_date.format("%d-%m-%Y"),
            format_inr(b.outstanding_amount),
            b.age_days
        ));
    }
    if party_bills.len() > 6 {
        lines.push(format!("...and {} more bill(s)", party_bills.len() - 6));
    }
    lines.push("Kindly arrange settlement at your earliest convenience. Thank you!".into());
    crate::ledger::whatsapp_ledger_url(row.party_phone.as_deref().unwrap_or(""), &lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::BalanceSide;
    use crate::trade::TradeLine;

    fn sample_party(name: &str, pt: PartyType) -> Party {
        Party {
            id: Uuid::new_v4(),
            firm_id: Uuid::new_v4(),
            code: None,
            name: name.into(),
            party_type: pt,
            village_or_city: None,
            phone: Some("9876543210".into()),
            gstin: None,
            opening_balance: Decimal::ZERO,
            opening_side: BalanceSide::Dr,
            credit_limit: None,
            notes: None,
            is_active: true,
            created_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn computes_ageing_buckets_partial_allocations_and_fifo() {
        let buyer = sample_party("Fresh Mart", PartyType::Customer);
        let seller = sample_party("Nashik Orchards", PartyType::Supplier);
        let firm_id = buyer.firm_id;
        let as_of = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();

        let t1 = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "INV".into(),
            trade_date: NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(), // 70d -> 60+d
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: Some(buyer.id),
            buyer_name: Some(buyer.name.clone()),
            gross_amount: Decimal::from(10000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(10000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "Mango".into(),
                None,
                10,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::from(1000),
            )],
            charges: vec![],
        };
        let t2 = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 2,
            bill_prefix: "INV".into(),
            trade_date: NaiveDate::from_ymd_opt(2027, 1, 6).unwrap(), // 4d -> 0-7d
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: Some(buyer.id),
            buyer_name: Some(buyer.name.clone()),
            gross_amount: Decimal::from(5000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(5000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "Apple".into(),
                None,
                5,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::from(1000),
            )],
            charges: vec![],
        };
        let t3 = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "PUR".into(),
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(), // 21d -> 16-30d
            trade_mode: TradeMode::DirectPurchase,
            seller_party_id: Some(seller.id),
            seller_name: Some(seller.name.clone()),
            buyer_party_id: None,
            buyer_name: None,
            gross_amount: Decimal::from(8000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(8000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "Grapes".into(),
                None,
                8,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::from(1000),
            )],
            charges: vec![],
        };

        // Partial receipt of 4000 against t1 leaves 6000 due in 60+d bucket
        let allocs = vec![BillAllocationRecord {
            voucher_id: Uuid::new_v4(),
            trade_id: t1.id,
            party_id: buyer.id,
            side: BillSide::Receivable,
            amount: Decimal::from(4000),
        }];

        let report = build_ageing_report(as_of, &[t1.clone(), t2.clone(), t3], &[buyer.clone(), seller], &allocs);
        assert_eq!(report.summary.total_receivable, Decimal::from(11000));
        assert_eq!(report.summary.rec_60_plus, Decimal::from(6000));
        assert_eq!(report.summary.rec_0_7, Decimal::from(5000));
        assert_eq!(report.summary.total_payable, Decimal::from(8000));
        assert_eq!(report.summary.pay_16_30, Decimal::from(8000));
        assert_eq!(report.receivable_parties[0].max_age_days, 70);

        let buyer_bills: Vec<OpenBillRow> = report
            .open_bills
            .into_iter()
            .filter(|b| b.party_id == buyer.id)
            .collect();
        let plan = fifo_allocate(&buyer_bills, Decimal::from(7500));
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].trade_id, t1.id);
        assert_eq!(plan[0].amount, Decimal::from(6000));
        assert_eq!(plan[1].trade_id, t2.id);
        assert_eq!(plan[1].amount, Decimal::from(1500));

        assert!(validate_bill_allocations(Decimal::from(7500), &plan).is_ok());
        assert!(validate_bill_allocations(Decimal::from(7000), &plan).is_err());
    }
}
