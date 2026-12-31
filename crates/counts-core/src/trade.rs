use chrono::NaiveDate;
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
            Self::CommissionAgency => "Commission Agency (Patti)",
            Self::DirectPurchase => "Direct Purchase",
            Self::DirectSale => "Direct Sale",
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeCharge {
    pub label: String,
    pub side: ChargeSide,
    pub amount: Decimal,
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
    pub buyer_party_id: Option<Uuid>,
    pub gross_amount: Decimal,
    pub total_charges: Decimal,
    pub net_amount: Decimal,
    pub lines: Vec<TradeLine>,
    pub charges: Vec<TradeCharge>,
}
