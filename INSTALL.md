# Installation & Setup Guide

Complete setup instructions for **Counts** (by Kushagra Karira, [kushagrakarira.com](https://kushagrakarira.com), for **JJ Fruits**).

---

## 1. Install Prebuilt Executables (Recommended for Shop Counters)

Download the latest archive from **[GitHub Releases](https://github.com/KushagraKarira/Counts/releases)** (or from **Actions → Build & Manual Release** artifacts if no release is published yet).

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

### Windows 11 (`x86_64`)

1. Right-click `counts-v*-windows-x86_64.zip` → **Extract All…** to a user-writable folder such as `C:\Users\<YourName>\Apps\Counts\` *(avoid `C:\Program Files\` so auto-updates do not require Administrator rights)*.
2. Double-click **`counts.exe`** to launch.
   - If Windows SmartScreen warns about an unsigned app, click **More info → Run anyway**.
3. Optional: right-click `counts.exe` → **Show more options → Send to → Desktop (create shortcut)**.

---

## 2. Try Preview Mode (No Database Needed)

Launch Counts and click **Open Preview Mode** on the startup screen. It loads sample **JJ Fruits** data in memory (Receipts, Payments, Ledger balances with a credit-limit alert, a Commission Bill, a direct sale, crates, and default fruits) so you can test the UI, thermal slip previews, PDF exports, printing, and WhatsApp sharing immediately. **Changes in Preview Mode are not saved.**

---

## 3. PostgreSQL Server Setup (Live Multi-PC Mode)

Install **PostgreSQL 14 or newer** on a dedicated **Raspberry Pi 3B+/4/5**, the main counter PC, or a local office server.

### Option A: Automated Raspberry Pi Setup (Recommended for RPi 3B+)

Flash **Raspberry Pi OS Lite (64-bit)** (headless, no desktop), connect over wired **Ethernet**, and ideally boot/store data on a **USB SSD** with a small **5V UPS** to protect against sudden power loss.

Copy [`scripts/setup-rpi-postgres.sh`](scripts/setup-rpi-postgres.sh) onto the Pi (`192.168.1.31`) and run:

```bash
scp scripts/setup-rpi-postgres.sh pi@192.168.1.31:~
ssh pi@192.168.1.31 'chmod +x ~/setup-rpi-postgres.sh && sudo ~/setup-rpi-postgres.sh'
```

*(If your Pi login user is not `pi`, replace `pi` with your username.)*

What the script does automatically (safe & idempotent to re-run):
- Installs `postgresql`, `postgresql-client`, `ufw`, and `cron`.
- Warns if the root/data drive appears to be a MicroSD card instead of a USB SSD.
- Auto-tunes PostgreSQL memory settings in `conf.d/99-counts-rpi.conf` based on the Pi's RAM (tuned conservatively for **1 GB RPi 3B+**, scaling up automatically on Pi 4/5).
- Creates database (`counts_mandi`), app user (`counts_user`), `GRANT ALL ON SCHEMA public`, and `pgcrypto` extension.
- Prompts securely for a database password (or generates a strong random one if you leave it blank / pass `DB_PASS` env var).
- Configures `listen_addresses = '*'` and adds a `scram-sha-256` rule in `pg_hba.conf` for your local LAN subnet only (auto-detected, or pass `LAN_SUBNET=192.168.1.0/24`).
- Configures UFW firewall (keeps SSH allowed + opens TCP `5432` to `LAN_SUBNET` only; pass `--no-ufw` to skip).
- Installs a nightly compressed `pg_dump` backup script at `/usr/local/bin/counts-backup.sh` with a cron job (default **02:00** daily, 30-day retention).

Optional environment overrides:
```bash
sudo DB_NAME=counts_mandi \
     DB_USER=counts_user \
     LAN_SUBNET=192.168.1.0/24 \
     BACKUP_DIR=/var/backups/counts \
     BACKUP_HOUR=2 \
     ./setup-rpi-postgres.sh
```

Pass `--no-ufw` if you manage firewall rules separately, or `--ssd` / `--sd` to force SSD/SD tuning (`random_page_cost`).

### Option B: Manual PostgreSQL Setup (Linux PC or Windows 11)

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

Tables, indexes, the default **JJ Fruits** firm profile, default fruits, and the double-entry chart of accounts are created **automatically** the first time Counts connects.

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

## 4. Connect Counts on Counter PCs

On each counter PC:
1. Launch Counts and fill in:
   - **Host / Server IP:** `192.168.1.31` (your Raspberry Pi) or `127.0.0.1` (if running on the same PC)
   - **Port:** `5432`
   - **Database:** `counts_mandi`
   - **Username:** `counts_user`
   - **Password:** the password you created above *(never saved to disk)*
   - **Station / Counter:** a unique label like `counter-1`, `cash-desk`, or `auction-yard` (recorded in `audit_log`)
2. Click **Connect to PostgreSQL**.

*(Optional environment variable)* Set `COUNTS_DATABASE_URL` instead of typing credentials at launch:
```bash
export COUNTS_DATABASE_URL="postgres://counts_user:YOUR_PASSWORD@192.168.1.31:5432/counts_mandi?sslmode=prefer"
```
Non-secret workstation settings (host, port, database, username, station label, theme, thermal paper width, auto-update toggle) are saved to your OS config folder when you connect or save in **Settings & Updates**.

---

## 5. Backups & Restore

If you used [`scripts/setup-rpi-postgres.sh`](scripts/setup-rpi-postgres.sh), nightly backups are already scheduled to `/var/backups/counts/` (30-day retention).

Manual backup & restore:
```bash
# Backup
pg_dump -U counts_user -h 127.0.0.1 -Fc counts_mandi > counts_backup_$(date +%F).dump

# Restore into a fresh database (run on server as postgres superuser)
sudo -u postgres pg_restore -d counts_mandi --clean --if-exists /var/backups/counts/counts_mandi_YYYY-MM-DD.dump
```

*(Tip)* Periodically copy backups off the Raspberry Pi to a USB stick or another PC.

---

## 6. First-Run Checklist (JJ Fruits)

1. When connecting to a fresh PostgreSQL database with no users, create your **`root`** account on the **First-Run Setup** screen *(no default password is used; passwords are stored as Argon2id hashes)*.
   - In **Preview Mode**, use the **Quick Role Switcher (`PREVIEW ONLY`)** to test `root`, `admin`, `accountant`, and `emp`.
2. Open **Settings & Updates** *(as `root`)*:
   - Fill in **Firm & Default Parameters** (address, city, phone, license no., GSTIN, default commission %, default market fee %) and click **Save Firm Profile**.
   - Set **Counter / PC Label**, **Thermal Paper** (`58 mm` or `80 mm`), **Appearance** (`Auto`, `Light`, or `Dark`), and **Auto-check on startup**, then click **Save Workstation Settings**.
3. Open **Staff & Roles (`F9`)** to create accounts for your team (`emp`, `accountant`, `admin`, or additional `root` users).
4. Open **Parties & Fruits (`F11`)** *(as `admin` or `root`)*:
   - Add or edit **Parties** (**Customer**, **Supplier**, **Transporter**, **Expenses**, etc.) with opening `Dr`/`Cr` balances and optional credit limits.
   - Review or add **Fruits** (default unit, default rate, HSN, GST %) — active fruits appear automatically in **Purchase** and **Sale** quick-pick chips.
5. Start recording daily **Receipts (`F1`)**, **Payments (`F2`)**, **Purchase (`F3`)**, **Sale (`F4`)**, and **Journal (`F5`)** entries.
6. For thermal slips, click **Slip → Save ESC/POS (`.bin`)** to save raw printer bytes (or export **A4/A5 PDF**).

---

## 7. Building from Source (Developers)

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

## 8. Troubleshooting

- **`permission denied for schema public` or `permission denied to create extension "pgcrypto"`:** Re-run the `GRANT ALL ON SCHEMA public TO counts_user;` and `CREATE EXTENSION IF NOT EXISTS pgcrypto;` SQL statements as the `postgres` superuser (see Section 3B).
- **Counter PC cannot reach server / Raspberry Pi:** Confirm PostgreSQL is listening on `*` (`listen_addresses = '*'`), `pg_hba.conf` allows your LAN subnet, firewall port `5432/tcp` is open on the server, and both devices are on the same network. On the Pi, check `sudo systemctl status postgresql` and `sudo ss -tlnp | grep 5432`.
- **Raspberry Pi static IP:** Give your Pi a static DHCP reservation on your shop router so counter PCs always reach it at the same IP address.
- **Auto-updater says "No write permission":** Move the Counts folder into a user-writable directory (`~/.local/share/counts` on Linux or `C:\Users\<Name>\Apps\Counts` on Windows) or download the latest release manually.
- **Auto-updater says "No published GitHub releases yet":** The updater checks the latest *published* (non-draft, non-prerelease) release at `https://github.com/KushagraKarira/Counts/releases/latest`.
