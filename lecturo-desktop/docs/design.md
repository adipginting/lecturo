# Design

The desktop UI follows the **Antiquarian Glass** theme specified in
[`docs/design/antiquarian-glass.md`](../../docs/design/antiquarian-glass.md):
an old-book, leather-bound library desk with aged parchment pages, oxblood and
forest leather, tooled brass hairlines, dark leather chrome and candlelit opaque
vellum sheets. The visual material, typography and reading layout grow out of
the earlier expanded desktop composition; the surface treatment replaces the
Material 3 lavender palette, while the 2026-12-30 hardening pass updated
controls, Settings grouping, search/help and copy — see
[`status.md`](status.md).

## Concept

- **Desk backdrop** — a static, procedural composition (no bitmap assets):
  espresso base gradient into deep umber, an oxblood wash, soft candle /
  oxblood / russet light pools with only a faint forest-bookcloth note tucked
  at the lower-right edge (never a green glow behind cards), a vignette and
  deterministic grain/fibre speckles. Painted in `src/ui/backdrop.rs`.
- **Chrome (Tier 1)** — dark leather-glass: translucent espresso with cream
  text, brass hairlines, inner top highlight and deep umber shadow. Used for
  the nav rail, screen top bars, reader top bar and the global status strip.
- **Panels/cards (Tier 2)** — **opaque vellum sheets** (Q22 material
  decision): warm top-lit paper gradients, a brass outer hairline, a double
  blind-tooled inner frame and visible page-stack edge shadows (two hard paper
  edges under the sheet before the soft umber drop shadow). Used for library /
  settings / skills cards, the chat panel shell and inset wells. They are
  honestly opaque because GPUI cannot blur what is behind them.
- **Overlays (Tier 3)** — lamplit translucent vellum reserved for dialogs and
  confirmation modals; inline notices use the same warm vellum feel.
- **Solid content (Tier 4)** — reading sheets and chapter pages (`#F4E8CF`
  parchment with sepia ink, subtle grain, tooling frame and a thick page-stack
  edge), input fields (`#FBF3E2`), code (`#EFE0BF`), list rows (opaque
  parchment), user bubbles (`#E8D5A9`) and assistant bubbles (`#FAF2DF`).
  These never use translucency over scrolling content.
- **Primary action** — wax-seal oxblood (`#7A2E2A`); **selected chips/nav** —
  brushed brass (`#D9B46A` → `#B5893F`) with espresso text; **errors** —
  crimson (`#8C2F2F`).

## Colour tokens (`src/ui/theme.rs`)

| Token | Value | Use |
|---|---|---|
| Parchment (page) | `#F4E8CF` | reading sheet, solid content |
| Parchment light | `#FBF3E2` | inputs, lifted pages, chips |
| Aged parchment | `#EAD9B4` | secondary surfaces, user bubbles (`#E8D5A9`) |
| Sepia ink | `#2A1B12` | primary text on vellum |
| Sepia muted | `#5B4532` | secondary text on vellum |
| Espresso leather | `#241710` | desk, dark chrome |
| Oxblood leather | `#4A1F1D` | desk pool, primary gradient |
| Russet leather | `#6B3A26` | desk pool |
| Forest bookcloth | `#1F332A` | desk pool |
| Wax-seal oxblood | `#7A2E2A` | primary action, links on vellum |
| Brass | `#B5893F` | hairlines, accents |
| Brass light | `#D9B46A` | glow, selected chips |
| Cream | `#F3E5C8` | text on dark leather-glass |
| Cream muted | `#CDBB99` | secondary text on leather-glass |
| Verdigris | `#3F6350` | cool backdrop accent |
| Error crimson | `#8C2F2F` | errors |

Tier recipes live on `theme::Look` (one struct with `Look::glass()` and the
reduced-transparency `Look::solid()`):

| Tier | Fill (glass) | Stroke | Highlight / shadow |
|---|---|---|---|
| Chrome | `rgba(36, 23, 16, 0.64)` gradient | `rgba(213, 176, 107, 0.45)` | inset `rgba(255, 232, 184, 0.14)`, deep umber drop |
| Vellum sheet (opaque) | `#F9F0DC → #EEE0C3` gradient | `rgba(190, 149, 78, 0.45)` | inner tooling frame, page-stack edges (`#D9C5A0`, `#BFA77C`) and soft umber drop |
| Overlay dialog (reserved translucency) | `rgba(250, 242, 223, 0.85)` gradient | `rgba(201, 164, 92, 0.6)` | inner tooling frame, deep umber drop |
| Rows (opaque) | `#F4E8D3 → #EEE1C5` gradient | brass hairline | page-edge line and small umber drop |
| Inputs / reading | solid parchment | brass hairline; wax-seal focus ring | subtle inset shadow |

Cover tints cycle muted bookcloth/parchment tones (`#E9D6AF`, `#E2C59A`,
`#EFE0BF`, `#D9C199`) with deep umber initials.

Dark-mode tokens are prepared in `theme::DARK_TOKENS` (espresso backdrop,
dark vellum glass `rgba(42, 29, 20, 0.72)`, cream ink) with no theme switcher
in this pass.

## Typography

The UI uses **Plus Jakarta Sans** (regular/medium/semibold/bold) and the
reading surface uses **Source Serif 4**; fonts are embedded under
`Assets/Fonts/`.

| Role | Size / weight | Family |
|---|---|---|
| Display / screen title | 24 / 600 | Plus Jakarta Sans |
| Brand ("Lecturo") | 22 / 600 | Plus Jakarta Sans |
| Card title | 16 / 600 | Plus Jakarta Sans |
| Body | 14 / 400 | Plus Jakarta Sans |
| Button | 13 / 600 (primary), 13 / 500 (quiet) | Plus Jakarta Sans |
| Chip / tab label | 12 / 600 selected, 12 / 500 | Plus Jakarta Sans |
| Field / input | 13 / 400 | Plus Jakarta Sans |
| Label / meta | 12 / 400 | Plus Jakarta Sans |
| Eyebrow / provider label | 10 / 600 | Plus Jakarta Sans |
| Chapter title | 26 / 700 | Source Serif 4 |
| Reading body | 19 / 400 | Source Serif 4 |

Spacing scale: 4 · 8 · 12 · 16 · 24 · 32 · 48 · 64. Cards are 18px radius;
chrome buttons and inputs 10px; nav pills 22px.

## Components (`src/ui/widgets.rs`)

- `top_bar(look)` — Tier 1 chrome strip with brass bottom hairline and shadow.
- `chrome_button` — translucent brass-wash button for dark chrome.
- `card` / `panel_card` — Tier 2 opaque vellum sheets with inner tooling frames and page-stack edge shadows.
- `vellum_row` — opaque parchment row for scrolling lists with a page-edge line.
- `inset_card` — aged parchment well (excerpt context, prompt editor).
- `overlay_card` — Tier 3 lamplit translucent vellum overlay/dialog surface.
- `footer_strip` — opaque stronger vellum composer footer.
- `chip` — opaque lifted parchment chip; selected chip is brushed brass.
- `ghost_button` / `primary_button` — parchment secondary and wax-seal primary actions.
- `badge`, `meta`, `eyebrow`, `chrome_title`, `chrome_meta`,
  `chrome_eyebrow`, `notice` — typography and status surfaces.

## Screen mapping

| View | Screen |
|---|---|
| `render_nav` | dark leather-glass rail: brand, brass rule, nav pills, provider card |
| `library.rs` | chrome header + tabs; vellum import card and document cards; parchment remote rows |
| `reader.rs` | chrome top bar; solid parchment reading sheet with grain; white PDF page mat; excerpt well; lifted EPUB chapter page; aged contents list |
| `chat.rs` | vellum chat panel with brass left hairline and dock shadow; opaque parchment/vellum bubbles; lamplit composer footer |
| `chats.rs` | chrome header; chip tabs; parchment conversation rows |
| `settings.rs` | chrome header with unsaved-changes bar; provider card with dropdown, searchable model list and readiness; appearance switch (Reduce transparency); prompts; collapsible Advanced settings (servers, marketplace, interaction, installation id, diagnostics); solid parchment inputs |
| `skills.rs` | chrome header; vellum marketplace/installed/runs cards with parchment rows |

## Accessibility and user control

- Contrast is checked in `theme.rs` unit tests: cream on espresso, sepia
  ink/muted on parchment and vellum, cream on wax-seal, espresso on brass all
  clear WCAG AA (4.5:1).
- **Reduce transparency** is persisted as the `glass_effects` setting and
  toggled with a real switch in Settings → Appearance. In the Q22 material
  decision, paper sheets, reading pages, rows, inputs and chat bubbles are
  **always opaque vellum**; the switch controls only the translucency reserved
  for chrome (nav rail, top bars, status strip) and dialog overlays. When
  reduced transparency is on, `Look::solid()` swaps those to opaque espresso
  chrome and opaque lamplit vellum dialogs with the same brass hairlines;
  text contrast is preserved.
- `LECTURO_REDUCE_TRANSPARENCY=1` or `LECTURO_GLASS=0` forces the opaque
  fallback without changing the persisted preference; the env detail is shown
  only under Settings → Advanced settings → Diagnostics.
- The backdrop is static (no animation); hover/press states are instant swaps
  because GPUI 0.3 has no CSS-style transition property. Focus rings are drawn
  with GPUI `focus-visible` styles on every tab stop.
- Contrast is verified for composited translucent chrome over the brightest
  desk pool, as well as for opaque vellum/parchment surfaces and the danger
  buttons.

## GPUI limitations and the Q22 material decision

GPUI 0.3 on Linux exposes no per-element `backdrop-filter` (the
`WindowBackgroundAppearance::Blurred` window mode only affects the window
background and is not supported by the X11/Wayland backend in use) and no
radial-gradient or blur paint primitive. The accepted decision (Q22) is to
**commit to opaque vellum sheets** instead of pretending content cards are
blurred glass:

- the desk remains a layered linear-gradient + blurred-shadow light pools +
  inset vignette + procedural grain canvas;
- content surfaces are opaque paper sheets with stronger paper gradients,
  double tooling frames and visible page-stack edge shadows;
- translucency is reserved for the leather chrome (nav rail, top bars, status
  strip) and lamplit dialogs layered over the desk;
- no surface, label or accessibility text claims true blur.

The design was originally implemented against Penpot **Lecturo Web · Expanded**
boards (1440×900) and the W0 Foundations tokens; the Antiquarian Glass spec is
now the source of truth for the shared palette, and the desktop's material
decision (Q22) is recorded here.
