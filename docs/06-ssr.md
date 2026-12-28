# 06 — The server-rendered first page

Status: shipped (`crates/web-server`, `nodus-ssr.service` on LXC 100). Revision 2.

The client is a 2 MB wasm bundle. Downloading it before the first paint is the slowest
thing about a visit, and the browser cannot render a timeline it has no session for. So
the first document is painted by a small Rust server that already holds the session.

## What the server does

| Route | Answer |
| --- | --- |
| `GET /` | landing page (brand, what Nodus is, `Sign in`) or the home timeline |
| `GET /home` | the home timeline, or a landing page with `Sign in to see your timelines.` |
| `POST /api/session` | takes `{"host","token"}`, **verifies** it against the instance, stores it server-side, answers `HttpOnly` cookie `nodus_session` |
| `DELETE /api/session` | forgets the session and clears the cookie |
| `GET /healthz` | `{"status":"ok","script":…,"stylesheet":…}` once the asset directory is readable |

The token is verified before it is stored, so a wrong token is a `401`, not a session that
fails later in a confusing way.

## The cookie is a pointer, never the token

`nodus_session` is `HttpOnly; Secure; SameSite=Lax` and holds an opaque id. The token lives
in `/var/lib/nodus/sessions.json` (`0600`, owned by the `nodus` user). Consequences:

* no rendered document can leak the token, and neither can an XSS payload, because
  JavaScript cannot read the cookie;
* the browser keeps its own copy of the token for the client's API calls and streaming,
  so the app works exactly as before when the server is unreachable;
* deleting a row revokes the server session; signing out also revokes the OAuth token
  through the instance.

## The island: the client does not re-fetch what the server painted

Every SSR-rendered document — both signed-in and signed-out, local and remote — carries
its core data as JSON in `#nodus-page`:

```html
<script type="application/json" id="nodus-page">{"which":"home","statuses":[…],"cursor":"…"}</script>
```

Supported `#nodus-page` island kinds:
- Timelines (`which`: `"home"`, `"local"`, `"federated"`).
- Threads (`kind`: `"thread"` — local and remote, including `host`, `route_id`, `status`, `context`, optional `context_next` / `backfill_pending`).
- Profiles (`kind`: `"account"` for signed-in local profiles with optional `relationship`; `"public_account"` for signed-out or remote profiles with `host`, `segment`, `account`, `statuses` and **no** `relationship`).
- Authenticated pages (`"notifications"`, `"conversations"`, `"lists"`, `"scheduled"`, `"directory"`, `"search"`, `"favourites"`, `"bookmarks"`).

`crates/web-client/src/state/bridge/seed.rs` reads `#nodus-page` before mount and calls
`adopt_pending()` during `bridge::init()`, seeding `PUBLIC_STATUS`, `PUBLIC_ACCOUNT`,
`THREAD_CONTEXT`, and the SDK store so hydration never flashes an empty screen or
re-fetches painted data.

A missing or malformed island is not an error: the client starts cold and fetches the page
itself, which is what the static deployment does.

## Core-first CSR navigation & zero passive loading transitions

- `crates/web-client/src/router/prefetch.rs` checks whether the destination's core entity
  is already cached (including Feed `PostItem`s cached via `cache_feed_posts`).
- On cache hits, navigation commits synchronously in the same frame (0 ms).
- On cold links, navigation fetches **only** the core entity (bounded 2.5 s timeout,
  stale-click cancellation via `NAV_SEQ`) before swapping routes; secondary data (replies,
  follow graphs, pagination) loads in the background once the core screen is visible.
- Passive transition banners/spinners (`"Loading thread…"`, `"Loading replies…"`,
  `"Loading older posts…"`, `"Loading followers…"`) are omitted; spinners remain only
  for explicit user actions (sign-in submit, media upload).

## Client UI invariants

- **Persistent per-status sensitive reveal** (`nodus-ui::sensitive`): revealed/hidden
  status IDs persist across `StatusBody` and `QuoteCard` remounts on `wasm32` while
  staying pure and stateless on SSR.
- **Mobile performance**: global `revision()` reads are memoized (`Memo::new`),
  post-hydration cards skip double-mounting (`HYDRATED`), 12×12 blurhash placeholders are
  cached in `nodus-ui::blurhash`, original post HTML is precomputed once in `StatusBody`,
  sticky/fixed mobile bars are opaque without `backdrop-blur`, and status cards carry
  `[contain:layout_style]`.
- **Natural media aspect ratios**: `meta.original` / `meta.small` dimensions drive
  `aspect-ratio: auto W / H; object-contain` with no aggressive cropping.
- **Translation proxy (`/public-api/translate`)**: piece-based HTML/text tokenization
  sending batched `format: "text"` requests with alternatives (preserving links, mentions,
  and custom emoji) backed by prunable Postgres caching (`0087_translations.sql`).

## Configuration

| Variable | Default |
| --- | --- |
| `NODUS_LISTEN` | `127.0.0.1:8080` |
| `NODUS_ASSET_DIR` | `/srv/nodus` |
| `NODUS_SESSIONS` | `/var/lib/nodus/sessions.json` |

## Build and deploy

Production images are built by `.github/workflows/docker.yml` in two phases:
1. `build`: compiles `nodus-web-server` and the precompressed Trunk bundle inside
   `rust:1.100.1-bookworm` with `Swatinem/rust-cache`, `RUSTFLAGS=-D warnings`,
   `cargo fmt --all -- --check`, and host + `wasm32-unknown-unknown` `cargo clippy -- -D warnings`.
   Checks out `sdk`, `nodus-backend`, and `server-sdk` so workspace formatting resolves cleanly.
2. `image`: packages the runtime container from `Dockerfile.runtime` and publishes
   `ghcr.io/nodus-social/nodus-web:main`.

Deploy `nodus-web` to CT 100 (`nodus-ssr.service`) by streaming `/usr/local/bin/nodus-web-server`
(`root:root 0755`) and `/srv/nodus/` (`caddy:caddy`) out of the pulled image via stdout onto
`hyper:/tmp/nodus-web-extract` (never extract onto CT 118's ~7.8 GB root filesystem),
swapping atomically on CT 100, restarting `nodus-ssr.service`, verifying `active`, and
pruning the pulled image on CT 118.

Route `/api/session` ahead of `/api/*` in Caddy so the API proxy does not claim it:

```caddyfile
handle /api/session { reverse_proxy 127.0.0.1:8080 }  # before handle /api/*
handle /home { reverse_proxy 127.0.0.1:8080 }
handle / { reverse_proxy 127.0.0.1:8080 }
```

## The host must be able to reach the instance

The server calls the reader's instance directly (`verify_credentials`, `timelines/home`), so
it needs a route to it. When the SSR host and the instance share a machine behind Caddy,
the public name usually resolves to an address the container cannot reach (hairpin NAT):
the symptom is `POST /api/session` answering `401 token rejected` for a token that works in
the browser, because the verification never left the box. Point the name at loopback so
Caddy answers with the real certificate:

```sh
echo '127.0.0.1 mastodon.luxuride.eu nodus.luxuride.eu' >> /etc/hosts   # inside the SSR host
curl -s -o /dev/null -w '%{http_code}\n' https://mastodon.luxuride.eu/api/v1/instance  # 200
```

## What this does not do

* No server-side session renewal or refresh-token storage.
* The share page `/s/<host>/<id>` belongs to the recommender backend, not this server.
