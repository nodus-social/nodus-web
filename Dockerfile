# syntax=docker/dockerfile:1

# The Nodus web image: the SSR shell, the precompressed trunk bundle and Caddy in one
# image. One image serves two compose services: `nodus-web` runs the shell on 3000,
# `caddy` owns the single origin and the asset rule. They share the bundle because
# Caddy's `file_server` serves it straight from disk.
#
# The build context is NOT this repository's root. The workspace reaches `sdk/` by
# `../../../sdk/...` and `nodus-web-server` reaches `nodus-backend/crates/transport` by
# `../../../nodus-backend/...`, so the context root must be a superproject-shaped tree
# with the three repositories side by side:
#
#   <context root>/
#   ├── web/            this repository (the Dockerfile is web/Dockerfile)
#   ├── sdk/            nodus-social/nodus-sdk
#   └── nodus-backend/  nodus-social/nodus-backend
#
# Build from that context root:
#
#   docker build -f web/Dockerfile -t ghcr.io/nodus-social/nodus-web:dev .
#
# `web/Dockerfile.dockerignore` is BuildKit's Dockerfile-specific ignore file for this
# build; its patterns are relative to the context root.
#
# Published images: `.github/workflows/docker.yml` builds and pushes this Dockerfile to
# GHCR as `ghcr.io/nodus-social/nodus-web` (branch, PR, semver, sha, and `latest` on the
# default branch). The image carries the shell, the bundle and Caddy, but no Caddyfile:
# like the superproject's `integration/Dockerfile.web`, the routing config is mounted at
# runtime, so a route edit is a restart rather than a rebuild.
#
# The prebuilt tools (trunk, binaryen, @tailwindcss/oxide) are x86_64/linux-gnu releases,
# so the image is built for linux/amd64.

ARG RUST_VERSION=1-bookworm
# Trunk only ships gnu binaries, so the pin must stay at a release built against a glibc
# bookworm (2.36) still provides. 0.22.1 does start here, but the loader prints a
# `weak version 'GLIBC_2.39' not found` warning for it; 0.21.14 is the newest release that
# starts clean, so it is pinned. A future bump must be smoke-tested with `trunk --version`
# inside this stage before the wasm build is attempted (see the RUN below).
ARG TRUNK_VERSION=0.21.14
# The wasm optimizer is pinned too. bookworm's binaryen is 108, whose wasm-opt output
# breaks wasm-bindgen 0.2.130's externref tables (the bundle then dies with
# `WebAssembly.Table.set(): Argument 1 is invalid`), so a matching binaryen release is
# fetched here and trunk is told not to fetch one itself.
ARG WASM_OPT_VERSION=version_123
# bookworm's nodejs 18 is below Tailwind 4's declared engine floor (>=20), so the bundle
# stage takes node 22 from its own image rather than apt.
ARG NODE_VERSION=22-bookworm-slim

FROM rust:${RUST_VERSION} AS shell
WORKDIR /src
COPY . /src
# COPY stamps every file with the same mtime, and cargo's freshness check compares mtimes:
# with a warm target cache, an unchanged mtime makes cargo believe a crate is up to date
# and can ship stale code. Touching the sources costs the incremental cache and buys a
# build that matches the context.
RUN find /src -type f \( -name '*.rs' -o -name 'Cargo.toml' -o -name 'Cargo.lock' \) \
      -exec touch {} +
WORKDIR /src/web
# The cargo registry and the target directory are cache mounts: the first build pays for
# the dependency graph, later builds only recompile what changed. The binary is copied
# into the stage afterwards, because a cache mount itself is not part of the image.
# --locked is deliberately absent: the committed Cargo.lock predates the sibling sdk and
# nodus-backend checkouts it resolves against, and regenerating it would edit this
# repository. Cargo resolves inside the image layer instead, so the checkout is untouched.
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=nodus-cargo-registry \
    --mount=type=cache,target=/usr/local/cargo/git,id=nodus-cargo-git \
    --mount=type=cache,target=/src/web/target-server,id=nodus-web-server-target \
    CARGO_TARGET_DIR=/src/web/target-server \
    cargo build --release --bin nodus-web-server \
 && mkdir -p /out \
 && cp target-server/release/nodus-web-server /out/

FROM node:${NODE_VERSION} AS node-dist

FROM rust:${RUST_VERSION} AS bundle
# Global ARGs are out of scope after FROM, so the pinned versions are re-declared here.
ARG TRUNK_VERSION=0.21.14
ARG WASM_OPT_VERSION=version_123
ARG NODE_VERSION=22-bookworm-slim
# bookworm's nodejs 18 is below Tailwind 4's declared engine floor (>=20), so the bundle
# stage takes node 22 from its own image. trunk and wasm-opt are pinned prebuilt releases,
# because compiling either would cost more than the artifacts they produce. gzip and zstd
# precompress the bundle below; both are required.
RUN apt-get update \
 && apt-get install -y --no-install-recommends curl ca-certificates xz-utils gzip zstd \
 && rm -rf /var/lib/apt/lists/*
COPY --from=node-dist /usr/local/bin/node /usr/local/bin/node
COPY --from=node-dist /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -sf ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
 && ln -sf ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
 && node --version \
 && npm --version
RUN curl -fsSL --retry 5 --retry-delay 2 --max-time 600 \
      "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" \
      | tar -xz -C /usr/local/bin trunk \
 && trunk --version
RUN curl -fsSL --retry 5 --retry-delay 2 --max-time 600 \
      "https://github.com/WebAssembly/binaryen/releases/download/${WASM_OPT_VERSION}/binaryen-${WASM_OPT_VERSION}-x86_64-linux.tar.gz" \
      | tar -xz -C /tmp \
 && install -m 0755 "/tmp/binaryen-${WASM_OPT_VERSION}/bin/wasm-opt" /usr/local/bin/wasm-opt \
 && rm -rf "/tmp/binaryen-${WASM_OPT_VERSION}"
ENV TRUNK_TOOLS_WASM_OPT_VERSION=${WASM_OPT_VERSION}
RUN rustup target add wasm32-unknown-unknown

WORKDIR /src
COPY . /src
# Same mtime trap as the shell stage: touching the sources makes every fingerprint older
# than the sources it describes, so a warm cache cannot hide a changed crate.
RUN find /src -type f \( -name '*.rs' -o -name 'Cargo.toml' -o -name 'Cargo.lock' \) \
      -exec touch {} +
WORKDIR /src/web
RUN npm ci --no-audit --no-fund --include=optional
# npm 9 drops the platform binary of @tailwindcss/oxide that the lockfile names as an
# optional dependency, so the native module is installed explicitly at the version npm
# resolved. Without it the tailwind 4 CLI cannot load its native plugin.
RUN node -e "const {version} = require('./node_modules/@tailwindcss/oxide/package.json');\
require('child_process').execSync('npm install --no-save --no-audit --no-fund @tailwindcss/oxide-linux-x64-gnu@' + version, {stdio: 'inherit'});"
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=nodus-cargo-registry \
    --mount=type=cache,target=/usr/local/cargo/git,id=nodus-cargo-git \
    --mount=type=cache,target=/src/web/target,id=nodus-web-wasm-target \
    set -eu; \
    node js/build.mjs; \
    node js/css.mjs; \
    trunk build --release; \
    find dist -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.css' \) | sort > /tmp/assets; \
    count=0; \
    while IFS= read -r file; do \
      [ -n "$file" ] || continue; \
      gzip -9 -n -k -f "$file"; \
      zstd -19 -q -f "$file" -o "$file.zst"; \
      count=$((count + 1)); \
    done < /tmp/assets; \
    rm -f /tmp/assets; \
    if [ "$count" -eq 0 ]; then \
      printf 'precompress: no .wasm/.js/.css files under %s\n' /src/web/dist >&2; \
      exit 1; \
    fi; \
    printf 'precompress: %s asset(s) in /src/web/dist now have .gz and .zst siblings\n' "$count"

FROM debian:bookworm-slim AS runtime
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      caddy curl ca-certificates tini \
 && rm -rf /var/lib/apt/lists/*

COPY --from=shell /out/nodus-web-server /usr/local/bin/nodus-web-server
COPY --from=bundle /src/web/dist/ /srv/nodus/
# The Caddyfile is not baked in: like the superproject's integration image, the routing
# config is mounted at runtime. Compose bind-mounts a Caddyfile into the caddy service,
# so a route edit is a restart rather than a rebuild.

# Same uid as the API image's nodus user: the `nodus-data` volume is shared, and whichever
# container mounts it first stamps its ownership on the volume root. The shell writes
# sessions.json under /var/lib/nodus and Caddy stores its certificates in caddy/.
RUN useradd --system --uid 10001 --create-home --home-dir /var/lib/nodus nodus \
 && mkdir -p /var/lib/nodus/caddy \
 && chown -R nodus:nodus /var/lib/nodus /srv/nodus

USER nodus
WORKDIR /var/lib/nodus

EXPOSE 3000 8080
ENTRYPOINT ["/usr/bin/tini", "--"]
# Compose overrides the command for both services (`nodus-web` runs `nodus-web-server`,
# `caddy` runs `caddy run`), so the default only serves a bare `docker run`: the shell
# listens on 127.0.0.1:8080 by default, reads its bundle from /srv/nodus and keeps
# sessions in /var/lib/nodus/sessions.json. A deployment still sets NODUS_LISTEN (the
# compose service binds 0.0.0.0:3000) and NODUS_INSTANCE_HOST through the environment.
CMD ["nodus-web-server"]
