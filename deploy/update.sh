#!/usr/bin/env bash
# Tapiora updater: pull a release tag and refresh configs, static frontend and backend.
set -Eeuo pipefail

REPO="asmadeusx/tapiora"
INSTALL_DIR="${TAPIORA_INSTALL_DIR:-/opt/tapiora}"
ENV_FILE="$INSTALL_DIR/.env"
TAG="${TAPIORA_VERSION:-}"
ASSUME_YES=0

log()  { printf '[tapiora-update] %s\n' "$*"; }
warn() { printf '[tapiora-update] WARN: %s\n' "$*" >&2; }
die()  { printf '[tapiora-update] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<'EOF'
Usage: update.sh [options]

Updates an existing Tapiora installation to a release tag (or the tag in .env).

Options:
  --version=<tag>   Target release tag (e.g. v0.12.0)
  --yes, -y         Non-interactive mode
  --help, -h        Show this help
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version=*) TAG="${1#*=}" ;;
        --version) shift; [[ $# -gt 0 ]] || die "--version requires a value"; TAG="$1" ;;
        --yes|-y) ASSUME_YES=1 ;;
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

[[ -d "$INSTALL_DIR" ]] || die "Install directory not found: $INSTALL_DIR"
[[ -f "$ENV_FILE" ]] || die ".env not found: $ENV_FILE"
[[ -f "$INSTALL_DIR/docker-compose.yml" ]] || die "docker-compose.yml not found in $INSTALL_DIR"

if [[ -z "$TAG" ]]; then
    TAG="$(as_root sed -n 's/^VERSION=//p' "$ENV_FILE" | head -1 | tr -d '"')"
fi
[[ -n "$TAG" ]] || die "Cannot determine target version; pass --version=<tag>"
case "$TAG" in
    v*) ;;
    *) TAG="v$TAG" ;;
esac

if [[ "$ASSUME_YES" -ne 1 ]]; then
    read -r -p "Update Tapiora in ${INSTALL_DIR} to ${TAG}? [y/N] " answer || true
    case "${answer:-}" in
        y|Y|yes|YES) ;;
        *) die "Cancelled" ;;
    esac
fi

compose() {
    as_root docker compose \
        --project-directory "$INSTALL_DIR" \
        -f "$INSTALL_DIR/docker-compose.yml" \
        --env-file "$ENV_FILE" "$@"
}

log "Updating Tapiora to ${TAG} in ${INSTALL_DIR}"

# Pull the new backend image before touching configs/static so a failed pull
# leaves the running installation intact. Retry transient registry/network errors.
for attempt in 1 2 3; do
    log "Pulling backend image (attempt ${attempt})"
    if as_root docker pull "ghcr.io/asmadeusx/tapiora-backend:${TAG}"; then
        break
    fi
    if [[ "$attempt" -eq 3 ]]; then
        die "Failed to pull backend image for ${TAG}"
    fi
    warn "Pull failed, retrying in 5s..."
    sleep 5
done

raw_base="https://raw.githubusercontent.com/${REPO}/${TAG}/deploy"
for file in docker-compose.yml Caddyfile backup.sh; do
    log "Downloading ${file} (${TAG})"
    as_root curl -fsSL "${raw_base}/${file}" -o "${INSTALL_DIR}/${file}.tmp"
    [[ -s "${INSTALL_DIR}/${file}.tmp" ]] || die "Downloaded ${file} is empty"
done

log "Downloading frontend static bundle (${TAG})"
as_root curl -fsSL "https://github.com/${REPO}/releases/download/${TAG}/tapiora-frontend.tar.gz" \
    -o "${INSTALL_DIR}/frontend.tar.gz"
as_root rm -rf "${INSTALL_DIR}/static.new"
as_root mkdir -p "${INSTALL_DIR}/static.new"
as_root tar -xzf "${INSTALL_DIR}/frontend.tar.gz" -C "${INSTALL_DIR}/static.new"
as_root rm -f "${INSTALL_DIR}/frontend.tar.gz"

# All downloads succeeded; commit the new release.
as_root mkdir -p "${INSTALL_DIR}/data/attachments" "${INSTALL_DIR}/data/backups"
if ! as_root grep -q '^BACKUP_ENCRYPTION_KEY=' "$ENV_FILE"; then
    backup_key="$(as_root openssl rand -hex 24 2>/dev/null || true)"
    if [[ -z "$backup_key" ]]; then
        backup_key="$(as_root sh -c "LC_ALL=C tr -dc 'a-f0-9' < /dev/urandom | head -c 48" || true)"
    fi
    [[ -n "$backup_key" ]] || die "Failed to generate BACKUP_ENCRYPTION_KEY"
    printf '\nBACKUP_ENCRYPTION_KEY=%s\nBACKUP_ALERT_WEBHOOK=\nBACKUP_DRILL=1\n' "$backup_key" | as_root tee -a "$ENV_FILE" >/dev/null
    as_root chmod 600 "$ENV_FILE"
fi
as_root sed -i "s/^VERSION=.*/VERSION=${TAG}/" "$ENV_FILE"
for file in docker-compose.yml Caddyfile backup.sh; do
    as_root mv "${INSTALL_DIR}/${file}.tmp" "${INSTALL_DIR}/${file}"
done
as_root chmod 755 "$INSTALL_DIR/backup.sh"

# Replace static content in place to preserve the directory inode used by Caddy's bind mount.
as_root sh -c "find '${INSTALL_DIR}/static' -mindepth 1 -delete"
as_root cp -a "${INSTALL_DIR}/static.new/." "${INSTALL_DIR}/static/"
as_root rm -rf "${INSTALL_DIR}/static.new"
as_root chmod -R a+rX "${INSTALL_DIR}/static"

log "Recreating containers"
compose up -d
# Reload config changes (Caddyfile/static) as well.
compose up -d --force-recreate caddy

log "Waiting for backend health"
for ((i = 1; i <= 30; i++)); do
    if compose exec -T backend curl -fsS http://localhost:8080/healthz >/dev/null 2>&1; then
        log "Update complete: ${TAG}"
        log "Site: $(as_root sed -n 's/^PUBLIC_BASE_URL=//p' "$ENV_FILE" | head -1)"
        exit 0
    fi
    sleep 2
done
die "Backend did not become healthy after update"
