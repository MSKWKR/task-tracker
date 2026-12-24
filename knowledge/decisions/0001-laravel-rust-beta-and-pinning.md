# ADR-0001: Laravel Rust 0.3.0 (beta), pinned exactly

- **Status:** Accepted (2026-12-15)
- **Deciders:** Repository owner

## Context

The backend needs a productive web framework with auth, sessions, CSRF,
validation, ORM/migrations, and Inertia support, in a language/runtime the
owner trusts for a safety-first, least-privilege deployment. Laravel Rust
0.3.0 provides a Laravel-style developer experience on Axum/Tokio, compiling
to a single binary — attractive for portability (one artifact for Compose and
Helm, no runtime interpreter, small container). It is explicitly **beta**:
APIs may break between releases, documentation and ecosystem scrutiny are
thinner than mature frameworks, and security response maturity is unproven.

## Decision

- Build on **Laravel Rust 0.3.0**, pinned **exactly** (`=0.3.0` or the
  ecosystem-equivalent exact constraint) with `Cargo.lock` committed and
  `--locked` used in CI and image builds.
- No floating/range upgrades of the framework, ever. A framework bump is a
  deliberate, solo PR: read release notes, expect breakage, run the full
  offline regression suite (testing.md) plus all CI security gates.
- Depend only on framework behavior covered by our own regression tests for
  security-critical paths (auth, session, CSRF, rate limiting, validation,
  owner scoping). Where the framework lacks a control, implement it in app
  code/middleware rather than assuming it exists — verify, don't trust.
- Keep framework coupling contained: business rules (validation limits,
  `done_at`/archive invariants, ordering) expressed in app code and tests so
  a framework replacement, while painful, is bounded.

## Consequences

- **Positive:** single-binary deployment; Rust memory safety removes whole
  vulnerability classes; Axum/Tokio are mature foundations under the beta
  layer; owner controls exactly when the framework changes.
- **Negative / accepted risk:** breaking changes on upgrade; possible
  undiscovered framework CVEs with slower disclosure; smaller community for
  answers; beta APIs may force workarounds. Mitigations: exact pinning, audit
  gates with a no-high/critical bar (security.md), small attack surface (no
  uploads/rich text/public API), regression tests as a safety net, readiness
  to patch or fork if a critical issue is unaddressed upstream.
- Every version bump re-triggers the knowledge-base review
  (knowledge/README.md) and this ADR's revisit check.

## Alternatives considered

- **Mature Rust stack directly (Axum + hand-rolled auth/session/CSRF):** more
  control, but reimplementing security-critical plumbing is its own risk and
  slows delivery; Laravel Rust's conventions are the point of the exercise.
- **PHP Laravel:** mature and Inertia-native, but heavier runtime footprint
  and not the owner's chosen direction for this repo.
- **Tracking latest beta continuously:** rejected — uncontrolled change in a
  safety-first project; the owner controls all package versions.

## Revisit when

Framework reaches a stable 1.0 (re-decide pinning strictness — likely keep
exact pins anyway), a high/critical advisory affects 0.3.0 without a timely
fix, or upgrade breakage exceeds the value of staying.
