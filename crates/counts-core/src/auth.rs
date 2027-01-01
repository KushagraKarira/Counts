use crate::trade::{TradeMode, TradeStatus};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Exact RBAC roles for Counts (JJ Fruits).
/// - `emp`: read-only access
/// - `accountant`: read & write access across Cashbook, Billing, Party Khata, and Crates
/// - `admin`: read & write + MIS Dashboard with full batch tracking + manage emp/accountant staff
/// - `root`: unrestricted, including DB pointer, software settings/parameters, updates, and all staff
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    Emp,
    Accountant,
    Admin,
    Root,
}

impl UserRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Emp => "emp",
            Self::Accountant => "accountant",
            Self::Admin => "admin",
            Self::Root => "root",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Emp => "emp (Read Only)",
            Self::Accountant => "accountant (Read & Write)",
            Self::Admin => "admin (R/W + MIS)",
            Self::Root => "root (Full Control)",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "root" | "owner" => Self::Root,
            "admin" => Self::Admin,
            "accountant" => Self::Accountant,
            _ => Self::Emp,
        }
    }

    pub fn can_write(&self) -> bool {
        matches!(self, Self::Accountant | Self::Admin | Self::Root)
    }

    pub fn can_view_mis(&self) -> bool {
        matches!(self, Self::Admin | Self::Root)
    }

    pub fn can_view_reports(&self) -> bool {
        matches!(self, Self::Admin | Self::Root)
    }

    pub fn can_manage_staff(&self) -> bool {
        matches!(self, Self::Admin | Self::Root)
    }

    /// Managing Party masters (Customer, Supplier, Transporter, Expenses) and Fruits catalog requires `admin` or `root`.
    pub fn can_manage_masters(&self) -> bool {
        matches!(self, Self::Admin | Self::Root)
    }

    pub fn can_manage_settings(&self) -> bool {
        matches!(self, Self::Root)
    }

    /// Determines whether a user with `self` role may create, edit, or toggle an account with `target` role.
    pub fn can_manage_role(&self, target: UserRole) -> bool {
        match self {
            Self::Root => true,
            Self::Admin => matches!(target, Self::Emp | Self::Accountant),
            _ => false,
        }
    }

    /// Role name shown in the UI — hides the internal privileged role.
    pub fn visible_str(&self) -> &'static str {
        match self {
            Self::Emp => "emp",
            Self::Accountant => "accountant",
            Self::Admin | Self::Root => "admin",
        }
    }

    /// Role dropdown label shown in the UI — hides the internal privileged role.
    pub fn visible_label(&self) -> &'static str {
        match self {
            Self::Emp => "emp (Read Only)",
            Self::Accountant => "accountant (Read & Write)",
            Self::Admin | Self::Root => "admin (R/W + MIS)",
        }
    }

    pub const VISIBLE_ALL: [UserRole; 3] = [Self::Emp, Self::Accountant, Self::Admin];
    #[allow(dead_code)]
    pub const ALL: [UserRole; 4] = [Self::Emp, Self::Accountant, Self::Admin, Self::Root];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccount {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub role: UserRole,
    pub is_active: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Flattened batch/lot row across all bills for the MIS Dashboard (`admin` & `root`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRecord {
    pub trade_id: Uuid,
    pub bill_no: String,
    pub trade_date: NaiveDate,
    pub trade_mode: TradeMode,
    pub status: TradeStatus,
    pub lot_no: Option<String>,
    pub commodity_name: String,
    pub seller_name: Option<String>,
    pub buyer_name: Option<String>,
    pub bags_or_crates: i32,
    pub gross_weight: Decimal,
    pub tare_weight: Decimal,
    pub net_weight: Decimal,
    pub rate: Decimal,
    pub line_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: i64,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub action: String,
    pub actor: String,
    pub workstation: Option<String>,
    pub details_json: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MisSummary {
    pub total_batches: usize,
    pub total_pkgs: i64,
    pub total_net_weight: Decimal,
    pub commission_gross: Decimal,
    pub total_charges_arhat: Decimal,
    pub direct_sales: Decimal,
    pub direct_purchases: Decimal,
    pub total_receivables_dr: Decimal,
    pub total_payables_cr: Decimal,
    pub pending_crates: i64,
    pub voided_bills: usize,
    pub audit_event_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_permissions_match_spec() {
        // emp: read-only
        assert!(!UserRole::Emp.can_write());
        assert!(!UserRole::Emp.can_view_mis());
        assert!(!UserRole::Emp.can_view_reports());
        assert!(!UserRole::Emp.can_manage_staff());
        assert!(!UserRole::Emp.can_manage_masters());
        assert!(!UserRole::Emp.can_manage_settings());

        // accountant: read & write only
        assert!(UserRole::Accountant.can_write());
        assert!(!UserRole::Accountant.can_view_mis());
        assert!(!UserRole::Accountant.can_view_reports());
        assert!(!UserRole::Accountant.can_manage_staff());
        assert!(!UserRole::Accountant.can_manage_masters());
        assert!(!UserRole::Accountant.can_manage_settings());

        // admin: R/W + MIS + Reports + masters + manage emp/accountant only
        assert!(UserRole::Admin.can_write());
        assert!(UserRole::Admin.can_view_mis());
        assert!(UserRole::Admin.can_view_reports());
        assert!(UserRole::Admin.can_manage_staff());
        assert!(UserRole::Admin.can_manage_masters());
        assert!(UserRole::Admin.can_manage_role(UserRole::Emp));
        assert!(UserRole::Admin.can_manage_role(UserRole::Accountant));
        assert!(!UserRole::Admin.can_manage_role(UserRole::Admin));
        assert!(!UserRole::Admin.can_manage_role(UserRole::Root));
        assert!(!UserRole::Admin.can_manage_settings());

        // root: full control
        assert!(UserRole::Root.can_write());
        assert!(UserRole::Root.can_view_mis());
        assert!(UserRole::Root.can_view_reports());
        assert!(UserRole::Root.can_manage_staff());
        assert!(UserRole::Root.can_manage_masters());
        assert!(UserRole::Root.can_manage_role(UserRole::Root));
        assert!(UserRole::Root.can_manage_settings());
    }
}
