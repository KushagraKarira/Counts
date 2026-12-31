# Counts

Native cross-platform mandi wholesale accounting application made by **Kushagra Karira** ([kushagrakarira.com](https://kushagrakarira.com)) for **JJ Fruits** — built in Rust with **egui** (`eframe`) and **PostgreSQL** for multi-PC setups. Runs natively on **GNOME Linux** (Wayland/X11) and **Windows 11**.

## Features & Modules

- **Receipts (`F1`):** View previous receipts across date presets (`Today`, `7 Days`, `This Month`, `This FY`, `All Time`) and add new receipts with party name (or quick **+ Party**), **Bank / Cash** selector, date, narration, notes, reference #, and amount. Includes thermal slip preview, A5 PDF export, and void-with-reason audit trail.
- **Payments (`F2`):** View previous payments & advances across date presets and add new entries with party name (or quick **+ Party**), **Bank / Cash** selector, date, narration, note, reference #, amount, and optional **Payment / Advance** toggle. Includes thermal slip preview, A5 PDF export, and void-with-reason audit trail.
- **Purchase (`F3`):** View previous purchase bills and create either a **Single Purchase** (one vendor, multiple fruits, optional charges), a **Bulk Purchase** (spreadsheet grid for multiple fruits and multiple vendors, auto-grouped by vendor into balanced bills on post), or a **Commission Bill**. Includes thermal slip preview, A4/A5 PDF export, and void.
- **Sale (`F4`):** View previous sale bills and create either a **Single Sale** (one customer, multiple fruits, optional charges), a **Bulk Sale** (spreadsheet grid for multiple fruits and multiple customers, auto-grouped by customer into balanced bills on post), or a **Commission Bill**. Includes thermal slip preview, A4/A5 PDF export, and void.
- **Journal (`F5`):** View previous manual journal vouchers with expandable Dr/Cr line breakdowns and manually enter balanced multi-line journal entries (`Account`, optional `Party`, `Memo`, `Debit`, `Credit`, `Narration`, `Notes`). Posts only when `Total Dr == Total Cr`.
- **Ledger (`F6`):** Unified farmers, buyers, vendors, traders, staff, and bank accounts with opening balances (`Dr`/`Cr`), credit-limit alerts, date-range presets (including Indian FY Apr–Mar), **All Entries / Purchase & Sale Only** filter, **Detailed View** toggle (expands items, charges & notes), **Export PDF** (A4/A5), **Print** (system printer or viewer fallback), and **WhatsApp** (saves PDF and opens chat with summary).
- **Crates & Boxes (`F7`):** Track returnable plastic crates, wooden fruit boxes, cartons, and gunny bags per party (opening, issued, returned, lost/damaged), deposit valuation, one-click **Return** prefill, custom crate types, and multi-page A4/A5 PDF outstanding reports.
- **MIS Dashboard (`F8`, `admin` & `root` only):** Full tracking of all batches/lots, crate & box movements, receivables/payables, voided bills, and user/workstation audit trail across date presets (including Indian FY), with multi-page A4/A5 PDF batch export.
- **Staff & Roles (`F9`, `admin` & `root` only):** Role-based access control using Argon2id password hashing and a first-run **Create Root Account** setup (no hardcoded default passwords).
  - `emp`: read-only access (view & print/export PDFs only).
  - `accountant`: read & write access across Receipts, Payments, Purchase, Sale, Journal, Ledger, and Crates & Boxes.
  - `admin`: read & write + **MIS Dashboard (`F8`)** + **Reports & Day Summary (`F10`)** + manage `emp` and `accountant` accounts only.
  - `root`: unrestricted control — manages all staff roles, **database pointer** (host/port/db/switch/disconnect), firm parameters (default commission %, market fee %), workstation settings, and updates.
- **Reports & Day Summary (`F10`, `admin` & `root` only):** All purchases (Direct + Commission Seller) and sales (Direct + Commission Buyer) for the day, commodity-wise breakdown, commission & direct spreads, cash reconciliation, crate totals, 58/80mm thermal **Z-Report**, and multi-page A4/A5 PDF export.
- **Parties & Fruits (`F11`, `admin` & `root` only):** Manage all party categories (**Customer**, **Supplier**, **Transporter**, **Expenses**, plus Farmer/Buyer/Trader/Staff/Bank/Other) and the **Fruits** catalog (default unit, default rate, HSN, GST %, notes, archive/restore). Active fruits power the live quick-pick chips in Purchase & Sale.
- **Auto-Updates:** Checks [GitHub Releases](https://github.com/KushagraKarira/Counts/releases) (`KushagraKarira/Counts`) in the background, verifies `.sha256` checksums, safely replaces the running executable, and prompts to restart. Toggle or trigger manually under **Settings & Updates** (`root` installs updates).
- **UI & Theme:** Bundled **Inter** font family (Regular, Medium, SemiBold, Bold with native `₹` glyph), responsive aligned layouts, and **Auto (Follow OS) / Light / Dark** appearance syncing live with GNOME Linux and Windows 11.
- **Exact Accounting:** All monetary math uses `rust_decimal` and PostgreSQL `NUMERIC(14,2)` with strict balanced double-entry postings (`debit = credit`) and an immutable `audit_log` table.

### Workspace Layout

```text
Counts/
├── migrations/
│   ├── 001_initial_schema.sql      # PostgreSQL schema (firms, FY, users, parties, COA, vouchers, trades, audit_log)
│   ├── 002_crates_bardana.sql      # Crate/box types and movement ledger
│   ├── 003_staff_roles_mis.sql     # RBAC role CHECK (emp/accountant/admin/root), last_login_at, MIS index
│   ├── 004_voucher_notes.sql       # Adds vouchers.notes and updates default seeded account/crate names to English
│   └── 005_masters_fruits_parties.sql # Expands party_type (customer/supplier/transporter/expenses) & commodity rate/notes
└── crates/
    ├── counts-core/             # Exact INR math/formatting, ledger, trade, manual journal, crate, RBAC/MIS & day summary rules
    ├── counts-db/               # Cross-platform AppConfig, Argon2id auth, sqlx PostgreSQL & Preview stores
    ├── counts-print/            # ESC/POS 58/80mm thermal slips & Z-Report + pure-Rust A4/A5 PDF 1.4 generator
    └── counts-app/              # Native eframe/egui desktop UI + GitHub Releases auto-updater
```

---

## Setup Instructions

### Option A: Install Prebuilt Executables (Recommended for Shop Counters)

Download the latest archive from **[GitHub Releases](https://github.com/KushagraKarira/Counts/releases)** (or from **Actions → Build & Manual Release** artifacts if no release is published yet).

#### GNOME Linux (`x86_64`)

1. Extract the archive into a user-writable folder so the built-in auto-updater can replace the binary without `sudo`:
   ```bash
   mkdir -p ~/.local/share/counts
   tar -xzf counts-v*-linux-x86_64.tar.gz -C ~/.local/share/counts --strip-components=1
   chmod +x ~/.local/share/counts/counts
   ```
2. Verify checksum (optional):
   ```bash
   sha256sum -c counts-v*-linux-x86_64.tar.gz.sha256
   ```
3. Run Counts:
   ```bash
   ~/.local/share/counts/counts
   ```

*(Optional GNOME launcher)* Create `~/.local/share/applications/counts.desktop`:
```ini
[Desktop Entry]
Name=Counts
Comment=JJ Fruits Wholesale Accounting
Exec=/home/YOUR_USER/.local/share/counts/counts
Terminal=false
Type=Application
Categories=Office;Finance;
```
Replace `YOUR_USER` with your Linux username (`echo $USER`).

#### Windows 11 (`x86_64`)

1. Right-click `counts-v*-windows-x86_64.zip` → **Extract All…** to a user-writable folder such as `C:\Users\<YourName>\Apps\Counts\` *(avoid `C:\Program Files\` so auto-updates do not require Administrator rights)*.
2. Double-click **`counts.exe`** to launch.
   - If Windows SmartScreen warns about an unsigned app, click **More info → Run anyway**.
3. Optional: right-click `counts.exe` → **Show more options → Send to → Desktop (create shortcut)**.

---

### Option B: Try Preview Mode (No Database Needed)

Launch Counts and click **Open Preview Mode** on the startup screen. It loads sample **JJ Fruits** data in memory (Receipts, Payments, Ledger balances with a credit-limit alert, a Commission Bill, and a direct sale) so you can test the UI, thermal slip previews, PDF exports, printing, and WhatsApp sharing immediately. **Changes in Preview Mode are not saved.**

---

### PostgreSQL Setup (Live Multi-PC Mode)

Install **PostgreSQL 14 or newer** on the main counter PC (or a local office server).

#### 1. Install PostgreSQL

- **Ubuntu / Debian (GNOME Linux):**
  ```bash
  sudo apt-get update && sudo apt-get install -y postgresql postgresql-client
  sudo systemctl enable --now postgresql
  ```
- **Windows 11:**
  Download and run the PostgreSQL installer from https://www.postgresql.org/download/windows/ (keep default port `5432` and note the `postgres` superuser password you set).

#### 2. Create Database, User & Extension

Run inside `psql` as the `postgres` superuser (`sudo -u postgres psql` on Linux, or **SQL Shell (psql)** on Windows):

```sql
CREATE DATABASE counts_mandi;
CREATE USER counts_user WITH PASSWORD 'change_me_strong_password';
GRANT ALL PRIVILEGES ON DATABASE counts_mandi TO counts_user;

\c counts_mandi
-- PostgreSQL 15+ requires explicit schema permissions
GRANT ALL ON SCHEMA public TO counts_user;
-- Required by migrations/001_initial_schema.sql (pre-create as superuser)
CREATE EXTENSION IF NOT EXISTS pgcrypto;
```

Tables, indexes, the default **JJ Fruits** firm profile, and the double-entry chart of accounts are created **automatically** the first time Counts connects.

#### 3. Enable LAN Access (for Multiple Counter PCs)

On the **server PC** only (skip if running everything on a single PC):

1. Edit `postgresql.conf`:
   - Linux: `/etc/postgresql/<version>/main/postgresql.conf`
   - Windows: `C:\Program Files\PostgreSQL\<version>\data\postgresql.conf`
   - Set:
     ```ini
     listen_addresses = '*'
     ```
2. Edit `pg_hba.conf` in the same directory and allow your local shop network (adjust subnet to match your router, e.g. `192.168.1.0/24`):
   ```conf
   host    counts_mandi    counts_user    192.168.1.0/24    scram-sha-256
   ```
3. Restart PostgreSQL:
   - Linux: `sudo systemctl restart postgresql`
   - Windows: **Services** app → restart `postgresql-x64-<version>`
4. Open TCP port **`5432`** for your local LAN only:
   - Linux (UFW): `sudo ufw allow from 192.168.1.0/24 to any port 5432 proto tcp`
   - Windows: **Windows Defender Firewall → Advanced Settings → Inbound Rules → New Rule** → Port `5432` TCP → Allow on **Private** network.
5. Find the server PC's LAN IP (`hostname -I` on Linux, `ipconfig` on Windows) and enter it as **Host / Server IP** on every counter PC.

#### 4. Connect Counts

On each counter PC:
1. Launch Counts and fill in:
   - **Host / Server IP:** `127.0.0.1` (same PC) or the server PC's LAN IP (e.g. `192.168.1.10`)
   - **Port:** `5432`
   - **Database:** `counts_mandi`
   - **Username:** `counts_user`
   - **Password:** the password you created above *(never saved to disk)*
   - **Station / Counter:** a unique label like `counter-1`, `cash-desk`, or `auction-yard` (recorded in `audit_log`)
2. Click **Connect to PostgreSQL**.

*(Optional environment variable)* Set `COUNTS_DATABASE_URL` instead of typing credentials at launch:
```bash
export COUNTS_DATABASE_URL="postgres://counts_user:YOUR_PASSWORD@192.168.1.10:5432/counts_mandi?sslmode=prefer"
```
Non-secret workstation settings (host, port, database, username, station label, theme, thermal paper width, auto-update toggle) are saved to your OS config folder when you connect or save in **Settings & Updates**.

#### 5. Backups & Restore

Take regular daily backups from the PostgreSQL server PC:
```bash
# Backup
pg_dump -U counts_user -h 127.0.0.1 -Fc counts_mandi > counts_backup_$(date +%F).dump

# Restore into a fresh database
pg_restore -U counts_user -h 127.0.0.1 -d counts_mandi --clean --if-exists counts_backup_YYYY-MM-DD.dump
```

---

### First-Run Checklist (JJ Fruits)

1. When connecting to a fresh PostgreSQL database with no users, create your **`root`** account on the **First-Run Setup** screen *(no default password is used; passwords are stored as Argon2id hashes)*.
   - In **Preview Mode**, use the **Quick Role Switcher (`PREVIEW ONLY`)** to test `root`, `admin`, `accountant`, and `emp`.
2. Open **Settings & Updates** *(as `root`)*:
   - Fill in **Firm & Default Parameters** (address, city, phone, license no., GSTIN, default commission %, default market fee %) and click **Save Firm Profile**.
   - Set **Counter / PC Label**, **Thermal Paper** (`58 mm` or `80 mm`), **Appearance** (`Auto`, `Light`, or `Dark`), and **Auto-check on startup**, then click **Save Workstation Settings**.
3. Open **Staff & Roles (`F9`)** to create accounts for your team (`emp`, `accountant`, `admin`, or additional `root` users).
4. Open **Ledger (`F6`) → + New Party**:
   - Add regular farmers, buyers, vendors, traders, and staff with their opening `Dr`/`Cr` balances and optional credit limits.
5. Start recording daily **Receipts (`F1`)**, **Payments (`F2`)**, **Purchase (`F3`)**, **Sale (`F4`)**, and **Journal (`F5`)** entries.
6. For thermal slips, click **Slip → Save ESC/POS (`.bin`)** to save raw printer bytes (or export **A4/A5 PDF**).

---

## Building from Source (Developers)

### Prerequisites

- **Rust 1.95+** via [rustup](https://rustup.rs/)
- **GNOME Linux (Ubuntu/Debian):**
  ```bash
  sudo apt-get update && sudo apt-get install -y \
      pkg-config libxkbcommon-dev libwayland-dev libxcb-render0-dev \
      libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev libfontconfig1-dev libssl-dev
  ```
- **Windows 11:** No extra GUI libraries needed (uses Win32/OpenGL/SChannel). Install the **Desktop development with C++ (MSVC)** workload via Visual Studio Build Tools.

### Test & Build

```bash
cargo test --workspace
cargo run --release --bin counts
```

Release binaries are written to `target/release/counts` (Linux) and `target/release/counts.exe` (Windows 11).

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

## GitHub Actions & Releases

- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)): Runs `cargo test` and `cargo check` on **Ubuntu 24.04 (GNOME/Wayland/X11)** and **Windows 11 (MSVC)** on every push and pull request to `main`.
- **Build & Manual Release** ([`.github/workflows/release.yml`](.github/workflows/release.yml)): Open **Actions → Build & Manual Release → Run workflow** to compile release binaries (`counts-<version>-linux-x86_64.tar.gz` and `counts-<version>-windows-x86_64.zip` with `.sha256` checksums) and create a GitHub Release (`publish_release` defaults to **checked**).
  - Uncheck `publish_release` to download executables as workflow artifacts only.
  - Uncheck `draft` (and `prerelease`) to publish the release live — existing installs then pick it up automatically via the in-app updater.
- **Dependabot** ([`.github/dependabot.yml`](.github/dependabot.yml)): Opens weekly PRs (Monday 06:00 IST) for Cargo dependencies (grouping `egui`/`eframe`/`egui_extras` together) and GitHub Actions updates. `Cargo.lock` is tracked for reproducible builds.

---

## Troubleshooting

- **`permission denied for schema public` or `permission denied to create extension "pgcrypto"`:** Re-run the `GRANT ALL ON SCHEMA public TO counts_user;` and `CREATE EXTENSION IF NOT EXISTS pgcrypto;` SQL statements as the `postgres` superuser (see step 2 above).
- **Counter PC cannot reach server PC:** Confirm PostgreSQL is listening on `*` (`listen_addresses = '*'`), `pg_hba.conf` allows your LAN subnet, firewall port `5432/tcp` is open on the server, and both PCs are on the same network.
- **Auto-updater says "No write permission":** Move the Counts folder into a user-writable directory (`~/.local/share/counts` on Linux or `C:\Users\<Name>\Apps\Counts` on Windows) or download the latest release manually.
- **Auto-updater says "No published GitHub releases yet":** The updater checks the latest *published* (non-draft, non-prerelease) release at `https://github.com/KushagraKarira/Counts/releases/latest`.

## License

GNU General Public License v3.0 — see [LICENSE](LICENSE).
