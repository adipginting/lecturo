# Lecturo shared specification

`spec/` is the executable source of truth for behaviour that every Lecturo
client must agree on. The prose sources — [`PRD.md`](../PRD.md) and each
client's `CONTEXT.md` — define product vocabulary and intentional platform
divergences; the fixtures here pin the shared rules so drift fails tests.

## Rules

1. **One fixture, every client.** Each client loads these JSON files in its test
   suite. A client whose implementation disagrees with a fixture is wrong until
   an ADR or `CONTEXT.md` records a deliberate divergence and the fixture is
   split accordingly.
2. **Change rule and fixture together.** A change to shared behaviour lands in
   the same commit as the fixture update and every client that implements it.
3. **`null` means "no value".** Where a language has both `null` and an empty
   string (for example a language's `""` for an empty title), the runner maps "no value"
   to `null` and compares the canonical value.
4. **No UI, transport, or storage rules.** Those vary by platform; only pure
   domain rules and wire contracts belong here.

The shared client visual language (Antiquarian Glass) is documented separately
in [`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md) and
is intentionally not part of these domain fixtures.

## Fixtures

| File | Rule | Applies to |
|---|---|---|
| `fixtures/context-budget.json` | Model context windows and compaction budget | Android, Web server, Desktop, future TypeScript/Rust domain |
| `fixtures/conversation-title.json` | Conversation naming and renaming | Android, Web server, Desktop, future TypeScript/Rust domain |
| `fixtures/uuidv7.json` | RFC 9562 UUIDv7 layout | Android, Web, Desktop, future TypeScript/Rust domain |
| `fixtures/providers.json` | Provider catalogue, labels, defaults and order | Android, Web server, Desktop, future TypeScript/Rust domain |
| `fixtures/vision.json` | Per-provider vision defaults and overrides | Android, Web server, Desktop, future TypeScript/Rust domain |
| `fixtures/skills.json` | Skill manifest parsing, defaults, and starter skills | Android, Web server, Desktop, future TypeScript/Rust domain |
| `fixtures/message-roles.json` | Message roles and the compaction summary representation | Android, Web server, Desktop, future TypeScript/Rust domain |
| `fixtures/error-envelope.json` | JSON error envelope and status codes | Web server, Relay, future TypeScript/Rust servers |
| `fixtures/import-sniffing.json` | PDF/EPUB byte sniffing and web-page detection | Android, Web server, Desktop, future TypeScript/Rust clients |
| `fixtures/files/` | Binary samples referenced by `import-sniffing.json` | Same |

## Vocabulary imported by the fixtures

`Story` text below uses the canonical terms from `PRD.md` §4: a **Draft** is a
conversation with no `sentAt`; an **Excerpt** is the frozen passage or image; a
**Conversation** exists once the first reply lands; a **Message** is one turn.

## Runner conventions

- Fixtures are UTF-8 JSON objects with `schemaVersion: 1`.
- Model matching is case-insensitive.
- Title length is measured in Unicode scalar values (code points), not UTF-16
  code units; emoji are never split and are kept when they fit in the limit.
- The canonical skill manifest key is `template`. Missing scope becomes `book`;
  missing or unknown trigger becomes `manual`; unknown scope becomes `book`.
- The canonical error envelope is
  `{"error":{"code":"<string>","message":"<string>"}}`.
- A compaction summary is an `assistant` message with `isSummary: true`; it is
  not a third role.
- Vision is decided by `(provider, model)` with a per-model override key
  `<provider>/<model>` that wins in both directions.

## Current adapters

Android, the TypeScript web server and domain
(`lecturo-web/web/src/server`, `lecturo-web/web/src/domain`), the Rust shared
crate, and the Rust desktop app all run the fixtures above. The desktop stores
a compaction summary as an assistant message with `isSummary: true`, matching
`message-roles.json`.

Known temporary gaps, to close with their migration slices rather than left
implicit:

- Starter skills are verified where the client provisions them; the server does
  not seed them yet.
