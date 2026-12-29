# Architecture

Lecturo desktop is a Rust application using **GPUI 0.3.0** (`gpui`,
`gpui_platform`) on Linux, sharing pure domain rules through the workspace
[`lecturo-domain`](../../crates/lecturo-domain) crate. The previous C#/.NET/
Avalonia implementation was removed after the rewrite; its historical ADRs
remain under [`adr/`](adr/), and the repository-wide migration decision is in
[`docs/adr/0001-stack-convergence-and-rewrite-plan.md`](../../docs/adr/0001-stack-convergence-and-rewrite-plan.md).

## Stack

| Concern | Choice |
|---|---|
| Language / toolchain | Rust 1.100.1 (pinned in `rust-toolchain.toml`) |
| UI | GPUI 0.3.0 + `gpui_platform` (Wayland + X11), custom widgets/theme |
| Shared rules | `lecturo-domain` crate (budget, titles, providers, vision, skills, roles, import sniffing, UUIDv7) |
| Storage | SQLite (`rusqlite`, bundled), hand-written SQL, schema v2 migrations, UUIDv7 ids |
| Secrets | freedesktop Secret Service via `keyring` (sync D-Bus), session-only in-memory fallback with visible warning |
| PDF | PDFium via `pdfium-render` + bundled `assets/pdfium/libpdfium.so` |
| EPUB | `zip` + `quick-xml` extraction (metadata, spine, TOC/NCX, chapters, cover) |
| HTTP | `reqwest` blocking with rustls for providers, URL import, Calibre/Zotero, skills |
| Images | `image` crate (PNG; EPUB cover formats via feature unification) |
| File picker | `rfd` GTK3 native dialog |
| Markdown/TeX | in-crate compact Markdown parser + simplified TeX-to-Unicode renderer |

## Modules

```
src/
  main.rs            calls ui::run()
  lib.rs             crate module exports
  ui/                GPUI shell and screens
    mod.rs           Services/init_services, shell state, key router, task pump, nav rail
    theme.rs         design tokens + embedded Plus Jakarta Sans / Source Serif 4
    backdrop.rs      procedural candlelit desk backdrop (gradients/pools/grain/vignette)
    widgets.rs       shared widgets
    editor.rs        cursor/selection/undo text-editor model for GPUI fields
    util.rs          panel-target / URL / token helpers + tests
    markdown.rs      Markdown subset + TeX simplification + tests
    library.rs       Local / Calibre / Zotero library screens
    reader.rs        PDFium / EPUB reader surfaces
    chat.rs          docked chat panel, streaming send, retry, prompt chips
    chats.rs         Drafts / Conversations lists
    settings.rs      provider, vision, prompts, servers, marketplace settings
    skills.rs        marketplace browse/install/run screen
  application/       use cases over ports
    chat.rs          ChatService: drafts, send, streaming, retry, compaction, prompts, append/open conversation
    settings.rs      SettingsService over provider settings + secret keys
    library.rs       LibraryService: sniff, copy, URL/remote import seams
    prompts.rs       PromptsService (CRUD, cap 12)
    skills.rs        SkillService/catalog parsing/run -> conversation
    catalog.rs       CatalogService: provenance + remote imports
  ports.rs           repository, secret, settings, chat, catalog traits
  storage.rs         SqliteStore implementing repositories + schema v1→v2 migration
  secrets.rs         KeyringSecretStore, Memory/File test adapters, create_secret_store
  models.rs          persistence/view models (Document, Conversation, Message, Prompt, Skill, …)
  chat_client.rs     HttpChatClient + provider-aware client helpers
  llm/               provider families, wire types, SSE parser, OpenAI/Anthropic clients, model listing
  reader/
    pdf.rs           PDFium load/render/text extraction/word boxes
    epub.rs          EPUB parse: metadata, spine, TOC, chapters, cover, full text
    mod.rs           selection/crop geometry, re-exports
  covers.rs          PDF/EPUB cover PNG + cache helpers
  fetch.rs           URL document fetch, HTML gateway following (≤3 hops), sniffing
  remote/            Calibre OPDS + Zotero Web API clients, URL/XML helpers
  paths.rs           data dir resolution (LECTURO_DATA_DIR / XDG)
assets/pdfium/       Linux libpdfium.so (chromium/8230) + LICENSE + VERSION
Assets/Fonts/        Plus Jakarta Sans + Source Serif 4
```

## Composition root

`ui::init_services()` builds `SqliteStore` → `LibraryService`, `PromptsService`,
`ChatService` (`with_prompts`, `with_provider_routing`),
`SettingsService` (`with_secrets`), `SkillService` (HTTP marketplace catalog),
`CatalogService`; remote sources (Calibre/Zotero) are rebuilt from stored
settings and decrypted credentials for each operation. Environment overrides
(`LECTURO_PROVIDER`, `LECTURO_BASE_URL`, `LECTURO_MODEL`, `LECTURO_API_KEY`) are
applied only when set; otherwise saved Settings persist.

## Data model (SQLite, `$LECTURO_DATA_DIR` or `~/.local/share/lecturo-gpui`)

A data directory separate from the former C# app (`~/.local/share/lecturo`) is
used so existing C# data is never opened or modified. Schema is at
`PRAGMA user_version = 2` (v1 baseline preserved and upgraded in place):

- `documents` — UUIDv7 id, title, format (`pdf`/`epub`), file name in copied
  library, opaque locator, updated timestamp.
- `conversations` — draft/conversation row; null `sent_at` means draft; frozen
  excerpt/locator/context image; provider/model; system prompt snapshot;
  `prompt_id`; usage timestamps.
- `messages` — role `user`/`assistant`, text, `is_summary` flag (summary is an
  assistant message, never a third role), `superseded`, image path, created.
- `prompts`, `skills`, `skill_runs`, `document_sources` (provenance), `settings`,
  `provider_settings`.

Provider keys and Calibre/Zotero passwords live in the OS secret store (or the
clearly reported session-only fallback), never SQLite. Covers/crops/cache live
under the data directory's `covers/`, `crops/`, `cache/` folders.

## Reader

- **PDF** — every PDF is rendered via PDFium (`PdfEngine`): page images as PNG,
  word boxes from character bounds for drag selection, crop geometry in
  normalized coordinates, page count/text extraction for skills, locator is a
  1-based page number. No WebKitGTK fallback exists; scanned PDFs render through
  the same PDFium path.
- **EPUB** — ZIP → `META-INF/container.xml` → OPF spine; chapters are extracted
  as plain text with title/author/cover metadata and TOC/NCX titles; locator is
  a 1-based chapter index. Reading surface is scrollable extracted chapter text.
- **Covers** — PDF first page via PDFium; EPUB extracted cover image
  normalized to PNG; cached by document id.
- **URL import** — `fetch.rs` downloads with a 256 MiB cap, sniffs bytes for
  PDF/EPUB, follows HTML download links/meta-refresh up to three hops, resolves
  relative links, and derives titles from Content-Disposition/URL.

## Chat and providers

- `ChatService` owns drafts, sends, auto-compaction, titles, prompt snapshots,
  and open-conversation append rules. A draft is a conversation with no
  `sent_at`; the first reply marks it sent and names it unless the user already
  set a title.
- `ChatClient` is provider-family aware via `lecturo_domain::find_provider`:
  OpenAI-compatible (OpenAI/Kimi/OpenRouter/DeepSeek) and keyless Lecturo Cloud
  (device id as bearer) use `/chat/completions`; Anthropic uses native
  `/v1/messages` with `x-api-key`/`anthropic-version` and content blocks.
- Streaming uses SSE clients under `llm/` (`send_streaming` in `ChatService`,
  delivered to the GPUI panel through a worker thread + channel). A non-streaming
  path and streaming fallback when an upstream ignores `stream: true` are
  supported.
- Context budget rules come from `lecturo-domain::context_budget`; compaction
  folds active non-summary turns into one assistant summary (`is_summary`),
  superseding originals and keeping them for display.
- Vision gating uses shared provider/model rules with per-`provider/model`
  override; images attach natively per provider family.

## GPUI shell

- Single window with a left rail (Library, Reader when a document is open,
  Chats, Settings, Skills), content pane, and a collapsible docked chat panel
  on the right.
- Custom theme tokens and embedded fonts (`theme.rs`); screens are modules
  rather than XAML.
- GPUI 0.3 has no built-in text field: the shell routes key events to one
  active field with a custom editor (`editor.rs`) supporting cursor movement,
  selection, Left/Right/Home/End/Delete, undo/redo, Ctrl+A/C/X/V, masked
  passwords and Enter/Shift+Enter semantics. IME composition and mouse-drag
  field/message selection remain unsupported; block Copy actions cover
  messages and excerpts.
- Keyboard/focus discipline includes per-control focus handles, visible focus
  rings, Tab/Shift+Tab, roles/labels, Enter/Space activation, Ctrl+1–5 screen
  navigation, Ctrl+B chat panel, Ctrl+F screen/document search, Ctrl+G PDF page
  jump, Ctrl+±/0 zoom, Ctrl+/ or F1 Help, and Alt+Left back. The Help overlay
  lists shortcuts and glossary terms.
- Reader: fit-width PDF pages with zoom, page jump and in-page search; EPUB
  paragraph/Shift-click range selection with excerpt preview and token/cost
  labels; persisted reading appearance. Covers are generated on a worker with
  tinted-initial placeholders and negative-result caching.
- Material (Q22): content cards/reading sheets are opaque vellum with stronger
  paper gradients, double tooled frames and visible page-stack shadows;
  translucency is reserved for dark leather-glass chrome and dialogs. GPUI has
  no native backdrop blur. Desk shadows are warm umber/espresso and beige page
  edges (no green/forest cast).
- The anchored notice region provides Dismiss/Details, success auto-dismiss and
  plain-language errors (`util::user_error`); window title, app_id, icon and
  bounds are set and clamped to the work area.
- Background operations (provider sends/compaction, URL/remote downloads, skills
  runs, model listing) run on threads and report through channels polled by the
  shell; UI state is updated and repainted via `cx.notify()`.

## Remote libraries

- **Calibre** (`remote/calibre.rs`) — OPDS Atom feed parsing with `quick-xml`,
  relative URL resolution, catalog navigation via subsection/related links,
  OpenSearch search template discovery/fallback, Basic auth, 8 MiB feed /
  256 MiB file limits, one row per supported format.
- **Zotero** (`remote/zotero.rs`) — Web API item listing/search, PDF/EPUB
  attachment selection, `Zotero-API-Key` header (configurable base URL), manual
  redirect handling that drops the key when authority changes, 256 MiB cap.
- Downloads go through `CatalogService::import_downloaded`, which sniffs bytes,
  stores the blob/document row and records `document_sources` provenance.

## Skills

A marketplace JSON (`{skills:[…]}` or array) is fetched over HTTP, parsed by
the canonical shared skill manifest rules (`template` key, defaults), installed
into `skills`, enabled/disabled/deleted, and run against a document's extracted
text. Runs are refused for paid skills without entitlement; enabled paid/free
runs render `{{book}}`/`{{excerpt}}`, call the provider, persist a conversation
and a `skill_runs` row.
