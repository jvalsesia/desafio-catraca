# Implementation Plan: Accounts and Access

**Prerequisites:**
- F01 Foundation and Harness implemented: Compose stack, seed pipeline, error envelope, `HttpDeps`, route table, `AppLayout` auth slot, `./scripts/gates.sh`.
- New Rust dependencies: `argon2`, `rand` (or `getrandom`), `base64`, `chrono` (also the sqlx `chrono` feature), and `axum-extra` with the `cookie` feature if cookies are not parsed by hand.
- New environment setting: `SESSION_TTL_SECONDS` (default 604800), set in `compose.yaml` from `CATRACA_SESSION_TTL_SECONDS`.
- No new frontend dependency.

### Stage 1: Domain and persistence

**1. Shared validation error** - Extend the shared application error so it can carry a map of field codes, and teach the central HTTP error mapper to emit it as the `fields` member of the envelope while every existing error keeps its current shape. Add the `unauthorized` and `forbidden` constructors (spec §3 D6, §5).

**2. Account domain** - Create the `account` feature in the domain: the user and session entities, the role, name, e-mail, password, password-hash, session-token and actor value objects, the account error type, and the ports for users, sessions, password hashing, session tokens and the clock (spec §4 domain table, A2).

**3. Schema migration** - Add the migration that creates the users and sessions tables with their indexes and constraints (spec §6).

**4. Repositories and gateways** - Implement the Postgres and in-memory versions of the user and session repositories, the argon2id password hasher with its fast fake, the random session-token issuer with its fake, and the system and fixed clocks (spec §3 D2, D3, D5; §4 infra table).

**5. Seed accounts** - Add the idempotent seed file with organizer A, organizer B and the participant, using precomputed argon2id hashes and fixed ids (spec §3 D11, A1).

### Stage 2: Use cases and HTTP API

**6. Account use cases** - Implement sign-up, login, logout, session authentication, current user and access check as one use case each, including the dummy verify on unknown e-mails, the sliding touch and the expired-session cleanup (spec §3 D3, D5, D8, D10).

**7. Authentication middleware** - Add the middleware that turns the session cookie into an optional actor on every request, treats unknown or expired cookies as anonymous, and provides the `CurrentUser` and optional-user extractors (spec §3 D7).

**8. Auth routes and wiring** - Add the five `/api/auth/*` handlers and their routes, the session cookie builder and clearer, the TTL setting in configuration and Compose, and the wiring in the composition root and router (spec §5, §3 D4, A5).

### Stage 3: Page guards and frontend

**9. nginx page guards** - Guard `/organizer` and `/my-tickets` paths on full page loads with an internal access subrequest: redirect anonymous visitors to the login page with the original path, and serve the SPA with status 403 to the wrong role (spec §2 page guard sequence, §3 D1, D9).

**10. Auth state and API calls** - Add the typed auth calls, field errors on the shared API client, the auth context loaded at startup, the redirect rules and the code-to-message table (spec §4 frontend table, A2–A4).

**11. Header, pages and route guard** - Add the role-aware header links, the login, sign-up and 403 pages, the route guard for both areas, the placeholder "Meus eventos" and "Meus ingressos" pages, and register them in the route table (spec §4 frontend table, A6).

### Stage 4: Documentation

**12. README and AGENTS.md** - Fill the README credentials section with the three seeded accounts, and document in AGENTS.md how later features protect API routes and pages and how validation errors are shaped (spec §4 proxy and environment table).
