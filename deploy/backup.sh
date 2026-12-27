#!/bin/sh
# Tapiora PostgreSQL backup: pg_dump -Fc + rotation + optional rsync.
set -eu
umask 077

PGHOST="${PGHOST:-postgres}"
PGPORT="${PGPORT:-5432}"
PGDATABASE="${PGDATABASE:-tapiora}"
PGUSER="${PGUSER:-tapiora}"
BACKUP_DIR="${BACKUP_DIR:-/backups}"
BACKUP_KEEP="${BACKUP_KEEP:-14}"
BACKUP_REMOTE="${BACKUP_REMOTE:-}"

mkdir -p "$BACKUP_DIR"

timestamp="$(date -u +%Y%m%d_%H%M%S)"
target="$BACKUP_DIR/tapiora_${timestamp}.dump"
tmp_target="${target}.tmp"

echo "[backup] $(date -u +%FT%TZ) starting pg_dump of ${PGDATABASE} on ${PGHOST}"
pg_dump -Fc -h "$PGHOST" -p "$PGPORT" -U "$PGUSER" -d "$PGDATABASE" -f "$tmp_target"
mv "$tmp_target" "$target"
echo "[backup] dump written: $target"

count=0
for file in $(ls -1t "$BACKUP_DIR"/tapiora_*.dump 2>/dev/null || true); do
    count=$((count + 1))
    if [ "$count" -gt "$BACKUP_KEEP" ]; then
        echo "[backup] rotating out: $file"
        rm -f "$file"
    fi
done

if [ -n "$BACKUP_REMOTE" ]; then
    echo "[backup] syncing to remote: $BACKUP_REMOTE"
    rsync -a "$BACKUP_DIR/" "$BACKUP_REMOTE/"
fi

date -u +%FT%TZ > "$BACKUP_DIR/last_success"
echo "[backup] $(date -u +%FT%TZ) completed"
