# ADR-0006: Public repository with no license file

- **Status:** Accepted (2026-12-15)

## Context

The repository is public on GitHub (which also underpins the CI economics in
ADR-0007), but the owner has not chosen to grant reuse rights. Adding a
license is a legal grant that is effectively irrevocable for code already
released under it; picking one casually — or letting a template default pick
one — would be an unforced, hard-to-reverse decision.

## Decision

- **No license file** (`LICENSE`, `LICENSE.md`, `COPYING`, etc.) and no
  license headers added by tooling/templates. This is deliberate, not an
  oversight; do not "helpfully" add one in a PR.
- Consequence under default copyright law (general information, not legal
  advice): the code is publicly *readable*, but others have no granted right
  to copy, modify, or redistribute it beyond what law independently allows
  (e.g. viewing/forking within GitHub's own terms of service). Public ≠
  open source.
- Dependencies keep their own licenses; the no-license stance applies to this
  repo's original code. Dependency license compliance (notices, copyleft
  obligations if any dep imposes them) still applies and is part of the
  new-dependency review in security.md. A dependency whose license conflicts
  with the owner's intent is rejected or replaced.
- Security posture assumes full public readability: no security through
  obscurity, no secrets in history, secret scanning on (security.md).

## Consequences

- **Positive:** owner retains all rights and the option to license later on
  chosen terms; no accidental irrevocable grant; public repo still enables
  free-tier CI/security features (ADR-0007) and transparency.
- **Negative:** others cannot legally reuse/contribute under clear terms,
  which will deter contributions and reuse — accepted for a personal project;
  ambiguity may prompt questions that a license would have answered; if the
  owner later wants community adoption, licensing then applies going forward
  and prior code's status should be stated explicitly at that time.

## Alternatives considered

- **Permissive license (MIT/Apache-2.0):** maximizes reuse; rejected for now
  because the grant is irrevocable and not currently desired.
- **Copyleft (GPL/AGPL):** rejected for now on the same grounds; AGPL's
  network clause is a policy decision to make deliberately, not by default.
- **Private repository:** rejected — loses GitHub Free public-repo CI/security
  feature set (ADR-0007) and transparency, for confidentiality the code
  doesn't need.

## Revisit when

The owner decides to invite reuse/contributions, publish releases for others
to run, or accept external contributions at scale (at which point a license
plus contribution terms should land together, in a superseding ADR).
