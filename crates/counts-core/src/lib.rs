pub mod domain;
pub mod money;
pub mod trade;
pub mod voucher;

pub use domain::{
    Account, AccountSubtype, AccountType, BalanceSide, Firm, Party, PartyType,
};
pub use money::{format_inr, format_inr_plain, amount_in_words_inr, parse_amount};
pub use trade::{ChargeMode, ChargeSide, Trade, TradeCharge, TradeLine, TradeMode};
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
