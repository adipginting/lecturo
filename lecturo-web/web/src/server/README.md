# Lecturo Web server (TypeScript)

The React Router v8 app in `lecturo-web/web` is fullstack: the UI is rendered
by a Node server and `/api/v1/*` is served in-process. This directory is the
server: Postgres persistence (embedded migrations), cookie sessions with CSRF,
Argon2id passwords, an S3-compatible blob store, the streaming LLM proxy, and
the 40 REST endpoints described by `lecturo-web/api/openapi.yaml`.

The browser UI's current visual system is Antiquarian Glass; see
[`docs/design/antiquarian-glass.md`](../../../../docs/design/antiquarian-glass.md)
and [`web/README.md`](../../README.md). This server README covers the transport,
persistence and API contract only.

## Run

Development (hybrid SSR + in-process API; no `/api` proxy or separate server):

```sh
cd lecturo-web/web
pnpm install

# optional; without it /health works and auth routes return 503
export DATABASE_URL="postgres://postgres:postgres@localhost:55433/lecturo?sslmode=disable"
export LECTURO_COOKIE_SECURE=false        # plain HTTP dev; default is true
pnpm dev                                  # http://localhost:5173
```

In dev, the API is the React Router resource route `src/routes/api.ts`. The
runtime (config, pool, migrations, blob bucket, secretbox) is created lazily on
the first API request, and migrations run then.
`pnpm dev --port 15173` works; use `http://localhost:<port>` (Vite may bind
IPv6 `::1`).

Production:

```sh
cd lecturo-web/web
pnpm build            # react-router build (build/client + build/server/index.js)
                      # + esbuild entry -> build/server.mjs
export DATABASE_URL="postgres://postgres:postgres@localhost:55433/lecturo?sslmode=disable"
export LECTURO_ADDR=":8787"               # default
export LECTURO_COOKIE_SECURE=true         # default; set false for plain HTTP
# optional: BLOB_*, LECTURO_ENCRYPTION_KEY, LECTURO_RELAY_URL, LECTURO_ZOTERO_BASE_URL
pnpm start                                # node build/server.mjs
```

`pnpm start` fails fast with scoped messages (`database: ...`, `migrate: ...`,
`blob: ...`, `encryption key: ...`). It listens on `LECTURO_ADDR` (`:port` or
`host:port`, IPv6 as `[::1]:port`), applies embedded migrations when
`DATABASE_URL` is set, ensures the blob bucket, and serves:

- `/api/v1/*` and `/health` through `handleApi` (startup context, one pool);
- `build/client` static files with long-lived caching for `/assets/*`;
- everything else through React Router SSR (`createRequestListener`).

No environment is needed for `/health` or the SSR pages. Without
`DATABASE_URL`, `/api/v1/auth/register` and `/api/v1/auth/login` return 503
`internal_error` "The database is not configured.".

Tests:

```sh
pnpm typecheck
pnpm test

# integration tests against a throwaway Postgres 18
docker run --rm -d --name lecturo-test-pg \
  -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=lecturo \
  -p 55491:5432 postgres:18
TEST_DATABASE_URL="postgres://postgres:postgres@localhost:55491/lecturo?sslmode=disable" \
  pnpm test
```

When `TEST_DATABASE_URL` is unset the four Postgres integration suites are
skipped. When it is set, Vitest runs test files sequentially so the suites
that share the throwaway database cannot race each other.

## Environment

| Variable                             | Default                  | Notes                                                        |
| ------------------------------------ | ------------------------ | ------------------------------------------------------------ |
| `DATABASE_URL`                       | unset                    | no DB: health only, DB routes 503                            |
| `LECTURO_ADDR`                       | `:8787`                  | `:port` or `host:port`                                       |
| `BLOB_ENDPOINT`                      | unset                    | S3-compatible endpoint without scheme, e.g. `localhost:8333` |
| `BLOB_ACCESS_KEY`, `BLOB_SECRET_KEY` | empty                    | static credentials                                           |
| `BLOB_BUCKET`                        | `lecturo`                | created on start if missing                                  |
| `BLOB_REGION`                        | `auto`                   |                                                              |
| `BLOB_USE_SSL`                       | `false`                  | only the literal `true` enables                              |
| `BLOB_VIRTUAL_HOST`                  | `false`                  | virtual-hosted vs path-style (R2)                            |
| `LECTURO_ENCRYPTION_KEY`             | unset                    | 32 bytes base64 (std/raw) or hex; invalid fails start        |
| `LECTURO_COOKIE_SECURE`              | `true`                   | only the literal `false` disables Secure cookies             |
| `LECTURO_RELAY_URL`                  | empty                    | trailing slashes trimmed (Lecturo Cloud base URL)            |
| `LECTURO_ZOTERO_BASE_URL`            | `https://api.zotero.org` | trailing slashes trimmed                                     |

## Layout

```
src/server/
  config.ts           env parsing (Config, ConfigError, loadConfig, parseListenAddress)
  db.ts               pg Pool helpers: createPool/openPool/pingPool/getPool/setPool
  migrate.ts          migrate(pool, migrations?): schema_migrations, filename order, tx per file
  migrations.ts       the full schema embedded as a TS template string
  secretbox.ts        AES-256-GCM sealed credentials (nonce||ct||tag), ParseKey
  passwords.ts        Argon2id PHC ($argon2id$v=19$m=65536,t=1,p=4$...) hash/verify
  blob.ts             BlobStore port, S3 adapter (@aws-sdk/client-s3), MemoryBlobStore
  runtime.ts          composition root (config -> pool -> migrate -> blob -> secretbox)
  server.ts           production Node entry (build/server.mjs) and SSR handler wiring
  identity/           email/password validation, users, sessions, IdentityService
  documents/          byte sniffing (PDF/EPUB), uploads, URL import, pagination, titles
  prompts/            saved prompt repository/service (twelve cap)
  provider/           provider catalogue, per-provider encrypted credentials, models list
  chat/               conversations, messages, compaction and context budget rules
  llm/                streaming clients (OpenAI-compatible, Anthropic) + SSE
  images/             image sniffing and blob-backed screenshots
  servers/            Calibre/Zotero remote settings with encrypted secrets
  remote/             Calibre OPDS + Zotero proxying, search, download and provenance
  skills/             installed skills, marketplace catalog and skill runs
  api/
    types.ts          ServerContext, RequestContext, AuthUser, AuthSession, ApiRoute
    http.ts           errorCodes, HttpError, jsonResponse, errorResponse, decodeJson,
                      cookies, requirePool/requireBlob/requireBox
    health.ts         GET /health (+ /api/v1/health alias)
    auth.ts           register/login/logout/me routes
    <feature>.ts      route tables for documents, prompts, skills, provider,
                      conversations, images, servers, remote
    index.ts          handleApi, routeRegistry, extension contract
src/routes/api.ts     resource route: loader/action -> handleApi (dev runtime)
```

Feature modules export `routes: readonly ApiRoute[]`; `routeRegistry` in
`src/server/api/index.ts` registers all of them (health and auth included), with
every API endpoint listed in `api/registry.test.ts` so a dropped or
mistagged route fails tests.

## Auth contract

- `POST /api/v1/auth/register` -> 201 User JSON + `lecturo_session` (HttpOnly)
  and `lecturo_csrf` cookies. Errors: 422 `invalid_email` / `weak_password`,
  409 `email_taken`, 400 `invalid_payload`, 503 without a database.
- `POST /api/v1/auth/login` -> 200 User + cookies; 401 `invalid_credentials`
  for a wrong email, invalid address or wrong password.
- `POST /api/v1/auth/logout` -> 204, deletes the session row and clears both
  cookies. Requires a session and `X-CSRF-Token` == session CSRF: 401
  `unauthorized` without one, 403 `csrf_failed` without/mismatched token.
- `GET /api/v1/auth/me` -> 200 User or 401 `unauthorized`.
- `GET /health` -> 200 `{status:"ok"|"degraded"}` (degraded when the pool ping
  fails; 2s timeout). Works without `DATABASE_URL`.
- Users have `id`, lowercase `email`, ISO `createdAt`. Passwords are Argon2id
  (64 MiB, 1 pass, p=4) in PHC format. Session tokens are 32 random bytes
  base64url; only their SHA-256 hex is stored with a 30-day expiry. Expired
  sessions are deleted on lookup. CSRF comparison is constant-time. Unknown
  `/api/v1/*` paths return 501 `not_implemented`; a wrong method on a known path
  returns 405 `method_not_allowed` with `Allow`.

## Adding API routes

Feature modules export `routes: readonly ApiRoute[]` with
`{ method, pattern, auth: 'public'|'user'|'csrf', handler }`; patterns support
`:param` segments (e.g. `/api/v1/documents/:id`). Register them in one of two
ways:

1. Process-wide registry: add the module to the `createRouteRegistry([...])`
   list in `src/server/api/index.ts`, keeping static patterns before
   overlapping `:param` patterns.
2. Per call: `handleApi(request, ctx, extraRoutes)`; explicit `extraRoutes`
   are matched before the registry (useful for tests and overrides).

`handleApi` resolves the session/user from the `lecturo_session` cookie for
non-public routes, enforces `user`/`csrf`, and passes a `RequestContext`
(`request`, `url`, `params`, `ctx`, `user`, `session`, `sessionToken`).
Handlers return a `Response` or throw `HttpError(status, code, message)`; both
are rendered with `{error:{code,message}}`. Dependencies come from
`rc.ctx`: `pool`, `blob`, `secretbox`, `config`; use
`requirePool`/`requireBlob`/`requireBox` for their 503 guards (missing box is
503 `encryption_unavailable`). A handler's unexpected exception is logged and
becomes 500 `internal_error`.

Example:

```ts
import { jsonResponse, requirePool } from './http';
import type { ApiRoute } from './types';

export const routes: ApiRoute[] = [
  {
    method: 'GET',
    pattern: '/api/v1/widgets/:id',
    auth: 'user',
    handler: async ({ params, ctx, user }) => {
      requirePool(ctx);
      return jsonResponse({ id: params.id, owner: user?.id });
    },
  },
];
```

## Notes / deferred

- Protected UI routes still use `clientLoader` guards, so SSR renders the root
  `HydrateFallback` for them and the real shell after hydration; `/login` is
  server-rendered. Moving those guards to server loaders (session-aware SSR)
  remains future work.
- `GET /api/v1/health` is a convenience alias; health is also mounted at
  `/health`.
- API request bodies are handed to the Fetch `Request` as a web stream in
  production (`Readable.toWeb`), so large uploads are not buffered by the
  bridge.
- Production server startup requires `build/server/index.js` and
  `build/client` from `pnpm build`.
