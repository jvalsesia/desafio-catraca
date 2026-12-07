# Spec: Storefront and My Tickets

## 1. Technical Overview

**What.** Turn the two placeholder pages of F01/F02 into the participant-facing product, and give them the backend routes they were waiting for.
- **Storefront (`/`)**: a public list of published events, soonest first, each card with name, start, venue, price and the seats left (or "Ingressos esgotados").
- **Event page (`/events/{eventId}`)**: reachable only for published events; shows the event and, by who is looking, a purchase form (participant), "Entre para comprar" (visitor), "Compra disponível apenas para participantes" (organizer) or "Ingressos esgotados" (no seat left). A draft, cancelled or unknown id is `404` "Evento não disponível", also as the HTTP status of a full page load.
- **Purchase**: one ticket per submit, through F04's `PurchaseTicketUseCase`. The page answers at once with the ticket `pending` and redirects to "Meus ingressos".
- **"Meus ingressos" (`/my-tickets`)**: the logged-in participant's storefront tickets, newest first, with event name, event start, status label and code. Reload shows the current status (no live update).
- **Backend**: a new read-only `storefront` feature (domain read models and port, three use cases, four routes under `/api/storefront/*`). The purchase route reuses F04's use case; nothing is re-implemented.
- **Web server**: one new nginx location so that a full load of `/events/{eventId}` answers `404` when the event is not on sale.

**Why.** F04 built the single ledger and the purchase operation but exposed no route, and F03's events had no public face. F05 is the storefront half of the PRD's two sales channels; it must show the same seat numbers F04 enforces (R05), refuse what F04 refuses (R07), and show each ticket's real status (R08, R09, R11).

**Scope.**

**Included:**
- `storefront` backend feature: `StorefrontQueries` port with read models; `ListStorefrontEventsUseCase`, `GetStorefrontEventUseCase`, `ListMyTicketsUseCase`; Postgres and in-memory adapters; four routes; wiring in `HttpDeps` and the composition root.
- `POST /api/storefront/events/{eventId}/tickets` calling `HttpDeps.purchase_ticket` with `PurchaseBuyer::Storefront(actor)` and answering `201`.
- nginx location for `/events/{eventId}` (real `404` for an event that is not on sale).
- Frontend: typed API calls, ticket status labels, purchase message table, card-number normalization, `StorefrontPage`, `EventPage`, `PurchaseForm`, `MyTicketsPage`, route `events/:eventId`, styles.
- Tests at every level; AGENTS.md and README updates.
- Integrated from earlier features: R02 (only published events on sale), R05 (seat numbers), R07 ("Ingressos esgotados" in place of the form and as the answer to a refused purchase), R09 ("Meus ingressos"), R11 (a cancelled event leaves the storefront; its tickets show estornado or cancelado).

**Input contracts (Consumes):**
- F02: `Actor` (`require_participant`), `CurrentUser` extractor, `UserId`; the session cookie and `useAuth()` (`user`, `loading`, `refresh`); `RequireRole` guarding `/my-tickets`; nginx guard of `/my-tickets`; `safeNext` for `?next=`.
- F03: the `events` table (`status`, `starts_at`, `venue`, `price_cents`, `capacity`), `events_status_starts_at_idx`; `EventId::parse`; `EventStatus`, `Capacity`; the shared formatters `formatBRL`, `formatDateTime`.
- F04: `HttpDeps.purchase_ticket` and its input and output; error codes `invalid_request`, `event_not_available`, `sold_out`, `forbidden`; the `tickets` table (`channel`, `buyer_user_id`, `status`, `code`, `created_at`), `tickets_event_status_idx`, `tickets_buyer_user_created_idx`; `OccupiedSeats` (`create`, `available`); `TicketCode`, `TicketId`, `TicketStatus`, `TicketError::EventNotAvailable`.

**Output contracts (Provides):**
- Routes `GET /api/storefront/events`, `GET /api/storefront/events/{eventId}`, `POST /api/storefront/events/{eventId}/tickets`, `GET /api/storefront/tickets` (§5).
- `StorefrontQueries` (`domain::storefront`) with `StorefrontEventView` and `StorefrontTicketView`: any later feature that needs "published events with available seats" reads it (F06 keeps its own partner listing; it may reuse the SQL rule, not the port).
- Frontend `api/storefront.ts`, `tickets/status.ts` (`ticketStatusLabel`) and the route `/events/:eventId`.

**Deferred / not in F05:**
- Partner API and its routes (F06), check-in (F07), dashboard (F08).
- Pagination, search or filters of the storefront; hiding events whose start has passed (PRD §7).
- Live status updates; reload is enough (PRD §7).
- Carrying `?next=` through sign-up (A3).

**PRD traceability.**

| PRD block (F05) | Spec destination |
|---|---|
| Consumes (F02 participant, F03 events, F04 purchase/tickets/seats) | §1 Input contracts; §2 sequences; §3 D1, D3, D4 |
| Provides (none declared) | §1 Output contracts (routes and port, so F06–F08 know what exists) |
| Capabilities: storefront list, cards, event page 404, purchase form and rules, sold-out replacement, "Meus ingressos", status labels, reload | §3 D1–D13; §4; §5 |
| Experience: visitor, participant, redirect with banner, reload to confirmed/declined, organizer | §2 flows; §3 D8–D10; §4 frontend |
| Error Handling: card length, sold out at submit, event no longer on sale, session expired, double click | §3 D7, D8, D10; §5 error table; §4 `PurchaseForm` |

## 2. Architecture Impact

```mermaid
graph TD
    V["Visitor / participant / organizer browser"] --> NG["nginx"]
    NG -->|"/events/{id} full load"| AR["auth_request: GET /api/storefront/events/{id}"]
    NG -->|"/api/*"| H["storefront handlers"]
    NG -->|"/my-tickets full load"| PG["F02 participant guard"]
    H --> LE["ListStorefrontEventsUseCase"]
    H --> GE["GetStorefrontEventUseCase"]
    H --> LT["ListMyTicketsUseCase"]
    H --> PU["PurchaseTicketUseCase (F04, HttpDeps.purchase_ticket)"]
    LE --> SQ["StorefrontQueries"]
    GE --> SQ
    LT --> SQ
    PU --> F04["F04: event lock, seats, ticket, payment attempt"]
    SQ --> DB[("events, tickets")]
    W["F04 payment worker"] --> DB
```

**Read sequence (list and detail).** The handler takes no extractor (public). The use case asks `StorefrontQueries` for published events with their occupied count, builds each output with `OccupiedSeats::available(capacity, status)` and formats `startsAt` as RFC 3339 `-03:00`. Detail parses the id (`EventId::parse`); a malformed id, or no published event with it, is `TicketError::EventNotAvailable` (`404 event_not_available`). Reads take no lock: a seat taken a millisecond later is caught by the purchase (R07), never by the page.

**Purchase sequence.**
1. `CurrentUser(actor)` runs first: no session → `401 unauthorized`, before the body is read, so nothing can be created.
2. `ApiJson<PurchaseBody>` parses `{ "cardNumber": "…" }`; a missing member or malformed JSON → `422 invalid_request`.
3. The handler calls `purchase_ticket.execute(PurchaseTicketInput { event_id, card_number, buyer: Storefront(actor) })` and maps the output to `201`. F04 does the role check (`403 forbidden` for an organizer), card shape, availability, seat count and insert under the event lock.

**"Meus ingressos" sequence.** `CurrentUser(actor)` → `ListMyTicketsUseCase` calls `actor.require_participant()` (`403` for an organizer), then `StorefrontQueries::list_tickets_of(actor.user_id())`, which returns only `channel = 'storefront'` tickets of that buyer, newest first, joined to their event.

**Full page load of `/events/{eventId}`.**

| Request | nginx subrequest answer | Response |
|---|---|---|
| `/events/{id}` of a published event | `200` | SPA, `200` |
| `/events/{id}` of a draft, cancelled or unknown event, or a malformed id | `404` (arrives as `500` in `auth_request`, told apart by the captured status) | SPA, `404` (renders "Evento não disponível") |
| `/events/{id}/anything`, `/events/` | segment is `invalid` → `404` | SPA, `404` |
| backend unreachable | other status | `502` |

**Frontend purchase flow.**

```mermaid
stateDiagram-v2
    [*] --> Loading
    Loading --> NotAvailable: detail 404
    Loading --> SoldOut: availableSeats = 0
    Loading --> Visitor: user is null
    Loading --> OrganizerNote: user is organizer
    Loading --> Form: participant and seats left
    Form --> Form: card not 16 digits (message, focus)
    Form --> Submitting: valid card
    Submitting --> MyTickets: 201 (banner)
    Submitting --> SoldOut: 409 sold_out
    Submitting --> NotOnSale: 404 event_not_available
    Submitting --> Login: 401 (refresh, then /login?next=/events/id)
    Submitting --> Form: 422 (card message) or other error (generic message)
```

## 3. Technical Decisions

| # | Decision | Chosen Approach | Alternative Considered | Trade-off |
|---|---|---|---|---|
| D1 | Where the storefront reads live (agreed in the F05 interview) | A new read-only `storefront` feature mirrored across `domain/`, `usecase/` and `infra/{http,queries}/`, with its own port `StorefrontQueries`. | Add `list_published` to `EventQueries` and `list_by_buyer` to `TicketQueries` | F06, F07 and F08 are built at the same time and will edit the `event` and `ticket` traits and fakes. A separate feature cannot conflict with them; only the shared registration lines (`router.rs`, `main.rs`, `tests/support/mod.rs`) overlap. One more port and fake to maintain. |
| D2 | Route namespace | `/api/storefront/events`, `/api/storefront/events/{eventId}`, `POST /api/storefront/events/{eventId}/tickets`, `GET /api/storefront/tickets`. | `/api/events`, `/api/my-tickets` | One prefix for the channel, symmetrical with F06's `/api/partner/*`. nginx already proxies every `/api/*`; no change for the API. |
| D3 | Seat numbers | The query returns the event with its occupied count (`status IN ('pending','confirmed')`, a correlated subquery on `tickets_event_status_idx`); the use case turns it into `availableSeats` with `OccupiedSeats::available(capacity, status)`. | Compute `capacity - count` in SQL | The rule stays in the domain (R05 has one implementation); SQL only counts. |
| D4 | Purchase route | The handler passes the request to `HttpDeps.purchase_ticket` with `PurchaseBuyer::Storefront(actor)` and maps the output to `201`. No storefront purchase use case. | A `PurchaseStorefrontTicketUseCase` wrapping F04's | F04's output and error order are already the contract; a wrapper would only forward. AGENTS.md says the handler only maps to `201`. |
| D5 | Authentication and authorization | List and detail take no extractor (a stale cookie never breaks a public page). Purchase and tickets take `CurrentUser`. The role is checked in the use case (`require_participant`), never in the handler. | `MaybeUser` on public routes | Visitors and every role get the same public answers; AGENTS.md rule 18. |
| D6 | Status of a full page load of an unavailable event (agreed in the F05 interview) | nginx `location ^~ /events/` with `auth_request` to `GET /api/storefront/events/{id}`: `200` serves the SPA, `404` serves the SPA with status `404`, as F03 does for another organizer's event. | SPA always `200`, message only | `curl` and the browser see the same status, and the response never carries event data of a draft (the SPA document is the same for every id). Costs one subrequest per page load and an nginx change. |
| D7 | Card number normalization | The frontend removes whitespace, then requires 16 digits, before posting. The API stays strict: F04's `CardNumber` rejects anything but 16 digits. | Strip spaces in the handler | Normalization is a form convenience (PRD: "spaces are stripped before validation"); the API contract stays one rule. `invalid_request` from the API is mapped to the same card message (F04 A5). |
| D8 | Double submit | `PurchaseForm` keeps a ref set at the first submit (state alone would not stop two clicks in the same tick) plus a `disabled` button; the ref is cleared only when the answer is an error that leaves the form usable. | Disable the button via state only | One ticket per click burst, as the PRD requires, without relying on re-render timing. |
| D9 | The "Compra recebida" banner | `navigate("/my-tickets", { state: { banner: "purchased" } })`; `MyTicketsPage` reads it once into component state and replaces the history entry with `state: null`. | Query parameter | Same pattern as F03's "Evento criado como rascunho": the browser keeps navigation state across reloads, so the banner is cleared on mount and a reload shows none. |
| D10 | Session expired at submit | A `401` from the purchase calls `useAuth().refresh()` and navigates to `/login?next=%2Fevents%2F{id}`; `LoginPage` already brings the user back (`safeNext` accepts the path). | Redirect only | `refresh()` makes the header and `RequireRole` agree with the new state before the redirect. |
| D11 | List size | No pagination: all published events in one answer, all of the buyer's tickets in one answer. | `PageInput`/`PageOutput` | Agreed in the interview: small events, no paging control in the PRD. The queries have no `LIMIT`; if the volume grows, pagination is an additive change. |
| D12 | Seeds and migrations | None. Indexes `events_status_starts_at_idx`, `tickets_event_status_idx` and `tickets_buyer_user_created_idx` already serve the three queries. The `050–059` seed range stays reserved. | Demo events seed | The PRD's walkthrough creates its own events through F03; a seeded published event would show up in every "empty storefront" check. |
| D13 | Sold-out layout on the event page | Seats are shown once: "N vagas disponíveis" while `availableSeats > 0`; at `0` the same place reads "Ingressos esgotados" and no form (or visitor/organizer note) is shown. | Show both a seat line and the notice | "Ingressos esgotados" appears exactly once, for every viewer, in the place of the purchase area. |

**Assumptions (decisions the PRD did not fix, taken in the F05 interview or applied as defaults):**
- A1. "N vagas disponíveis" is written literally for every N, including 1 (PRD text); no pluralization.
- A2. Sold out takes precedence over the viewer's role: a visitor and an organizer also see "Ingressos esgotados" instead of "Entre para comprar" or the organizer note.
- A3. Sign-up from the event page does not carry `?next=`: `SignupPage` (F02) is unchanged and sends a new participant to `/`. Only "Entrar" carries `next=/events/{id}`.
- A4. A published event whose start has passed stays on the storefront (PRD §7: the storefront depends only on publication status).
- A5. Lists are ordered by `starts_at, created_at, id` (events, as the organizer's list) and `created_at DESC, id DESC` (tickets).
- A6. Partner tickets are excluded by the query itself (`channel = 'storefront' AND buyer_user_id = $1`); the e-mail is never compared.
- A7. The detail answer carries only what the page shows: `id, name, startsAt, venue, priceCents, availableSeats`. No capacity, owner or status leaves the public API.
- A8. Any `404` from the detail route renders the same page ("Evento não disponível"), whatever the reason (draft, cancelled, unknown, malformed).
- A9. A `404 event_not_available` at submit is shown as "Este evento não está mais à venda" and removes the form; a `409 sold_out` is shown as "Ingressos esgotados" and removes the form. Neither reloads the page.
- A10. A `403` at submit (the user turned out to be an organizer) and any other failure show the generic message `UNEXPECTED_ERROR` and keep the form; a `403` also calls `refresh()`.
- A11. The existing placeholder test in `App.test.tsx` is updated: the storefront now asks the API, so the test stubs `GET /api/storefront/events` and waits for the empty state.
- A12. No new Rust dependency, no new frontend dependency, no new environment setting. Tests follow F01–F04: co-located unit tests, `#[sqlx::test(migrations = "../../migrations")]` integration tests, in-memory fakes, `waitFor` around location assertions after redirects.
- A13. Parallel wave: F06, F07 and F08 also touch `router.rs`, `main.rs`, `HttpDeps`, `tests/support/mod.rs` and AGENTS.md. F05 appends its own lines (one field group, one `.merge(..)`, one wiring block) and does not reorder existing ones; a textual conflict is resolved by keeping both sides.

## 4. Component Overview

**Backend: domain (`backend/crates/domain/src/storefront/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `storefront/mod.rs` | New | Facade | Private module, named re-exports |
| `storefront/storefront_queries.rs` | New | Read port and read models | `StorefrontEventView { id: EventId, name, starts_at, venue, price_cents, capacity: Capacity, status: EventStatus, occupied: OccupiedSeats }`; `StorefrontTicketView { id: TicketId, code: TicketCode, status: TicketStatus, created_at, event_id: EventId, event_name, event_starts_at, event_venue }`; `StorefrontQueries { list_published() (start order), find_published(&EventId) -> Option, list_tickets_of(UserId) (newest first, storefront channel only) }` |
| `domain/src/lib.rs` | Modified | Facade | `pub mod storefront;` |

**Backend: use cases (`backend/crates/usecase/src/storefront/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `storefront/mod.rs`, `usecase/src/lib.rs` | New / Modified | Facades | `pub mod storefront;` |
| `storefront/list_storefront_events.rs` | New | `ListStorefrontEventsUseCase` | `new(Arc<dyn StorefrontQueries>)`; `execute() -> StorefrontEventsOutput { items: Vec<StorefrontEventOutput> }`. Defines `StorefrontEventOutput { id, name, starts_at, venue, price_cents, available_seats }` (`camelCase`) and its mapping from the view (`OccupiedSeats::available`) |
| `storefront/get_storefront_event.rs` | New | `GetStorefrontEventUseCase` | `execute(GetStorefrontEventInput { event_id }) -> StorefrontEventDetailOutput { event }`; malformed or not published → `TicketError::EventNotAvailable` |
| `storefront/list_my_tickets.rs` | New | `ListMyTicketsUseCase` | `execute(ListMyTicketsInput { actor }) -> MyTicketsOutput { items: Vec<MyTicketOutput> }`; `actor.require_participant()` first. `MyTicketOutput { id, code, status, created_at, event: MyTicketEventOutput { id, name, starts_at, venue } }` |

**Backend: infra and app**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `infra/src/queries/storefront/{mod.rs, storefront_row.rs, pg_storefront_queries.rs, in_memory_storefront_queries.rs}` | New | Read adapters | Row mapping (`StorefrontEventRow`, `StorefrontTicketRow` → read models; stored values that fail to parse → `InvalidStoredValue`). Postgres: SQL of §6. Fake: reads `InMemoryEventRepository::all()` and `InMemoryTicketRepository::all()` and applies the same filters and order |
| `infra/src/http/storefront/{mod.rs, storefront_routes.rs}` | New | Routes | `storefront_routes(deps)` registers the four routes |
| `infra/src/http/storefront/list_storefront_events_handler.rs` | New | `GET /api/storefront/events` | No extractor; `200 Json` |
| `infra/src/http/storefront/get_storefront_event_handler.rs` | New | `GET /api/storefront/events/{event_id}` | `Path<String>`; `200 Json` or `404` through `?` |
| `infra/src/http/storefront/purchase_storefront_ticket_handler.rs` | New | `POST /api/storefront/events/{event_id}/tickets` | Arguments in order `State<Arc<PurchaseTicketUseCase>>`, `CurrentUser`, `Path`, `ApiJson<PurchaseBody { card_number }>`; builds `PurchaseTicketInput` with `PurchaseBuyer::Storefront(actor)`; `(StatusCode::CREATED, Json(output))` |
| `infra/src/http/storefront/list_my_tickets_handler.rs` | New | `GET /api/storefront/tickets` | `CurrentUser`; `200 Json` |
| `infra/src/http/router.rs` | Modified | Deps and routes | `HttpDeps` gains `list_storefront_events`, `get_storefront_event`, `list_my_tickets`; one `.merge(storefront_routes(deps))` |
| `infra/src/http/mod.rs`, `infra/src/queries/mod.rs` | Modified | Facades | New modules |
| `infra/tests/support/mod.rs` | Modified | Test app | Wires `InMemoryStorefrontQueries` and the three use cases |
| `app/src/main.rs` | Modified | Composition | `PgStorefrontQueries`; the three use cases into `HttpDeps` |

**Web server and containers**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `docker/nginx.conf` | Modified | Page status for `/events/{id}` | `map $request_path $public_event_segment` (`/events/<id>` with `[A-Za-z0-9_-]+` and an optional trailing slash, otherwise `invalid`); `location = /_auth/public-event` (internal, `proxy_pass $backend/api/storefront/events/$public_event_segment`, no body); `location ^~ /events/` with `auth_request`, `auth_request_set $event_access $upstream_status` and the refreshed cookie, `error_page 500 =404 @public_event_denied`, `Cache-Control: no-store`, `try_files /index.html =404`; `location @public_event_denied` serves the SPA with `404` only when the captured status is `404`, otherwise `502` (same shape as `@event_denied`) |

**Database**

None: no migration and no seed (D12).

**Frontend (`frontend/src/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `api/storefront.ts` | New | Typed calls | Types `StorefrontEvent { id, name, startsAt, venue, priceCents, availableSeats }`, `TicketStatus`, `MyTicket { id, code, status, createdAt, event: { id, name, startsAt, venue } }`, `PurchasedTicket { ticketId, code, status }`; `listStorefrontEvents()`, `getStorefrontEvent(id)`, `purchaseTicket(eventId, cardNumber)`, `listMyTickets()` (all through `api/client.ts`) |
| `tickets/status.ts` | New | Labels | `ticketStatusLabel(status)`: pendente, confirmado, recusado, cancelado, estornado |
| `tickets/messages.ts` | New | Messages | Constants `CARD_LENGTH_MESSAGE` ("O número do cartão precisa ter 16 dígitos"), `SOLD_OUT_MESSAGE` ("Ingressos esgotados"), `NOT_ON_SALE_MESSAGE` ("Este evento não está mais à venda"), `PURCHASE_RECEIVED_MESSAGE` ("Compra recebida — aguardando confirmação do pagamento"); `purchaseMessageFor(code)` (`invalid_request`, `sold_out`, `event_not_available`, else `UNEXPECTED_ERROR`) |
| `tickets/card.ts` | New | Card normalization | `normalizeCardNumber(raw)` removes whitespace; `isCardNumber(text)` is `^\d{16}$` |
| `storefront/EventCard.tsx` | New | One card | Link to `/events/{id}` on the name; `formatDateTime`, venue, `formatBRL`, "N vagas disponíveis" or "Ingressos esgotados" |
| `storefront/PurchaseForm.tsx` | New | Purchase form | Field "Número do cartão" (`FormField`, `inputMode="numeric"`, `autoComplete="cc-number"`), button "Comprar"; validates with `normalizeCardNumber`/`isCardNumber`; focuses the card input through the form's `elements` on a card error; double-submit guard (D8); outcome callbacks `onSoldOut`, `onNotOnSale`; success navigation (D9); `401` handling (D10) |
| `pages/StorefrontPage.tsx` | Modified | `/` | Heading "Eventos à venda"; loads `listStorefrontEvents()`; cards, or the empty state "Nenhum evento à venda no momento"; generic error alert; `401` is impossible (public) |
| `pages/EventPage.tsx` | New | `/events/:eventId` | Loads the detail; `404` → heading "Evento não disponível" and the link "Voltar para a vitrine"; otherwise name, `formatDateTime`, venue, `formatBRL`, seats (D13) and the purchase area `data-section="purchase"` chosen by `useAuth()` (loading → nothing; visitor → "Entre para comprar" with links "Entrar" (`/login?next=%2Fevents%2F{id}`) and "Criar conta" (`/signup`); organizer → "Compra disponível apenas para participantes"; participant → `PurchaseForm`) |
| `pages/MyTicketsPage.tsx` | Modified | `/my-tickets` | Banner (D9, `role="status"`); loads `listMyTickets()`; one row per ticket with event name, `formatDateTime`, `ticketStatusLabel`, code; empty state "Você ainda não tem ingressos"; `401` → `refresh()` |
| `App.tsx` | Modified | Route table | `{ path: "events/:eventId", element: <EventPage /> }` before `*` |
| `styles.css` | Modified | Styles | Classes for the card list, the sold-out notice and the ticket rows |
| `App.test.tsx` | Modified | Placeholder test | A11 |

**Docs**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `AGENTS.md` | Modified | Conventions | The four storefront routes and their errors; `StorefrontQueries` and the "published events with seats" read; the page guard of `/events/{eventId}` (new pages under `/events/` answer `404` until nginx learns them); frontend modules `api/storefront.ts`, `tickets/*`; storefront ticket statuses vs UI labels |
| `README.md` | Modified | Status and decisions | Status paragraph mentions F05; folder link for F05; decision "404 de verdade em `/events/{id}`" and the card-number rule |

## 5. API Contracts

**Storefront event (`StorefrontEventOutput`):**

| Field | Type | Description |
|---|---|---|
| `id` | `string` | `evt_` + 10 of `[a-z0-9]` |
| `name` | `string` | |
| `startsAt` | `string` | RFC 3339 with `-03:00` |
| `venue` | `string` | |
| `priceCents` | `integer` | Current price in cents |
| `availableSeats` | `integer` | `capacity − (pending + confirmed)`, never negative |

**`GET /api/storefront/events`** (public) → `200`:

```json
{
  "items": [
    {
      "id": "evt_k3m9q2x7ab",
      "name": "Show da Banda X",
      "startsAt": "2030-12-05T21:00:00-03:00",
      "venue": "Bar do Centro",
      "priceCents": 10000,
      "availableSeats": 2
    }
  ]
}
```

Only `published` events, ordered by `startsAt`, then creation, then id. No published event → `{"items":[]}`.

**`GET /api/storefront/events/{eventId}`** (public) → `200 {"event": { …StorefrontEventOutput }}`. Draft, cancelled, unknown or malformed id → `404 {"error":"event_not_available"}`. nginx also asks this route before serving `/events/{eventId}` (§2).

**`POST /api/storefront/events/{eventId}/tickets`** (participant) — body `{ "cardNumber": "4000000000000001" }` (exactly 16 digits, no spaces) → `201`:

```json
{ "ticketId": "tkt_51xq0a9b2c", "code": "K7Q2M9XA", "status": "pending" }
```

**`GET /api/storefront/tickets`** (participant) → `200`:

```json
{
  "items": [
    {
      "id": "tkt_51xq0a9b2c",
      "code": "K7Q2M9XA",
      "status": "pending",
      "createdAt": "2026-12-07T15:04:05-03:00",
      "event": {
        "id": "evt_k3m9q2x7ab",
        "name": "Show da Banda X",
        "startsAt": "2030-12-05T21:00:00-03:00",
        "venue": "Bar do Centro"
      }
    }
  ]
}
```

`status` is the API value (`pending`, `confirmed`, `declined`, `cancelled`, `refunded`); the page maps it to the label. Only the caller's `storefront` tickets, newest first, whatever the event's status.

**Error Codes:**

| Code | Kind → HTTP Status | Route | UI message |
|---|---|---|---|
| `unauthorized` | Unauthorized → 401 | purchase, tickets (no session) | redirect to `/login?next=…` (purchase) / `refresh()` (tickets) |
| `forbidden` | Forbidden → 403 | purchase, tickets (an organizer) | generic |
| `event_not_available` | NotFound → 404 | detail, purchase | "Evento não disponível" (page) / "Este evento não está mais à venda" (submit) |
| `sold_out` | Conflict → 409 | purchase | "Ingressos esgotados" |
| `invalid_request` | Invalid → 422 | purchase (card not 16 digits, missing member, malformed JSON) | "O número do cartão precisa ter 16 dígitos" |
| `not_found` | NotFound → 404 | any unknown route | — |

Precedence on purchase: `401` → `422` (body shape) → `403` → `422` (card) → `404` → `409` (F04's order, after the session check).

## 6. Data Model

No new table, column, constraint, index or migration. The three queries run on what F03 and F04 created.

**Published events with occupied seats** (`list_published`; `find_published` adds `AND e.id = $1`):

```sql
SELECT e.id, e.name, e.starts_at, e.venue, e.capacity, e.price_cents, e.status,
       (SELECT count(*) FROM tickets t
         WHERE t.event_id = e.id AND t.status IN ('pending', 'confirmed')) AS occupied
FROM events e
WHERE e.status = 'published'
ORDER BY e.starts_at, e.created_at, e.id
```

Served by `events_status_starts_at_idx` and `tickets_event_status_idx`.

**The buyer's storefront tickets** (`list_tickets_of`):

```sql
SELECT t.id, t.code, t.status, t.created_at,
       e.id AS event_id, e.name AS event_name, e.starts_at AS event_starts_at, e.venue AS event_venue
FROM tickets t
JOIN events e ON e.id = t.event_id
WHERE t.buyer_user_id = $1 AND t.channel = 'storefront'
ORDER BY t.created_at DESC, t.id DESC
```

Served by `tickets_buyer_user_created_idx`. Partner tickets have `buyer_user_id IS NULL` by `tickets_channel_buyer_check`, so they can never match.

## 7. Testing Strategy

**Test File Structure:**

| Test File | Test Type | Target | Coverage Goal |
|---|---|---|---|
| `usecase/src/storefront/list_storefront_events.rs` (`mod tests`) | Unit (in-memory fakes) | listing | order, available seats, published only |
| `usecase/src/storefront/get_storefront_event.rs` (`mod tests`) | Unit | detail | every unavailable reason |
| `usecase/src/storefront/list_my_tickets.rs` (`mod tests`) | Unit | tickets | role, ownership, channel, order |
| `infra/tests/pg_storefront_queries.rs` | Integration (`#[sqlx::test]`) | the SQL of §6 | filters, order, counts, joins |
| `infra/tests/storefront_http.rs` | Integration (router oneshot, fakes) | the four routes | status codes, bodies, auth order, purchase mapping |
| `frontend/src/tickets/{status,messages,card}.test.ts` | Unit | labels, messages, normalization | every value and boundary |
| `frontend/src/api/storefront.test.ts` | Unit | API calls | paths, methods, body, error propagation |
| `frontend/src/pages/StorefrontPage.test.tsx` | Component | `/` | cards, order of the API answer kept, sold out, empty, error |
| `frontend/src/pages/EventPage.test.tsx` | Component | `/events/:eventId` | not available, per-viewer purchase area, form behavior, error branches |
| `frontend/src/pages/MyTicketsPage.test.tsx` | Component | `/my-tickets` | rows, labels, banner, empty, `401` |
| `frontend/src/App.test.tsx` | Component | route table | updated placeholder test, `events/:eventId` registered |

**Backend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `list_storefront_events_orders_by_start_and_computes_available_seats` (unit) | Two published events (capacity 3 with 1 pending + 1 confirmed; capacity 2 with 2 pending), the later one stored first | Soonest first; `availableSeats` 1 and 0; `startsAt` ends with `-03:00` |
| `list_storefront_events_hides_draft_and_cancelled` (unit) | One draft, one cancelled, one published | Only the published one |
| `get_storefront_event_is_not_available_unless_published` (unit) | Draft, cancelled, unknown id, `not-an-id`; then published | `event_not_available` ×4; then the event with its seats |
| `list_my_tickets_requires_a_participant` (unit) | Organizer actor | `forbidden` |
| `list_my_tickets_lists_only_own_storefront_tickets_newest_first` (unit) | Two participants, a partner ticket with the first one's e-mail, three tickets of the first with growing creation times | Only the first one's three, newest first; no partner ticket |
| `storefront_lists_only_published_events_in_start_order` (PG) | Draft, cancelled, two published with swapped creation order | Two rows by `starts_at` |
| `storefront_counts_pending_and_confirmed_as_occupied` (PG) | One ticket per status on a capacity-5 event | `occupied` = 2 |
| `storefront_find_published_hides_other_statuses` (PG) | Draft, cancelled, unknown id | `None` ×3; published → `Some` |
| `storefront_tickets_are_the_buyers_storefront_tickets_newest_first` (PG) | Buyer's three tickets, another buyer's one, a partner ticket with the buyer's e-mail | Three rows, `created_at` descending, event columns joined |
| `storefront_events_are_public` (HTTP) | Visitor, participant, organizer session; and a stale cookie | `200` with the same items each time |
| `storefront_event_unavailable_is_event_not_available` (HTTP) | Draft, cancelled, unknown, malformed | `404 {"error":"event_not_available"}` ×4 |
| `storefront_purchase_requires_a_session` (HTTP) | No cookie, valid body; no cookie, no body | `401 {"error":"unauthorized"}` both; no ticket in the fake |
| `storefront_purchase_requires_a_participant` (HTTP) | Organizer session | `403 {"error":"forbidden"}`; no ticket |
| `storefront_purchase_returns_201_with_the_ticket` (HTTP) | Participant, card `4000000000000001` | `201`; `{ticketId, code, status:"pending"}`; one `storefront` ticket of that participant |
| `storefront_purchase_maps_errors` (HTTP) | Card `123`; `{}`; draft event; sold-out event | `422 invalid_request` ×2; `404 event_not_available`; `409 sold_out`; no ticket |
| `storefront_tickets_require_a_participant` (HTTP) | No cookie; organizer | `401`; `403` |
| `storefront_tickets_list_has_the_agreed_shape` (HTTP) | One purchased ticket | Item members `id, code, status, createdAt, event{id, name, startsAt, venue}` |

**Frontend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `ticketStatusLabel maps the five statuses` | Each API value | pendente, confirmado, recusado, cancelado, estornado |
| `purchaseMessageFor maps codes` | `invalid_request`, `sold_out`, `event_not_available`, unknown | The four messages; unknown → generic |
| `normalizeCardNumber strips whitespace` / `isCardNumber needs 16 digits` | `4000 0000 0000 0001`, 15, 16, 17 digits, letters | 16 digits only after stripping |
| `storefront api calls use the agreed paths` | The four calls | Paths, methods, body `{cardNumber}`; `ApiError` for a `404` |
| `StorefrontPage lists the cards` | Two events | Name link to `/events/{id}`, `05/12/2030 21:00`, venue, `R$ 100,00`, "2 vagas disponíveis" |
| `StorefrontPage shows Ingressos esgotados when no seat is left` | `availableSeats: 0` | "Ingressos esgotados" and no "vagas disponíveis" in that card |
| `StorefrontPage shows the empty state and the error` | `items: []`; `500` | "Nenhum evento à venda no momento"; generic alert |
| `EventPage shows Evento não disponível on 404` | Detail answers `404` | Heading "Evento não disponível"; no form |
| `EventPage asks visitors to log in` | Visitor | "Entre para comprar"; "Entrar" href `/login?next=%2Fevents%2Fevt_…`; "Criar conta"; no field "Número do cartão" |
| `EventPage tells organizers they cannot buy` | Organizer | "Compra disponível apenas para participantes"; no form |
| `EventPage replaces the form with Ingressos esgotados` | Participant, `availableSeats: 0` | The notice once; no form |
| `EventPage buys a ticket and goes to Meus ingressos` | Participant, card with spaces | `POST …/tickets` body `{cardNumber:"4000000000000001"}`; waits for location `/my-tickets`; banner shown |
| `EventPage rejects a card that is not 16 digits` | `123`, 17 digits | Message; no request; the card input has focus |
| `EventPage ignores a second click` | Two clicks before the answer | One `POST` |
| `EventPage answers sold_out, event_not_available and 401` | `409`, `404`, `401` | "Ingressos esgotados" and no form; "Este evento não está mais à venda" and no form; location `/login?next=%2Fevents%2F…` |
| `MyTicketsPage lists tickets with labels and codes` | Two tickets | Event name, date, label, code per row, in the answer's order |
| `MyTicketsPage shows the five labels` | One ticket per status | pendente, confirmado, recusado, cancelado, estornado |
| `MyTicketsPage shows the banner once` | Navigation state `purchased` | Banner; history state cleared |
| `MyTicketsPage shows the empty state` | `items: []` | "Você ainda não tem ingressos" |

**End-to-end checks** run against the live stack with `curl` (cookie jars), a browser, `psql` and the F03 organizer API, as described in `contract.md`. nginx's page status for `/events/{id}` has no automated test in the gates; it is verified on the live stack.
