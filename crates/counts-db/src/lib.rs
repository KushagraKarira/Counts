pub mod auth;
pub mod config;
#[cfg(test)]
pub mod memory;
pub mod postgres;

use chrono::NaiveDate;
use counts_core::{
    Account, AuditLogEntry, BalanceSide, BatchRecord, CashbookSummary, Commodity, CommodityUnit,
    CrateMovement, CrateOverviewSummary, CrateType, Firm, MisSummary, Party, PartyType, UserRole,
    Voucher,
};
use rust_decimal::Decimal;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("Database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("Migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("Domain error: {0}")]
    Core(#[from] counts_core::CoreError),
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("Authentication failed: {0}")]
    Auth(String),
    #[error("Record not found: {0}")]
    NotFound(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct CreateUserRequest {
    pub username: String,
    pub display_name: String,
    pub role: UserRole,
    pub password: String,
}

#[derive(Debug, Clone)]
pub struct MisSnapshot {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub summary: MisSummary,
    pub batches: Vec<BatchRecord>,
    pub fruit_stock: Vec<counts_core::FruitStockRow>,
    pub crate_movements: Vec<CrateMovement>,
    pub audit_logs: Vec<AuditLogEntry>,
}

#[derive(Debug, Clone)]
pub struct NewPartyRequest {
    pub code: Option<String>,
    pub name: String,
    pub party_type: PartyType,
    pub village_or_city: Option<String>,
    pub phone: Option<String>,
    pub gstin: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PartyFormRequest {
    pub code: Option<String>,
    pub name: String,
    pub party_type: PartyType,
    pub village_or_city: Option<String>,
    pub phone: Option<String>,
    pub gstin: Option<String>,
    pub opening_balance: Decimal,
    pub opening_side: BalanceSide,
    pub credit_limit: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CommodityFormRequest {
    pub code: Option<String>,
    pub name: String,
    pub unit: CommodityUnit,
    pub default_rate: Decimal,
    pub hsn_code: Option<String>,
    pub gst_rate_pct: Decimal,
    pub notes: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CrateTypeFormRequest {
    pub code: String,
    pub name: String,
    pub deposit_rate: Decimal,
}

#[derive(Debug, Clone)]
pub struct CrateSnapshot {
    pub crate_types: Vec<CrateType>,
    pub movements: Vec<CrateMovement>,
    pub balances: Vec<counts_core::PartyCrateBalance>,
    pub summary: CrateOverviewSummary,
}

/// Snapshot of data loaded for a single daybook/cashbook screen refresh.
#[derive(Debug, Clone)]
pub struct DaybookSnapshot {
    pub date: NaiveDate,
    pub firm: Firm,
    pub accounts: Vec<Account>,
    pub parties: Vec<Party>,
    pub commodities: Vec<Commodity>,
    pub vouchers: Vec<Voucher>,
    pub summary: CashbookSummary,
}
