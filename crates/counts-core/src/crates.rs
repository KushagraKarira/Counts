use crate::domain::PartyType;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateType {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub code: String,
    pub name: String,
    pub deposit_rate: Decimal,
    pub is_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrateMovementType {
    Opening,
    Issued,
    Returned,
    LostDamaged,
}

impl CrateMovementType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Opening => "Opening Balance",
            Self::Issued => "Issued (Out)",
            Self::Returned => "Returned (In)",
            Self::LostDamaged => "Lost / Damaged",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Opening => "Opening",
            Self::Issued => "Issued",
            Self::Returned => "Returned",
            Self::LostDamaged => "Lost/Dmg",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Opening => "opening",
            Self::Issued => "issued",
            Self::Returned => "returned",
            Self::LostDamaged => "lost_damaged",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "opening" => Self::Opening,
            "returned" => Self::Returned,
            "lost_damaged" => Self::LostDamaged,
            _ => Self::Issued,
        }
    }

    /// Signed impact on returnable empties held by the party.
    pub fn signed_qty(&self, qty: i32) -> i32 {
        match self {
            Self::Opening | Self::Issued => qty,
            Self::Returned | Self::LostDamaged => -qty,
        }
    }

    pub const ALL: [CrateMovementType; 4] = [
        Self::Issued,
        Self::Returned,
        Self::LostDamaged,
        Self::Opening,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrateMovementStatus {
    Posted,
    Voided,
}

impl CrateMovementStatus {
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
pub struct CrateMovement {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub movement_no: i64,
    pub movement_prefix: String,
    pub movement_date: NaiveDate,
    pub party_id: Uuid,
    pub party_name: String,
    pub crate_type_id: Uuid,
    pub crate_type_name: String,
    pub movement_type: CrateMovementType,
    pub quantity: i32,
    pub deposit_rate: Decimal,
    pub trade_id: Option<Uuid>,
    pub notes: String,
    pub status: CrateMovementStatus,
    pub void_reason: Option<String>,
    pub created_by: String,
    pub workstation: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl CrateMovement {
    pub fn display_number(&self) -> String {
        format!("{}-{:05}", self.movement_prefix, self.movement_no)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCrateMovementRequest {
    pub movement_date: NaiveDate,
    pub party_id: Uuid,
    pub party_name: String,
    pub crate_type_id: Uuid,
    pub crate_type_name: String,
    pub movement_type: CrateMovementType,
    pub quantity: i32,
    pub deposit_rate: Decimal,
    pub trade_id: Option<Uuid>,
    pub notes: String,
    pub created_by: String,
    pub workstation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyCrateBalance {
    pub party_id: Uuid,
    pub party_name: String,
    pub party_type: PartyType,
    pub crate_type_id: Uuid,
    pub crate_type_name: String,
    pub deposit_rate: Decimal,
    pub issued_qty: i64,
    pub returned_qty: i64,
    pub lost_qty: i64,
    /// Positive means party owes empties back to JJ Fruits; negative means excess returned.
    pub pending_qty: i64,
    pub deposit_value: Decimal,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CrateOverviewSummary {
    pub total_pending: i64,
    pub total_deposit_value: Decimal,
    pub parties_holding: usize,
    pub issued_today: i64,
    pub returned_today: i64,
}

/// Computes per-(party, crate_type) pending balances from posted movements.
pub fn compute_party_crate_balances(
    movements: &[CrateMovement],
    crate_types: &[CrateType],
    party_types: &std::collections::HashMap<Uuid, PartyType>,
) -> Vec<PartyCrateBalance> {
    let mut map: BTreeMap<(String, String, Uuid, Uuid), PartyCrateBalance> = BTreeMap::new();

    for m in movements {
        if m.status != CrateMovementStatus::Posted {
            continue;
        }
        let key = (
            m.party_name.to_lowercase(),
            m.crate_type_name.to_lowercase(),
            m.party_id,
            m.crate_type_id,
        );
        let default_rate = crate_types
            .iter()
            .find(|c| c.id == m.crate_type_id)
            .map(|c| c.deposit_rate)
            .unwrap_or(m.deposit_rate);
        let ptype = party_types.get(&m.party_id).copied().unwrap_or(PartyType::Other);

        let entry = map.entry(key).or_insert_with(|| PartyCrateBalance {
            party_id: m.party_id,
            party_name: m.party_name.clone(),
            party_type: ptype,
            crate_type_id: m.crate_type_id,
            crate_type_name: m.crate_type_name.clone(),
            deposit_rate: default_rate,
            issued_qty: 0,
            returned_qty: 0,
            lost_qty: 0,
            pending_qty: 0,
            deposit_value: Decimal::ZERO,
        });

        let q = m.quantity as i64;
        match m.movement_type {
            CrateMovementType::Opening | CrateMovementType::Issued => entry.issued_qty += q,
            CrateMovementType::Returned => entry.returned_qty += q,
            CrateMovementType::LostDamaged => entry.lost_qty += q,
        }
        entry.pending_qty += m.movement_type.signed_qty(m.quantity) as i64;
    }

    let mut out: Vec<PartyCrateBalance> = map
        .into_values()
        .map(|mut b| {
            b.deposit_value = if b.pending_qty > 0 {
                (Decimal::from(b.pending_qty) * b.deposit_rate).round_dp(2)
            } else {
                Decimal::ZERO
            };
            b
        })
        .collect();
    out.sort_by(|a, b| {
        b.pending_qty
            .cmp(&a.pending_qty)
            .then_with(|| a.party_name.to_lowercase().cmp(&b.party_name.to_lowercase()))
    });
    out
}

pub fn summarize_crates(
    balances: &[PartyCrateBalance],
    movements: &[CrateMovement],
    today: NaiveDate,
) -> CrateOverviewSummary {
    use std::collections::HashSet;
    let mut s = CrateOverviewSummary::default();
    let mut holders = HashSet::new();

    for b in balances {
        if b.pending_qty > 0 {
            s.total_pending += b.pending_qty;
            s.total_deposit_value += b.deposit_value;
            holders.insert(b.party_id);
        }
    }
    s.parties_holding = holders.len();

    for m in movements {
        if m.status != CrateMovementStatus::Posted || m.movement_date != today {
            continue;
        }
        match m.movement_type {
            CrateMovementType::Issued => s.issued_today += m.quantity as i64,
            CrateMovementType::Returned => s.returned_today += m.quantity as i64,
            _ => {}
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn computes_pending_empties_deposit_and_excludes_voided() {
        let firm_id = Uuid::new_v4();
        let p_id = Uuid::new_v4();
        let ct_id = Uuid::new_v4();
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

        let ctypes = vec![CrateType {
            id: ct_id,
            firm_id,
            code: "PL20".into(),
            name: "Plastic Crate (20 kg)".into(),
            deposit_rate: Decimal::from(150),
            is_active: true,
        }];
        let mut ptypes = HashMap::new();
        ptypes.insert(p_id, PartyType::Buyer);

        let mk = |mt: CrateMovementType, qty: i32, status: CrateMovementStatus| CrateMovement {
            id: Uuid::new_v4(),
            firm_id,
            movement_no: 1,
            movement_prefix: "CR".into(),
            movement_date: today,
            party_id: p_id,
            party_name: "Kisan Fresh Mart".into(),
            crate_type_id: ct_id,
            crate_type_name: "Plastic Crate (20 kg)".into(),
            movement_type: mt,
            quantity: qty,
            deposit_rate: Decimal::from(150),
            trade_id: None,
            notes: String::new(),
            status,
            void_reason: None,
            created_by: "Owner".into(),
            workstation: None,
            created_at: Utc::now(),
        };

        let movs = vec![
            mk(CrateMovementType::Opening, 10, CrateMovementStatus::Posted),
            mk(CrateMovementType::Issued, 25, CrateMovementStatus::Posted),
            mk(CrateMovementType::Returned, 12, CrateMovementStatus::Posted),
            mk(CrateMovementType::LostDamaged, 3, CrateMovementStatus::Posted),
            mk(CrateMovementType::Issued, 99, CrateMovementStatus::Voided),
        ];

        let bals = compute_party_crate_balances(&movs, &ctypes, &ptypes);
        assert_eq!(bals.len(), 1);
        // 10 + 25 - 12 - 3 = 20 pending * 150 = 3000
        assert_eq!(bals[0].pending_qty, 20);
        assert_eq!(bals[0].deposit_value, Decimal::from(3000));

        let summary = summarize_crates(&bals, &movs, today);
        assert_eq!(summary.total_pending, 20);
        assert_eq!(summary.total_deposit_value, Decimal::from(3000));
        assert_eq!(summary.parties_holding, 1);
        assert_eq!(summary.issued_today, 25);
        assert_eq!(summary.returned_today, 12);
    }
}
