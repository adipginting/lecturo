# Lecturo Web

Responsive web client for Lecturo — a PDF/EPUB reader where text selected while
reading becomes an excerpt on a draft (an unsent conversation), whose first
reply turns it into a conversation with that passage as its frozen context.

Monorepo:

- `api/` — `openapi.yaml`, the contract shared by the server and the web client.
- `web/` — fullstack React Router v8 framework-mode TypeScript app (React 19,
  Radix primitives, SCSS tokens): hybrid SSR UI plus the in-process REST/JSON +
  SSE server in `web/src/server/`.
- `docs/design/` — the responsive design: PNG exports and design tokens, taken
  from the Penpot `Lecturo` file, page `Lecturo Web`.

## Settled decisions

| Concern | Decision |
|---|---|
| Product role | Standalone web client with a server-side library (not a sync companion to the apps) |
| Users | Multi-user accounts, each private, no sharing in v1 |
| Reader | In-browser: pdf.js (PDF) + epubjs (EPUB; Readium-derived) |
| Responsive | One adaptive shell — compact <600, medium 600–1023, expanded ≥1024 |
| UI | React Router v8 framework mode + React 19 + Radix primitives, Antiquarian Glass theme over Penpot layout tokens; hybrid SSR served by the Node runtime |
| LLM keys | Server-side proxy; browser never holds a provider key |
| API | REST/JSON + OpenAPI, SSE for streaming |
| Data | Postgres + **S3-compatible BlobStore**: Cloudflare R2 (prod), SeaweedFS (local) |
| Auth | Email + password (Argon2id), httpOnly cookie sessions; OIDC later |
| Calibre/Zotero | Proxied server-side |
| PWA | Installable, app-shell caching, writes online-only |
| i18n | English only in this pass; the incomplete Indonesian switch was removed until fully translated |
| Deployment | Single Node 24 runtime (non-root Docker image): SSR + API in-process, Postgres + S3-compatible blob store |

## Server architecture

The server is TypeScript under `web/src/server/`, organized by domain and kept
independently testable:

```
web/src/server/
  api/          HTTP router, auth/CSRF middleware, one route table per feature
  identity/     users, sessions, password hashing, email/password validation
  documents/    PDF/EPUB byte sniffing, upload/URL import, positions, blob keys
  prompts/      prompts (twelve cap)
  provider/     provider catalogue, encrypted per-provider credentials, models
  chat/         conversations, messages, compaction, context budget
  llm/          streaming LLM clients (OpenAI-compatible, Anthropic) + SSE
  images/       screenshot image sniffing and storage
  servers/      Calibre/Zotero settings with encrypted secrets
  remote/       Calibre OPDS and Zotero proxying, search, download, provenance
  skills/       installed skills, marketplace catalogue, skill runs
  runtime.ts    composition root (config -> pool -> migrate -> blob -> secretbox)
  server.ts     production Node entry (build/server.mjs) and React Router SSR
```

Postgres migrations are embedded in `migrations.ts` (no SQL files at runtime).
The HTTP surface matches `api/openapi.yaml`; `web/src/server/README.md` has the
environment contract, auth behaviour, testing and the layout.

## Local development

```sh
cd lecturo-web && docker compose up -d          # Postgres :55433 + SeaweedFS S3 :8333
cd lecturo-web/web && pnpm install && pnpm dev  # http://localhost:5173, API in-process
```

Useful development environment variables (from `docker-compose.yaml`):

```sh
export DATABASE_URL="postgres://postgres:postgres@localhost:55433/lecturo?sslmode=disable"
export BLOB_ENDPOINT="localhost:8333"
export BLOB_ACCESS_KEY="any" BLOB_SECRET_KEY="any"
export BLOB_REGION="us-east-1"
export LECTURO_COOKIE_SECURE=false   # plain HTTP; default is true
```

In production the same `BlobStore` points at Cloudflare R2
(`BLOB_ENDPOINT="<accountid>.r2.cloudflarestorage.com"`, `BLOB_REGION="auto"`,
`BLOB_USE_SSL=true`, `BLOB_VIRTUAL_HOST=true`); bucket creation on start means
no manual bucket setup.

The web client needs Node 24 LTS and pnpm 12.4.2. `cd lecturo-web && make build`
installs, builds `web/build/{client,server}` and `web/build/server.mjs`; `make
test`, `make lint`, and `make run` wrap the same commands (see `web/README.md`
and `web/src/server/README.md`).

## Tests

```sh
cd lecturo-web/web
pnpm typecheck
pnpm test                 # unit tests; Postgres integration suites are skipped

# full suite against a throwaway Postgres 18
docker run --rm -d --name lecturo-test-pg \
  -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=lecturo \
  -p 55491:5432 postgres:18
TEST_DATABASE_URL="postgres://postgres:postgres@localhost:55491/lecturo?sslmode=disable" \
  pnpm test
```

`pnpm build` produces the production artifacts; `pnpm start` runs
`node build/server.mjs` on `LECTURO_ADDR` (default `:8787`).

Current verification (2026-12-30): `pnpm typecheck`, `pnpm test` (**674 passed,
20 skipped** without `TEST_DATABASE_URL`), `pnpm build`, and `pnpm format:check`
are green.

## Docker

For a complete production stack on a VPS (website + relay + Postgres +
SeaweedFS + Caddy automatic HTTPS + backups), see
[`deploy/vps/README.md`](../deploy/vps/README.md).

```sh
cd lecturo-web
docker build -f Dockerfile -t lecturo-web .
docker run --rm -p 8787:8787 \
  -e DATABASE_URL="postgres://postgres:postgres@host.docker.internal:55433/lecturo?sslmode=disable" \
  -e LECTURO_COOKIE_SECURE=false \
  -e BLOB_ENDPOINT="host.docker.internal:8333" \
  -e BLOB_ACCESS_KEY=any -e BLOB_SECRET_KEY=any -e BLOB_REGION=us-east-1 \
  -e LECTURO_ENCRYPTION_KEY="$(openssl rand -base64 32)" \
  lecturo-web
```

The image is a Node 24 slim multi-stage build: the builder installs with pnpm
and runs `pnpm build`; the runtime installs production dependencies only
(including native `@node-rs/argon2`), copies `build/`, runs as the non-root
`node` user, listens on `LECTURO_ADDR=:8787`, and starts with
`node build/server.mjs`. Migrations are embedded in the JS bundle, so the image
needs no SQL files or other server runtime. The build context is `lecturo-web/`.

## Web rewrite status

Stage 1 replaced the Angular UI with React Router v8 + React 19 against the
original standalone API and `api/openapi.yaml`. Stage 2 completed the cutover
now in the tree: the TypeScript server under `web/src/server/` serves all 40
API endpoints in-process, and the app runs hybrid SSR on Node. The pure
TypeScript shared rules live in `web/src/domain/` and run the canonical
`spec/fixtures` in Vitest (the TypeScript fixture runner promised by the spec).
Protected screens still guard in `clientLoader` (their SSR HTML is the root
hydration shell); `/login` and the API are server-rendered.

## Design

The UI uses **Antiquarian Glass** — glassmorphism over an old-book world of
leather-bound covers and aged parchment sheets (see the global
[`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md)).
The Web app is the canonical visual reference for the theme and uses real
`backdrop-filter`:

- **Theme layer:** `web/src/styles/glass.scss` and `_glass-mixins.scss` override
  the generated Material color tokens (the Penpot `tokens.scss` values are not
  hand-edited) and define the antiquarian palette, glass tiers, ambient desk
  backdrop, grain/vignette, light-first tokens and prepared dark tokens.
  Typography (Plus Jakarta Sans + Source Serif 4) and layout are unchanged.
- **Glass hierarchy:** dark leather-glass chrome (nav rail/top bars/floating
  selection pill), vellum-glass cards and docked chat panel, lamplit-vellum
  dialogs/sheets/menus, and solid aged parchment for reading page, inputs,
  code blocks, chat bubbles and scrolling rows. Blur is never applied to
  scrolling rows, bubbles, reading canvas or inputs.
- **Palette/actions:** parchment `#F4E8CF`/`#FBF3E2`/`#EAD9B4`, sepia ink
  `#2A1B12`, leather/oxblood/forest backdrop, wax-seal oxblood `#7A2E2A`
  primary actions with cream text, brass `#B5893F`/`#D9B46A` hairlines,
  focus rings and active chips, verdigris `#3F6350` secondary accent.
- **Motion/accessibility:** static grain/vignette backdrop, ~150ms
  hover/press/focus transitions honored only outside reduced motion; WCAG AA
  text contrast; solid fallbacks for `@supports not (backdrop-filter)`,
  `prefers-reduced-transparency`, `prefers-contrast` and `forced-colors`.
- **User control:** Settings → Appearance → **Glass effects** persists a
  reduced-transparency preference (`data-glass="reduced"`) that disables blur
  and translucency; no manual light/dark switcher ships in this pass (dark
  tokens are prepared).

**Hardening after the 2026-12-30 critique pass:** streaming appends to an open
conversation, conversation restoration through `?conversation=`, fit-width PDFs,
isolated per-conversation streams, explicit loading/error/sample states,
multiline chat composer with delivery states, accessible TOC/toolbar, keyboard
library/chat rows, provider drafts that cannot leak a key to another provider,
tabbed Settings with per-panel loading/retry, medium chat drawers, forced-colors
focus rings, coarse-pointer 44px targets, 16px compact inputs, and route-specific
document titles. The shared library/chat/settings flows use the same loading,
error and keyboard patterns.

The responsive layout still comes from the Penpot page `Lecturo Web` (boards
`W0`–`W7`) exported to `docs/design/`; layout/type tokens remain in
[`docs/design/tokens.json`](docs/design/tokens.json) and
[`docs/design/tokens.scss`](docs/design/tokens.scss).

Three breakpoints, one component system:

| | Compact 390 | Medium 834 | Expanded 1440 |
|---|---|---|---|
| Navigation | bottom nav | 80px rail | 248px rail + provider card |
| Library | single list | two-pane list/detail | card grid + FAB |
| Chat | full-screen sheet | right overlay | docked 400px panel |
| Reading | full width | 680px measure | 700px measure |

## License

[GNU Affero General Public License v3.0](../LICENSE) (AGPL-3.0-only).
