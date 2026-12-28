---
status: accepted
date: 2026-12-28
---

# Stack convergence: Kotlin, TypeScript, and Rust

## Context

Lecturo ships as four codebases — Android (Kotlin), Web (Angular + Go),
Desktop (C#/.NET + Avalonia), and Relay (Kotlin/JVM) — with one product and a
shared vocabulary in `PRD.md`. An audit in December 2026 found that the shared
rules had drifted from copy to copy: context budgets, provider defaults, vision
capability, title rules, skills manifests, import sniffing, and error envelopes
all had different implementations per client, and the Web↔Relay contract was
broken (device-id auth, SSE streaming, quota accounting). Every rewrite would
reproduce that drift unless one machine-checkable specification governed every
client.

## Decision

1. **Target stack: Kotlin, TypeScript, and Rust.**
   - Android stays Kotlin (UI and domain) and remains the reference client.
   - Web becomes a fullstack **TypeScript** app on **React Router v8**
     (framework mode), running on **Node 24 LTS**. Angular and Go are retired.
   - Relay is rewritten from Kotlin/JVM to **Rust**.
   - Desktop is rewritten from C#/.NET/Avalonia to **Rust + GPUI** (pinned
     pre-1.0 release), Linux-first, with no WebKitGTK fallback: every PDF is
     rendered through PDFium.
2. **Spec before port.** A repository-root `spec/` holds machine-readable
   golden fixtures for the shared rules (context budget and model windows,
   provider catalog and defaults, vision rules, conversation titles, skill
   manifests and starter skills, import sniffing, error envelopes, message
   roles/summary, UUIDv7). Every client runs the same fixtures in CI; a shared
   rule changes together with its fixtures, and a deliberate divergence requires
   an ADR or `CONTEXT.md` entry.
3. **Shared Rust workspace.** One root Cargo workspace holds the relay binary,
   the future desktop binary, and `lecturo-domain` — pure domain types and rules
   only (Conversation/Draft/Excerpt/Message, budget and model windows, titles,
   provider catalog and vision, skill manifests, import sniffing). HTTP, SSE,
   database, and GPUI code stay in the consuming binaries.
4. **Web migration is two-stage and strangler-style.**
   - Stage 1: React Router UI replaces Angular against the existing Go API.
   - Stage 2: TypeScript server replaces Go behind the same Postgres schema,
     data, S3 layout, and OpenAPI contract; sessions expire at cutover, the
     database is backed up first, and the previous Go image stays available for
     one release as rollback. No dual-run or dual-write.
   - The server keeps the Go design's auth/security semantics (Argon2id,
     database-backed sessions, hashed tokens, CSRF, AES-256-GCM provider keys)
     and hand-written SQL via `pg` — no ORM.
   - SSR is hybrid: server-rendered shell/auth/library, client-only reader,
     chat, and crop surfaces. Existing tokens/SCSS, Radix primitives, the three
     window classes, PWA support, i18n wiring, and KaTeX/pdf.js/Readium remain.
   - Web mints a per-user device ID server-side and sends it as the Bearer token
     to the relay, which stays unchanged in authentication model.
5. **Canonical streaming.** Relay supports SSE passthrough with usage accounting
   in the final chunk; TypeScript web and Rust desktop stream. Android's
   blocking sends are recorded as an explicit divergence until scheduled.
6. **Migration order and parity gates.**
   - Spec fixtures and CI enforcement come first.
   - Relay: Kotlin/JVM → Rust, atomic cutover; 5 focused days.
   - Web stage 1 (React Router UI against Go): 15 focused days.
   - Web stage 2 (TypeScript server parity and Go cutover): 20 focused days.
   - Desktop GPUI vertical slice (reader + selection/crop + chat + SQLite +
     libsecret): 10 focused days.
   - Remaining desktop parity: 30 focused days.
   - A gate that overruns by more than 50%, or whose parity cannot be
     demonstrated, stops and triggers reassessment instead of grinding on.
7. **Android discipline.** Android keeps shipping bug fixes, but any change to
   shared semantics lands with updated `spec/` fixtures in the same pull request;
   no new cross-client shared features while a rewrite slice is open.

## Consequences

- The repository drops to three languages and three runtimes, and the relay and
  desktop share one Rust domain crate and fixture suite.
- Web loses the single static binary/distroless image; it runs Node in Docker
  with Postgres and S3, and the team owns Node runtime security updates.
- The web storage schema, data, and blob layout remain compatible; cutover is a
  controlled swap with a one-release rollback image.
- GPUI is pre-1.0 and may break APIs; the dependency is pinned and the desktop
  rewrite is gated behind a vertical slice.
- Fixture-driven CI now fails when clients diverge, and deliberate platform
  differences must be recorded rather than assumed.
