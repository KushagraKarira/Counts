# Counts

Native cross-platform mandi wholesale accounting application made by **Kushagra Karira** ([kushagrakarira.com](https://kushagrakarira.com)) for **JJ Fruits** — built in Rust with **egui** (`eframe`) and **PostgreSQL** for multi-PC setups. Runs natively on **GNOME Linux** (Wayland/X11) and **Windows 11**.

## Decisions & Architecture

- **Auto-Updates:** Checks [GitHub Releases](https://github.com/KushagraKarira/Counts/releases) (`KushagraKarira/Counts`) in the background, verifies `.sha256` checksums, safely replaces the running executable, and prompts to restart. Toggle or trigger manually under **Settings & Updates**.

- **Business Model:** Supports both **Commission Agency (Arhtiya / Patti)** and **Direct Wholesale Trading**.
- **Database:** Multi-PC **PostgreSQL 14+** with strict double-entry voucher postings (`NUMERIC(14,2)` exact amounts via `rust_decimal`, never floats) and immutable audit logging.
- **Printing:** Built-in **ESC/POS thermal receipts** (`58mm` / `80mm`) and **A4/A5 PDF** receipts & daybook statements.
- **First MVP Module:** **Cashbook / Daybook** (receipts, payments, advances/udhaar, contra, quick party add, void-with-reason, live Indian Rupee `₹` grouping, thermal preview, and PDF export).

### Workspace Layout

```text
Counts/
├── migrations/
│   └── 001_initial_schema.sql   # PostgreSQL schema (firms, FY, users, parties, COA, vouchers, trades, audit_log)
└── crates/
    ├── counts-core/             # Exact INR math/formatting, Indian amount-in-words, domain & double-entry rules
    ├── counts-db/               # Cross-platform AppConfig, sqlx PostgreSQL store, Preview Mode in-memory store
    ├── counts-print/            # ESC/POS 58/80mm thermal slip generator + pure-Rust A4/A5 PDF 1.4 generator
    └── counts-app/              # Native eframe/egui desktop UI (GNOME Linux + Windows 11)
```

## Quick Start

### 1. Prerequisites

- **Rust 1.95+** (via `rustup`)
- **GNOME Linux (Ubuntu/Debian):**
  ```bash
  sudo apt-get install libxkbcommon-dev libwayland-dev libxcb-render0-dev \
      libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev libfontconfig1-dev libssl-dev
  ```
- **Windows 11:** No extra GUI libraries needed (uses Win32/OpenGL/SChannel out of the box). Install the MSVC Build Tools via Visual Studio Installer.

### 2. PostgreSQL Setup (for live multi-PC mode)

```sql
CREATE DATABASE counts_mandi;
CREATE USER counts_user WITH PASSWORD 'change_me_strong_password';
GRANT ALL PRIVILEGES ON DATABASE counts_mandi TO counts_user;
```

Migrations run automatically on first connection (including default firm profile and chart of accounts). You can also set `COUNTS_DATABASE_URL` in the environment instead of typing credentials in the UI.

### 3. Build & Run

```bash
cargo test --workspace
cargo run --release --bin counts
```

If you don't have a PostgreSQL server running yet, click **Open Preview Mode** on the startup screen to explore the Cashbook / Daybook UI, thermal slip preview, and PDF exports using sample in-memory data.

## Keyboard Shortcuts (Cashbook / Daybook)

| Key | Action |
| --- | --- |
| `F1` | Switch to Cashbook / Daybook |
| `F2` | New Receipt (Jama) |
| `F3` | New Payment (Bhugtan) |
| `F4` | New Advance / Udhaar |
| `F5` | Switch to Party Khata & Ledgers |
| `F6` | Switch to Billing & Auctions |
| `Enter` | Post entry from Amount or Note field |

## GitHub Actions (Build & Manual Release)

- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)): Runs `cargo test` and `cargo check` on both **Ubuntu 24.04 (GNOME/Wayland/X11)** and **Windows 11 (MSVC)** on every push and pull request to `main`.
- **Build & Manual Release** ([`.github/workflows/release.yml`](.github/workflows/release.yml)): Open **Actions → Build & Manual Release → Run workflow** to compile release binaries (`counts-<version>-linux-x86_64.tar.gz` and `counts-<version>-windows-x86_64.zip` with `.sha256` checksums).
  - Leave `publish_release` unchecked to download executables as workflow artifacts only.
  - Check `publish_release` (with optional `draft`, `prerelease`, and `release_notes`) to publish a GitHub Release attached to that tag.
- **Dependabot** ([`.github/dependabot.yml`](.github/dependabot.yml)): Opens weekly PRs (Monday 06:00 IST) for Cargo dependencies (grouping `egui`/`eframe`/`egui_extras` together) and GitHub Actions updates. `Cargo.lock` is tracked for reproducible builds.

## License

GNU General Public License v3.0 — see [LICENSE](LICENSE).
