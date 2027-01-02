#!/usr/bin/env bash
# Counts — Safe Uninstaller for Linux (Desktop App + PostgreSQL Server Setup)
# Made by Kushagra Karira (kushagrakarira.com)
#
# Usage:
#   chmod +x uninstall-linux.sh
#   ./uninstall-linux.sh --client-only          # Remove desktop app & shortcut (no sudo needed)
#   sudo ./uninstall-linux.sh                   # Remove server config, cron, firewall & desktop app (keeps DB & backups)
#   sudo ./uninstall-linux.sh --drop-db --purge-backups --purge-config -y
#
# Optional environment overrides:
#   DB_NAME=counts_mandi                        Database name (only used with --drop-db)
#   DB_USER=counts_user                         Application PostgreSQL role (only used with --drop-db)
#   BACKUP_DIR=/var/backups/counts              Nightly pg_dump backup folder
#   APP_DIR=$HOME/.local/share/counts           Desktop executable install folder
#
# Flags:
#   --client-only       Remove only the desktop app & shortcut (does not touch PostgreSQL or firewall)
#   --drop-db           Drop PostgreSQL database ($DB_NAME) and role ($DB_USER) [DESTRUCTIVE]
#   --purge-backups     Delete server backups ($BACKUP_DIR) and app hourly auto-backups [DESTRUCTIVE]
#   --purge-config      Delete local workstation config (~/.config/counts)
#   --remove-postgres   Uninstall PostgreSQL packages via apt-get purge [DESTRUCTIVE]
#   --purge-all         Enable --drop-db, --purge-backups, and --purge-config
#   -y, --yes           Skip confirmation prompts
#   -h, --help          Show this help message

set -euo pipefail

DB_NAME="${DB_NAME:-counts_mandi}"
DB_USER="${DB_USER:-counts_user}"
BACKUP_DIR="${BACKUP_DIR:-/var/backups/counts}"

TARGET_USER="${SUDO_USER:-${USER:-$(id -un)}}"
TARGET_HOME="$(getent passwd "${TARGET_USER}" 2>/dev/null | cut -d: -f6 || true)"
TARGET_HOME="${TARGET_HOME:-${HOME}}"
APP_DIR="${APP_DIR:-${TARGET_HOME}/.local/share/counts}"
DESKTOP_FILE="${TARGET_HOME}/.local/share/applications/counts.desktop"
CONFIG_DIR="${TARGET_HOME}/.config/counts"

CLIENT_ONLY=0
DROP_DB=0
PURGE_BACKUPS=0
PURGE_CONFIG=0
REMOVE_POSTGRES=0
ASSUME_YES=0

print_help() {
    sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --client-only) CLIENT_ONLY=1 ;;
        --drop-db) DROP_DB=1 ;;
        --purge-backups) PURGE_BACKUPS=1 ;;
        --purge-config) PURGE_CONFIG=1 ;;
        --remove-postgres) REMOVE_POSTGRES=1 ;;
        --purge-all)
            DROP_DB=1
            PURGE_BACKUPS=1
            PURGE_CONFIG=1
            ;;
        -y|--yes) ASSUME_YES=1 ;;
        -h|--help) print_help; exit 0 ;;
        *) echo "Unknown option: $1" >&2; print_help >&2; exit 1 ;;
    esac
    shift
done

if [[ "${CLIENT_ONLY}" -eq 0 && "${EUID}" -ne 0 ]]; then
    echo "Server cleanup requires root privileges. Run with sudo or pass --client-only." >&2
    exit 1
fi

confirm_action() {
    local prompt="$1"
    if [[ "${ASSUME_YES}" -eq 1 ]]; then
        return 0
    fi
    if [[ ! -t 0 ]]; then
        echo "Refusing destructive step without -y in non-interactive mode: ${prompt}" >&2
        return 1
    fi
    read -r -p "${prompt} [y/N]: " ans
    [[ "${ans}" =~ ^[Yy]$ ]]
}

echo "==> Counts Uninstaller (Linux)"

# 1. Stop running desktop binary if active
if pgrep -x counts >/dev/null 2>&1; then
    echo "==> Stopping running 'counts' process..."
    pkill -x counts >/dev/null 2>&1 || true
    sleep 1
fi

# 2. Remove Desktop app binary & launcher shortcut (preserve backups/ subfolder unless --purge-backups)
if [[ -f "${DESKTOP_FILE}" ]]; then
    echo "==> Removing desktop shortcut ${DESKTOP_FILE}..."
    rm -f "${DESKTOP_FILE}"
fi

if [[ -d "${APP_DIR}" ]]; then
    if [[ "${PURGE_BACKUPS}" -eq 1 ]]; then
        if confirm_action "Delete ${APP_DIR} including all hourly app backups?"; then
            echo "==> Removing ${APP_DIR}..."
            rm -rf "${APP_DIR}"
        fi
    else
        echo "==> Removing desktop application files from ${APP_DIR} (preserving backups/ if present)..."
        rm -f "${APP_DIR}/counts" "${APP_DIR}/counts.png" "${APP_DIR}/counts.desktop" "${APP_DIR}/README.md" "${APP_DIR}/USER_GUIDE.md" "${APP_DIR}/LICENSE"
        rm -rf "${APP_DIR}/INSTALL" "${APP_DIR}/migrations" "${APP_DIR}/templates"
        rmdir "${APP_DIR}" 2>/dev/null || true
    fi
fi

if [[ "${PURGE_CONFIG}" -eq 1 && -d "${CONFIG_DIR}" ]]; then
    if confirm_action "Delete workstation config folder ${CONFIG_DIR}?"; then
        echo "==> Removing ${CONFIG_DIR}..."
        rm -rf "${CONFIG_DIR}"
    fi
fi

if [[ "${CLIENT_ONLY}" -eq 1 ]]; then
    echo "==> Client-only uninstall complete."
    exit 0
fi

# 3. Remove nightly backup cron job and script
echo "==> Removing nightly backup cron job and script..."
rm -f /etc/cron.d/counts-backup /usr/local/bin/counts-backup.sh /var/log/counts-backup.log

# 4. Remove UFW rules added by setup-linux-postgres.sh
if command -v ufw >/dev/null 2>&1; then
    echo "==> Removing Counts UFW firewall rule(s) if present..."
    while true; do
        rule_num="$(ufw status numbered 2>/dev/null | awk '/Counts PostgreSQL LAN/ { gsub(/\[|\]/, "", $1); print $1; exit }' || true)"
        if [[ -z "${rule_num}" ]]; then
            break
        fi
        ufw --force delete "${rule_num}" >/dev/null 2>&1 || break
    done
fi

# 5. Remove PostgreSQL managed tuning & LAN pg_hba rule
if command -v pg_lsclusters >/dev/null 2>&1; then
    PG_VER="$(pg_lsclusters -h 2>/dev/null | awk 'NR==1 {print $1}' || true)"
    if [[ -n "${PG_VER}" ]]; then
        PG_CONF_DIR="/etc/postgresql/${PG_VER}/main"
        PG_TUNING="${PG_CONF_DIR}/conf.d/99-counts.conf"
        PG_HBA="${PG_CONF_DIR}/pg_hba.conf"

        if [[ -f "${PG_TUNING}" ]]; then
            echo "==> Removing PostgreSQL tuning file ${PG_TUNING}..."
            rm -f "${PG_TUNING}"
        fi

        if [[ -f "${PG_HBA}" ]] && grep -qE "^# Counts LAN access$|^host[[:space:]]+${DB_NAME}[[:space:]]+${DB_USER}[[:space:]]+" "${PG_HBA}"; then
            echo "==> Removing Counts LAN access rule(s) from ${PG_HBA}..."
            cp -a "${PG_HBA}" "${PG_HBA}.uninstall.bak"
            awk -v db="${DB_NAME}" -v usr="${DB_USER}" '
                $0 == "# Counts LAN access" { next }
                $1 == "host" && $2 == db && $3 == usr { next }
                { print }
            ' "${PG_HBA}.uninstall.bak" > "${PG_HBA}"
        fi

        if [[ "${DROP_DB}" -eq 1 ]] && systemctl is-active --quiet postgresql; then
            if confirm_action "PERMANENTLY DROP database '${DB_NAME}' and role '${DB_USER}'?"; then
                echo "==> Dropping database '${DB_NAME}' and user '${DB_USER}'..."
                su - postgres -c "psql -v ON_ERROR_STOP=1 -c \"SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '${DB_NAME}' AND pid <> pg_backend_pid();\"" >/dev/null 2>&1 || true
                su - postgres -c "dropdb --if-exists '${DB_NAME}'" || true
                su - postgres -c "psql -v ON_ERROR_STOP=1 -c \"DROP USER IF EXISTS \\\"${DB_USER}\\\";\"" || true
            fi
        fi

        if [[ "${REMOVE_POSTGRES}" -eq 0 ]]; then
            systemctl restart postgresql >/dev/null 2>&1 || true
        fi
    fi
fi

# 6. Optional destructive server backup & PostgreSQL package cleanup
if [[ "${PURGE_BACKUPS}" -eq 1 && -d "${BACKUP_DIR}" ]]; then
    if confirm_action "PERMANENTLY DELETE backup directory ${BACKUP_DIR}?"; then
        echo "==> Deleting ${BACKUP_DIR}..."
        rm -rf "${BACKUP_DIR}"
    fi
fi

if [[ "${REMOVE_POSTGRES}" -eq 1 ]]; then
    if confirm_action "Purge PostgreSQL server packages (postgresql*) via apt-get?"; then
        echo "==> Purging PostgreSQL packages..."
        systemctl stop postgresql >/dev/null 2>&1 || true
        export DEBIAN_FRONTEND=noninteractive
        apt-get purge -y 'postgresql*' || true
        apt-get autoremove -y || true
    fi
fi

echo
echo "=================================================================="
echo "  Counts Uninstall Complete (Linux)"
echo "=================================================================="
echo "  Removed:"
echo "    - Desktop app & launcher shortcut"
echo "    - Cron backup script (/etc/cron.d/counts-backup)"
echo "    - UFW 'Counts PostgreSQL LAN' rule & PostgreSQL tuning drop-in"
if [[ "${DROP_DB}" -eq 0 ]]; then
    echo "  Preserved:"
    echo "    - PostgreSQL database '${DB_NAME}' (pass --drop-db to delete)"
fi
if [[ "${PURGE_BACKUPS}" -eq 0 ]]; then
    echo "    - Backups in ${BACKUP_DIR} & ${APP_DIR}/backups (pass --purge-backups to delete)"
fi
echo "=================================================================="
