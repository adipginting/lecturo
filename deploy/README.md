# Lecturo deployment

Production deployment runs as a self-contained **Docker Compose stack on a
single VPS**. See [`vps/README.md`](vps/README.md):

- `caddy` — automatic HTTPS reverse proxy and SSE-friendly routing
- `web` — fullstack React Router site + API (Node 24)
- `relay` — Rust Lecturo Cloud relay
- `postgres` — Postgres 18 with embedded migrations
- `seaweedfs` — S3-compatible object storage for documents and images

The guide covers DNS, firewall, `.env` secrets, first deploy, verification,
updates/rollback, backups/restore, CI/CD SSH deployment, key rotation, and
using external S3/R2 instead of SeaweedFS.
