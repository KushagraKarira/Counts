#!/usr/bin/env bash
# Counts — Automated PostgreSQL Server Setup for Raspberry Pi (3B+ / 4 / 5)
# Made by Kushagra Karira (kushagrakarira.com) for JJ Fruits
#
# Usage:
#   chmod +x setup-rpi-postgres.sh
#   sudo ./setup-rpi-postgres.sh
#
# Optional environment overrides:
#   DB_NAME=counts_mandi       Database name
#   DB_USER=counts_user        Application PostgreSQL username
#   DB_PASS=...                Password (prompted securely if unset; random if empty)
#   LAN_SUBNET=192.168.1.0/24  LAN CIDR allowed to connect on TCP/5432 (auto-detected if unset)
#   BACKUP_DIR=/var/backups/counts
#   BACKUP_HOUR=2              Hour (0-23) for nightly pg_dump cron job
#   RETENTION_DAYS=30          Number of days to keep backup dumps
#
# Flags:
#   --no-ufw                   Skip UFW firewall installation/configuration
#   --no-backup                Skip nightly backup cron setup
#   --ssd                      Force SSD tuning (random_page_cost = 1.1)
#   --sd                       Force MicroSD tuning (random_page_cost = 4.0)
#   -h, --help                 Show this help message

set -euo pipefail

DB_NAME="${DB_NAME:-counts_mandi}"
DB_USER="${DB_USER:-counts_user}"
DB_PASS="${DB_PASS:-}"
LAN_SUBNET="${LAN_SUBNET:-}"
BACKUP_DIR="${BACKUP_DIR:-/var/backups/counts}"
BACKUP_HOUR="${BACKUP_HOUR:-2}"
RETENTION_DAYS="${RETENTION_DAYS:-30}"

CONFIGURE_UFW=1
CONFIGURE_BACKUP=1
STORAGE_MODE="auto"

print_help() {
    sed -n '2,23p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-ufw)    CONFIGURE_UFW=0 ;;
        --no-backup) CONFIGURE_BACKUP=0 ;;
        --ssd)       STORAGE_MODE="ssd" ;;
        --sd)        STORAGE_MODE="sd" ;;
        -h|--help)   print_help; exit 0 ;;
        *)
            echo "Unknown option: $1" >&2
            print_help >&2
            exit 1
            ;;
    esac
    shift
done

if [[ "${EUID}" -ne 0 ]]; then
    echo "Please run as root: sudo $0" >&2
    exit 1
fi

if ! command -v apt-get >/dev/null 2>&1; then
    echo "This script requires Debian / Raspberry Pi OS (apt-get)." >&2
    exit 1
fi

if [[ ! "${DB_NAME}" =~ ^[a-zA-Z_][a-zA-Z0-9_]*$ ]]; then
    echo "Invalid DB_NAME '${DB_NAME}'. Use letters, digits, and underscores only." >&2
    exit 1
fi
if [[ ! "${DB_USER}" =~ ^[a-zA-Z_][a-zA-Z0-9_]*$ ]]; then
    echo "Invalid DB_USER '${DB_USER}'. Use letters, digits, and underscores only." >&2
    exit 1
fi
if ! [[ "${BACKUP_HOUR}" =~ ^[0-9]+$ ]] || (( BACKUP_HOUR < 0 || BACKUP_HOUR > 23 )); then
    echo "Invalid BACKUP_HOUR '${BACKUP_HOUR}'. Use 0-23." >&2
    exit 1
fi
if ! [[ "${RETENTION_DAYS}" =~ ^[0-9]+$ ]] || (( RETENTION_DAYS < 1 )); then
    echo "Invalid RETENTION_DAYS '${RETENTION_DAYS}'. Use a positive integer." >&2
    exit 1
fi

echo "==> Counts PostgreSQL Setup for Raspberry Pi"

# 1. Detect hardware, RAM, storage, and LAN subnet
TOTAL_RAM_MB="$(awk '/MemTotal/ { printf "%d", $2/1024 }' /proc/meminfo)"
echo "    Detected RAM: ${TOTAL_RAM_MB} MB"

if [[ -f /proc/device-tree/model ]]; then
    PI_MODEL="$(tr -d '\0' < /proc/device-tree/model)"
    echo "    Hardware: ${PI_MODEL}"
fi

ROOT_SRC="$(findmnt -no SOURCE / 2>/dev/null || true)"
if [[ "${STORAGE_MODE}" == "auto" ]]; then
    if [[ "${ROOT_SRC}" == /dev/mmcblk* ]]; then
        STORAGE_MODE="sd"
    else
        STORAGE_MODE="ssd"
    fi
fi

if [[ "${STORAGE_MODE}" == "sd" ]]; then
    RANDOM_PAGE_COST="4.0"
    echo "    WARNING: Root filesystem (${ROOT_SRC:-unknown}) looks like a MicroSD card."
    echo "             For long-term reliability with PostgreSQL, a USB SSD + 5V UPS is strongly recommended."
else
    RANDOM_PAGE_COST="1.1"
    echo "    Storage mode: SSD tuning (random_page_cost=${RANDOM_PAGE_COST})"
fi

if [[ -z "${LAN_SUBNET}" ]]; then
    LAN_SUBNET="$(ip -o -4 route show scope link 2>/dev/null | awk '!/docker|virbr|br-|tun|tailscale/ {print $1; exit}' || true)"
    if [[ -z "${LAN_SUBNET}" ]]; then
        LAN_SUBNET="192.168.1.0/24"
        echo "    Could not auto-detect LAN subnet; defaulting to ${LAN_SUBNET}"
    else
        echo "    Auto-detected LAN subnet: ${LAN_SUBNET}"
    fi
fi

if [[ ! "${LAN_SUBNET}" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+/[0-9]+$ ]]; then
    echo "Invalid LAN_SUBNET '${LAN_SUBNET}'. Expected CIDR like 192.168.1.0/24." >&2
    exit 1
fi

PI_IP="$(hostname -I 2>/dev/null | awk '{print $1}' || true)"
PI_IP="${PI_IP:-<raspberry-pi-ip>}"

# 2. Prompt or generate strong DB password
GENERATED_PASS=0
if [[ -z "${DB_PASS}" ]]; then
    if [[ -t 0 ]]; then
        read -r -s -p "Enter password for PostgreSQL user '${DB_USER}' (leave blank to auto-generate): " DB_PASS
        echo
        if [[ -n "${DB_PASS}" ]]; then
            read -r -s -p "Confirm password: " DB_PASS_CONFIRM
            echo
            if [[ "${DB_PASS}" != "${DB_PASS_CONFIRM}" ]]; then
                echo "Passwords do not match." >&2
                exit 1
            fi
        fi
    fi
fi

if [[ -z "${DB_PASS}" ]]; then
    if command -v openssl >/dev/null 2>&1; then
        DB_PASS="$(openssl rand -base64 24 | tr -dc 'A-Za-z0-9' | head -c 24)"
    else
        DB_PASS="$(tr -dc 'A-Za-z0-9' < /dev/urandom | head -c 24)"
    fi
    GENERATED_PASS=1
fi

# 3. Install required packages
echo "==> Installing PostgreSQL and tools..."
export DEBIAN_FRONTEND=noninteractive
apt-get update -y
PACKAGES=(postgresql postgresql-client)
if [[ "${CONFIGURE_BACKUP}" -eq 1 ]]; then
    PACKAGES+=(cron)
fi
if [[ "${CONFIGURE_UFW}" -eq 1 ]]; then
    PACKAGES+=(ufw)
fi
apt-get install -y "${PACKAGES[@]}"

systemctl enable --now postgresql

# Locate installed PostgreSQL major version
PG_VER="$(pg_lsclusters -h 2>/dev/null | awk 'NR==1 {print $1}')"
if [[ -z "${PG_VER}" ]]; then
    echo "Failed to detect installed PostgreSQL cluster version." >&2
    exit 1
fi
PG_CONF_DIR="/etc/postgresql/${PG_VER}/main"
PG_HBA="${PG_CONF_DIR}/pg_hba.conf"
PG_TUNING="${PG_CONF_DIR}/conf.d/99-counts-rpi.conf"
echo "    Using PostgreSQL ${PG_VER} (${PG_CONF_DIR})"

# 4. Tune PostgreSQL based on detected RAM (optimized for 1 GB RPi 3B+, scales for Pi 4/5)
if (( TOTAL_RAM_MB <= 1280 )); then
    SHARED_BUFFERS="128MB"
    WORK_MEM="4MB"
    MAINT_WORK_MEM="64MB"
    EFFECTIVE_CACHE="512MB"
    WAL_BUFFERS="4MB"
    MAX_CONNECTIONS="30"
elif (( TOTAL_RAM_MB <= 2560 )); then
    SHARED_BUFFERS="384MB"
    WORK_MEM="8MB"
    MAINT_WORK_MEM="128MB"
    EFFECTIVE_CACHE="1280MB"
    WAL_BUFFERS="8MB"
    MAX_CONNECTIONS="40"
else
    SHARED_BUFFERS="512MB"
    WORK_MEM="16MB"
    MAINT_WORK_MEM="256MB"
    EFFECTIVE_CACHE="2048MB"
    WAL_BUFFERS="16MB"
    MAX_CONNECTIONS="60"
fi

echo "==> Writing PostgreSQL tuning to ${PG_TUNING}..."
mkdir -p "${PG_CONF_DIR}/conf.d"
cat > "${PG_TUNING}" <<EOF
# Managed by Counts setup-rpi-postgres.sh (${TOTAL_RAM_MB} MB RAM, ${STORAGE_MODE} storage)
listen_addresses = '*'
port = 5432
max_connections = ${MAX_CONNECTIONS}

# Memory tuning
shared_buffers = ${SHARED_BUFFERS}
work_mem = ${WORK_MEM}
maintenance_work_mem = ${MAINT_WORK_MEM}
effective_cache_size = ${EFFECTIVE_CACHE}
wal_buffers = ${WAL_BUFFERS}

# Durability & write smoothing (safe for power-sensitive Pi setups)
synchronous_commit = on
wal_level = replica
checkpoint_completion_target = 0.9
max_wal_size = 512MB
min_wal_size = 80MB
random_page_cost = ${RANDOM_PAGE_COST}

# Auth & logging
password_encryption = scram-sha-256
log_timezone = 'Asia/Kolkata'
timezone = 'Asia/Kolkata'
EOF

# 5. Update pg_hba.conf idempotently for LAN subnet
HBA_MARKER="# Counts LAN access"
HBA_RULE="host    ${DB_NAME}    ${DB_USER}    ${LAN_SUBNET}    scram-sha-256"
echo "==> Configuring LAN access in ${PG_HBA}..."
if ! grep -Fqx "${HBA_RULE}" "${PG_HBA}"; then
    {
        echo ""
        echo "${HBA_MARKER}"
        echo "${HBA_RULE}"
    } >> "${PG_HBA}"
fi

systemctl restart postgresql

# 6. Create/update database, user, schema grant, and pgcrypto extension
echo "==> Creating database '${DB_NAME}', user '${DB_USER}', and pgcrypto extension..."
DB_PASS_SQL="${DB_PASS//\'/\'\'}"
if ! su - postgres -c "psql -tAc \"SELECT 1 FROM pg_roles WHERE rolname='${DB_USER}'\"" | grep -q 1; then
    printf "CREATE USER \"%s\" WITH PASSWORD '%s';\n" "${DB_USER}" "${DB_PASS_SQL}" \
        | su - postgres -c "psql -v ON_ERROR_STOP=1"
else
    printf "ALTER USER \"%s\" WITH PASSWORD '%s';\n" "${DB_USER}" "${DB_PASS_SQL}" \
        | su - postgres -c "psql -v ON_ERROR_STOP=1"
fi

if ! su - postgres -c "psql -tAc \"SELECT 1 FROM pg_database WHERE datname='${DB_NAME}'\"" | grep -q 1; then
    su - postgres -c "createdb -O '${DB_USER}' '${DB_NAME}'"
fi

su - postgres -c "psql -v ON_ERROR_STOP=1 -d '${DB_NAME}'" <<SQL
GRANT ALL PRIVILEGES ON DATABASE "${DB_NAME}" TO "${DB_USER}";
GRANT ALL ON SCHEMA public TO "${DB_USER}";
CREATE EXTENSION IF NOT EXISTS pgcrypto;
SQL

# 7. Configure UFW firewall (keep SSH open so remote sessions are never locked out)
if [[ "${CONFIGURE_UFW}" -eq 1 ]]; then
    echo "==> Configuring UFW firewall (SSH + TCP/5432 from ${LAN_SUBNET} only)..."
    ufw allow OpenSSH >/dev/null 2>&1 || ufw allow 22/tcp >/dev/null
    ufw allow from "${LAN_SUBNET}" to any port 5432 proto tcp comment "Counts PostgreSQL LAN" >/dev/null
    ufw --force enable >/dev/null
fi

# 8. Configure nightly compressed pg_dump backup (runs as postgres user, no app password stored)
if [[ "${CONFIGURE_BACKUP}" -eq 1 ]]; then
    echo "==> Setting up nightly PostgreSQL backup (${BACKUP_DIR})..."
    mkdir -p "${BACKUP_DIR}"
    chown postgres:postgres "${BACKUP_DIR}"
    chmod 750 "${BACKUP_DIR}"

    cat > /usr/local/bin/counts-backup.sh <<EOF
#!/usr/bin/env bash
set -euo pipefail
STAMP="\$(date +%Y-%m-%d)"
OUT="${BACKUP_DIR}/${DB_NAME}_\${STAMP}.dump"
TMP="\${OUT}.tmp"
pg_dump -Fc -d "${DB_NAME}" -f "\${TMP}"
mv "\${TMP}" "\${OUT}"
chmod 640 "\${OUT}"
find "${BACKUP_DIR}" -maxdepth 1 -type f -name "${DB_NAME}_*.dump" -mtime +${RETENTION_DAYS} -delete
EOF
    chmod 755 /usr/local/bin/counts-backup.sh

    cat > /etc/cron.d/counts-backup <<EOF
# Nightly Counts PostgreSQL backup (${RETENTION_DAYS}-day retention)
0 ${BACKUP_HOUR} * * * postgres /usr/local/bin/counts-backup.sh >/var/log/counts-backup.log 2>&1
EOF
    chmod 644 /etc/cron.d/counts-backup
    touch /var/log/counts-backup.log
    chown postgres:postgres /var/log/counts-backup.log
    systemctl enable --now cron >/dev/null 2>&1 || true

    # Run an immediate smoke-test backup
    su - postgres -c "/usr/local/bin/counts-backup.sh"
fi

echo
echo "=================================================================="
echo "  Counts PostgreSQL Server is READY on this Raspberry Pi"
echo "=================================================================="
echo "  Enter these values in Counts on every counter PC:"
echo "    Host / Server IP : ${PI_IP}"
echo "    Port             : 5432"
echo "    Database         : ${DB_NAME}"
echo "    Username         : ${DB_USER}"
if [[ "${GENERATED_PASS}" -eq 1 ]]; then
    echo "    Password         : ${DB_PASS}   (save this now — shown once!)"
else
    echo "    Password         : (the password you entered)"
fi
echo
echo "  Allowed LAN subnet : ${LAN_SUBNET}"
if [[ "${CONFIGURE_BACKUP}" -eq 1 ]]; then
    echo "  Nightly backups    : ${BACKUP_DIR}/ (at $(printf '%02d:00' "${BACKUP_HOUR}"), keeps ${RETENTION_DAYS} days)"
fi
echo "  Restore command    : sudo -u postgres pg_restore -d ${DB_NAME} --clean --if-exists ${BACKUP_DIR}/${DB_NAME}_YYYY-MM-DD.dump"
echo
echo "  Tip: Set a static DHCP reservation for this Pi on your router so"
echo "       its IP address (${PI_IP}) never changes."
echo "=================================================================="
