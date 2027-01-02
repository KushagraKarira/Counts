pub mod ageing;
pub mod auth;
pub mod bank_rec;
pub mod crates;
pub mod credit_notes;
pub mod csv_export;
pub mod dispatch;
pub mod domain;
pub mod financials;
pub mod ledger;
pub mod money;
pub mod reports;
pub mod search;
pub mod storage;
pub mod trade;
pub mod voucher;

pub use bank_rec::{
    BankRecReport, BankStatementRow, parse_bank_statement_csv, reconcile_bank_statement,
};
pub use storage::{
    NewStorageLotRequest, StorageDispatchRequest, StorageLocation, StorageLot, StorageLotStatus,
    StorageMovement, StorageSummary, summarize_storage,
};

pub use ageing::{
    AgeingBucket, AgeingReport, AgeingSummary, BillAllocationInput, BillAllocationRecord, BillSide,
    OpenBillRow, PartyAgeingRow, build_ageing_report, fifo_allocate, trade_obligations,
    validate_bill_allocations, whatsapp_reminder_url,
};
pub use auth::{AuditLogEntry, BatchRecord, MisSummary, UserAccount, UserRole};
pub use crates::{
    CrateMovement, CrateMovementStatus, CrateMovementType, CrateOverviewSummary, CrateType,
    NewCrateMovementRequest, PartyCrateBalance, compute_party_crate_balances, summarize_crates,
};
pub use credit_notes::{
    CreditNote, CreditNoteStatus, CreditNoteType, NewCreditNoteRequest, build_credit_note_entries,
};
pub use csv_export::{
    BulkImportKind, BulkImportRow, CsvBuilder, export_ageing_csv, export_crate_balances_csv,
    export_credit_notes_csv, export_day_summary_csv, export_dispatches_csv, export_fruit_stock_csv,
    export_mis_batches_csv, export_party_statement_csv, export_trades_csv,
    export_trial_balance_csv, export_vouchers_csv, parse_bulk_import_csv,
};
pub use dispatch::{
    Dispatch, DispatchStatus, DispatchSummary, NewDispatchRequest, build_dispatch_entries,
    summarize_dispatches,
};
pub use search::{format_code_name, matches_query, rank_match, word_initials};
pub use domain::{
    Account, AccountSubtype, AccountType, BalanceSide, Commodity, CommodityUnit, FinancialYear,
    Firm, Party, PartyType, indian_fy_for_date,
};
pub use financials::{
    AccountBalanceRow, BalanceSheetReport, CashFlowLine, CashFlowStatement, ExpenseBreakdownReport,
    ExpenseBreakdownRow, FinancialReportsBundle, PostedEntryLine, ProfitAndLossReport,
    ScheduleGroup, ScheduleIiiReport, StatementLine, TrialBalanceReport, build_financial_reports,
};
pub use ledger::{
    CreditLimitStatus, PartyBalanceSummary, PartyLedgerRow, PartyStatement, RawPartyEntry,
    TradeLedgerDetail, build_party_statement, credit_limit_whatsapp_url, format_balance_inr,
    format_balance_plain, signed_amount, unsigned_with_side, whatsapp_ledger_url,
};
pub use money::{amount_in_words_inr, format_inr, format_inr_plain, parse_amount};
pub use reports::{
    BatchLotSummary, CommodityDayRow, DayPurchaseSaleSummary, DaySummaryReport, DayTradeRow,
    FruitStockRow, InventoryLot, LastFruitRate, PartyFruitPriceRow, build_batch_lot_summaries,
    build_day_summary, build_fruit_stock, build_inventory_lots, build_last_party_rates,
    build_party_fruit_prices,
};
pub use trade::{
    ChargeMode, ChargeSide, NewTradeRequest, Trade, TradeAccounts, TradeCharge, TradeLine,
    TradeMode, TradeStatus, TradeTotals, build_trade_voucher, compute_trade_totals,
};
pub use voucher::{
    CashbookSummary, DEFAULT_NARRATION_PRESETS, JournalLineRequest, ManualJournalRequest,
    NewVoucherRequest, PaymentMode, Voucher, VoucherEntry, VoucherStatus, VoucherType,
    build_balanced_entries, build_manual_journal_entries,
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
