# Lecturo Web — build, test and run the fullstack React Router app.
#
# `make build` produces one deployable Node app: React Router's hybrid SSR
# bundle (`web/build/client` + `web/build/server`) and the production entry
# `web/build/server.mjs`. The API is served in-process, so there is no separate
# server to build or run.

WEB_DIR := web
PRETTIER_FILES := "src/**/*.{ts,tsx,scss}" vite.config.ts vitest.config.ts react-router.config.ts public/sw.js

.PHONY: all install dev build start run test typecheck lint format check clean

all: build

## Install dependencies (frozen lockfile; needs Node 24 + pnpm 12.4.2).
install:
	cd $(WEB_DIR) && pnpm install --frozen-lockfile

## Hybrid SSR development server on http://localhost:5173 (API in-process).
dev:
	cd $(WEB_DIR) && pnpm dev

## Build the client, SSR server and Node entry into web/build.
build:
	cd $(WEB_DIR) && pnpm install --frozen-lockfile && pnpm build

## Start the production server on LECTURO_ADDR (default :8787). Needs a built
## app, Postgres and, for uploads, an S3-compatible blob store:
##   docker compose up -d && make build && make run
start:
	cd $(WEB_DIR) && pnpm start

run: start

## Unit tests, plus the Postgres integration tests when TEST_DATABASE_URL is set.
test:
	cd $(WEB_DIR) && pnpm test

typecheck:
	cd $(WEB_DIR) && pnpm typecheck

## Prettier check + TypeScript check (the CI web job).
lint:
	cd $(WEB_DIR) && pnpm exec prettier --check $(PRETTIER_FILES) && pnpm typecheck

format:
	cd $(WEB_DIR) && pnpm exec prettier --write $(PRETTIER_FILES)

check: lint test build

clean:
	rm -rf $(WEB_DIR)/build $(WEB_DIR)/.react-router $(WEB_DIR)/dist
