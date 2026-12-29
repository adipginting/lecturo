# Lecturo

A personal document reader for **PDF and EPUB** on Android, built around one
idea: while reading, you select interesting text and **ask AI** about it. Asking
makes a **draft** — an unsent conversation that knows that excerpt as its frozen
context, waiting beside the conversations it will join until its first reply
lands.

## Features

- **Reading** — smooth continuous scrolling for PDF (`androidx.pdf`, the platform
  viewer) and EPUB (Readium), with last-read position restored on reopen. The
  EPUB chapter controls (Previous, Contents, Next) sit in a footer below the
  page, never over it.
- **Sources** — import from local storage, download from a URL, or receive
  files via share intent. Imports are copied into app-owned storage, and a
  download is judged by its payload: a URL that answers with a web page instead
  of the book is followed to the real file, or refused.
- **Remote libraries** — browse, search, and download from **Calibre** (OPDS)
  and **Zotero** (Web API); manual sync only, per-source error handling. A
  download is remembered, so the remote list marks what is already local and opens
  it instead of fetching again.
- **Drafts** — "Ask AI" in the text-selection menu makes an unsent conversation
  carrying the excerpt: it survives restarts, sits in a Drafts tab beside the
  chats, and only leaves it once the first reply lands. EPUB excerpts keep their
  formatting as Markdown, and a PDF selection carries drag handles at either end
  so it can be adjusted before it is asked about.
- **Screenshots** — crop a rectangle out of the page (PDF or EPUB) and ask
  about that: the image becomes the conversation's frozen context, sent to
  vision-capable models only. The reader dims and explains itself rather than
  offering the crop for a model that can't read pictures.
- **Covers** — an EPUB's own cover image, or a PDF's first page, cached per
  document.
- **Chatbot** — each conversation is fired from a draft or a screenshot that
  becomes its frozen context, is named after the first message sent, and can be
  renamed from the list or from the chat itself. The reader's top bar keeps one
  chat icon, which opens the document's newest draft, else its current
  conversation, else the chats list. A draft that gets no answer stays in Drafts,
  unsent, rather than leaving a half-made chat behind. A context counter (live
  estimate, calibrated by the provider's reported usage) knows each model's
  window, and sending past it compacts first — folding the active history into one
  summary written by the conversation's current model. Replies render as Markdown,
  with TeX typeset by a bundled KaTeX. Pluggable providers: OpenAI, Kimi,
  OpenRouter, DeepSeek (OpenAI-compatible), Anthropic Claude (native API),
  **Lecturo Cloud** (the bundled relay, for testers without keys); GitHub Copilot
  is shown as unavailable.
- **Settings** — provider keys and server credentials, prompt templates (usable
  as composer chips, capped at twelve), the compaction threshold, a switch for
  formula typesetting and per-model vision overrides, API keys AES-encrypted
  with AndroidKeyStore. Sections are grouped and collapsible; edits are guarded
  by dirty drafts, validation, and IME-safe scrolling.

## Tech stack

Kotlin · Jetpack Compose (Material 3) · single Gradle module, MVVM ·
Room + DataStore · `androidx.pdf` and the Readium toolkit for rendering ·
OkHttp + kotlinx.serialization · XmlPullParser (OPDS/OPF).

Package: `com.adipginting.lecturo` · minSdk 28 · targetSdk 36.

## Design — Antiquarian Glass

The Android UI follows the shared Antiquarian Glass theme (see
[`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md)):
a static candlelit leather/espresso/oxblood/forest desk with grain/vignette;
dark leather-glass Tier 1 chrome with cream text and brass hairlines;
vellum-glass cards with sepia ink; lamplit-vellum dialogs/sheets; solid aged
parchment for the reading surface (`#F4E8CF`, platform PDF/EPUB views left
untouched), inputs, scrolling rows and chat bubbles. Primary actions are
wax-seal oxblood `#7A2E2A` with cream text; brass (`#B5893F`/`#D9B46A`) is for
hairlines/focus/active chips/glow; verdigris `#3F6350` is the secondary accent.
Old-book styling is refined material cues (grain, hairline rules, inner
highlights, raised edges), not maximalist skeuomorphism.

- **Components/tokens:** `ui/theme/Glass.kt` defines tiers/recipes, shape and
  color locals, `AmbientGlassBackground`, glass/parchment surfaces,
  `GlassScaffold`, top bars, tabs, inputs, switches, dialogs, empty states,
  buttons, chips, notices and FABs; `Color.kt`/`Theme.kt` provide the
  antiquarian light and dark Material schemes.
- **Real blur with fallback:** `dev.chrisbanes.haze:haze:1.6.10` (last 1.x
  compatible with Kotlin 2.2.10 / Compose BOM 2026.02.01) provides backdrop
  blur for fixed Tier 1 chrome only on API 32+, falling back to a scrim on
  older APIs. No blur is applied to scrolling rows, bubbles, inputs, or the
  reader's platform views (the reader sheet uses layered lamplit vellum).
- **User control:** Settings → Appearance → **Glass effects** is persisted in
  DataStore (`appearance` / `glass_effects`, default true) and switches the
  theme to solid leather/parchment with no Haze. System dark mode activates
  the prepared dark antiquarian tokens automatically; there is no manual
  light/dark switcher in this pass.
- **Motion/accessibility:** static backdrop, ~150ms Material press/tab
  transitions; `GlassTokensTest` covers the token/contrast contract.
- **Current hardening (2026-12-30):** provider readiness and a Configure-model
  route before the first AI send (draft input and panel state survive the
  Settings round trip); reader top bar restored to one primary chat action plus
  a labelled overflow and title width; EPUB/PDF reading appearance and
  parchment/dark theming; system Back clears library multi-select and steps out
  of Calibre browsing; cancellable import/remote-download progress; plain-
  language errors with retry; send failures preserve typed input; Settings
  accordions with per-provider/server drafts and validation; 48dp targets; IME
  insets; skills refuse PDFs before Run.

## Build

Requires the Android SDK (a `local.properties` with `sdk.dir`, or the
`ANDROID_HOME` environment variable).

```sh
./gradlew :app:assembleDebug       # build debug APK
./gradlew :app:testDebugUnitTest   # 222 app unit tests, green
./gradlew :domain:test             # 52 domain tests, green
cd .. && cargo test -p lecturo-relay   # relay + shared domain tests, green
```

## Documentation

- [docs/product-plan.md](docs/product-plan.md) — feature list with acceptance
  criteria and a platform-neutral architecture description.
- [docs/architecture.md](docs/architecture.md) — settled design decisions,
  serving model, and lessons learned.
- [docs/interactions.md](docs/interactions.md) — every interaction and scenario,
  as conditions and narrations.
- [docs/design/](docs/design/) — historical Penpot screen exports and the
  current Antiquarian Glass implementation references (`ui/theme/Glass.kt`,
  root `docs/design/antiquarian-glass.md`).
- [lecturo-relay/README.md](../lecturo-relay/README.md) — the Lecturo Cloud server: what it does,
  how to run and deploy it, and why it stays deliberately dumb.

## License

[GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-only).
