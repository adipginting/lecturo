# Lecturo — Desktop

A personal PDF/EPUB reader for the desktop, rewritten in **Rust + GPUI**:
select text while reading, ask an LLM about the excerpt in a **draft** (an
unsent conversation), and keep the conversation with the passage as its frozen
context. The UI follows the **Lecturo Web · Expanded** boards in Penpot.

The desktop port is Linux-first using GPUI 0.3.0 (pinned), PDFium for PDF
rendering/selection/crop, SQLite for local storage, and the OS secret service
for provider keys. Shared rules come from the workspace
[`lecturo-domain`](../crates/lecturo-domain) crate.

```sh
# from the repository root (workspace is pinned in rust-toolchain.toml)
cargo run -p lecturo-desktop -- /path/to/book.epub

cargo test -p lecturo-desktop
```

See [`docs/development.md`](docs/development.md) for Linux system packages and
environment variables, [`docs/architecture.md`](docs/architecture.md) for the
crate layout and data model, and [`docs/status.md`](docs/status.md) for the
feature coverage and known limitations.

## Highlights

- **Reading** — PDFium page rendering with drag-selection → excerpt draft and
  drag-to-crop → screenshot draft; EPUB chapter extraction with contents list
  and per-chapter draft capture; locator restore/save.
- **Library** — local files (native picker, drag-and-drop, path/URL args) with
  cached covers, URL download following gateway pages, Calibre (OPDS) and Zotero
  (Web API) browsing/search/download with provenance, missing-file indicators,
  and delete.
- **Drafts and chats** — drafts are conversations with no `sent_at`; the docked
  panel streams replies from OpenAI/Kimi/OpenRouter/DeepSeek, native Anthropic,
  or keyless Lecturo Cloud; Markdown rendering, simplified TeX display, prompt
  chips, compaction, retry without duplicating the user turn, rename/discard.
- **Chats** — Drafts and Conversations tabs with previews, open, rename, delete,
  and new-conversation entry.
- **Settings** — providers/base URLs/models/API keys, model listing, context
  threshold, vision override, formulas toggle, Calibre/Zotero settings,
  marketplace URL, prompts CRUD (cap 12), device id, secret backend state.
- **Skills** — marketplace browse/install/enable/disable/delete, run against a
  document's extracted text → conversation, paid-skill refusal.

## Docs

Start at [`docs/README.md`](docs/README.md):

- [`CONTEXT.md`](CONTEXT.md) — canonical vocabulary and desktop differences
- [`docs/architecture.md`](docs/architecture.md) — Rust crate layout, layers,
  data model, protocol clients, GPUI UI
- [`docs/development.md`](docs/development.md) — build/run, Linux packages,
  environment variables, dev aids, test suites
- [`docs/status.md`](docs/status.md) — feature coverage matrix and known gaps
- [`docs/design.md`](docs/design.md) — design system and Penpot mapping
- [`docs/interactions.md`](docs/interactions.md) — product interactions
  (desktop-adapted)
- [`docs/adr/`](docs/adr/) — historical architecture decisions from the first
  desktop implementation (C#/Avalonia); the current rewrite is governed by the
  repository-wide [convergence ADR](../docs/adr/0001-stack-convergence-and-rewrite-plan.md)
- [`docs/plan.md`](docs/plan.md), [`docs/progress.md`](docs/progress.md) —
  historical planning and implementation log from the C# desktop app

## License

[GNU Affero General Public License v3.0](../LICENSE) (AGPL-3.0-only).
