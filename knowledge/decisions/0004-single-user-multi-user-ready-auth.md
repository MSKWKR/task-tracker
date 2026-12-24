# ADR-0004: Single-user login, multi-user-ready schema

- **Status:** Accepted (2026-12-15)

## Context

The product is for one user. Public registration would add account-abuse,
spam, password-reset, email-verification, and moderation surface for zero
current benefit. At the same time, hardcoding single-user assumptions
(`user_id = 1`, unscoped queries, global task list) would make adding a second
user later a risky data-and-security retrofit — IDOR bugs are born exactly
there.

## Decision

- **Authentication:** one provisioned user, login/logout only. **No public
  registration route exists** (the full route table is `src/routes/web.rs`:
  login, logout, board/next/archive, task CRUD/move/restore, fallback 404).
  Provisioning is an operator action with two paths, both idempotent and
  neither able to change an existing user's password: `db:seed --force`
  reading `ADMIN_EMAIL` / `ADMIN_PASSWORD` (`database/seeders/mod.rs`), or
  `app:create-admin --email … --password …` (`src/console/create_admin.rs`).
  **There is no password-reset route or command** (verified 2026-12-15):
  a forgotten password currently has no supported recovery path short of
  direct database surgery — and deleting the user row cascades to their
  tasks. Adding a reset path is outstanding work. Nothing enforces a
  single user row either: `app:create-admin` with a new email creates an
  additional fully-capable account.
- **Schema:** real `users` table; `tasks.user_id` FK, NOT NULL, indexed
  (composite `(user_id, archived_at, status, deadline)`).
- **Authorization:** every task query/mutation is owner-scoped
  (`user_id = current_user.id`) in the query itself (`owned_task` in
  `src/http/handlers/tasks.rs`). Foreign IDs behave as nonexistent:
  generic 404, not 403 (regression-tested for move/delete/restore in
  `tests/regressions.rs`). No code path assumes a single user or a
  specific ID.
- **Session/CSRF/rate-limit controls** per security.md apply from day one,
  sized as if the login page were internet-facing — because in some
  deployments it will be.
- Adding users later (registration, invites, password reset, MFA) requires a
  superseding ADR and threat-model update; the schema won't be the blocker.

## Consequences

- **Positive:** minimal auth attack surface now; IDOR class designed out and
  tested before a second user exists; future multi-user is a product/policy
  decision, not a migration under pressure.
- **Negative:** slight ceremony (owner scoping everywhere, provisioning step)
  for a one-person app; single credential is a single point of compromise
  (mitigated: strong hash, rate limiting, TLS; MFA is future work needing its
  own ADR); no self-service recovery — and, as recorded above, no
  operator reset command yet either, so host/database access is the only
  recovery route.

## Alternatives considered

- **Full multi-user with registration now:** rejected — surface without need,
  violates least-privilege/safety-first ordering.
- **No auth, rely on network isolation:** rejected — deployments vary, defense
  in depth wins, and a login is cheap relative to a breach.
- **HTTP basic auth / reverse-proxy auth only:** rejected as the sole control
  — poor logout/session semantics, no CSRF story of our own, couples security
  to proxy config; may still layer in front optionally.
- **Hardcoded single user, no `users` table:** rejected — creates the exact
  retrofit risk this ADR exists to avoid.

## Revisit when

A second real user is wanted, MFA/passkeys are adopted, or an external IdP
(OIDC) becomes preferable to local passwords.

## Amendment — 2026-12-15 security fix pass

`app:create-admin` no longer takes `--password` argv (masked prompt or
`ADMIN_PASSWORD` env; policy enforced). Authenticated change-password
added at `/password` (current password required, rate-limited, session
rotation + other sessions destroyed). Still no email reset/registration.

## Amendment — 2026-12-24 review

`app:reset-password --email …` is the operator recovery path that this ADR
recorded as missing. It takes the password from a masked prompt (or
`ADMIN_PASSWORD`) and ends all of the user's sessions.
