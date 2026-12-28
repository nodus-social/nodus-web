# AGENTS.md — nodus-web

Leptos SSR/CSR web frontend (Rust **edition 2024**, `nodus-web-server` + `nodus-web-client` wasm32). Renders SDK state over `nodus-protocol`; owns no scoring logic.

## Key Rules & Invariants

- **Canonical transport**: `nodus-web-client` (`wasm`) and `nodus-web-server` (`native`) depend directly on `nodus-protocol` (`sdk/crates/nodus`), with zero `nodus-mastodon` references. Full Mastodon & Misskey support remains enabled via `nodus-client-sdk` and `nodus-misskey`.
- **Browser persistence & lifecycle**:
  - `crates/web-client/src/state/bridge/persistence.rs` provides `WebPersistence` (`VersionedPersistence<BrowserPersistence>`), isolated under `localStorage` prefix `nodus-sdk-cache:v1:` with quota recovery and in-memory fallback (never touches auth/session keys).
  - Long-lived JS stream sink callbacks hold `WeakSdk` (`Sdk::downgrade`) to prevent `Rc<Sdk>` leaks.
  - One-shot `window` `online`/`offline` listeners pause/resume and flush `Sdk`'s persistent `SendQueue`; `stream.rs` dispatches `StreamChanged` and flushes on reconnect.
  - Request deduplication for pages and timelines is owned by `Sdk::ensure_page` / `Sdk::ensure_timeline` (no duplicate `thread_local! IN_FLIGHT` maps in the bridge).
- **Warnings, MSRV & CI**: `warnings = { level = "deny", priority = -1 }` in `Cargo.toml` and `RUSTFLAGS: -D warnings` in `.github/workflows/docker.yml`. Keep `#[cfg(test)] mod tests` at the **bottom** of source files. `web-shared`, `web-server`, `shell`, and `web-client` pin `rust-version = "1.85"` (no `Option::map_or_default`); avoid Rust 1.100 `clippy::needless_bool` (`if cond { return false; } true`).
- **Version tags only**: pin GitHub Actions and Docker base images to verified latest version tags (never commit hashes or `@sha256:` digests) with `Swatinem/rust-cache`.
- **Core-first SSR & CSR — paginate by 10, zero passive `"Loading…"` banners**:
  - Both signed-in and signed-out SSR render local and remote threads (`/@user@host/{id}`) and profiles (`/@user@host`), emitting `#nodus-page` JSON islands (`home`/`local`/`federated`, `thread`, `account`, `public_account`, `notifications`, `conversations`, `lists`, `scheduled`, `directory`, `search`, `favourites`, `bookmarks`).
  - `crates/web-client/src/state/bridge/seed.rs` adopts `#nodus-page` before mount (`adopt_pending()`).
  - `crates/web-client/src/router/prefetch.rs` commits synchronously in 0 ms on cache hits (including Feed `PostItem`s cached via `cache_feed_posts`), and fetches **only** the core entity (2.5 s bounded timeout, stale-click cancellation via `NAV_SEQ`) on cold links before swapping routes.
  - Default page size is `10`. Cold/backfilling SSR states render pure `aria-hidden="true"` `StatusCardSkeletonList` / `AccountRowSkeletonList` placeholders (`data-skeleton="account"` / status) instead of passive `"Loading…"` banners. Keep spinners only for explicit user actions (sign-in submit, media upload).
  - Filter bars remain mounted even when a filter/search returns 0 matches; counts reflect the account's actual total (e.g., `10 of 3338 loaded`).
- **Keyboard & focus a11y**:
  - Image/video/overflow/overlay buttons use inset `focus-visible` rings so `overflow-hidden` never clips keyboard highlights.
  - Blurred tiles behind `SensitiveOverlay` are non-interactive (`interactive: false`) until revealed; uncensoring hands focus to the first revealed control via `request_animation_frame`.
  - `ReactionPicker` and composer `EmojiToggle` dismiss on `Escape` (restoring focus) and capture-phase outside `pointerdown`.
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
- **Production deployment guardrail**: never extract the `nodus-web` Docker image onto CT 118 `/` (~7.8 GB). Note that `hyper`'s login shell is `fish` (wrap multi-line SSH commands in `bash -s <<'EOF'`) and CT 100's `nodus-ssr.service` executes **`/usr/local/bin/nodus-server`**. Stream `/usr/local/bin/nodus-web-server` and `/srv/nodus/` via `docker cp "$cid:..." -` to `hyper:/tmp/nodus-web-extract`, atomically swap the binary into `/usr/local/bin/nodus-server` (`root:root 0755`, keeping a timestamped backup) and `/srv/nodus/` (`caddy:caddy`), restart `nodus-ssr.service`, verify `active` + clean `journalctl`, prune the image on CT 118, and remove `/tmp/nodus-web-extract` on `hyper`.

## Local Checks

```bash
cargo fmt --all -- --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --exclude nodus-web-client -- -D warnings
RUSTFLAGS="-D warnings" cargo clippy -p nodus-web-client --target wasm32-unknown-unknown -- -D warnings
cargo test -p nodus-web
cargo test -p nodus-ui
```

Known pre-existing unrelated test failures:
- `nodus-pages`: 4 `SettingsSection::Media` tests in `pages::settings::nav::tests`
- `nodus-route`: `route::screens::settings::tests::appearance_gates_the_layout_editor_on_the_extension_surface`
- `nodus-web-server`: `document::tests::a_hydrated_card_carries_the_client_controls`, `pages::painting::the_appearance_page_links_to_the_layout_editor_only_where_nodus_is_served`
