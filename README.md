# Counts

Native cross-platform wholesale fruit accounting application made by **Kushagra Karira** ([kushagrakarira.com](https://kushagrakarira.com)) for **JJ Fruits** — built in Rust with **egui** (`eframe`) and **PostgreSQL** for multi-PC setups. Runs natively on **GNOME Linux** (Wayland/X11) and **Windows 11**.

> **Setup & Installation:** See **[INSTALL.md](INSTALL.md)** for prebuilt downloads, Preview Mode, PostgreSQL server setup, Raspberry Pi 3B+ automated script ([`scripts/setup-rpi-postgres.sh`](scripts/setup-rpi-postgres.sh)), backups, first-run checklist, building from source, and troubleshooting.

---

## Features & Modules

- **Receipts (`F1`):** View previous receipts across date presets (`Today`, `7 Days`, `This Month`, `This FY`, `All Time`) and add new receipts with party name (or quick **+ Party** for `admin`/`root`), **Bank / Cash** selector, date, narration, notes, reference #, and amount. Includes thermal slip preview, A5 PDF export, and void-with-reason audit trail.
- **Payments (`F2`):** View previous payments & advances across date presets and add new entries with party name (or quick **+ Party** for `admin`/`root`), **Bank / Cash** selector, date, narration, note, reference #, amount, and optional **Payment / Advance** toggle. Includes thermal slip preview, A5 PDF export, and void-with-reason audit trail.
- **Purchase (`F3`):** View previous purchase bills and create either a **Single Purchase** (one vendor, multiple fruits, optional charges), a **Bulk Purchase** (spreadsheet grid for multiple fruits and multiple vendors, auto-grouped by vendor into balanced bills on post), or a **Commission Bill**. Live fruit chips pull from the Fruits catalog (prefilling default rates). Includes thermal slip preview, A4/A5 PDF export, and void.
- **Sale (`F4`):** View previous sale bills and create either a **Single Sale** (one customer, multiple fruits, optional charges), a **Bulk Sale** (spreadsheet grid for multiple fruits and multiple customers, auto-grouped by customer into balanced bills on post), or a **Commission Bill**. Live fruit chips pull from the Fruits catalog (prefilling default rates). Includes thermal slip preview, A4/A5 PDF export, and void.
- **Journal (`F5`):** View previous manual journal vouchers with expandable Dr/Cr line breakdowns and manually enter balanced multi-line journal entries (`Account`, optional `Party`, `Memo`, `Debit`, `Credit`, `Narration`, `Notes`). Posts only when `Total Dr == Total Cr`.
- **Ledger (`F6`):** Unified parties with opening balances (`Dr`/`Cr`), credit-limit alerts, date-range presets (including Indian FY Apr–Mar), **All Entries / Purchase & Sale Only** filter, **Detailed View** toggle (expands items, charges & notes), **Export PDF** (A4/A5), **Print** (system printer or viewer fallback), and **WhatsApp** (saves PDF and opens chat with summary).
- **Crates & Boxes (`F7`):** Track returnable plastic crates, wooden fruit boxes, cartons, and gunny bags per party (opening, issued, returned, lost/damaged), deposit valuation, one-click **Return** prefill, custom crate types, and multi-page A4/A5 PDF outstanding reports.
- **MIS Dashboard (`F8`, `admin` & `root` only):** Full tracking of all batches/lots, crate & box movements, receivables/payables, voided bills, and user/workstation audit trail across date presets (including Indian FY), with multi-page A4/A5 PDF batch export.
- **Staff & Roles (`F9`, `admin` & `root` only):** Role-based access control using Argon2id password hashing and a first-run **Create Root Account** setup (no hardcoded default passwords).
  - `emp`: read-only access (view & print/export PDFs only).
  - `accountant`: read & write access across Receipts, Payments, Purchase, Sale, Journal, Ledger (view/export), and Crates & Boxes.
  - `admin`: read & write + **MIS Dashboard (`F8`)** + **Reports & Day Summary (`F10`)** + **Parties & Fruits (`F11`)** + manage `emp` and `accountant` accounts only.
  - `root`: unrestricted control — manages all staff roles, **database pointer** (host/port/db/switch/disconnect), firm parameters (default commission %, market fee %), workstation settings, and updates.
- **Reports & Day Summary (`F10`, `admin` & `root` only):** All purchases (Direct + Commission Seller) and sales (Direct + Commission Buyer) for the day, commodity-wise breakdown, commission & direct spreads, cash reconciliation, crate totals, 58/80mm thermal **Z-Report**, and multi-page A4/A5 PDF export.
- **Parties & Fruits (`F11`, `admin` & `root` only):** Manage all party categories (**Customer**, **Supplier**, **Transporter**, **Expenses**, plus Farmer/Buyer/Trader/Staff/Bank/Other) and the **Fruits** catalog (default unit, default rate, HSN, GST %, notes, archive/restore). Active fruits power the live quick-pick chips in Purchase & Sale.
- **Auto-Updates:** Checks [GitHub Releases](https://github.com/KushagraKarira/Counts/releases) (`KushagraKarira/Counts`) in the background, verifies `.sha256` checksums, safely replaces the running executable, and prompts to restart. Toggle or trigger manually under **Settings & Updates** (`root` installs updates).
- **UI & Theme:** Bundled **Inter** font family (Regular, Medium, SemiBold, Bold with native `₹` glyph), responsive aligned layouts, and **Auto (Follow OS) / Light / Dark** appearance syncing live with GNOME Linux and Windows 11.
- **Exact Accounting:** All monetary math uses `rust_decimal` and PostgreSQL `NUMERIC(14,2)` with strict balanced double-entry postings (`debit = credit`) and an immutable `audit_log` table.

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
| `F8` | Switch to MIS Dashboard *(`admin` & `root` only)* |
| `F9` | Switch to Staff & Roles *(`admin` & `root` only)* |
| `F10` | Switch to Reports & Day Summary *(`admin` & `root` only)* |
| `F11` | Switch to Parties & Fruits Masters *(`admin` & `root` only)* |

---

## Workspace Layout

```text
Counts/
├── INSTALL.md                        # Full installation, PostgreSQL, RPi & build instructions
├── scripts/
│   └── setup-rpi-postgres.sh         # Automated Raspberry Pi PostgreSQL + backup setup script
├── migrations/
│   ├── 001_initial_schema.sql        # PostgreSQL schema (firms, FY, users, parties, COA, vouchers, trades, audit_log)
│   ├── 002_crates_bardana.sql        # Crate/box types and movement ledger
│   ├── 003_staff_roles_mis.sql       # RBAC role CHECK (emp/accountant/admin/root), last_login_at, MIS index
│   ├── 004_voucher_notes.sql         # Adds vouchers.notes and updates default seeded account/crate names to English
│   └── 005_masters_fruits_parties.sql # Expands party_type (customer/supplier/transporter/expenses) & commodity rate/notes
└── crates/
    ├── counts-core/                  # Exact INR math/formatting, ledger, trade, manual journal, crate, RBAC/MIS & day summary rules
    ├── counts-db/                    # Cross-platform AppConfig (auto-connect), Argon2id auth & sqlx PostgreSQL store
    ├── counts-print/                 # ESC/POS 58/80mm thermal slips & Z-Report + pure-Rust A4/A5 PDF 1.4 generator
    └── counts-app/                   # Native eframe/egui desktop UI + GitHub Releases auto-updater
```

---

## GitHub Actions & Releases

- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)): Runs `cargo test` and `cargo check` on **Ubuntu 24.04 (GNOME/Wayland/X11)** and **Windows 11 (MSVC)** on every push and pull request to `main`.
- **Build & Manual Release** ([`.github/workflows/release.yml`](.github/workflows/release.yml)): Open **Actions → Build & Manual Release → Run workflow** to compile release binaries (`counts-<version>-linux-x86_64.tar.gz` and `counts-<version>-windows-x86_64.zip` with `.sha256` checksums) and create a GitHub Release (`publish_release` defaults to **checked**).
  - Uncheck `publish_release` to download executables as workflow artifacts only.
  - Uncheck `draft` (and `prerelease`) to publish the release live — existing installs then pick it up automatically via the in-app updater.
- **Dependabot** ([`.github/dependabot.yml`](.github/dependabot.yml)): Opens weekly PRs (Monday 06:00 IST) for Cargo dependencies (grouping `egui`/`eframe`/`egui_extras` together) and GitHub Actions updates. `Cargo.lock` is tracked for reproducible builds.

## License

GNU General Public License v3.0 — see [LICENSE](LICENSE).
