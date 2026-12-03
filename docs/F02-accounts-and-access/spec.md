# Spec: Accounts and Access

## 1. Technical Overview

**What.** Add accounts, sessions and access control to Catraca:
- a `users` table with two roles, `participant` and `organizer`, and passwords stored only as argon2id hashes;
- server-side sessions in a `sessions` table, carried by the HttpOnly cookie `catraca_session`, with a sliding expiry of 7 days of inactivity;
- the JSON endpoints for sign-up, login, logout, the current user and an access check, under `/api/auth/*`;
- an authentication middleware and a `CurrentUser` extractor that every later feature uses to protect its API routes, plus a domain `Actor` that use cases receive to decide authorization;
- page guards for `/organizer/**` (organizers only) and `/my-tickets` (participants only), enforced by nginx on full page loads (`auth_request`) and by a React route guard on in-app navigation;
- the frontend pages `/login`, `/signup`, the 403 page, the auth-aware header, and placeholder pages for `/organizer/events` and `/my-tickets`;
- the idempotent seed `020_f02_accounts.sql` with organizer A, organizer B and the participant;
- the README credentials section.

**Why.** Every later feature needs to know who the caller is and what they may do:
- F03 makes the logged-in organizer the owner of each event, and checks ownership on every read and write.
- F05 makes the logged-in participant the buyer of each storefront ticket.

The guard on full page loads matters because the evaluator opens organizer URLs directly, as a visitor and as a participant, and expects no event data in the response.

**Scope.**

**Included:**
- Roles, sign-up (participants only), login and logout for both roles.
- Session creation, lookup, sliding expiry and server-side invalidation.
- Authentication middleware, `CurrentUser` extractor and `Actor` value object (used by F03 and F05).
- The access check endpoint and the nginx page guards for `/organizer/**` and `/my-tickets`.
- Frontend: auth context, header links per role, login and sign-up pages, 403 page, route guard, safe redirect-back (`?next=`).
- Placeholder pages `/organizer/events` ("Meus eventos") and `/my-tickets` ("Meus ingressos"), so the guards and header links can be exercised before F03 and F05 replace their content (Preparation Pattern).
- Shared validation error envelope: `422 {"error":"validation_failed","fields":{...}}`, added to F01's error mapper.
- Seed accounts and the README `Credenciais` section.

**Input contracts (Consumes):**
- F01 seed pipeline: `backend/seeds/020_f02_accounts.sql` runs on every start and on `catraca-api seed`.
- F01 conventions: migrations, error envelope, `ApiJson`, `HttpDeps`, route table, `AppLayout` auth slot, `client.ts`.

**Output contracts (Provides):**
- Organizer accounts (`id`, `name`, `email`, role `organizer`): seeded organizers A and B, used by F03 as event owners.
- Participant accounts (`id`, `name`, `email`, role `participant`): the seeded participant and every sign-up, used by F05 as buyers.
- `CurrentUser` extractor (`infra/http/middleware/auth.rs`): a handler that takes it answers `401 {"error":"unauthorized"}` to anonymous requests.
- `Actor` value object (`domain/account/actor_vo.rs`) with `require_organizer()` and `require_participant()`, which return `Forbidden` (`403 {"error":"forbidden"}`). Ownership rules stay in F03's use cases.
- Page guard: any path under `/organizer/` and `/my-tickets` is guarded without further configuration, including the pages F03 and F05 add.
- Frontend `useAuth()` hook and `RequireRole` route wrapper, used by F03 and F05 when they register their pages.

**Deferred / not in F02:** the organizer events list and management pages (F03), the "Meus ingressos" content and purchases (F05), password reset, e-mail verification, profile editing (PRD §7).

**PRD traceability.**

| PRD block (F02) | Spec destination |
|---|---|
| Consumes (F01 seed pipeline) | §1 Input contracts, §4 seed file, §6 seed example |
| Provides (organizer and participant accounts) | §1 Output contracts, §5 user shape, §6 `users` |
| Capabilities (roles, sign-up fields, hashing, session, guards, seed) | §3 decisions, §4, §5, §6 |
| Experience (header, `/signup`, `/login`, redirect-back, logout) | §3 D6–D8, §4 frontend |
| Error Handling (duplicate e-mail, field messages, generic login error, expired session, participant 403) | §5 error codes, §4 frontend message map |

## 2. Architecture Impact

**Request flows.**

```mermaid
graph TD
    B["Browser or curl"] -->|":3000"| N["web: nginx"]
    N -->|"/organizer/** and /my-tickets"| AR["auth_request subrequest"]
    AR -->|"GET /api/auth/access/{area}"| API["api: axum"]
    AR -->|"204"| SPA["index.html (SPA)"]
    AR -->|"401"| L["302 /login?next=path"]
    AR -->|"403"| F["index.html with status 403"]
    N -->|"/api/*"| API
    API --> MW["middleware: authenticate (cookie to Actor)"]
    MW --> H["account handlers"]
    H --> UC["account use cases"]
    UC --> UR["UserRepository"]
    UC --> SR["SessionRepository"]
    UC --> PH["PasswordHasherGateway (argon2id)"]
    UC --> TG["SessionTokenGateway"]
    UC --> CK["ClockGateway"]
    UR --> D[("db: users")]
    SR --> D2[("db: sessions")]
```

**Affected components.**
- Backend: new `account` feature across `domain`, `usecase`, `infra/{http,repository,gateway}`; new `infra/http/middleware/auth.rs`; `infra/http/router.rs` (one `.merge`), `infra/http/error.rs` (fields in the envelope), `domain/shared/errors.rs` (validation constructor); `app/main.rs` and `app/config.rs` (wiring, `SESSION_TTL_SECONDS`).
- Database: one migration (`users`, `sessions`), one seed file.
- Proxy: `docker/nginx.conf` gains the guarded locations and the internal auth subrequest.
- Frontend: auth module, five new pages, header links, route table.
- Docs: README `Credenciais`.

**Page guard sequence (full page load of `/organizer/events/evt_x` without a session).**
1. nginx matches `location ^~ /organizer/` and sends the internal subrequest `GET /api/auth/access/organizer` to `api`, forwarding the `Cookie` header.
2. The middleware finds no valid session, so the use case answers `401`.
3. nginx answers `302 Location: /login?next=/organizer/events/evt_x`.
4. With a participant session the use case answers `403`: nginx serves `index.html` with status `403`. The SPA renders "Acesso restrito a organizadores". The body never holds event data, because event data only arrives through `/api/organizer/*` calls, which are themselves guarded.
5. With an organizer session the use case answers `204`: nginx serves `index.html` with `200`.

## 3. Technical Decisions

| # | Decision | Chosen Approach | Alternative Considered | Trade-off |
|---|---|---|---|---|
| D1 | Page guard enforcement | Three layers: nginx `auth_request` on `^~ /organizer/`, `= /organizer`, `= /my-tickets` and `^~ /my-tickets/` (real `302`/`403` on full page loads); React `RequireRole` (in-app navigation); `CurrentUser` + `Actor` checks on every protected API route. | Client-side guard only | More nginx config, and one extra backend call per guarded page load. In return, `curl` and the browser see the same status codes, and a guard bypass needs all three layers to fail. |
| D2 | Session storage | Opaque token: 32 random bytes, base64url-encoded, sent in the cookie. The `sessions` table stores only the SHA-256 hex of the token, the user id, `created_at` and `last_seen_at`. | Signed JWT cookie | One indexed lookup per authenticated request. In return, logout invalidates the session server-side (PRD), and a leaked database copy does not hold usable tokens. |
| D3 | Expiry | Sliding: a session is valid while `last_seen_at + SESSION_TTL_SECONDS > now` (default 604800 = 7 days). The middleware refreshes `last_seen_at` when it is older than the touch threshold, min(60 s, TTL / 2), so short test TTLs still slide. Login and sign-up send the cookie with `Max-Age` = TTL, and every touch re-sends it with a fresh `Max-Age`, so the browser keeps the cookie exactly as long as the server keeps the session. Expired rows are deleted when found, and every login deletes all expired rows. | Fixed expiry from login | A write at most once per minute per session. Matches "7 days of inactivity" exactly. |
| D4 | Cookie | `catraca_session=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800`. No `Secure`, because the product runs on plain `http://localhost`. Logout sends the same cookie with `Max-Age=0`. | `SameSite=Strict` | Lax keeps the session when a user follows an external link into the site. Together with JSON-only mutation endpoints (no form posts), it blocks cross-site request forgery for this scope. |
| D5 | Password hashing | argon2id (`argon2` crate, OWASP parameters m=19456 KiB, t=2, p=1), stored as a PHC string. Login with an unknown e-mail still runs one verify against a fixed dummy hash, so response time does not reveal whether the e-mail exists. | bcrypt cost 12 | A new dependency. argon2id is OWASP's first choice and resists GPU attacks better. |
| D6 | Validation errors | `422 {"error":"validation_failed","fields":{"<field>":"<code>"}}`. All failing fields are reported at once. `AppError` gains an optional field map; `HttpError` serializes `fields` only when the map is non-empty, so every existing error keeps the F01 shape. The frontend maps codes to the exact pt-BR messages. | Messages in the API | The frontend owns a code→message table. The API stays language-neutral, and F03's event form reuses the same envelope. |
| D7 | Unknown or expired cookie | Treated as anonymous: the middleware passes the request on without an actor. The response to a `/api/auth/*` call clears the stale cookie. Only routes that take `CurrentUser` answer `401`. | Reject every request with an unknown token (clean-arch template default) | Diverges from the template on purpose: a stale cookie must not break public pages such as the storefront (F05). |
| D8 | Role rules for the two areas | `/organizer/**` and `/api/organizer/*`: organizers only. Visitor → redirect to `/login` (pages) or `401` (API); participant → `403`. `/my-tickets` and participant-only APIs: participants only. Visitor → redirect to `/login` or `401`; organizer → `403` "Acesso restrito a participantes". | Let organizers into `/my-tickets` | Symmetric rules; an organizer never becomes a buyer, so F05 always has a participant buyer. |
| D9 | Redirect-back | nginx redirects to `/login?next=$uri`, which keeps the path and drops the query string. The SPA guard does the same with the current path. After login, `next` is used only when it starts with a single `/` (not `//`), is not `/login` or `/signup`, and the role may open it (`/organizer…` organizers only, `/my-tickets…` participants only). Otherwise the user goes to their home: `/` for participants, `/organizer/events` for organizers. | Store the target in session storage | `next` is visible in the URL, which helps debugging; validation prevents open redirects. |
| D10 | Use case authorization | Handlers pass `CurrentUser` into the use case input as an `Actor { user_id, role }`. Use cases call `actor.require_organizer()` / `require_participant()`. F02's own access check is the use case `CheckAccessAccountUseCase`. | Role checks in middleware per path | Follows clean-arch rule 18 (authentication in middleware, authorization in the use case). F03 adds its ownership rule in the same place. |
| D11 | Seed | `backend/seeds/020_f02_accounts.sql` upserts the three accounts by e-mail (`ON CONFLICT (email) DO UPDATE SET name, role, password_hash`), with fixed ids on first insert and one precomputed argon2id hash per account, each with its own salt. A re-run resets name, role and password to the documented values, and never changes the id. | Rust seed calling the sign-up use case | Precomputed hashes are allowed by the F01 seed convention. Fixed ids keep the seed deterministic for F03 seeds or tests that need an owner. |

**Assumptions (decisions the PRD did not fix, taken in the F02 interview):**
- A1. Seeded display names: "Organizador A", "Organizador B", "Participante". Fixed ids: organizer A `0f020000-0000-4000-8000-00000000000a`, organizer B `0f020000-0000-4000-8000-00000000000b`, participant `0f020000-0000-4000-8000-00000000000c`.
- A2. Field rules and codes beyond the PRD's three messages:
  - the name is trimmed: under 2 characters → `name_required` ("Informe seu nome"); over 100 → `name_too_long` ("O nome pode ter no máximo 100 caracteres");
  - the e-mail is trimmed and lowercased; it must match `^[^@\s]+@[^@\s]+\.[^@\s]+$` and be at most 254 characters, otherwise `invalid_email` ("E-mail inválido");
  - the password is not trimmed and is counted in Unicode characters: under 8 → `password_too_short` ("A senha precisa ter pelo menos 8 caracteres"); over 72 → `password_too_long` ("A senha pode ter no máximo 72 caracteres").
- A3. Login does not validate e-mail format: any failed match is `401 {"error":"invalid_credentials"}` ("E-mail ou senha inválidos"). The login e-mail is trimmed and lowercased before lookup, so login is case-insensitive.
- A4. A logged-in user who opens `/login` or `/signup` is sent to their home (`/` or `/organizer/events`).
- A5. `SESSION_TTL_SECONDS` is read in `config.rs` (default 604800). `compose.yaml` sets it from `${CATRACA_SESSION_TTL_SECONDS:-604800}`, so a short TTL can be used to verify expiry without editing files. No `.env` is needed.
- A6. Placeholder pages (headings "Meus eventos" and "Meus ingressos", each with a one-line empty state) are part of F02. F03 and F05 replace their content and keep the paths and the `RequireRole` wrapper.
- A7. User ids are plain UUIDs (`Id<User>`); unlike events and tickets, they never appear in public URLs, so they need no prefix.
- A8. Intended change to F01 behavior: F01's contract item `API-ROUTING-02` loads `/organizer/events/evt_qualquer` without a session and expects `200`. After F02, that request gets `302` to `/login` (PRD F02-AC05). Deep links outside the guarded paths keep F01's SPA fallback. F01's committed evaluation report stays valid for the commit it evaluated.
- A9. Test conventions are F01's (A4 of the F01 spec): co-located unit tests, `#[sqlx::test(migrations = "../../migrations")]` integration tests, in-memory fakes, frontend `*.test.tsx`. Use case tests use an in-memory fake password hasher, so they don't pay argon2's cost; one integration test uses the real hasher.

## 4. Component Overview

**Backend: domain (`backend/crates/domain/src/account/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `account/mod.rs` | New | Facade | Private modules, named re-exports |
| `account/user_entity.rs` | New | `User` entity | `create_participant(name, email, password_hash)` (sign-up never takes a role), `restore(..)`; getters `id`, `name`, `email`, `role`, `password_hash`, `created_at` |
| `account/session_entity.rs` | New | `Session` entity | `create(token_hash, user_id, now)`, `restore(..)`; `is_expired(now, ttl)`, `needs_touch(now, ttl)` (older than min(60 s, TTL / 2)), `touch(now)` |
| `account/role_vo.rs` | New | `Role` | `Participant`, `Organizer`; `create(&str)` for rehydration, `as_str()` |
| `account/user_name_vo.rs` | New | `UserName` | Trims; 2–100 characters; error code `name_required` / `name_too_long` |
| `account/email_vo.rs` | New | `Email` | Trims and lowercases; format and ≤ 254 characters; `invalid_email` |
| `account/password_vo.rs` | New | `Password` (plain) | 8–72 characters; `password_too_short` / `password_too_long`; no `Debug` output of the value |
| `account/password_hash_vo.rs` | New | `PasswordHash` | Wraps the PHC string; `from_trusted` for rehydration |
| `account/session_token_vo.rs` | New | `SessionToken`, `SessionTokenHash` | Opaque plain token (never logged) and its hash |
| `account/actor_vo.rs` | New | `Actor { user_id, role }` | `require_organizer()`, `require_participant()` → `AppError` `Forbidden`/`forbidden`; consumed by F03/F05 use cases |
| `account/user_repository.rs` | New | Port | `find_by_id`, `find_by_email`, `save`; `Send + Sync` |
| `account/session_repository.rs` | New | Port | `find_by_id(token_hash)`, `save`, `delete`, `delete_expired(before)` |
| `account/password_hasher_gateway.rs` | New | Port | `hash(&Password) -> PasswordHash`, `verify(&Password, &PasswordHash) -> bool`, `verify_dummy(&Password)` |
| `account/session_token_gateway.rs` | New | Port | `issue() -> (SessionToken, SessionTokenHash)`, `hash(&SessionToken) -> SessionTokenHash` |
| `account/clock_gateway.rs` | New | Port | `now() -> DateTime<Utc>` (F04 may move it to its own folder) |
| `account/errors.rs` | New | `AccountError` | `Validation(fields)`, `EmailTaken`, `InvalidCredentials`, `Unauthorized`, `Forbidden`; `From<AccountError> for AppError` (codes `validation_failed`, `email_taken`, `invalid_credentials`, `unauthorized`, `forbidden`) |
| `domain/src/shared/errors.rs` | Modified | Validation envelope | `AppError::validation(fields: Vec<(&'static str, &'static str)>)` and `fields()` getter; `unauthorized()` / `forbidden()` constructors |
| `domain/src/lib.rs` | Modified | Facade | `pub mod account;` |
| `domain/Cargo.toml` | Modified | Deps | `chrono` (timestamps in entities) |

**Backend: use cases (`backend/crates/usecase/src/account/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `sign_up_account.rs` | New | `SignUpAccountUseCase` | Build VOs (collect every field error), reject a taken e-mail (`Conflict` `email_taken`, also on a unique-violation race), hash, `User::create_participant`, save, open session → `{ user: UserOutput, session_token }` |
| `log_in_account.rs` | New | `LogInAccountUseCase` | Delete expired sessions; find by lowercased e-mail; verify (dummy verify when absent); `Unauthorized` `invalid_credentials`; open session → `{ user, session_token }` |
| `log_out_account.rs` | New | `LogOutAccountUseCase` | Delete the session for the token hash; succeeds when none exists |
| `authenticate_account.rs` | New | `AuthenticateAccountUseCase` | Token → `Option<Actor>`; deletes the session when expired; touches when older than min(60 s, TTL / 2); returns `None` for unknown, expired or orphan sessions |
| `get_current_account.rs` | New | `GetCurrentAccountUseCase` | `Actor` → `UserOutput { id, name, email, role }` |
| `check_access_account.rs` | New | `CheckAccessAccountUseCase` | Input `{ actor: Option<Actor>, area: Organizer \| Participant }` → `Ok(())`, `Unauthorized`, or `Forbidden` |
| `account/mod.rs`, `usecase/src/lib.rs` | New/Modified | Facades | Re-exports |

**Backend: infra**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `infra/src/repository/account/{mod.rs, user_row.rs, pg_user_repository.rs, in_memory_user_repository.rs}` | New | Users | Row ↔ entity mapping; `save` upserts by id; `find_by_email` by lowercased e-mail; unique violation on `users_email_key` → `AccountError::EmailTaken` |
| `infra/src/repository/account/{session_row.rs, pg_session_repository.rs, in_memory_session_repository.rs}` | New | Sessions | Lookup by token hash; `save` upsert; `delete`; `delete_expired` |
| `infra/src/gateway/{mod.rs, argon2_password_hasher_gateway.rs, in_memory_password_hasher_gateway.rs}` | New | Hashing | argon2id with D5 parameters, run on `spawn_blocking`; fake: reversible marker hash for fast tests |
| `infra/src/gateway/{random_session_token_gateway.rs, in_memory_session_token_gateway.rs}` | New | Tokens | `rand`/`getrandom` 32 bytes, base64url, SHA-256 hex; fake: sequential tokens |
| `infra/src/gateway/{system_clock_gateway.rs, fixed_clock_gateway.rs}` | New | Clock | `Utc::now()`; settable fake |
| `infra/src/http/middleware/{mod.rs, auth.rs}` | New | Authentication | `authenticate` layer: reads `catraca_session`, calls `AuthenticateAccountUseCase`, puts `Option<Actor>` in request extensions; re-sends the `catraca_session` cookie with a fresh `Max-Age` when the session was touched; `CurrentUser` extractor (401 when absent); `MaybeUser` extractor |
| `infra/src/http/account/{mod.rs, account_routes.rs, session_cookie.rs}` | New | Routes and cookie | Routes under `/api/auth`; cookie builder and clearer (D4) |
| `infra/src/http/account/{sign_up_account_handler.rs, log_in_account_handler.rs, log_out_account_handler.rs, get_current_account_handler.rs, check_access_account_handler.rs}` | New | Handlers | One `pub async fn` each; `ApiJson` bodies; set or clear the cookie |
| `infra/src/http/error.rs` | Modified | Envelope | Serialize `fields` when present; `validation_failed` → 422 |
| `infra/src/http/router.rs` | Modified | Wiring | Account use cases in `HttpDeps`; `.merge(account_routes(deps))` |
| `infra/Cargo.toml`, `backend/Cargo.toml` | Modified | Deps | `argon2`, `rand` (or `getrandom`), `base64`, `chrono` (with sqlx `chrono` feature), `axum-extra` (`cookie` feature) or manual cookie parsing |
| `app/src/config.rs` | Modified | Config | `SESSION_TTL_SECONDS` (default 604800, must be > 0) |
| `app/src/main.rs` | Modified | Composition | Build repositories, gateways and use cases; install the `authenticate` layer |

**Database and seed**

| Migration File | Tables Affected | Operation | Notes |
|---|---|---|---|
| `backend/migrations/20261204120000_f02_accounts.sql` | `users`, `sessions` | CREATE | §6 |
| `backend/seeds/020_f02_accounts.sql` | `users` | UPSERT | Three accounts (D11, A1) |

**Proxy and environment**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `docker/nginx.conf` | Modified | Page guards | `location = /_auth/organizer` and `= /_auth/participant` (`internal`, `proxy_pass $backend/api/auth/access/<area>`, no request body, forwards `Cookie`); guarded locations `= /organizer`, `^~ /organizer/`, `= /my-tickets`, `^~ /my-tickets/` with `auth_request`, `error_page 401 = @to_login` (`return 302 /login?next=$uri`), `error_page 403 = @forbidden` (serve `/index.html` with status 403), else `try_files $uri /index.html`; `Cache-Control: no-store` on guarded responses |
| `compose.yaml` | Modified | Config | `api.environment.SESSION_TTL_SECONDS: ${CATRACA_SESSION_TTL_SECONDS:-604800}` |
| `README.md` | Modified | Docs | `Credenciais`: remove the "pendente" note; the three accounts and the shared password; note that every sign-up is a participant |
| `AGENTS.md` | Modified | Docs | Conventions: how to protect an API route (`CurrentUser` + `Actor`), the page guard rule for `/organizer/**` and `/my-tickets`, the validation envelope |

**Frontend (`frontend/src/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `api/auth.ts` | New | Typed calls | `getMe`, `signUp`, `logIn`, `logOut`; `User` type; reads `fields` from 422 bodies |
| `api/client.ts` | Modified | Field errors | `ApiError` gains optional `fields: Record<string,string>` parsed from the body |
| `auth/AuthContext.tsx` | New | Auth state | Loads `/api/auth/me` once (`loading` → `user \| null`); `signUp`, `logIn`, `logOut`, `refresh` |
| `auth/RequireRole.tsx` | New | Route guard | While loading: nothing; visitor → `<Navigate to="/login?next=<path>">`; wrong role → `ForbiddenPage` with the area's message; else `<Outlet/>` |
| `auth/redirect.ts` | New | Redirect rules | `safeNext(next, role)` and `homeFor(role)` (D9) |
| `auth/messages.ts` | New | Message map | Codes → pt-BR messages (A2, A3, `email_taken`) |
| `layout/AuthNav.tsx` | New | Header links | Visitor: "Entrar", "Criar conta"; participant: name, "Meus ingressos", "Sair"; organizer: name, "Meus eventos", "Sair" |
| `layout/AppLayout.tsx` | Modified | Shell | Render `AuthNav` in the auth slot |
| `pages/LoginPage.tsx` | New | `/login` | Heading "Entrar"; fields "E-mail", "Senha"; button "Entrar"; generic error; redirect per D9; link "Criar conta" |
| `pages/SignupPage.tsx` | New | `/signup` | Heading "Criar conta"; fields "Nome", "E-mail", "Senha"; button "Criar conta"; message under each field; keeps name and e-mail, clears the password on error; success → `/` |
| `pages/ForbiddenPage.tsx` | New | 403 | Heading "Acesso restrito a organizadores" or "Acesso restrito a participantes"; link "Voltar para a vitrine" |
| `pages/OrganizerEventsPage.tsx` | New | Placeholder | Heading "Meus eventos"; "Nenhum evento cadastrado" (F03 replaces the content) |
| `pages/MyTicketsPage.tsx` | New | Placeholder | Heading "Meus ingressos"; "Você ainda não tem ingressos" (F05 replaces the content) |
| `App.tsx` | Modified | Routes | `/login`, `/signup`; `RequireRole role="organizer"` wrapping `organizer/events`; `RequireRole role="participant"` wrapping `my-tickets`; `*` stays last |
| `main.tsx` | Modified | Provider | Wrap the router in `AuthProvider` |

## 5. API Contracts

All endpoints are reached through nginx at `$API` = `http://localhost:3000`. Bodies are JSON. User shape everywhere:

| Field | Type | Description |
|---|---|---|
| `user.id` | `string (uuid)` | User id |
| `user.name` | `string` | Display name |
| `user.email` | `string` | Lowercased e-mail |
| `user.role` | `"participant" \| "organizer"` | Role |

**Endpoint: Sign up**
- **Method:** POST
- **Path:** `/api/auth/signup`
- **Authentication:** none

| Field | Type | Required | Validation | Description |
|---|---|---|---|---|
| `name` | `string` | Yes | trimmed, 2–100 chars | Display name |
| `email` | `string` | Yes | trimmed, lowercased, format, ≤ 254 | Login e-mail, unique case-insensitively |
| `password` | `string` | Yes | 8–72 chars | Plain password, never stored |

Unknown fields (such as `role`) are ignored; the account is always a `participant`.

```json
{ "name": "Ana Souza", "email": "Ana@Example.com", "password": "segredo123" }
```

**Response (201)** with `Set-Cookie: catraca_session=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800`:

```json
{ "user": { "id": "4b1d…", "name": "Ana Souza", "email": "ana@example.com", "role": "participant" } }
```

**Endpoint: Log in**
- **Method:** POST
- **Path:** `/api/auth/login`
- **Authentication:** none

| Field | Type | Required | Validation | Description |
|---|---|---|---|---|
| `email` | `string` | Yes | none (trimmed, lowercased) | Login e-mail |
| `password` | `string` | Yes | none | Plain password |

**Response (200)** with the same `Set-Cookie`: `{ "user": { … } }`.

**Endpoint: Log out**
- **Method:** POST
- **Path:** `/api/auth/logout`
- **Authentication:** optional
- **Response (204)**, no body, `Set-Cookie: catraca_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0`. The session row is deleted. Without a session, also 204.

**Endpoint: Current user**
- **Method:** GET
- **Path:** `/api/auth/me`
- **Authentication:** `CurrentUser`
- **Response (200):** `{ "user": { … } }`. **401** `{"error":"unauthorized"}` without a valid session (stale cookie cleared).

**Endpoint: Access check (used by the nginx page guard)**
- **Method:** GET
- **Path:** `/api/auth/access/{area}`, `area` ∈ `organizer`, `participant`
- **Authentication:** optional
- **Responses:** `204` allowed; `401 {"error":"unauthorized"}` no valid session; `403 {"error":"forbidden"}` wrong role; `404 {"error":"not_found"}` unknown area.

**Error Codes:**

| Code | HTTP Status | Description |
|---|---|---|
| `validation_failed` | 422 | One or more sign-up fields are invalid; `fields` maps field → code (`name_required`, `name_too_long`, `invalid_email`, `password_too_short`, `password_too_long`) |
| `invalid_request` | 422 | Body is not JSON or misses a field (F01 `ApiJson`) |
| `email_taken` | 409 | The e-mail is already registered, in any letter case |
| `invalid_credentials` | 401 | Login e-mail or password does not match |
| `unauthorized` | 401 | Route requires a session and none is valid |
| `forbidden` | 403 | The actor's role may not use this route |

```json
{ "error": "validation_failed", "fields": { "email": "invalid_email", "password": "password_too_short" } }
```

**Page guard responses (nginx):**

| Path | Visitor / invalid or expired session | Participant | Organizer |
|---|---|---|---|
| `/organizer`, `/organizer/**` | `302 Location: /login?next=<path>` | `403`, `index.html` (SPA shows "Acesso restrito a organizadores") | `200`, `index.html` |
| `/my-tickets`, `/my-tickets/**` | `302 Location: /login?next=<path>` | `200`, `index.html` | `403`, `index.html` (SPA shows "Acesso restrito a participantes") |

## 6. Data Model

**Table: `users`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `id` | `uuid` | No | - | Primary key, generated in the domain |
| `name` | `text` | No | - | 2–100 characters |
| `email` | `text` | No | - | Lowercased e-mail |
| `role` | `text` | No | - | `participant` or `organizer` |
| `password_hash` | `text` | No | - | argon2id PHC string |
| `created_at` | `timestamptz` | No | `now()` | Creation time |

**Table: `sessions`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `token_hash` | `text` | No | - | SHA-256 hex of the cookie token (PK) |
| `user_id` | `uuid` | No | - | Owner of the session |
| `created_at` | `timestamptz` | No | `now()` | Login time |
| `last_seen_at` | `timestamptz` | No | `now()` | Last authenticated use (sliding expiry) |

**Indexes:**

| Index Name | Columns | Type | Purpose |
|---|---|---|---|
| `users_email_key` | `email` | unique btree | Case-insensitive uniqueness (values are lowercased) |
| `sessions_user_id_idx` | `user_id` | btree | Cascade and per-user cleanup |
| `sessions_last_seen_at_idx` | `last_seen_at` | btree | Expired-session cleanup |

**Constraints:**

| Constraint | Type | Definition | Purpose |
|---|---|---|---|
| `users_pkey` | PRIMARY KEY | `id` | Identity |
| `users_email_lowercase_check` | CHECK | `email = lower(email)` | Guarantees case-insensitive uniqueness even for seed rows |
| `users_role_check` | CHECK | `role IN ('participant','organizer')` | Closed role set |
| `users_name_length_check` | CHECK | `char_length(name) BETWEEN 2 AND 100` | Mirrors the VO |
| `sessions_pkey` | PRIMARY KEY | `token_hash` | One row per token |
| `sessions_user_id_fkey` | FOREIGN KEY | `user_id REFERENCES users(id) ON DELETE CASCADE` | No orphan sessions |

**Migration Example:**

```sql
CREATE TABLE users (
    id            UUID PRIMARY KEY,
    name          TEXT NOT NULL CONSTRAINT users_name_length_check CHECK (char_length(name) BETWEEN 2 AND 100),
    email         TEXT NOT NULL CONSTRAINT users_email_lowercase_check CHECK (email = lower(email)),
    role          TEXT NOT NULL CONSTRAINT users_role_check CHECK (role IN ('participant', 'organizer')),
    password_hash TEXT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX users_email_key ON users (email);

CREATE TABLE sessions (
    token_hash   TEXT PRIMARY KEY,
    user_id      UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_last_seen_at_idx ON sessions (last_seen_at);
```

**Seed example (`backend/seeds/020_f02_accounts.sql`, hashes abbreviated):**

```sql
INSERT INTO users (id, name, email, role, password_hash) VALUES
  ('0f020000-0000-4000-8000-00000000000a', 'Organizador A', 'organizador.a@catraca.dev', 'organizer',   '$argon2id$v=19$m=19456,t=2,p=1$…'),
  ('0f020000-0000-4000-8000-00000000000b', 'Organizador B', 'organizador.b@catraca.dev', 'organizer',   '$argon2id$v=19$m=19456,t=2,p=1$…'),
  ('0f020000-0000-4000-8000-00000000000c', 'Participante',  'participante@catraca.dev',  'participant', '$argon2id$v=19$m=19456,t=2,p=1$…')
ON CONFLICT (email) DO UPDATE
  SET name = EXCLUDED.name, role = EXCLUDED.role, password_hash = EXCLUDED.password_hash;
```

## 7. Testing Strategy

**Test File Structure:**

| Test File | Test Type | Target | Coverage Goal |
|---|---|---|---|
| `domain/src/account/{user_name_vo,email_vo,password_vo,actor_vo,session_entity}.rs` (`mod tests`) | Unit | VO rules, actor checks, expiry | every rule and boundary |
| `usecase/src/account/*.rs` (`mod tests`) | Unit (in-memory fakes, fixed clock) | the six use cases | every branch |
| `infra/src/http/error.rs` (`mod tests`) | Unit | envelope with `fields` | new codes |
| `infra/tests/account_http.rs` | Integration (router oneshot, in-memory fakes) | `/api/auth/*`, cookie attributes, middleware | every route and status |
| `infra/tests/pg_account_repository.rs` | Integration (`#[sqlx::test]`) | `PgUserRepository`, `PgSessionRepository` | CRUD, unique e-mail, cascade, `delete_expired` |
| `infra/tests/argon2_password_hasher.rs` | Integration | real argon2id gateway | hash format and verify |
| `infra/tests/seed_accounts.rs` | Integration (`#[sqlx::test]` + `SqlSeedRunner`) | `020_f02_accounts.sql` | idempotency, seeded passwords verify |
| `frontend/src/auth/redirect.test.ts` | Unit | `safeNext`, `homeFor` | every D9 rule |
| `frontend/src/auth/RequireRole.test.tsx` | Component | guard | visitor, wrong role, right role |
| `frontend/src/pages/{LoginPage,SignupPage}.test.tsx` | Component (stubbed fetch) | forms | success and every message |
| `frontend/src/layout/AuthNav.test.tsx` | Component | header links | three states |

**Backend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `user_name_trims_and_bounds_length` | `" Al "`, `"A"`, 101 chars | `"Al"` ok; `name_required`; `name_too_long` |
| `email_lowercases_and_validates` | `" Ana@X.com "`, `"ana"`, 255 chars | `"ana@x.com"`; `invalid_email` twice |
| `password_bounds_in_characters` | 7, 8, 72, 73 chars; 8 multi-byte chars | short, ok, ok, long; ok |
| `actor_require_organizer_rejects_participant` | participant actor | `Forbidden`, code `forbidden` |
| `session_expires_after_ttl_of_inactivity` | `last_seen_at` = now − TTL − 1 s | `is_expired` true; at now − TTL + 1 s false |
| `sign_up_creates_participant_and_session` | valid input | saved user role participant, hash ≠ password, session saved, token returned |
| `sign_up_reports_every_invalid_field` | empty name, bad e-mail, short password | `validation_failed` with three field codes; nothing saved |
| `sign_up_rejects_taken_email_in_any_case` | existing `ana@x.com`, input `ANA@x.com` | `email_taken`; user count unchanged |
| `log_in_accepts_case_insensitive_email` | stored `ana@x.com`, input `Ana@X.com` | session created |
| `log_in_wrong_password_is_invalid_credentials` | wrong password | `invalid_credentials`; no session |
| `log_in_unknown_email_runs_dummy_verify` | unknown e-mail | `invalid_credentials`; fake hasher recorded one dummy verify |
| `log_out_deletes_session_and_is_idempotent` | twice | session gone; second call ok |
| `authenticate_returns_none_for_unknown_or_expired_token` | unknown; expired | `None`; expired row deleted |
| `authenticate_touches_after_threshold` | TTL 7 days: 30 s and 90 s after last use; TTL 10 s: 6 s after | not touched; touched; touched |
| `check_access_matrix` | visitor/participant/organizer × two areas | `Unauthorized`, `Ok`, `Forbidden` per D8 |
| `signup_route_sets_session_cookie_attributes` | POST signup | 201; `HttpOnly`, `SameSite=Lax`, `Path=/`, `Max-Age=604800` |
| `signup_route_ignores_role_field` | body with `"role":"organizer"` | 201; `user.role == "participant"` |
| `me_route_requires_session` | no cookie; garbage cookie | 401 `unauthorized` twice |
| `logout_route_clears_cookie` | with session | 204; `Max-Age=0`; `/me` with old cookie → 401 |
| `access_route_unknown_area_is_404` | `/api/auth/access/admin` | 404 `not_found` |
| `pg_user_repository_enforces_unique_email` | two inserts | second → `EmailTaken` |
| `pg_session_repository_cascades_on_user_delete` | delete user | sessions gone |
| `argon2_hash_is_phc_argon2id_and_verifies` | hash then verify | starts with `$argon2id$v=19$m=19456,t=2,p=1$`; verify true; wrong false |
| `seed_accounts_twice_keeps_three_rows` | run seeds twice | 2 organizers, 1 participant; ids unchanged |
| `seeded_passwords_verify_catraca123` | real hasher | all three verify |

**Frontend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `safeNext rejects external and role-forbidden targets` | `//evil.com`, `https://x`, `/organizer/events` for participant, `/login` | each → home |
| `safeNext keeps allowed paths` | `/organizer/events/evt_1` for organizer | kept |
| `RequireRole redirects visitor to login with next` | visitor at `/my-tickets` | location `/login?next=%2Fmy-tickets` |
| `RequireRole shows forbidden page for wrong role` | participant at `/organizer/events` | "Acesso restrito a organizadores" |
| `SignupPage shows field messages and keeps values` | 422 with three codes | three messages; name and e-mail kept; password empty |
| `SignupPage shows email taken` | 409 | "E-mail já cadastrado" |
| `LoginPage shows generic error` | 401 | "E-mail ou senha inválidos" |
| `LoginPage sends organizer to next or home` | organizer, no next | navigates to `/organizer/events` |
| `AuthNav renders links per role` | visitor, participant, organizer | link sets per D8 header rules |

**End-to-end checks** are run against the live stack with `curl` (cookie jar) and a browser, as described in `contract.md`.
