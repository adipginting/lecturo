# Status

The Rust + GPUI desktop app is the shipped desktop client; the former C#/.NET/
Avalonia implementation has been removed. `cargo test -p lecturo-desktop` runs
**122 tests** (95 unit + 14 core parity + 6 UI parity + 7 vertical slice) and
fmt, clippy (`-D warnings`), build, and GPUI X11 startup smoke checks pass. The
UI uses the Antiquarian Glass theme (`docs/design.md`): dark leather-glass
chrome, **opaque vellum sheets** (the Q22 material decision), lamplit overlays
and solid parchment content. Settings → Appearance → **Reduce transparency**
(persisted `glass_effects`, default on) and the `LECTURO_REDUCE_TRANSPARENCY` /
`LECTURO_GLASS` environment overrides switch chrome/dialogs to the solid
fallback. The SQLite schema is at v2 (v1 baseline upgraded in place), and a
draft is an unsent conversation ([CONTEXT.md](../CONTEXT.md), [ADR 0002](adr/0002-drafts-are-unsent-conversations.md)).

This is the coverage map against [`interactions.md`](interactions.md). Legend:
**Built** · **Partial** · **Deliberate difference** · **N/A**.

## Global rules

| | Status | Notes |
|---|---|---|
| G1 Back stack | Built | Esc / Alt+Left / buttons / keyboard shortcuts clear selection → panel → reader → library |
| G2 App-owned library | Built | copy-in on import; delete removes the local copy |
| G3 Persistence | Built | SQLite schema v2 + OS secret store + session fallback warning; composer drafts persist per conversation |
| G5 Layout | Built | left rail + content + collapsible docked chat panel; window title/bounds clamped to display |
| G6 Failures are messages | Built | anchored notice region with Dismiss/Details, plain-language errors, auto-dismiss success |
| G7 Keyboard/accessibility | Built | focus handles/rings, Tab/Shift+Tab, roles/labels, Enter/Space, shortcuts (Ctrl+1–5, Ctrl+B, Ctrl+F, Ctrl+G, Ctrl+±/0, F1) |
| G8 Theme and transparency | Built | Antiquarian Glass, opaque vellum content (Q22), persisted Reduce transparency, warm umber shadows, composited contrast tests |
| G9 Search and help | Built | library search/sort, Chats search, Help/shortcuts/glossary overlay |

## Library

| | Status | Notes |
|---|---|---|
| S1 First launch | Built | empty state + first-run guidance |
| S2 Import from disk | Built | GTK3 native picker + pasted-path fallback + drag-and-drop + CLI arg |
| S3 Download from URL | Built | follows HTML download pages ≤3 hops, byte sniffed |
| S4 Receive a link | Built | CLI URL/path argument; drag-and-drop; file associations are packaging |
| S5 Open a document | Built | missing file shows a message |
| S6 Delete | Partial | single-document confirmation modal; multi-select delete not built |
| S7 Calibre browse/search | Built | OPDS + OpenSearch; mock-tested; remote download in worker with progress/cancel |
| S8 Zotero browse/search | Built | Web API + redirect key dropping; mock-tested (no live account exercised) |
| S9–S11 Remote download/provenance | Built | `document_sources` provenance; downloaded marker; local reopen |
| S12 Two formats, two rows | Built | one row per supported format |

## Reader

| | Status | Notes |
|---|---|---|
| S13 Open PDF/EPUB | Built | PDFium for all PDFs, extracted chapters for EPUB (no WebKitGTK fallback) |
| S14–S15 Reading controls | Built | title, model, chat/camera/back, fit-width/zoom/page jump/search, Prev/Next, EPUB contents, reading appearance |
| S16 Swipe paging | N/A | desktop uses buttons/keys |
| S17 Select text | Built | PDF drag-select → excerpt draft; EPUB paragraph/Shift-click range selection; selected passage preview with token estimate |
| S18 PDF selection pickers | N/A | drag rectangle replaces platform handles |
| S19 Draft persists | Built | row from capture; page/chapter locator |
| S20 Ask AI about selection | Built | opens docked panel with the excerpt |
| S21 Dismiss selection | Built | Esc/clear handling |
| S22 Screenshot passage | Built | drag-to-crop PDF page → PNG image draft; whole chapter clearly labelled with cost |
| S23 Model picker | Built | provider dropdown/readiness; conversation vs default model scope labelled |
| S24 Open document chat | Built | reader Chat always docks; empty dock offers New conversation, prompts, Open Chats |
| S25 Collapse panel | Built | state preserved |
| S26–S29 Type/send/switch/rename | Built | editor with cursor/selection/undo/clipboard; streaming with Stop/Retry; unsent composer persisted; title preservation |
| S28 Model timeout retry | Built | one timeout retry policy in ChatService; stopped turns stay retryable |
| S30 Compaction | Built | auto before send + manual; summary assistant flag; superseded originals kept with opaque muted badge |
| S31 Prompt chips | Built | prompts snapshotted at draft capture; top-3 + More in the dock |
| Formulas (TeX) | Partial | simplified TeX → Unicode monospace; no full KaTeX engine in GPUI |

## Drafts / Chats / Settings

| | Status | Notes |
|---|---|---|
| S32 Drafts while reading | Built | docked panel; empty dock when no conversation |
| S33–S34 Draft/conversation lists | Built | Chats tabs, search, open, rename, delete/discard with confirmation, clamp to 3 lines |
| S35 Providers | Built | OpenAI/Kimi/OpenRouter/DeepSeek/Anthropic/Lecturo Cloud, dropdown, readiness, base URL/model/key, validation, unsaved bar |
| S36 Servers | Built | Calibre + Zotero including base URL, secrets encrypted/OS-stored; dirty guard and clear-all confirmation |
| S37 Prompts | Built | CRUD capped at 12, multiline prompt editor, dirty guard |
| S38–S42 Skills | Built | marketplace browse, install/enable/disable/uninstall confirm, run against extracted document text → conversation/run record |
| S43 Paying for a skill | Partial | paid skills install but refuse to run; no entitlement flow |

## Cross-cutting

| | Status |
|---|---|
| X1 Provider not configured | Built — rail card and composer show readiness + Set up route |
| X2 No network | Built |
| X3 Missing file | Built |
| X4 Deleted document | Built |
| X5 Process death / restart | Built — window bounds/title, reading position and composer drafts restored |
| X6 Layering: application ports + infrastructure adapters | Built (GPUI UI → application services → ports → SQLite/HTTP/PDFium/secret adapters) |
| X7 Text editing / copy | Built — cursor/selection/undo, clipboard, per-message/excerpt copy, clickable safe links |
| X8 Window / help | Built — named window + app_id + icon, Help/shortcuts/glossary overlay (F1/Ctrl+/) |
| X9 Search / notices | Built — local library search/sort, Chats search, anchored alerts and sticky status |
| X10 Contrast / transparency | Built — opaque vellum + warm tokens, composited chrome contrast tests, Reduce transparency toggle/env |

## Known limitations / not built

- **GPUI text input and selection:** the custom editor supports cursor,
  selection, undo/redo, masked passwords and clipboard shortcuts, but not IME
  composition or mouse-drag text selection in fields/messages; per-message and
  excerpt **Copy** buttons cover the reading/copy flow.
- **Markdown/TeX:** compact Markdown subset; links are clickable via the OS
  opener; formulas simplify to Unicode rather than full KaTeX. Streaming
  cancellation takes effect at the next chunk boundary.
- **EPUB:** extracted paragraph text (no reflow/CSS/images) with paragraph/
  Shift-click range selection; covers decode only when a raster cover is present.
  In-chapter search counts matches but does not jump between them. Crop is
  PDF-only.
- **PDF:** one page at a time rather than stacked scrolling; fit-width, zoom,
  page jump, and search are built; scanned PDFs render through PDFium.
- **Material:** GPUI has no native backdrop blur. Content is **opaque vellum**
  (Q22); translucency is reserved for dark leather-glass chrome and dialogs;
  the backdrop is static and hover/press swap instantly rather than animating.
  Shadows are warm umber/espresso and beige page edges — no green/forest cast.
- **Settings:** unsaved indicators and leave guards cover edits, but switching
  provider or editing another prompt can still discard that section's unsaved
  text without a cross-section confirmation.
- **Multi-select delete** and share-sheet intake beyond CLI/drop are not built;
  the Linux local installer (`scripts/install-local.sh`) registers an
  application-menu entry, icon, `lecturo` wrapper and PDF/EPUB MIME handling,
  and `scripts/build-deb.sh` builds a local Debian package; default-association
  management, signed repositories and distro-native packages are not built. The
  chat dock has no local search field (the Chats screen searches history).
- **Live Calibre/Zotero accounts** remain mock-tested; paid-skill entitlements
  are not built; Windows/macOS packaging is not part of the Linux-first target.
- **Verification:** native Wayland visual behavior and input automation were
  not verified in the sandbox; X11 smoke/screenshots are the live evidence.
  P3 polish findings from the latest Impeccable critique remain deferred.
