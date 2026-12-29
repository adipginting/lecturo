# Lecturo — Desktop documentation

Documentation index for the **Lecturo** desktop app: a Rust + GPUI PDF/EPUB
reader where asking about a selected passage makes a **draft** — an unsent
conversation whose frozen context is that excerpt — and the first reply turns it
into a conversation.

## Quick start

```sh
# from the repository root; toolchain is pinned in rust-toolchain.toml (1.100.1)
cargo run -p lecturo-desktop

cargo test -p lecturo-desktop
```

Linux needs the GPUI/GTK3 build dependencies listed in
[`development.md`](development.md).

## Documents

| File | Contents |
|---|---|
| [`architecture.md`](architecture.md) | Rust crates, layers, data model, provider/remote clients, GPUI shell |
| [`development.md`](development.md) | Prerequisites, build/run, environment, dev aids, tests |
| [`status.md`](status.md) | Feature coverage matrix and known limitations |
| [`design.md`](design.md) | Design system, Q22 opaque-vellum decision, typography, and layout history |
| [`interactions.md`](interactions.md) | Every interaction as Condition/Narration, desktop-adapted |
| [`adr/`](adr/) | Historical C#/Avalonia decisions (superseded by the convergence ADR) |
| [`plan.md`](plan.md) | Historical C# product/architecture plan |
| [`progress.md`](progress.md) | Historical C# log plus current Rust/GPUI hardening entries |
| [`penpot/`](penpot/) | Scripts that build the desktop boards in Penpot |

The current visual language is Antiquarian Glass — the shared specification is
[`docs/design/antiquarian-glass.md`](../../docs/design/antiquarian-glass.md).
Penpot boards are kept as historical layout references; the 2026-12-30
hardening pass is recorded in [`progress.md`](progress.md) and reflected in
[`status.md`](status.md).

## Repository layout

```
src/ui/           GPUI shell + screens (library, reader, chat panel, chats, settings, skills)
src/application/  use cases over ports (chat, settings, library, prompts, skills, catalog)
src/ports.rs      repository/secret/provider ports
src/storage.rs    SQLite repositories + migrations (schema v2)
src/reader/       PDFium page rendering/selection/crop + EPUB extraction/cover
src/remote/       Calibre OPDS + Zotero Web API clients
src/llm/          OpenAI-compatible + Anthropic clients, SSE parsing, model listing
src/covers.rs     PDF/EPUB cover cache helpers
src/fetch.rs      URL document fetch with download-page following
src/chat_client.rs provider-aware client wiring and streaming helpers
assets/pdfium/    bundled Linux libpdfium (chromium/8230, BSD-3-Clause) + license
Assets/Fonts/     Plus Jakarta Sans (UI) + Source Serif 4 (reading)
docs/             this documentation
```

The vocabulary these names must match lives in [`CONTEXT.md`](../CONTEXT.md).
The rewrite decision lives in the repository-wide
[`docs/adr/0001-stack-convergence-and-rewrite-plan.md`](../../docs/adr/0001-stack-convergence-and-rewrite-plan.md).
