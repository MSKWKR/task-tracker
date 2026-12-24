# Testing

The regression suite is **offline**: once dependencies are fetched, tests run
with no network access — no external APIs, no cloud services, no vendor
platform. If a test needs the network, it is a bug in the test.

As of 2026-12-24: 12 Rust unit tests (`src/config`, `src/domain.rs`,
`src/secrets.rs`, HSTS), 30 Rust integration tests (`tests/regressions.rs`),
3 frontend unit tests (`resources/js/lib/tasks.test.mjs`) and
`scripts/test_check_cargo_audit.py` for the audit gate. `scripts/smoke.sh`
additionally runs the real images under Compose; it needs Docker and about a
minute. There is no Makefile or other task runner; the commands below are the
whole interface. No test is skipped.

## Running the suite

Prerequisites:

- Rust **1.100.1**, pinned in `rust-toolchain.toml` (components `rustfmt`,
  `clippy`); `Cargo.toml` declares `rust-version = "1.99"` as the floor.
- Node + npm (the only JS package manager; `package-lock.json` is committed).
  CI and the Dockerfile pin Node **24.24.0**; `package.json` declares no
  `engines` range.
- PostgreSQL for the Rust integration tests. The harness
  (`src/testing.rs`) calls `refresh_database()`, which isolates each test;
  the test user needs create-database permission. Point `DATABASE_URL` at a
  disposable test database, never at dev/prod data. In CI
  (`.github/workflows/ci.yml`, `rust` job) this is a digest-pinned
  `postgres:18.7-alpine` service container; locally any reachable PostgreSQL
  works.

```bash
cargo fetch --locked && npm ci   # one-time fetch; network allowed here only

# Rust unit + integration/regression tests (offline):
DATABASE_URL=postgres://postgres@127.0.0.1:5432/task_tracker_test cargo test --offline
# CI runs the stricter variant: cargo test --all-features --locked --offline
# (plus cargo fmt --check and cargo clippy --all-targets -- -D warnings)

npm test        # node --test resources/js/lib/*.test.mjs (package.json "test")
npm run build   # Vite production build; also a CI gate
```

Rules:

- `--locked` / `npm ci` so tests run against the exact pinned dependency set
  that ships; a lockfile drift failure is a real failure.
- Tests must pass with networking disabled after the fetch step. This is
  verified, not aspirational: the 2026-12-15 record ran `cargo test
  --offline`, integration tests dispatch requests in-process through the
  full middleware stack (`tests/regressions.rs` header), and the JS tests
  use only `node:test`/`node:assert`. The audit gates (`cargo audit`,
  `npm audit`, Trivy) are separate CI steps that do need network for
  advisory data; they are not part of the test suite.
- Test database is disposable and isolated from any dev/prod data; tests
  create their own users/tasks and never depend on seed data.
- Time control: integration tests backdate `done_at` relative to
  `laravel::now()`, or stop the clock with `app.travel_to(…)` (the time zone
  test does). Fixed deadline strings in fixtures are far enough from today not
  to matter.
- `src/testing.rs` builds the app under test. `create_behind_proxy_in_taipei`
  is a second variant with a trusted proxy, a non-UTC time zone and database
  sessions; name it with `#[laravel::test(app = …)]`.
- A green run is required before merge; CI is configured to run the same
  suite (ADR-0007). **UNVERIFIED:** the first GitHub Actions run and
  branch-protection/required-check enablement — verify by observing a green
  CI run on the default branch and checking repo Settings; see ADR-0007.
  Skipped/ignored tests need a comment with reason and revisit condition
  (there are currently none).

## What each regression case guards

Each case exists because the failure it prevents is a real class of bug or
attack, not for coverage percentage. Names are from `tests/regressions.rs`
unless noted.

| Area | What is guarded | Test |
|---|---|---|
| Auth | Guests are sent to login from every page and every change; no registration route | `guests_are_redirected_to_login`, `guests_cannot_change_anything_and_cannot_register` |
| Auth | Logout kills the session on the server, not just the cookie | `logout_and_password_reset_end_sessions` |
| Rate limit | 6th failed login or password change in a minute is 429 | `login_works_and_is_rate_limited`, `change_password_is_rate_limited` |
| Proxy | The limit counts each client behind the trusted proxy; spoofed headers do not help; an attacker cannot lock the owner out | `login_limit_is_per_client_behind_a_proxy` |
| Proxy | `X-Forwarded-Proto` counts only from the trusted proxy | `forwarded_headers_count_only_from_the_trusted_proxy` |
| Config | A bad `TRUSTED_PROXIES` or `APP_TIMEZONE` stops the boot | `invalid_proxy_or_time_zone_stops_the_boot`, unit tests in `src/config/mod.rs` |
| Secrets | Production refuses placeholder, weak or missing secrets, without printing them | unit tests in `src/secrets.rs` |
| CSRF | A cross-site post is refused | `cross_site_posts_are_refused` |
| IDOR | Another user's task: 404 for update, move, restore and delete, same as a task that does not exist; it appears on no page | `owner_scoping_hides_other_users_tasks`, `another_users_task_cannot_be_updated` |
| Mass assignment | Extra fields are rejected and nothing is stored | `mass_assignment_fields_are_rejected` (create only) |
| Saving | A task without notes can be created and edited, and notes can be cleared | `tasks_can_be_created_and_edited_without_notes` |
| Validation | Status allowlist, real dates in one format, length caps counted in characters, no unstorable characters, task cap shown on the form | `validation_rejects_bad_status_date_and_lengths`, `deadlines_must_be_plain_calendar_dates`, `length_caps_count_characters_end_to_end`, `unstorable_text_is_a_field_error_not_a_server_error`, `task_cap_is_reported_on_the_form`, unit tests in `src/domain.rs` |
| Injection | XSS and SQL payloads are stored as plain data | `xss_and_sqli_payloads_are_inert_data` (storage; rendering rests on Vue interpolation) |
| Moves | `done_at` is set and cleared; moving done to done keeps the archive countdown | `move_transitions_set_and_clear_done_at`, `moving_a_done_task_to_done_keeps_its_archive_countdown` |
| Archive | Exactly the done tasks at least 7 days old are archived, by page load and by command; restore works, and does nothing to a task that is not archived | `done_tasks_auto_archive_after_seven_days_and_restore`, `archive_command_archives_only_elapsed_done_tasks`, `restoring_a_task_that_is_not_archived_changes_nothing` |
| Overdue | The day changes at midnight in `APP_TIMEZONE`; due today is not overdue | `overdue_follows_the_configured_time_zone` |
| Ordering | Next deadlines: earliest first, ties by id, done left out | `next_view_orders_by_deadline_then_id_and_leaves_out_done` |
| Password | Change needs the current one; operator reset ends every session and refuses weak passwords and unknown users | `change_password_requires_current_and_rotates_credential`, `logout_and_password_reset_end_sessions`, `password_reset_refuses_unknown_users_and_weak_passwords` |
| Headers | CSP present, HSTS absent on plain http | `security_headers_present_hsts_only_on_https` |
| Drag and drop | Drops on the same column and foreign data are ignored | `resources/js/lib/tasks.test.mjs` |
| Seeding | No-op without credentials; twice leaves one user | `seed_is_idempotent`, `scripts/smoke.sh` |
| Deployment | First start, unprivileged containers, database role limits, login, saving, backup, restore | `scripts/smoke.sh` |

## Adding a case

1. **Name the failure first.** Every new test states, in its name or a comment,
   the bug/attack it prevents. "Coverage" alone is not a reason.
2. **Bug fixes ship with the regression test** that fails before the fix and
   passes after. Security fixes especially: reproduce as a test (payload,
   IDOR attempt, limit bypass) before patching.
3. **Test at the boundary:** limit−1, limit, limit+1; day 6 vs day 7 (the
   archive boundary as implemented); due yesterday/today/tomorrow; foreign
   ID vs nonexistent ID.
4. **Keep it offline and deterministic:** no network, no wall-clock dependence
   (pass `today`/`now` in, or backdate relative to now), no ordering
   assumptions on unordered queries, no shared mutable fixtures between tests.
5. **Use hostile fixtures** for input tests (XSS/SQLi strings above) rather
   than sanitized happy-path data.
6. Update the table in this file in the same change, mapping the case to its
   test name and marking partial coverage honestly.

## Out of scope / gaps to record honestly

- Browser-level E2E: **absent**. The UI (dialog, drag and drop, CSP, phone
  layout) was checked by hand with a scripted Chromium on 2026-12-24, but
  nothing repeats that check.
- Frontend component tests: absent. Only the pure helpers in
  `resources/js/lib/tasks.mjs` are unit-tested; Vue components/pages are
  covered only by the production build succeeding.
- Load/performance testing: not required for single-user scope.
- Fuzzing: absent (no fuzz targets in the tree); optional future addition
  for validation parsers (date/enum/length); record here if adopted.
