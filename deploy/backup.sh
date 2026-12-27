#!/bin/sh
# Tapiora PostgreSQL backup: pg_dump -Fc, encryption, rotation, restore-drill and failure alert.
set -eu
umask 077

PGHOST="${PGHOST:-postgres}"
PGPORT="${PGPORT:-5432}"
PGDATABASE="${PGDATABASE:-tapiora}"
PGUSER="${PGUSER:-tapiora}"
BACKUP_DIR="${BACKUP_DIR:-/backups}"
BACKUP_KEEP="${BACKUP_KEEP:-14}"
BACKUP_REMOTE="${BACKUP_REMOTE:-}"
BACKUP_ENCRYPTION_KEY="${BACKUP_ENCRYPTION_KEY:-}"
BACKUP_ALERT_WEBHOOK="${BACKUP_ALERT_WEBHOOK:-}"
BACKUP_DRILL="${BACKUP_DRILL:-1}"

mkdir -p "$BACKUP_DIR"

timestamp="$(date -u +%Y%m%d_%H%M%S)"
base_target="$BACKUP_DIR/tapiora_${timestamp}.dump"
tmp_dump="${base_target}.tmp"
final_target="$base_target"
drill_db="tapiora_restore_check_$$"
drill_file=""

send_alert() {
    message="$1"
    echo "[backup] ERROR: $message" >&2
    printf '%s %s\n' "$(date -u +%FT%TZ)" "$message" > "$BACKUP_DIR/last_backup_error"
    if [ -n "$BACKUP_ALERT_WEBHOOK" ] && command -v curl >/dev/null 2>&1; then
        payload=$(printf '{"source":"tapiora","event":"backup.failed","text":"%s"}' "$message")
        curl -fsS -m 10 -H 'Content-Type: application/json' -d "$payload" "$BACKUP_ALERT_WEBHOOK" >/dev/null 2>&1 || true
    fi
}

cleanup() {
    rm -f "$tmp_dump" "${tmp_dump}.enc" "${base_target}.enc.tmp" "$drill_file" 2>/dev/null || true
    dropdb --if-exists -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" "$drill_db" >/dev/null 2>&1 || true
}

run_backup() {
    echo "[backup] $(date -u +%FT%TZ) starting pg_dump of ${PGDATABASE} on ${PGHOST}"
    pg_dump -Fc -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" -d "$PGDATABASE" -f "$tmp_dump" || return 1
    pg_restore --list "$tmp_dump" >/dev/null || return 1
    echo "[backup] dump verified: $tmp_dump"

    if [ -n "$BACKUP_ENCRYPTION_KEY" ]; then
        enc_tmp="${base_target}.enc.tmp"
        final_target="${base_target}.enc"
        if ! openssl enc -aes-256-cbc -salt -pbkdf2 -pass env:BACKUP_ENCRYPTION_KEY -in "$tmp_dump" -out "$enc_tmp"; then
            rm -f "$enc_tmp"
            echo "[backup] encryption failed" >&2
            return 1
        fi
        mv "$enc_tmp" "$final_target" || return 1
        rm -f "$tmp_dump"
        echo "[backup] encrypted dump written: $final_target"
    else
        mv "$tmp_dump" "$final_target" || return 1
        echo "[backup] unencrypted dump written (BACKUP_ENCRYPTION_KEY is empty): $final_target"
    fi
    chmod 600 "$final_target" || return 1

    if [ "$BACKUP_DRILL" = "1" ]; then
        echo "[backup] starting restore-drill into ${drill_db}"
        if [ -n "$BACKUP_ENCRYPTION_KEY" ]; then
            drill_file="${BACKUP_DIR}/.drill_${timestamp}.dump"
            if ! openssl enc -d -aes-256-cbc -salt -pbkdf2 -pass env:BACKUP_ENCRYPTION_KEY -in "$final_target" -out "$drill_file"; then
                echo "[backup] decrypt for restore-drill failed" >&2
                return 1
            fi
            restore_source="$drill_file"
        else
            restore_source="$final_target"
        fi
        dropdb --if-exists -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" "$drill_db" >/dev/null 2>&1 || true
        createdb -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" "$drill_db" || return 1
        pg_restore --no-owner --no-privileges -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" -d "$drill_db" "$restore_source" || return 1
        tables=$(psql -At -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" -d "$drill_db" -c "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public';") || return 1
        if [ "${tables:-0}" -lt 1 ]; then
            echo "[backup] restore-drill failed: no tables restored" >&2
            return 1
        fi
        dropdb --if-exists -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" "$drill_db" >/dev/null 2>&1 || true
        rm -f "$drill_file"
        drill_file=""
        date -u +%FT%TZ > "$BACKUP_DIR/last_restore_drill" || return 1
        echo "[backup] restore-drill succeeded (${tables} tables)"
    fi

    count=0
    for file in $(ls -1t "$BACKUP_DIR"/tapiora_*.dump* 2>/dev/null | grep -v '\.tmp$' || true); do
        count=$((count + 1))
        if [ "$count" -gt "$BACKUP_KEEP" ]; then
            echo "[backup] rotating out: $file"
            rm -f "$file"
        fi
    done

    if [ -n "$BACKUP_REMOTE" ]; then
        echo "[backup] syncing to remote: $BACKUP_REMOTE"
        rsync -a "$BACKUP_DIR/" "$BACKUP_REMOTE/" || return 1
    fi

    rm -f "$BACKUP_DIR/last_backup_error"
    date -u +%FT%TZ > "$BACKUP_DIR/last_success" || return 1
    echo "[backup] $(date -u +%FT%TZ) completed"
}

if run_backup; then
    exit 0
else
    status=$?
    cleanup
    send_alert "Tapiora backup failed on $(hostname) at $(date -u +%FT%TZ) (exit ${status})"
    exit "$status"
fi
