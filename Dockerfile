# syntax is intentionally not pinned to a floating frontend image.
# Base images are pinned by tag AND digest (verified 2026-12-24 against Docker Hub).
# Dependabot (docker ecosystem) proposes digest/tag updates; review before merging.
ARG NODE_IMAGE=node:24.24.0-bookworm-slim@sha256:115c0283a4266dd3efe6c0cd3841738842d8fd66fb8b4fd2eebbaee2ff7d27b8
ARG RUST_IMAGE=rust:1.100.1-alpine3.25@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32
# Alpine for both: the binary is statically linked against musl, and Debian
# slim ships hundreds of medium+ findings that the CI gate rejects.
ARG RUNTIME_IMAGE=alpine:3.25.1@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e

# ---------------------------------------------------------------- frontend
FROM ${NODE_IMAGE} AS frontend
WORKDIR /app
ENV CI=true
# Install dependencies first for layer caching. package-lock.json must be committed.
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
# Copy the rest (see .dockerignore: node_modules, target, .env, charts, .git excluded)
# so any Vite/Tailwind/PostCSS config filename works without editing this file.
COPY . .
RUN npm run build

# ------------------------------------------------------------------- rust
FROM ${RUST_IMAGE} AS builder
WORKDIR /app
# Use the toolchain of the image; otherwise rust-toolchain.toml makes rustup
# download one, with rustfmt and clippy, on every build.
ENV RUSTUP_TOOLCHAIN=1.100.1
COPY . .
# Cargo.lock must be committed; --locked makes the build reproducible and fails
# loudly if the lockfile is missing or stale.
# Cache mounts speed rebuilds; the binary is copied out inside the same RUN
# because a cache-mounted target/ is not part of the layer.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked --bin task-tracker \
 && cp target/release/task-tracker /usr/local/bin/task-tracker \
 && strip /usr/local/bin/task-tracker

# ---------------------------------------------------------------- runtime
FROM ${RUNTIME_IMAGE} AS runtime
# apk upgrade: base images lag behind Alpine's own security fixes.
# tzdata: the framework's scheduler reads the system time zones at boot.
RUN apk upgrade --no-cache \
 && apk add --no-cache ca-certificates tzdata \
 && addgroup -S -g 10001 app \
 && adduser -S -D -H -u 10001 -G app -s /sbin/nologin app \
 && mkdir -p /app/storage/app/public \
             /app/storage/framework/cache/data \
             /app/storage/framework/sessions \
             /app/storage/framework/views \
             /app/storage/logs \
             /app/bootstrap/cache \
 && chown -R 10001:10001 /app/storage /app/bootstrap

WORKDIR /app
COPY --from=builder /usr/local/bin/task-tracker /app/task-tracker
# Built assets (public/build) plus any static files committed under public/.
COPY --from=frontend --chown=10001:10001 /app/public ./public
# The app must run from the app dir and reads its Blade-style views at runtime.
COPY --chown=10001:10001 resources/views ./resources/views

# Non-secret defaults only. APP_KEY, DATABASE_URL, ADMIN_* must be injected
# at runtime (Compose environment / Kubernetes Secret) — never baked into the image.
ENV APP_ENV=production \
    APP_DEBUG=false \
    DB_CONNECTION=postgres \
    SESSION_DRIVER=database \
    CACHE_STORE=database \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8080 \
    HOME=/tmp

USER 10001:10001
EXPOSE 8080

# Read-only-rootfs compatible: the only writable paths the app needs are
# /app/storage (mount a volume/emptyDir there) and /tmp (tmpfs/emptyDir).
# Sessions and cache live in PostgreSQL, so storage holds only uploads/logs.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD wget -q -O /dev/null "http://127.0.0.1:${SERVER_PORT:-8080}/up" || exit 1

# Default: serve. Subcommands pass straight through, e.g.
#   docker run --rm <image> migrate --force
#   docker run --rm <image> db:seed --force
#   docker run --rm <image> tasks:archive
#   docker run --rm <image> key:generate --show
ENTRYPOINT ["/app/task-tracker"]
CMD []
