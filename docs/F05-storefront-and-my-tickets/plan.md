# Implementation Plan: Storefront and My Tickets

**Prerequisites:**
- F02 Accounts and Access implemented: `CurrentUser`, `Actor::require_participant()`, `useAuth()`, `RequireRole`, `safeNext`, the nginx guard of `/my-tickets`.
- F03 Event Management implemented: the `events` table and its status index, `EventId`, the shared formatters, the nginx per-event guard to copy the shape from.
- F04 Ticketing Core implemented: `HttpDeps.purchase_ticket`, the `tickets` table and indexes, `OccupiedSeats`, the ticket value objects and `TicketError`.
- No new Rust dependency, no new frontend dependency and no new environment setting.
- Run `ironclad:clean-arch` before the structural backend changes (CLAUDE.md).

### Stage 1: Storefront reads (backend)

**1. Storefront domain** - Create the read-only `storefront` feature in the domain: the read models for a published event with its occupied seats and for a buyer's ticket with its event, and the queries port that lists published events, finds one, and lists a buyer's storefront tickets (spec §3 D1, D3, D11; §4 domain table).

**2. Storefront queries** - Implement the Postgres queries and the in-memory fake behind the port, with the row mapping. The queries filter, join and order as the spec's SQL describes and need no migration (spec §6; §4 infra table; A5, A6).

**3. Storefront use cases** - Implement the three use cases: list published events with their available seats, get one published event (unavailable for anything else), and list the participant's own tickets after the role check. Their outputs are the DTOs of the API contract (spec §2 read sequence; §3 D3, D5; §5).

### Stage 2: HTTP routes and wiring

**4. Storefront routes** - Add one handler per route under `/api/storefront`: the two public reads, the purchase that maps F04's use case to `201` after the session check, and the participant's tickets (spec §2 purchase sequence; §3 D2, D4, D5; §5).

**5. Registration and wiring** - Register the new use cases in the HTTP dependencies, add the route merge, wire the Postgres adapters in the composition root, and extend the shared HTTP test assembly with the fake (spec §4 infra table; A13).

### Stage 3: Page status for event URLs

**6. Event page guard in nginx** - Make a full load of an event's public URL answer with the app and a real `404` when the event is not on sale, using a subrequest to the public detail route, and keep every other path under `/events/` a `404` (spec §2 page load table; §3 D6; §4 nginx table).

### Stage 4: Frontend

**7. API client, labels and messages** - Add the typed storefront API calls, the ticket status labels, the purchase message table and the card-number normalization (spec §4 frontend table; §3 D7).

**8. Storefront page** - Replace the placeholder with the live list of event cards, including the sold-out and empty states and the error state (spec §4 `StorefrontPage`, `EventCard`; A1, A4).

**9. Event page and purchase form** - Add the event page and its route. It shows the event, handles the unavailable event, and chooses the purchase area by who is looking. The form validates the card, guards against double submit, and handles each purchase outcome, including the redirect with the banner and the login redirect on an expired session (spec §2 purchase flow; §3 D7–D10, D13; A2, A3, A8–A10).

**10. My tickets page** - Replace the placeholder with the participant's ticket list showing event, date, status label and code, the one-time banner, and the empty state (spec §3 D9; §4 `MyTicketsPage`).

### Stage 5: Documentation

**11. AGENTS.md and README** - Document the storefront routes, errors and read port for the wave-5 features, the `/events/{eventId}` page guard rule, and the new frontend modules. Update the README status and folder link, and add the decisions on the real `404` and the card-number rule (spec §4 docs table).
