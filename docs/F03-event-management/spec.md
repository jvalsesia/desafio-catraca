# Spec: Event Management

## 1. Technical Overview

**What.** Add events and their organizer-side lifecycle to Catraca:
- an `events` table owned by organizers, with the public id format `evt_` + 10 lowercase alphanumerics, price in integer cents and the status `draft` / `published` / `cancelled`;
- a rich `Event` aggregate with self-validating value objects for name, start, venue, capacity and price, and transitions `publish` and `cancel` that enforce R01, R02 and R11;
- a **Unit of Work** (`domain/shared/unit_of_work.rs`) and a locking read (`SELECT … FOR UPDATE`), so that every edit, publish and cancel runs under a per-event row lock in one transaction. F04 joins the same transaction to check capacity against occupied seats and to run the cancellation cascade;
- the organizer JSON API under `/api/organizer/events` (list, read, create, edit, publish, cancel), with ownership enforced in every use case (another organizer's event is `404 event_not_found`);
- a per-event nginx page guard, so that a full page load of another organizer's management URL answers a real HTTP `404`;
- the frontend pages "Meus eventos" (`/organizer/events`), "Criar evento" (`/organizer/events/new`) and the management page (`/organizer/events/{eventId}`). The management page has the edit form, "Publicar", "Cancelar evento" with a confirmation dialog, and the empty "Check-in" and "Painel" areas, which F07 and F08 fill in later.

**Why.** Every later feature reads or extends the event:
- F04 needs the event record and its status, capacity and price. It also needs a transaction boundary on the event row: purchases, capacity edits and the cancellation cascade must all serialize on that row.
- F05 and F06 list only `published` events.
- F07 and F08 mount their sections on the management page.

Designing the lock and the Unit of Work now means F04 adds a repository to the same transaction instead of reworking F03's use cases.

**Scope.**

**Included:**
- Event fields, validation (R01) and the field-error envelope for create and edit.
- Lifecycle: draft on creation, `draft → published`, `published → cancelled` (irreversible); rejections for every other transition (R02, R11).
- Editing while `draft` or `published`, with the start re-validated as future at save time. Capacity increases and price changes are saved (R03, F03 side).
- Ownership on the list, the read, every mutation and the full page load (R13).
- Per-event serialization: every mutation locks the event row, so a double submit or a concurrent publish and cancel produces exactly one success.
- `PrefixedId<T>` in `domain/shared/id.rs` (reused by F04 for `tkt_`), `PageInput` / `PageOutput<T>` in `domain/shared/pagination.rs`, and `UnitOfWork` / `Transaction` in `domain/shared/unit_of_work.rs`.
- Frontend list, create and management pages, status labels, banners, the cancel confirmation, the not-found page, and placeholder areas for check-in and dashboard (Preparation Pattern for F07/F08).
- Shared formatter additions: datetime-local conversion and price-input formatting.
- AGENTS.md and README updates for the new conventions.

**Input contracts (Consumes):**
- F02 organizer accounts (`users.id`, role `organizer`): the logged-in organizer becomes `events.owner_id`.
- F02 `CurrentUser` extractor and `Actor::require_organizer()`: every `/api/organizer/events*` route takes `CurrentUser`; each use case calls `require_organizer()` and then applies ownership.
- F02 page guard and `RequireRole organizer` route wrapper: the new pages are children of the existing organizer entry in `App.tsx`; nginx gains a more specific per-event location.
- F02 `ClockGateway` (`domain::account::ClockGateway`): "now" for the future-start rule, `created_at`, `updated_at` and `cancelled_at`.

**Output contracts (Provides):**
- Event records (`events`): `id` (`evt_…`), `name`, `starts_at`, `venue`, `capacity`, `price_cents` (current price), `status`, `owner_id` and `cancelled_at`. Used by F04, F05, F06, F07 and F08.
- `EventRepository::find_by_id_for_update(tx, id)` + `save(tx, event)` inside a `UnitOfWork` transaction: the capacity-edit flow and the cancellation transition. F04 adds its ticket repository calls between the lock and the commit of `EditEventUseCase` and `CancelEventUseCase`.
- `Event::is_published()` / `status()`: the purchase precondition F04 checks under the same lock.
- The management page `/organizer/events/{eventId}`, with `data-section="checkin"` and `data-section="dashboard"` areas that F07 and F08 replace. Ownership is enforced on the page load (nginx) and on the API.
- `StartsAt::local()`: the start time in the product offset (`-03:00`). F06 uses it for `startsAt`.

**Deferred / not in F03:**
- Capacity checks against occupied seats, the price snapshot and the ticket cascade on cancellation (F04).
- Storefront listing (F05), partner listing (F06), check-in (F07) and dashboard numbers (F08).
- Unpublish, cancelling a draft, reopening and deleting events, and filtering out past events (PRD §7).

**PRD traceability.**

| PRD block (F03) | Spec destination |
|---|---|
| Consumes (F02 organizer accounts) | §1 Input contracts, §6 `events.owner_id` FK |
| Provides (event records, capacity edit flow, cancellation transition, management page) | §1 Output contracts, §3 D2–D3, §4, §6 |
| Capabilities (fields and validation, lifecycle, visibility, editing, ownership, routes) | §3 D1–D9, §4 domain and use cases, §5 |
| Experience (list, create, management page, cancel confirmation, cancelled state) | §3 D10–D12, §4 frontend |
| Error Handling (past start, invalid capacity or price, cancelled event, another organizer's event, concurrent transitions) | §3 D4, D6, D7, §5 error codes, §4 message map |

## 2. Architecture Impact

**Request flows.**

```mermaid
graph TD
    B["Browser or curl"] -->|":3000"| N["web: nginx"]
    N -->|"/organizer/events/{id}"| EG["auth_request: GET /api/organizer/events/{id}"]
    EG -->|"200"| SPA["index.html, 200"]
    EG -->|"401"| L["302 /login?next=path"]
    EG -->|"403"| F["index.html, 403"]
    EG -->|"404"| NF["index.html, 404"]
    N -->|"/api/organizer/events*"| API["api: axum"]
    API --> MW["authenticate layer (F02)"]
    MW --> H["event handlers (CurrentUser)"]
    H --> UC["event use cases"]
    UC -->|"writes"| UOW["UnitOfWork: begin / commit"]
    UC -->|"writes"| ER["EventRepository (FOR UPDATE, save)"]
    UC -->|"reads"| EQ["EventQueries (list, find)"]
    UC --> CK["ClockGateway (F02)"]
    ER --> D[("db: events")]
    EQ --> D
```

**Write sequence (edit, publish or cancel).**
1. The handler takes `CurrentUser(actor)` and passes the actor and the raw path id to the use case.
2. The use case calls `actor.require_organizer()` (`403`), parses the id (a malformed id is `event_not_found`) and calls `uow.begin()`.
3. `events.find_by_id_for_update(tx, id)` runs `SELECT … FROM events WHERE id = $1 FOR UPDATE`. If no row comes back, or the event is not the actor's, the use case returns `EventError::NotFound`; dropping the transaction rolls it back.
4. The entity applies the transition or the edit (`check_editable`, `edit`, `publish` or `cancel`), which enforces the status rules. On edit, the use case builds `EventDetails` with the clock's `now`, collecting every field error.
5. `events.save(tx, &event)` upserts the row, then `tx.commit()`.
6. **F04 extension point:** between steps 4 and 5, F04 adds `tickets.occupied_seats(tx, id)` (edit) and `tickets.settle_cancelled_event(tx, id, now)` (cancel), using the same transaction and the same lock its purchase path takes.

**Page guard for a management URL.** A full page load of `/organizer/events/{segment}`, except `/organizer/events/new`, is checked by an internal subrequest to `GET /api/organizer/events/{segment}` with the request's cookie:

| Caller | API answer | Page response |
|---|---|---|
| Visitor or invalid session | `401` | `302 Location: /login?next=<path>` |
| Participant | `403` | `403`, `index.html` (SPA renders "Acesso restrito a organizadores") |
| Organizer, not the owner, or unknown / malformed id | `404` | `404`, `index.html` (SPA renders "Evento não encontrado") |
| Owner | `200` | `200`, `index.html` |

`auth_request` passes only 2xx, 401 and 403. Any other status becomes an internal 500. The location captures the subrequest status with `auth_request_set $event_access $upstream_status` and handles `error_page 500` in a named location that:
- serves `/index.html` with status `404` when `$event_access` is `404`;
- answers `502` otherwise.

The `next` parameter, the refreshed session cookie (`auth_request_set $auth_cookie`) and `Cache-Control: no-store` behave as in F02's guarded locations. The body never contains event data, because the SPA fetches it through the API, which checks again.

**Affected components.**
- Backend:
  - `domain/shared/{id.rs, pagination.rs, unit_of_work.rs}`;
  - the new `event` feature in `domain`, `usecase` and `infra/{http,repository,queries}`;
  - `infra/persistence/{pg_unit_of_work.rs, in_memory_unit_of_work.rs}`;
  - `infra/http/router.rs` (one `.merge`) and `app/main.rs` (wiring);
  - `infra/tests/support/mod.rs` (event deps).
- Database: one migration (`events`). No seed file.
- Proxy: `docker/nginx.conf` gains `= /organizer/events/new`, `^~ /organizer/events/`, the internal `/_auth/event` subrequest and the not-found handler.
- Frontend: events API client, event messages and status labels, the event form and cancel dialog, three pages, two formatter additions, the route table.
- Docs: AGENTS.md conventions, README `Decisões`.

## 3. Technical Decisions

| # | Decision | Chosen Approach | Alternative Considered | Trade-off |
|---|---|---|---|---|
| D1 | Event id | `PrefixedId<T: IdPrefix>` added to `domain/shared/id.rs`: `generate()` turns the 122 random bits of a v4 UUID into 10 characters of `[a-z0-9]` after `T::PREFIX`; `parse(raw)` accepts only `^<prefix>[a-z0-9]{10}$`; `as_str()`. `impl IdPrefix for Event { PREFIX = "evt_" }`, `pub type EventId = PrefixedId<Event>`. Stored as `TEXT` primary key with a format check. F04 reuses it for `tkt_`. | A UUID primary key plus a separate `public_id` column | Two id types in `shared`. In return there is one key, which is the PRD's public id, with no translation layer. 36¹⁰ ≈ 3.7·10¹⁵ values; a collision hits the primary key and surfaces as a 500 (accepted for this scale). |
| D2 | Transactions (agreed in the F03 interview) | `domain/shared/unit_of_work.rs`: `UnitOfWork: Send + Sync { async fn begin(&self) -> Result<Box<dyn Transaction>, AppError> }` and `Transaction: Send { fn as_any_mut(&mut self) -> &mut dyn Any; async fn commit(self: Box<Self>) -> Result<(), AppError> }`. Dropping an uncommitted transaction rolls it back. Feature repositories take `&mut dyn Transaction` and downcast it to their adapter's transaction type (`PgTransaction`, `InMemoryTransaction`); a mismatch is an internal error (wiring bug). | Repository-owned transactions; conditional SQL without a lock | `Any` downcasting in infra, and one more argument on write methods. In return `shared` stays feature-agnostic, repositories stay `Arc<dyn …>`, use cases own the transaction boundary, and F04 joins the same transaction without touching F03's adapters. |
| D3 | Per-event serialization | Every edit, publish and cancel reads the event with `find_by_id_for_update` (`SELECT … FOR UPDATE`) inside the Unit of Work, applies the entity method, saves and commits. Creation also goes through the Unit of Work (begin, save, commit) so that every write shares one path. | Optimistic `version` column | Mutations of one event queue on its row. That is the same lock F04's purchases take, which serializes capacity edits against purchases (PRD F04). |
| D4 | Ownership | Use cases compare `event.owner_id()` (or the read model's `owner_id`) with `actor.user_id()`. A mismatch, an unknown id or a malformed id are all `EventError::NotFound` → `404 {"error":"event_not_found"}`. Role first: `require_organizer()` runs before any lookup, so a participant always gets `403` and a visitor `401` (F02 guard compatibility). | Filtering by owner in SQL only | One extra comparison in each use case. Rule 12 is followed: the ownership check needs queried state. |
| D5 | Wire format (agreed in the F03 interview) | Create and edit take `{"name": string, "startsAt": string, "venue": string, "capacity": number, "price": string}`. Every member is optional at the JSON level: a missing or `null` member becomes that field's error code. A wrong JSON type (e.g. `"capacity":"2"`) is `422 invalid_request` (`ApiJson`). Responses carry `priceCents` (integer) and `startsAt` with the `-03:00` offset. Edit is `PUT` with the full body. | Integers on the wire (`priceCents`) | The domain owns every PRD rule, including the price grammar and integer capacity, so direct API calls get the same field codes as the form. |
| D6 | Validation | `EventDetails::create(raw, now)` in the domain builds the five value objects and reports **every** failing field at once (`EventError::Validation`), using the codes in §5. `StartsAt::create(raw, now)` parses RFC 3339 with a mandatory offset and requires `> now`. The `Price` grammar is the same as `parseBRLInput`, with an optional leading `-`: `R$` prefix optional; `\d{1,3}(\.\d{3})+(,\d{1,2})?`, `\d+(,\d{1,2})?` or `\d+(\.\d{1,2})?`. Negatives and zero parse and get `price_not_positive`. Name and venue are trimmed and counted in Unicode characters. | Validation in the use case | Keeps rule 12: the use case only orchestrates. |
| D7 | Error precedence | Create: `401` → `403` → `422`. Edit: `401` → `403` → `404` → `409 event_cancelled` (`Event::check_editable`, before field validation) → `422` → save. Publish: `401` → `403` → `404` → `409` (`event_cancelled` when cancelled, `event_already_published` when published). Cancel: `401` → `403` → `404` → `409` (`event_cancelled` when cancelled, `event_not_published` when draft). | Validating fields before the status | A direct edit of a cancelled event always gets "Evento cancelado não pode ser alterado", whatever its body holds. |
| D8 | Time zone | `starts_at` is `timestamptz` (UTC instant). `StartsAt::local()` returns it at `FixedOffset -03:00`, the product zone (`America/Sao_Paulo`, no DST since 2019; PRD F01 fixes `-03:00`). Every API timestamp (`startsAt`, `createdAt`, `cancelledAt`) is serialized as RFC 3339 with `-03:00`. The frontend form sends `<datetime-local value>:00-03:00` and shows dates with `formatDateTime`. | `chrono-tz` with `America/Sao_Paulo` | No new dependency. If Brazil brings DST back, one function changes. |
| D9 | Reads (CQRS-lite) | `EventQueries` returns read models: `list_owned(owner, &PageInput) -> PageOutput<EventSummary>` (sorted by `starts_at`, `created_at`, `id`) and `find_by_id(id) -> Option<EventView>` (with `owner_id`). `GetOwnedEventUseCase` and `ListOwnedEventsUseCase` use them; writes use `EventRepository`. Pagination clamps to `page ≥ 1`, `1 ≤ pageSize ≤ 100`, default `pageSize` 50. | Reusing the repository for reads | Follows rule 13. The `list_*` gate requires `PageInput`. |
| D10 | Real HTTP 404 on another organizer's page (agreed in the F03 interview) | nginx `location ^~ /organizer/events/` with `auth_request` to `GET /api/organizer/events/$event_segment` (taken from `$request_path` by a `map`, restricted to `[A-Za-z0-9_-]+`, otherwise `invalid`), plus the 404 mapping of §2. `location = /organizer/events/new` keeps the generic organizer guard. | SPA shell `200` + API `404` | More nginx configuration, and one backend read per management page load. In return `curl` and the browser see the same `404` (consistent with F02 D1), and the page body never holds event data. |
| D11 | Cancel confirmation | An in-page `role="dialog"` with the PRD text and the buttons "Confirmar" and "Voltar". Focus moves to "Voltar"; `Esc` closes the dialog. | `window.confirm` | Scriptable and testable with Testing Library and any browser driver; the text is visible in the DOM. |
| D12 | Banners | After create, navigate to the management page with router state `{ banner: "created" }` → "Evento criado como rascunho". Publish → "Evento publicado". Cancel → "Evento cancelado". Edit → "Alterações salvas". Banners use `role="status"`. They do not survive a reload, which is intended. | Query string flags | The URL stays clean and stable (R04). |

**Assumptions (decisions the PRD did not fix, taken in the F03 interview or applied as defaults):**
- A1. Field codes and pt-BR messages beyond the PRD's four are those in §5, chosen here.
- A2. The edit body is the full set of five fields (the form is prefilled). Editing always re-validates the start as future, so a past event can no longer be edited (PRD: "applied both when creating and when editing").
- A3. The list shows the first 100 events (`pageSize=100`). "Página anterior" / "Próxima página" appear only when `total > 100`, with the page in `?page=N`.
- A4. The management page header shows the name (`h1`), the status label, the date (`formatDateTime`), the venue, `Lotação: N` and `Preço: R$ X`. The form labels are "Nome do evento", "Data e hora de início", "Local", "Lotação" and "Preço (R$)". The buttons are "Criar evento", "Salvar alterações", "Publicar" and "Cancelar evento".
- A5. The check-in and dashboard areas are `<section data-section="checkin">` with heading "Check-in" and `<section data-section="dashboard">` with heading "Painel do evento", each with the line "Em breve.". F07 and F08 replace their contents and keep the headings and attributes. Cancelled events still show both areas (PRD F07: the check-in field stays available).
- A6. No F03 seed file: evaluators and tests create events through the API. The `030–039` range stays reserved.
- A7. `event_not_found` is a feature-specific code instead of the generic `not_found`, so the frontend can tell it apart from an unknown route.
- A8. A 401 from any event API call makes the page call `refresh()` from `useAuth()`, which sends the visitor to `/login?next=<path>` through `RequireRole` (AGENTS.md convention).
- A9. Compatibility with F02's contract:
  - `API-GUARD-02`: a visitor on `/organizer/events/evt_qualquer` still gets `302`.
  - `API-GUARD-03`: a participant still gets `403` with the SPA body, because `require_organizer` runs before the lookup.
  - `UI-LOGIN-02`: the heading "Meus eventos" is kept. The placeholder line "Nenhum evento cadastrado" is replaced by the empty state "Você ainda não criou eventos".
- A10. The in-memory Unit of Work serializes transactions with a single async mutex and does not roll back. Use cases only call `save` after every check has passed, so no test depends on rollback; rollback is covered by the Postgres integration tests.
- A11. `EventRepository::delete` honors the repository contract (rule 14). No route deletes events (PRD §7).
- A12. Test conventions follow F01/F02: co-located unit tests, `#[sqlx::test(migrations = "../../migrations")]` integration tests, in-memory fakes, router-oneshot HTTP tests over `infra/tests/support`, and frontend `*.test.tsx` with `stubBackend` / `renderApp`.

## 4. Component Overview

**Backend: shared (`backend/crates/domain/src/shared/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `shared/id.rs` | Modified | Prefixed ids | `trait IdPrefix { const PREFIX: &'static str; }`; `PrefixedId<T>` with `generate()`, `parse(&str) -> Result<Self, AppError>` (`invalid_id`), `from_trusted(String)`, `as_str()`; manual `Clone`, `Eq`, `Hash`, `Debug`, `Display` like `Id<T>` |
| `shared/pagination.rs` | New | Paging | `PageInput::new(page, page_size)` clamps (page ≥ 1, 1–100, default size 50); `page()`, `page_size()`, `offset()`; `PageOutput<T> { items, page, page_size, total }` with `Serialize` (`camelCase`) |
| `shared/unit_of_work.rs` | New | Transactions | `UnitOfWork` and `Transaction` traits (D2) |
| `shared/mod.rs` | Modified | Facade | `pub mod pagination; pub mod unit_of_work;` |

**Backend: domain (`backend/crates/domain/src/event/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `event/mod.rs` | New | Facade | Private modules, named re-exports |
| `event/event_entity.rs` | New | `Event` aggregate, `EventId` | `create(owner_id, details, now)` → `draft`; `restore(..)`; `check_editable()`; `edit(details, now)`; `publish(now)`; `cancel(now)` (sets `cancelled_at`); `is_owned_by(UserId)`; `is_published()`; getters; `impl IdPrefix for Event` |
| `event/event_details_vo.rs` | New | `EventDetails` | `create(RawEventDetails, now)` collects every field error; holds the five VOs |
| `event/event_name_vo.rs` | New | `EventName` | Trimmed; 3–120 characters; `event_name_too_short` / `event_name_too_long` |
| `event/venue_vo.rs` | New | `Venue` | Trimmed; 3–200 characters; `venue_too_short` / `venue_too_long` |
| `event/starts_at_vo.rs` | New | `StartsAt` | `create(raw, now)`: RFC 3339 with offset, `> now` (`invalid_starts_at`, `starts_at_not_future`); `from_trusted(DateTime<Utc>)`; `instant()`; `local()` at `-03:00` |
| `event/capacity_vo.rs` | New | `Capacity` | `create(Option<f64>)`: finite, integral, ≥ 1 (`invalid_capacity`), ≤ 100 000 (`capacity_too_large`); `value() -> i32` |
| `event/price_vo.rs` | New | `Price` | `create(Option<&str>)`: grammar of D6 (`invalid_price`), > 0 (`price_not_positive`), ≤ 10 000 000 cents (`price_too_high`); `cents() -> i64` |
| `event/event_status_vo.rs` | New | `EventStatus` | `Draft`, `Published`, `Cancelled`; `create(&str)` for rehydration; `as_str()` |
| `event/event_repository.rs` | New | Write port | `find_by_id(&EventId)`, `find_by_id_for_update(&mut dyn Transaction, &EventId)`, `save(&mut dyn Transaction, &Event)`, `delete(&mut dyn Transaction, &EventId)`; `Send + Sync` |
| `event/event_queries.rs` | New | Read port + read models | `list_owned(UserId, &PageInput) -> PageOutput<EventSummary>`; `find_by_id(&EventId) -> Option<EventView>`; `EventSummary { id, name, starts_at, venue, status }`, `EventView { id, owner_id, name, starts_at, venue, capacity, price_cents, status, created_at, cancelled_at }` |
| `event/errors.rs` | New | `EventError` | `Validation(fields)`, `NotFound`, `Cancelled`, `AlreadyPublished`, `NotPublished`, `InvalidStoredValue`; `field(..)`; `From<EventError> for AppError` (codes in §5) |
| `domain/src/lib.rs` | Modified | Facade | `pub mod event;` |

**Backend: use cases (`backend/crates/usecase/src/event/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `create_event.rs` | New | `CreateEventUseCase` | `require_organizer`; `EventDetails::create(raw, clock.now())`; `Event::create`; begin → save → commit → `EventOutput` |
| `edit_event.rs` | New | `EditEventUseCase` | `require_organizer`; parse id; begin; lock; ownership; `check_editable`; `EventDetails::create`; `edit`; save; commit. F04 inserts the occupied-seat check before `save` |
| `publish_event.rs` | New | `PublishEventUseCase` | `require_organizer`; parse id; begin; lock; ownership; `publish`; save; commit |
| `cancel_event.rs` | New | `CancelEventUseCase` | `require_organizer`; parse id; begin; lock; ownership; `cancel`; save; commit. F04 inserts the ticket cascade before `commit` |
| `get_owned_event.rs` | New | `GetOwnedEventUseCase` + `EventOutput` | `require_organizer`; parse id; `EventQueries::find_by_id`; ownership → `EventOutput`. `EventOutput` (`camelCase`, `startsAt`/`createdAt`/`cancelledAt` at `-03:00`) is declared here, with `From<&Event>` and `From<EventView>` |
| `list_owned_events.rs` | New | `ListOwnedEventsUseCase` | Input `{ actor, page: PageInput }`; `require_organizer`; `list_owned` → `PageOutput<EventSummaryOutput>` |
| `event/mod.rs`, `usecase/src/lib.rs` | New/Modified | Facades | `pub mod event;` and module list |

**Backend: infra**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `infra/src/persistence/pg_unit_of_work.rs` | New | Postgres UoW | `PgUnitOfWork { pool }`; `begin` → `PgTransaction { sqlx::Transaction<'static, Postgres> }`; `commit`; `pub(crate) fn connection(&mut self)` for repositories |
| `infra/src/persistence/in_memory_unit_of_work.rs` | New | Fake UoW | Global `tokio::sync::Mutex<()>`; `InMemoryTransaction` holds the owned guard; `commit` releases it (A10) |
| `infra/src/persistence/mod.rs` | Modified | Facade | New modules |
| `infra/src/repository/event/{mod.rs, event_row.rs, pg_event_repository.rs, in_memory_event_repository.rs}` | New | Events (write) | Row ↔ entity (`restore`, `from_trusted`); `SELECT … FOR UPDATE` on the transaction's connection; `save` upserts by id (`ON CONFLICT (id) DO UPDATE` of every mutable column); fake: map shared with `InMemoryEventQueries` |
| `infra/src/queries/event/{mod.rs, event_view_row.rs, pg_event_queries.rs, in_memory_event_queries.rs}` | New | Events (read) | `list_owned` with `COUNT(*) OVER ()` or a separate count, `ORDER BY starts_at, created_at, id`, `LIMIT/OFFSET`; `find_by_id`; fake reads the repository fake's map |
| `infra/src/http/event/{mod.rs, event_routes.rs}` | New | Routes | Routes of §5, each `.with_state(deps.<use case>.clone())` |
| `infra/src/http/event/{create_event_handler.rs, edit_event_handler.rs, publish_event_handler.rs, cancel_event_handler.rs, get_owned_event_handler.rs, list_owned_events_handler.rs}` | New | Handlers | One `pub async fn` each; `CurrentUser`; `ApiJson<EventBody>` with optional members (D5); `ApiQuery<PageQuery>` (`page`, `pageSize`); `201` on create, `200` otherwise; `Json({"event": …})` |
| `infra/src/http/router.rs` | Modified | Wiring | Six use cases in `HttpDeps`; `.merge(event_routes(deps))` |
| `infra/src/http/mod.rs`, `infra/src/lib.rs`, `repository/mod.rs`, `queries/mod.rs` | Modified | Facades | `event` modules |
| `infra/tests/support/mod.rs` | Modified | Test app | Build the event fakes and use cases; return the event store; helpers to create an organizer or a participant with a session token |
| `app/src/main.rs` | Modified | Composition | `PgUnitOfWork`, `PgEventRepository`, `PgEventQueries`; the six use cases |

**Database**

| Migration File | Tables Affected | Operation | Notes |
|---|---|---|---|
| `backend/migrations/20261205120000_f03_events.sql` | `events` | CREATE | §6 |

**Proxy and docs**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `docker/nginx.conf` | Modified | Per-event guard | `map $request_path $event_segment`; `location = /_auth/event` (`internal`, `proxy_pass $backend/api/organizer/events/$event_segment`, no body, cookie forwarded); `location = /organizer/events/new` (generic organizer guard); `location ^~ /organizer/events/` (`auth_request /_auth/event`, `auth_request_set $event_access $upstream_status`, `auth_request_set $auth_cookie $upstream_http_set_cookie`, `error_page 401 = @to_login`, `error_page 403 @forbidden`, `error_page 500 = @event_denied`, `Cache-Control: no-store`); `location @event_denied` serves `/index.html` with `404` when `$event_access = 404`, else `502` |
| `AGENTS.md` | Modified | Conventions | Unit of Work usage (lock → entity → save → commit; F04 joins the same transaction); `PrefixedId<T>`; the per-event page guard and its 404; event error codes |
| `README.md` | Modified | Decisões | One bullet each: per-event lock for mutations, real 404 for another organizer's event |

**Frontend (`frontend/src/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `api/events.ts` | New | Typed calls | `EventStatus`, `OrganizerEvent`, `EventSummary`, `EventPage`, `EventInput`; `listMyEvents(page)`, `getMyEvent(id)`, `createEvent`, `editEvent`, `publishEvent`, `cancelEvent` |
| `events/messages.ts` | New | Code → message | Field codes of §5 and `event_cancelled`, `event_already_published`, `event_not_published`, `event_not_found`; fallback `UNEXPECTED_ERROR` |
| `events/status.ts` | New | Labels | `statusLabel`: `draft` → Rascunho, `published` → Publicado, `cancelled` → Cancelado |
| `events/EventForm.tsx` | New | Create/edit form | Five `FormField`s (`datetime-local`, `number` with `step=1`, text with `inputMode="decimal"`); submit label prop; shows field messages; keeps typed values on error; button disabled while submitting |
| `events/CancelEventDialog.tsx` | New | Confirmation | D11 text and buttons |
| `pages/OrganizerEventsPage.tsx` | Modified | `/organizer/events` | Heading "Meus eventos"; "Criar evento" link; table: Nome, Data, Local, Status, link "Gerenciar"; empty state "Você ainda não criou eventos" with "Criar evento"; pager (A3) |
| `pages/NewEventPage.tsx` | New | `/organizer/events/new` | Heading "Criar evento"; `EventForm`; on success navigate to `/organizer/events/{id}` with banner state |
| `pages/EventManagementPage.tsx` | New | `/organizer/events/:eventId` | Loads `getMyEvent`; 404 → heading "Evento não encontrado" with link "Voltar para Meus eventos"; header (A4); banner; for `draft`/`published` the form "Editar evento" prefilled; "Publicar" (draft); "Cancelar evento" (published) + dialog; for `cancelled` the note "Evento cancelado — não pode mais ser editado"; areas of A5 |
| `format/datetime.ts` | Modified | Form dates | `toDateTimeLocalValue(iso)` → `"2030-12-05T21:00"` (São Paulo); `fromDateTimeLocalValue(value)` → `"2030-12-05T21:00:00-03:00"` (`""` stays `""`) |
| `format/money.ts` | Modified | Form price | `formatPriceInput(cents)` → `"100,00"` (no `R$`, no thousands separator) |
| `App.tsx` | Modified | Routes | Under the organizer `RequireRole`: `events`, `events/new`, `events/:eventId` (before `*`) |

## 5. API Contracts

All endpoints are reached through nginx at `$API` = `http://localhost:3000`, take the session cookie `catraca_session`, and answer JSON. Every route requires `CurrentUser` (`401 {"error":"unauthorized"}`) and an organizer (`403 {"error":"forbidden"}`), in that order.

**Event shape** (`EventOutput`, wrapped as `{"event": …}`):

| Field | Type | Description |
|---|---|---|
| `id` | `string` | `evt_` + 10 of `[a-z0-9]` |
| `name` | `string` | 3–120 characters |
| `startsAt` | `string` | RFC 3339 with `-03:00` |
| `venue` | `string` | 3–200 characters |
| `capacity` | `integer` | 1–100 000 |
| `priceCents` | `integer` | Current price, 1–10 000 000 |
| `status` | `"draft" \| "published" \| "cancelled"` | Lifecycle state |
| `createdAt` | `string` | RFC 3339 with `-03:00` |
| `cancelledAt` | `string \| null` | Set only when `cancelled` |

**Endpoint: Create event**
- **Method:** POST
- **Path:** `/api/organizer/events`
- **Authentication:** organizer session

| Field | Type | Required | Validation | Description |
|---|---|---|---|---|
| `name` | `string` | Yes | trimmed, 3–120 chars | Event name |
| `startsAt` | `string` | Yes | RFC 3339 with offset, strictly after now | Start date and time |
| `venue` | `string` | Yes | trimmed, 3–200 chars | Venue |
| `capacity` | `number` | Yes | integral, 1–100 000 | Seats |
| `price` | `string` | Yes | D6 grammar, > 0, ≤ 100.000,00 | Price in reais |

```json
{ "name": "Show da Banda X", "startsAt": "2030-12-05T21:00:00-03:00", "venue": "Bar do Centro", "capacity": 2, "price": "100,00" }
```

**Response (201):**

```json
{
  "event": {
    "id": "evt_k3m9q2x7ab",
    "name": "Show da Banda X",
    "startsAt": "2030-12-05T21:00:00-03:00",
    "venue": "Bar do Centro",
    "capacity": 2,
    "priceCents": 10000,
    "status": "draft",
    "createdAt": "2026-12-03T15:04:05-03:00",
    "cancelledAt": null
  }
}
```

**Endpoint: List my events**
- **Method:** GET
- **Path:** `/api/organizer/events?page=1&pageSize=100`
- **Authentication:** organizer session
- **Query:** `page` (default 1, min 1), `pageSize` (default 50, clamped to 1–100); non-numeric → `422 invalid_request`.

**Response (200):** only the caller's events, ordered by `startsAt`, `createdAt`, `id`:

```json
{
  "items": [
    { "id": "evt_k3m9q2x7ab", "name": "Show da Banda X", "startsAt": "2030-12-05T21:00:00-03:00", "venue": "Bar do Centro", "status": "draft" }
  ],
  "page": 1,
  "pageSize": 100,
  "total": 1
}
```

**Endpoint: Get my event**
- **Method:** GET
- **Path:** `/api/organizer/events/{eventId}`
- **Response (200):** `{"event": …}`. **404** `{"error":"event_not_found"}` for an unknown id, a malformed id or another organizer's event. Also the nginx page-guard subrequest (§2).

**Endpoint: Edit event**
- **Method:** PUT
- **Path:** `/api/organizer/events/{eventId}`
- **Body:** same as create (all five fields).
- **Response (200):** `{"event": …}` with the new values; `status` unchanged.
- **Errors:** `404 event_not_found`, `409 event_cancelled`, `422 validation_failed` (D7 order).

**Endpoint: Publish event**
- **Method:** POST
- **Path:** `/api/organizer/events/{eventId}/publish`
- **Body:** none.
- **Response (200):** `{"event": …}` with `status` `published`.
- **Errors:** `404 event_not_found`, `409 event_cancelled`, `409 event_already_published`.

**Endpoint: Cancel event**
- **Method:** POST
- **Path:** `/api/organizer/events/{eventId}/cancel`
- **Body:** none.
- **Response (200):** `{"event": …}` with `status` `cancelled` and `cancelledAt` set.
- **Errors:** `404 event_not_found`, `409 event_cancelled`, `409 event_not_published`.

**Error Codes:**

| Code | HTTP Status | Description | UI message |
|---|---|---|---|
| `validation_failed` | 422 | One or more fields invalid; `fields` maps field → code (below) | per field |
| `invalid_request` | 422 | Body not JSON, not an object, or a member of the wrong JSON type | "Não foi possível concluir. Tente novamente." |
| `event_not_found` | 404 | Unknown, malformed or another organizer's event | "Evento não encontrado" |
| `event_cancelled` | 409 | Edit, publish or cancel of a cancelled event | "Evento cancelado não pode ser alterado" |
| `event_already_published` | 409 | Publish of a published event | "Evento já publicado" |
| `event_not_published` | 409 | Cancel of a draft | "Somente eventos publicados podem ser cancelados" |
| `unauthorized` | 401 | No valid session | redirect to `/login` |
| `forbidden` | 403 | Participant | "Acesso restrito a organizadores" |

**Field codes (`fields.<field>`):**

| Field | Code | Rule | UI message |
|---|---|---|---|
| `name` | `event_name_too_short` | missing or < 3 chars after trim | "O nome precisa ter pelo menos 3 caracteres" |
| `name` | `event_name_too_long` | > 120 chars | "O nome pode ter no máximo 120 caracteres" |
| `startsAt` | `invalid_starts_at` | missing, unparseable, no offset | "Informe a data e a hora de início" |
| `startsAt` | `starts_at_not_future` | ≤ now | "A data de início precisa estar no futuro" |
| `venue` | `venue_too_short` | missing or < 3 chars after trim | "O local precisa ter pelo menos 3 caracteres" |
| `venue` | `venue_too_long` | > 200 chars | "O local pode ter no máximo 200 caracteres" |
| `capacity` | `invalid_capacity` | missing, non-integral or < 1 | "A lotação precisa ser um número inteiro maior ou igual a 1" |
| `capacity` | `capacity_too_large` | > 100 000 | "A lotação pode ser no máximo 100.000" |
| `price` | `invalid_price` | missing, not the D6 grammar, > 2 decimals | "Informe um preço válido, como 100,00" |
| `price` | `price_not_positive` | ≤ 0 | "O preço precisa ser maior que zero" |
| `price` | `price_too_high` | > R$ 100.000,00 | "O preço pode ser no máximo R$ 100.000,00" |

```json
{ "error": "validation_failed", "fields": { "capacity": "invalid_capacity", "price": "price_not_positive" } }
```

**Page responses (nginx):** see §2 table. `/organizer/events` and `/organizer/events/new` keep F02's organizer guard.

## 6. Data Model

**Table: `events`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `id` | `text` | No | - | `evt_` + 10 of `[a-z0-9]`, generated in the domain |
| `owner_id` | `uuid` | No | - | Organizer who owns the event |
| `name` | `text` | No | - | 3–120 characters |
| `starts_at` | `timestamptz` | No | - | Start instant |
| `venue` | `text` | No | - | 3–200 characters |
| `capacity` | `integer` | No | - | 1–100 000 |
| `price_cents` | `bigint` | No | - | Current price in cents |
| `status` | `text` | No | - | `draft`, `published`, `cancelled` |
| `cancelled_at` | `timestamptz` | Yes | `NULL` | Set exactly when `status = 'cancelled'` |
| `created_at` | `timestamptz` | No | `now()` | Creation time |
| `updated_at` | `timestamptz` | No | `now()` | Last mutation time |

**Indexes:**

| Index Name | Columns | Type | Purpose |
|---|---|---|---|
| `events_pkey` | `id` | btree (PK) | Lookup and `FOR UPDATE` |
| `events_owner_starts_at_idx` | `owner_id, starts_at, created_at, id` | btree | Organizer list ordering |
| `events_status_starts_at_idx` | `status, starts_at` | btree | Published listings (F05, F06) |

**Constraints:**

| Constraint | Type | Definition | Purpose |
|---|---|---|---|
| `events_id_format_check` | CHECK | `id ~ '^evt_[a-z0-9]{10}$'` | Public id format |
| `events_owner_id_fkey` | FOREIGN KEY | `owner_id REFERENCES users(id) ON DELETE RESTRICT` | An organizer with events cannot vanish |
| `events_name_length_check` | CHECK | `char_length(name) BETWEEN 3 AND 120` | Mirrors `EventName` |
| `events_venue_length_check` | CHECK | `char_length(venue) BETWEEN 3 AND 200` | Mirrors `Venue` |
| `events_capacity_check` | CHECK | `capacity BETWEEN 1 AND 100000` | Mirrors `Capacity` |
| `events_price_cents_check` | CHECK | `price_cents BETWEEN 1 AND 10000000` | Mirrors `Price` |
| `events_status_check` | CHECK | `status IN ('draft','published','cancelled')` | Closed status set |
| `events_cancelled_at_check` | CHECK | `(status = 'cancelled') = (cancelled_at IS NOT NULL)` | Cancellation timestamp coherence |

**Migration Example:**

```sql
-- F03 event management: events owned by organizers.
CREATE TABLE events (
    id           TEXT PRIMARY KEY CONSTRAINT events_id_format_check CHECK (id ~ '^evt_[a-z0-9]{10}$'),
    owner_id     UUID NOT NULL CONSTRAINT events_owner_id_fkey REFERENCES users (id) ON DELETE RESTRICT,
    name         TEXT NOT NULL CONSTRAINT events_name_length_check CHECK (char_length(name) BETWEEN 3 AND 120),
    starts_at    TIMESTAMPTZ NOT NULL,
    venue        TEXT NOT NULL CONSTRAINT events_venue_length_check CHECK (char_length(venue) BETWEEN 3 AND 200),
    capacity     INTEGER NOT NULL CONSTRAINT events_capacity_check CHECK (capacity BETWEEN 1 AND 100000),
    price_cents  BIGINT NOT NULL CONSTRAINT events_price_cents_check CHECK (price_cents BETWEEN 1 AND 10000000),
    status       TEXT NOT NULL CONSTRAINT events_status_check CHECK (status IN ('draft', 'published', 'cancelled')),
    cancelled_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT events_cancelled_at_check CHECK ((status = 'cancelled') = (cancelled_at IS NOT NULL))
);

CREATE INDEX events_owner_starts_at_idx ON events (owner_id, starts_at, created_at, id);
CREATE INDEX events_status_starts_at_idx ON events (status, starts_at);
```

**Locking read (repository):**

```sql
SELECT id, owner_id, name, starts_at, venue, capacity, price_cents, status, cancelled_at, created_at, updated_at
FROM events WHERE id = $1 FOR UPDATE
```

## 7. Testing Strategy

**Test File Structure:**

| Test File | Test Type | Target | Coverage Goal |
|---|---|---|---|
| `domain/src/shared/{id,pagination}.rs` (`mod tests`) | Unit | `PrefixedId`, `PageInput` | format, parse, clamping |
| `domain/src/event/{event_name_vo,venue_vo,starts_at_vo,capacity_vo,price_vo,event_details_vo,event_entity}.rs` (`mod tests`) | Unit | VOs, transitions | every rule and boundary |
| `usecase/src/event/*.rs` (`mod tests`) | Unit (in-memory fakes, fixed clock) | six use cases | every branch and the D7 order |
| `infra/tests/event_http.rs` | Integration (router oneshot, fakes) | `/api/organizer/events*` | every route, status and envelope |
| `infra/tests/pg_event_repository.rs` | Integration (`#[sqlx::test]`) | `PgEventRepository`, `PgUnitOfWork` | round trip, lock, rollback on drop |
| `infra/tests/pg_event_queries.rs` | Integration (`#[sqlx::test]`) | `PgEventQueries` | ownership filter, ordering, paging |
| `infra/tests/event_transitions_concurrency.rs` | Integration (`#[sqlx::test]`, real use cases) | per-event serialization | exactly one winner |
| `frontend/src/format/{datetime,money}.test.ts` | Unit | new helpers | round trips |
| `frontend/src/events/messages.test.ts` | Unit | code → message | every code of §5 |
| `frontend/src/pages/OrganizerEventsPage.test.tsx` | Component (stubbed fetch) | list | rows, labels, empty state |
| `frontend/src/pages/NewEventPage.test.tsx` | Component | create | redirect + banner, field messages |
| `frontend/src/pages/EventManagementPage.test.tsx` | Component | management | per-status controls, dialog, banners, 404, conflict message |

**Backend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `prefixed_id_has_prefix_and_ten_lowercase_alphanumerics` | 1 000 generated ids | all match `^evt_[a-z0-9]{10}$`, all distinct |
| `prefixed_id_parse_rejects_other_shapes` | `evt_ABC…`, `evt_short`, `tkt_…`, uuid | `invalid_id` each |
| `page_input_clamps` | `(0, 0)`, `(3, 500)` | `(1, 1)`, `(3, 100)`; offset `200` |
| `price_accepts_three_formats` | `100`, `100,00`, `100.00`, `1.234,56`, `R$ 100,5` | 10000, 10000, 10000, 123456, 10050 |
| `price_rejects_bad_values` | `100,555`, `abc`, `""`, `0`, `-10`, `100000,01` | `invalid_price` ×3, `price_not_positive` ×2, `price_too_high` |
| `capacity_requires_integral_in_range` | `2.0`, `2.5`, `0`, `-1`, `None`, `100001`, `100000` | ok, invalid ×4, too large, ok |
| `starts_at_requires_offset_and_future` | `2030-12-05T21:00:00-03:00`, `2030-12-05T21:00`, now, now − 1 s | ok, `invalid_starts_at`, `starts_at_not_future` ×2 |
| `starts_at_local_is_minus_three` | `2030-12-06T00:00:00Z` | `local()` renders `2030-12-05T21:00:00-03:00` |
| `event_details_reports_every_field` | all five invalid | five field codes at once |
| `event_lifecycle_transitions` | draft → publish → cancel | statuses; `cancelled_at` set |
| `event_rejects_invalid_transitions` | cancel draft; publish published; publish/cancel/edit cancelled | `NotPublished`, `AlreadyPublished`, `Cancelled` ×3 |
| `create_event_is_draft_owned_by_actor` | organizer actor | saved draft, `owner_id` = actor, `price_cents` 10000 |
| `create_event_rejects_participant` | participant actor | `forbidden`; nothing saved |
| `edit_event_of_other_owner_is_not_found` | B edits A's | `event_not_found`; A's event unchanged |
| `edit_cancelled_event_reports_cancelled_before_fields` | cancelled + invalid body | `event_cancelled` |
| `edit_event_increases_capacity_and_changes_price` | 2 → 10, `150,00` | saved 10, 15000 |
| `publish_and_cancel_order_of_errors` | D7 matrix | codes per case |
| `get_owned_event_malformed_id_is_not_found` | `abc` | `event_not_found` |
| `list_owned_events_only_lists_the_actor_sorted` | A: 3 events, B: 1 | A sees 3 ordered by start; `total` 3 |
| `organizer_routes_require_organizer` (HTTP) | visitor, participant | 401, 403 on all six routes |
| `create_route_returns_201_with_event` (HTTP) | valid body | 201, `priceCents` 10000, `startsAt` offset `-03:00` |
| `create_route_reports_fields_and_wrong_types` (HTTP) | invalid values; `"capacity":"2"` | 422 `validation_failed` + fields; 422 `invalid_request` |
| `pg_lock_serializes_two_transactions` | tx1 locks, tx2 tries `FOR UPDATE` with `lock_timeout` | tx2 waits / times out until tx1 commits |
| `pg_uncommitted_transaction_rolls_back` | save then drop | row absent |
| `pg_event_queries_paginate_and_filter_owner` | 120 events for A, 1 for B | pages 100 + 20; B's absent; `total` 120 |
| `concurrent_cancel_has_one_winner` | 2 tasks cancel the same event | one `Ok`, one `event_cancelled` |
| `concurrent_publish_has_one_winner` | 2 tasks publish the same draft | one `Ok`, one `event_already_published` |

**Frontend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `fromDateTimeLocalValue appends the product offset` | `2030-12-05T21:00` | `2030-12-05T21:00:00-03:00` |
| `toDateTimeLocalValue renders Sao Paulo time` | `2030-12-06T00:00:00Z` | `2030-12-05T21:00` |
| `formatPriceInput renders comma decimals` | 10000, 15050 | `100,00`, `150,50` |
| `OrganizerEventsPage lists events with labels` | two events | names, `05/12/2030 21:00`, Rascunho/Publicado, links |
| `OrganizerEventsPage shows empty state` | empty page | "Você ainda não criou eventos", "Criar evento" link |
| `NewEventPage redirects with banner` | 201 | location `/organizer/events/evt_…`; "Evento criado como rascunho" |
| `NewEventPage shows field messages` | 422 with four codes | four messages; typed values kept |
| `EventManagementPage draft controls` | draft | form, "Publicar", no "Cancelar evento", areas "Check-in" and "Painel do evento" |
| `EventManagementPage cancel asks confirmation` | published; click; confirm | dialog text; after confirm "Evento cancelado" banner and no controls |
| `EventManagementPage shows conflict message` | PUT → 409 `event_cancelled` | "Evento cancelado não pode ser alterado" |
| `EventManagementPage shows not found` | GET → 404 | "Evento não encontrado"; no form |

**End-to-end checks** run against the live stack with `curl` (cookie jars), a browser and `psql`, as described in `contract.md`.
