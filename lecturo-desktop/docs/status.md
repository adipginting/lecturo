# Status

The Rust + GPUI desktop app is the shipped desktop client; the former C#/.NET/
Avalonia implementation has been removed. `cargo test -p lecturo-desktop` runs
**98 tests** (72 unit + 14 core parity + 5 UI parity + 7 vertical slice) and
the CLI, clippy (`-D warnings`) and GPUI startup smoke checks pass. The SQLite
schema is at v2 (v1 baseline upgraded in place), and a draft is an unsent
conversation ([CONTEXT.md](../CONTEXT.md), [ADR 0002](adr/0002-drafts-are-unsent-conversations.md)).

This is the coverage map against [`interactions.md`](interactions.md). Legend:
**Built** · **Partial** · **Deliberate difference** · **N/A**.

## Global rules

| | Status | Notes |
|---|---|---|
| G1 Back stack | Built | Esc / buttons clear selection → panel → reader → library |
| G2 App-owned library | Built | copy-in on import; delete removes the local copy |
| G3 Persistence | Built | SQLite schema v2 + OS secret store + session fallback warning |
| G5 Layout | Built | left rail + content + collapsible docked chat panel |
| G6 Failures are messages | Built | inline status/error surfaces |

## Library

| | Status | Notes |
|---|---|---|
| S1 First launch | Built | empty state |
| S2 Import from disk | Built | GTK3 native picker + pasted-path fallback + drag-and-drop + CLI arg |
| S3 Download from URL | Built | follows HTML download pages ≤3 hops, byte sniffed |
| S4 Receive a link | Built | CLI URL/path argument; drag-and-drop; file associations are packaging |
| S5 Open a document | Built | missing file shows a message |
| S6 Delete | Partial | single-document confirm delete; multi-select delete not built |
| S7 Calibre browse/search | Built | OPDS + OpenSearch; mock-tested |
| S8 Zotero browse/search | Built | Web API + redirect key dropping; mock-tested (no live account exercised) |
| S9–S11 Remote download/provenance | Built | `document_sources` provenance; downloaded marker; local reopen |
| S12 Two formats, two rows | Built | one row per supported format |

## Reader

| | Status | Notes |
|---|---|---|
| S13 Open PDF/EPUB | Built | PDFium for all PDFs, extracted chapters for EPUB (no WebKitGTK fallback) |
| S14–S15 Reading controls | Built | title, model, chat/camera/back, Prev/Next, EPUB contents list |
| S16 Swipe paging | N/A | desktop uses buttons/keys |
| S17 Select text | Partial | PDF drag-select → excerpt draft; EPUB uses "Ask about this chapter" (no in-text selection) |
| S18 PDF selection pickers | N/A | drag rectangle replaces platform handles |
| S19 Draft persists | Built | row from capture; page/chapter locator |
| S20 Ask AI about selection | Built | opens docked panel |
| S21 Dismiss selection | Built | Esc/clear handling |
| S22 Screenshot passage | Built | drag-to-crop PDF page → PNG image draft |
| S23 Model picker | Partial | provider chips + model label; model fetch/choose happens in Settings |
| S24 Open document chat | Built | newest draft → active conversation → Chats target rule |
| S25 Collapse panel | Built | state preserved |
| S26–S29 Type/send/switch/rename | Built | streaming replies with retry; title preservation |
| S28 Model timeout retry | Built | one timeout retry policy in ChatService |
| S30 Compaction | Built | auto before send + manual; summary assistant flag; superseded originals kept |
| S31 Prompt chips | Built | saved prompts snapshotted at draft capture |
| Formulas (TeX) | Partial | simplified TeX → Unicode monospace; no full KaTeX engine in GPUI |

## Drafts / Chats / Settings

| | Status | Notes |
|---|---|---|
| S32 Drafts while reading | Built | docked panel |
| S33–S34 Draft/conversation lists | Built | Chats tabs, open, rename, delete/discard |
| S35 Providers | Built | OpenAI/Kimi/OpenRouter/DeepSeek/Anthropic/Lecturo Cloud, base URL/model/key editing, model listing |
| S36 Servers | Built | Calibre + Zotero including base URL, secrets encrypted/OS-stored |
| S37 Prompts | Built | CRUD capped at 12 |
| S38–S42 Skills | Built | marketplace browse, install/enable/disable/delete, run against extracted document text → conversation/run record |
| S43 Paying for a skill | Partial | paid skills install but refuse to run; no entitlement flow |

## Cross-cutting

| | Status |
|---|---|
| X1 Provider not configured | Built |
| X2 No network | Built |
| X3 Missing file | Built |
| X4 Deleted document | Built |
| X5 Process death / restart | Built |
| X6 Layering: application ports + infrastructure adapters | Built (GPUI UI → application services → ports → SQLite/HTTP/PDFium/secret adapters) |

## Known limitations / not built

- **GPUI text input**: GTK-like text field is custom (no IME, selection, cursor
  movement, Ctrl+A/C/X).
- **Markdown/TeX**: compact Markdown subset; formulas simplified to Unicode
  rather than KaTeX; links styled, not clickable.
- **EPUB**: extracted plain text (no reflow/CSS/images/in-text selection);
  covers decode only when a raster cover is present. Crop is PDF-only.
- **PDF**: one page at a time rather than stacked scrolling; scanned PDFs render
  through PDFium.
- **Multi-select delete**, OS "open with"/file associations and share-sheet
  intake beyond CLI/drop are not built.
- **Live Calibre/Zotero accounts** remain mock-tested; paid-skill entitlements
  are not built.
- **Windows/macOS packaging** is not part of the Linux-first target yet.
