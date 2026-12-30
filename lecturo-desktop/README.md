# Lecturo — Desktop

A personal PDF/EPUB reader for the desktop, rewritten in **Rust + GPUI**:
select text while reading, ask an LLM about the excerpt in a **draft** (an
unsent conversation), and keep the conversation with the passage as its frozen
context. The UI uses **Antiquarian Glass** (see
[`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md)); its
layout history comes from the Penpot **Lecturo Web · Expanded** boards.

The desktop port is Linux-first using GPUI 0.3.0 (pinned), PDFium for PDF
rendering/selection/crop, SQLite for local storage, and the OS secret service
for provider keys. Shared rules come from the workspace
[`lecturo-domain`](../crates/lecturo-domain) crate.

```sh
# from the repository root (workspace is pinned in rust-toolchain.toml)
cargo run -p lecturo-desktop -- /path/to/book.epub

cargo test -p lecturo-desktop
```

## Install locally

From the repository root, build the release binary and install Lecturo Desktop
for the current user:

```sh
./lecturo-desktop/scripts/install-local.sh
```

The script installs a `lecturo` launcher in `~/.local/bin`, the binary and
bundled PDFium under `~/.local/lib/lecturo`, and an application-menu entry and
icon under `~/.local/share`. It does not modify the repository or user data.
Use `--debug` for a faster development build, `--skip-build` to reuse an
existing binary, `--prefix DIR` for another prefix, or `--uninstall` to remove
the installed files. See [`docs/development.md`](docs/development.md#local-install)
for prerequisites and options.

### Debian package

Build a `.deb` package with the same release binary and bundled PDFium:

```sh
./lecturo-desktop/scripts/build-deb.sh
sudo apt install ./lecturo-desktop/dist/lecturo_*_amd64.deb
```

The package installs under `/usr` with a `lecturo` launcher, desktop entry,
icon, PDFium library, documentation license and dependency metadata.
`build-deb.sh --debug`, `--skip-build`, and `--output DIR` work the same way as
the local installer options. Requires `dpkg-deb` on a Debian-based system.

See [`docs/development.md`](docs/development.md) for Linux system packages and
environment variables, [`docs/architecture.md`](docs/architecture.md) for the
crate layout and data model, and [`docs/status.md`](docs/status.md) for the
feature coverage and known limitations.

## Highlights

- **Reading** — PDFium page rendering with drag-selection → excerpt draft and
  drag-to-crop → screenshot draft; fit-width PDF pages with zoom, page jump,
  in-page search and page keys; EPUB extraction with contents list and
  paragraph/Shift-click range selection; locator restore/save; persisted reading
  appearance.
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
- **Interaction/accessibility** — keyboard focus/roles and Tab traversal,
  shortcut set (Ctrl+1–5, Ctrl+B, Ctrl+F, Ctrl+G, Ctrl+±/0, F1), cursor/
  selection/undo text editor, copy actions and clickable links, persisted
  unsent composer drafts, library/chat search, Help overlay with glossary/
  shortcuts, confirmation for destructive actions, and window title/geometry
  clamped to the display.

## Design — Antiquarian Glass

The desktop follows the repository-wide Antiquarian Glass theme (see
[`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md) and
[`docs/design.md`](docs/design.md)): a static candlelit leather/espresso/
oxblood/forest library desk behind dark leather-glass chrome (rail, top bars,
status strip, floating pill), vellum-glass cards and docked chat panel,
lamplit-vellum overlays, and solid aged-parchment reading/input/bubble
surfaces. Primary actions are wax-seal oxblood with cream text; brass is used
for hairlines, focus rings, selected chips and highlights; verdigris is the
secondary accent.

- **GPUI material (Q22):** GPUI 0.3 has no per-element backdrop blur, radial
  gradients, or CSS transitions. The desktop therefore commits to **opaque
  vellum sheets** on the procedural leather desk (`src/ui/backdrop.rs` with
  grain/vignette), with double tooled inner frames, stronger paper gradients
  and visible page-stack edge shadows. Translucency is reserved for the dark
  leather-glass chrome and dialogs. Shadows are warm umber/espresso and warm
  beige page edges — no green/forest cast. Hover/press swap instantly and the
  backdrop stays static; this does not claim true backdrop blur.
- **Tiers:** chrome = dark leather-glass; cards/panels/reading sheet = opaque
  vellum with sepia ink and tooled frames; overlays/notices = lamplit vellum;
  reading sheet `#F4E8CF`, inputs `#FBF3E2`, code `#EFE0BF`, user bubbles
  `#E8D5A9` (no blur on scrolling rows, bubbles, reading surface or inputs).
- **User control:** Settings → Appearance → **Reduce transparency** (the
  persisted `glass_effects` preference, default on) switches to solid espresso
  chrome and opaque parchment cards. `LECTURO_REDUCE_TRANSPARENCY=1` or
  `LECTURO_GLASS=0` forces the same fallback without changing the saved
  preference.
- **Contrast:** a theme test checks AA contrast for cream/espresso, sepia
  ink/muted on parchment/vellum, cream on wax-seal, and espresso on brass.
  Dark tokens are prepared in `theme::DARK_TOKENS`; no manual theme switcher
  ships in this pass.

Current hardening (2026-12-30): all desktop P1 critique findings and
loop-blocking P2 findings are implemented. Shadows use warm umber/espresso
tokens and beige page edges (the earlier green/teal RGBA token bug was fixed;
the forest bookcloth is only a faint backdrop note). Verification: **122 tests
pass**; `fmt`, `clippy`, `build`, and X11 smoke launch green.

## Docs

Start at [`docs/README.md`](docs/README.md):

- [`CONTEXT.md`](CONTEXT.md) — canonical vocabulary and desktop differences
- [`docs/architecture.md`](docs/architecture.md) — Rust crate layout, layers,
  data model, protocol clients, GPUI UI
- [`docs/development.md`](docs/development.md) — build/run, Linux packages,
  environment variables, dev aids, test suites
- [`docs/status.md`](docs/status.md) — feature coverage matrix and known gaps
- [`docs/design.md`](docs/design.md) — design system, Q22 opaque-vellum
  decision, typography, and layout history
- [`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md) —
  global Antiquarian Glass tokens, tiers, and platform rules
- [`docs/interactions.md`](docs/interactions.md) — product interactions
  (desktop-adapted)
- [`docs/adr/`](docs/adr/) — historical architecture decisions from the first
  desktop implementation (C#/Avalonia); the current rewrite is governed by the
  repository-wide [convergence ADR](../docs/adr/0001-stack-convergence-and-rewrite-plan.md)
- [`docs/plan.md`](docs/plan.md), [`docs/progress.md`](docs/progress.md) —
  historical planning and implementation log from the C# desktop app

## License

[GNU Affero General Public License v3.0](../LICENSE) (AGPL-3.0-only).
