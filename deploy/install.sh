#!/usr/bin/env bash
# Tapiora installer — Slice 0: preflight, Docker, dirs, secrets, configs (steps 0-4) + resume.
# Steps 5-11 (containers startup, systemd unit) are added in Slice 10.
set -Eeuo pipefail

REPO="asmadeusx/tapiora"
INSTALL_DIR="${TAPIORA_INSTALL_DIR:-/opt/tapiora}"
STATE_FILE="$INSTALL_DIR/.install-state.json"
ENV_FILE="$INSTALL_DIR/.env"

TAG="v0.1.0"
BASE_URL=""
TLS_MODE="internal"
ASSUME_YES=0

log()  { printf '[tapiora] %s\n' "$*"; }
warn() { printf '[tapiora] WARN: %s\n' "$*" >&2; }
die()  { printf '[tapiora] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<'EOF'
Usage: install.sh [options]

Options:
  --yes, -y                 Non-interactive mode (use defaults)
  --base-url=<url>          Public base URL (e.g. https://tapiora.office)
  --version=<tag>           Tapiora release tag (default: v0.1.0)
  --tls=internal|off        TLS mode: internal CA (default) or off
  --help, -h                Show this help
EOF
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --yes|-y) ASSUME_YES=1 ;;
            --base-url=*) BASE_URL="${1#*=}" ;;
            --base-url) shift; [[ $# -gt 0 ]] || die "--base-url requires a value"; BASE_URL="$1" ;;
            --version=*) TAG="${1#*=}" ;;
            --version) shift; [[ $# -gt 0 ]] || die "--version requires a value"; TAG="$1" ;;
            --tls=*) TLS_MODE="${1#*=}" ;;
            --tls) shift; [[ $# -gt 0 ]] || die "--tls requires a value"; TLS_MODE="$1" ;;
            --help|-h) usage; exit 0 ;;
            *) die "Unknown argument: $1 (use --help)" ;;
        esac
        shift
    done

    case "$TLS_MODE" in
        internal|off) ;;
        *) die "--tls must be 'internal' or 'off'" ;;
    esac
}

SUDO=""
init_sudo() {
    if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
        command -v sudo >/dev/null 2>&1 || die "Run as root or install sudo"
        SUDO="sudo"
    fi
}

as_root() {
    if [[ -n "$SUDO" ]]; then sudo "$@"; else "$@"; fi
}

interactive_defaults() {
    if [[ "$ASSUME_YES" -eq 1 ]]; then
        : "${BASE_URL:=https://tapiora.office}"
    elif [[ -z "$BASE_URL" ]]; then
        local default_url="https://tapiora.office"
        read -r -p "Public base URL [$default_url]: " BASE_URL || true
        BASE_URL="${BASE_URL:-$default_url}"
    fi
    if [[ "$BASE_URL" != http://* && "$BASE_URL" != https://* ]]; then
        if [[ "$TLS_MODE" == "off" ]]; then BASE_URL="http://$BASE_URL"; else BASE_URL="https://$BASE_URL"; fi
    fi
    [[ -n "$BASE_URL" ]] || die "Base URL must not be empty"
}

# --- Resume state (.install-state.json, atomic tmp+mv) ---

state_completed_list() {
    if [[ -f "$STATE_FILE" ]]; then
        sed -n 's/.*"completed"[[:space:]]*:[[:space:]]*\[\([^]]*\)\].*/\1/p' "$STATE_FILE" | tr -d ' '
    fi
}

step_done() {
    local step="$1" list
    list="$(state_completed_list || true)"
    case ",${list}," in
        *",${step},"*) return 0 ;;
        *) return 1 ;;
    esac
}

state_mark() {
    local step="$1" list tmp
    list="$(state_completed_list || true)"
    case ",${list}," in
        *",${step},"*) ;;
        *) list="${list:+$list,}${step}" ;;
    esac
    as_root mkdir -p "$(dirname "$STATE_FILE")"
    tmp="${STATE_FILE}.tmp"
    printf '{"completed":[%s],"updated_at":"%s"}\n' "$list" "$(date -u +%FT%TZ)" | as_root tee "$tmp" >/dev/null
    as_root mv "$tmp" "$STATE_FILE"
}

run_step() {
    local step="$1" name="$2"
    if step_done "$step"; then
        log "step ${step} (${name}): already completed — skipping"
        return 0
    fi
    log "step ${step} (${name}): starting"
}

step_finish() {
    local step="$1" name="$2"
    state_mark "$step"
    log "step ${step} (${name}): done"
}

# --- Steps ---

step0_preflight() {
    run_step 0 "preflight"

    [[ -r /etc/os-release ]] || die "Cannot detect OS (/etc/os-release missing)"
    # shellcheck disable=SC1091
    . /etc/os-release
    local os_id="${ID:-}" os_like="${ID_LIKE:-}"
    if [[ "$os_id" != "debian" && "$os_id" != "ubuntu" && "$os_like" != *debian* ]]; then
        die "Unsupported OS: ${PRETTY_NAME:-$os_id}. Debian/Ubuntu required."
    fi

    local arch
    arch="$(uname -m)"
    case "$arch" in
        x86_64|amd64|aarch64|arm64) ;;
        *) die "Unsupported architecture: $arch (amd64/arm64 required)" ;;
    esac

    command -v curl >/dev/null 2>&1 || die "curl is required"
    command -v tar >/dev/null 2>&1 || die "tar is required"

    local avail_kb
    avail_kb="$(df -Pk /opt / 2>/dev/null | awk 'NR==2 {print $4}')"
    if [[ -n "$avail_kb" && "$avail_kb" -lt 5242880 ]]; then
        die "Not enough disk space on /opt (need at least 5 GB)"
    fi

    local mem_kb
    mem_kb="$(awk '/MemTotal/ {print $2}' /proc/meminfo 2>/dev/null || echo 0)"
    if [[ "${mem_kb:-0}" -lt 2097152 ]]; then
        die "Not enough RAM (need at least 2 GB)"
    fi

    if command -v ss >/dev/null 2>&1; then
        if ss -ltnH 2>/dev/null | awk '{print $4}' | grep -Eq ':(80|443)$'; then
            die "Ports 80/443 are already in use"
        fi
    else
        warn "ss not found — skipping port check"
    fi

    curl -sS --max-time 10 -o /dev/null https://ghcr.io || die "No internet access to ghcr.io"
    curl -sS --max-time 10 -o /dev/null https://github.com || die "No internet access to github.com"

    step_finish 0 "preflight"
}

step1_docker() {
    run_step 1 "install Docker"

    if command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
        log "Docker with Compose plugin already installed"
    else
        log "Installing Docker via get.docker.com"
        curl -fsSL https://get.docker.com | as_root sh
        if command -v systemctl >/dev/null 2>&1; then
            as_root systemctl enable --now docker
        fi
        as_root docker compose version >/dev/null 2>&1 || die "docker compose is not available after install"
    fi

    step_finish 1 "install Docker"
}

step2_dirs() {
    run_step 2 "create directories"

    as_root mkdir -p \
        "$INSTALL_DIR" \
        "$INSTALL_DIR/data/postgres" \
        "$INSTALL_DIR/data/backups" \
        "$INSTALL_DIR/static" \
        "$INSTALL_DIR/caddy_data" \
        "$INSTALL_DIR/caddy_config" \
        "$INSTALL_DIR/ssh"
    as_root chmod 700 "$INSTALL_DIR/ssh"

    step_finish 2 "create directories"
}

generate_secret() {
    if command -v openssl >/dev/null 2>&1; then
        openssl rand -hex 24
    else
        LC_ALL=C tr -dc 'a-f0-9' < /dev/urandom | head -c 48 || true
    fi
}

step3_secrets() {
    run_step 3 "generate secrets and .env"

    if [[ -f "$ENV_FILE" ]]; then
        log ".env already exists — keeping existing secrets"
        as_root chmod 600 "$ENV_FILE"
    else
        local host_part site_addr password
        host_part="${BASE_URL#*://}"
        host_part="${host_part%%/*}"
        if [[ "$TLS_MODE" == "off" ]]; then
            site_addr="http://${host_part}"
        else
            site_addr="${host_part}"
        fi
        password="$(generate_secret)"
        [[ -n "$password" ]] || die "Failed to generate POSTGRES_PASSWORD"

        {
            printf '# Generated by Tapiora install.sh. Do not commit.\n'
            printf 'VERSION=%s\n' "$TAG"
            printf 'POSTGRES_PASSWORD=%s\n' "$password"
            printf 'PUBLIC_BASE_URL=%s\n' "$BASE_URL"
            printf 'SITE_ADDR=%s\n' "$site_addr"
            printf 'DEFAULT_SNI=%s\n' "$host_part"
            printf 'BACKUP_CRON="0 3 * * *"\n'
            printf 'BACKUP_KEEP=14\n'
            printf 'BACKUP_REMOTE=\n'
            printf 'RUST_LOG=info,sqlx=warn\n'
            printf 'LOG_FORMAT=json\n'
        } | as_root tee "${ENV_FILE}.tmp" >/dev/null

        as_root chmod 600 "${ENV_FILE}.tmp"
        as_root mv "${ENV_FILE}.tmp" "$ENV_FILE"
        log "Generated ${ENV_FILE} (chmod 600)"
    fi

    step_finish 3 "generate secrets and .env"
}

step4_configs() {
    run_step 4 "download configs"

    local raw_base="https://raw.githubusercontent.com/${REPO}/${TAG}/deploy"
    local file url
    for file in docker-compose.yml Caddyfile backup.sh; do
        url="${raw_base}/${file}"
        log "Downloading ${url}"
        as_root curl -fsSL "$url" -o "${INSTALL_DIR}/${file}.tmp"
        [[ -s "${INSTALL_DIR}/${file}.tmp" ]] || die "Downloaded ${file} is empty"
        as_root mv "${INSTALL_DIR}/${file}.tmp" "${INSTALL_DIR}/${file}"
    done
    as_root chmod 755 "$INSTALL_DIR/backup.sh"

    if [[ "$TLS_MODE" == "off" ]]; then
        as_root sed -i '/^[[:space:]]*tls internal[[:space:]]*$/d' "$INSTALL_DIR/Caddyfile"
        log "TLS mode: off — internal CA directive removed from Caddyfile"
    else
        log "TLS mode: internal CA"
    fi

    local static_archive="${INSTALL_DIR}/frontend.tar.gz"
    if as_root curl -fsSL "https://github.com/${REPO}/releases/download/${TAG}/tapiora-frontend.tar.gz" -o "$static_archive" 2>/dev/null; then
        as_root tar -xzf "$static_archive" -C "$INSTALL_DIR/static"
        as_root rm -f "$static_archive"
        log "Downloaded frontend static bundle (${TAG})"
    else
        as_root rm -f "$static_archive"
        printf '<!doctype html><html lang="ru"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Tapiora</title></head><body><h1>Hello, Tapiora</h1></body></html>\n' \
            | as_root tee "$INSTALL_DIR/static/index.html" >/dev/null
        warn "Frontend bundle not found for ${TAG} — placeholder page installed"
    fi

    log "Configs downloaded for ${TAG} (version pinned in .env)"
    step_finish 4 "download configs"
}

main() {
    parse_args "$@"
    init_sudo
    interactive_defaults

    state_completed_list >/dev/null 2>&1 || true

    log "Tapiora installer (Slice 0: steps 0-4). Install dir: ${INSTALL_DIR}, tag: ${TAG}"
    step0_preflight
    step1_docker
    step2_dirs
    step3_secrets
    step4_configs

    log "Steps 0-4 completed. Resume state: ${STATE_FILE}"
    log "Container startup (steps 5-11) will be added in Slice 10."
    log "Base URL: ${BASE_URL}"
}

main "$@"
