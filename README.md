# Counts

Native desktop accounting app for **mandi wholesale & commission agents**, built in Rust (`eframe`/`egui` + **PostgreSQL**) for **GNOME Linux** and **Windows 11**.

## Setup & Documentation

- **User Guide (How to Use Counts):** **[USER_GUIDE.md](USER_GUIDE.md)**
- **Installation & Database Setup:** **[INSTALL/INSTALL.md](INSTALL/INSTALL.md)**
  - **Windows Server / Windows 11:** [`INSTALL/setup-windows-postgres.ps1`](INSTALL/setup-windows-postgres.ps1)
  - **Linux (Ubuntu / Debian):** [`INSTALL/setup-linux-postgres.sh`](INSTALL/setup-linux-postgres.sh)
  - **Bulk Import CSV Template:** [`templates/counts_bulk_import_template.csv`](templates/counts_bulk_import_template.csv)

## What's Inside

- **Cashbook & Billing:** Receipts (`F1`), Payments (`F2`), Single/Bulk Purchase (`F3`), Single/Bulk Sale (`F4`), Credit & Debit Notes, and Manual Journal (`F5`).
- **Ledger & Ageing:** Party statements (`F6`), bill-wise allocations & overdue ageing (`F12`), PDF export, CSV export, and WhatsApp summaries.
- **Operations:** Returnable Crates & Boxes (`F7`), Transporter / Vehicle Dispatch, and MIS Batch Tracking (`F8`, `admin`).
- **Reports & Admin:** Day Summary, P&L, Balance Sheet, Trial Balance, Expense Breakdown (`F10`), Staff & Roles (`F9`), and Parties & Fruits (`F11`).
- **Multi-PC & Printing:** Live PostgreSQL `LISTEN/NOTIFY` auto-refresh across counter PCs, async ESC/POS thermal printing (58/80mm, Seznik DEV ready, direct Win32/CUPS spooler), and nightly GitHub Releases auto-updates.
- **Exact Math:** `rust_decimal` + `NUMERIC(14,2)` double-entry ledger with advisory-locked numbering and an `audit_log`.

## Build from Source

```bash
cargo test --workspace
cargo run --release --bin counts
```

## License

[GPL-3.0](LICENSE) — Made by [Kushagra Karira](https://kushagrakarira.com).
