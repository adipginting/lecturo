# Development

## Prerequisites

- Rust 1.100.1 (pinned in [`rust-toolchain.toml`](../../rust-toolchain.toml);
  GPUI 0.3.0 requires a recent stable toolchain).
- Linux build libraries: `libgtk-3-dev` (rfd native picker), `libdbus-1-dev`
  (secret service), `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libfreetype-dev`,
  `libwayland-dev`, `libsqlite3-dev`/pkg-config, and a C linker (`cc`).
  On Debian/Ubuntu:

  ```sh
  sudo apt-get install -y build-essential pkg-config libgtk-3-dev libdbus-1-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libfreetype-dev libwayland-dev \
    libfontconfig1-dev libsqlite3-dev
  ```

- PHP not needed; fonts are embedded via `Assets/Fonts/` and a bundled Linux
  PDFium library lives at `assets/pdfium/libpdfium.so` (chromium/8230,
  BSD-3-Clause; license/version alongside it). `LECTURO_PDFIUM_PATH` overrides it.
- The workspace is controlled by the root `Cargo.toml`; run commands from the
  repository root (or inside `lecturo-desktop/`, Cargo finds the workspace).

## Build, run, test

```sh
# from the repository root
cargo run -p lecturo-desktop                     # opens the GPUI window
cargo run -p lecturo-desktop -- /path/to/book.pdf
cargo test -p lecturo-desktop                    # unit + integration tests
cargo clippy -p lecturo-desktop --all-targets --no-deps -- -D warnings
cargo fmt --all -- --check
```

On a sandboxed home where Cargo's cache is read-only, use a workspace-local
cache and make sure the linker can find `libxkbcommon-x11.so` if the dev
symlink is missing:

```sh
CARGO_HOME="$PWD/.cargo-home" LIBRARY_PATH="$PWD/.native-libs" \
  cargo run -p lecturo-desktop
```

Both `scripts/install-local.sh` and `scripts/build-deb.sh` also create a
temporary linker shim automatically when the `libxkbcommon-x11` runtime library
(`.so.0`) exists but the unversioned `libxkbcommon-x11.so` development symlink
is missing. Installing `libxkbcommon-x11-dev` (or the equivalent development
package) avoids the shim.

## Local install

`scripts/install-local.sh` builds and installs Lecturo Desktop for the current
user without touching the repository:

```sh
./lecturo-desktop/scripts/install-local.sh             # release build
./lecturo-desktop/scripts/install-local.sh --debug     # faster dev build
./lecturo-desktop/scripts/install-local.sh --skip-build
./lecturo-desktop/scripts/install-local.sh --prefix /custom/prefix
./lecturo-desktop/scripts/install-local.sh --uninstall
```

The default prefix is `~/.local`. The installer places the binary and bundled
PDFium under `<prefix>/lib/lecturo`, a `lecturo` wrapper (and
`lecturo-desktop` alias) in `<prefix>/bin`, and a desktop entry plus icon under
`${XDG_DATA_HOME:-<prefix>/share}`. The wrapper sets `LECTURO_PDFIUM_PATH` when
unset; user data in `~/.local/share/lecturo-gpui` is never removed by
`--uninstall`. The build prerequisites above still apply.

### Debian package

`scripts/build-deb.sh` builds a system-wide Debian package from the same
binary and bundled PDFium:

```sh
./lecturo-desktop/scripts/build-deb.sh
sudo apt install ./lecturo-desktop/dist/lecturo_*_amd64.deb
```

It defaults to the release profile and writes into `lecturo-desktop/dist/`
(ignored by git). Use `--debug`, `--skip-build`, or `--output DIR` as needed.
The package installs a `lecturo` wrapper plus `/usr/bin/lecturo-desktop`
alias, `/usr/lib/lecturo/lecturo-desktop`, bundled PDFium, desktop entry,
icon, license and Debian metadata. `dpkg-deb` is required; if `dpkg-shlibdeps`
is available the package gets dependency metadata from the built binary,
otherwise a conservative GTK/X11 fallback list is used. This is a local
package builder, not a signed repository.

## Data locations

`LECTURO_DATA_DIR` overrides the default data directory:

```
~/.local/share/lecturo-gpui/lecturo.db    SQLite (schema v2)
~/.local/share/lecturo-gpui/documents/    app-owned document copies
~/.local/share/lecturo-gpui/covers/       cached cover PNGs
~/.local/share/lecturo-gpui/crops/        screenshot contexts
~/.local/share/lecturo-gpui/cache/        rendered page PNGs
```

(The directory is separate from the former C# app's `~/.local/share/lecturo`
so old data is never opened or modified.)

## Environment variables

- `LECTURO_PROVIDER`, `LECTURO_BASE_URL`, `LECTURO_MODEL`, `LECTURO_API_KEY` —
  optional startup overrides; when unset, saved Settings persist. Keys are
  stored in the OS secret store (or session-only fallback with a warning).
- `LECTURO_DATA_DIR` — data directory override.
- `LECTURO_PDFIUM_PATH` — override the bundled PDFium library path.
- `LECTURO_IMPORT` — path-separated files to import at start; positional
  arguments may be local files or `http(s)://…` URLs.
- `LECTURO_START` — development aid to open a particular screen/state:
  `library`, `settings`, `skills`, `chats`, `drafts`, `reader`, `reader-chat`,
  `draft-chat`, `conversation`, `panel`, `calibre`, `zotero`.
- `LECTURO_REDUCE_TRANSPARENCY=1` or `LECTURO_GLASS=0` — force the solid
  (reduced-transparency) Antiquarian Glass fallback for this run without
  changing the persisted **Settings → Appearance → Reduce transparency**
  preference (`glass_effects`, default on; the shared design contract calls
  this the Glass effects / Reduce transparency toggle). `LECTURO_GLASS=1` does
  not override an explicit reduce request.

## Tests

`cargo test -p lecturo-desktop` runs **122 tests**:

- 95 crate unit tests (provider clients/SSE/streaming, reader/covers/remote/
  fetch, Markdown/TeX, editor cursor/selection/undo, settings/dirty state,
  window bounds/geometry, composited and opaque contrast tokens, cover
  negative-cache, PDF search, EPUB paragraphs, provider readiness, search
  matching, streaming cancellation, application logic);
- `tests/vertical_slice.rs` (SQLite, imports, secrets, PDFium PDF render/select/
  crop, EPUB, chat flow, HTTP client);
- `tests/core_parity.rs` (v1→v2 migration, prompts, title preservation,
  auto-compaction, settings, skills, provenance);
- `tests/ui_parity.rs` (streaming deltas, retry without duplicate turn, prompt
  snapshots, and the current UI state contracts).

Shared domain fixture tests live in `crates/lecturo-domain` (run with
`cargo test -p lecturo-domain`); all clients use the fixture vectors in
[`spec/fixtures`](../../spec/fixtures).

## Local remote-library mocks

`docs/dev/` contains optional Python mock servers for Calibre OPDS (`:8799`)
and Zotero (`:8801`); set the URLs in Settings → Servers to exercise the remote
tabs without a live account. Skills can be tested by serving an HTTP JSON
catalog and setting the marketplace URL in Settings.

## Design sync (historical layout boards)

The current visual language is Antiquarian Glass (`design.md` and the shared
`docs/design/antiquarian-glass.md`), implemented in `src/ui/theme.rs`,
`backdrop.rs`, and `widgets.rs`. `docs/penpot/` rebuilds the earlier desktop
layout boards in Penpot over the MCP server; those boards are historical
references and may not match the current Antiquarian surface treatment.

```sh
python3 docs/penpot/create_desktop_boards.py
```

`desktop_boards.js` is the builder; `step_cleanup.js` / `step_a.js` / `step_b.js`
clean and build the boards.
