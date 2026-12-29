# Lecturo on a VPS (Docker Compose)

A self-contained production stack for a single Linux VPS:

| Service | Role | Host exposure |
|---|---|---|
| `caddy` | Reverse proxy, automatic HTTPS (Let's Encrypt) | `80/tcp`, `443/tcp`, `443/udp` |
| `web` | Lecturo website (React Router SSR UI + API, Node 24) | private |
| `relay` | Lecturo Cloud relay (Rust, Axum) | private |
| `postgres` | Postgres 18 database + embedded migrations on web start | private |
| `seaweedfs` | S3-compatible object store for documents/crops/images | private |

Caddy routes `WEB_DOMAIN` → `web:8787` and `RELAY_DOMAIN` → `relay:8787`.
Data lives in named Docker volumes: `lecturo_postgres_data`,
`lecturo_seaweed_data`, `lecturo_relay_data`, plus Caddy's certificate volumes.

The `web` container serves the current Antiquarian Glass web UI; its theme
assets are bundled into the image (shared contract:
[`docs/design/antiquarian-glass.md`](../../docs/design/antiquarian-glass.md)).

## Prerequisites

- A Linux VPS (Debian/Ubuntu recommended; 2 vCPU / 4 GB RAM / 20+ GB disk is a
  comfortable starting point — first builds compile Node and Rust deps).
- A domain with **two DNS names** (for example `lecturo.example.com` and
  `relay.example.com`) whose A/AAAA records point at the VPS.
  - If using Cloudflare, set both records to **DNS only** (grey cloud) while
    Caddy obtains certificates, or otherwise ensure the HTTP-01 challenge
    reaches this server. You can enable proxying later with SSL/TLS mode
    **Full (strict)**.
- Ports `22/tcp`, `80/tcp`, `443/tcp`, `443/udp` open to the internet.
- Docker Engine + Compose plugin:

  ```sh
  curl -fsSL https://get.docker.com | sh
  sudo systemctl enable --now docker
  docker compose version
  ```

- An upstream OpenAI-compatible endpoint + API key + vision-capable model for
  the relay (`UPSTREAM_BASE_URL`, `UPSTREAM_API_KEY`, `UPSTREAM_MODEL`).

## 1. Firewall

```sh
sudo ufw allow 22/tcp
sudo ufw allow 80,443/tcp
sudo ufw allow 443/udp
sudo ufw enable
```

Do not expose Postgres (5432), SeaweedFS S3 (8333), or the app ports to the
host; only Caddy publishes ports in the Compose stack.

## 2. Get the repo and configure `.env`

```sh
sudo mkdir -p /opt/lecturo && sudo chown "$USER":"$USER" /opt/lecturo
git clone git@github.com:adipginting/lecturo.git /opt/lecturo
cd /opt/lecturo/deploy/vps

cp .env.example .env
chmod 600 .env
```

Edit `.env` and set:

- `WEB_DOMAIN`, `RELAY_DOMAIN`, `ACME_EMAIL` — your two DNS names and a real
  email for Let's Encrypt.
- `POSTGRES_PASSWORD`, `BLOB_ACCESS_KEY`, `BLOB_SECRET_KEY` — URL/env-safe random
  values, e.g. `openssl rand -hex 24`. (Keep Postgres password URL-safe since it
  is placed in `DATABASE_URL`.)
- `LECTURO_ENCRYPTION_KEY` — `openssl rand -base64 32`. This encrypts provider
  API keys and Calibre/Zotero secrets stored in Postgres; losing it makes those
  stored secrets unreadable. Back it up with `.env`.
- `UPSTREAM_BASE_URL`, `UPSTREAM_API_KEY`, `UPSTREAM_MODEL` — the relay's
  OpenAI-compatible upstream. Screenshot questions need a vision-capable model.
- Optional: `FREE_DAILY_REQUESTS` (50), `FREE_DAILY_TOKENS` (100000),
  `BLOB_BUCKET` (`lecturo`).

Never commit `.env`; it is gitignored.

## 3. Start the stack

```sh
./deploy.sh
```

`deploy.sh` validates the Compose config, builds the web and relay images on the
VPS, starts everything with `docker compose up -d --build --wait`, and prints
status. On first start the web container applies embedded Postgres migrations
and creates the S3 bucket; Caddy obtains TLS certificates for both domains.

To deploy prebuilt registry images instead of building on the VPS, set
`WEB_IMAGE` and `RELAY_IMAGE` in `.env` and run:

```sh
./deploy.sh --pull
```

## 4. Verify

```sh
cd /opt/lecturo/deploy/vps
docker compose --env-file .env ps

curl -fsS https://YOUR_WEB_DOMAIN/health
curl -fsS https://YOUR_RELAY_DOMAIN/health
curl -fsS https://YOUR_RELAY_DOMAIN/v1/models

# SSR page should return HTML:
curl -fsS https://YOUR_WEB_DOMAIN/login | head -5
```

- Open `https://YOUR_WEB_DOMAIN` and create an account.
- Point Android/Desktop **Lecturo Cloud** at `https://YOUR_RELAY_DOMAIN/v1`
  with no API key (the app sends its per-install device id). Web's
  server-side Lecturo Cloud provider uses `http://relay:8787/v1` inside the
  Compose network (`LECTURO_RELAY_URL` in Compose).
- Provider keys entered in the web UI are encrypted server-side; browser never
  receives them.

Caddy logs (`docker compose logs caddy`) show certificate issuance errors if DNS
is not pointing at the VPS or port 80 is blocked.

## Operations

### Logs and status

```sh
docker compose --env-file .env ps
docker compose --env-file .env logs -f --tail=200 web relay caddy
```

Web/relay startup fails fast with scoped messages (`database: ...`,
`migrate: ...`, `blob: ...`, `encryption key: ...`); check `web` logs first.
Containers use `restart: unless-stopped` and Docker log rotation (10 MB × 3).

### Update

```sh
cd /opt/lecturo
git pull --ff-only
cd deploy/vps
./backup.sh      # take a backup before upgrades
./deploy.sh
```

Updates rebuild images and recreate containers; Postgres migrations are
additive/idempotent and run automatically on web start. For rollback, check out
the previous commit (or pin previous `WEB_IMAGE`/`RELAY_IMAGE` tags) and rerun
`./deploy.sh` (or `./deploy.sh --pull`). Schema migrations are forward-only —
restore from backup if a rollback needs the old schema.

### Backups

```sh
cd /opt/lecturo/deploy/vps
./backup.sh
```

`backup.sh` writes `backups/lecturo-<UTC timestamp>.tar.gz` containing:

- `work-<timestamp>/postgres.dump` — `pg_dump -Fc` custom-format dump
- `work-<timestamp>/relay-quota.json` — per-device daily counters (if present)
- `work-<timestamp>/seaweedfs.tar.gz` — object store volume contents

It keeps 14 days by default (`BACKUP_KEEP_DAYS`). Schedule it via cron, e.g.:

```cron
15 3 * * * cd /opt/lecturo/deploy/vps && ./backup.sh >> /var/log/lecturo-backup.log 2>&1
```

Copy backups off the VPS (object storage/another host) as part of your routine.
`LECTURO_ENCRYPTION_KEY` and `.env` are not in the archive — store a secure
copy separately.

### Restore

```sh
cd /opt/lecturo/deploy/vps
STAMP=20260101T031500Z
mkdir -p restore
tar -xzf "backups/lecturo-$STAMP.tar.gz" -C restore
work="restore/work-$STAMP"

# Stop app writers, restore Postgres into a clean database:
docker compose --env-file .env stop web relay
docker compose --env-file .env exec -T postgres \
  sh -c 'dropdb -U "$POSTGRES_USER" --force --if-exists "$POSTGRES_DB" && createdb -U "$POSTGRES_USER" "$POSTGRES_DB"'
docker compose --env-file .env exec -T postgres \
  sh -c 'pg_restore -U "$POSTGRES_USER" -d "$POSTGRES_DB" --no-owner' < "$work/postgres.dump"

# Relay quota counters (optional):
docker compose --env-file .env cp "$work/relay-quota.json" relay:/data/relay-quota.json 2>/dev/null || true

# Object storage (if seaweedfs.tar.gz exists):
docker compose --env-file .env stop seaweedfs
docker run --rm -v lecturo_seaweed_data:/data -v "$PWD/$work:/backup:ro" alpine:3.20 \
  sh -c 'rm -rf /data/* && tar -xzf /backup/seaweedfs.tar.gz -C /data'
docker compose --env-file .env start seaweedfs

docker compose --env-file .env up -d --wait
```

After restoring, run `docker compose --env-file .env ps` and the curl checks
above.

### Secrets and key rotation

- Keep `.env` mode `600`, never commit it, and back up
  `LECTURO_ENCRYPTION_KEY` separately.
- Changing `LECTURO_ENCRYPTION_KEY` later makes existing encrypted provider /
  Calibre / Zotero credentials unreadable — rotate by re-entering those secrets
  in Settings after changing the key.
- Changing `POSTGRES_PASSWORD` in `.env` only affects initial database
  creation; update the role password in Postgres as well and keep
  `DATABASE_URL` consistent, or restore from backup.
- Changing `BLOB_ACCESS_KEY`/`BLOB_SECRET_KEY` requires recreating the
  `seaweedfs` container so its rendered config matches the web env; stored
  objects remain in the volume.

### Using Cloudflare R2 (or another S3 store) instead of SeaweedFS

The stack bundles SeaweedFS so a single VPS is self-contained. To use external
S3-compatible storage instead:

1. Set `BLOB_ENDPOINT`, `BLOB_ACCESS_KEY`, `BLOB_SECRET_KEY`, `BLOB_BUCKET`,
   `BLOB_REGION=auto`, `BLOB_USE_SSL=true`, `BLOB_VIRTUAL_HOST=true` in `.env`
   (see comments in `.env.example`).
2. Remove the `seaweedfs` service and the `web.depends_on.seaweedfs` /
   SeaweedFS health reference from `docker-compose.yml`.
3. Run `./deploy.sh`; the web server creates the bucket if missing and talks to
   R2 directly.

## Troubleshooting

- **Caddy certificate errors**: confirm both domains resolve to the VPS and
  port 80 is open; temporarily disable Cloudflare proxy (DNS-only) or use
  DNS-01 credentials. Check `docker compose logs caddy`.
- **Web exits on start**: `docker compose logs web` — usual causes are Postgres
  not ready/password mismatch, SeaweedFS not up, or invalid
  `LECTURO_ENCRYPTION_KEY` (must be 32 bytes base64/hex).
- **Relay exits on start**: required `UPSTREAM_*` missing, or invalid
  `RELAY_PORT`/limits; `docker compose logs relay`.
- **Disk usage**: Postgres/SeaweedFS grow with documents; inspect
  `docker system df` and `docker compose --env-file .env exec postgres psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "select pg_size_pretty(pg_database_size(current_database()));"`.
  Prune unused build images with `docker image prune -f`.

## CI/CD deployment over SSH

The VPS repo checkout is also the deployment target for both CI systems:
`git pull --ff-only` updates `deploy/vps/`, then `./deploy.sh --pull` pulls the
newly built images (from `WEB_IMAGE`/`RELAY_IMAGE`) and waits for health.

Prerequisites on the VPS:

- the repository cloned at `/opt/lecturo` (or set `VPS_APP_DIR`), with a deploy
  key or read access for `git pull`;
- the SSH deploy user can run `docker compose` (member of the `docker` group);
- `.env` exists at `deploy/vps/.env` (once created it stays on the VPS).

**GitHub Actions** (`.github/workflows/deploy.yml`, after CI on `main`):
builds and pushes both images to Docker Hub, then SSHes to the VPS and runs
`deploy.sh --pull` with the commit-tagged images. Configure repository secrets:

| Secret | Required | Notes |
|---|---|---|
| `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN` | yes | push access to both images |
| `VPS_HOST` | yes | VPS hostname or IP |
| `VPS_USER` | yes | SSH user that can run Docker Compose |
| `VPS_SSH_KEY` | yes | private key contents (PEM/OpenSSH) for that user |
| `VPS_PORT` | no | default `22` |
| `VPS_KNOWN_HOSTS` | no | `ssh-keyscan -H -p 22 HOST` output; if omitted the workflow uses `ssh-keyscan` |
| `VPS_APP_DIR` | no | default `/opt/lecturo` |

**GitLab CI** (`.gitlab-ci.yml` `deploy` job, after `build:web`/`build:relay` on
`main`): does the same with these CI/CD variables:

| Variable | Required | Notes |
|---|---|---|
| `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN` | yes | registry login/push |
| `VPS_HOST`, `VPS_USER`, `VPS_SSH_KEY` | yes | masked/protected as appropriate; key is literal private key contents |
| `VPS_PORT`, `VPS_KNOWN_HOSTS`, `VPS_APP_DIR` | no | same defaults as above |
