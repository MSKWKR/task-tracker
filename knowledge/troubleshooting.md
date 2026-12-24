# Troubleshooting

Symptom → likely cause → check → fix. Service names, ports, paths, and
command shapes below match the tree as of 2026-12-24
(`compose.yaml`: services `app`/`db`/`backup`, app on `127.0.0.1:8080` by
default; Helm release `task-tracker`: Deployment/Service `task-tracker`,
Postgres `task-tracker-postgres`, health path `/up`). Correct an entry when it
does not match what you see, and add one whenever a real incident is diagnosed —
future-you is the audience.

## App won't start

- **Exits immediately, config error in logs.** Missing/invalid required
  env var (`DATABASE_URL`, `APP_KEY`). Check: `docker compose logs app` /
  `kubectl -n task-tracker logs deploy/task-tracker`; diff env against
  `.env.example` and the deployment.md table, including that no
  `CHANGE_ME` placeholder survived. The message names the
  variable, never the value: `refusing to start: …` for missing, placeholder
  or weak secrets (`src/secrets.rs`), `the environment is invalid: …` for a
  value that does not parse, such as `TRUSTED_PROXIES=1` or an unknown
  `APP_TIMEZONE` (`src/config/mod.rs`).
- **400 Bad Request on every page, but `/up` works.** The app answers only the
  host in `APP_URL` and its subdomains. Set `APP_URL` to the name in the
  browser's address bar, and check that the proxy passes `Host` on.
- **`Pool overlaps with other one on this address space` (Compose).** Another
  network uses `FRONTEND_SUBNET`. Pick a free one in `.env` and adjust
  `TRUSTED_PROXIES` to its first address.
- **Cannot connect to Postgres.** DB not up yet, wrong host (in Compose
  the host is the service name `db`, not `localhost` — `compose.yaml`
  overrides `DATABASE_URL` accordingly, so a hand-edited `.env` URL
  pointing elsewhere is ignored under Compose; in Helm in-cluster mode
  the host is `task-tracker-postgres`), wrong credentials (password not
  URL-safe, or `POSTGRES_PASSWORD` in `.env`/Secret not matching the
  password the existing DB volume was initialized with — changing it in
  `.env` does not change it inside an initialized volume), or a DB
  volume from an older major version. Check `docker compose ps`, `db`
  logs, and that the values match. Compose waits for the `db`
  healthcheck, then runs `db-init` and `migrate`; if one of them fails, `app`
  does not start and `docker compose logs db-init migrate` says why. In Helm
  the one-off Jobs retry every 5s. `/up` does not check the DB, so it stays 200
  during an outage while pages fail.
- **Port already in use (Compose).** Another process/container holds the
  published port. Check `docker compose ps` and host listeners; change
  `APP_PORT` (host-side, default 8080) or `APP_BIND` in `.env`, not the
  container port (`SERVER_PORT` is forced to 8080 by `compose.yaml`).
- **Crash loop in Kubernetes.** `kubectl -n task-tracker describe pod`
  (events: image pull, probe failures, OOM) then
  `kubectl -n task-tracker logs --previous deploy/task-tracker`.
  ImagePullBackOff ⇒ `image.repository` still the `ghcr.io/OWNER/…`
  placeholder, wrong tag/digest, or missing pull secret; OOMKilled ⇒
  memory limit is 512Mi by default (`values.yaml` `resources.limits`) —
  raise it or find the leak; probe failure ⇒ all three probes hit
  `GET /up` on port 8080, so check the app actually listens there
  (`config.serverPort`) and whether the migration Job
  (`task-tracker-migrate`) has completed — on first install app pods
  legitimately fail readiness until it does. Missing Secret keys
  (`APP_KEY`, `ADMIN_PASSWORD`, `POSTGRES_PASSWORD`/`DATABASE_URL` in
  `task-tracker-secrets`) show up as CreateContainerConfigError.

## Login problems

- **Correct password rejected.** Caps/whitespace, or the user was never
  provisioned: seeding is manual (`db:seed --force`) and silently does
  nothing if `ADMIN_EMAIL`/`ADMIN_PASSWORD` are empty
  (`database/seeders/mod.rs`). Check which user exists in the DB (query
  `users`, never print hashes into tickets/logs). Re-running
  `db:seed` with a new `ADMIN_PASSWORD` does not change an existing user.
  Forgotten password:
  `docker compose run --rm app app:reset-password --email you@example.com`
  (Kubernetes: `kubectl -n task-tracker exec -it deploy/task-tracker --
  /app/task-tracker app:reset-password --email …`). It prompts for the new
  password and signs that user out everywhere.
- **Locked out / rate-limited on login.** Working as designed: only
  failures count, keyed by email + client IP, limit **5 failures per
  minute** (`Limit::per_minute(5)` in `src/http/handlers/auth.rs`),
  cleared on success. Wait out the minute. If it triggers on legitimate
  use behind a proxy, `TRUSTED_PROXIES` is missing or wrong, so everyone shares
  the proxy's address. The address the app sees is in the `sessions` table:
  `docker compose exec db psql -U task_tracker_admin task_tracker -c
  "select ip_address from sessions order by last_activity desc limit 5"`.
- **Login succeeds then immediately bounces back to login.** Session
  cookie not sticking: `Secure` cookie over plain HTTP (cookie gets
  `Secure` when `APP_URL` is `https://…` — so an https `APP_URL` while
  actually serving http, or vice versa behind a proxy, breaks or
  weakens this), wrong `APP_URL` host, clock skew, or the session store
  unavailable (sessions are database-backed, `SESSION_DRIVER=database`;
  check the DB and the `sessions` table). Verified live at delivery:
  cookie is `HttpOnly; SameSite=Lax` (knowledge/README.md). This is the
  classic "works on localhost, breaks behind proxy" failure.
- **CSRF token mismatch.** Not a 419 in this app: an expired token on an
  Inertia visit redirects back (303) with the flash "The page expired.
  Please try again." (`src/app.rs`); a non-Inertia request gets the
  framework's bare 403. Stale page after session rotation/deploy,
  cookie blocked, or proxy stripping headers are the usual causes.
  Hard-refresh; if persistent, check SameSite vs cross-site embedding
  and that the frontend sends the token on drag-move/archive requests
  too, not just forms.

## Task behavior surprises

- **Task not highlighted overdue / highlighted a day early.** Deadline
  is a plain `date`; overdue means deadline < today and status ≠ `done`, where
  "today" is the day in `APP_TIMEZONE`. With the default `UTC` the day changes
  at 08:00 in Taipei: set `APP_TIMEZONE`.
- **Done task not archived after 7 days.** Archive is timestamp-based:
  `done_at` at least 7×24h old, not 7 calendar days, so a task finished
  at 23:00 archives after 23:00 on day 7. It also only happens when a
  trigger runs — but note the board/next/archive page loads run a lazy
  sweep for the current user (`Task::archive_due` in
  `src/models/task.rs`), so "not archived" after viewing the
  board means `done_at` is null/recent, not that a scheduler is down.
  Check `done_at`/`archived_at` in the DB; for the scheduled path check
  the Helm CronJob `task-tracker-archive` (03:17 UTC default). Manual trigger:
  `docker compose run --rm app tasks:archive`
  — it prints `Archived N task(s).`
- **Task archived too early / restored task in wrong status.** Moving a
  task out of `done` clears `done_at` (and `archived_at`); moving into
  `done` stamps a fresh `done_at` (`move_task`). Restore deliberately
  returns the task to `done` with a fresh `done_at`, so it gets a full
  new 7-day grace period (`restore`). Behavior differing from that is a
  bug — write the regression test first (testing.md).
- **Drag-and-drop doesn't move, buttons do (or vice versa).** Both paths
  must hit the same endpoint, `POST /tasks/{id}/move` with a `status`
  field (`src/routes/web.rs`); there is no separate drag endpoint.
  Check browser console + network tab for the move request and its
  status; if only one path fails, the divergence is frontend-side.
- **Title/notes rejected at seemingly-valid length.** Limits are title ≤120,
  notes ≤2000 characters, not bytes: CJK and emoji count once. The browser's
  own `maxlength` counts most emoji twice, so it stops a little earlier.
- **Example tasks reappeared / duplicated.** Expected under the actual
  seed semantics: with `SEED_EXAMPLES=true`, `db:seed` recreates any of
  the 5 example tasks whose exact title is missing for the admin user
  (`database/seeders/mod.rs`) — deleting examples and re-seeding brings
  them back, and renaming one makes the original reappear alongside it.
  Fix: keep `SEED_EXAMPLES=false` (the shipped default) outside demo
  installs. Duplicates with identical titles, however, would mean the
  title-exists guard is broken — add the idempotency regression case.

## Data / database

- **`backup` is unhealthy.** No dump in the last 26 hours. See
  `docker compose logs backup`: usually a full disk, or a `BACKUP_DIR` that uid
  70 cannot write to.

- **Migration failed mid-deploy.** Stop; do not restart-loop against a
  half-migrated schema. In Compose the `migrate`
  service fails and `app` stays down: `docker compose logs migrate`. In Helm, inspect the `task-tracker-migrate` Job logs (it
  retries 30×, so a real failure takes ~2.5 minutes to surface).
  Migrations are forward-only (no down-migrations in
  `database/migrations/`), and atomicity of a failed migration is
  **UNVERIFIED** framework behavior (deployment.md) — check actual
  schema state, restore the pre-upgrade backup if it isn't safely
  resumable. Never hand-edit migration history without understanding
  exactly which statements ran.
- **Data missing after `docker compose down`.** Volume deleted
  (`down -v`) or Compose project name changed (project is `task-tracker`
  in `compose.yaml`; volumes are `db-data` and `app-storage`, prefixed
  with the project name by Compose). Check `docker volume ls` for the
  old project's volumes before restoring from backup. Prevention:
  named volumes (already shipped) + tested backups (deployment.md).
- **Slow board / next-deadlines.** There is exactly one composite index,
  `tasks(user_id, archived_at, status, deadline)` (migration
  `…000004`) — no separate `(user_id, status)` or `(user_id, deadline)`
  indexes. Board/next/archive queries all filter `user_id` +
  `archived_at`, so the index prefix applies; `next` additionally sorts
  in memory by deadline. `EXPLAIN` before adding anything. Single-user
  scale (1000-task cap, `TASK_CAP` in `src/domain.rs`) should never
  need caching tiers — slowness here means a missing index, N+1, or a
  sick Postgres, not a scaling problem.

## CI failures

- **Audit gate red (medium or worse).** Working as designed
  (security.md). Identify package + advisory (CVE/GHSA), bump to fixed
  version as a deliberate PR, or if no fix exists: assess reachability,
  record a narrow time-boxed suppression with rationale, and track
  upstream. Never disable the gate to go green.
- **Lockfile / `--locked` failure.** Manifest edited without updating
  the lockfile, or toolchain version drift (`rust-toolchain.toml` pins
  the toolchain; the `Dockerfile` builds with `cargo build --locked`).
  Regenerate the lockfile deliberately, review the diff (unexpected
  transitive changes are a supply-chain signal), commit both.
- **Tests pass locally, fail in CI (or reverse).** Timezone/date
  dependence (see the `today()` timezone note above), test-order
  dependence, DB version difference, network access assumed. Reproduce
  with CI's TZ and a clean DB; fix determinism (testing.md), don't
  retry-until-green.
- **Workflow permission errors.** Token permissions are read-only by
  default (ADR-0007); a job needing more must declare it narrowly. A
  permission error after a workflow edit usually means the new step
  needs an explicit grant — add the minimum, with a comment.

## When stuck

Capture before changing anything: app logs around the failure, exact
image tag/digest, env var *names* present (not secret values), DB
schema version / last migration, and steps to reproduce. Check
`knowledge/decisions/` — the "bug" is sometimes a recorded decision. If
diagnosis reveals a doc was wrong, fix the doc in the same change as
the fix (knowledge/README.md rules).
