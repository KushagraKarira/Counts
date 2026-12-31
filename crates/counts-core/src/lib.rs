pub mod auth;
pub mod crates;
pub mod domain;
pub mod ledger;
pub mod money;
pub mod reports;
pub mod trade;
pub mod voucher;

pub use auth::{AuditLogEntry, BatchRecord, MisSummary, UserAccount, UserRole};
pub use crates::{
    CrateMovement, CrateMovementStatus, CrateMovementType, CrateOverviewSummary, CrateType,
    NewCrateMovementRequest, PartyCrateBalance, compute_party_crate_balances, summarize_crates,
};
pub use domain::{
    Account, AccountSubtype, AccountType, BalanceSide, Firm, Party, PartyType,
};
pub use ledger::{
    PartyBalanceSummary, PartyLedgerRow, PartyStatement, RawPartyEntry, build_party_statement,
    format_balance_inr, format_balance_plain, signed_amount, unsigned_with_side,
};
pub use money::{amount_in_words_inr, format_inr, format_inr_plain, parse_amount};
pub use reports::{
    CommodityDayRow, DayPurchaseSaleSummary, DaySummaryReport, DayTradeRow, build_day_summary,
};
pub use trade::{
    ChargeMode, ChargeSide, NewTradeRequest, Trade, TradeAccounts, TradeCharge, TradeLine,
    TradeMode, TradeStatus, TradeTotals, build_trade_voucher, compute_trade_totals,
};
pub use voucher::{
    CashbookSummary, NewVoucherRequest, PaymentMode, Voucher, VoucherEntry, VoucherStatus,
    VoucherType, build_balanced_entries,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Amount must be greater than zero")]
    NonPositiveAmount,
    #[error("Invalid amount '{0}'")]
    InvalidAmount(String),
    #[error("Voucher entries are unbalanced: debit={debit}, credit={credit}")]
    UnbalancedVoucher {
        debit: rust_decimal::Decimal,
        credit: rust_decimal::Decimal,
    },
    #[error("Missing required field: {0}")]
    MissingField(&'static str),
    #[error("Invalid voucher: {0}")]
    InvalidVoucher(String),
}
