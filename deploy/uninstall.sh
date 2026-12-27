#!/usr/bin/env bash
# Tapiora uninstaller: stop services and remove unit; optionally purge data.
set -Eeuo pipefail

INSTALL_DIR="${TAPIORA_INSTALL_DIR:-/opt/tapiora}"
ENV_FILE="$INSTALL_DIR/.env"
UNIT_FILE="/etc/systemd/system/tapiora.service"
ASSUME_YES=0
PURGE=0

log()  { printf '[tapiora-uninstall] %s\n' "$*"; }
die()  { printf '[tapiora-uninstall] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<'EOF'
Usage: uninstall.sh [options]

Options:
  --yes, -y     Non-interactive mode
  --purge       Also delete /opt/tapiora (database, backups, configs, .env)
  --help, -h    Show this help

Without --purge, /opt/tapiora data and backups are preserved.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --yes|-y) ASSUME_YES=1 ;;
        --purge) PURGE=1 ;;
        --help|-h) usage; exit 0 ;;
        *) die "Unknown argument: $1 (use --help)" ;;
    esac
    shift
done

SUDO=""
if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
    command -v sudo >/dev/null 2>&1 || die "Run as root or install sudo"
    SUDO="sudo"
fi
as_root() { if [[ -n "$SUDO" ]]; then sudo "$@"; else "$@"; fi; }

if [[ "$ASSUME_YES" -ne 1 ]]; then
    read -r -p "Stop and uninstall Tapiora from ${INSTALL_DIR}? [y/N] " answer || true
    case "${answer:-}" in
        y|Y|yes|YES) ;;
        *) die "Cancelled" ;;
    esac
    if [[ "$PURGE" -ne 1 ]]; then
        read -r -p "Also delete data and backups in ${INSTALL_DIR}? [y/N] " purge_answer || true
        case "${purge_answer:-}" in
            y|Y|yes|YES) PURGE=1 ;;
        esac
    fi
fi

if command -v systemctl >/dev/null 2>&1; then
    if as_root systemctl list-unit-files tapiora.service >/dev/null 2>&1; then
        log "Disabling tapiora.service"
        as_root systemctl disable --now tapiora.service 2>/dev/null || true
    fi
    if [[ -f "$UNIT_FILE" ]]; then
        log "Removing ${UNIT_FILE}"
        as_root rm -f "$UNIT_FILE"
        as_root systemctl daemon-reload
    fi
fi

if [[ -f "$INSTALL_DIR/docker-compose.yml" ]] && command -v docker >/dev/null 2>&1; then
    log "Stopping compose project"
    as_root docker compose \
        --project-directory "$INSTALL_DIR" \
        -f "$INSTALL_DIR/docker-compose.yml" \
        --env-file "$ENV_FILE" down --remove-orphans 2>/dev/null || true
fi

if [[ "$PURGE" -eq 1 ]]; then
    log "Removing ${INSTALL_DIR} (including data, backups, .env)"
    as_root rm -rf "$INSTALL_DIR"
else
    # Clear installer resume state so a future install.sh run performs setup again
    # while preserving .env, data and backups.
    as_root rm -f "$INSTALL_DIR/.install-state.json"
    log "Data and backups preserved in ${INSTALL_DIR}"
    log "Remove manually when no longer needed: sudo rm -rf ${INSTALL_DIR}"
fi

log "Uninstall complete"
