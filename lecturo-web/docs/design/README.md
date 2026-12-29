# Lecturo Web — design

Layout, type and component exports for the responsive web UI. The Penpot file
`Lecturo`, page **`Lecturo Web`** (boards `W0`–`W7`) remains the layout and
typography reference these PNGs came from, but the **current visual system is
Antiquarian Glass** — see
[`docs/design/antiquarian-glass.md`](../../../docs/design/antiquarian-glass.md)
and `web/src/styles/glass.scss` + `_glass-mixins.scss`. Those files override
the Penpot colour tokens at runtime; `tokens.scss` is kept as the generated
layout/type baseline.

## Boards

| File | Penpot board |
|---|---|
| `00-foundations.png` | `W0 · Foundations` — palette, type, spacing, grid, states, breakpoints |
| `01-library-{compact,medium,expanded}.png` | `W1 · Library` |
| `02-reader-{compact,medium,expanded}.png` | `W2 · Reader` |
| `03-reader-chat-draft-compact.png` | `W3 · Reader · Chat · draft · Compact` |
| `03-reader-chat-conversation-compact.png` | `W3b · Reader · Chat · conversation · Compact` |
| `03-reader-chat-{medium,expanded}.png` | `W3 · Reader · Chat` |
| `04-saved-{compact,medium,expanded}.png` | `W4 · Saved` (legacy board name; product term is Drafts) |
| `05-chats-{compact,medium,expanded}.png` | `W5 · Chats` |
| `06-settings-{compact,medium,expanded}.png` | `W6 · Settings` |
| `07-components.png` | `W7 · Components` |

## Tokens

- `tokens.json` — the layout/type token set (type ramp, spacing, radii,
  breakpoints, rail/panel sizes, reading measure); colour roles are overridden
  by the Antiquarian Glass theme layer.
- `tokens.scss` — the same as CSS custom properties, kept as the generated
  baseline; `glass.scss` supplies `--l-glass-*` tokens and palette overrides.

The Antiquarian palette, glass tiers and four-tier contract are shared across
Web, Android and Desktop; typography remains Plus Jakarta Sans (UI) and Source
Serif 4 (reading). The Web app is the canonical visual reference.

Current implementation hardening (2026-12-30): streaming appends, URL-restored
conversations, fit-width PDFs, explicit loading/error states, multiline
composer, accessible TOC and keyboard rows, provider-draft isolation, tabbed
Settings, and accessibility fallbacks. Verified with 674 passing tests (20
skipped without Postgres), typecheck, build and Prettier.

## Notes for implementers

- **Wrapped text height is async in Penpot.** When scripting these boards, a
  text's height is not final immediately after `resize`; measure after a short
  delay before placing the next block, or paragraphs overlap.
- **Draw a fill before its text.** A bubble/card rectangle created after its
  label will paint over it.
