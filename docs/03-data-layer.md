# 03 — Data layer

Status: draft · Last revised: 2026-11-06

The data layer is **in the SDK**, not in this repository. `sdk` defines the state
and the four ports it runs on; `web` supplies the browser implementations and
renders the result.

```text
web  ──renders──▶  sdk::AppState  ◀──mutates──  web dispatches sdk::Command
                        │
                        ├── InstanceApi   (nodus-protocol::NodusBrowserInstance)
                        ├── Discovery     (nodus-discovery: gloo-net to our API)
                        ├── Persistence   (WebPersistence: VersionedPersistence<BrowserPersistence>)
                        └── Clock         (SystemClock)
```

Consequences for this repository, stated once:

- there is no `src/api/`, `src/masto/`, `src/cache/` or `src/streaming/` here;
- `src/state/` contains one module, `bridge/`, which adapts SDK handles to Leptos
  signals and dispatches commands (its `feed/` and `session/` files are the verbs);
- views never call an HTTP endpoint directly — on either plane.

## `nodus-client-core` — the instance surface

The SDK does not ship a concrete HTTP client in M0; it ships the surface one must
satisfy:

```rust
pub trait InstanceApi {
    type Error: Debug;
    fn verify_credentials(&self) -> impl Future<Output = Result<Account, Self::Error>>;
    fn timeline(&self, kind: StreamKind, p: PageParams) -> impl Future<Output = Result<Page<Status>, Self::Error>>;
    fn tag_timeline(&self, tag: &str, p: PageParams)     -> impl Future<Output = Result<Page<Status>, Self::Error>>;
    fn status(&self, id: &str)                          -> impl Future<Output = Result<Status, Self::Error>>;
    fn status_context(&self, id: &str)                  -> impl Future<Output = Result<Context, Self::Error>>;
    fn notifications(&self, p: PageParams)              -> impl Future<Output = Result<Page<Notification>, Self::Error>>;
    fn account(&self, id: &LocalId)                     -> impl Future<Output = Result<Account, Self::Error>>;
    fn account_statuses(&self, id: &LocalId, p: PageParams) -> impl Future<Output = Result<Page<Status>, Self::Error>>;
    fn relationship(&self, id: &LocalId)                -> impl Future<Output = Result<Relationship, Self::Error>>;
    fn follow(&self, id: &LocalId)                      -> impl Future<Output = Result<Relationship, Self::Error>>;
    fn unfollow(&self, id: &LocalId)                    -> impl Future<Output = Result<Relationship, Self::Error>>;
    fn post_status(&self, draft: &Draft)                -> impl Future<Output = Result<Status, Self::Error>>;
    fn delete_status(&self, id: &str)                   -> impl Future<Output = Result<(), Self::Error>>;
}
```

Returning `impl Future` instead of `async fn` keeps the futures nameable, which is
what lets the browser implementation (`gloo-net`) and the native one (`reqwest`,
used by the sync worker) satisfy the same trait without `async-trait` boxing.
A companion `Streaming { type Error; fn subscribe(&self, kind: StreamKind) }`
covers the WebSocket side.

Pagination is `PageParams { max_id, since_id, limit }` → `Page<T> { items,
next_max_id }`; cursor-only, because Mastodon has no totals. Feature flags in the
client pick the transport: `wasm` (`gloo-net` + `web-sys::WebSocket`) or `native`
(`reqwest`, used by tests and tooling).

Tokens are `SecretString` at rest in the browser: the type cannot be
`Debug`-printed, and the only place it is interpolated into a URL is the streaming
endpoint, which requires it in the query string.

## Sign-in: PKCE in the browser

```text
1. instance picker           → GET https://host/api/v2/instance   (name, version, capabilities)
2. register the app once     → POST https://host/api/v1/apps
                              {client_name: "Nodus", redirect_uris: <client>/callback,
                               scopes: "read write follow push", website}
                              → client_id  (no client_secret: public client)
3. authorize                 → https://host/oauth/authorize?response_type=code&client_id=…
                                 &redirect_uri=…&scope=…&code_challenge=S256(verifier)
                                 &code_challenge_method=S256&state=…
4. code → token              → POST https://host/oauth/token  (grant_type=authorization_code,
                                 code, client_id, redirect_uri, code_verifier)
                              → access_token, created_at, scope
5. verify + persist          → verify_credentials → IndexedDB {host, client_id, access_token,
                                scope, account summary, created_at}
```

Details that matter:

- The `client_id` per host is cached, so signing in again does not re-register.
- `state` and `code_verifier` live in `sessionStorage` for the duration of the
  redirect, keyed by host, and are deleted on return (single-use).
- Scopes requested are the ones the client actually uses. `write:follows` is
  included because following is a first-class client action; our server never
  receives that scope unless the user grants background sync.
- A token created with `read write follow push` is a normal Mastodon session; the
  instance shows it under *Preferences → Authorized applications*, which is the
  revocation path we point users to in Settings. `push` is what the browser-push card
  needs on `GET /api/v1/push/subscription`.
- Sign-out: close the WebSocket, `POST https://host/oauth/revoke` with
  `client_id` + `token`, clear IndexedDB and `sessionStorage`, then (if sync was
  granted) `DELETE /api/v1/sync/token` on our API.

No token is ever sent to our API except on `PUT /api/v1/sync/token`, where it is
the subject of an explicit consent screen
([08-privacy.md](../../recommender/docs/08-privacy.md)).

## Our API client (`Discovery` port)

The SDK declares the second plane as its own trait, so an outage there cannot be
confused with a timeline outage:

```rust
pub trait Discovery {
    type Error: Debug;
    fn meta(&self)                     -> impl Future<Output = Result<Meta, Self::Error>>;
    fn feed(&self, cursor: Option<&str>)-> impl Future<Output = Result<AccountFeed, Self::Error>>;
    fn posts(&self, cursor: Option<&str>) -> impl Future<Output = Result<PostFeed, Self::Error>>;
    fn refresh(&self, feed_id: &str)   -> impl Future<Output = Result<(), Self::Error>>;
    fn send_events(&self, batch: &EventBatch) -> impl Future<Output = Result<(), Self::Error>>;
    fn set_sync(&self, enable: bool, telemetry_opt_in: bool) -> impl Future<Output = Result<(), Self::Error>>;
}
```

`SdkError::is_discovery_only()` exists so the UI can say "timelines are fine; the
Feed tab is degraded" instead of blanking the app.

Repository-side details (in the web implementation of this port):

- Base URL from `PUBLIC_API_BASE` (build-time `env!`/`option_env!`, overridable in
  development), one `gloo-net` wrapper.
- Attaches the Mastodon token as a bearer credential and `X-Contract-Version`
  from `nodus_shared::CONTRACT_VERSION`.
- On boot, `GET /api/v1/meta` is fetched once; the SDK caches it under
  `CacheKey::DiscoveryMeta` and the result gates features: an unknown `features`
  entry is not used, and `client_too_old` (426) short-circuits to an update screen
  instead of a broken feed.
- Error mapping: `ApiErrorBody` → typed `ApiError` → a toast or an inline card,
  never a panic and never a silent empty list.

## Impressions and dwell

Every card reports one impression, and it reports it when it leaves the screen
(D36): the tracker lives in `nodus_sdk::DwellTracker`, so the accounting — earliest
start per item, the 120-second cap, batching per feed — is tested natively, and the
browser code only reads `Date::now()`, calls `begin`/`finish`, and moves bytes.
Reporting on arrival instead would be cheaper and could never carry dwell; reporting
on both paths would double the denominator every rate is divided by, because the
server deduplicates on `(item_id, kind, client_ts)` and two sends have two
timestamps. A page-hide flush covers the cards still on screen when the tab closes,
which is the one hole this design accepts.

## Cache (`Persistence` port, `WebPersistence` in the browser)

The SDK decides *what* to cache and how to expire it; `web-client` wires
`WebPersistence` (`VersionedPersistence<BrowserPersistence>` in
`crates/web-client/src/state/bridge/persistence.rs`), storing schema-versioned,
TTL-wrapped (`7d`) base64 blobs under the isolated `localStorage` prefix
`nodus-sdk-cache:v1:`. Quota recovery evicts only `nodus-sdk-cache:v1:` keys
(never auth/session records) and falls back cleanly to an in-memory map when
`localStorage` is unavailable. `MemoryPersistence` remains the default in native
SDK tests.

The SDK also enforces in-memory LRU bounds (`CacheLimits` / `LruIndex`),
coalesces multi-step notifications (`AppState::batch`), preserves scrolled
timeline history with `LinkedChunk` / `GapToken`, deduplicates in-flight page
and timeline requests (`in_flight_pages` / `in_flight_timelines`), and persists
outgoing writes in `SendQueue` (`CacheKey::SendQueue`) with `online`/`offline`
listeners and automatic flush on reconnect. Profile posts and follower/following
lists paginate by `10`, using Nodus backend SQL filtering/sorting/offset cursors
with compact DOD client-side fallback for non-Nodus servers.

| Data | Store shape | TTL | Invalidation |
| --- | --- | --- | --- |
| Token + instance + client_id + account summary | one record | none | sign-out |
| Timeline pages | per `(instance, kind, params)`, max 5 pages | 5 min soft | streaming prepend; pull-to-refresh |
| Statuses by id | LRU, 500 entries | 24 h | edit/delete stream events |
| Notifications | max 3 pages | 1 min | streaming |
| Custom emoji | per instance | 24 h | manual refresh |
| Accounts | LRU, 500 entries | 1 h | follow/following change |
| Drafts | per compose target | none | explicit discard or successful post |
| Feed snapshot | **not cached** (server is the source of truth) | — | refetch on mount |

Rules:

- A cache schema version is stored with every record set; an upgrade drops
  incompatible stores instead of crashing on them.
- `navigator.storage.persist()` is requested once; if denied, the app runs
  memory-only and says so in Settings rather than silently losing drafts.
- Writes are batched (`transaction`) so a crash mid-update cannot leave a
  timeline pointing at half-written pages.
- The cache never stores a response that contained a token or a private note;
  only what the UI needs to render.

## State (`AppState`, bridged to signals)

The state tree lives in the SDK and is exposed to views through the bridge:

| SDK handle | Type | Notes |
| --- | --- | --- |
| `AppState::session` | `Option<Session>` | host, account id, acct, scopes; `Option`, guarded by routes. Never holds the token |
| `AppState::timelines` | `HashMap<TimelineKey, TimelinePage>` | key is `(Home\|Local\|Federated\|Tag(_), Option<tag>)` |
| `AppState::feed` | `FeedState` | accounts: items, cursor, `generated_at`, degraded flags, dismissed ids |
| `AppState::posts` | `PostFeedState` | posts: items, cursor, `generated_at`, degraded flags |
| `AppState::stream` | `StreamState` | `Disconnected`/`Connecting`/`Connected`/`Reconnecting{attempt}`/`Stopped` |

Web-only UI state (toasts, theme, modal stack) stays in Leptos signals — the SDK
has no opinion about anything that is not Mastodon data.

`state/bridge/` subscribes the four handles to one revision signal, so a view
reads `revision()` and then `with_sdk(|sdk| sdk.state().feed.borrow().visible())`.

The post half of the Feed tab is the same shape against `AppState::posts`: `load_posts`
replaces the list when called without a cursor and appends when called with one (the
SDK decides, because only it knows which case it is), and `PostFeedState::extend` drops
`item_id`s already shown — the server promises no repeats inside a snapshot, but a
snapshot can be re-requested, and a duplicated id is a duplicated view key.
That is the whole adapter; it is why the SDK can be tested on native.

Stale-while-revalidate is the default: mount renders cached data immediately,
then revalidates, and only shows a skeleton when there is nothing cached.

## Optimistic updates

Optimistic behaviour is expressed as SDK commands, not as component code, so the
same transition is testable without a browser.

**Optimistic, with rollback:** follow/unfollow, boost/unboost, favourite,
bookmark, delete status, mark notifications read.

**Never optimistic:** posting (a failed post must never look sent), media upload,
account migration, moderation reports.

Rollback is a captured inverse closure, not a re-fetch: re-fetching on failure
would also discard any stream events that arrived in between, which is a subtle
bug users notice as "my timeline jumped".

## Offline

- The service worker serves the app shell and hashed assets from `Cache-Control:
  immutable` + a precache manifest; a new version activates on next navigation
  (no surprise reloads while composing).
- Cached timelines and the last feed render offline behind a "showing cached
  content" badge; interactions queue in a small outbox (follow, boost, favourite,
  not-interested) and replay on reconnect in original order, idempotently.
- Compose offline is allowed for drafts only: sending requires the instance.
