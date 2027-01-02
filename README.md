# Counts

Native desktop accounting app for **mandi wholesale & commission agents**, built in Rust (`eframe`/`egui` + **PostgreSQL**) for **Linux (`x86_64` / `arm64`)**, **Windows 11 (`x86_64`)**, and **macOS (`arm64` / `x86_64`)**.

## Setup & Documentation

- **User Guide (How to Use Counts):** **[USER_GUIDE.md](USER_GUIDE.md)**
- **Installation & Database Setup:** **[INSTALL/INSTALL.md](INSTALL/INSTALL.md)**
  - **Windows Server / Windows 11:** [`INSTALL/setup-windows-postgres.ps1`](INSTALL/setup-windows-postgres.ps1) (Uninstall: [`INSTALL/uninstall-windows.ps1`](INSTALL/uninstall-windows.ps1))
  - **Linux (Ubuntu / Debian):** [`INSTALL/setup-linux-postgres.sh`](INSTALL/setup-linux-postgres.sh) (Uninstall: [`INSTALL/uninstall-linux.sh`](INSTALL/uninstall-linux.sh))
  - **Bulk Import CSV Template:** [`templates/counts_bulk_import_template.csv`](templates/counts_bulk_import_template.csv)

## What's Inside

- **Cashbook & Billing:** Receipts (`F1`), Payments (`F2`), Single/Bulk Purchase (`F3`), Single/Bulk Sale (`F4`), Credit & Debit Notes, and Manual Journal & Bank Reconciliation (`F5`).
- **Ledger & Ageing:** Party statements (`F6`), bill-wise allocations, overdue ageing & credit-limit reminders (`F12`), PDF export, CSV export, and WhatsApp queue.
- **Operations:** Returnable Crates & Boxes (`F7`), Cold Store & Godown lots, Transporter / Vehicle Dispatch, and MIS Batch Tracking (`F8`, `admin`).
- **Reports & Financials (`F10`):** Day Summary, Profit & Loss, Balance Sheet, Schedule III Grouping, Cash Flow Statement (AS-3), Trial Balance, and Expense Breakdown.
- **Admin & Multi-Branch:** Multi-firm switcher, Staff & Roles (`F9`), Parties & Fruits with bulk CSV import (`F11`), `1 April` FY closing, and hourly auto-backup.
- **Multi-PC & Printing:** Live PostgreSQL `LISTEN/NOTIFY` auto-refresh across counter PCs, async ESC/POS thermal printing (58/80mm, Win32/CUPS/TCP), and nightly GitHub Releases auto-updates.
- **Exact Math:** `rust_decimal` + `NUMERIC(14,2)` double-entry ledger with advisory-locked numbering and an `audit_log`.

## System Requirements

### Minimum Requirements

| Component | Counter / Client PC | PostgreSQL Server (or Single-PC Setup) |
|---|---|---|
| **OS** | Windows 10/11 (64-bit), Ubuntu 22.04+ / Debian 12+ (`x86_64` or `arm64`), or macOS 13+ (`arm64` / `x86_64`) | Windows 10/11 / Server 2019+, Ubuntu 22.04+ / Debian 12+, or macOS 13+ |
| **CPU** | Dual-core 64-bit processor | Dual-core 64-bit processor |
| **RAM** | 2 GB | 4 GB |
| **Storage** | 200 MB free disk space | 10 GB free disk space (for database + hourly backups) |
| **Display** | 1280 × 720 with OpenGL 2.1+ / GPU driver | Headless or 1280 × 720 |
| **Database** | Network access to PostgreSQL 15+ (`TCP 5432`) | PostgreSQL 15 or 16 |

### Recommended Configuration

- **Counter / Client PC:** Quad-core CPU, **4–8 GB RAM**, SSD, **1920 × 1080** display (or 1366 × 768+ at 100% scale).
- **Database Server:** Dedicated PC or mini-server with **8 GB+ RAM**, **NVMe/SSD storage**, **PostgreSQL 16**, and **wired Gigabit Ethernet** on the mandi LAN.
- **Printers:**
  - **Thermal Slips:** 58mm or 80mm ESC/POS thermal printer (USB, Bluetooth, or LAN `IP:9100`).
  - **Bills & Statements (A4 / Half-A4):** Any system PDF printer. On Windows 11, installing [SumatraPDF](https://www.sumatrapdfreader.org/) enables one-click direct PDF printing without opening a browser tab.
- **Backups:** Keep **Hourly auto-backup** enabled in **Settings** pointing to a separate drive or synced folder.

## Build from Source

```bash
cargo test --workspace
cargo run --release --bin counts
```

## License

[GPL-3.0](LICENSE) — Made by [Kushagra Karira](https://kushagrakarira.com).
