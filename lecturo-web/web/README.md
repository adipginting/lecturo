# Lecturo Web client

The responsive web client, built with **React Router v8** in framework mode,
**React 19.3**, TypeScript, Vite, Radix primitives, and the **Antiquarian
Glass** theme over the original Lecturo layout tokens. The app is **fullstack**:
the Node server renders the UI (hybrid SSR) and serves `/api/v1/*` in-process
from `src/server/`.

## Requirements

- Node 24 LTS (`engines.node >= 24`)
- pnpm 12.4.2 (pinned through `packageManager`; `corepack enable` activates it)
- Postgres 18 for the API (optional for `/health` and `/login`; see
  [`src/server/README.md`](src/server/README.md) for the environment table)

## Commands

```sh
pnpm install
pnpm dev          # http://localhost:5173; SSR + API in-process
pnpm build        # build/client + build/server/index.js + build/server.mjs
pnpm start        # node build/server.mjs (LECTURO_ADDR, default :8787)
pnpm test         # Vitest; 674 pass / 20 skipped without TEST_DATABASE_URL
pnpm typecheck    # react-router typegen && tsc --noEmit
pnpm format:check # Prettier for src plus the build/test configs
pnpm api:types    # regenerate src/core/api-schema.d.ts from ../api/openapi.yaml
```

`pnpm dev` needs no separate API process or Vite proxy. Point it at the local
services from `../docker-compose.yaml` (Postgres on `:55433`, SeaweedFS S3 on
`:8333`):

```sh
export DATABASE_URL="postgres://postgres:postgres@localhost:55433/lecturo?sslmode=disable"
export LECTURO_COOKIE_SECURE=false        # plain HTTP; default is true
pnpm dev
```

Without `DATABASE_URL`, `/health` and the SSR pages still work and the auth
routes return 503. Blob uploads need `BLOB_ENDPOINT` (and credentials) set.

Integration tests run against a throwaway Postgres 18; when
`TEST_DATABASE_URL` is set Vitest runs test files sequentially because they
share the database:

```sh
docker run --rm -d --name lecturo-test-pg \
  -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=lecturo \
  -p 55491:5432 postgres:18
TEST_DATABASE_URL="postgres://postgres:postgres@localhost:55491/lecturo?sslmode=disable" \
  pnpm test
```

## Where things live

- `src/root.tsx`, `src/routes.ts`, `src/routes/` — React Router framework
  conventions; `appDirectory` is `src`. `src/routes/api.ts` is the dev resource
  route that hands `/api/*` and `/health` to the in-process handler.
- `src/server/` — the TypeScript server: router and route modules
  (`api/`), identity/sessions, documents, prompts, provider/LLM/chat, images,
  servers, remote libraries, skills, embedded migrations, blob store, and the
  production Node entry `server.ts` (bundled to `build/server.mjs`). See
  [`src/server/README.md`](src/server/README.md).
- `src/domain/` — pure TypeScript shared domain rules (context budget,
  conversation titles, providers, vision, skills, message roles, UUIDv7, import
  sniffing, error envelope), no framework or transport imports. Its tests load
  the canonical fixtures from the repository-root `spec/fixtures/`.
- `src/core/` — typed OpenAPI client (`api.ts`, generated `api-schema.d.ts`),
  SSE parsing, session store, auth guard, i18n, window classes, math/KaTeX,
  `glass.ts` (persisted transparency preference), and safe browser storage.
- `src/screens/` — login, library, reader, chats, settings.
- `src/components/chat-panel/` — streaming chat panel (optimistic user turn,
  SSE, prompt chips, Markdown subset, KaTeX rendering); `confirm-dialog.tsx`
  provides the shared destructive-action confirmation.
- `src/shell/` — responsive shell: compact bottom navigation, medium rail,
  expanded rail with provider card. Protected screens guard in `clientLoader`.
- `src/styles/tokens.scss` + `src/styles.scss` — the Penpot-derived layout/type
  tokens and shared visual primitives, with `glass.scss` + `_glass-mixins.scss`
  overriding the Material colour tokens for Antiquarian Glass (tiers, desk
  backdrop, grain/vignette, reduced-transparency and forced-colors fallbacks).
  Radix replaces Angular Material for dialogs, tabs, and radio groups; no
  Tailwind/MUI/shadcn is used.
- `public/` — PWA manifest, icons, and the app-shell service worker (`sw.js`).

`../api/openapi.yaml` is the HTTP contract; keys never leave the server.
`../Dockerfile` builds the production Node image (builder runs `pnpm build`,
runtime installs production dependencies and starts `node build/server.mjs`).
`cd .. && make build|test|lint|run` wraps the same commands.
