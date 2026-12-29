# Lecturo relay

The small Rust server behind the app's **Lecturo Cloud** provider: testers point
the app at a relay instead of bringing their own API key, and the relay holds
the one upstream key and meters what each install may spend.

The relay has no UI. Its client apps share the Antiquarian Glass design system
documented in [`docs/design/antiquarian-glass.md`](../docs/design/antiquarian-glass.md).

It exists to be boring. One process, one external dependency (the upstream
API), and one piece of state: a counter per device per day. It does not log
messages, store conversations, or see anything it does not have to pass
through — your testers' excerpts transit it, nothing more.

## What it does

- `POST /v1/chat/completions` (also `POST /chat/completions`) — OpenAI-shaped
  pass-through. The caller identifies itself with
  `Authorization: Bearer <device id>`; the app sends its anonymous install id
  there. The relay checks the UTC day's quota, overwrites the `model` field
  with its own, forwards the request upstream with every other field intact,
  returns the upstream status, body, and content type verbatim, and counts the
  tokens the upstream reported. Malformed JSON is rejected with `400
  invalid_payload`.
- `GET /v1/models` (also `GET /models`) — reports the one configured model, so
  the app's model picker works.
- `GET /health` — `{"status":"ok"}`.
- `GET /docs` → `302 /docs/`, `GET /docs/` — embedded Swagger UI reference,
  and `GET /openapi.json` — the embedded OpenAPI document.

Streaming is supported. A request with `"stream": true` — or any upstream
response with a `text/event-stream` content type — is forwarded as Server-Sent
Events chunk by chunk as the upstream produces them, with `Cache-Control:
no-cache` and `X-Accel-Buffering: no`. The relay scans the streamed `data:`
JSON chunks for `usage.prompt_tokens` and `usage.completion_tokens` (in any
chunk, typically the final one) and records `requests = 1` plus those tokens
when the stream finishes. `[DONE]` and upstream SSE errors are forwarded
unchanged. Non-streaming 2xx responses are counted from their JSON `usage`
object; missing usage fields count as zero.

## Errors

Every relay-generated error uses the canonical envelope:

```json
{"error":{"code":"<snake_case>","message":"<human message>"}}
```

Codes are `invalid_payload` (400), `unauthorized` (401), `not_found` (404),
`method_not_allowed` (405), `quota_exceeded` (429), and `upstream_failed`
(502). Quota denials tell the caller the configured limit and that it resets at
midnight UTC. Upstream HTTP errors are passed through verbatim; they are not
relabelled as relay errors.

## Quota

The only plan today is `free`, decided server-side: the app contains no
business logic about limits. Before forwarding, the relay checks the device's
counter for the current UTC date (`YYYY-MM-DD`):

- `requests >= FREE_DAILY_REQUESTS` → `429 quota_exceeded`,
  `Daily free limit reached (N requests). It resets at midnight UTC.`
- `tokens >= FREE_DAILY_TOKENS` → `429 quota_exceeded`,
  `Daily free token budget reached (N tokens). It resets at midnight UTC.`

A request is checked before it is forwarded, so a denied device never spends
upstream tokens. Counters are `day → device → {requests, tokens}` in one
pretty-printed JSON file, keep only the last two day keys, and are rewritten
through a temp file plus rename under a mutex. The file is compatible with the
previous Kotlin relay; a missing or corrupt file starts empty.

## Run it

From the repository root (the Rust workspace lives in the root `Cargo.toml`):

```sh
UPSTREAM_BASE_URL=https://api.example.com/v1 \
UPSTREAM_API_KEY=sk-... \
UPSTREAM_MODEL=some-vision-model \
cargo run -p lecturo-relay

cargo test -p lecturo-relay
```

Required: `UPSTREAM_BASE_URL`, `UPSTREAM_API_KEY`, `UPSTREAM_MODEL` (startup
fails if one is missing or blank). Optional: `RELAY_PORT` (8787),
`FREE_DAILY_REQUESTS` (50), `FREE_DAILY_TOKENS` (100000), `QUOTA_FILE`
(relay-quota.json).

The upstream must speak the OpenAI chat-completions API; pick one whose model
reads images, because the app's screenshot feature is on for this provider.

For an emulator, the app reaches the host as `10.0.2.2`: paste
`http://10.0.2.2:8787` into Settings → Lecturo Cloud → Relay address (the app
appends `/chat/completions` and `/models` to whatever base it is given; the
relay answers both the bare and the `/v1`-prefixed spellings). Leave the API
key field blank — the app generates a per-install device id and sends it
instead.

## Deploy notes

For a single-VPS Docker Compose deployment (web + relay + Postgres + S3 +
Caddy TLS), see [the VPS guide](../deploy/vps/README.md).

The image builds from the repository root:

```sh
docker build -f lecturo-relay/Dockerfile -t lecturo-relay .
```

- Run it behind TLS (any reverse proxy) before handing testers an address; the
  device id in the `Authorization` header is a bearer token and deserves the
  same treatment as one.
- One process is enough for tens of testers. `QUOTA_FILE` is the only state to
  back up, and losing it merely resets today's counters.
- A paid plan is a new `Plan` on the server plus, later, a billing hook —
  nothing in the app changes shape.

## API reference

With the relay running, open **http://localhost:8787/docs/** for the interactive
Swagger UI reference. The OpenAPI 3.0 document is at `/openapi.json` (source:
`lecturo-relay/resources/openapi.json`; the viewer source is
`lecturo-relay/resources/docs.html`). Both resources are embedded in the
binary with `include_str!`.

Choose **Authorize** and enter an anonymous device ID, then use **Try it out**
to call this relay. Chat requests use the real upstream and count against the
device quota. Models and health do not require authorization.

The viewer loads pinned Swagger UI 5.11.0 assets from unpkg.com, so viewing it
requires internet access. The JSON specification remains available locally.

## License

[GNU Affero General Public License v3.0](../LICENSE) (AGPL-3.0-only).
