# Installation & Setup Guide

Complete setup instructions for **Counts** — Mandi Wholesale Accounting (by Kushagra Karira, [kushagrakarira.com](https://kushagrakarira.com)).

---

## 1. Install Prebuilt Executables (Recommended for Shop Counters)

Download the latest archive from **[GitHub Releases](https://github.com/KushagraKarira/Counts/releases)**.

### GNOME Linux (`x86_64`)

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

*(Optional GNOME launcher)* Install the bundled icon & launcher so Counts shows its Rupee note icon in the Activities menu and dock:
```bash
sed "s|%HOME%|$HOME|g" ~/.local/share/counts/counts.desktop > ~/.local/share/applications/counts.desktop
```
Or create `~/.local/share/applications/counts.desktop` manually:
```ini
[Desktop Entry]
Name=Counts
Comment=Mandi Wholesale Accounting
Exec=/home/YOUR_USER/.local/share/counts/counts
Icon=/home/YOUR_USER/.local/share/counts/counts.png
Terminal=false
Type=Application
Categories=Office;Finance;
StartupWMClass=in.counts.Counts
```
Replace `YOUR_USER` with your Linux username (`echo $USER`).

### Windows 11 (`x86_64`)

1. Right-click `counts-v*-windows-x86_64.zip` → **Extract All…** to a user-writable folder such as `C:\Users\<YourName>\Apps\Counts\` *(avoid `C:\Program Files\` so auto-updates do not require Administrator rights)*.
2. Double-click **`counts.exe`** to launch.
   - If Windows SmartScreen warns about an unsigned app, click **More info → Run anyway**.
3. Optional: right-click `counts.exe` → **Show more options → Send to → Desktop (create shortcut)**.

*(Tip)* If you are also making that Windows PC your database server, pass `-DownloadCounts` to the turnkey Windows setup script in Option B below — it installs both PostgreSQL **and** Counts in one step.

---

## 2. PostgreSQL Server Setup (Live Multi-PC Mode)

Install **PostgreSQL 14 or newer** on a dedicated **Windows Server / Windows 11** main PC or a **Linux office server**.

### Option A: Turnkey Windows Server / Windows 11 Setup

Copy [`INSTALL/setup-windows-postgres.ps1`](setup-windows-postgres.ps1) onto the Windows server PC, then run it from PowerShell (it automatically prompts for Administrator elevation if needed):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\setup-windows-postgres.ps1 -DownloadCounts
```

What the turnkey script does automatically (safe & idempotent to re-run):
- Detects an existing PostgreSQL 14+ install, **or** automatically installs PostgreSQL 17 via `winget` (or Chocolatey fallback).
- Auto-tunes `postgresql.conf` inside a managed block based on detected RAM (sets `listen_addresses = '*'`, port `5432`, SSD tuning, `scram-sha-256`, `Asia/Kolkata` timezone).
- Adds a `scram-sha-256` rule in `pg_hba.conf` restricted to your auto-detected local LAN subnet only.
- Sets the PostgreSQL Windows service to **Automatic** startup and restarts it cleanly.
- Creates database (`counts_mandi`), app user (`counts_user`), `GRANT ALL ON SCHEMA public`, and `pgcrypto` extension (prompts securely or auto-generates strong passwords).
- Configures **Windows Defender Firewall** (`TCP/5432`, **Private** profile, local LAN subnet only).
- Disables AC sleep/hibernate (`powercfg`) so the server never sleeps during shop hours.
- Sets up a **nightly 02:00 Windows Scheduled Task** (`Counts-PostgreSQL-Backup`) storing compressed `.dump` backups in `C:\CountsBackups\` (30-day retention, locked-down ACL + `.pgpass`), and runs an immediate smoke-test backup.
- With `-DownloadCounts`, downloads the latest published Windows release from GitHub, verifies its **SHA-256** checksum, installs to `C:\CountsApp` (user-writable so auto-updates need no UAC prompt), and adds a **Counts** Desktop shortcut.

Optional parameters:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\setup-windows-postgres.ps1 `
    -DbName counts_mandi `
    -DbUser counts_user `
    -LanSubnet 192.168.1.0/24 `
    -BackupDir C:\CountsBackups `
    -BackupHour 2 `
    -RetentionDays 30 `
    -PgVersion 17 `
    -DownloadCounts
```
Available switches: `-NoFirewall`, `-NoBackup`, `-NoPowerTuning`, `-DownloadCounts`.

### Option B: Turnkey Linux Server Setup (Ubuntu / Debian)

Run [`INSTALL/setup-linux-postgres.sh`](setup-linux-postgres.sh) on your Linux server:

```bash
chmod +x INSTALL/setup-linux-postgres.sh
sudo ./INSTALL/setup-linux-postgres.sh
```

What the turnkey script does automatically (safe & idempotent to re-run):
- Installs `postgresql`, `postgresql-client`, `ufw`, and `cron`.
- Auto-tunes memory and disk parameters in `conf.d/99-counts.conf` based on detected RAM and storage type (`--ssd` / `--hdd` override supported).
- Creates database (`counts_mandi`), app user (`counts_user`), `GRANT ALL ON SCHEMA public`, and `pgcrypto` extension (prompts securely or auto-generates a strong password).
- Configures `listen_addresses = '*'` and adds a `scram-sha-256` rule in `pg_hba.conf` restricted to your auto-detected local LAN subnet only.
- Configures UFW firewall (keeps SSH allowed + opens TCP `5432` to `LAN_SUBNET` only; pass `--no-ufw` to skip).
- Installs a nightly compressed `pg_dump` backup script at `/usr/local/bin/counts-backup.sh` with a cron job (default **02:00** daily, 30-day retention; pass `--no-backup` to skip).

Optional environment overrides:
```bash
sudo DB_NAME=counts_mandi \
     DB_USER=counts_user \
     LAN_SUBNET=192.168.1.0/24 \
     BACKUP_DIR=/var/backups/counts \
     BACKUP_HOUR=2 \
     ./INSTALL/setup-linux-postgres.sh
```

### Option C: Manual PostgreSQL Setup (Linux PC or Windows 11)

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

Tables, indexes, the default firm profile, default fruits, and the double-entry chart of accounts are created **automatically** the first time Counts connects.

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
5. Find the server's LAN IP (`hostname -I` on Linux, `ipconfig` on Windows) and enter it as **Host / Server IP** on every counter PC.

---

## 3. Connect Counts on Counter PCs

On each counter PC:
1. Launch Counts and fill in:
   - **Host / Server IP:** `192.168.1.31` (or your server's LAN IP / `127.0.0.1` on the same PC)
   - **Port:** `5432`
   - **Database:** `counts_mandi`
   - **Username:** `counts_user`
   - **Password:** the password created by your setup script
   - **Station / Counter:** a unique label like `counter-1`, `cash-desk`, or `auction-yard` (recorded in `audit_log`)
2. Optionally check **Save password & auto-connect on startup** (file permissions are restricted to `0600` on Linux; you can clear it anytime in **Settings & Updates**).
3. Click **Connect to PostgreSQL**.

*(Optional environment variable)* Set `COUNTS_DATABASE_URL` instead of typing credentials at launch — Counts connects automatically on startup:
```bash
export COUNTS_DATABASE_URL="postgres://counts_user:YOUR_PASSWORD@192.168.1.31:5432/counts_mandi?sslmode=prefer"
```
Workstation settings (host, port, database, username, station label, auto-connect, theme, thermal paper width, auto-update & auto-download toggles) are saved to your OS config folder.

---

## 4. Backups & Restore

- **Windows (`setup-windows-postgres.ps1`):** nightly `02:00` Scheduled Task (`Counts-PostgreSQL-Backup`) in `C:\CountsBackups\` (30-day retention).
- **Linux (`setup-linux-postgres.sh`):** nightly `02:00` cron job (`/etc/cron.d/counts-backup`) in `/var/backups/counts/` (30-day retention).

Manual backup & restore:
```bash
# Linux backup
pg_dump -U counts_user -h 127.0.0.1 -Fc counts_mandi > counts_backup_$(date +%F).dump

# Linux restore (as postgres superuser)
sudo -u postgres pg_restore -d counts_mandi --clean --if-exists counts_backup_YYYY-MM-DD.dump
```

```powershell
# Windows restore (run in elevated PowerShell)
& "C:\Program Files\PostgreSQL\17\bin\pg_restore.exe" -h 127.0.0.1 -U postgres -d counts_mandi --clean --if-exists "C:\CountsBackups\counts_mandi_YYYY-MM-DD.dump"
```

*(Tip)* Periodically copy backups off the server PC to a USB drive or another machine.

---

## 5. First-Run Checklist

1. When connecting to a fresh PostgreSQL database with no users, create your initial **Admin** account on the **First-Run Setup** screen *(login passwords are optional; if set, they are stored as Argon2id hashes)*.
2. Open **Settings & Updates**:
   - Fill in **Firm & Default Parameters** (address, city, phone, license no., GSTIN, default commission %, default market fee %) and click **Save Firm Profile**.
   - Set **Counter / PC Label**, **Thermal Paper** (`58 mm` or `80 mm`), **Appearance** (`Auto`, `Light`, or `Dark`), **Auto-connect on startup**, **Auto-check on startup**, and **Auto-download updates in background**, then click **Save Workstation Settings**.
3. Open **Staff & Roles (`F9`)** to create accounts for your team (`emp`, `accountant`, `admin`).
4. Open **Parties & Fruits (`F11`)**:
   - Add or edit **Parties** (**Customer**, **Supplier**, **Transporter**, **Expenses**, etc.) with opening `Dr`/`Cr` balances and optional credit limits.
   - Review or add **Fruits** (default unit, default rate, HSN, GST %) — active fruits appear automatically in **Purchase** and **Sale** quick-pick chips.
5. Start recording daily **Receipts (`F1`)**, **Payments (`F2`)**, **Purchase (`F3`)**, **Sale (`F4`)**, and **Journal (`F5`)** entries.
6. Track unpaid bills & overdue balances in **Ageing & Bills (`F12`)**, and review **Profit & Loss**, **Balance Sheet**, **Trial Balance**, and **Expense Breakdown** under **Reports & Fin. (`F10`)**.
7. For thermal slips, click **Slip → Save ESC/POS (`.bin`)** to save raw printer bytes (or export **A4/A5 PDF**).

---

## 6. Building from Source (Developers)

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

## 7. Troubleshooting

- **`permission denied for schema public` or `permission denied to create extension "pgcrypto"`:** Re-run the `GRANT ALL ON SCHEMA public TO counts_user;` and `CREATE EXTENSION IF NOT EXISTS pgcrypto;` SQL statements as the `postgres` superuser (see Section 2C).
- **Counter PC cannot reach server:** Confirm PostgreSQL is listening on `*` (`listen_addresses = '*'`), `pg_hba.conf` allows your LAN subnet, firewall port `5432/tcp` is open on the server (**Private** network profile on Windows), and both devices are on the same network. On Linux, check `sudo systemctl status postgresql` and `sudo ss -tlnp | grep 5432`. On Windows, check `Get-Service postgresql*` and `Test-NetConnection <server-ip> -Port 5432`.
- **Static IP:** Give your server PC a static DHCP reservation on your shop router so counter PCs always reach it at the same IP address.
- **Auto-updater says "No write permission":** Move the Counts folder into a user-writable directory (`~/.local/share/counts` on Linux or `C:\CountsApp` / `C:\Users\<Name>\Apps\Counts` on Windows) or download the latest release manually.
- **Auto-updater says "No published GitHub releases yet":** The updater checks the latest *published* (non-draft, non-prerelease) release at `https://github.com/KushagraKarira/Counts/releases/latest`.

---

## 8. Uninstalling Counts

Both uninstall scripts are safe by default — they keep your PostgreSQL database and backup `.dump` / `.json` files intact unless you explicitly ask to purge them.

### Linux (Ubuntu / Debian)

- **Desktop client only** (no `sudo` required):
  ```bash
  chmod +x INSTALL/uninstall-linux.sh
  ./INSTALL/uninstall-linux.sh --client-only
  ```
- **Server + desktop app** (removes cron job, UFW rule, PostgreSQL LAN tuning, and app files):
  ```bash
  sudo ./INSTALL/uninstall-linux.sh
  ```
- **Complete wipe** (also drops database `counts_mandi`, deletes backups & config):
  ```bash
  sudo ./INSTALL/uninstall-linux.sh --purge-all
  ```
  *(Pass `--remove-postgres` if you also want to purge PostgreSQL packages.)*

### Windows 11 / Windows Server

- **Desktop client only**:
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\uninstall-windows.ps1 -ClientOnly
  ```
- **Server + desktop app** (removes Scheduled Task, Firewall rule, PostgreSQL tuning/LAN rule, and `C:\CountsApp`):
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\uninstall-windows.ps1
  ```
- **Complete wipe** (also drops database `counts_mandi`, deletes backups & config):
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\uninstall-windows.ps1 -DropDatabase -PurgeBackups -PurgeConfig
  ```
  *(Pass `-RemovePostgres` if you also want to uninstall PostgreSQL.)*

