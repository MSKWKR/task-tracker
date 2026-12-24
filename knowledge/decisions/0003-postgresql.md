# ADR-0003: PostgreSQL as the sole datastore

- **Status:** Accepted (2026-12-15)

## Context

Data is relational and small: `users`, `tasks` with an owner FK, status enum,
date-only deadlines, archive timestamps. Needs: real constraints (FK, check,
unique), transactions, a true `date` type, painless operation in both Compose
and Kubernetes, and standard backup tooling. No need for a cache, queue, or
search tier at single-user scale.

## Decision

- **PostgreSQL** is the only datastore. The shipped image is pinned by tag
  and digest —
  `postgres:18.7-alpine@sha256:160c9d77c84f677c94b26bd4756374f9e5a482a2d225b727776e4d8ad864bf58`
  — identically in
  `compose.yaml` and in the Helm values (`postgresql.image`); upgrades are
  deliberate, backup-first operations. An external database's version is
  the operator's choice.
- Schema enforced in migrations: `tasks.user_id` FK (`ON DELETE CASCADE`)
  with composite index `(user_id, archived_at, status, deadline)`, status
  enumeration as a DB check constraint, `title` as `varchar(120)`,
  `deadline` as `date`. Not expressible/enforced in the DB: title
  non-empty-after-trim, `notes` ≤2000, and `done_at` consistency — those
  are app-validation only. DB constraints backstop app validation; they
  don't replace it (error quality and early rejection live in the app).
- App should connect as a **least-privilege role** (CRUD on app tables; no
  superuser, no `CREATEDB`/role management), with migrations on a separate,
  more privileged role where the deployment supports it. **Shipped config
  does not yet do this** (verified 2026-12-15): in Compose and in the
  in-chart Helm Postgres, the app and migrations share the single
  `POSTGRES_USER` bootstrap account, which the official Postgres image
  creates as superuser, and no init script creates a restricted role.
  Closing this gap (or consciously accepting it for single-host installs)
  is outstanding work; with an external database the role's privileges are
  whatever the operator provisions in `DATABASE_URL`.
- Parameterized queries only; no string-built SQL with user input
  (security.md, SQLi regression case in testing.md).
- Backups via `pg_dump`/platform snapshots with tested restores
  (deployment.md). Postgres port never published publicly in shipped config.

## Consequences

- **Positive:** constraints and transactions protect invariants (owner FK,
  status enum, unique email) below the app layer — `done_at` consistency
  remains app-maintained, as recorded above; `date` type eliminates a class of
  deadline/timezone bugs; ubiquitous tooling; same engine in dev/test/prod
  avoids dialect surprises.
- **Negative:** heavier than SQLite for a single-user app — one more container/
  service to patch, back up, and secure; connection/credential management;
  major-version upgrades need dump/restore or `pg_upgrade` planning.
  Accepted: multi-user-ready direction and Helm deployment both favor
  Postgres, and operational familiarity beats minimalism here.

## Alternatives considered

- **SQLite:** simplest possible ops, single file. Rejected: concurrent-write
  limits and weaker fit if multi-user/replicas ever happen; enum/date
  discipline is app-enforced only. Revisit only if deployment simplicity
  becomes the dominant requirement.
- **MySQL/MariaDB:** capable; no advantage for this schema, Postgres `date`/
  constraint ergonomics preferred.
- **Adding Redis/cache/queue:** rejected — no requirement; every extra
  stateful service is attack surface and backup burden.

## Revisit when

Scale or hosting constraints change materially, or a managed-Postgres
requirement makes the in-chart/Compose database redundant (that changes
deployment, not this decision).

## Amendment — 2026-12-24 review

The image is now built from `docker/Dockerfile`: the pinned official image
(`postgres:18.7-alpine@sha256:8b91ad9f…`) with current Alpine packages and
without `gosu`, because the official one has medium+ findings and the CI policy
covers what we run. Compose uses it for the database, role setup, backup and
restore. The chart still defaults to the official image.
