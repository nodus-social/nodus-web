# Design documentation — client

These documents describe the **client**: a complete Mastodon web client in Rust
(Leptos → WebAssembly).

Status: **draft** — written before implementation. Each document carries its own
status line.

The client meets the backend at the SDK (`sdk/`), which **owns the client's state**: this
client renders SDK state and dispatches commands. Its document set is
[`sdk/docs/`](../../sdk/docs/README.md) — read
[02-architecture.md](../../sdk/docs/02-architecture.md) for the state model this
client renders, and [03-contract.md](../../sdk/docs/03-contract.md) for the wire
contract.

```text
Nodus/          ← superproject (submodules, .devcontainer)
├── sdk/          nodus-protocol, -client-core, -client-sdk · docs/
└── web/          this repository: crates/* · docs/ ← you are here
```

## Reading order

| Doc | Contents |
| --- | --- |
| [01-scope.md](01-scope.md) | What the client is, why Leptos, parity matrix, non-goals |
| [02-architecture.md](02-architecture.md) | Crate layout, routes, state ownership, streaming, deployment |
| [03-data-layer.md](03-data-layer.md) | Contract client, transports, token/PKCE, IndexedDB cache, optimistic updates |
| [04-ui.md](04-ui.md) | Rendering rules, sanitization, virtualization, theming, a11y, i18n |
| [05-quality.md](05-quality.md) | Performance budget, testing, CI, release, risks |
| [06-ssr.md](06-ssr.md) | The server-rendered first page: the opaque cookie, the island the client adopts, deployment |

## The claim this repository must satisfy

It is a client people will actually use daily — not a demo shell. It talks to any
Mastodon-compatible instance, renders the instance's own timelines and threads, and
uses the Nodus backend only for the extensions that instance serves.

## Conventions

- Markdown, one H1 per file, numbered files, `Status:` line at the top.
- Backend behaviour is **linked, never restated**: the wire format and client state
  live in `sdk`.
- Any statement about "the instance" means a third-party Mastodon-compatible
  server we do not control; treat its responses as untrusted input.

## Open questions

1. **Instance software matrix.** Which non-Mastodon servers must work in M2
   (Akkoma, GoToSocial, Pleroma)? Assumed: Mastodon ≥ 4.2 is the only *supported*
   target at M2, with graceful degradation elsewhere.
2. **Embedded media policy.** Proxy nothing (status quo, recommended) vs a
   privacy-preserving image proxy. Assumed: no proxy; direct media with
   `Referrer-Policy: no-referrer`.
3. **Hosting for `dist`.** Any static host/CDN works; the constraint is a
   wildcard-free CSP and immutable hashed assets. Assumed: static host, versioned
   deploys, SPA fallback to `index.html`.
4. **PWA vs installable app.** Assumed PWA only (no app-store packaging) until
   M5.

## Legal footprint

Nodus is not affiliated with, endorsed by, or sponsored by Mastodon GmbH.
"Mastodon" is a trademark of Mastodon GmbH, used in these documents only to
describe compatibility. Two client obligations follow from that, and both are
part of the release checklist in [05-quality.md](05-quality.md):

- the about screen carries the standard "not affiliated with Mastodon GmbH"
  disclaimer;
- no Mastodon logo, wordmark or instance artwork is bundled — the client ships
  its own icon or none.
