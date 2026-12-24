# ADR-0005: Docker Compose and Helm deployment targets

- **Status:** Accepted (2026-12-15)

## Context

The app must be portable: runnable on a single host with minimal ceremony,
and on Kubernetes where the owner already operates clusters. It must not
depend on any single vendor platform, PaaS, or proprietary service — the same
single-binary image should run anywhere containers run. State is PostgreSQL
only (ADR-0003), which both targets can provide or point at externally.

## Decision

- Ship **both**: a Compose file (app + Postgres, named volume) and a **Helm
  chart** (Deployment, Service, optional Ingress, Secret refs, probes,
  security contexts). Same pinned image in both; no per-environment builds.
- Least privilege in both: non-root, dropped capabilities, read-only root FS
  where feasible, Postgres unpublished in Compose, dedicated ServiceAccount
  with no extra RBAC in Helm, secrets injected — never in image, repo, or
  chart defaults (security.md, deployment.md).
- Image tags pinned exactly; `latest` is never a deployment value. As
  shipped: base and Postgres images are pinned by tag + digest in the
  `Dockerfile`, `compose.yaml`, and chart values; the app image itself is
  built locally as `task-tracker:local` under Compose, and in Helm its
  repository is still the placeholder `ghcr.io/OWNER/task-tracker` with
  tag defaulting to the chart `appVersion` (`0.1.0`) and no digest —
  pinning the published app image by digest is an operator/release step.
- Single replica by default (`replicaCount: 1`, autoscaling disabled).
  The two scaling prerequisites are now known from the code: sessions and
  cache live in PostgreSQL (`SESSION_DRIVER=database`,
  `CACHE_STORE=database`), so they are shared across replicas; archive
  sweeps are idempotent in effect but not atomic (concurrent runs can both
  set `archived_at`, last write wins). Compose additionally assumes a
  single app replica because it runs `migrate --force` on every start
  with no coordination.
- TLS terminates at reverse proxy/ingress; the app itself serves HTTP
  inside the trusted boundary. Neither target ships TLS: Compose binds
  loopback by default with no proxy, and the chart's Ingress is disabled
  by default with no TLS values. The session cookie gets `Secure` only
  when `APP_URL` starts with `https://` (`SESSION_SECURE_COOKIE` unset in
  shipped config), so setting the public `https://` `APP_URL` is a
  required operator step behind TLS. The app emits **no HSTS header**;
  HSTS must be added by the proxy/ingress.

## Consequences

- **Positive:** covers homelab/single-VPS through Kubernetes with one artifact;
  no vendor lock-in; Compose doubles as the local dev/test environment,
  shrinking dev/prod drift.
- **Negative:** two deployment definitions to keep in sync (env vars, ports,
  probes) — mitigated by the deployment.md diff checklist; Helm chart is
  ongoing maintenance (values, templates, k8s API changes); in-chart Postgres
  vs external DB is a support matrix of two. The default is in-chart
  (`postgresql.enabled: true`, single-instance StatefulSet, no HA/backups);
  external is `postgresql.enabled=false` with `DATABASE_URL` from the
  pre-created Secret.
- **UNVERIFIED** (cannot be checked from the tree; verified so far only by
  `helm lint`/`helm template` rendering, README verification record): the
  Docker image build (verify: `docker compose build`), Compose startup
  end-to-end (verify: `docker compose up` + login/board smoke), and a live
  Kubernetes install (verify: `helm install` on a real cluster, migration
  Job completes, probes pass, login/board/archive exercised).

## Alternatives considered

- **Compose only:** simpler, but abandons the Kubernetes use case.
- **Helm only:** forces a cluster for a single-user app; disproportionate.
- **PaaS-specific manifests (vendor app platforms):** rejected — lock-in
  contradicts the portability requirement.
- **Bare binary + systemd:** genuinely viable for a single binary and worth
  documenting if demanded, but Postgres provisioning/backup then varies per
  host; containers standardize it. Not shipped initially.

## Revisit when

One target goes unused for a sustained period (delete it rather than let it
rot), or a third target (e.g. systemd unit) earns its maintenance cost.

## Amendment — 2026-12-15 security fix pass

Supersedes the HSTS and DB-role statements above where they conflict:
the app now emits HSTS when `APP_URL` is https (or trusted-proxy
`X-Forwarded-Proto` reports https); database access is least-privilege
in both shapes (app = DML role, migrations = DDL role, bootstrap
superuser only for db-init); per-workload secret injection means only
the one-off seed service/Job receives `ADMIN_PASSWORD`; production boot
refuses placeholder/weak secrets. Details: knowledge/security.md,
knowledge/deployment.md.

## Amendment — 2026-12-24 review

- The runtime base is Alpine with a statically linked binary. Debian slim had 309
  medium+ findings, which the CI policy rejects.
- Compose migrates in a one-off service, not in the app's entrypoint, and has a
  daily `backup` service. The dumps stay on the same host; the off-site copy is
  still to be decided.
- The archive sweep is one conditional `UPDATE`, so concurrent runs are safe.
- Both targets have been run for real (knowledge/README.md, 2026-12-24).
