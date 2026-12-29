# Antiquarian Glass — Lecturo UI theme

The glassmorphism overhaul uses an **old-book / leather-bound library** palette:
aged parchment pages, oxblood/russet/forest leather covers, tooled brass lines,
and candlelit warmth. Glass is the **vellum pane over the leather desk**, not
pastel aurora or neon cyberpunk.

## Concept

- **Backdrop:** a deep, warm library desk — espresso leather, oxblood, forest
  green bookcloth, a soft pool of candle/parchment light, subtle grain and
  vignette. Static (no animation).
- **Chrome:** dark leather-glass (nav rail, top bars, floating selection pill):
  translucent espresso/oxblood with cream text and brass hairlines, like a
  tooled leather cover framing the pages.
- **Panels/cards:** warm vellum-glass — translucent parchment with sepia ink,
  brass hairline, warm inner highlight and umber shadow.
- **Overlays:** lamplit vellum glass for dialogs/sheets/menus.
- **Solid content:** reading page, input fields, code blocks, scrolling rows and
  chat bubbles stay high-opacity parchment with sepia ink for comfort and
  contrast.

## Core palette

| Token | Value | Use |
|---|---|---|
| Parchment (page) | `#F4E8CF` | reading surface, solid content |
| Parchment light | `#FBF3E2` | inputs, lifted vellum |
| Aged parchment | `#EAD9B4` | secondary surfaces, user bubbles |
| Sepia ink | `#2A1B12` | primary text on vellum |
| Sepia muted | `#5B4532` | secondary text on vellum |
| Espresso leather | `#241710` | backdrop / dark chrome glass |
| Oxblood leather | `#4A1F1D` | backdrop / primary action |
| Russet leather | `#6B3A26` | backdrop warm accent |
| Forest bookcloth | `#1F332A` | backdrop cool accent |
| Wax-seal oxblood | `#7A2E2A` | primary action, links on vellum |
| Brass | `#B5893F` | hairline borders, highlights, active accents |
| Brass light | `#D9B46A` | glow, selected chips |
| Cream | `#F3E5C8` | text on dark leather-glass |
| Verdigris | `#3F6350` | secondary accent |
| Error crimson | `#8C2F2F` | errors |

## Glass tiers

- **Tier 1 — Chrome (dark leather-glass):** fill `rgba(36, 23, 16, 0.64)`,
  `backdrop-filter: blur(24px) saturate(125%)`, border
  `1px rgba(213, 176, 107, 0.45)`, inner top highlight
  `rgba(255, 232, 184, 0.14)`, cream text `#F3E5C8`.
- **Tier 2 — Panel/card (vellum-glass):** fill `rgba(247, 237, 214, 0.72)`,
  blur `18px saturate(115%)`, border `1px rgba(190, 149, 78, 0.45)`, inner top
  highlight `rgba(255, 251, 235, 0.6)`, sepia ink, soft shadow
  `0 14px 36px rgba(22, 12, 7, 0.28)`.
- **Tier 3 — Overlay (lamplit vellum):** fill `rgba(250, 242, 223, 0.82)`,
  blur `28px saturate(120%)`, border `1px rgba(201, 164, 92, 0.6)`, deep umber
  shadow; floating selection pill may use dark leather-glass with brass border.
- **Tier 4 — Solid content:** reading page `#F4E8CF` with sepia ink (`#2A1B12`)
  and subtle paper grain; inputs `#FBF3E2`; code `#EFE0BF`; no backdrop blur.
  Assistant bubbles vellum `rgba(250, 242, 223, 0.88)`, user bubbles aged
  parchment `#E8D5A9`; list rows/scroll items stay tinted/near-opaque.

## Rules

- WCAG AA minimum (4.5:1 normal text, 3:1 large text/UI); never place body text
  directly over the busy backdrop.
- No backdrop blur on scrolling rows, chat bubbles, code blocks, reading page,
  or inputs; blur only fixed chrome, containers/cards, dialogs, floating pill.
- Static backdrop, 150ms hover/press/focus transitions, honor
  `prefers-reduced-motion`.
- Respect reduced transparency (media preference + persisted **Glass effects /
  Reduce transparency** toggle in Settings) with solid parchment/leather
  fallback and no blur; respect forced-colors/`@supports` fallbacks.
- Subtle grain/vignette via CSS data-URI SVG or procedural gradients; no bitmap
  image assets. Keep fonts (Plus Jakarta Sans UI, Source Serif 4 reading) and
  layout/IA unchanged.
- Dark tokens: deep charcoal/espresso backdrop, dark vellum glass
  `rgba(42, 29, 20, 0.72)`, cream ink — prepared as tokens only; no theme
  switcher in this pass.

## Platform notes

- **Web:** canonical reference; real `backdrop-filter`; CSS variables override
  the Material tokens and add `--l-glass-*` tokens.
- **Desktop (GPUI):** no native backdrop blur. Its accepted material decision
  (Q22) is **opaque vellum sheets** on a procedural leather/grain backdrop:
  stronger paper gradients, double tooled inner frames, visible page-stack
  edge shadows, and warm umber/espresso shadows (no green/forest cast).
  Translucency is reserved for dark leather-glass chrome and dialogs; never
  claim true backdrop blur.
- **Android (Compose):** use Haze if it compiles cleanly for real backdrop blur;
  otherwise translucent gradient glass with borders/highlights; keep API <31
  fallbacks.

## Accepted hardening decisions (2026-12-30)

- Fix all P1 findings and the loop-blocking P2 findings from the Web, Android,
  and Desktop Impeccable critiques before further visual tuning (Q17, Q19, Q23).
- Do not silently redesign the conversation product model while fixing bugs:
  make Ask AI discoverable, fix state continuity, and evaluate a
  one-conversation-per-document model as a later product decision (Q18).
- Correct misleading copy/controls and remove incomplete dead-end affordances
  (the unfinished Indonesian switch, dead Run buttons, unlabelled no-ops) while
  preserving layout, IA, typography, and the Antiquarian Glass language (Q20).
- Desktop commits to opaque vellum sheets with stronger tooling/paper cues
  rather than simulated blur (Q22). All shadows use warm umber/espresso and
  beige page-edge tokens; a green/teal shadow cast is a regression (the earlier
  RGBA token-order bug is fixed).
- Android visual review remains provisional until a real device or KVM host
  supplies emulator screenshots; browser screenshots are never substituted for
  Android evidence (Q24).

## Implementation status

- **Web (canonical reference):** `lecturo-web/web/src/styles/glass.scss` +
  `_glass-mixins.scss`, `core/glass.ts`, and the screen/component SCSS implement
  the four tiers, reduced-transparency preference, forced-colors and
  reduced-motion fallbacks. Hardening covers reader/chat streaming and
  persistence, library/chats/settings states, keyboard rows, touch targets,
  input font size, and TOC hierarchy. Verified with 674 passing tests (20
  skipped without Postgres), typecheck, build, and Prettier.
- **Android:** `ui/theme/Glass.kt`, `Color.kt`, `Theme.kt`, and
  `AppearanceSettings.kt` implement the palette, tiers, ambient desk,
  reduced-transparency DataStore preference, light/dark schemes, and Haze
  1.6.10 blur on fixed Tier 1 chrome (API 32+; reader/platform views never
  wrapped). Provider preflight, reader appearance/theming, Back handlers,
  settings/skills hardening, and progress/error recovery are in place. Verified
  by compile and 222 app + 52 domain unit tests; emulator/device screenshots
  remain pending (no `/dev/kvm` in the current host).
- **Desktop:** `ui/theme.rs`, `ui/backdrop.rs`, `ui/widgets.rs`, and
  `ui/editor.rs` implement opaque vellum sheets (Q22), warm umber shadows,
  keyboard/focus/roles, a cursor/selection/undo text editor, copy/links,
  persisted composer drafts, PDF zoom/search/fit-width, EPUB paragraph
  selection, confirmations, search, Help/shortcuts, window geometry/title, and
  provider readiness. Verified with 122 tests, fmt/clippy/build, and X11 smoke
  launch.
- **Deferred:** P3 polish and unselected P2 findings from the latest critique
  snapshots (`.impeccable/critique/` is ignored); re-run `/impeccable critique`
  after the next pass.
