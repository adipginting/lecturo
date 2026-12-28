#!/usr/bin/env bash
# Back up Postgres, the relay quota file, and SeaweedFS object data into one
# tarball under deploy/vps/backups/. Run from cron or by hand.
#
# Env: BACKUP_DIR (default ./backups), BACKUP_KEEP_DAYS (default 14).
set -euo pipefail
umask 077
cd "$(dirname "$0")"

if [[ ! -f .env ]]; then
  echo "deploy/vps/.env is missing." >&2
  exit 1
fi

backup_root="${BACKUP_DIR:-$PWD/backups}"
keep_days="${BACKUP_KEEP_DAYS:-14}"
stamp="$(date -u +%Y%m%dT%H%M%SZ)"
work="$backup_root/work-$stamp"
archive="$backup_root/lecturo-$stamp.tar.gz"
mkdir -p "$work"

cleanup() { rm -rf "$work"; }
trap cleanup EXIT

# 1. Postgres custom-format dump (restore with pg_restore).
docker compose --env-file .env exec -T postgres \
  sh -c 'pg_dump -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Fc' > "$work/postgres.dump"

# 2. Relay daily quota counters (missing file is fine — it resets quotas).
docker compose --env-file .env cp relay:/data/relay-quota.json \
  "$work/relay-quota.json" >/dev/null 2>&1 || true

# 3. SeaweedFS object store volume (documents/crops/images).
volume="${COMPOSE_PROJECT_NAME:-lecturo}_seaweed_data"
if docker volume inspect "$volume" >/dev/null 2>&1; then
  docker run --rm \
    -v "$volume:/data:ro" \
    -v "$work:/backup" \
    alpine:3.20 tar -czf /backup/seaweedfs.tar.gz -C /data .
fi

tar -czf "$archive" -C "$backup_root" "work-$stamp"
echo "Backup written: $archive"

# Keep only recent backups.
find "$backup_root" -maxdepth 1 -name 'lecturo-*.tar.gz' -mtime +"$keep_days" -delete
