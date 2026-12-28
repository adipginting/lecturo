#!/usr/bin/env bash
# Build and roll out the Lecturo VPS Docker stack.
# Run from deploy/vps after creating .env (see README.md).
set -euo pipefail
cd "$(dirname "$0")"

if [[ ! -f .env ]]; then
  echo "deploy/vps/.env is missing. Copy .env.example to .env and fill it in." >&2
  exit 1
fi

if [[ "${1:-}" == "--pull" ]]; then
  # Pull prebuilt images instead of building on the VPS. Requires WEB_IMAGE
  # and RELAY_IMAGE to be set to pullable tags.
  docker compose --env-file .env pull
  docker compose --env-file .env up -d --remove-orphans --wait --wait-timeout 180
else
  docker compose --env-file .env up -d --build --remove-orphans --wait --wait-timeout 180
fi

docker compose --env-file .env ps
