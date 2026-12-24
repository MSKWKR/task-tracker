# Architecture

> Verified against the code on 2026-12-15 and by running both deployment
> shapes on 2026-12-24 (see the verification records in
> [README.md](README.md)).

## Overview

```
Browser (Vue 3 + Inertia client, Tailwind v4)
   │  HTTP to the app; HTTPS only if the operator puts a TLS-terminating
   │  reverse proxy / ingress in front (none is shipped: Compose binds
   │  loopback by default, Helm Ingress is disabled by default)
   ▼
Single binary: Laravel Rust 0.3.0 (beta) on Axum/Tokio
   ├── Routing, middleware (auth, CSRF, rate limit, security headers)
   ├── Controllers / handlers (owner-scoped task CRUD, status moves, archive/restore)
   ├── Inertia responses (server-driven page props; no separate public API)
   ├── Validation (server-side, authoritative)
   ├── Archive sweep (done ≥ 7 days → archived): on board/next/archive page
   │   loads, plus the `tasks:archive` console command (Helm CronJob)
   └── Static assets (built frontend bundle)
   │
   ▼
PostgreSQL (users, tasks, sessions, cache/cache_locks)
```

There is no separate API service, no message broker, no separate cache
tier, and no external SaaS dependency in the runtime path. Framework
session and cache state live in PostgreSQL tables (`SESSION_DRIVER=database`,
`CACHE_STORE=database`), not in a separate service. That is deliberate: the
smallest attack surface that satisfies the spec, and fully
portable/offline-capable apart from the initial image/dependency fetch.

## Components

### Backend — Laravel Rust 0.3.0 (beta)

- Rust application compiled to a **single binary**; Axum/Tokio provide the
  HTTP/async runtime underneath the framework.
- Beta status is an accepted, recorded risk (ADR-0001): exact version pinning,
  no floating upgrades, and regression tests around behavior we depend on.
- Responsibilities: authentication, session management, CSRF protection, rate
  limiting, input validation, owner-scoped data access, Inertia page props,
  archive scheduling, and the health endpoint `GET /up` (registered in
  `src/app.rs`; used by the Compose healthcheck, the Dockerfile
  `HEALTHCHECK`, and the Helm startup/readiness/liveness probes). In the
  pinned framework, `/up` reports only that the process booted — it does
  not query PostgreSQL, so a later database outage does not flip it.

### Frontend — Inertia + Vue 3 + Tailwind CSS v4

- Inertia couples server routes to Vue page components without a bespoke JSON
  API or client-side router state duplicating server truth (ADR-0002).
- Vue 3 single-file components; Tailwind v4 for styling. Frontend assets are
  built at image-build time (the `frontend` stage of the `Dockerfile` runs
  `npm ci` + `npm run build`; the runtime stage copies `public/`), not at
  container start. The CSP allows no inline styles, so the rules for
  Inertia's progress bar live in `app.css` instead of being injected.
- Client-side validation is UX only. Every limit is re-enforced server-side
  and, where expressible, in the database (see security.md).
- Drag-and-drop status changes have a button equivalent for every move
  (keyboard/accessibility and testability); both paths hit the same
  `POST /tasks/{id}/move` endpoint and validation
  (`resources/js/pages/Board.vue`, `resources/js/components/TaskCard.vue`).

### Database — PostgreSQL

- Sole datastore (ADR-0003). Migrations are the schema source of truth.
- No other stateful service. Sessions live in the PostgreSQL `sessions`
  table (`database/migrations/2026_12_15_000002_create_sessions_table.rs`;
  `SESSION_DRIVER=database` in `.env.example`, the `Dockerfile`, and Helm
  values); framework cache state lives in `cache` / `cache_locks`
  (migration `..._000003_...`; `CACHE_STORE=database`). Session payloads are
  not encrypted at rest by default (`SESSION_ENCRYPT` is unset everywhere
  shipped, framework default `false`).
- Session cookie (framework defaults, none overridden in shipped config):
  `HttpOnly`, `SameSite=Lax`, path `/`, 120-minute idle lifetime, not
  expire-on-close. `Secure` is set **only when `APP_URL` starts with
  `https://`** (`SESSION_SECURE_COOKIE` is unset in `.env.example`,
  `compose.yaml`, and the chart). Compose's example `APP_URL` is
  `http://localhost:8080`, so a Compose deployment behind a TLS proxy must
  update `APP_URL` to the public `https://` URL or the session cookie will
  not carry `Secure`. The app emits HSTS (`max-age=31536000;
  includeSubDomains`) when `APP_URL` is https or a trusted proxy
  (`TRUSTED_PROXIES`) reports `X-Forwarded-Proto: https`
  (`src/http/middleware/security_headers.rs`). Live smoke confirmed `HttpOnly; SameSite=Lax`
  (README verification record).

## Data model

### `users`

Migration `database/migrations/2026_12_15_000001_create_users_table.rs`:

| Column | Notes |
|---|---|
| `id` | Primary key |
| `name` | String, NOT NULL |
| `email` | Login identifier; unique, NOT NULL. Lowercased at provisioning and at login (`src/http/handlers/auth.rs`, `database/seeders/mod.rs`, `src/console/create_admin.rs`) |
| `email_verified_at` | Nullable timestamp; unused by any flow (no verification) |
| `password` | bcrypt `$2y$` hash, cost 12 (framework default; `BCRYPT_ROUNDS` unset in shipped config). Passwords over 72 bytes are rejected at hashing/validation. `#[serde(skip)]` on the model, so it never serializes into Inertia props |
| `remember_token` | Framework remember-me token column |
| `created_at` / `updated_at` | Timestamps |

One user is provisioned operationally, but nothing enforces a single row:
provisioning is `db:seed --force` with `ADMIN_EMAIL` / `ADMIN_PASSWORD`
(creates the admin only if that email is absent; re-running never updates
an existing user's password) or the `app:create-admin --email …` console command (password via
masked prompt or `ADMIN_PASSWORD` env, never argv; no-op if the email
exists; a different email creates an additional user). Authenticated
users change their password at `/password` (current password required,
rate-limited, sessions rotated); an operator resets a forgotten one with
`app:reset-password --email …`. There is **no email password-reset
route** in the codebase. No public registration endpoint exists — the full route table is
in `src/routes/web.rs` (ADR-0004). No hardcoded `user_id = 1` anywhere in
application code.

### `tasks`

Migration `database/migrations/2026_12_15_000004_create_tasks_table.rs`;
validation in `src/http/handlers/tasks.rs` and `src/domain.rs`:

| Column | Type / constraint | Notes |
|---|---|---|
| `id` | PK | |
| `user_id` | FK → `users.id`, NOT NULL, `ON DELETE CASCADE`; leading column of composite index `(user_id, archived_at, status, deadline)` | Owner. Every query scoped by it |
| `title` | `varchar(120)`, NOT NULL | Trimmed server-side; empty-after-trim and control characters rejected; ≤120 chars. No DB check for non-empty — the app validator is the only guard |
| `deadline` | `date` (date-only, no time, no timezone), NOT NULL | Invalid calendar dates (e.g. `2026-02-30`) rejected by input parsing (regression-tested) |
| `notes` | `text`, NOT NULL, default `''` | ≤2000 chars server-side; optional; NUL rejected. No DB length check. Rendered inert (Vue text interpolation, no `v-html`), never as HTML |
| `status` | Enumeration `pending` \| `working` \| `done` (DB check constraint), default `pending` | Unknown values rejected, never coerced silently |
| `done_at` | Timestamp, nullable | Set on transition to `done`; cleared on leaving `done`; retained while archived |
| `archived_at` | Timestamp, nullable | Set only by the archive sweep/command (no manual-archive route); cleared on restore — and also cleared by any status move, so moving an archived task un-archives it |
| `created_at` / `updated_at` | Timestamps | |

Invariants (each should have a regression test — see testing.md):

1. **Owner scoping.** Read/update/delete/move/archive/restore all filter by
   `user_id = current_user.id` in the query itself
   (`owned_task` in `src/http/handlers/tasks.rs`). A task belonging to
   another user is indistinguishable from a nonexistent one: generic 404,
   not 403 (regression-tested for every verb).
2. **`done_at` consistency.** `status = done` ⇔ `done_at IS NOT NULL`,
   maintained by the move/restore handlers and the seeder; there is no DB
   check constraint backing it. Archiving retains both `status = done` and
   the original `done_at`. Moving out of `done` clears `done_at` so the
   7-day archive clock restarts on the next completion. Moving a done task to
   `done` again changes nothing, and neither does restoring a task that is not
   archived.
3. **Archive rule.** A task whose `done_at` is at least 7×24h in the past
   (`done_at <= now − 7 days`, timestamp arithmetic, timezone-independent)
   is archived (`archived_at` set, status stays `done`). Triggers: an
   owner-scoped sweep runs on every board/next/archive page load
   (`Task::archive_due`, a write side effect on GET), and the all-users
   `tasks:archive` console command (`src/console/archive_tasks.rs`),
   run by the Helm CronJob (default `17 3 * * *` Etc/UTC,
   `concurrencyPolicy: Forbid`). Archived tasks leave the main board/next-deadlines
   views. Restore sets `status = done`, `done_at = now` (fresh 7-day grace
   period), and clears `archived_at`. Both run one conditional
   `UPDATE`, so concurrent runs and moves cannot archive a task that has just
   left `done`.
4. **Overdue.** `deadline < today` and `status != done` ⇒ overdue
   highlight. "Today" is the calendar day in `APP_TIMEZONE` (default UTC;
   `src/config/mod.rs`), and the new-task form uses the same day as its default.
   Archived tasks are always `done`, so they are never overdue.
5. **Ordering.** Board and next-deadlines: `deadline` asc, then `id` asc, which
   puts overdue tasks first. Archive: `archived_at` desc, then `id` desc.
6. **Task cap.** Creation is rejected with a form error at 1000 tasks per user,
   counting archived tasks (`TASK_CAP` in `src/domain.rs`).

### Seed data

`database/seeders/mod.rs`, run only when explicitly invoked
(`db:seed --force`): Compose runs migrations on start but not seeding; the
Helm migration Job likewise only migrates, and seeding is a manual step
(chart `NOTES.txt`). Seeding never runs silently on boot.

- Admin: created from `ADMIN_EMAIL` / `ADMIN_PASSWORD` if both are set and
  no user with that (lowercased) email exists; if either is empty the
  seeder is a complete no-op — example tasks included. An existing admin's
  password is never updated by re-seeding.
- Examples: only when `SEED_EXAMPLES=true` (default `false` in
  `.env.example` and Helm values). Five tasks, idempotency guard is
  existence of a task with the same `(user_id, title)` — archived examples
  count as existing and block re-seeding. Deleted (or renamed) examples
  **are resurrected** by the next seed run with `SEED_EXAMPLES=true`;
  there is no tombstone. Example deadlines are offsets from today in
  `APP_TIMEZONE` at seed time.

## Request flow (typical task mutation)

1. Request hits Axum; middleware chain runs: security headers
   (`src/http/middleware/security_headers.rs`: self-only CSP,
   `Referrer-Policy: same-origin`, `Permissions-Policy` denying
   camera/microphone/geolocation, plus framework
   `X-Frame-Options`/`X-Content-Type-Options`) → session/auth → CSRF
   verification (state-changing methods) → rate limit (login: 5 failed
   attempts/minute per email+IP, cleared on success,
   `src/http/handlers/auth.rs`).
2. Handler resolves current user from session; unauthenticated ⇒ redirect to
   login (Inertia-appropriate response), no data leaked.
3. Input validated server-side (lengths, date validity, enum membership,
   allowlisted fields only — `#[serde(deny_unknown_fields)]` input structs
   are the mass-assignment guard).
4. Query/mutation executed with `user_id` scoping in the same statement;
   no fetch-then-check race.
5. Inertia response re-renders page props from server state. There is no
   optimistic UI: drag-and-drop and buttons only post to the server and
   render the returned props (local state is limited to drag highlighting).

## Deployment shapes

- **Docker Compose:** app container + PostgreSQL container, no reverse
  proxy shipped. The app port binds `${APP_BIND:-127.0.0.1}:${APP_PORT:-8080}`
  (loopback by default); public TLS requires an operator-supplied proxy
  and an `https://` `APP_URL` (see session cookie note above). Postgres
  publishes no port. One-off services converge the database
  roles and migrate before the app starts, and a `backup` service writes daily
  dumps; seeding and restoring are explicit operator actions.
- **Helm:** Kubernetes chart for the same image. In-chart PostgreSQL is the
  default (`postgresql.enabled: true`, single-instance StatefulSet);
  external database via `postgresql.enabled=false` plus a `DATABASE_URL`
  in the pre-created Secret. Ingress is disabled by default and ships no
  TLS config; enabling TLS is the operator's. Least-privilege
  pod/container security contexts (non-root uid 10001, read-only root FS,
  drop ALL capabilities, dedicated ServiceAccount with
  `automountServiceAccountToken: false` and no RBAC); secrets via
  Kubernetes Secrets, never baked into the image or chart defaults.
- Same image artifact in both. No environment-specific builds.

See deployment.md for the runbook and ADR-0005 for rationale.

## Cross-cutting decisions

- **No public API.** Inertia props are the interface. Adding a token API later
  is a new attack surface and needs its own ADR + threat-model update.
- **No file uploads, no rich text, no markdown rendering of user input.**
  Notes are plain text rendered escaped. This removes whole vulnerability
  classes (stored XSS via rendering, upload RCE) by construction.
- **No third-party runtime calls.** No analytics, fonts, CDNs, or telemetry
  phoning home; assets self-hosted (no external URLs in `resources/` or
  `src/`; the CSP is self-only). Keeps the app offline-capable and removes
  supply-chain/tracking surface.
- **Deterministic, owner-controlled versions.** Exact pins everywhere the
  owner controls the version (ADR-0001, security.md dependency policy).

## Open questions

- Off-site backups: where the daily dumps go (deployment.md, "Backup and
  restore").
- One public name per deployment: the app answers only `APP_URL`'s host, so a
  public name and a tailnet name cannot both work without a code change.
