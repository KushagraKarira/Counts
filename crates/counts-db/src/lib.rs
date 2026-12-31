pub mod config;
pub mod memory;
pub mod postgres;

use chrono::NaiveDate;
use counts_core::{Account, BalanceSide, CashbookSummary, Firm, Party, PartyType, Voucher};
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
    #[error("Record not found: {0}")]
    NotFound(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct NewPartyRequest {
    pub name: String,
    pub party_type: PartyType,
    pub village_or_city: Option<String>,
    pub phone: Option<String>,
    pub gstin: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PartyFormRequest {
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

/// Snapshot of data loaded for a single daybook/cashbook screen refresh.
#[derive(Debug, Clone)]
pub struct DaybookSnapshot {
    pub date: NaiveDate,
    pub firm: Firm,
    pub accounts: Vec<Account>,
    pub parties: Vec<Party>,
    pub vouchers: Vec<Voucher>,
    pub summary: CashbookSummary,
}
