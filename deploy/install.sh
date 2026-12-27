#!/usr/bin/env bash
# Tapiora installer — full install (steps 0-11) with resume state.
set -Eeuo pipefail

REPO="asmadeusx/tapiora"
INSTALL_DIR="${TAPIORA_INSTALL_DIR:-/opt/tapiora}"
STATE_FILE="$INSTALL_DIR/.install-state.json"
ENV_FILE="$INSTALL_DIR/.env"

TAG="${TAPIORA_VERSION:-v1.2.0}"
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
  --version=<tag>           Tapiora release tag (default: v1.2.0)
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

    case "$TAG" in
        v*) ;;
        *) TAG="v$TAG" ;;
    esac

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

compose() {
    as_root docker compose \
        --project-directory "$INSTALL_DIR" \
        -f "$INSTALL_DIR/docker-compose.yml" \
        --env-file "$ENV_FILE" "$@"
}

env_value() {
    local key="$1"
    as_root sed -n "s/^${key}=//p" "$ENV_FILE" 2>/dev/null | head -1 | tr -d '"'
}

site_host() {
    local addr host
    addr="$(env_value SITE_ADDR)"
    if [[ -z "$addr" ]]; then
        addr="${BASE_URL#*://}"
        addr="${addr%%/*}"
    else
        addr="${addr%%,*}"
        addr="${addr#*://}"
        addr="${addr%%/*}"
    fi
    host="${addr%%:*}"
    printf '%s' "$host"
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
        return 1
    fi
    log "step ${step} (${name}): starting"
    return 0
}

step_finish() {
    local step="$1" name="$2"
    state_mark "$step"
    log "step ${step} (${name}): done"
}

# --- Steps 0-4 ---

step0_preflight() {
    run_step 0 "preflight" || return 0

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
    run_step 1 "install Docker" || return 0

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
    run_step 2 "create directories" || return 0

    as_root mkdir -p \
        "$INSTALL_DIR" \
        "$INSTALL_DIR/data/postgres" \
        "$INSTALL_DIR/data/backups" \
        "$INSTALL_DIR/data/attachments" \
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
    run_step 3 "generate secrets and .env" || return 0

    if [[ -f "$ENV_FILE" ]]; then
        log ".env already exists — keeping existing secrets"
        if ! as_root grep -q '^BACKUP_ENCRYPTION_KEY=' "$ENV_FILE"; then
            local existing_backup_key
            existing_backup_key="$(generate_secret)"
            printf '\nBACKUP_ENCRYPTION_KEY=%s\nBACKUP_ALERT_WEBHOOK=\n' "$existing_backup_key" | as_root tee -a "$ENV_FILE" >/dev/null
        fi
        as_root chmod 600 "$ENV_FILE"
    else
        local host_part host_name site_addr password
        host_part="${BASE_URL#*://}"
        host_part="${host_part%%/*}"
        host_name="${host_part%%:*}"
        if [[ "$TLS_MODE" == "off" ]]; then
            site_addr="http://${host_name}"
        else
            site_addr="${host_name}"
        fi
        password="$(generate_secret)"
        [[ -n "$password" ]] || die "Failed to generate POSTGRES_PASSWORD"
        local backup_key
        backup_key="$(generate_secret)"
        [[ -n "$backup_key" ]] || die "Failed to generate BACKUP_ENCRYPTION_KEY"

        {
            printf '# Generated by Tapiora install.sh. Do not commit.\n'
            printf 'VERSION=%s\n' "$TAG"
            printf 'POSTGRES_PASSWORD=%s\n' "$password"
            printf 'BACKUP_ENCRYPTION_KEY=%s\n' "$backup_key"
            printf 'PUBLIC_BASE_URL=%s\n' "$BASE_URL"
            printf 'SITE_ADDR=%s\n' "$site_addr"
            printf 'DEFAULT_SNI=%s\n' "$host_name"
            printf 'BACKUP_CRON="0 3 * * *"\n'
            printf 'BACKUP_KEEP=14\n'
            printf 'BACKUP_REMOTE=\n'
            printf 'BACKUP_ALERT_WEBHOOK=\n'
            printf 'BACKUP_DRILL=1\n'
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
    run_step 4 "download configs" || return 0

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

# --- Steps 5-11 ---

step5_pull() {
    log "step 5 (pull images): starting"
    local attempt
    for attempt in 1 2 3; do
        if compose pull; then
            step_finish 5 "pull images"
            return 0
        fi
        if [[ "$attempt" -eq 3 ]]; then
            die "Failed to pull images after 3 attempts"
        fi
        warn "Image pull failed (attempt ${attempt}/3), retrying in 5s..."
        sleep 5
    done
}

wait_for() {
    local description="$1" attempts="$2"
    shift 2
    local i
    for ((i = 1; i <= attempts; i++)); do
        if "$@" >/dev/null 2>&1; then
            return 0
        fi
        sleep 2
    done
    die "Timed out waiting for ${description}"
}

step6_postgres() {
    run_step 6 "start postgres" || return 0
    compose up -d postgres
    wait_for "PostgreSQL readiness" 30 compose exec -T postgres pg_isready -U tapiora -d tapiora
    step_finish 6 "start postgres"
}

step7_backend() {
    run_step 7 "start backend" || return 0
    compose up -d backend
    wait_for "backend /healthz" 30 compose exec -T backend curl -fsS http://localhost:8080/healthz
    step_finish 7 "start backend"
}

step8_caddy() {
    run_step 8 "start caddy" || return 0
    compose up -d caddy
    local host
    host="$(site_host)"
    [[ -n "$host" ]] || die "Cannot determine SITE_ADDR host"
    if [[ "$TLS_MODE" == "off" ]]; then
        wait_for "Caddy HTTP healthcheck" 30 bash -c "curl -fsS --max-time 5 -H 'Host: ${host}' http://127.0.0.1/healthz"
    else
        wait_for "Caddy HTTPS healthcheck" 30 bash -c "curl -ksS --max-time 5 -H 'Host: ${host}' https://127.0.0.1/healthz"
    fi
    step_finish 8 "start caddy"
}

step9_backup() {
    run_step 9 "start backup" || return 0
    compose up -d backup
    step_finish 9 "start backup"
}

step10_systemd() {
    run_step 10 "install systemd unit" || return 0

    as_root tee /etc/systemd/system/tapiora.service >/dev/null <<EOF
[Unit]
Description=Tapiora asset management
Requires=docker.service
After=docker.service network-online.target
Wants=network-online.target

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=${INSTALL_DIR}
ExecStart=/usr/bin/docker compose --project-directory ${INSTALL_DIR} -f ${INSTALL_DIR}/docker-compose.yml --env-file ${ENV_FILE} up -d
ExecStop=/usr/bin/docker compose --project-directory ${INSTALL_DIR} -f ${INSTALL_DIR}/docker-compose.yml --env-file ${ENV_FILE} down
TimeoutStartSec=0

[Install]
WantedBy=multi-user.target
EOF

    as_root systemctl daemon-reload
    as_root systemctl enable --now tapiora.service
    as_root systemctl is-enabled --quiet tapiora.service || die "tapiora.service is not enabled"
    step_finish 10 "install systemd unit"
}

step11_summary() {
    if ! step_done 11; then
        log "step 11 (summary): starting"
        log "Tapiora installed successfully at ${BASE_URL}"
        log "Open ${BASE_URL} in a browser — the first-time setup wizard will start."
        log "Install directory: ${INSTALL_DIR}; release: ${TAG}"
        log "Systemd unit: tapiora.service (enabled)"
        step_finish 11 "summary"
    else
        log "step 11 (summary): already completed — skipping"
        log "Tapiora is available at ${BASE_URL}"
    fi
}

main() {
    parse_args "$@"
    init_sudo
    interactive_defaults

    log "Tapiora installer: steps 0-11. Install dir: ${INSTALL_DIR}, tag: ${TAG}"

    step0_preflight
    step1_docker
    step2_dirs
    step3_secrets
    step4_configs
    step5_pull
    step6_postgres
    step7_backend
    step8_caddy
    step9_backup
    step10_systemd
    step11_summary
}

main "$@"
