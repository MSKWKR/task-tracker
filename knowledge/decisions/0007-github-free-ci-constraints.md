# ADR-0007: CI security gates within GitHub Free constraints (public repo)

- **Status:** Accepted (2026-12-15)

## Context

The repo is public on GitHub Free (ADR-0006). The owner requires **full
security gates** — dependency audit with a no-high/critical bar, secret
scanning, SAST/static checks, container scanning, tests, lint/format — but
the pipeline must fit free-tier limits and must not depend on paid features
or on GitHub as a runtime dependency (CI is replaceable; the app is not
coupled to it). Exact free-tier entitlements change over time and differ for
public vs private repos, so specific quota numbers are **UNVERIFIED** here by
design: verify current limits (Actions minutes, cache and artifact storage,
concurrency) in GitHub's billing/limits documentation and the repo's
Settings at setup and at each review, and record the date and result there,
rather than trusting numbers baked into this file. No quota number in this
ADR should be quoted as fact until that check has been done.

## Decision

- **GitHub Actions** is the CI system; workflows live in-repo, use standard
  hosted runners, and are kept lean: dependency caching, concurrency
  cancellation of superseded runs, and job splitting only where it doesn't
  weaken gates. Path filters must never skip security gates on changes that
  could affect them (when in doubt, run the gate).
- **Gate set (required status checks on the default branch):**
  - Build + offline regression suite (testing.md), `--locked`/frozen installs.
  - Format/lint (Rust + frontend) — fail on findings, no auto-fix commits.
  - Rust dependency audit and JS dependency audit; **high/critical findings
    fail the build** (security.md). Medium/low triaged, not silently ignored.
  - Secret scanning + push protection (public-repo feature — verify enabled
    in settings; it is a setting, not code).
  - SAST/code scanning where available to public repos on Free (e.g. CodeQL —
    verify language coverage for Rust/JS at setup; if a language isn't
    covered, substitute a local linter/audit tool in Actions rather than
    dropping the gate).
  - Container image vulnerability scan of the built image before any publish.
  - Dependabot (or equivalent) alerts + update PRs for crates, npm, Actions,
    and base images — proposals only, never auto-merge (security.md).
  The gate *semantics* above are the requirement and tools are replaceable
  without a new ADR. The tools as landed, and where they fall short of the
  semantics above, are recorded in "Implementation status" below.
- **Least-privilege workflows:** top-level `permissions: contents: read`;
  per-job elevation only where needed (e.g. SARIF upload), commented why.
  Actions pinned by full commit SHA. No secrets to fork PRs; avoid
  `pull_request_target`. Branch protection requires the gates and forbids
  force-push (setting — verify and record enablement date).
- **Fit Free by design:** public-repo standard-runner usage is the intended
  budget; avoid large matrices, macOS/Windows runners, and self-hosted
  runners (self-hosted + public repo is a security hazard with fork PRs).
  Keep artifacts small/short-retention. If a gate can't fit, replace the tool
  with a lighter one — never drop the gate to fit.
- **Portability:** gates are ordinary commands (`cargo test`, audit tools,
  scanners) runnable locally/offline where feasible, so CI could move to
  another provider without redesigning the checks. No GitHub-only runtime
  dependency in the app itself.

## Implementation status (verified against the landed tree, 2026-12-15)

This section records what actually landed; it does not change the decision
above. Source of truth: `.github/workflows/ci.yml` (the only workflow) and
`.github/dependabot.yml`. Everything below is *configured*; the first GitHub
Actions run is still **UNVERIFIED** (see the end of this section), so no gate
has yet been observed passing or failing in CI.

Landed as decided:

- **Triggers/runners:** `push` to `main` and `pull_request` (never
  `pull_request_target`), all four jobs on `ubuntu-24.04` standard runners,
  no matrix, no macOS/Windows, no self-hosted runners, no uploaded
  artifacts. Concurrency cancels superseded PR runs only; `main` runs are
  never cancelled mid-flight. Caching: `Swatinem/rust-cache`, an
  `actions/cache` entry for the cargo-audit binary, npm cache via
  `setup-node`, and Docker layer cache (`type=gha`).
- **Least privilege:** top-level `permissions: contents: read` and no
  per-job permission blocks at all (no job elevates; there is no SARIF
  upload). Every action is pinned by full commit SHA with the version in a
  trailing comment (checkout v7.0.1, rust-cache v2.9.3, cache v6.1.0,
  setup-node v7.2.0, setup-buildx v4.4.1, build-push v7.4.0, trivy-action
  v0.36.0, setup-helm v5.1.0). `persist-credentials: false` on checkout.
  No secrets are referenced anywhere in the workflow; the test-database
  password is a literal throwaway value for the ephemeral Postgres service
  container (digest-pinned `postgres:18.7-alpine`).
- **Rust gate** (`rust` job): pinned Rust 1.100.1 (matches
  `rust-toolchain.toml`), `cargo fetch --locked`, `cargo fmt --all --
  --check`, `cargo clippy --all-targets --all-features --locked --offline
  -- -D warnings`, `cargo test --all-features --locked --offline` against
  the Postgres service, then `cargo audit` (cargo-audit 0.23.0, installed
  pinned with `--locked`; needs network for the RustSec DB, deliberately
  not `--offline`). `cargo audit` is invoked with no severity threshold
  argument, unlike the explicit `--audit-level=high` on the npm side.
- **Frontend gate** (`frontend` job): Node 24.24.0, `npm ci --no-audit
  --no-fund`, `npm audit --audit-level=high`, `npm test`, `npm run build`.
- **Container gate** (`docker` job, `needs: [rust, frontend]`): Buildx
  build with `push: false` (nothing is published from CI), then
  `aquasecurity/trivy-action` v0.36.0 scanning `os,library` at
  `HIGH,CRITICAL` with `exit-code: "1"` — but see the `ignore-unfixed`
  deviation below.
- **Helm gate** (`helm` job): Helm v4.3.3, `helm lint` plus `helm template`
  renders for in-cluster-Postgres and external-Postgres modes with content
  assertions. (Helm lint/template were also verified locally at delivery;
  the CI job itself has not run yet.)
- **Dependabot** (`.github/dependabot.yml`): weekly (Monday) grouped update
  PRs with a 7-day cooldown and open-PR limit 5 for `cargo`, `npm`,
  `docker` (Dockerfile/compose base images), `github-actions` (SHA bumps),
  and `helm` (chart images). Nothing auto-merges; there is no auto-merge
  workflow or configuration in the repo.

Deviations from the decision above (recorded, not normalized):

- **Path filters can skip every gate.** Both triggers filter on paths
  (`src/**`, `resources/**`, `database/**`, `public/**`, manifests/lockfiles,
  `Dockerfile`, `compose.yaml`, `charts/**`, `ci.yml`, `dependabot.yml`).
  A change touching only `tests/**`, `build.rs` (which executes at build
  time), `rust-toolchain.toml`, or `.env.example` triggers **no CI at all**,
  contrary to "path filters must never skip security gates on changes that
  could affect them". Docs-only changes skipping CI is intended. The
  workflow's own header notes that if these jobs become required status
  checks, path-filtered PRs will leave them pending and a single required
  gate job (or dropping the filters) is needed at that point.
- **No frontend lint/format gate.** `package.json` has only `dev`, `build`,
  and `test` scripts; CI runs no ESLint/Prettier/`tsc` check. The
  "format/lint (Rust + frontend)" gate is Rust-only as landed.
- **No SAST/code scanning.** There is no CodeQL workflow or other SAST tool
  in `.github/workflows/`; the only static analysis is Clippy with
  `-D warnings`. Whether CodeQL covers Rust/JS for this repo on Free, and
  whether Clippy is an acceptable substitute gate, is an open decision —
  as landed, the SAST gate is absent, not substituted.
- **Trivy ignores unfixed findings.** `ignore-unfixed: true` means
  HIGH/CRITICAL vulnerabilities with no fix available do **not** fail the
  build, so the container gate enforces "no fixable high/critical", which
  is weaker than the no-high/critical bar in the decision and security.md.
  The rationale is commented in `ci.yml` (unfixed base-image CVEs would
  block every PR with no available action).

Still **UNVERIFIED** — each item names exactly what would verify it:

- **First GitHub Actions run** (including the Docker image build and the
  Trivy scan results, neither of which has run anywhere yet): push to
  `main` or open a PR touching a filtered path and observe all four jobs
  (`rust`, `frontend`, `docker`, `helm`) complete; record the run date and
  outcome here. Until then, "enforced in CI" anywhere in these docs means
  "configured in `ci.yml`".
- **GitHub Free quota numbers:** check current Actions/cache/artifact
  limits in GitHub documentation and repo Settings (see Context); record
  date and figures at that point, not before.
- **Repo settings that are not code:** secret scanning + push protection,
  Dependabot alerts + security updates (the `dependabot.yml` header says to
  enable them in Settings > Code security), and branch protection
  (required status checks naming the four jobs, force-push forbidden).
  Verify each in repo Settings and record the enablement date here; none
  of them can be confirmed from the repository contents.

## Consequences

- **Positive:** strong supply-chain and code-security posture at zero CI cost;
  public-repo security features (secret scanning, code scanning, Dependabot)
  do heavy lifting; required checks make gates real rather than advisory.
- **Negative / accepted risk:** GitHub can change Free entitlements, runner
  availability, or feature gating — pipeline may need rework; hosted-runner
  queue times and cache limits are outside owner control; some scanners'
  free/public terms restrict use cases (verify before adopting). Mitigation:
  portable gate commands, lean workflows, periodic entitlement re-verification.

## Alternatives considered

- **Private repo + paid plan:** buys features/minutes; rejected — cost and
  lock-in without need, and loses public-repo security features.
- **Self-hosted runners:** rejected for a public repo (fork-PR code execution
  on owner hardware) and operational burden.
- **Minimal CI (tests only), audits run manually:** rejected — manual gates
  get skipped; the no-high/critical bar must be mechanical.
- **Third-party CI provider:** viable and kept possible by portable commands,
  but adds another account/supply-chain surface today for no gain.

## Revisit when

GitHub changes Free/public entitlements materially, a gate tool is
discontinued or relicensed, repo goes private, or CI duration/cost becomes a
real constraint — then re-verify entitlements first, redesign second.

## Amendment — 2026-12-15 security fix pass

Owner raised the bar: **medium-or-worse blocks CI**, including unfixed
findings. Concretely: Trivy (image + filesystem) at
MEDIUM,HIGH,CRITICAL with `ignore-unfixed: false`; `npm audit
--audit-level=moderate`; cargo audit gated at CVSS ≥ 4.0 by
`scripts/check_cargo_audit.py` (no-CVSS advisories fail closed);
gitleaks secret scanning; CodeQL SAST (rust, javascript-typescript,
actions — all supported, free on public repos); **no path filters**
(every push/PR plus a weekly schedule runs all gates, so no change can
skip them); final `CI gate` job as the single required check. This
supersedes the high/critical-only and `ignore-unfixed: true` statements
above.

## Amendment — 2026-12-24 review

The docker job also builds and scans the database image and runs
`scripts/smoke.sh` against both images. `apk upgrade` is never taken from the
layer cache. CodeQL uploads its findings but does not fail the job by itself:
for a blocking SAST gate, add the "Require code scanning results" branch rule
next to the required `CI gate` check.
