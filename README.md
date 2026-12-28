# Lecturo

Lecturo is a personal document reader for **PDF and EPUB** built around one
idea: while you are reading, select a passage and **ask AI** about it. That
creates a **draft** — an unsent conversation carrying the passage as its frozen
context — and the first reply turns the draft into a **conversation** about that
passage, not the whole book.

One product, four codebases, one shared vocabulary. The clients share pure
domain rules through machine-checked fixtures in [`spec/`](spec/README.md), so
context budgets, provider defaults, vision rules, titles, skills, message
roles, import sniffing, and UUIDv7 stay in step.

## Stacks

| Directory | What it is | Stack |
|---|---|---|
| [`lecturo-android/`](lecturo-android/) | Reference client — local, single-user Android app | Kotlin · Jetpack Compose · Room · `androidx.pdf` + Readium |
| [`lecturo-web/`](lecturo-web/) | Responsive web client with a server-side library | React Router 8 framework mode (React 19, hybrid SSR) · Node 24 · Postgres · S3-compatible blob store |
| [`lecturo-desktop/`](lecturo-desktop/) | Native desktop app, Linux-first | Rust · GPUI 0.3 · SQLite · PDFium · OS secret service |
| [`lecturo-relay/`](lecturo-relay/) | Keyless **Lecturo Cloud** backend for testers | Rust · Tokio · Axum · reqwest |

The Rust relay and desktop share the pure [`crates/lecturo-domain`](crates/lecturo-domain)
crate from the root Cargo workspace; all clients run the same golden fixtures
in their test suites.

## The loop

1. **Read** a document, with the last position restored.
2. **Select** a passage (or crop a screenshot) and choose **Ask AI**.
3. **Draft** — the excerpt becomes frozen context on an unsent conversation.
4. **Send** — the first reply sets the conversation in motion and names it.
5. **Converse** — messages are answered against the frozen excerpt, compacting
   older active turns into a summary when the model's context budget requires it.
6. **Keep** — drafts and conversations persist, are resumable, renameable, and
   deletable.

Providers include OpenAI, Kimi, OpenRouter, DeepSeek, native Anthropic, and
keyless Lecturo Cloud (via the relay, identified by a per-install device id).

## Highlights

- **Android (`lecturo-android/`)** — the reference client: local PDF/EPUB
  reading, drafts and chats, compaction, skills, prompts, Calibre/Zotero remote
  libraries, and keyless Lecturo Cloud, all on-device.
- **Web (`lecturo-web/`)** — a standalone fullstack app: server-side library in
  Postgres + S3 with private multi-user accounts, server-side provider keys,
  hybrid SSR shell with client-side pdf.js/epubjs reader, SSE streaming replies,
  installable PWA, and in-process REST/JSON API matching
  [`api/openapi.yaml`](lecturo-web/api/openapi.yaml).
- **Desktop (`lecturo-desktop/`)** — a Linux-first Rust + GPUI app: PDFium
  rendering with drag-select/crop, EPUB chapter extraction and covers, SQLite
  persistence, OS secret storage, streaming chat with Markdown/simplified TeX,
  prompts, skills, and Calibre/Zotero libraries.
- **Relay (`lecturo-relay/`)** — one small Rust process holding the upstream
  key, metering per-device daily quotas (JSON file, crash-safe), and passing
  OpenAI-compatible requests and SSE streams through with canonical errors.

## Run

```sh
# Android (requires the Android SDK)
cd lecturo-android && ./gradlew :app:assembleDebug

# Web (Postgres + SeaweedFS via Docker Compose; API is served in-process)
(cd lecturo-web && docker compose up -d)
cd lecturo-web/web && pnpm install && pnpm dev

# Desktop (Linux; Rust toolchain pinned in rust-toolchain.toml)
cargo run -p lecturo-desktop

# Relay / Lecturo Cloud
UPSTREAM_BASE_URL=https://api.example.com/v1 \
UPSTREAM_API_KEY=sk-... \
UPSTREAM_MODEL=some-vision-model \
cargo run -p lecturo-relay
```

Each stack's README covers build prerequisites, environment variables, tests,
and deployment:

- [`lecturo-android/README.md`](lecturo-android/README.md)
- [`lecturo-web/README.md`](lecturo-web/README.md)
- [`lecturo-desktop/README.md`](lecturo-desktop/README.md)
- [`lecturo-relay/README.md`](lecturo-relay/README.md)

## Test

```sh
# Android
cd lecturo-android && ./gradlew :domain:test :app:testDebugUnitTest

# Web (add TEST_DATABASE_URL to include Postgres integration tests)
cd lecturo-web/web && pnpm typecheck && pnpm test && pnpm build

# Desktop + shared domain + relay (root Rust workspace)
cargo test -p lecturo-desktop
cargo test -p lecturo-relay -p lecturo-domain
```

## Documentation

- [`PRD.md`](PRD.md) — unified product requirements: goals, domain vocabulary,
  functional requirements, capability matrix, and per-platform divergences.
- [`spec/README.md`](spec/README.md) — canonical golden fixtures shared by all
  clients.
- [`docs/adr/0001-stack-convergence-and-rewrite-plan.md`](docs/adr/0001-stack-convergence-and-rewrite-plan.md)
  — the locked stack, shared-domain, and migration decisions.
- [`deploy/vps/README.md`](deploy/vps/README.md) — production Docker Compose
  stack for a single VPS (website + relay + Postgres + S3 storage + Caddy TLS +
  backups).
- Per-client `CONTEXT.md` and `docs/` — architecture, decisions, interactions,
  and design references.

## License

[GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-only).

Copyright (c) 2026 Adi Primanda Ginting. Third-party components (fonts,
libraries, and vendored assets) remain under their own licenses, as noted
alongside them.
