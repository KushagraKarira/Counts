pub mod pdf;
pub mod printer;
pub mod thermal;

pub use pdf::{
    FinancialPdfKind, PageSize, render_ageing_pdf, render_crate_balance_pdf,
    render_credit_note_pdf, render_day_summary_pdf, render_daybook_pdf, render_dispatch_pdf,
    render_financial_report_pdf, render_mis_batches_pdf, render_party_statement_pdf,
    render_trade_pdf, render_voucher_pdf,
};
pub use printer::{
    ThermalTransport, discover_thermal_printers, prepare_escpos_payload, send_escpos_raw,
};
pub use thermal::{
    ThermalWidth, render_day_summary_escpos, render_day_summary_text, render_dispatch_escpos,
    render_dispatch_text, render_test_slip_escpos, render_trade_escpos, render_trade_text,
    render_voucher_escpos, render_voucher_text,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PrintError {
    #[error("Failed to write output file: {0}")]
    Io(#[from] std::io::Error),
}
