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

## Screenshots

| Website | Desktop |
|---|---|
| <img src="docs/screenshots/web.png" alt="Lecturo website reader showing a parchment PDF page, Ask AI, and the Antiquarian Glass desk backdrop" width="420"> | <img src="docs/screenshots/desktop.png" alt="Lecturo desktop reader with parchment reading sheet, leather rail, and docked chat panel" width="420"> |
| Reader — parchment page, Ask AI, and the reading loop | Reader + docked chat — PDFium sheet and readiness |

**In brief.** Lecturo is one reading-and-asking idea: select a passage, turn it
into a frozen excerpt on a **draft**, and let the first reply make it a
**conversation**. The website is a fullstack, multi-user app with a server-side
library; the desktop app is a native Rust + GPUI reader with PDFium, SQLite, and
the OS secret store. Both share the **Antiquarian Glass** system — candlelit
leather desk, dark leather-glass chrome, warm vellum and aged parchment,
wax-seal oxblood and brass accents — and the same
read → excerpt → draft → conversation loop. The screenshots above are the
current built clients.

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

## Design — Antiquarian Glass

All client UIs use **Antiquarian Glass**: glassmorphism over an old-book world
of leather-bound covers and aged parchment sheets. Glass is a vellum pane held
over a candlelit library desk — not pastel aurora or neon cyberpunk. The full
token and implementation contract lives in
[`docs/design/antiquarian-glass.md`](docs/design/antiquarian-glass.md).

This is a **visual refresh only**: layout, navigation, flows, and typography
(Plus Jakarta Sans UI, Source Serif 4 reading) stay unchanged. The theme is
**light-first** with dark antiquarian tokens prepared; Android uses the dark
tokens automatically under system dark mode, and no client adds a manual
light/dark switcher in this pass.

### Palette

| Role | Token |
|---|---|
| Parchment reading page | `#F4E8CF` |
| Parchment light (inputs) | `#FBF3E2` |
| Aged parchment | `#EAD9B4` |
| Sepia ink / muted | `#2A1B12` / `#5B4532` |
| Espresso leather | `#241710` |
| Oxblood leather | `#4A1F1D` |
| Russet leather | `#6B3A26` |
| Forest bookcloth | `#1F332A` |
| Wax-seal primary | `#7A2E2A` (cream text `#F3E5C8`) |
| Brass / brass light | `#B5893F` / `#D9B46A` |
| Verdigris secondary | `#3F6350` |
| Error crimson | `#8C2F2F` |

Primary actions are **wax-seal oxblood with cream text**; brass is reserved
for hairline borders, focus rings, active chips and glow highlights; verdigris
is the secondary accent. Old-book styling uses **refined material cues** —
low-opacity grain/vignette, brass double hairlines, warm inner highlights,
slightly raised card edges — not maximalist skeuomorphism (no leather-texture
images, stitched seams, clip-art, wax-seal badges, or page-curl effects).

### Glass tiers

| Tier | Use | Treatment |
|---|---|---|
| **Chrome** | nav rail, top bars, floating selection pill | dark leather-glass: `rgba(36,23,16,.64)`, blur ~24px, brass hairline, warm inner highlight, cream text |
| **Panel / card** | library cards, docked chat panel, settings sections | vellum-glass: `rgba(247,237,214,.72)`, blur ~18px, brass border, inner highlight, sepia ink (Desktop uses opaque vellum sheets — see below) |
| **Overlay** | dialogs, sheets, menus | lamplit vellum: `rgba(250,242,223,.82)`, blur ~28px, brass border, deep umber shadow |
| **Solid content** | reading page, inputs, code blocks, chat bubbles, list rows | aged parchment `#F4E8CF`, inputs `#FBF3E2`, code `#EFE0BF`, near-opaque bubbles/rows — no blur |

**Blur exclusions:** no backdrop blur on scrolling content rows, individual
chat bubbles, the reading/PDF/EPUB canvas, code blocks, or form inputs — those
use solid/high-opacity parchment or tinted borders. Blur belongs to fixed
chrome, cards, docked panel containers, dialogs/sheets, and the floating pill.

**Motion:** static library-desk backdrop (leather/espresso/oxblood/forest
gradients, candlelight pool, subtle grain and vignette; no animation) with
~150ms hover/press/focus transitions, honoring `prefers-reduced-motion`.

**Accessibility and user control:** WCAG AA minimum (4.5:1 normal text, 3:1
large text/UI). Every client ships a persisted **Glass effects / Reduce
transparency** toggle in Settings that switches to solid leather/parchment with
no blur, plus OS reduced-transparency, high-contrast/forced-colors and
`@supports` fallbacks. Blur radius is capped ~24–28px and only applied to
fixed/chrome surfaces; unsupported devices use tinted solid fallbacks.

**Platform implementation:**

- **Web** is the canonical visual reference and uses real `backdrop-filter`.
- **Android** uses `dev.chrisbanes.haze:haze:1.6.10` — the last 1.x compatible
  with this repo's Kotlin 2.2.10 / Compose BOM — for real blur on fixed Tier 1
  chrome on API 32+, with a scrim fallback on older APIs and no Haze around
  platform PDF/EPUB views. The dependency stays only while the build and tests
  stay green.
- **Desktop (GPUI)** has no native backdrop-filter, radial gradients, or CSS
  transitions. Its material decision is **opaque vellum sheets** on the leather
  desk: stronger paper gradients, tooled/double inner frames, visible
  page-stack edge shadows, and warm umber/espresso shadows (no green/forest
  cast). Translucency is reserved for the dark leather-glass chrome and
  dialogs; it does not claim true backdrop blur.

Visual sign-off uses a temporary contact sheet of key screens from all three
clients before any per-client commits; review screenshots are not committed as
binaries unless explicitly requested.

### Current hardening status (2026-12-30)

The accepted three-surface critique pass (Impeccable) fixed all P1 findings and
the loop-blocking P2 findings across the clients, then re-verified them:

- **Web** — streamed appends to an open conversation, conversation restore
  through the URL, fit-width PDFs, isolated per-conversation streams, explicit
  loading/error/sample states, multiline composer with delivery states,
  accessible TOC and toolbar, forced-colors/coarse-pointer fixes, medium-width
  chat drawers, keyboard rows, safer provider drafts, tabbed Settings, and
  route-specific titles. Verification: **674 tests passed** (20 skipped without
  Postgres); `typecheck`, `build`, `format:check` green.
- **Android** — provider readiness/onboarding before the first AI send, restored
  reader title and action hierarchy, themed EPUB/PDF reading surfaces, system
  Back handlers, cancellable import/download progress, preserved input on send
  failure, accordion Settings with dirty guards and validation, IME insets, and
  skills that refuse PDFs before tapping Run. Verification: **222 app unit
  tests + 52 domain tests**; compile/test green. Runtime visual verification is
  still pending because the host has no `/dev/kvm` or attached device; findings
  are source/unit-test verified.
- **Desktop** — keyboard focus/roles and Tab traversal, real cursor/selection/
  undo text editing, copy and clickable links, persisted unsent drafts, PDF
  fit/zoom/search, EPUB paragraph selection, confirmation/undo destructive
  actions, grouped Settings, window title/bounds, worker-thread covers, Help/
  shortcut overlay, warm umber shadows (green-shadow regression fixed), and the
  Q22 opaque-vellum material decision. Verification: **122 tests passed**;
  `fmt`, `clippy`, `build`, and X11 smoke launch green.

P3 polish and the remaining unselected P2 findings stay deferred; the latest
Impeccable snapshots live under ignored `.impeccable/critique/`.

## Run

```sh
# Android (requires the Android SDK)
cd lecturo-android && ./gradlew :app:assembleDebug

# Web (Postgres + SeaweedFS via Docker Compose; API is served in-process)
(cd lecturo-web && docker compose up -d)
cd lecturo-web/web && pnpm install && pnpm dev

# Desktop (Linux; Rust toolchain pinned in rust-toolchain.toml)
cargo run -p lecturo-desktop

# Desktop local install (builds release and installs under ~/.local)
./lecturo-desktop/scripts/install-local.sh

# Desktop Debian package (release build under lecturo-desktop/dist/)
./lecturo-desktop/scripts/build-deb.sh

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
- [`docs/design/antiquarian-glass.md`](docs/design/antiquarian-glass.md) — the
  global Antiquarian Glass palette, tiers, accessibility rules, and platform
  limits.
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
