# AGENTS.md — nodus-web

Leptos SSR/CSR web frontend (Rust **edition 2024**, `nodus-web-server` + `nodus-web-client` wasm32). Renders SDK state; owns no scoring logic.

## Key Rules & Invariants

- **Warnings & CI**: `warnings = { level = "deny", priority = -1 }` in `Cargo.toml` and `RUSTFLAGS: -D warnings` in `.github/workflows/docker.yml`. Keep `#[cfg(test)] mod tests` at the **bottom** of source files.
- **Version tags only**: pin GitHub Actions and Docker base images to verified latest version tags (never commit hashes or `@sha256:` digests) with `Swatinem/rust-cache`.
- **Core-first SSR & CSR — zero passive `"Loading…"` transitions**:
  - Both signed-in and signed-out SSR render local and remote threads (`/@user@host/{id}`) and profiles (`/@user@host`), emitting `#nodus-page` JSON islands (`home`/`local`/`federated`, `thread`, `account`, `public_account`, `notifications`, `conversations`, `lists`, `scheduled`, `directory`, `search`, `favourites`, `bookmarks`).
  - `crates/web-client/src/state/bridge/seed.rs` adopts `#nodus-page` before mount (`adopt_pending()`), populating `PUBLIC_STATUS`, `PUBLIC_ACCOUNT`, `THREAD_CONTEXT`, and the SDK store.
  - `crates/web-client/src/router/prefetch.rs` commits synchronously in 0 ms on cache hits (including Feed `PostItem`s cached via `cache_feed_posts`), and fetches **only** the core entity (2.5 s bounded timeout, stale-click cancellation via `NAV_SEQ`) on cold links before swapping routes.
  - Do not add passive `"Loading thread…"`, `"Loading replies…"`, `"Loading older posts…"`, or `"Loading followers…"` transition banners/spinners. Keep spinners only for explicit user actions (sign-in submit, media upload).
- **Mobile performance**:
  - Memoize (`Memo::new`) reactive reads driven by global `revision()` counters (`StatusCard`, `TimelineScreen`, `bridge`, `provider`, `misskey::reactions`).
  - Skip double-mounting newly scrolled-in `StatusCard`s after initial hydration (`HYDRATED` flag in `crates/web-client/src/routes/status/mod.rs`).
  - Cache 12×12 blurhash placeholders in `nodus-ui::blurhash` and precompute original post HTML once in `StatusBody`.
  - Keep sticky/fixed mobile top & bottom bars opaque without `backdrop-blur` and keep `[contain:layout_style]` on status cards.
- **Sensitive content reveal persistence**: `nodus-ui::sensitive` remembers per-status reveal/hide state across card/body/quote remounts on `wasm32` while remaining pure and stateless on SSR.
- **Media, translation & UI guards**:
  - Natural aspect ratios (`aspect-ratio: auto W / H; object-contain`).
  - Translation uses piece-based HTML tokenization + batched `format: "text"` requests with alternatives (preserving links, mentions, custom emoji) backed by Postgres caching (`0087_translations.sql`).
  - Preserve daisyUI theme and `nodus-ui` a11y, button, and typography guard tests (`cargo test -p nodus-ui`).
- **Production deployment guardrail**: never extract the `nodus-web` Docker image onto CT 118 `/` (~7.8 GB). Stream `/usr/local/bin/nodus-web-server` (`root:root 0755`) and `/srv/nodus/` (`caddy:caddy`) via `docker cp "$cid:..." -` to `hyper:/tmp/nodus-web-extract`, swap atomically onto CT 100, restart `nodus-ssr.service`, verify `active`, prune the image on CT 118, and remove `/tmp/nodus-web-extract` on `hyper`.

## Local Checks

```bash
cargo fmt --all -- --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --exclude nodus-web-client -- -D warnings
RUSTFLAGS="-D warnings" cargo clippy -p nodus-web-client --target wasm32-unknown-unknown -- -D warnings
cargo test -p nodus-ui
```

Known pre-existing unrelated test failures:
- `nodus-route`: `route::screens::settings::tests::appearance_gates_the_layout_editor_on_the_extension_surface`
- `nodus-web-server`: `document::tests::a_hydrated_card_carries_the_client_controls`, `pages::painting::the_appearance_page_links_to_the_layout_editor_only_where_nodus_is_served`
