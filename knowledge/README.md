# Knowledge Base

Portable documentation for the Laravel Rust Task Tracker. This directory is
intended to travel with the repository and to be sufficient, together with the
code and tests, to understand, operate, secure, and change the system without
any external platform, chat history, or vendor-specific service.

> **Verification status (2026-12-24):** the images, the Compose stack and the
> Helm chart have now been built, started and used; see the last verification
> record below. Remaining **UNVERIFIED** markers say what would settle them.
> Code and passing tests are the source of truth; where a doc and the code
> disagree, fix the doc in the same change.

## Index

| Document | Covers |
|---|---|
| [architecture.md](architecture.md) | Components, data model, request flow, invariants |
| [decisions/](decisions/) | Architecture Decision Records (ADRs) 0001–0007 |
| [security.md](security.md) | Threat model, attack surfaces, validation, auth/session/CSRF, dependency policy |
| [testing.md](testing.md) | Offline regression suite: how to run it, what each case guards, how to add cases |
| [deployment.md](deployment.md) | Compose and Helm runbook, env vars, migrations, archive job, backup/restore, upgrade/rollback |
| [troubleshooting.md](troubleshooting.md) | Symptom → likely cause → check → fix |

### ADRs

- [0001 — Laravel Rust 0.3.0 (beta), pinned exactly](decisions/0001-laravel-rust-beta-and-pinning.md)
- [0002 — Inertia + Vue 3 + Tailwind CSS v4](decisions/0002-inertia-vue-tailwind.md)
- [0003 — PostgreSQL](decisions/0003-postgresql.md)
- [0004 — Single-user login, multi-user-ready schema](decisions/0004-single-user-multi-user-ready-auth.md)
- [0005 — Docker Compose and Helm](decisions/0005-compose-and-helm.md)
- [0006 — Public repository, no license file](decisions/0006-no-license-public-repo.md)
- [0007 — CI within GitHub Free constraints (public repo)](decisions/0007-github-free-ci-constraints.md)

## System in one paragraph

A single-binary Rust web application built on Laravel Rust 0.3.0 (beta;
Axum/Tokio underneath) serving an Inertia + Vue 3 + Tailwind CSS v4 frontend,
backed by PostgreSQL. One user logs in; there is no public registration. The
schema is multi-user-ready (`users`, `tasks.user_id`, owner-scoped queries) so
adding users later is a product decision, not a data migration. Tasks have a
title (≤120 chars), a date-only deadline, notes (≤2000 chars), and a status of
`pending` / `working` / `done`, movable by drag-and-drop and by buttons.
Overdue tasks are highlighted; `done` tasks auto-archive after 7 days and can
be restored. Seeded example tasks and a next-deadlines view are included.
Deployment targets are Docker Compose and Helm (Kubernetes). CI runs on
GitHub Actions with full security gates sized to fit a GitHub Free public
repository. There is deliberately **no license file** (see ADR-0006).

## Keeping these docs current

Rules, in priority order:

1. **Same-change updates.** Any change to behavior, schema, env vars, ports,
   commands, dependencies, or deployment shape updates the affected doc in the
   same commit/PR. A doc-only follow-up that "will come later" is how docs rot.
2. **Code wins.** If a doc contradicts landed code or a passing test, the doc
   is wrong. Fix it; do not contort code to match stale prose without a
   deliberate decision (which then gets an ADR).
3. **ADRs are append-only.** Never rewrite a decided ADR to pretend the
   decision was always different. Supersede it with a new ADR that links back,
   and mark the old one `Superseded by ADR-XXXX`. Typo/link fixes are fine.
4. **Mark uncertainty explicitly.** New claims that have not been executed or
   observed carry an **UNVERIFIED** marker with what would verify them (a
   command, a file, a test). Remove the marker only after actually checking.
   Never replace UNVERIFIED with confident prose on the basis of plausibility.
5. **Commands must be copy-pasteable and tested.** If a command in
   deployment.md / testing.md / troubleshooting.md has not been run against
   the current tree, it is UNVERIFIED by definition.
6. **Versions are exact.** Docs name exact pinned versions (framework,
   runtime images, Actions) or say "see the lockfile/manifest". No floating
   "latest" in prose.
7. **Security-relevant changes** (auth, session, validation limits, rate
   limits, dependency policy, CI permissions) update security.md and, where a
   regression case should exist, testing.md — plus the test itself.
8. **Review trigger.** Re-read this directory end-to-end at each framework
   version bump and before any public release/tag. Delete or correct anything
   that no longer matches; a shorter true doc beats a longer aspirational one.

### Verification checklist (run when code lands / at each release)

- [ ] Every command in testing.md and deployment.md executed verbatim; output matches.
- [x] Env var table diffed against `.env.example`, Compose file, and Helm `values.yaml`.
- [x] Schema description diffed against migrations.
- [x] Validation limits diffed against server-side validators and DB constraints.
- [ ] CI gate list diffed against `.github/workflows/`; required-status-check names match.
- [x] All UNVERIFIED markers either resolved (checked, marker removed) or still accurate.
- [ ] Dependency versions in docs match lockfiles (`Cargo.lock`, JS lockfile).

## Verification record — 2026-12-15 (initial delivery)

Verified against the landed code in the build environment:

- `cargo test --offline`: 6 unit + 9 integration regressions pass against a
  local PostgreSQL; `npm test`: 3 frontend unit tests pass; `npm run build`
  produces `public/build` with Vite manifest.
- `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt` applied.
- OSV audit over both lockfiles: 393 crates + 118 npm packages, 0 advisories.
  (`cargo audit` / `npm audit` could not run in that environment; both are
  wired as CI gates.)
- Live smoke: migrations, idempotent seed (admin + 5 examples), login,
  board/next/archive props, create/move/delete, invalid status/date and
  mass-assignment inputs persisted nothing, security headers present,
  session cookie `HttpOnly; SameSite=Lax`.
- Helm v4.3.3 (checksum-verified download): `helm lint` passed;
  `helm template` rendered internal-Postgres, external-Postgres, and
  full-options modes; rendered YAML re-parsed cleanly.
- Env vars in `.env.example`, `compose.yaml`, and Helm values were written
  against the same names the binary reads (`APP_*`, `DATABASE_URL`,
  `SESSION_DRIVER`, `CACHE_STORE`, `SERVER_HOST/PORT`, `ADMIN_*`,
  `SEED_EXAMPLES`); schema in architecture.md matches the four migrations;
  validation limits (title 120 / notes 2000 / status enum / strict date)
  match `src/domain.rs` and the input structs.

Still unverified at delivery: Docker image build and Compose startup (no
Docker in the build environment), live Kubernetes install, Trivy scan
results, and first GitHub Actions run. UNVERIFIED markers that refer to
those remain accurate; markers about commands/env/schema/validation above
are resolved by this record and should be cleaned up on the next docs pass.

## Verification record — 2026-12-15 (docs audit pass)

Every UNVERIFIED marker in this directory was audited against the landed
tree (`src/`, `database/`, `compose.yaml`, `charts/`, `Dockerfile`,
`.env.example`, `.github/workflows/ci.yml`, `tests/`, `package.json`) and,
for framework-defined behavior, the pinned laravel-rust 0.3.0 crate source
(bcrypt cost 12 default, 120-minute idle session lifetime, UTC `today()`,
boot-only `/up` health handler). Markers the code resolves were replaced
with the actual mechanism/value; doc claims the code contradicts were
corrected to describe the shipped state and labeled **Gap** where a control
is absent (notably: no password-reset path, no HSTS, app connects as the
Postgres bootstrap user, no secret-scanning/SAST CI job, Trivy
`ignore-unfixed: true`, CI path filters that can skip all gates). Root
`README.md` was corrected where it contradicted code (dev port 8080,
`ingress.hosts[0].host`, post-install migration hook, CI gates configured
but not yet observed).

Still unverified after this pass, each marked in place with its exact
verification step: Docker image build and Compose startup, live Kubernetes
install (incl. multi-replica operation and NetworkPolicy enforcement),
Trivy / `cargo audit` / `npm audit` results and the first GitHub Actions
run, GitHub repo settings (branch protection, secret scanning, Dependabot
alerts) and GitHub Free quota numbers, backup/restore drill, migration
failure atomicity, fail-fast on placeholder `APP_KEY`, and framework
runtime behaviors not observable from source alone (CSRF rejection probe,
session rotation/invalidation, `X-Forwarded-For` trust, unknown-email
enumeration/timing, `APP_DEBUG=true` exposure, log content, title
`max_length` counting, deadline format strictness).

## Verification record — 2026-12-15 (security fix pass)

Owner raised the CI bar to **medium-or-worse blocks**, including unfixed
findings. All gaps from the docs-audit record above were fixed in code/config
and re-verified locally:

- **DB least privilege:** `docker/db-init.sh` (identical copy in the chart,
  CI diffs them) provisions `task_tracker_migrator` (DDL) and
  `task_tracker_app` (DML only), both NOSUPERUSER/NOCREATEDB/NOCREATEROLE/
  NOREPLICATION/NOBYPASSRLS, PUBLIC revoked, default privileges set,
  idempotent. Live-verified against local PostgreSQL 16.2: app role
  INSERT/SELECT/UPDATE/DELETE + sequence use allowed, CREATE TABLE and
  DROP TABLE denied, re-run converges. Compose: db → db-init → migrate →
  app chain, explicit per-service environment allowlists (app gets no
  `POSTGRES_PASSWORD`/`ADMIN_PASSWORD`). Helm: db-init hook Job before
  migration, per-workload `*SecretEnv` helpers (default render contains no
  `ADMIN_PASSWORD`; only the opt-in seed Job receives it), external mode
  takes app `DATABASE_URL` + `MIGRATOR_DATABASE_URL` with grants documented
  in deployment.md. Chart bumped to 0.2.0.
- **CI medium+ gates, no path filters:** every push/PR + weekly schedule runs
  all jobs; final `CI gate` job. Trivy image + filesystem at
  MEDIUM,HIGH,CRITICAL, `ignore-unfixed: false`; `npm audit
  --audit-level=moderate`; cargo audit gated at CVSS ≥ 4.0 by
  `scripts/check_cargo_audit.py` (missing CVSS fails closed; unit-tested);
  gitleaks secret scanning; CodeQL SAST for rust, javascript-typescript,
  and actions (all supported, free on public repos). Actions SHA-pinned,
  `contents: read` except CodeQL's `security-events: write`.
- **HSTS** emitted when `APP_URL` is https or trusted proxy reports https
  (`TRUSTED_PROXIES`); unit + integration regression tests.
- **Placeholder/weak secrets fail fast** in production (`src/secrets.rs`,
  unit-tested, variable names only in errors); `APP_DEBUG=true` refused.
- **Change password** at `/password`: current password required, policy,
  rate limit 5/min, session rotation (framework destroys other sessions);
  integration-tested incl. old-password rejection. Admin CLI password via
  masked prompt/`ADMIN_PASSWORD`, never argv.
- **Tests:** 12 Rust unit + 12 integration (`cargo test --all-features
  --locked --offline`, local PostgreSQL) + 3 frontend + cargo-audit gate
  script tests — all green; clippy `-D warnings` clean; `cargo fmt --check`
  clean; `npm run build` succeeds (ChangePassword page compiles).
- **OSV:** 393 crates + 118 npm packages queried, **0 advisories**.
- **Trivy 0.77.0 fs scan completed locally** (vuln DB downloaded from
  mirror.gcr.io; ghcr.io DB repo denied): vuln **0 findings** at LOW+;
  secret **0 findings**; misconfig 3 MEDIUM + 5 LOW — the 3 mediums
  (KSV-0125 ×2 placeholder image registry, KSV-01010 `SERVER_PORT` false
  positive) are narrow documented exceptions in `.trivyignore.yaml`
  (path-scoped, expiry 2027-06-15); LOWs (KSV-0020/0021 postgres uid/gid,
  KSV-0110 default namespace) accepted below the medium bar. With
  `--ignorefile .trivyignore.yaml`, MEDIUM+ scan exits 0. Image scan still
  impossible locally (no Docker) — CI covers it.
- **Helm v4.3.3** lint + template (internal / external / seed /
  secrets.create) render valid YAML; per-workload secret keys asserted.

Still unverified, marked in place: Docker image build, Compose startup,
live Kubernetes install, first GitHub Actions run (incl. CodeQL/gitleaks/
cargo-audit/npm-audit/Trivy-image execution), GitHub repo settings
(branch protection requiring `CI gate`, secret scanning/push protection,
Dependabot alerts), backup/restore drill.

## Verification record — 2026-12-24 (review and first real run)

First time the project was run outside `cargo test`. It supersedes the earlier
records wherever they disagree. Found and fixed:

- **The image could not be built** (invalid `HEALTHCHECK`), and the Debian base
  had 309 medium+ findings, so the CI gate could never have passed. Now Alpine
  with a static binary: 0 findings.
- **The database image was never scanned**: 84 medium+ findings. Now built from
  `docker/Dockerfile` and scanned under the same policy.
- **The quick start could not be completed**: generating `APP_KEY` first started
  the migration, which refuses a placeholder `APP_KEY`; and `db-init` could not
  read its script in a checkout with restrictive file modes. Replaced by
  `scripts/init-env.sh`, and the scripts are now part of the image.
- **A task without notes could not be saved.** No test had created a task over
  HTTP.
- **`TRUSTED_PROXIES` had no effect on the framework**, so behind a proxy all
  clients shared one login limit and anyone could lock the owner out. The
  documented value `1` is now refused at boot.
- "Today" was the UTC day (wrong until 08:00 in Taipei); now `APP_TIMEZONE`.
- Dropping a done task on its own column restarted its archive countdown; a
  stale "restore" could mark an open task done; NUL in the text was a 500; the
  archive sweep could race with a move.
- The CI check that `ADMIN_PASSWORD` stays out of the app pods could not fail
  (`! grep` under `bash -e`); the audit gate passed on an unrecognised report.
- Helm: the seed and archive Jobs failed on k3s until its NetworkPolicy was in
  place; the README command produced an app that answered 400.
- CSP blocked Inertia's progress bar styles; lazy chunks were preloaded from a
  404 path; "Log out" was off screen on phones.

Added: daily verified backups, a safe restore, `app:reset-password`, and
`scripts/smoke.sh` (also in CI).

Passed locally: `cargo fmt`, `clippy -D warnings`, 12 unit + 30 integration
tests (11 of the new ones fail on the previous code), `cargo audit`, `npm audit`,
`npm test`, Trivy medium+ on the repository and both images, actionlint,
shellcheck, `scripts/smoke.sh`, a scripted browser session, and the chart on
k3s v1.36.2 with Traefik.

Still unverified: the first GitHub Actions run (gitleaks and CodeQL have not run
anywhere), GitHub repo settings, an upgrade between two releases, more than one
replica, an external database, and the off-site copy of the backups.
