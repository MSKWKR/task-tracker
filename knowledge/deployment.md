# Deployment Runbook

Two supported shapes, same image: **Docker Compose** (single host,
`compose.yaml` at the repo root) and **Helm** (Kubernetes, chart at
`charts/task-tracker`). See ADR-0005.

> **Verification status (2026-12-24):** executed, not just rendered. The
> Compose path (build, first start, seed, login, proxy handling, backup,
> restore) runs in `scripts/smoke.sh`. The chart was installed on a
> throwaway k3s v1.36.2 cluster: install, seeding, `helm test`, login through
> the Traefik ingress, the archive job, data surviving a database pod
> restart, and an unrelated pod being kept out by the NetworkPolicy. Still
> **UNVERIFIED**: more than one app replica, an external database, and
> anything specific to your host, proxy or cluster.

## Configuration (environment variables)

The binary is environment-driven (`src/config/mod.rs` adds no custom
sections). `.env.example` is the annotated source for Compose/local;
Helm splits the same names between a ConfigMap (non-secret,
`templates/configmap.yaml`) and a Secret (`templates/_helpers.tpl`
per-workload `*SecretEnv` helpers). Defaults below are the shipped `.env.example` / `values.yaml`
defaults.

| Variable | Purpose | Default / notes |
|---|---|---|
| `APP_NAME` | Display name | `"Task Tracker"` |
| `APP_ENV` | Environment name | `production` |
| `APP_DEBUG` | Debug/error detail | `false`; must stay `false` in production |
| `APP_KEY` | Session signing/encryption secret | `CHANGE_ME` placeholder in `.env.example`; `scripts/init-env.sh` fills it in, or `echo "base64:$(openssl rand -base64 32)"`. Secret. Rotating it invalidates sessions (expected) |
| `APP_URL` | Canonical public URL (scheme + host, no trailing slash) | `http://localhost:8080` in `.env.example`; `https://tasks.example.com` placeholder in Helm `config.appUrl`. Set `https://…` behind TLS so session cookies get the `Secure` flag and responses carry HSTS (`src/http/middleware/security_headers.rs`). The app answers **only this host and its subdomains**; any other `Host` gets 400 (except `/up`), so one deployment has one public name |
| `APP_TIMEZONE` | IANA zone that decides which day is "today" for overdue highlighting | `UTC`; e.g. `Asia/Taipei`. An unknown zone stops the boot |
| `TRUSTED_PROXIES` | Addresses/CIDR networks of the proxy in front, comma-separated | Empty. Only requests from these may set `X-Forwarded-*`, which decide the client address for the login rate limit and whether a request counts as https. Compose with a proxy on the host: `10.213.47.1`. Helm: the pod CIDR (`config.trustedProxies`). Anything that is not an address or network (including `*`) stops the boot |
| `DB_CONNECTION` | DB driver selector | `postgres` |
| `DATABASE_URL` | Postgres connection string (app role, DML only) | Contains the password ⇒ secret. Under Compose/Helm-internal it is assembled per service from the role password (`APP_DB_PASSWORD` for app/seed/archive, `MIGRATOR_PASSWORD` for migrations); with external Postgres `DATABASE_URL` (app) and `MIGRATOR_DATABASE_URL` (migrations) come verbatim from the Secret. Role passwords must be URL-safe (letters/digits/`-`/`_`) or percent-encoded, because they are interpolated into the URL. Production boot refuses a placeholder or <16-char DB password (`src/secrets.rs`) |
| `SESSION_DRIVER` / `CACHE_STORE` | Session and cache backends | Both `database` (Postgres tables from migrations `…000002`/`…000003`), so sessions/cache survive restarts and are shared across replicas |
| `SERVER_HOST` / `SERVER_PORT` | Listen address inside the container/pod | `0.0.0.0` / `8080` (also the `Dockerfile` defaults; Compose forces these values, Helm sets them from `config.serverHost`/`config.serverPort`) |
| `ADMIN_EMAIL` / `ADMIN_PASSWORD` | First admin, created by `db:seed --force` | `admin@example.com` / `CHANGE_ME` placeholder. Only the one-off seed service/Job receives `ADMIN_PASSWORD` (app/archive/migration never see it). Seeding creates the user only if absent and enforces the ≥12-char password policy; changing `ADMIN_PASSWORD` and re-seeding does **not** change an existing user's password — use the in-app Password page (current password required, session rotated, other sessions invalidated). There is no email reset (no mail surface). `app:create-admin --email …` takes the password from `ADMIN_PASSWORD` or a masked prompt, never argv |
| `SEED_EXAMPLES` | Seed the 5 labeled example tasks on `db:seed` | `false` in both `.env.example` and Helm `seed.examples`. Only the exact string `true` enables it, and only when `ADMIN_EMAIL`/`ADMIN_PASSWORD` are non-empty (the seeder returns early otherwise). Example tasks are matched by title per user, so re-seeding with `true` recreates examples that were deleted |
| `POSTGRES_DB` / `POSTGRES_USER` / `POSTGRES_PASSWORD` | Bootstrap database/superuser for the Postgres container | `task_tracker` / `task_tracker_admin` / `CHANGE_ME` placeholder. Used only by the db container and the one-off db-init job — **the app never connects as the bootstrap superuser** |
| `MIGRATOR_PASSWORD` / `APP_DB_PASSWORD` / `BACKUP_DB_PASSWORD` | Passwords for the least-privilege roles `task_tracker_migrator` (DDL, migrations only), `task_tracker_app` (DML only) and `task_tracker_backup` (read-only, Compose backup service) | `CHANGE_ME` placeholders; ≥16 chars, distinct, URL-safe. Roles are converged idempotently by `docker/db-init.sh` (Compose `db-init` service / Helm db-init hook Job); rotating a role password = update the secret and re-run db-init. External DB: create the roles yourself (SQL below) |
| `BACKUP_KEEP` / `BACKUP_DIR` | Compose-only: how many daily backups to keep, and where | `30` / the `db-backups` volume. `BACKUP_DIR` may be an absolute host directory writable by uid 70 |
| `FRONTEND_SUBNET` | Compose-only: subnet of the app's network | `10.213.47.0/24`. Fixed so that a proxy on the host always has the same address (the first one). Change it only if it collides, and `TRUSTED_PROXIES` with it |
| `APP_BIND` / `APP_PORT` | Compose-only host-side publish binding/port | `127.0.0.1` / `8080` (Compose interpolates `${APP_BIND:-127.0.0.1}:${APP_PORT:-8080}:8080`). These do not change the container port, which stays `8080` |

Archive timing does not depend on the time zone: it is a timestamp comparison
(`done_at` at least 7×24h in the past, `Task::archive_due`).

Rules: secrets come from the environment / `.env` (git- and docker-ignored)
 / Kubernetes Secrets — never committed, never baked into the image
(`Dockerfile` sets only non-secret defaults), never chart default values
(Helm secret values default to `""` and `secrets.create=true` rendering
fails on empty values via `required` in `templates/secret.yaml`).
`.env.example` carries `CHANGE_ME` placeholders that must all be replaced.
The app **fails fast** on placeholder/weak production secrets:
`src/secrets.rs` runs before framework boot and refuses to start
(non-zero exit, variable names only in the message) when `APP_KEY` is
missing/placeholder/<32 chars, `DATABASE_URL` is missing/placeholder or
its password is <16 chars/known-weak, a present `ADMIN_PASSWORD` fails
the ≥12-char policy, or `APP_DEBUG=true` — in every environment except
`local`/`testing`. `key:generate` and `--help`/`--version` are exempt so
first-time setup works. Unit-tested in `src/secrets.rs`; Compose also
refuses to interpolate unset required secrets (`${VAR:?…}`).

## External PostgreSQL: required roles and grants

With `postgresql.enabled=false` (or a bare-binary deployment) create the
least-privilege roles once as your DB admin. Easiest is to run the
shipped script against the external database:

```bash
PGHOST=<host> PGDATABASE=task_tracker PGUSER=<db-admin> PGPASSWORD=… \
MIGRATOR_USER=task_tracker_migrator MIGRATOR_PASSWORD=… \
APP_DB_USER=task_tracker_app APP_DB_PASSWORD=… \
  sh docker/db-init.sh
```

It is idempotent and converges exactly this state (the SQL it runs):

- `task_tracker_migrator`: LOGIN, NOSUPERUSER/NOCREATEDB/NOCREATEROLE/
  NOREPLICATION/NOBYPASSRLS; `CONNECT` on the database, `USAGE, CREATE`
  on schema `public`; owns the app tables (pre-existing tables owned by
  the bootstrap user are handed over).
- `task_tracker_app`: same attribute restrictions; `CONNECT`, `USAGE`
  on schema `public`, `SELECT/INSERT/UPDATE/DELETE` on all tables and
  `USAGE, SELECT` on all sequences, including default privileges for
  future migration-created objects. No DDL.
- `task_tracker_backup`, only when `BACKUP_DB_PASSWORD` is set: `CONNECT`
  and `pg_read_all_data`, nothing else.
- `PUBLIC` gets nothing on the database, schema, tables, or sequences.

Then set `DATABASE_URL` to the app role and `MIGRATOR_DATABASE_URL` to
the migrator role. Never point either at a superuser.

## Docker Compose

Services in `compose.yaml` (project name `task-tracker`): `app`, `db`,
`backup` (daily dumps), the one-offs `db-init` (roles, as bootstrap superuser)
and `migrate` (migrator role), and the profile-gated one-offs `seed` and
`restore`.

```bash
sh scripts/init-env.sh        # writes .env with random secrets, mode 600
# set APP_URL, APP_TIMEZONE and ADMIN_EMAIL in .env, then:
docker compose up -d --build  # db -> db-init -> migrate -> app on 127.0.0.1:8080
docker compose --profile seed run --rm seed   # once: create the admin
docker compose ps             # app, db and backup healthy
```

Each service gets an explicit environment allowlist (no `env_file`):
`app` receives only `APP_KEY` + the app-role `DATABASE_URL`; `migrate`
only the migrator URL; `seed` additionally `ADMIN_PASSWORD`; `db-init`
the bootstrap + role passwords; `backup` only the read-only role. Seeding is deliberately not automatic;
run it once, explicitly. It is idempotent for the admin user (created
only if absent). One-off commands against the app service (e.g.
`docker compose run --rm app tasks:archive`) inherit the app allowlist.

- Postgres data is in the named volume `db-data` mounted at
  `/var/lib/postgresql` (PostgreSQL 18 image layout — not `.../data`);
  the only other volume is `app-storage:/app/storage` (uploads/logs;
  sessions/cache are in Postgres), plus `db-backups`. Two images are built
  locally: `task-tracker:local` (`Dockerfile`) and `task-tracker-db:local`
  (`docker/Dockerfile`: the pinned official PostgreSQL image with current
  Alpine packages, without `gosu`, plus the role/backup/restore scripts).
  `APP_IMAGE`/`DB_IMAGE` select already built ones instead.
- **Postgres is not published**: `db` only `expose`s 5432 and sits solely
  on the `backend` network, which is declared `internal: true`. The only
  published port is the app's, bound to `127.0.0.1` by default
  (`APP_BIND`/`APP_PORT` above). Setting `APP_BIND=0.0.0.0` exposes plain
  HTTP — only do that behind a TLS reverse proxy, and set
  `APP_URL=https://…` accordingly.
- `app` hardening as declared: `user: "10001:10001"` (matches the
  `Dockerfile` `USER`), `read_only: true` root FS with a 64m `tmpfs` at
  `/tmp`, `cap_drop: [ALL]`, `no-new-privileges:true`, CPU/memory limits
  (1.0 / 512M), log rotation, and a healthcheck requesting
  `http://127.0.0.1:8080/up` every 30s. The database services
  run as the postgres user (uid 70) from the start, with every capability
  dropped and a read-only root FS; only `app` joins the network that has a
  route out.
- `app` `depends_on` `db` with `condition: service_healthy` (`pg_isready`
  healthcheck), so first start waits for Postgres.
- Stop/restart: `docker compose down` (keeps volumes) vs `down -v`
  (**destroys the database volume** — never in a runbook step without a
  backup warning). Changing the project name also orphans the old volumes
  under the old name; check `docker volume ls` before assuming data loss.

### Behind a proxy or tunnel

The proxy (Caddy, `cloudflared`, `tailscale serve`) runs on the host and talks
to `http://127.0.0.1:8080`. It must pass the original `Host` on, which all three
do by default. In `.env`:

```
APP_URL=https://<the public name>
TRUSTED_PROXIES=10.213.47.1
```

Then check that it works: five wrong logins from one device must not lock out
another. Because the app answers one name, choose between a public name (e.g.
Cloudflare Tunnel) and a tailnet name for `APP_URL`; serving both at once needs
a code change (`trust_hosts` in `src/app.rs`). If the proxy runs as a container
instead, attach it to the `frontend` network and trust `FRONTEND_SUBNET`.

## Helm (Kubernetes)

Chart: `charts/task-tracker` (chart version `0.3.0`, app version `0.1.0`,
`kubeVersion: >=1.27.0-0`). With release name `task-tracker` the fullname
helper yields `task-tracker`, so the Deployment/Service/ConfigMap are
`task-tracker`, Postgres is `task-tracker-postgres`, the migration Job is
`task-tracker-migrate`, and the archive CronJob is
`task-tracker-archive`. Create the Secret out-of-band first (exact
`kubectl create secret` command is printed by `templates/NOTES.txt` /
`helm get notes`), then:

```bash
helm upgrade --install task-tracker charts/task-tracker \
  --namespace task-tracker --create-namespace \
  --values my-values.yaml   # image repo/tag, ingress, config.appUrl; secrets via existing Secret
kubectl -n task-tracker rollout status deployment/task-tracker
kubectl -n task-tracker logs deploy/task-tracker
helm -n task-tracker test task-tracker
# First install only: create the admin, then remove the Job again.
helm -n task-tracker upgrade task-tracker charts/task-tracker --reuse-values \
  --set seed.enabled=true --set seed.adminEmail=you@example.com
kubectl -n task-tracker wait --for=condition=complete job/task-tracker-seed
helm -n task-tracker upgrade task-tracker charts/task-tracker --reuse-values \
  --set seed.enabled=false
```

Every ingress host must be the host of `config.appUrl` or a subdomain of it;
rendering fails otherwise, because the app would answer 400. Without
`--reuse-values` an upgrade falls back to the chart defaults.

The one-off Jobs retry for a while on purpose: on k3s a new pod's connections
are refused for a few seconds, until its NetworkPolicy is in place.

- Image: `image.repository` defaults to the placeholder
  `ghcr.io/OWNER/task-tracker` — you must set it. `image.tag` defaults to
  the chart `appVersion` (`0.1.0`); `image.digest` (`sha256:…`) takes
  precedence over the tag and is the production pin. `image.pullPolicy`
  defaults to `IfNotPresent`. Never deploy a floating tag such as
  `latest` (the chart does not default to one).
- Secrets: `secrets.existingSecret` defaults to `task-tracker-secrets`
  and `secrets.create` to `false`. The Secret must hold `APP_KEY`,
  `ADMIN_PASSWORD`, and either `POSTGRES_PASSWORD` + `MIGRATOR_PASSWORD`
  + `APP_DB_PASSWORD` (in-cluster Postgres) or `DATABASE_URL` +
  `MIGRATOR_DATABASE_URL` (external). Per-workload injection: app/archive
  pods get `APP_KEY` + app-role URL only, migration `APP_KEY` + migrator
  URL, db-init the three DB passwords, and only the optional seed Job
  (`seed.enabled`, default false) gets `ADMIN_PASSWORD`. `secrets.create=true` exists for
  throwaway installs only — values passed to Helm land in release
  history — and rendering fails if a required value is empty.
- Postgres: **in-chart by default** (`postgresql.enabled: true`): a
  single-replica StatefulSet (image pinned by tag+digest,
  `postgres:18.7-alpine@sha256:…`) behind a headless Service, data on a
  `volumeClaimTemplates` PVC (`postgresql.persistence.size: 10Gi`,
  `storageClass: ""` = cluster default, `ReadWriteOnce`). No HA, no
  backups. For production prefer external/managed Postgres:
  `postgresql.enabled=false` plus `DATABASE_URL` + `MIGRATOR_DATABASE_URL` in the existing Secret (roles created per the external-DB section above).
- Pod/container security context (from `templates/_helpers.tpl`, applied
  to app, migration, and archive pods): `runAsNonRoot` uid/gid `10001`,
  `allowPrivilegeEscalation: false`, `readOnlyRootFilesystem: true`
  (writable mounts: `/app/storage` emptyDir-or-PVC and a 64Mi memory
  emptyDir at `/tmp`), drop `ALL` capabilities, seccomp `RuntimeDefault`.
  The ServiceAccount is created with `automountServiceAccountToken:
  false` (the app never calls the Kubernetes API). The Postgres pod runs
  as uid/gid 70 with the same drop-ALL/read-only/seccomp posture. It uses the
  official image, whose unused `gosu` binary has medium+ scanner findings; to
  run the hardened one, push `docker/Dockerfile`'s image to your registry and
  point `postgresql.image` at it.
- Probes: startup, readiness, and liveness all `httpGet /up` on the
  named `http` port (`config.serverPort`, default 8080) — startup every
  5s ×30, readiness every 10s, liveness every 30s. `/up` is the framework
  health route registered in `src/app.rs`
  (`routing.web(...).health("/up")`). In the pinned framework
  (laravel-rust 0.3.0, `foundation/kernel.rs`) the health handler only
  re-runs application boot — it does **not** query the database. So
  readiness does not gate on DB reachability (pods stay Ready during a DB
  outage and requests fail per-request), and liveness will not flap on DB
  loss. Confirm on first live install by stopping Postgres and observing
  `/up` stay 200 while page loads fail.
- Resources: app requests 100m CPU / 128Mi, limits 1 CPU / 512Mi;
  Postgres requests 100m / 256Mi, limits 1 / 1Gi. `replicaCount: 1` by
  default; HPA (`autoscaling.enabled`) defaults off. Config declares the
  pieces that make >1 replica plausible — sessions/cache in Postgres,
  migrations in a single hook Job (app pods do not migrate), archive
  CronJob `concurrencyPolicy: Forbid` running an idempotent command —
  but multi-replica operation is **UNVERIFIED** on a live cluster, and
  app storage is a per-pod emptyDir unless `persistence.enabled` is set,
  whose default `ReadWriteOnce` PVC cannot be shared across nodes (use
  `ReadWriteMany` + a suitable class, per `values.yaml`). Verify before
  scaling: run 2 replicas, log in, confirm the session survives pod
  deletion, and confirm only one archive Job runs per schedule.
- Service is `ClusterIP` port 80 → container `http` (8080). Ingress is
  **disabled by default** (`ingress.enabled: false`); the values file
  carries placeholder host `tasks.example.com` and `tls: []`, so enabling
  Ingress requires setting real `ingress.hosts`, `ingress.className`,
  and TLS (cert-manager or equivalent) yourself, plus
  `config.appUrl=https://<host>`.
- NetworkPolicy is enabled by default: default-deny for app/migration/
  archive/db-init/seed pods with allows for the app port, DNS, and Postgres (or the
  external DB CIDRs); a second policy restricts in-cluster Postgres to
  those pods with no egress. Two defaults to tighten:
  `networkPolicy.ingressFrom: []` means **any source** may reach the app
  port, and external-DB egress defaults to `0.0.0.0/0:5432`
  (`networkPolicy.externalDatabase.cidrs`). `allowHttpsEgress` defaults
  off. Enforcement requires a CNI that implements NetworkPolicy.

## Migrations

Four migrations live in `database/migrations/`
(`2026_12_15_000001` users, `…000002` sessions, `…000003` cache,
`…000004` tasks), registered in `src/app.rs` via
`laravel::db::migrations!`. Each defines only a forward `migrate`
function; there are no down-migrations in the tree.

- **Compose:** the one-off `migrate` service (migrator role) must
  complete successfully before `app` starts (`depends_on:
  service_completed_successfully`), after `db-init` converges roles.
  Single replica assumed: do not scale `app` with this file.
- **Helm:** an explicit hook Job (`templates/migration-job.yaml`,
  `migrations.enabled: true` by default) runs `migrate --force` as a
  `post-install,post-upgrade` hook (weight `-5`, deleted on success),
  retrying up to 30 times at 5s intervals while Postgres becomes
  reachable, `backoffLimit: 2`, preceded by the db-init hook Job
  (weight `-10`) that converges the least-privilege roles. `post-*`
  (not `pre-*`) so the in-cluster
  Postgres StatefulSet exists on first install; app pods may fail
  readiness until the Job completes, then recover. App pods themselves
  never migrate. Seeding stays manual in both shapes (Compose `seed`
  profile service; Helm optional `seed.enabled` Job).
- Forward-only mindset: every migration reviewed for data loss;
  destructive changes (drop column/table) split across releases
  (expand → migrate → contract) once real data exists.
- **Back up before migrating** in production (below). Whether a
  migration that fails halfway is transactional/atomic is framework
  behavior and **UNVERIFIED**: verify on a scratch copy by applying a
  deliberately failing migration (or killing the Job mid-run) and
  inspecting schema + migration history afterwards. Until verified,
  assume a failed migration can leave a half-migrated schema and plan
  on restore-from-backup.
- Rollback of schema is restore-from-backup; there are no tested
  down-migrations to assume.

## Archive job

Purpose: tasks `done` for at least 7 days (`done_at` ≥ 7×24h old,
`ARCHIVE_AFTER_DAYS` in `src/domain.rs`) get `archived_at` set and leave
the main views; restorable from the archive view (restore returns the
task to `done` with a fresh `done_at`, `src/http/handlers/tasks.rs`).

Three triggers exist, all running the same idempotent logic (only rows
with `archived_at IS NULL` and elapsed `done_at` are touched, so a
second run archives 0):

1. **On page load** — the board, next and archive pages first archive the
   current user's elapsed tasks (`Task::archive_due`). This alone keeps a
   single-user install correct.
2. **Console command** `tasks:archive` (all users; prints
   `Archived N task(s).`). Also registered as a daily framework schedule in
   `src/console/mod.rs`, which only fires if something runs `schedule:run` —
   neither shipped deployment does.
3. **Helm CronJob** `task-tracker-archive` (`archive.enabled: true`, schedule
   `17 3 * * *`, `timeZone: Etc/UTC`, `concurrencyPolicy: Forbid`). Compose
   ships no scheduler and needs none.

Manual trigger: `docker compose run --rm app tasks:archive`, or in Kubernetes
`kubectl -n task-tracker create job --from=cronjob/task-tracker-archive archive-manual`.
Last-run visibility: CronJob/job history and pod logs (`Archived N
task(s).`) in Helm; the sweep on page load logs nothing. Failure mode is fail-safe: if no trigger runs, done tasks
pile up unarchived but nothing is lost, and the next page load sweeps
them anyway. Alerting is the operator's choice.

## Backup and restore

PostgreSQL is the only state. Losing the VM disk loses the database **and**
the backups on it, so there are two separate jobs: making dumps (automated) and
getting them off the machine (**yours, not set up yet**).

**What runs by itself (Compose).** The `backup` service (`docker/backup.sh`)
writes a custom-format dump to the `db-backups` volume whenever the newest one
is a day old, reads it back before it counts, and keeps the newest
`BACKUP_KEEP` (30). At most a day of work is lost. It connects with a
read-only role. Sessions and cache are left out, so everyone logs in again
after a restore. `docker compose ps` shows it as unhealthy when the newest
backup is over 26 hours old; nothing alerts you, so check it or point your
monitoring at it.

```bash
docker compose exec backup backup.sh once     # now; do this before every upgrade
docker compose exec backup ls -l /backups
```

**Off the machine.** Give the dumps a host directory and let your tool of choice
(restic, rclone, …) copy it from there:

```bash
sudo install -d -o 70 -g 70 -m 700 /srv/task-tracker-backups
# .env: BACKUP_DIR=/srv/task-tracker-backups, then: docker compose up -d
```

The dumps hold the tasks and password hashes in clear text: encrypt them before
they leave the machine (restic does). Keep `.env` in a password manager, not
next to the dumps. A fresh `.env` also works for a restore, because the
passwords and `APP_KEY` are not in the dump.

**Restore (Compose).**

```bash
docker compose stop app backup
docker compose --profile restore run --rm restore latest   # or a file name
docker compose up -d
```

The dump is loaded into a new database and swapped in only if that worked. The
previous database is kept under another name, and the command prints how to drop
it. To rebuild on a new machine: clone, `init-env.sh`, start the stack once, copy
the dump in with `docker compose cp <file> backup:/backups/`, then restore.

**Helm.** The in-chart PostgreSQL has no scheduled backup. By hand:

```bash
kubectl -n task-tracker exec task-tracker-postgres-0 -- \
  pg_dump -U task_tracker_admin -Fc task_tracker > backup-$(date +%F).dump
```

Use your cluster's volume snapshots or a managed database if the data matters.

**Drill.** `scripts/smoke.sh` does backup → delete → restore → login on every
CI run. That covers the mechanism, not your off-site copy: once that exists,
restore from it onto another machine and note the date here. Last off-site
drill: **never performed**.

## Upgrade

1. Read release notes / changelog and any new ADRs; note migration and
   env var changes. Framework bumps are breaking until proven otherwise
   (beta, ADR-0001).
2. `docker compose exec backup backup.sh once`; note the current image
   tag/digest for rollback.
3. Pull/build the new pinned image; update the Compose build or Helm
   `image.tag`/`image.digest`.
4. Apply: `docker compose up -d --build` (the `migrate` service runs before
   the app starts) / `helm upgrade …` (migration hook Job runs post-upgrade);
   watch the migration step and logs (`docker compose logs -f app` /
   `kubectl -n task-tracker logs deploy/task-tracker` and the
   `task-tracker-migrate` Job); confirm `/up` and login; spot-check
   board, overdue highlight, archive view.
5. Keep the previous image available until the new version has run
   cleanly through at least one archive-job cycle.

No upgrade between two released versions has happened yet (UNVERIFIED); treat
the first one as its verification and update this note.

## Rollback

- **App-only rollback** (no migration, or backward-compatible
  migration): redeploy the previous pinned image tag/digest; verify
  `/up` and login. In Compose, the `migrate` service runs
  `migrate --force` again on `up` — harmless if no new migrations are
  pending, but it means the old binary must tolerate the current schema.
- **Schema-incompatible rollback:** restore the pre-upgrade backup, then
  deploy the previous image. Accept data written since the backup is
  lost — say so in the incident notes; do not improvise partial
  restores.
- Never roll back by editing the database by hand to "undo" a migration
  unless the migration author documented that exact procedure.
- After any rollback, file the regression test / doc fix that would have
  caught the problem before the next upgrade attempt.
