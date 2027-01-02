use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageLocation {
    ColdStorage,
    Godown,
    ShopFloor,
}

impl StorageLocation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ColdStorage => "cold_storage",
            Self::Godown => "godown",
            Self::ShopFloor => "shop_floor",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ColdStorage => "Cold Storage",
            Self::Godown => "Godown",
            Self::ShopFloor => "Shop Floor",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "godown" => Self::Godown,
            "shop_floor" => Self::ShopFloor,
            _ => Self::ColdStorage,
        }
    }

    pub const ALL: [StorageLocation; 3] = [Self::ColdStorage, Self::Godown, Self::ShopFloor];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageLotStatus {
    InStorage,
    Partial,
    Cleared,
    Voided,
}

impl StorageLotStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InStorage => "in_storage",
            Self::Partial => "partial",
            Self::Cleared => "cleared",
            Self::Voided => "voided",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InStorage => "In Storage",
            Self::Partial => "Partial Out",
            Self::Cleared => "Cleared",
            Self::Voided => "Voided",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "partial" => Self::Partial,
            "cleared" => Self::Cleared,
            "voided" => Self::Voided,
            _ => Self::InStorage,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageLot {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub lot_no: String,
    pub party_id: Option<Uuid>,
    pub party_name: String,
    pub commodity_name: String,
    pub location: StorageLocation,
    pub chamber: Option<String>,
    pub inward_date: NaiveDate,
    pub initial_qty: i32,
    pub remaining_qty: i32,
    pub weight_kg: Decimal,
    pub rent_rate_per_pkg_day: Decimal,
    pub status: StorageLotStatus,
    pub notes: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

impl StorageLot {
    pub fn days_stored(&self, as_of: NaiveDate) -> i64 {
        (as_of - self.inward_date).num_days().max(1)
    }

    pub fn estimated_rent(&self, as_of: NaiveDate) -> Decimal {
        if self.status == StorageLotStatus::Voided || self.remaining_qty <= 0 {
            return Decimal::ZERO;
        }
        let days = Decimal::from(self.days_stored(as_of));
        (Decimal::from(self.remaining_qty) * self.rent_rate_per_pkg_day * days).round_dp(2)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageMovement {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub lot_id: Uuid,
    pub movement_date: NaiveDate,
    pub qty_out: i32,
    pub rent_charged: Decimal,
    pub notes: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewStorageLotRequest {
    pub lot_no: String,
    pub party_id: Option<Uuid>,
    pub party_name: String,
    pub commodity_name: String,
    pub location: StorageLocation,
    pub chamber: Option<String>,
    pub inward_date: NaiveDate,
    pub qty: i32,
    pub weight_kg: Decimal,
    pub rent_rate_per_pkg_day: Decimal,
    pub notes: String,
    pub created_by: String,
}

#[derive(Debug, Clone)]
pub struct StorageDispatchRequest {
    pub lot_id: Uuid,
    pub movement_date: NaiveDate,
    pub qty_out: i32,
    pub rent_charged: Decimal,
    pub notes: String,
    pub created_by: String,
}

#[derive(Debug, Clone, Default)]
pub struct StorageSummary {
    pub active_lots: usize,
    pub cold_storage_pkgs: i64,
    pub godown_pkgs: i64,
    pub shop_floor_pkgs: i64,
    pub est_accrued_rent: Decimal,
}

pub fn summarize_storage(lots: &[StorageLot], as_of: NaiveDate) -> StorageSummary {
    let mut s = StorageSummary::default();
    for lot in lots {
        if matches!(lot.status, StorageLotStatus::Voided | StorageLotStatus::Cleared)
            || lot.remaining_qty <= 0
        {
            continue;
        }
        s.active_lots += 1;
        let q = lot.remaining_qty as i64;
        match lot.location {
            StorageLocation::ColdStorage => s.cold_storage_pkgs += q,
            StorageLocation::Godown => s.godown_pkgs += q,
            StorageLocation::ShopFloor => s.shop_floor_pkgs += q,
        }
        s.est_accrued_rent += lot.estimated_rent(as_of);
    }
    s.est_accrued_rent = s.est_accrued_rent.round_dp(2);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_storage_rent_and_summary() {
        let d1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2027, 1, 11).unwrap();
        let lot = StorageLot {
            id: Uuid::new_v4(),
            firm_id: Uuid::new_v4(),
            lot_no: "CS-101".into(),
            party_id: None,
            party_name: "Nashik Orchards".into(),
            commodity_name: "Shimla Apple".into(),
            location: StorageLocation::ColdStorage,
            chamber: Some("Chamber-1".into()),
            inward_date: d1,
            initial_qty: 100,
            remaining_qty: 80,
            weight_kg: Decimal::from(1600),
            rent_rate_per_pkg_day: Decimal::from(2),
            status: StorageLotStatus::Partial,
            notes: String::new(),
            created_by: "admin".into(),
            created_at: Utc::now(),
        };
        assert_eq!(lot.days_stored(d2), 10);
        assert_eq!(lot.estimated_rent(d2), Decimal::from(1600));
        let sum = summarize_storage(&[lot], d2);
        assert_eq!(sum.active_lots, 1);
        assert_eq!(sum.cold_storage_pkgs, 80);
        assert_eq!(sum.est_accrued_rent, Decimal::from(1600));
    }
}
