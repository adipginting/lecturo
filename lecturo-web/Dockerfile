# syntax=docker/dockerfile:1

# --- Build: install (with dev deps) and build the fullstack app -----------------
# `pnpm build` runs `react-router build` (build/client + build/server/index.js)
# and bundles the production entry src/server/server.ts -> build/server.mjs.
FROM node:24-slim AS builder
ENV COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    npm_config_manage_package_manager_versions=false
RUN npm install -g pnpm@12.4.2
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

# --- Runtime: Node 24 + production dependencies only ---------------------------
FROM node:24-slim AS runtime
ENV NODE_ENV=production \
    LECTURO_ADDR=:8787 \
    npm_config_manage_package_manager_versions=false
RUN npm install -g pnpm@12.4.2
WORKDIR /app
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
# Native @node-rs/argon2 resolves its prebuilt linux-x64-gnu/linux-arm64-gnu
# binary from node_modules, so it must be installed in this stage's OS/arch.
RUN pnpm install --frozen-lockfile --prod
COPY --from=builder /src/web/build ./build
# Migrations are embedded in the JS bundle; no SQL files are copied.
USER node
EXPOSE 8787
ENTRYPOINT ["node", "build/server.mjs"]
