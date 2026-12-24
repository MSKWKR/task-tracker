# Security

Owner priorities, in order: **safety first, least privilege, no medium-or-worse
vulnerabilities in dependencies (CI blocks at MEDIUM+), owner controls all package versions, zero
dependence on any single vendor platform at runtime.** This document is the
threat model and the control set, checked against the landed code and
configuration on 2026-12-15 and re-checked by running it on 2026-12-24 (see
the verification records in [README.md](README.md)). Statements below describe what the code actually
does; where a desired control is absent or weaker than the policy, it is
called out as a **gap** rather than described as present. Anything still
marked **UNVERIFIED** could not be settled from this repository (framework
internals, a Docker/Kubernetes/GitHub run that has not happened yet, or
GitHub repo settings) and says exactly what would verify it.

## Assets

1. The task data itself (titles, deadlines, notes) — personal productivity
   data; confidentiality and integrity both matter.
2. The single user's credentials and session.
3. The host/cluster the app runs on (app must not become a pivot).
4. The repository and CI pipeline (supply chain into every deployment).
5. Database credentials and app secrets (session/signing keys).

## Threat model

### Actors

- **Unauthenticated remote attacker** — can reach the login page and any
  accidentally-public route; attempts credential stuffing, brute force,
  injection, and framework CVEs.
- **Authenticated-but-malicious / second user** — does not exist today (no
  registration), but the schema is multi-user-ready, so IDOR/owner-scoping is
  designed and tested now rather than retrofitted later. Also covers a
  compromised session being used against other users' data if users are added.
- **Malicious input author** — the user themselves pasting hostile content
  (XSS payloads, SQLi strings, oversized input) into fields; it must be stored
  and rendered as inert data.
- **Supply-chain attacker** — compromised crate/npm package, GitHub Action, or
  base image; typosquatting; malicious version bump.
- **Network attacker** — if TLS is misconfigured or absent on an exposed
  deployment (session hijack, credential interception).
- Out of scope: attacker with host/cluster-admin or DB-superuser access (game
  over by definition), physical access, and DoS beyond basic rate limiting
  (single-user app; availability hardening is proportionate, not maximal).

### Attack surfaces and controls

| Surface | Threats | Controls as landed (2026-12-15) |
|---|---|---|
| Login endpoint | Brute force, credential stuffing, user enumeration, timing oracle | Rate limit: 5 failed attempts/minute per email+client IP, then 429; cleared on success. Behind a proxy the client IP is the forwarded one, but only when the request comes from `TRUSTED_PROXIES`; spoofed headers from anywhere else are ignored (both tested). No registration route (tested). bcrypt cost 12. An unknown email gives the same error as a wrong password, and the framework does the same hashing work for it (0.3.0 source, `hash::check_login`) |
| Session cookie | Hijack, fixation, CSRF riding | Server-side sessions in PostgreSQL. Cookie `HttpOnly; SameSite=Lax`, plus `Secure` when `APP_URL` is https. The session ID changes at login; logout deletes the session on the server, so a copied cookie is dead (tested), and rotates the remember-me token. Idle lifetime 120 minutes (`SESSION_LIFETIME` unset). Payloads are stored unencrypted (`SESSION_ENCRYPT` unset). There is no absolute expiry for a session in use |
| State-changing requests | CSRF | Framework check in the web group: a state-changing request needs `Sec-Fetch-Site: same-origin` or a valid token, otherwise 403 (tested, and probed live with neither). An expired token on an Inertia visit redirects back with a notice (`src/app.rs`). SameSite=Lax is defense in depth |
| Task CRUD/move/archive | IDOR, mass assignment, enum/date/length abuse | Every task handler fetches through an owner-scoped query (`id` + `user_id`), so a foreign ID is indistinguishable from a nonexistent one and returns a generic 404 (`src/http/handlers/tasks.rs`; regression-tested for update/move/delete/restore, and other users' tasks appear on no page). Input structs use `#[serde(deny_unknown_fields)]` — extra fields are rejected, never mass-assigned (below). Server-side validation below |
| Rendering (Vue) | Stored/reflected XSS via title/notes | Text interpolation only: no `v-html`, `innerHTML`, or `eval` anywhere under `resources/`; title/notes render via `{{ … }}` in `TaskCard.vue`/`Archive.vue`. Self-only CSP (below) as backstop. Payloads are stored verbatim and rendered inert (regression-tested for storage; rendering is by construction) |
| Database | SQL injection | No raw or string-built SQL in `src/` or `database/`; all access goes through the framework model/query builder with typed filter values (parameter binding itself is framework-internal). Least-privilege roles (fixed 2026-12-15 security pass): the app connects as `task_tracker_app` (DML only: SELECT/INSERT/UPDATE/DELETE + sequence usage, NOSUPERUSER/NOCREATEDB/NOCREATEROLE/NOREPLICATION/NOBYPASSRLS), migrations as `task_tracker_migrator` (DDL, owns tables), and the bootstrap superuser is used only by the postgres container and the one-off db-init job (`docker/db-init.sh`, idempotent, also hands pre-existing bootstrap-owned tables to the migrator). Verified live against PostgreSQL 16.2: app role DML succeeds, CREATE TABLE/DROP TABLE are denied, re-running db-init converges. External DBs create the same roles via the script/SQL in deployment.md |
| HTTP layer | Clickjacking, MIME sniffing, downgrade | `src/http/middleware/security_headers.rs` adds CSP `default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; form-action 'self'; base-uri 'self'; frame-ancestors 'self'`, `Referrer-Policy: same-origin`, and `Permissions-Policy: camera=(), microphone=(), geolocation=()` on every response; the framework adds `X-Frame-Options` / `X-Content-Type-Options` (all verified live 2026-12-15). HSTS (fixed 2026-12-15): `Strict-Transport-Security: max-age=31536000; includeSubDomains` is emitted when `APP_URL` is https, or when a `TRUSTED_PROXIES` address reports https in `X-Forwarded-Proto` (tested both ways). Requests for any host other than `APP_URL`'s get 400. No TLS is shipped — termination stays at the proxy/Ingress, documented in deployment.md |
| Container | Privilege escalation, writable FS abuse | Two images, both digest-pinned Alpine with `apk upgrade`: the app (statically linked binary, uid 10001) and PostgreSQL (`docker/Dockerfile`, uid 70, `gosu` removed). Every Compose service runs unprivileged from the start with a read-only root FS, `cap_drop: [ALL]`, `no-new-privileges`, resource limits and rotated logs. Only `app` joins a network with a route out. Both images scanned clean at medium+ on 2026-12-24 (Trivy 0.77.0) |
| Kubernetes (Helm) | Over-broad SA/RBAC, secret leakage | Dedicated ServiceAccount, `automountServiceAccountToken: false` on the SA and every pod, and no Role/RoleBinding templates at all (the app never calls the k8s API). Pod/container security contexts: `runAsNonRoot`, uid/gid 10001 (postgres 70), `allowPrivilegeEscalation: false`, `readOnlyRootFilesystem: true`, drop ALL capabilities, `seccompProfile: RuntimeDefault`. Secrets come from a pre-created Secret (`secrets.existingSecret`, `secrets.create: false` by default, all secret values empty in `values.yaml`); `secrets.create=true` exists for throwaway installs and warns that values land in Helm release history. NetworkPolicy is **enabled by default** (not merely optional): default-deny for app/migration/archive and postgres pods, with only the app port inbound (`networkPolicy.ingressFrom: []` = any source to that port — tighten to the ingress controller), DNS + postgres egress, optional HTTPS egress off by default; with an external database the default egress CIDR is `0.0.0.0/0:5432` — narrow it. **Gap:** the app image is not digest-pinned by default (`image.digest: ""`, tag defaults to chart `appVersion`, repository is a placeholder); only the postgres image is tag+digest pinned. Set `image.digest` in production. Installed and exercised on k3s v1.36.2 on 2026-12-24, including that an unrelated pod cannot reach PostgreSQL. The in-chart PostgreSQL uses the official image, which has medium+ findings (mostly the unused `gosu`); see deployment.md for running the hardened image instead |
| CI (GitHub Actions) | Token over-privilege, malicious PR code, poisoned cache/action | `.github/workflows/ci.yml`: top-level `permissions: contents: read`, no job widens it, no secrets are referenced anywhere in the workflow, `pull_request` only (never `pull_request_target`), `actions/checkout` with `persist-credentials: false`, every action pinned by full commit SHA with a version comment. Gates are listed under Dependency policy. Secret-scanning (gitleaks) and SAST (CodeQL rust + javascript-typescript + actions, security-extended) jobs were added 2026-12-15; only the CodeQL job may write `security-events`, everything else stays `contents: read`. UNVERIFIED: the workflow has never run on GitHub — verify on the first push/PR and record the result |
| Dependencies | Known CVEs, malicious releases | Exact pins + committed lockfiles; audit gates in CI (below); deliberate, reviewed bumps only. On 2026-12-24 `cargo audit` (394 crates), `npm audit --audit-level=moderate` and Trivy (repository and both images) reported nothing at medium+ |
| Secrets handling | Leak via repo/image/logs | `.env` is gitignored and dockerignored (`.gitignore`, `.dockerignore`); `.env.example` holds `CHANGE_ME` placeholders only; no secrets in `Dockerfile` build args/layers (runtime env only). **Gap:** secret scanning + push protection are GitHub repo settings, not code — UNVERIFIED until enabled and recorded (below). Per-workload secret injection (fixed 2026-12-15): Compose services use explicit environment allowlists (no `env_file`); Helm uses per-workload `*SecretEnv` helpers. App/archive pods receive only `APP_KEY` + app-role `DATABASE_URL`; migration only `APP_KEY` + migrator URL; db-init the DB passwords; only the one-off seed service/Job receives `ADMIN_PASSWORD` (render-verified: default Helm render contains no `ADMIN_PASSWORD`). Production boot refuses placeholder/weak secrets (`src/secrets.rs`, unit-tested; messages name variables only) |

## Validation rules (server-side, authoritative)

Client-side checks are UX only. The server enforces the following
(`src/http/handlers/tasks.rs`, `src/domain.rs`,
`database/migrations/2026_12_15_000004_create_tasks_table.rs`):

| Field | Rule as landed |
|---|---|
| `title` | Required; trimmed; 1–120 characters (Unicode scalar values, so CJK and emoji count once; tested end to end); no control characters. Violations are field errors on the form, never truncated. Backstops: framework `max_length(120)` and DB `varchar(120)` |
| `deadline` | Required, a real calendar date as `YYYY-MM-DD`. Impossible dates, other formats, date-times and negative years are rejected (tested). DB column is a non-null `date` |
| `notes` | Optional; ≤2000 characters; newlines kept; NUL refused, because PostgreSQL cannot store it; leading/trailing whitespace is trimmed by the framework; rendered escaped. **Gap:** the DB column is unconstrained `text`, so there is no DB-level length backstop |
| `status` | Exactly one of `pending`, `working`, `done`: serde `rename_all = "snake_case"` enum deserialization rejects anything else, including case variants (no case-folding/coercion), and the DB column is an enum with those three values, default `pending`. Regression-tested with `archived` |
| IDs in URL/body | Path IDs parse as `i64` (`Params<i64>`); foreign-owner IDs behave as nonexistent (generic 404, above). The response for a non-numeric ID is framework-determined and was not recorded |
| Whole payload | **Allowlist only, reject — not ignore.** `Login`, `TaskInput`, and `MoveInput` all carry `#[serde(deny_unknown_fields)]`, so injected fields (`user_id`, `done_at`, `archived_at`, `id`, …) fail the request and persist nothing (regression-tested for task creation; the test accepts any client-error/redirect status rather than pinning one). |
| Task count | At most 1000 tasks per user (`domain::TASK_CAP`, counted including archived); creation beyond that is a field error on the form |
| Login fields | `email`: required, email format, `max_length(255)`, lowercased before use; unique in the DB. `password`: required. Password **policy** (≥12 chars, ≤72 bytes, not placeholder/known-weak; `src/secrets.rs::validate_password_policy`) is enforced at admin creation (seeder + CLI), password change, and production boot for a present `ADMIN_PASSWORD` |

Error responses: handlers abort with bare status codes (404/422) and the
Inertia error page renders only `error.status` / `error.message` as
interpolated text (`resources/js/pages/Error.vue`). `APP_DEBUG=false` is the
shipped default everywhere it is set (`.env.example`, `Dockerfile` ENV, Helm
`config.appDebug: false`, CI), and
outside local/testing the app refuses to start with `APP_DEBUG=true`
(`src/secrets.rs`).

## Authentication, session, CSRF

- **Single user, no public registration** (ADR-0004). The only routes are
  `GET|POST /login` (guest-only) and the authenticated group in
  `src/routes/web.rs`; there is no register route, and unknown paths hit a
  404 fallback. A test asserts that `/register` is a 404. The
  framework itself registers `/_workflow/resume` (see the last section).
- **Provisioning** is an operator action with two paths, both create-only:
  the idempotent seeder (`database/seeders/mod.rs`) creates the admin from
  `ADMIN_EMAIL`/`ADMIN_PASSWORD` if absent (and seeds example tasks only when
  `SEED_EXAMPLES=true`, default false), or the CLI
  `app:create-admin --email … [--name …]`
  (`src/console/create_admin.rs`). The password is never taken from argv
  (shell history / process list): it comes from `ADMIN_PASSWORD` or a
  masked interactive prompt, and must meet the password policy.
- **Password storage:** framework `PasswordHash` type (`src/models/user.rs`,
  `#[serde(skip)]` so it is never serialized into Inertia props, as is
  `remember_token`); the hash algorithm dependency in `Cargo.lock` is
  `bcrypt` 0.19.3 at cost 12 by default (`BCRYPT_ROUNDS` unset; pinned
  framework `config/hashing.rs`). Plaintext or fast hashes would be a
  release blocker;
  nothing in the app code does either.
- **Rate limiting** on login: `Limit::per_minute(5)` keyed by
  `login:{lowercased email}|{request IP}`; the limit is checked before each
  attempt, only failures are counted, and the counter is cleared on success
  (`src/http/handlers/auth.rs`). The sixth failed attempt inside the window
  returns 429 (regression-tested). There is no progressive backoff or
  longer lockout beyond the one-minute window, and no rate limit on any
  other endpoint except password change, which has the same
  5-failures/minute limit keyed by user ID + IP (regression-tested).
  Behind a proxy the limit counts real clients only when `TRUSTED_PROXIES`
  is set. Without it every client has the proxy's address, so anyone could
  keep the owner locked out by failing five logins a minute.
- **Session:** see the table above.
- **Password change exists; email reset deliberately does not**
  (fixed 2026-12-15). Authenticated `GET|POST /password` requires the
  current password, enforces the ≥12-char policy + confirmation +
  must-differ, is rate-limited (5 failures/min per user+IP), and calls
  the framework `update_password`, which rotates the current session ID
  and invalidates the user's other sessions/remember cookies
  (regression-tested: wrong current rejected, old password stops
  working, new password logs in). No mail surface is added. A forgotten
  password with no live session is reset by an operator with
  `app:reset-password --email …` (masked prompt; ends every session and the
  remember-me token; tested).
- **TLS:** the app itself serves plain HTTP and assumes TLS termination at
  a reverse proxy/ingress for any non-localhost exposure; set
  `APP_URL=https://…` so the session cookie gets `Secure` and the app
  emits HSTS (above), and set `TRUSTED_PROXIES` to the proxy's address. Running exposed over
  plain HTTP is unsupported. Compose publishes the app on
  `${APP_BIND:-127.0.0.1}:${APP_PORT:-8080}` — loopback-only by default —
  and the database publishes no port at all, reachable only on the
  internal `backend` network (`compose.yaml`). The Helm Service is
  `ClusterIP` and Ingress is disabled by default with no TLS configured;
  enabling it without TLS would expose plain HTTP inside the cluster edge.

## Dependency policy

The owner controls all package versions. Nothing auto-upgrades into a release.

1. **Exact pinning, as landed.** Framework `laravel-rust = "=0.3.0"` and the
   only other direct crates `serde = "=1.0.230"`, `serde_json = "=1.0.157"`
   (`Cargo.toml`); all `package.json` versions are exact (no `^`/`~`);
   `Cargo.lock` and `package-lock.json` are committed. CI and the image
   build install frozen: `cargo fetch/clippy/test/build --locked`,
   `npm ci`. Base images (node, rust, alpine runtime, postgres) are pinned
   by tag and digest in the `Dockerfile`, `compose.yaml`, Helm values, and
   CI. GitHub Actions are pinned by full commit SHA with version comments.
   Rust 1.100.1 (`rust-toolchain.toml`, CI, Dockerfile), Node 24.24.0, Helm
   v4.3.3, and cargo-audit 0.23.0 are pinned in CI. The one exception is
   the Helm app image reference (placeholder repository, no digest by
   default — gap in the table).
2. **Medium-or-worse bar (owner decision 2026-12-15).** A known
   **medium, high, or critical** vulnerability (CVSS ≥ 4.0, or the
   scanner's medium+ severity) in any shipped dependency — Rust, JS,
   base image, repo filesystem — blocks merge/release, **including
   unfixed findings** (Trivy `ignore-unfixed: false`). Low/none are
   triaged with a recorded decision. Scanner suppressions, if any, are
   narrow (single advisory, single package), commented, and time-boxed;
   there are currently none. Cargo advisories without a CVSS vector
   fail closed (`scripts/check_cargo_audit.py`).
3. **Audit gates in CI** (`.github/workflows/ci.yml`, ADR-0007), no path
   filters (every push/PR + weekly schedule runs all gates, so tests/,
   build.rs, rust-toolchain.toml, .env.example, workflow, Dockerfile, or
   chart changes cannot skip them), final `CI gate` job requiring all:
   *rust* — fmt, clippy `-D warnings`, `cargo test --offline` against a
   Postgres service, cargo audit gated at medium+ by
   `scripts/check_cargo_audit.py` (unit-tested); *frontend* — `npm ci`,
   `npm audit --audit-level=moderate`, `npm test`, build; *docker* —
   build of both images + Trivy `MEDIUM,HIGH,CRITICAL`,
   `ignore-unfixed: false`, `exit-code: 1`, then `scripts/smoke.sh`; *trivy-fs* — repo filesystem vuln/secret/misconfig at
   the same severity; *secrets* — gitleaks (SHA-pinned); *codeql* —
   CodeQL SAST for rust, javascript-typescript, and actions
   (security-extended; only job with `security-events: write`; free on
   public repos); *helm* — lint + template in internal/external/seed
   modes plus assertions that `ADMIN_PASSWORD` never reaches
   app/archive/migration renders and db-init script copies don't drift.
   CodeQL findings appear under code scanning but do not fail the
   job by themselves; make that a branch rule ("Require code scanning
   results"). UNVERIFIED: none of these gates has executed on GitHub yet; all
   but gitleaks and CodeQL were run locally on 2026-12-24.
4. **Bump process.** Bumps are deliberate PRs: read changelog/release notes,
   check advisory status, run the full offline regression suite + CI gates,
   one logical bump per PR where feasible (framework bumps always solo).
   Dependabot is configured (`.github/dependabot.yml`: cargo, npm, docker,
   github-actions, helm; weekly, grouped minor/patch, 7-day cooldown,
   5 open PRs max per ecosystem) and may *propose*; there is no auto-merge
   workflow in the repo, and auto-merge being off is a repo setting to
   confirm with the others below. Beta framework ⇒ every bump is treated
   as potentially breaking (ADR-0001).
5. **Prune.** Periodically remove unused dependencies/features (default
   features off where unused); every dependency is attack surface and audit
   burden. New dependencies need justification: what it does, maintenance
   health, license, transitive count, and why stdlib/existing deps don't cover
   it. Prefer few, well-maintained crates/packages over convenience sprawl.
   Current direct surface is minimal: 3 crates (framework with only the
   `database-postgres` feature, `serde`, `serde_json`) and 2 runtime npm
   packages (`vue`, `@inertiajs/vue3`).
6. **Provenance.** Only crates.io / npm registry sources: every
   `Cargo.lock` source is the crates.io index (no git dependencies) and
   every `package-lock.json` resolution is `registry.npmjs.org`. Verify
   package name spelling against the official project (typosquat check)
   when adding.
7. **Build hygiene.** No secrets in build args/layers; multi-stage image so
   build toolchains and sources don't ship; run as non-root (10001). The
   runtime image adds only `ca-certificates` and `tzdata` (the framework's
   scheduler needs it to boot) to Alpine; the binary links nothing.

## CI / repository security

- Default workflow token permissions are read-only (`contents: read` at the
  top level) and no job elevates them; there is no SARIF upload or other
  write need in the current workflow.
- Fork PRs get no secrets and no write token: the workflow references no
  secrets at all (the CI database password is a throwaway literal in the
  workflow file), uses `pull_request`, and never `pull_request_target`.
- Branch protection on the default branch (required status checks = the
  security gates, no force-push, PR required) is a GitHub setting, not
  code: **UNVERIFIED** — verify in repo Settings → Branches after the repo
  exists and the first CI run has produced check names to require, and
  record the date enabled here. Require the single `CI gate` job,
  which needs every other job; there are no path filters, so it always
  runs and never sits pending.
- Secret scanning + push protection, Dependabot alerts, and Dependabot
  security updates are likewise repo settings: **UNVERIFIED** — verify in
  Settings → Code security and record the date. CI-side, gitleaks +
  Trivy secret scanning now catch committed secrets even before those
  settings are enabled; `.gitignore`/`.dockerignore` and
  placeholder-only examples remain the first line.
- No license file is intentional (ADR-0006) — it does not reduce the need for
  the above; public code is readable by attackers, so security must not rely
  on obscurity anywhere.

## Logging and privacy

- **Gap:** the app code contains no explicit security logging — no log
  statements for auth successes/failures, rate-limit events, or archive
  runs (the archive command prints only a count to the console). Whatever
  request/error logging exists is framework-internal and its content
  (whether it ever includes passwords, session IDs, CSRF tokens, or notes
  content) is UNVERIFIED; inspect the framework's log output on first
  deploy before relying on it for incident response. The requirement
  stands: log auth and rate-limit events with debugging context, never
  passwords, session IDs, CSRF tokens, or full notes content.
- No analytics/telemetry/third-party calls from the app or frontend: no
  external URLs under `resources/`, system font stack, and the CSP allows
  only `'self'` sources.
- Task data leaves the deployment only via operator-initiated backup/export.

## Known residual risks

- **Beta framework** (ADR-0001): unknown CVEs, breaking changes, thin
  ecosystem scrutiny. Mitigated by pinning, regression tests, small surface,
  and readiness to patch/fork/replace. CSRF
  enforcement, proxy headers, host checking and session revocation are
  framework behavior; the regression suite covers them, so a framework bump
  that changes them fails CI.
- **Single-user ⇒ single credential** is a single point of compromise;
  mitigated by rate limiting (5 failures/min per email+IP), bcrypt-family
  password hashing, TLS, the ≥12-char password policy, and in-app
  password change with session rotation; (future option) MFA — not in
  current scope, would need an ADR. No email reset path exists by
  design; recovery is an operator command.
- **Backups on the same disk** as the database until an off-site copy is set up
  (deployment.md).

## Framework-exposed surface (observed 2026-12-15)

`route:list` on the built binary shows one route not defined by this app:
`GET|POST|HEAD /_workflow/resume` (`laravel::url::accept`), registered by the
framework's workflow subsystem. It is part of the beta framework's default
surface; this app does not use workflows. Treat it as attack surface to
re-check on every framework bump: confirm its authentication requirements in
the framework changelog/source (0.3.0 refuses requests without a signature made
with `APP_KEY`), and block it at the reverse proxy/Ingress if
your deployment does not need it. The framework also provides the public
`GET /up` health endpoint (`src/app.rs`). Also verified live: session cookie
is `HttpOnly; SameSite=Lax` (plus `Secure` when `APP_URL` is https), and the
app adds a self-only CSP, `Referrer-Policy: same-origin`, and a restrictive
`Permissions-Policy` on top of the framework's `X-Frame-Options` /
`X-Content-Type-Options`. HSTS is sent when `APP_URL` is https (or via
trusted-proxy `X-Forwarded-Proto`), never on plain http.
