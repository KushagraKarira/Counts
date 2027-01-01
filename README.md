# Counts

Native cross-platform wholesale fruit accounting application made by **Kushagra Karira** ([kushagrakarira.com](https://kushagrakarira.com)) for **JJ Fruits** — built in Rust with **egui** (`eframe`) and **PostgreSQL** for multi-PC setups. Runs natively on **GNOME Linux** (Wayland/X11) and **Windows 11**.

> **Setup & Installation:** See **[INSTALL/INSTALL.md](INSTALL/INSTALL.md)** for prebuilt downloads, turnkey **Windows Server / Windows 11** setup ([`INSTALL/setup-windows-postgres.ps1`](INSTALL/setup-windows-postgres.ps1)), turnkey **Linux PostgreSQL server** setup ([`INSTALL/setup-linux-postgres.sh`](INSTALL/setup-linux-postgres.sh)), backups, first-run checklist, building from source, and troubleshooting.

---

## Features & Modules

- **Receipts (`F1`):** View previous receipts across date presets (`Today`, `7 Days`, `This Month`, `This FY`, `All Time`) and add new receipts with searchable party picker (or quick **+ Party** for `admin`), **Bank / Cash** selector, date, narration, notes, reference #, amount, and optional **bill-wise allocation** (`Auto-Fill Oldest First`, per-bill `Full`, live allocated / on-account readout). Includes thermal slip printing, A5 PDF export, CSV export, and void-with-reason audit trail.
- **Payments (`F2`):** View previous payments & advances across date presets and add new entries with searchable party picker (or quick **+ Party** for `admin`), **Bank / Cash** selector, date, narration, note, reference #, amount, optional **Payment / Advance** toggle, and optional **bill-wise allocation**. Includes thermal slip printing, A5 PDF export, CSV export, and void-with-reason audit trail.
- **Purchase (`F3`):** View previous purchase bills and create a **Single Purchase** (one vendor, multiple fruits, optional charges), **Bulk Purchase** (spreadsheet grid for multiple fruits and vendors, auto-grouped into balanced bills), or **Commission Bill**. Searchable fruit pickers & live fruit chips pull from the Fruits catalog (prefilling default rates). Includes thermal slip printing, A4/A5 PDF export, CSV export, and void.
- **Sale (`F4`):** View previous sale bills and create a **Single Sale** (one customer, multiple fruits, optional charges), **Bulk Sale** (spreadsheet grid for multiple fruits and customers, auto-grouped into balanced bills), or **Commission Bill**. Searchable fruit pickers & live fruit chips pull from the Fruits catalog (prefilling default rates). Includes thermal slip printing, A4/A5 PDF export, CSV export, and void.
- **Credit & Debit Notes:** Sale returns, purchase returns, and rate-difference adjustments with balanced double-entry reversal, bill allocation sync, PDF export, and CSV export.
- **Journal (`F5`):** View previous manual journal vouchers with expandable Dr/Cr line breakdowns and enter balanced multi-line journal entries (`Account`, optional `Party`, `Memo`, `Debit`, `Credit`, `Narration`, `Notes`). Posts only when `Total Dr == Total Cr`.
- **Ledger (`F6`):** Unified parties with opening balances (`Dr`/`Cr`), credit-limit alerts, date-range presets (including Indian FY Apr–Mar), **All Entries / Purchase & Sale Only** filter, **Detailed View** toggle (expands items, charges & notes), **Export PDF** (A4/A5), **CSV Export**, **Print** (system printer or viewer fallback), and **WhatsApp** (saves PDF and opens chat with summary).
- **Ageing & Bills (`F12`):** Bill-wise open obligations and overdue ageing (`0–7d`, `8–15d`, `16–30d`, `31–60d`, `60+d`) across **Receivables**, **Payables**, and **All Open Bills**. One-click **Receive / Pay / Settle** prefills Receipts/Payments with bill allocation, **WhatsApp** reminder opens a ready-to-send overdue summary, and **A4/A5 PDF + CSV export**.
- **Crates & Boxes (`F7`):** Track returnable plastic crates, wooden fruit boxes, cartons, and gunny bags per party (opening, issued, returned, lost/damaged), deposit valuation, one-click **Return** prefill, custom crate types, and multi-page A4/A5 PDF + CSV outstanding reports.
- **Transporter / Vehicle Dispatch:** LR / bilty tracking, vehicle numbers, freight & loading charges, cash/bank/UPI advances, linked sale/purchase bills, delivery status transitions, gate-pass thermal slips, A4/A5 PDF, and CSV export.
- **MIS Dashboard (`F8`, `admin` only):** Full tracking of all batches/lots, crate & box movements, receivables/payables, voided bills, and user/workstation audit trail across date presets (including Indian FY), with multi-page A4/A5 PDF batch export.
- **Staff & Roles (`F9`, `admin` only):** Role-based access control with optional login passwords (blank password supported; set passwords stored as Argon2id hashes):
  - `emp`: read-only access (view & print/export PDFs only).
  - `accountant`: read & write access across Receipts, Payments, Purchase, Sale, Credit Notes, Journal, Ageing settlements, Crates & Boxes, and Dispatch.
  - `admin`: read & write + **MIS Dashboard (`F8`)** + **Reports & Financials (`F10`)** + **Parties & Fruits (`F11`)** + Staff management.
- **Reports & Financials (`F10`, `admin` only):**
  - **Day Summary:** All purchases and sales for the day, commodity-wise breakdown, commission & direct spreads, cash reconciliation, crate totals, 58/80mm thermal **Z-Report**, and A4/A5 PDF export.
  - **Profit & Loss:** Income, Direct Purchases, Gross Profit, Operating Expenses, and Net Profit / Loss with A4/A5 PDF export.
  - **Balance Sheet:** Assets vs Liabilities + Equity + Retained Profit with balance check, opening reconciliation check, and A4/A5 PDF export.
  - **Trial Balance:** Opening, Period, and Closing Dr/Cr per account with balanced check and A4/A5 PDF export.
  - **Expense Breakdown:** Grouped by Expense Account and by Expense / Transporter Party with share bars and A4/A5 PDF export.
- **Parties & Fruits (`F11`, `admin` only):** Manage all party categories (**Customer**, **Supplier**, **Transporter**, **Expenses**, plus Farmer/Buyer/Trader/Staff/Bank/Other) and the **Fruits** catalog (default unit, default rate, short codes, HSN, GST %, notes, archive/restore).
- **Direct Thermal Printing & Multi-PC Live Sync:** Async ESC/POS printing (58mm/80mm, **Seznik DEV** ready via system queue, device path, or raw TCP) with direct Win32 `winspool.Drv` spooler on Windows, plus PostgreSQL `LISTEN/NOTIFY` selective live auto-refresh across counter PCs.
- **Nightly Auto-Updates:** Checks [GitHub Releases](https://github.com/KushagraKarira/Counts/releases) (`KushagraKarira/Counts`) in the background, auto-downloads updates by default, verifies `.sha256` checksums, safely replaces the running executable, and prompts to **Restart Now**. Toggle under **Settings & Updates**.
- **UI & Theme:** Bundled **Inter** font family (with native `₹` glyph), Rupee note logo & taskbar icon, left-aligned high-contrast sidebar with right-aligned shortcut hints, and **Auto (Follow OS) / Light / Dark** theme syncing with GNOME Linux and Windows 11.
- **Exact Accounting:** All monetary math uses `rust_decimal` and PostgreSQL `NUMERIC(14,2)` with strict balanced double-entry postings (`debit = credit`), advisory-locked sequential numbering, cross-table void guards, and an immutable `audit_log` table.

---

## Keyboard Shortcuts

| Key | Action |
| --- | --- |
| `F1` | Switch to Receipts |
| `F2` | Switch to Payments |
| `F3` | Switch to Purchase (Single / Bulk / Commission Bill) |
| `F4` | Switch to Sale (Single / Bulk / Commission Bill) |
| `F5` | Switch to Journal (Manual Dr/Cr) |
| `F6` | Switch to Ledger (Filter, Detail, PDF, Print, WhatsApp) |
| `F7` | Switch to Crates & Boxes |
| `F8` | Switch to MIS Dashboard *(`admin` only)* |
| `F9` | Switch to Staff & Roles *(`admin` only)* |
| `F10` | Switch to Reports & Financials *(`admin` only)* |
| `F11` | Switch to Parties & Fruits Masters *(`admin` only)* |
| `F12` | Switch to Ageing & Open Bills |

---

## Workspace Layout

```text
Counts/
├── INSTALL/
│   ├── INSTALL.md                         # Full installation, PostgreSQL, Windows/Linux & build instructions
│   ├── setup-linux-postgres.sh            # Turnkey Linux PostgreSQL + backup setup script
│   └── setup-windows-postgres.ps1         # Turnkey Windows Server / Win 11 PostgreSQL + backup + app setup
├── migrations/
│   ├── 001_initial_schema.sql             # Core schema (firms, FY, users, parties, COA, vouchers, trades, audit_log)
│   ├── 002_crates_bardana.sql             # Crate/box types and movement ledger
│   ├── 003_staff_roles_mis.sql            # RBAC role CHECK, last_login_at, MIS index
│   ├── 004_voucher_notes.sql              # Adds vouchers.notes and English default account/crate names
│   ├── 005_masters_fruits_parties.sql     # Expands party_type & commodity rate/notes
│   ├── 006_bill_allocations.sql           # Bill-wise payment/receipt allocations for overdue ageing
│   ├── 007_short_codes_credit_notes_notify.sql # Short codes, credit/debit notes & LISTEN/NOTIFY triggers
│   └── 008_dispatches.sql                 # Vehicle dispatches, freight account & live notify trigger
└── crates/
    ├── counts-core/                       # Exact INR math, ledger, trade, journal, ageing, financials, CSV & RBAC
    ├── counts-db/                         # Cross-platform AppConfig (auto-connect), auth & sqlx PostgreSQL store
    ├── counts-print/                      # ESC/POS 58/80mm thermal slips, Win32/CUPS spooler & pure-Rust PDF generator
    └── counts-app/                        # Native eframe/egui desktop UI + background auto-updater
```

---

## GitHub Actions & Releases

- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)): Runs `cargo test` and `cargo check` on **Ubuntu 24.04 (GNOME/Wayland/X11)** and **Windows 11 (MSVC)** on every push and pull request to `main`.
- **Nightly & Manual Release** ([`.github/workflows/release.yml`](.github/workflows/release.yml)): Runs daily at **`00:00 UTC`** (and supports manual **Run workflow**). If code changed in `crates/`, `migrations/`, `Cargo.toml`, or `Cargo.lock` since the last release, it compiles Linux & Windows archives with `.sha256` checksums stamped with the UTC date version (`vYYYY.MM.DD`) and publishes live so installed apps auto-download the update.
- **Dependabot** ([`.github/dependabot.yml`](.github/dependabot.yml)): Opens weekly PRs (Monday 06:00 IST) for Cargo dependencies (grouping `egui`/`eframe`/`egui_extras` together) and GitHub Actions updates. `Cargo.lock` is tracked for reproducible builds.

## License

GNU General Public License v3.0 — see [LICENSE](LICENSE).
