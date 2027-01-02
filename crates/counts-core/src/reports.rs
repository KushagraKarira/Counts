use crate::crates::{CrateMovement, CrateMovementStatus, CrateMovementType};
use crate::domain::Commodity;
use crate::trade::{Trade, TradeMode, TradeStatus};
use crate::voucher::CashbookSummary;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// A single row in the Daily Purchase or Daily Sale register (`admin` & `root`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayTradeRow {
    pub trade_id: Uuid,
    pub bill_no: String,
    pub trade_mode: TradeMode,
    pub party_name: String,
    pub items_summary: String,
    pub total_pkgs: i64,
    pub total_weight: Decimal,
    pub gross_amount: Decimal,
    pub charges_amount: Decimal,
    pub net_amount: Decimal,
    pub status: TradeStatus,
}

/// Commodity-wise aggregation for a single day's posted trades.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommodityDayRow {
    pub commodity_name: String,
    pub purchase_pkgs: i64,
    pub purchase_weight: Decimal,
    pub purchase_amount: Decimal,
    pub sale_pkgs: i64,
    pub sale_weight: Decimal,
    pub sale_amount: Decimal,
    pub lot_count: usize,
}

/// Consolidated End-of-Day Purchase, Sale, Commission, Cash & Crates summary (`admin` & `root`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DayPurchaseSaleSummary {
    // Purchases (Inward)
    pub direct_purchase_count: usize,
    pub direct_purchase_gross: Decimal,
    pub direct_purchase_net: Decimal,
    pub patti_count: usize,
    pub patti_gross: Decimal,
    pub patti_seller_deductions: Decimal,
    pub patti_seller_net: Decimal,
    pub total_purchase_pkgs: i64,
    pub total_purchase_weight: Decimal,
    /// `direct_purchase_net + patti_seller_net` (total payable commitment for the day).
    pub total_purchase_value: Decimal,

    // Sales (Outward)
    pub direct_sale_count: usize,
    pub direct_sale_gross: Decimal,
    pub direct_sale_net: Decimal,
    pub patti_buyer_additions: Decimal,
    pub patti_buyer_net: Decimal,
    pub total_sale_pkgs: i64,
    pub total_sale_weight: Decimal,
    /// `direct_sale_net + patti_buyer_net` (total receivable / sales value for the day).
    pub total_sale_value: Decimal,

    // Agency spread & direct spread
    pub patti_commission_spread: Decimal,
    pub direct_trade_spread: Decimal,
    pub voided_trade_count: usize,

    // Cashbook recap
    pub opening_balance: Decimal,
    pub total_receipts: Decimal,
    pub total_payments: Decimal,
    pub total_advances: Decimal,
    pub cash_net: Decimal,
    pub upi_net: Decimal,
    pub bank_net: Decimal,
    pub closing_balance: Decimal,

    // Crate / Bardana recap for the day
    pub crates_issued: i64,
    pub crates_returned: i64,
    pub crates_lost: i64,
    pub crates_pending_total: i64,
}

/// Full Day Summary report combining all purchases, sales, commodity breakdown, cash & crates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaySummaryReport {
    pub date: NaiveDate,
    pub summary: DayPurchaseSaleSummary,
    pub purchases: Vec<DayTradeRow>,
    pub sales: Vec<DayTradeRow>,
    pub commodities: Vec<CommodityDayRow>,
}

/// Builds a deterministic daily Purchase & Sale Summary Report from the day's trades, cashbook, and crate movements.
pub fn build_day_summary(
    date: NaiveDate,
    trades: &[Trade],
    cashbook: &CashbookSummary,
    crate_movements: &[CrateMovement],
    crates_pending_total: i64,
) -> DaySummaryReport {
    let mut s = DayPurchaseSaleSummary {
        opening_balance: cashbook.opening_balance,
        total_receipts: cashbook.total_receipts,
        total_payments: cashbook.total_payments,
        total_advances: cashbook.total_advances,
        cash_net: cashbook.cash_net,
        upi_net: cashbook.upi_net,
        bank_net: cashbook.bank_net,
        closing_balance: cashbook.closing_balance,
        crates_pending_total,
        ..Default::default()
    };

    for m in crate_movements {
        if m.movement_date != date || m.status != CrateMovementStatus::Posted {
            continue;
        }
        match m.movement_type {
            CrateMovementType::Opening | CrateMovementType::Issued => {
                s.crates_issued += m.quantity as i64;
            }
            CrateMovementType::Returned => s.crates_returned += m.quantity as i64,
            CrateMovementType::LostDamaged => s.crates_lost += m.quantity as i64,
        }
    }

    let mut purchases = Vec::new();
    let mut sales = Vec::new();
    let mut comm_map: BTreeMap<String, CommodityDayRow> = BTreeMap::new();

    // Order chronologically by bill number for clean daily report printing
    let mut sorted: Vec<&Trade> = trades.iter().filter(|t| t.trade_date == date).collect();
    sorted.sort_by_key(|t| (t.created_at, t.bill_no));

    for t in sorted {
        let totals = t.totals();
        let total_pkgs: i64 = t.lines.iter().map(|l| l.bags_or_crates as i64).sum();
        let total_weight: Decimal = t.lines.iter().map(|l| l.net_weight).sum();
        let items_summary = t
            .lines
            .iter()
            .map(|l| format!("{} ({})", l.commodity_name, l.bags_or_crates))
            .collect::<Vec<_>>()
            .join(", ");

        let is_posted = t.status == TradeStatus::Posted;
        if t.status == TradeStatus::Voided {
            s.voided_trade_count += 1;
        }

        match t.trade_mode {
            TradeMode::DirectPurchase => {
                purchases.push(DayTradeRow {
                    trade_id: t.id,
                    bill_no: t.display_number(),
                    trade_mode: t.trade_mode,
                    party_name: t.seller_name.clone().unwrap_or_else(|| "Walk-in".into()),
                    items_summary,
                    total_pkgs,
                    total_weight,
                    gross_amount: totals.gross_amount,
                    charges_amount: totals.seller_net - totals.gross_amount,
                    net_amount: totals.seller_net,
                    status: t.status,
                });
                if is_posted {
                    s.direct_purchase_count += 1;
                    s.direct_purchase_gross += totals.gross_amount;
                    s.direct_purchase_net += totals.seller_net;
                    s.total_purchase_pkgs += total_pkgs;
                    s.total_purchase_weight += total_weight;
                    for line in &t.lines {
                        let key = line.commodity_name.trim().to_lowercase();
                        let entry = comm_map.entry(key).or_insert_with(|| CommodityDayRow {
                            commodity_name: line.commodity_name.trim().to_string(),
                            purchase_pkgs: 0,
                            purchase_weight: Decimal::ZERO,
                            purchase_amount: Decimal::ZERO,
                            sale_pkgs: 0,
                            sale_weight: Decimal::ZERO,
                            sale_amount: Decimal::ZERO,
                            lot_count: 0,
                        });
                        entry.purchase_pkgs += line.bags_or_crates as i64;
                        entry.purchase_weight += line.net_weight;
                        entry.purchase_amount += line.amount;
                        entry.lot_count += 1;
                    }
                }
            }
            TradeMode::DirectSale => {
                sales.push(DayTradeRow {
                    trade_id: t.id,
                    bill_no: t.display_number(),
                    trade_mode: t.trade_mode,
                    party_name: t.buyer_name.clone().unwrap_or_else(|| "Walk-in".into()),
                    items_summary,
                    total_pkgs,
                    total_weight,
                    gross_amount: totals.gross_amount,
                    charges_amount: totals.buyer_net - totals.gross_amount,
                    net_amount: totals.buyer_net,
                    status: t.status,
                });
                if is_posted {
                    s.direct_sale_count += 1;
                    s.direct_sale_gross += totals.gross_amount;
                    s.direct_sale_net += totals.buyer_net;
                    s.total_sale_pkgs += total_pkgs;
                    s.total_sale_weight += total_weight;
                    for line in &t.lines {
                        let key = line.commodity_name.trim().to_lowercase();
                        let entry = comm_map.entry(key).or_insert_with(|| CommodityDayRow {
                            commodity_name: line.commodity_name.trim().to_string(),
                            purchase_pkgs: 0,
                            purchase_weight: Decimal::ZERO,
                            purchase_amount: Decimal::ZERO,
                            sale_pkgs: 0,
                            sale_weight: Decimal::ZERO,
                            sale_amount: Decimal::ZERO,
                            lot_count: 0,
                        });
                        entry.sale_pkgs += line.bags_or_crates as i64;
                        entry.sale_weight += line.net_weight;
                        entry.sale_amount += line.amount;
                        entry.lot_count += 1;
                    }
                }
            }
            TradeMode::CommissionAgency => {
                // Commission Agency Patti appears on both sides: inward (seller payable) & outward (buyer bill)
                purchases.push(DayTradeRow {
                    trade_id: t.id,
                    bill_no: t.display_number(),
                    trade_mode: t.trade_mode,
                    party_name: t.seller_name.clone().unwrap_or_else(|| "Farmer".into()),
                    items_summary: items_summary.clone(),
                    total_pkgs,
                    total_weight,
                    gross_amount: totals.gross_amount,
                    charges_amount: -totals.seller_deductions,
                    net_amount: totals.seller_net,
                    status: t.status,
                });
                sales.push(DayTradeRow {
                    trade_id: t.id,
                    bill_no: t.display_number(),
                    trade_mode: t.trade_mode,
                    party_name: t.buyer_name.clone().unwrap_or_else(|| "Buyer".into()),
                    items_summary,
                    total_pkgs,
                    total_weight,
                    gross_amount: totals.gross_amount,
                    charges_amount: totals.buyer_additions,
                    net_amount: totals.buyer_net,
                    status: t.status,
                });
                if is_posted {
                    s.patti_count += 1;
                    s.patti_gross += totals.gross_amount;
                    s.patti_seller_deductions += totals.seller_deductions;
                    s.patti_seller_net += totals.seller_net;
                    s.patti_buyer_additions += totals.buyer_additions;
                    s.patti_buyer_net += totals.buyer_net;
                    s.total_purchase_pkgs += total_pkgs;
                    s.total_purchase_weight += total_weight;
                    s.total_sale_pkgs += total_pkgs;
                    s.total_sale_weight += total_weight;
                    for line in &t.lines {
                        let key = line.commodity_name.trim().to_lowercase();
                        let entry = comm_map.entry(key).or_insert_with(|| CommodityDayRow {
                            commodity_name: line.commodity_name.trim().to_string(),
                            purchase_pkgs: 0,
                            purchase_weight: Decimal::ZERO,
                            purchase_amount: Decimal::ZERO,
                            sale_pkgs: 0,
                            sale_weight: Decimal::ZERO,
                            sale_amount: Decimal::ZERO,
                            lot_count: 0,
                        });
                        entry.purchase_pkgs += line.bags_or_crates as i64;
                        entry.purchase_weight += line.net_weight;
                        entry.purchase_amount += line.amount;
                        entry.sale_pkgs += line.bags_or_crates as i64;
                        entry.sale_weight += line.net_weight;
                        entry.sale_amount += line.amount;
                        entry.lot_count += 1;
                    }
                }
            }
        }
    }

    s.total_purchase_value = s.direct_purchase_net + s.patti_seller_net;
    s.total_sale_value = s.direct_sale_net + s.patti_buyer_net;
    s.patti_commission_spread = s.patti_buyer_net - s.patti_seller_net;
    s.direct_trade_spread = s.direct_sale_net - s.direct_purchase_net;
    s.total_purchase_weight = s.total_purchase_weight.round_dp(3);
    s.total_sale_weight = s.total_sale_weight.round_dp(3);

    DaySummaryReport {
        date,
        summary: s,
        purchases,
        sales,
        commodities: comm_map.into_values().collect(),
    }
}

/// Live shop inventory balance for a fruit across posted Direct Purchases and Direct Sales.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FruitStockRow {
    pub commodity_name: String,
    pub unit: String,
    pub purchased_pkgs: i64,
    pub purchased_weight: Decimal,
    pub purchased_value: Decimal,
    pub sold_pkgs: i64,
    pub sold_weight: Decimal,
    pub sold_value: Decimal,
    pub commission_pkgs: i64,
    pub commission_weight: Decimal,
    pub balance_pkgs: i64,
    pub balance_weight: Decimal,
    pub avg_purchase_rate: Decimal,
    pub avg_sale_rate: Decimal,
    pub est_stock_value: Decimal,
}

/// Computes live fruit stock from posted Direct Purchase (inward) and Direct Sale (outward) trades.
pub fn build_fruit_stock(trades: &[Trade], commodities: &[Commodity]) -> Vec<FruitStockRow> {
    #[derive(Default)]
    struct Acc {
        display_name: String,
        unit: String,
        pur_pkgs: i64,
        pur_wt: Decimal,
        pur_val: Decimal,
        sale_pkgs: i64,
        sale_wt: Decimal,
        sale_val: Decimal,
        comm_pkgs: i64,
        comm_wt: Decimal,
    }

    let mut map: BTreeMap<String, Acc> = BTreeMap::new();
    for c in commodities {
        if !c.is_active {
            continue;
        }
        let key = c.name.trim().to_lowercase();
        map.entry(key).or_insert_with(|| Acc {
            display_name: c.name.clone(),
            unit: c.unit.as_str().to_string(),
            ..Default::default()
        });
    }

    for t in trades {
        if t.status != TradeStatus::Posted {
            continue;
        }
        for l in &t.lines {
            let name = l.commodity_name.trim();
            if name.is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            let entry = map.entry(key).or_insert_with(|| Acc {
                display_name: name.to_string(),
                unit: "kg".to_string(),
                ..Default::default()
            });
            match t.trade_mode {
                TradeMode::DirectPurchase => {
                    entry.pur_pkgs += l.bags_or_crates as i64;
                    entry.pur_wt += l.net_weight;
                    entry.pur_val += l.amount;
                }
                TradeMode::DirectSale => {
                    entry.sale_pkgs += l.bags_or_crates as i64;
                    entry.sale_wt += l.net_weight;
                    entry.sale_val += l.amount;
                }
                TradeMode::CommissionAgency => {
                    entry.comm_pkgs += l.bags_or_crates as i64;
                    entry.comm_wt += l.net_weight;
                }
            }
        }
    }

    let mut out: Vec<FruitStockRow> = map
        .into_values()
        .filter(|a| a.pur_pkgs > 0 || a.pur_wt > Decimal::ZERO || a.sale_pkgs > 0 || a.sale_wt > Decimal::ZERO || a.comm_pkgs > 0 || a.comm_wt > Decimal::ZERO)
        .map(|a| {
            let balance_pkgs = a.pur_pkgs - a.sale_pkgs;
            let balance_weight = (a.pur_wt - a.sale_wt).round_dp(3);
            let avg_purchase_rate = if a.pur_wt > Decimal::ZERO {
                (a.pur_val / a.pur_wt).round_dp(2)
            } else if a.pur_pkgs > 0 {
                (a.pur_val / Decimal::from(a.pur_pkgs)).round_dp(2)
            } else {
                Decimal::ZERO
            };
            let avg_sale_rate = if a.sale_wt > Decimal::ZERO {
                (a.sale_val / a.sale_wt).round_dp(2)
            } else if a.sale_pkgs > 0 {
                (a.sale_val / Decimal::from(a.sale_pkgs)).round_dp(2)
            } else {
                Decimal::ZERO
            };
            let est_stock_value = if balance_weight > Decimal::ZERO && avg_purchase_rate > Decimal::ZERO {
                (balance_weight * avg_purchase_rate).round_dp(2)
            } else if balance_pkgs > 0 && a.pur_wt == Decimal::ZERO && avg_purchase_rate > Decimal::ZERO {
                (Decimal::from(balance_pkgs) * avg_purchase_rate).round_dp(2)
            } else {
                Decimal::ZERO
            };
            FruitStockRow {
                commodity_name: a.display_name,
                unit: a.unit,
                purchased_pkgs: a.pur_pkgs,
                purchased_weight: a.pur_wt.round_dp(3),
                purchased_value: a.pur_val.round_dp(2),
                sold_pkgs: a.sale_pkgs,
                sold_weight: a.sale_wt.round_dp(3),
                sold_value: a.sale_val.round_dp(2),
                commission_pkgs: a.comm_pkgs,
                commission_weight: a.comm_wt.round_dp(3),
                balance_pkgs,
                balance_weight,
                avg_purchase_rate,
                avg_sale_rate,
                est_stock_value,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.est_stock_value
            .cmp(&a.est_stock_value)
            .then_with(|| a.commodity_name.to_lowercase().cmp(&b.commodity_name.to_lowercase()))
    });
    out
}

/// Aggregated batch / lot summary with purchase price, sale price, remaining balance, and margin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchLotSummary {
    pub lot_no: String,
    pub commodity_name: String,
    pub suppliers: String,
    pub customers: String,
    pub purchased_pkgs: i32,
    pub purchased_weight: Decimal,
    pub purchase_amount: Decimal,
    pub avg_purchase_price: Decimal,
    pub sold_pkgs: i32,
    pub sold_weight: Decimal,
    pub sale_amount: Decimal,
    pub avg_sale_price: Decimal,
    pub balance_pkgs: i32,
    pub balance_weight: Decimal,
    pub margin_per_unit: Decimal,
}

/// Builds batch/lot summaries from [`BatchRecord`] rows (ignores voided bills and blank lots).
pub fn build_batch_lot_summaries(batches: &[crate::auth::BatchRecord]) -> Vec<BatchLotSummary> {
    use std::collections::BTreeSet;

    struct Acc {
        lot_no: String,
        commodity_name: String,
        suppliers: BTreeSet<String>,
        customers: BTreeSet<String>,
        pur_pkgs: i32,
        pur_wt: Decimal,
        pur_amt: Decimal,
        pur_basis: Decimal,
        sale_pkgs: i32,
        sale_wt: Decimal,
        sale_amt: Decimal,
        sale_basis: Decimal,
    }

    let mut map: BTreeMap<(String, String), Acc> = BTreeMap::new();
    for b in batches {
        if b.status == TradeStatus::Voided {
            continue;
        }
        let lot = b.lot_no.as_deref().unwrap_or("").trim();
        if lot.is_empty() {
            continue;
        }
        let comm = b.commodity_name.trim();
        let key = (lot.to_lowercase(), comm.to_lowercase());
        let acc = map.entry(key).or_insert_with(|| Acc {
            lot_no: lot.to_string(),
            commodity_name: comm.to_string(),
            suppliers: BTreeSet::new(),
            customers: BTreeSet::new(),
            pur_pkgs: 0,
            pur_wt: Decimal::ZERO,
            pur_amt: Decimal::ZERO,
            pur_basis: Decimal::ZERO,
            sale_pkgs: 0,
            sale_wt: Decimal::ZERO,
            sale_amt: Decimal::ZERO,
            sale_basis: Decimal::ZERO,
        });

        let basis = if b.net_weight > Decimal::ZERO {
            b.net_weight
        } else {
            Decimal::from(b.bags_or_crates.max(0))
        };

        match b.trade_mode {
            TradeMode::DirectPurchase => {
                if let Some(ref s) = b.seller_name {
                    acc.suppliers.insert(s.clone());
                }
                acc.pur_pkgs += b.bags_or_crates;
                acc.pur_wt += b.net_weight;
                acc.pur_amt += b.line_amount;
                acc.pur_basis += basis;
            }
            TradeMode::DirectSale => {
                if let Some(ref c) = b.buyer_name {
                    acc.customers.insert(c.clone());
                }
                acc.sale_pkgs += b.bags_or_crates;
                acc.sale_wt += b.net_weight;
                acc.sale_amt += b.line_amount;
                acc.sale_basis += basis;
            }
            TradeMode::CommissionAgency => {
                if let Some(ref s) = b.seller_name {
                    acc.suppliers.insert(s.clone());
                }
                if let Some(ref c) = b.buyer_name {
                    acc.customers.insert(c.clone());
                }
                acc.pur_pkgs += b.bags_or_crates;
                acc.pur_wt += b.net_weight;
                acc.pur_amt += b.line_amount;
                acc.pur_basis += basis;
                acc.sale_pkgs += b.bags_or_crates;
                acc.sale_wt += b.net_weight;
                acc.sale_amt += b.line_amount;
                acc.sale_basis += basis;
            }
        }
    }

    map.into_values()
        .map(|a| {
            let avg_pur = if a.pur_basis > Decimal::ZERO {
                (a.pur_amt / a.pur_basis).round_dp(2)
            } else {
                Decimal::ZERO
            };
            let avg_sale = if a.sale_basis > Decimal::ZERO {
                (a.sale_amt / a.sale_basis).round_dp(2)
            } else {
                Decimal::ZERO
            };
            let margin = if avg_pur > Decimal::ZERO && avg_sale > Decimal::ZERO {
                (avg_sale - avg_pur).round_dp(2)
            } else {
                Decimal::ZERO
            };
            BatchLotSummary {
                lot_no: a.lot_no,
                commodity_name: a.commodity_name,
                suppliers: a.suppliers.into_iter().collect::<Vec<_>>().join(", "),
                customers: a.customers.into_iter().collect::<Vec<_>>().join(", "),
                purchased_pkgs: a.pur_pkgs,
                purchased_weight: a.pur_wt.round_dp(3),
                purchase_amount: a.pur_amt.round_dp(2),
                avg_purchase_price: avg_pur,
                sold_pkgs: a.sale_pkgs,
                sold_weight: a.sale_wt.round_dp(3),
                sale_amount: a.sale_amt.round_dp(2),
                avg_sale_price: avg_sale,
                balance_pkgs: a.pur_pkgs - a.sale_pkgs,
                balance_weight: (a.pur_wt - a.sale_wt).round_dp(3),
                margin_per_unit: margin,
            }
        })
        .collect()
}

/// Customer or supplier fruit price history row (last, min, max, and weighted average price).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyFruitPriceRow {
    pub party_name: String,
    pub is_customer: bool,
    pub commodity_name: String,
    pub bill_count: usize,
    pub total_pkgs: i32,
    pub total_weight: Decimal,
    pub total_amount: Decimal,
    pub last_price: Decimal,
    pub last_date: NaiveDate,
    pub min_price: Decimal,
    pub max_price: Decimal,
    pub avg_price: Decimal,
}

/// Aggregates purchase & sales prices per customer/supplier and fruit from [`BatchRecord`] rows.
pub fn build_party_fruit_prices(batches: &[crate::auth::BatchRecord]) -> Vec<PartyFruitPriceRow> {
    struct Acc {
        party_name: String,
        is_customer: bool,
        commodity_name: String,
        bill_count: usize,
        total_pkgs: i32,
        total_wt: Decimal,
        total_amt: Decimal,
        total_basis: Decimal,
        last_price: Decimal,
        last_date: NaiveDate,
        min_price: Decimal,
        max_price: Decimal,
    }

    let mut map: BTreeMap<(String, bool, String), Acc> = BTreeMap::new();

    let mut record = |party: &str, is_customer: bool, b: &crate::auth::BatchRecord| {
        let p_trimmed = party.trim();
        let c_trimmed = b.commodity_name.trim();
        if p_trimmed.is_empty() || c_trimmed.is_empty() || b.rate <= Decimal::ZERO {
            return;
        }
        let basis = if b.net_weight > Decimal::ZERO {
            b.net_weight
        } else {
            Decimal::from(b.bags_or_crates.max(0))
        };
        let key = (p_trimmed.to_lowercase(), is_customer, c_trimmed.to_lowercase());
        let acc = map.entry(key).or_insert_with(|| Acc {
            party_name: p_trimmed.to_string(),
            is_customer,
            commodity_name: c_trimmed.to_string(),
            bill_count: 0,
            total_pkgs: 0,
            total_wt: Decimal::ZERO,
            total_amt: Decimal::ZERO,
            total_basis: Decimal::ZERO,
            last_price: b.rate,
            last_date: b.trade_date,
            min_price: b.rate,
            max_price: b.rate,
        });
        acc.bill_count += 1;
        acc.total_pkgs += b.bags_or_crates;
        acc.total_wt += b.net_weight;
        acc.total_amt += b.line_amount;
        acc.total_basis += basis;
        if b.trade_date >= acc.last_date {
            acc.last_date = b.trade_date;
            acc.last_price = b.rate;
        }
        if b.rate < acc.min_price {
            acc.min_price = b.rate;
        }
        if b.rate > acc.max_price {
            acc.max_price = b.rate;
        }
    };

    for b in batches {
        if b.status == TradeStatus::Voided {
            continue;
        }
        match b.trade_mode {
            TradeMode::DirectSale => {
                if let Some(ref buyer) = b.buyer_name {
                    record(buyer, true, b);
                }
            }
            TradeMode::DirectPurchase => {
                if let Some(ref seller) = b.seller_name {
                    record(seller, false, b);
                }
            }
            TradeMode::CommissionAgency => {
                if let Some(ref buyer) = b.buyer_name {
                    record(buyer, true, b);
                }
                if let Some(ref seller) = b.seller_name {
                    record(seller, false, b);
                }
            }
        }
    }

    map.into_values()
        .map(|a| {
            let avg_price = if a.total_basis > Decimal::ZERO {
                (a.total_amt / a.total_basis).round_dp(2)
            } else {
                a.last_price.round_dp(2)
            };
            PartyFruitPriceRow {
                party_name: a.party_name,
                is_customer: a.is_customer,
                commodity_name: a.commodity_name,
                bill_count: a.bill_count,
                total_pkgs: a.total_pkgs,
                total_weight: a.total_wt.round_dp(3),
                total_amount: a.total_amt.round_dp(2),
                last_price: a.last_price.round_dp(2),
                last_date: a.last_date,
                min_price: a.min_price.round_dp(2),
                max_price: a.max_price.round_dp(2),
                avg_price,
            }
        })
        .collect()
}

/// Active fruit inventory lot available for Sale, with supplier, purchase date, purchase rate, and remaining qty.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryLot {
    pub commodity_name: String,
    pub lot_no: Option<String>,
    pub supplier_name: String,
    pub purchase_date: NaiveDate,
    pub purchase_rate: Decimal,
    pub remaining_pkgs: i32,
    pub remaining_weight: Decimal,
}

/// Computes currently available inventory lots from posted Direct Purchases minus Direct Sales.
pub fn build_inventory_lots(trades: &[Trade]) -> Vec<InventoryLot> {
    struct LotAcc {
        commodity_name: String,
        lot_no: Option<String>,
        supplier_name: String,
        purchase_date: NaiveDate,
        pur_pkgs: i32,
        pur_wt: Decimal,
        pur_amt: Decimal,
        pur_basis: Decimal,
        sale_pkgs: i32,
        sale_wt: Decimal,
    }

    let mut lots: Vec<LotAcc> = Vec::new();
    let mut key_to_idx: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();

    let mut sorted: Vec<&Trade> = trades
        .iter()
        .filter(|t| t.status != TradeStatus::Voided)
        .collect();
    sorted.sort_by_key(|t| (t.trade_date, t.bill_no));

    // 1. Accumulate Direct Purchases into lots keyed by (commodity, lot_no or synthetic bill key)
    for t in &sorted {
        if t.trade_mode != TradeMode::DirectPurchase {
            continue;
        }
        let supplier = t
            .seller_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Supplier")
            .to_string();

        for (line_idx, l) in t.lines.iter().enumerate() {
            let comm = l.commodity_name.trim();
            if comm.is_empty() {
                continue;
            }
            let lot_opt = l
                .lot_no
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let lot_key = lot_opt
                .clone()
                .unwrap_or_else(|| format!("__bill_{}_{}", t.id, line_idx));
            let key = (comm.to_lowercase(), lot_key.to_lowercase());

            let basis = if l.net_weight > Decimal::ZERO {
                l.net_weight
            } else {
                Decimal::from(l.bags_or_crates.max(0))
            };

            if let Some(&idx) = key_to_idx.get(&key) {
                let acc = &mut lots[idx];
                acc.pur_pkgs += l.bags_or_crates;
                acc.pur_wt += l.net_weight;
                acc.pur_amt += l.amount;
                acc.pur_basis += basis;
                if t.trade_date >= acc.purchase_date {
                    acc.purchase_date = t.trade_date;
                    acc.supplier_name = supplier.clone();
                }
            } else {
                let idx = lots.len();
                key_to_idx.insert(key, idx);
                lots.push(LotAcc {
                    commodity_name: comm.to_string(),
                    lot_no: lot_opt,
                    supplier_name: supplier.clone(),
                    purchase_date: t.trade_date,
                    pur_pkgs: l.bags_or_crates,
                    pur_wt: l.net_weight,
                    pur_amt: l.amount,
                    pur_basis: basis,
                    sale_pkgs: 0,
                    sale_wt: Decimal::ZERO,
                });
            }
        }
    }

    // 2. Deduct Direct Sales (exact lot match first, then FIFO by commodity)
    for t in &sorted {
        if t.trade_mode != TradeMode::DirectSale {
            continue;
        }
        for l in &t.lines {
            let comm = l.commodity_name.trim();
            if comm.is_empty() {
                continue;
            }
            let lot_opt = l
                .lot_no
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let mut rem_pkgs = l.bags_or_crates;
            let mut rem_wt = l.net_weight;

            if let Some(ref lot_str) = lot_opt {
                let key = (comm.to_lowercase(), lot_str.to_lowercase());
                if let Some(&idx) = key_to_idx.get(&key) {
                    let acc = &mut lots[idx];
                    acc.sale_pkgs += rem_pkgs;
                    acc.sale_wt += rem_wt;
                    continue;
                }
            }

            // FIFO across remaining lots of the same commodity
            for acc in &mut lots {
                if !acc.commodity_name.eq_ignore_ascii_case(comm) {
                    continue;
                }
                let avail_pkgs = (acc.pur_pkgs - acc.sale_pkgs).max(0);
                let avail_wt = (acc.pur_wt - acc.sale_wt).max(Decimal::ZERO);
                if avail_pkgs == 0 && avail_wt <= Decimal::ZERO {
                    continue;
                }
                if rem_pkgs > 0 && avail_pkgs > 0 {
                    let take_p = rem_pkgs.min(avail_pkgs);
                    acc.sale_pkgs += take_p;
                    rem_pkgs -= take_p;
                }
                if rem_wt > Decimal::ZERO && avail_wt > Decimal::ZERO {
                    let take_w = rem_wt.min(avail_wt);
                    acc.sale_wt += take_w;
                    rem_wt -= take_w;
                }
                if rem_pkgs <= 0 && rem_wt <= Decimal::ZERO {
                    break;
                }
            }
        }
    }

    lots.into_iter()
        .filter_map(|a| {
            let rem_pkgs = a.pur_pkgs - a.sale_pkgs;
            let rem_wt = (a.pur_wt - a.sale_wt).round_dp(3);
            if rem_pkgs <= 0 && rem_wt <= Decimal::ZERO {
                return None;
            }
            let purchase_rate = if a.pur_basis > Decimal::ZERO {
                (a.pur_amt / a.pur_basis).round_dp(2)
            } else {
                Decimal::ZERO
            };
            Some(InventoryLot {
                commodity_name: a.commodity_name,
                lot_no: a.lot_no,
                supplier_name: a.supplier_name,
                purchase_date: a.purchase_date,
                purchase_rate,
                remaining_pkgs: rem_pkgs,
                remaining_weight: rem_wt,
            })
        })
        .collect()
}

/// Latest posted rate for a `(party_id, is_customer, normalized_fruit_name)` pair.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LastFruitRate {
    pub rate: Decimal,
    pub date: NaiveDate,
}

/// Indexes the most recent posted rate charged to each customer (`is_customer = true`)
/// or paid to each vendor (`is_customer = false`) per commodity.
pub fn build_last_party_rates(trades: &[Trade]) -> BTreeMap<(uuid::Uuid, bool, String), LastFruitRate> {
    let mut sorted: Vec<&Trade> = trades
        .iter()
        .filter(|t| t.status != TradeStatus::Voided)
        .collect();
    sorted.sort_by(|a, b| {
        a.trade_date
            .cmp(&b.trade_date)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.bill_no.cmp(&b.bill_no))
    });

    let mut out: BTreeMap<(uuid::Uuid, bool, String), LastFruitRate> = BTreeMap::new();
    for t in sorted {
        for line in &t.lines {
            let fruit = line.commodity_name.trim().to_lowercase();
            if fruit.is_empty() || line.rate <= Decimal::ZERO {
                continue;
            }
            if matches!(
                t.trade_mode,
                TradeMode::DirectSale | TradeMode::CommissionAgency
            ) && let Some(buyer_id) = t.buyer_party_id
            {
                out.insert(
                    (buyer_id, true, fruit.clone()),
                    LastFruitRate {
                        rate: line.rate.round_dp(2),
                        date: t.trade_date,
                    },
                );
            }
            if matches!(
                t.trade_mode,
                TradeMode::DirectPurchase | TradeMode::CommissionAgency
            ) && let Some(seller_id) = t.seller_party_id
            {
                out.insert(
                    (seller_id, false, fruit),
                    LastFruitRate {
                        rate: line.rate.round_dp(2),
                        date: t.trade_date,
                    },
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::{ChargeSide, TradeCharge, TradeLine};

    #[test]
    fn builds_day_summary_with_patti_direct_and_voids() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let firm_id = Uuid::new_v4();
        let now = chrono::Utc::now();

        let patti = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "PT".into(),
            trade_date: d,
            trade_mode: TradeMode::CommissionAgency,
            seller_party_id: None,
            seller_name: Some("Ramesh Patil".into()),
            buyer_party_id: None,
            buyer_name: Some("Fresh Mart".into()),
            gross_amount: Decimal::from(28000),
            total_charges: Decimal::from(1960),
            net_amount: Decimal::from(26320),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Alphonso Mango".into(),
                Some("L-1".into()),
                20,
                Decimal::from(210),
                Decimal::from(10),
                Decimal::ZERO,
                Decimal::from(140),
            )],
            charges: vec![
                TradeCharge {
                    label: "Arhat".into(),
                    side: ChargeSide::DeductFromSeller,
                    amount: Decimal::from(1680),
                },
                TradeCharge {
                    label: "Mandi Tax".into(),
                    side: ChargeSide::AddToBuyer,
                    amount: Decimal::from(280),
                },
            ],
        };

        let pur = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "PUR".into(),
            trade_date: d,
            trade_mode: TradeMode::DirectPurchase,
            seller_party_id: None,
            seller_name: Some("Nashik Farm".into()),
            buyer_party_id: None,
            buyer_name: None,
            gross_amount: Decimal::from(10000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(10000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Shimla Apple".into(),
                None,
                10,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::from(1000),
            )],
            charges: Vec::new(),
        };

        let sale_void = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 2,
            bill_prefix: "INV".into(),
            trade_date: d,
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: None,
            buyer_name: Some("Cancelled Buyer".into()),
            gross_amount: Decimal::from(5000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(5000),
            voucher_id: None,
            status: TradeStatus::Voided,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Shimla Apple".into(),
                None,
                5,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::ZERO,
                Decimal::from(1000),
            )],
            charges: Vec::new(),
        };

        let cb = CashbookSummary {
            opening_balance: Decimal::from(50000),
            total_receipts: Decimal::from(12000),
            total_payments: Decimal::from(8000),
            closing_balance: Decimal::from(54000),
            ..Default::default()
        };

        let report = build_day_summary(d, &[patti, pur, sale_void], &cb, &[], 15);
        // Patti seller net = 28000 - 1680 = 26320; Direct Purchase = 10000 => 36320
        assert_eq!(report.summary.patti_seller_net, Decimal::from(26320));
        assert_eq!(report.summary.total_purchase_value, Decimal::from(36320));
        // Patti buyer net = 28000 + 280 = 28280; voided Direct Sale excluded
        assert_eq!(report.summary.patti_buyer_net, Decimal::from(28280));
        assert_eq!(report.summary.total_sale_value, Decimal::from(28280));
        assert_eq!(report.summary.patti_commission_spread, Decimal::from(1960));
        assert_eq!(report.summary.voided_trade_count, 1);
        assert_eq!(report.summary.crates_pending_total, 15);
        assert_eq!(report.purchases.len(), 2); // patti + direct purchase
        assert_eq!(report.sales.len(), 2); // patti + voided sale shown in register
        assert_eq!(report.commodities.len(), 2);
    }

    #[test]
    fn builds_live_fruit_stock_from_direct_trades() {
        let firm_id = Uuid::new_v4();
        let d = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let pur = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "PUR".into(),
            trade_date: d,
            trade_mode: TradeMode::DirectPurchase,
            seller_party_id: None,
            seller_name: Some("Vendor".into()),
            buyer_party_id: None,
            buyer_name: None,
            gross_amount: Decimal::from(14000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(14000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "Alphonso Mango".into(),
                None,
                10,
                Decimal::from(100),
                Decimal::ZERO,
                Decimal::from(100),
                Decimal::from(140),
            )],
            charges: Vec::new(),
        };
        let sale = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "INV".into(),
            trade_date: d,
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: None,
            buyer_name: Some("Buyer".into()),
            gross_amount: Decimal::from(6800),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(6800),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: chrono::Utc::now(),
            lines: vec![TradeLine::compute(
                "alphonso mango".into(),
                None,
                4,
                Decimal::from(40),
                Decimal::ZERO,
                Decimal::from(40),
                Decimal::from(170),
            )],
            charges: Vec::new(),
        };
        let rows = build_fruit_stock(&[pur, sale], &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].purchased_pkgs, 10);
        assert_eq!(rows[0].sold_pkgs, 4);
        assert_eq!(rows[0].balance_pkgs, 6);
        assert_eq!(rows[0].balance_weight, Decimal::from(60));
        assert_eq!(rows[0].est_stock_value, Decimal::from(8400));
    }

    #[test]
    fn builds_batch_summaries_and_customer_prices() {
        let d1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let batches = vec![
            crate::auth::BatchRecord {
                trade_id: Uuid::new_v4(),
                bill_no: "DP-1".into(),
                trade_date: d1,
                trade_mode: TradeMode::DirectPurchase,
                lot_no: Some("LOT-A".into()),
                commodity_name: "Shimla Apple".into(),
                seller_name: Some("Orchard Co".into()),
                buyer_name: None,
                bags_or_crates: 10,
                gross_weight: Decimal::from(100),
                tare_weight: Decimal::ZERO,
                net_weight: Decimal::from(100),
                rate: Decimal::from(80),
                line_amount: Decimal::from(8000),
                status: TradeStatus::Posted,
            },
            crate::auth::BatchRecord {
                trade_id: Uuid::new_v4(),
                bill_no: "DS-1".into(),
                trade_date: d2,
                trade_mode: TradeMode::DirectSale,
                lot_no: Some("LOT-A".into()),
                commodity_name: "Shimla Apple".into(),
                seller_name: None,
                buyer_name: Some("Fresh Mart".into()),
                bags_or_crates: 6,
                gross_weight: Decimal::from(60),
                tare_weight: Decimal::ZERO,
                net_weight: Decimal::from(60),
                rate: Decimal::from(110),
                line_amount: Decimal::from(6600),
                status: TradeStatus::Posted,
            },
        ];

        let lots = build_batch_lot_summaries(&batches);
        assert_eq!(lots.len(), 1);
        assert_eq!(lots[0].lot_no, "LOT-A");
        assert_eq!(lots[0].avg_purchase_price, Decimal::from(80));
        assert_eq!(lots[0].avg_sale_price, Decimal::from(110));
        assert_eq!(lots[0].balance_pkgs, 4);
        assert_eq!(lots[0].balance_weight, Decimal::from(40));
        assert_eq!(lots[0].margin_per_unit, Decimal::from(30));

        let prices = build_party_fruit_prices(&batches);
        assert_eq!(prices.len(), 2);
        let cust = prices.iter().find(|p| p.is_customer).unwrap();
        assert_eq!(cust.party_name, "Fresh Mart");
        assert_eq!(cust.last_price, Decimal::from(110));
        let sup = prices.iter().find(|p| !p.is_customer).unwrap();
        assert_eq!(sup.party_name, "Orchard Co");
        assert_eq!(sup.last_price, Decimal::from(80));
    }

    #[test]
    fn builds_inventory_lots_with_remaining_qty_and_supplier() {
        let d1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let firm_id = Uuid::new_v4();
        let now = chrono::Utc::now();

        let pur = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "DP".into(),
            trade_date: d1,
            trade_mode: TradeMode::DirectPurchase,
            seller_party_id: None,
            seller_name: Some("Himalaya Orchards".into()),
            buyer_party_id: None,
            buyer_name: None,
            gross_amount: Decimal::from(9000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(9000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Shimla Apple".into(),
                Some("L-99".into()),
                10,
                Decimal::from(100),
                Decimal::ZERO,
                Decimal::from(100),
                Decimal::from(90),
            )],
            charges: Vec::new(),
        };
        let sale = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 2,
            bill_prefix: "DS".into(),
            trade_date: d2,
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: None,
            buyer_name: Some("City Mart".into()),
            gross_amount: Decimal::from(4400),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(4400),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Shimla Apple".into(),
                Some("L-99".into()),
                4,
                Decimal::from(40),
                Decimal::ZERO,
                Decimal::from(40),
                Decimal::from(110),
            )],
            charges: Vec::new(),
        };

        let lots = build_inventory_lots(&[pur, sale]);
        assert_eq!(lots.len(), 1);
        assert_eq!(lots[0].commodity_name, "Shimla Apple");
        assert_eq!(lots[0].lot_no.as_deref(), Some("L-99"));
        assert_eq!(lots[0].supplier_name, "Himalaya Orchards");
        assert_eq!(lots[0].purchase_date, d1);
        assert_eq!(lots[0].purchase_rate, Decimal::from(90));
        assert_eq!(lots[0].remaining_pkgs, 6);
        assert_eq!(lots[0].remaining_weight, Decimal::from(60));
    }

    #[test]
    fn indexes_latest_party_fruit_rates_and_skips_voided() {
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let firm_id = Uuid::new_v4();
        let seller_id = Uuid::new_v4();
        let buyer_id = Uuid::new_v4();
        let now = chrono::Utc::now();

        let sale1 = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "SL".into(),
            trade_date: d1,
            trade_mode: TradeMode::DirectSale,
            seller_party_id: None,
            seller_name: None,
            buyer_party_id: Some(buyer_id),
            buyer_name: Some("Fresh Mart".into()),
            gross_amount: Decimal::from(1000),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(1000),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Mango".into(),
                None,
                10,
                Decimal::from(100),
                Decimal::ZERO,
                Decimal::from(100),
                Decimal::from(115),
            )],
            charges: Vec::new(),
        };
        let mut sale2 = sale1.clone();
        sale2.id = Uuid::new_v4();
        sale2.bill_no = 2;
        sale2.trade_date = d2;
        sale2.lines = vec![TradeLine::compute(
            "Mango".into(),
            None,
            5,
            Decimal::from(50),
            Decimal::ZERO,
            Decimal::from(50),
            Decimal::from(128),
        )];
        let mut voided_sale = sale2.clone();
        voided_sale.id = Uuid::new_v4();
        voided_sale.bill_no = 3;
        voided_sale.status = TradeStatus::Voided;
        voided_sale.lines = vec![TradeLine::compute(
            "Mango".into(),
            None,
            5,
            Decimal::from(50),
            Decimal::ZERO,
            Decimal::from(50),
            Decimal::from(999),
        )];

        let pur = Trade {
            id: Uuid::new_v4(),
            firm_id,
            bill_no: 1,
            bill_prefix: "PR".into(),
            trade_date: d1,
            trade_mode: TradeMode::DirectPurchase,
            seller_party_id: Some(seller_id),
            seller_name: Some("Orchard Farms".into()),
            buyer_party_id: None,
            buyer_name: None,
            gross_amount: Decimal::from(900),
            total_charges: Decimal::ZERO,
            net_amount: Decimal::from(900),
            voucher_id: None,
            status: TradeStatus::Posted,
            notes: None,
            created_at: now,
            lines: vec![TradeLine::compute(
                "Mango".into(),
                None,
                10,
                Decimal::from(100),
                Decimal::ZERO,
                Decimal::from(100),
                Decimal::from(92),
            )],
            charges: Vec::new(),
        };

        let rates = build_last_party_rates(&[sale2, voided_sale, sale1, pur]);
        let cust = rates.get(&(buyer_id, true, "mango".into())).unwrap();
        assert_eq!(cust.rate, Decimal::from(128));
        assert_eq!(cust.date, d2);
        let vend = rates.get(&(seller_id, false, "mango".into())).unwrap();
        assert_eq!(vend.rate, Decimal::from(92));
        assert_eq!(vend.date, d1);
    }
}
