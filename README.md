# Task Tracker

A small, self-hostable task board: Pending / Working / Done columns, tasks with
a title, a date-only deadline, and notes. Drag or tap to move, overdue tasks are
highlighted, done tasks auto-archive after 7 days (recoverable), and a
next-deadlines view lists what's due soonest, overdue first.

Built with **Laravel Rust 0.3.0** (beta; Axum/Tokio, single binary) +
**Inertia + Vue 3 + Tailwind CSS v4**, backed by **PostgreSQL**. Single-user
login (no public registration) with a multi-user-ready schema
(`users` + `tasks.user_id`, owner-scoped queries throughout).

You control every package version: exact pins in `Cargo.toml`/`package.json`,
committed lockfiles, digest-pinned base images, SHA-pinned GitHub Actions, and
Dependabot proposing updates you review. No platform runtime, no hosted
dependencies, nothing phones home.

> **No license.** This repository is published without a license file; all
> rights reserved by default. See `knowledge/decisions/0006-no-license-public-repo.md`.

## Quick start (Docker Compose)

```sh
sh scripts/init-env.sh        # writes .env with random secrets
# set APP_URL, APP_TIMEZONE and ADMIN_EMAIL in .env, then:
docker compose up -d --build  # db -> db-init (roles) -> migrate -> app on 127.0.0.1:8080
docker compose --profile seed run --rm seed   # once: create the admin
docker compose ps             # app, db and backup should be healthy
```

The first login password is `ADMIN_PASSWORD` in `.env`.

The seed service creates the admin from `ADMIN_EMAIL`/`ADMIN_PASSWORD`
(idempotent) and, if `SEED_EXAMPLES=true`, a few labeled example tasks; it
is the only service that receives `ADMIN_PASSWORD`. Database access is
least-privilege: the app connects as `task_tracker_app` (DML only),
migrations as `task_tracker_migrator` (DDL), and the bootstrap superuser
is used only by the db container and the one-off `db-init` role job. In
production the app refuses to boot with placeholder/weak secrets. Put a
TLS reverse proxy (Caddy, cloudflared, `tailscale serve`) in front for public
use, and set `APP_URL=https://…` (session cookies get `Secure`, responses carry
HSTS) and `TRUSTED_PROXIES` (the login rate limit then counts each client
instead of the proxy; see `.env.example` for the value).
Change the admin password afterwards on the in-app Password page. If you get
locked out: `docker compose run --rm app app:reset-password --email you@…`.

Done tasks are archived when a page loads, so Compose needs no scheduler.

`bash scripts/smoke.sh` runs all of this in a throwaway project, including
login, backup and restore. CI runs the same script.

## Kubernetes (Helm)

```sh
helm install task-tracker charts/task-tracker \
  --set image.repository=<your-registry>/task-tracker \
  --set image.tag=<tag> \
  --set ingress.enabled=true \
  --set 'ingress.hosts[0].host=tasks.example.com' \
  --set 'ingress.hosts[0].paths[0].path=/' \
  --set 'ingress.hosts[0].paths[0].pathType=Prefix' \
  --set config.appUrl=https://tasks.example.com \
  --set config.trustedProxies=<pod CIDR, e.g. 10.42.0.0/16>
```

Create the Secret first; `knowledge/deployment.md` has the command.

The chart runs the same image non-root with a read-only root filesystem,
dropped capabilities, seccomp `RuntimeDefault`, resource limits, `/up`
probes, a default-deny NetworkPolicy, db-init + migration Jobs
(post-install/post-upgrade hooks; least-privilege DB roles), an optional
one-off seed Job, and an archive CronJob. PostgreSQL can run in-cluster
(StatefulSet + PVC, default) or external via a Secret. See
`knowledge/deployment.md` for values, secrets handling, backup/restore, and
upgrade/rollback.

## Local development

Requires Rust 1.99+ (pinned 1.100.1 via `rust-toolchain.toml`), Node LTS, and
PostgreSQL.

```sh
cp .env.example .env        # point DATABASE_URL at your Postgres
cargo run -- key:generate   # writes APP_KEY into .env
cargo run -- migrate
ADMIN_EMAIL=you@example.com ADMIN_PASSWORD=… SEED_EXAMPLES=true cargo run -- db:seed
npm ci && npm run build     # rebuild after frontend changes
cargo run                   # http://127.0.0.1:8080 (SERVER_PORT in .env)
```

Useful commands (same binary): `route:list`, `migrate --force`,
`db:seed --force`, `tasks:archive`, `app:create-admin --email …` (password via
`ADMIN_PASSWORD` env or masked prompt — never argv),
`app:reset-password --email …` (same; also signs that user out everywhere),
`schedule:run`, `key:generate --show`.

## Tests (offline)

The regression suite needs no network after dependency fetch; the only
database is a local/test PostgreSQL (the test user needs create-database
permission for per-test isolation).

```sh
cargo fetch && npm ci
DATABASE_URL=postgres://postgres@127.0.0.1:5432/task_tracker_test cargo test --offline
npm test
```

They cover login and rate limits (also behind a proxy), CSRF, owner scoping,
validation, archiving, time zones and password reset. The exact mapping and the
known gaps are in `knowledge/testing.md`.

## Security

- Least privilege everywhere; no external scripts/fonts/trackers/CDN — the
  CSP is self-only. User text is rendered as text (Vue interpolation, never
  `v-html`); queries are parameterized; errors are generic.
- Strict server-side validation: status enum, real `YYYY-MM-DD` dates,
  title ≤ 120, notes ≤ 2000, unexpected fields rejected, 1000-task cap.
- CSRF + encrypted, HttpOnly, SameSite=Lax session cookies (database-backed,
  revocable); login rate-limited (5 failures/min per email+IP); session ID
  and CSRF token rotate on login/logout.
- Dependency bar: **medium-or-worse vulnerabilities block CI** (Trivy
  image + filesystem scans at MEDIUM,HIGH,CRITICAL with
  `ignore-unfixed: false`, `npm audit --audit-level=moderate`, cargo
  audit via `scripts/check_cargo_audit.py`), plus gitleaks secret
  scanning and CodeQL SAST (Rust, JS/TS, Actions). No path filters, so
  no change can skip the gates; a weekly schedule re-audits. Both images
  scanned clean at medium+ on 2026-12-24. The first GitHub Actions run and
  branch protection are not yet verified — see
  `knowledge/decisions/0007-github-free-ci-constraints.md`.

Full threat model: `knowledge/security.md`.

## Environment variables

See `.env.example` (annotated). Key ones: `APP_KEY` (secret, per-environment),
`APP_ENV`, `APP_DEBUG` (must be `false` in production), `APP_URL`,
`APP_TIMEZONE`,
`DATABASE_URL`, `SESSION_DRIVER=database`, `CACHE_STORE=database`,
`SERVER_HOST`, `SERVER_PORT`, `ADMIN_EMAIL`, `ADMIN_PASSWORD`,
`SEED_EXAMPLES`, `TRUSTED_PROXIES`, and the Compose role passwords
(`POSTGRES_PASSWORD`, `MIGRATOR_PASSWORD`, `APP_DB_PASSWORD`,
`BACKUP_DB_PASSWORD`).

## Backup / restore

The Compose `backup` service writes a checked dump every day and keeps the
newest 30. **They are on the same disk as the database**, so copy them to
another machine too.

```sh
docker compose exec backup backup.sh once        # back up now, e.g. before upgrades
docker compose stop app backup                   # restore the newest one:
docker compose --profile restore run --rm restore latest
docker compose up -d
```

Off-site copies, restoring a particular file and Helm: `knowledge/deployment.md`.

## Documentation

Start at [`knowledge/README.md`](knowledge/README.md): architecture, ADRs for
the major choices (Laravel Rust beta + pinning, Vue/Inertia/Tailwind, Postgres,
auth model, Compose+Helm, no-license, GitHub Free CI), security, testing,
deployment runbook, and troubleshooting.
