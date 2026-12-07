# AGENTS.md

Entry point for every agent (and human) working on **Catraca**, a ticketing MVP for small events: storefront, participant purchases, organizer area (events, check-in, dashboard) and a partner API. Read this file first. `README.md` is the Portuguese human-facing version of the same commands.

## Commands

Run from the repository root. Host prerequisites: Docker (Compose v2), Git, Bash, Node.js LTS. Nothing else is needed: no `npm install`, no `.env`, no secret.

| Action | Command | What it does |
|---|---|---|
| Start | `./scripts/up.sh` | Builds the images, starts `db`, `api` and `web`, waits until all are healthy (migrations applied, seed loaded) and prints `Catraca is up` with the addresses. Port: `CATRACA_PORT` (default `3000`). |
| Stop | `./scripts/down.sh` | Removes every container and the network created by start and gates. Keeps the database volume; `./scripts/down.sh --volumes` also wipes it. |
| Gates | `./scripts/gates.sh` | Runs every quality gate in a container against the working tree, with a throwaway Postgres: shellcheck, rustfmt, clippy, architecture, backend-tests, frontend-lint, frontend-typecheck, frontend-tests. Exits non-zero and names every failed stage. |

Other useful commands:
- Re-run the seed against a running stack: `docker compose exec api catraca-api seed`
- Inspect the database: `docker compose exec db psql -U catraca -d catraca`
- Frontend dev server (optional, hot reload against the running stack): `cd frontend && npm install && npm run dev`

Optional settings of the start command: `CATRACA_PORT`, `CATRACA_SESSION_TTL_SECONDS` (session lifetime without use, default `604800`).

Addresses after start: `$WEB` = `$API` = `http://localhost:3000`. nginx is the only published port; it serves the SPA and proxies `/api/*` and `/health` to the backend.

## Stack and layout

- **Backend:** Rust (edition 2024, toolchain pinned in `backend/rust-toolchain.toml`), axum 0.8, tokio, sqlx 0.8 with runtime-checked queries (no `query!` macros, no `.sqlx/` cache), PostgreSQL 16.
- **Frontend:** React 19 + Vite + TypeScript (strict), React Router, Vitest + Testing Library, ESLint. Built into static files served by nginx.
- **Environment:** Docker Compose project `catraca` (`compose.yaml`); services `db`, `api`, `web`; profile `gates` adds `test-db` and `gates`. Timezone `America/Sao_Paulo` everywhere.

```
backend/                     Cargo workspace (clean architecture, one crate per layer)
  crates/domain/             entities, value objects, ports (traits), AppError — no I/O
  crates/usecase/            one use case per file — orchestration only
  crates/infra/              http/ (router, error mapper, middleware, handlers), queries/, repository/, gateway/, persistence/ (seed runner)
  crates/app/                main.rs (composition root, `serve` / `seed`) + config.rs (only env reader)
  migrations/                forward-only SQL migrations, embedded in the binary
  seeds/                     idempotent SQL seed files, run on every start
frontend/src/
  App.tsx                    route table — the single place where pages are registered
  layout/AppLayout.tsx       header ("Catraca" link + account links from AuthNav) and <Outlet/>
  layout/FormField.tsx       labelled input with its validation message
  auth/                      AuthContext (useAuth), RequireRole, redirect rules, error code → message table
  events/                    event form, cancel dialog, status labels, event code → message table
  pages/                     one component per page
  api/client.ts              shared fetch client; throws ApiError { status, code, fields? }
  format/                    formatBRL, parseBRLInput, formatDateTime (pt-BR, America/Sao_Paulo)
docker/                      api / web / gates Dockerfiles, nginx.conf
scripts/                     up.sh, down.sh, gates.sh, gates-inner.sh, lib/common.sh
tools/                       check-architecture-rust.mjs (vendored architecture gate)
docs/                        PRD, project state file, one folder per feature
```

## Backend architecture rules (condensed from `ironclad:clean-arch`)

Dependency rule: `domain` ← `usecase` ← `infra` ← `app`. Cargo enforces it: a crate cannot import a layer it does not list.

1. Three layers plus the composition root; arrows point inward only.
2. The environment (and the command line) is read only in `crates/app/src/config.rs`.
3. Feature folders are mirrored across `domain/`, `usecase/`, `infra/{http,queries,repository}/`, flat inside.
4. `mod.rs` / `lib.rs` are facades: module declarations and named re-exports only.
5. `domain/src/shared/` is a closed whitelist: `id.rs`, `errors.rs`, `pagination.rs`, `unit_of_work.rs`, `event.rs`.
6. Entities are rich: private fields, `create` + `restore`, methods named after business operations, no setters.
7. Value objects validate themselves (`create`), have private fields and `from_trusted` for rehydration.
8. IDs are generated in the domain (`Id::<T>::generate()`), phantom-typed per aggregate.
9. `domain` and `usecase` never use I/O crates (`sqlx`, `axum`, `tokio`, `std::fs`, …).
10. One `pub struct <Action><Feature>UseCase` per file, public API `new` + `execute` only.
11. Dependencies are injected through constructors as `Arc<dyn Port>`; no globals.
12. Use cases never validate shape nor hold business invariants; they only orchestrate and check rules that need queried state.
13. CQRS-lite: `FeatureRepository` for writes (returns entities), `FeatureQueries` for reads (returns read models).
14. Repository contract: `find_by_id`, `save` (upsert), `delete`; missing row is `Ok(None)`.
15. Repositories return entities; row mapping lives in `<feature>_row.rs`.
16. One `pub async fn <action>_<feature>_handler` per file, `?` only; status codes exist only in `infra/src/http/error.rs`.
17. Entities and value objects are never serialized; use cases map them to Output DTOs.
18. Authentication in middleware, authorization in the use case.
19. Self-audit before declaring done: run the gates. Never `--no-verify`, never `#[allow(..)]` to silence a gate.

Every repository / queries implementation has an in-memory fake next to it (`in_memory_<feature>_*.rs`), used by use case tests. `anyhow` is allowed only in `app`.

**Gates** (all run by `./scripts/gates.sh`): `shellcheck`, `rustfmt` (`cargo fmt --check`), `clippy` (`-D warnings`), `architecture` (`node tools/check-architecture-rust.mjs --cwd=backend`), `backend-tests` (`cargo test --workspace` against `test-db`), `frontend-lint`, `frontend-typecheck`, `frontend-tests`.

## Product rules (R01–R13 summary)

Full text: `project-intent.txt` (founder brief) and `docs/prd.md`.

- **R01** — An event has name, start date/time, venue, capacity (integer ≥ 1) and price (reais, > 0); the start must be in the future when creating and editing.
- **R02** — Every event is born as a draft; only published, non-cancelled events appear on the storefront and the partner API and accept purchases.
- **R03** — Capacity can never drop below occupied seats; a price change applies only to purchases made after it.
- **R04** — Each event has its own management page URL where the organizer edits, publishes, cancels, checks in and sees the dashboard.
- **R05** — Occupied seats = pending + confirmed tickets; available seats = capacity − occupied (0 for a cancelled event).
- **R06** — Each purchase is one ticket (storefront or partner API), born pending, occupying a seat, answered without waiting for the gateway.
- **R07** — With no available seat the purchase is refused ("Ingressos esgotados" / `sold_out`); occupied seats never exceed capacity, even under concurrent purchases.
- **R08** — Gateway approval confirms the ticket; refusal declines it and frees the seat.
- **R09** — Each ticket has a unique code used at check-in; "Meus ingressos" shows event, status and code of each ticket the participant bought.
- **R10** — Check-in message is the first true of: "Ingresso inválido para este evento", "Evento cancelado", "Ingresso não confirmado", "Ingresso já utilizado", "Entrada liberada".
- **R11** — Cancelling a published event is irreversible; within 10 s confirmed tickets become refunded and pending become cancelled; late gateway answers change nothing.
- **R12** — The management page dashboard shows Confirmados, Pendentes, Check-ins, Vagas disponíveis, Receita (price paid of confirmed tickets) and Estornados, across both channels.
- **R13** — In the organizer area each organizer sees and operates only their own events (also by direct URL); participants and visitors have no access.

**Ticket status vocabulary** (API value → UI label):

| API value | UI label | When |
|---|---|---|
| `pending` | pendente | purchase created, waiting for the gateway |
| `confirmed` | confirmado | gateway approved |
| `declined` | recusado | gateway refused |
| `cancelled` | cancelado | was pending when the event was cancelled |
| `refunded` | estornado | was confirmed when the event was cancelled |

Check-in is not a status: it is the separate `checkedIn` flag.

## Project conventions

- **Migrations:** `backend/migrations/<YYYYMMDDHHMMSS>_<fNN>_<description>.sql` (e.g. `20261203120000_f01_foundation.sql`). Forward-only, embedded with `sqlx::migrate!` and applied by the `api` binary on every start. Never edit a committed migration; add a new one.
- **Seeds:** `backend/seeds/<NNN>_<fNN>_<description>.sql`, run on every start (and by `catraca-api seed`) in lexical order, each file in its own transaction, recorded in `seed_history`. Files must be idempotent (`ON CONFLICT … DO UPDATE/NOTHING`, upsert by natural key) and must respect domain invariants themselves. Number ranges per feature: `000–009` F01, `020–029` F02, `030–039` F03, … (`<F-number>0`–`<F-number>9`). Precomputed password hashes are allowed.
- **API error envelope:** every JSON error is `{"error":"<snake_case_code>"}` (validation failures add `fields`, see below). Status codes are chosen only in `backend/crates/infra/src/http/error.rs` (`HttpError`). Malformed JSON bodies through `ApiJson` → `422 {"error":"invalid_request"}`. Unknown routes → `404 {"error":"not_found"}`. Health: `GET /health` → `200 {"status":"ok"}` or `503 {"error":"unavailable"}`.
- **Validation errors:** invalid input fields are answered `422 {"error":"validation_failed","fields":{"<field>":"<code>"}}`, with every failing field at once. Value objects return the field codes in the feature error (`AccountError::field("email", "invalid_email")`), the use case collects them and raises `AppError::validation(..)`; only the error mapper serializes them. The frontend reads `ApiError.fields` and maps codes to pt-BR messages (`frontend/src/auth/messages.ts` for accounts). The API never returns UI text.
- **Protecting an API route:** take `CurrentUser(actor): CurrentUser` (`infra/src/http/middleware/auth.rs`) as a handler argument — anonymous requests get `401 {"error":"unauthorized"}` (use `MaybeUser` on routes open to visitors). Pass the `Actor` into the use case input; the use case calls `actor.require_organizer()` or `actor.require_participant()` (`403 {"error":"forbidden"}`) and then applies its own ownership rules. No role check in handlers or middleware. The `authenticate` layer is installed once, in `app/src/main.rs`; HTTP integration tests assemble the same app with `backend/crates/infra/tests/support/`.
- **Page guards:** every path `/organizer`, `/organizer/**` (organizers), `/my-tickets` and `/my-tickets/**` (participants) is already guarded on full page loads by nginx (`docker/nginx.conf`, `auth_request` → `GET /api/auth/access/{organizer|participant}`: visitor → `302 /login?next=<path>`, wrong role → `403`). New pages under those paths need no nginx change (except below `/organizer/events/`, see the next item); register them as children of the matching `RequireRole` entry in `frontend/src/App.tsx`, which guards in-app navigation. Pages hold no data by themselves: it arrives through API routes that check the session again.
- **Per-event page guard:** below `/organizer/events/`, a full page load is one event's page: nginx asks `GET /api/organizer/events/{eventId}` and serves the SPA with `200` (owner), `404` (another organizer's, unknown or malformed id), `403` (participant) or `302` to login. Only the list and `/organizer/events/new` keep the generic guard. A new page there that is not exactly `/organizer/events/{eventId}` (a sub-page of an event, or another fixed path) answers `404` until `docker/nginx.conf` learns it (`$event_segment` map or its own exact `location`). Management page sections go inside `pages/EventManagementPage.tsx`: replace the contents of `data-section="checkin"` / `data-section="dashboard"`, keeping heading and attribute.
- **Writes under a transaction (Unit of Work):** a write use case owns the boundary (`domain/shared/unit_of_work.rs`): `begin` → locking read → entity method → `save` → `commit`; dropping an uncommitted transaction rolls it back. Repository write methods take `&mut dyn Transaction` and downcast it to their adapter's type (`PgTransaction::connection`, `InMemoryTransaction::check`). Every change to an existing event reads it with `EventRepository::find_by_id_for_update` (`SELECT … FOR UPDATE`). Anything that must be consistent with the event (purchases, capacity checks, the cancellation cascade) takes that same lock and joins that same transaction: `EditEventUseCase` and `CancelEventUseCase` mark where.
- **Public ids:** `PrefixedId<T: IdPrefix>` (`domain/shared/id.rs`) is a prefix plus 10 of `[a-z0-9]` (`evt_…` for events), generated in the domain and stored as `TEXT`. A malformed id in a path is answered like an unknown one.
- **Event errors:** `404 event_not_found` (also another organizer's event: ownership is checked in the use case, after the role), `409 event_cancelled`, `409 event_already_published`, `409 event_not_published`, plus `422 validation_failed` with the field codes mapped to pt-BR in `frontend/src/events/messages.ts`. Timestamps leave the API in RFC 3339 with `-03:00`; prices leave as `priceCents` and arrive as `price` in reais.
- **Error parameters:** `AppError::with_param("occupiedSeats", n)` carries named numeric values next to the code and fields; `infra/src/http/error.rs` flattens them into the JSON body (`{"error":"validation_failed","fields":{"capacity":"capacity_below_occupied"},"occupiedSeats":3}`). The frontend keeps them in `ApiError.params` and `eventMessageFor(code, params)` writes the number into the pt-BR message. Every other error body is unchanged.
- **Tickets (F04): purchase operation for F05 and F06.** `PurchaseTicketUseCase` is already in `HttpDeps.purchase_ticket` (`infra/src/http/router.rs`, wired in `app/src/main.rs`). Call `execute(PurchaseTicketInput { event_id, card_number, buyer })` with the raw strings from the request: `buyer` is `PurchaseBuyer::Storefront(actor)` (participant; the use case calls `actor.require_participant()`) or `PurchaseBuyer::Partner { buyer_email }` (F06; the partner key is authenticated by its own handler, never here). It answers `PurchaseTicketOutput { ticketId, code, status: "pending" }` without waiting for the gateway. The handler only maps it to `201`. Errors: `404 event_not_available` (unknown, malformed, draft or cancelled event), `409 sold_out`, `422 invalid_request` (card number not 16 digits, partner e-mail malformed), `403 forbidden`. Do not re-implement the seat check or the code generation in a handler.
- **Seat rule (R05, R07):** occupied seats = tickets with `status IN ('pending','confirmed')` of the event; available = `capacity - occupied`, and `0` for a cancelled event. `TicketRepository::occupied_seats` (inside a transaction) and `TicketQueries::occupied_seats` (reads) are the only counters; every single-event output carries `occupiedSeats` and `availableSeats`. Anything that changes seats (purchase, capacity edit, publish, cancel) first takes `EventRepository::find_by_id_for_update`, so the count and the write are one critical section.
- **Ticket model:** ids are `tkt_` + 10 of `[a-z0-9]`; the public code (`TicketCode`, unique index `tickets_code_key`) is generated in the domain, a collision is detected by the save (`TicketError::CodeTaken`, transaction stays usable) and the purchase use case draws a new code up to 5 times. The price is snapshotted in the ticket at purchase (R03). Status transitions are domain methods: `apply_payment(decision)` (only out of `pending`), `settle_for_cancelled_event()` (`confirmed` → `refunded`, `pending` → `cancelled`), `check_in(now)`. Check-in is the `checkedIn` flag plus `checked_in_at`, never a status.
- **Check-in marking for F07:** inside a Unit of Work, read the event with `find_by_id_for_update`, the ticket with `TicketRepository::find_by_code_for_update`, call `Ticket::check_in(now)` (`ticket_not_confirmed` is checked before `ticket_already_checked_in`; event and ownership checks stay in the F07 use case, in the order of R10), `save`, `commit`. The refund keeps the `checkedIn` mark.
- **Payment answers (R08, R11):** the simulated gateway (`infra/src/gateway/simulated_payment_gateway.rs`, the only mode) decides at purchase time and the answer is persisted in `payment_attempts` with its due time (card ending `0001` approves after 2–5 s, `0002` declines after 2–5 s, `0003` approves after 30–40 s, `0004` declines after 30–40 s, any other ending declines after 2–5 s). `infra/src/worker/payment_answer_worker.rs` runs `ApplyPaymentAnswersUseCase` every 500 ms (spawned in `app/src/main.rs` with the shutdown signal); it claims due attempts with `FOR UPDATE SKIP LOCKED`, one transaction each, and applies the answer only as a transition out of `pending`: a late answer after a cancellation is recorded `ignored` and changes nothing. Tests shorten the delays with `with_time_scale`, never with an env setting. The DB pool has 20 connections.
- **Ticket errors:** `404 event_not_available`, `409 sold_out`, `409 ticket_not_confirmed`, `409 ticket_already_checked_in`, `422 invalid_request`, `422 validation_failed` with `capacity_below_occupied` (plus `occupiedSeats`). `ticket_code_taken` is internal and never leaves the use case.
- **Storefront (F05): routes and the read port.** Four routes under `/api/storefront`: `GET /api/storefront/events` (public, `{"items":[{id, name, startsAt, venue, priceCents, availableSeats}]}`, only published events, soonest first), `GET /api/storefront/events/{eventId}` (public, `{"event":{…}}`; draft, cancelled, unknown or malformed id → `404 event_not_available`), `POST /api/storefront/events/{eventId}/tickets` (participant; body `{"cardNumber":"<16 digits>"}`; `CurrentUser` first, then `ApiJson`, then `HttpDeps.purchase_ticket` with `PurchaseBuyer::Storefront(actor)`; `201 {ticketId, code, status}`; errors are F04's: `401`, `403`, `422 invalid_request`, `404 event_not_available`, `409 sold_out`) and `GET /api/storefront/tickets` (participant; the caller's `channel = 'storefront'` tickets, newest first, `{items:[{id, code, status, createdAt, event:{id, name, startsAt, venue}}]}`; partner tickets never match, whatever the e-mail). Public routes take no extractor, so a stale cookie never breaks them. The reads are the read-only `storefront` feature: `domain::storefront::StorefrontQueries` (`list_published`, `find_published`, `list_tickets_of`) with `StorefrontEventView` (carries `OccupiedSeats`; the use case turns it into `availableSeats` with `OccupiedSeats::available`) and `StorefrontTicketView`; use cases `BrowseStorefrontEventsUseCase`, `GetStorefrontEventUseCase`, `GetMyTicketsUseCase` (named `browse_`/`get_` because the architecture gate wants `PageInput` in every `list_*` use case, and these answers are not paginated). Anything that needs "published events with seats" reads this port or its SQL; it does not add methods to `EventQueries` or `TicketQueries`.
- **Public event page guard (F05):** a full page load of `/events/{eventId}` is the public page of one event: nginx asks `GET /api/storefront/events/{eventId}` (`location = /_auth/public-event`, `$public_event_segment` map) and serves the SPA with `200` when the event is on sale, `404` for a draft, cancelled, unknown or malformed id (same document, no event data), `502` when the backend cannot answer. Any other path below `/events/` (`/events/{id}/extra`, `/events/`) is `404` until `docker/nginx.conf` learns it. Register new pages in `App.tsx` as usual.
- **Storefront frontend (F05):** `api/storefront.ts` (`listStorefrontEvents`, `getStorefrontEvent`, `purchaseTicket(eventId, cardNumber)`, `listMyTickets`, types `StorefrontEvent`, `MyTicket`, `TicketStatus`), `tickets/status.ts` (`ticketStatusLabel`: pendente, confirmado, recusado, cancelado, estornado), `tickets/messages.ts` (`purchaseMessageFor`, the card-length, sold-out, not-on-sale and purchase-received texts), `tickets/card.ts` (`normalizeCardNumber` strips whitespace, `isCardNumber` is 16 digits; the API stays strict), `storefront/EventCard.tsx`, `storefront/PurchaseForm.tsx`, pages `StorefrontPage`, `EventPage` (`/events/:eventId`, purchase area `data-section="purchase"`) and `MyTicketsPage`. The "Compra recebida" banner travels as navigation state (`{ banner: "purchased" }`) and is cleared on mount. `renderApp(path, state?)` in `test/app.tsx` takes the navigation state of the first entry.
- **Registering backend routes:** add the use case to `HttpDeps` and one `.merge(<feature>_routes(deps))` line in `backend/crates/infra/src/http/router.rs`; wire it in `crates/app/src/main.rs`.
- **Shared frontend modules (reuse, do not duplicate):** `frontend/src/api/client.ts` (`apiGet`/`apiPost`/`apiPut`/`apiPatch`/`apiDelete`, `ApiError { status, code, fields? }`, `credentials: "same-origin"`), `frontend/src/auth/AuthContext.tsx` (`useAuth()` → `{ loading, user, signUp, logIn, logOut, refresh }`; call `refresh()` when an API call answers `401`), `frontend/src/auth/RequireRole.tsx`, `frontend/src/layout/FormField.tsx`, `frontend/src/test/app.tsx` (`stubBackend`, `renderApp` for page tests), `frontend/src/format/money.ts` (`formatBRL(cents)` → `R$ 1.234,56`, `parseBRLInput("100,00")` → `10000`), `frontend/src/format/datetime.ts` (`formatDateTime(iso)` → `05/12/2026 21:00` in `America/Sao_Paulo`; `toDateTimeLocalValue` / `fromDateTimeLocalValue` for `datetime-local` inputs), `formatPriceInput(cents)` → `100,00` (in `money.ts`), `frontend/src/api/events.ts` (organizer event calls) and `frontend/src/events/status.ts` (`statusLabel`). Pages are registered only in the route table of `frontend/src/App.tsx` (keep `*` last); account links live in `frontend/src/layout/AuthNav.tsx`.
- **Tests:** Rust unit tests co-located (`#[cfg(test)] mod tests` last in the file); integration tests in `backend/crates/<crate>/tests/*.rs` with `#[sqlx::test(migrations = "../../migrations")]`; frontend tests co-located as `*.test.ts(x)` with setup in `frontend/src/test/setup.ts`. No mocking library in Rust: use the in-memory fakes in `infra`. Test-only configuration lives on the `gates` service in `compose.yaml` (no `.env.test`).
- **Configuration:** every runtime setting is inline or has a default in `compose.yaml`; no `.env` file is read or committed. The payment gateway is the built-in simulator (default and only mode).
- **Branches:** one feature per branch (`feat/F<NN>-<slug>`), merged into `main` by PR. The parallel wave runs in separate branches/worktrees at the same time.
- **Evaluation:** whoever implements a feature does not evaluate it. Each evaluation writes a new `docs/F<NN>-<slug>/eval-report-<timestamp>.md`; a committed report is never edited — a failed item goes back to fixing and produces a new report. `docs/prd_progress.json` must match reality.

## Artifact map

| Artifact | Location |
|---|---|
| Founder brief | `project-intent.txt` |
| PRD (features, Consumes/Provides, dependency graph, waves, acceptance criteria, out of scope) | `docs/prd.md` |
| Project state file (status and latest evaluation report per feature) | `docs/prd_progress.json` |
| Per-feature folder | `docs/F<NN>-<name>/` holding `spec.md`, `plan.md`, `contract.md` and the evaluation reports `eval-report-<timestamp>.md` (e.g. `docs/F01-foundation-and-harness/`) |
| Human entry point (pt-BR): how to run, addresses, credentials, decisions, delivery rules | `README.md` |
| Agent entry point | `AGENTS.md` (this file); `CLAUDE.md` points here |
| Environment | `compose.yaml`, `docker/`, `scripts/` |
