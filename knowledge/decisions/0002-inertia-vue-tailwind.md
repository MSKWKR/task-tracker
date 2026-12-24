# ADR-0002: Inertia + Vue 3 + Tailwind CSS v4

- **Status:** Accepted (2026-12-15)

## Context

The UI is an authenticated, server-state-driven board (status columns,
drag-and-drop plus buttons, overdue highlighting, next-deadlines, archive).
Options ranged from server-rendered templates with sprinkles of JS, to a
decoupled SPA + JSON API, to Inertia's server-driven SPA model.

## Decision

- **Inertia** as the bridge: server routes render Vue page components with
  props; no bespoke public JSON API, no client-side copy of routing/auth
  truth. Mutations go through the same session/CSRF/validation stack as any
  server request.
- **Vue 3** single-file components for the frontend.
- **Tailwind CSS v4** for styling; assets built at image-build time and
  self-hosted (no CDN fonts/scripts — offline-capable, no third-party calls).
- User content rendered as text interpolation only; `v-html` on user data is
  banned (stored-XSS control, security.md). Drag-and-drop always has a button
  equivalent hitting the same endpoint.
- JS dependencies follow the same policy as Rust: exact pins/lockfile,
  audit gate, deliberate bumps, prune aggressively (security.md).

## Consequences

- **Positive:** one auth/session/CSRF model instead of two (no token API to
  secure); server remains source of truth for validation and owner scoping;
  SPA-like UX for drag-and-drop without API versioning burden; smaller attack
  surface than a public API.
- **Negative:** Inertia coupling ties frontend structure to the backend
  framework (compounds ADR-0001 beta risk if Inertia support lags); Vue +
  Tailwind build toolchain adds JS supply chain that must be audited/pinned;
  not suitable if a future native/mobile client needs an API — that would be
  a new ADR with its own threat model.

## Alternatives considered

- **Server-rendered templates + HTMX-style partials:** simpler supply chain,
  but drag-and-drop board UX is more awkward; rejected on UX grounds.
- **Decoupled SPA + JSON API:** most flexible, most surface (token auth, CORS,
  API versioning, duplicated validation); unjustified for single-user scope.
- **React instead of Vue:** viable; Vue chosen per owner preference and
  Inertia ecosystem fit. No security-relevant difference claimed.

## Revisit when

A non-browser client becomes a real requirement, Inertia support in the
framework stalls, or the JS dependency audit burden outweighs the UX benefit.
