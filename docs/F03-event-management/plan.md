# Implementation Plan: Event Management

**Prerequisites:**
- F02 Accounts and Access implemented: seeded organizers A and B, the `CurrentUser` extractor and `Actor::require_organizer()`, the `ClockGateway`, the nginx organizer guard, `RequireRole`, `useAuth()` and the shared frontend modules.
- No new Rust dependency: `uuid`, `chrono`, `async-trait`, `sqlx` and `tokio` are already in the workspace.
- No new environment setting and no new frontend dependency.
- Run `ironclad:clean-arch` before the structural backend changes (CLAUDE.md).

### Stage 1: Shared building blocks and the event domain

**1. Shared ids, pagination and Unit of Work** - Extend the shared id module with a prefixed public id type, and add the shared pagination input and output and the Unit of Work and transaction ports agreed for this feature (spec §3 D1, D2, D9; §4 shared table).

**2. Event domain** - Create the `event` feature in the domain: the event aggregate with its lifecycle transitions and ownership check, the value objects for name, start, venue, capacity, price, status and the grouped details, the event error type, and the repository and queries ports with their read models (spec §3 D4–D8; §4 domain table; §5 field codes).

**3. Schema migration** - Add the migration that creates the events table with its constraints and indexes (spec §6).

**4. Persistence adapters** - Implement the Postgres and in-memory Unit of Work, the Postgres and in-memory event repositories with the locking read, and the Postgres and in-memory event queries with owner filtering, ordering and paging (spec §3 D2, D3, D9; §4 infra table; A10).

### Stage 2: Use cases and HTTP API

**5. Event use cases** - Implement create, edit, publish, cancel, get-owned and list-owned as one use case each. Every write locks the event inside a transaction and checks the role, ownership and status rules in the agreed order, leaving a clear place for F04's capacity check and cancellation cascade (spec §2 write sequence; §3 D3, D4, D7).

**6. Event routes and wiring** - Add the six handlers and their routes under `/api/organizer/events`, register the use cases in the HTTP dependencies and the router, wire the Postgres adapters in the composition root, and extend the shared HTTP test assembly with the event fakes (spec §5; §4 infra table).

### Stage 3: Page guard and frontend

**7. Per-event page guard** - Guard full page loads of management URLs with a per-event access subrequest: redirect visitors to login, keep 403 for participants, serve the app with a real 404 when the event is unknown or belongs to another organizer, and keep the generic guard for the create page (spec §2 page guard table; §3 D10).

**8. Event API client, messages and formatters** - Add the typed event API calls, the code-to-message table, the status labels, and the date-input and price-input helpers in the shared formatters (spec §4 frontend table; §5 messages; §3 D8).

**9. List and create pages** - Replace the "Meus eventos" placeholder with the organizer's event table, its empty state and its pager, add the create page with the shared event form, and register both routes (spec §4 frontend table; A3, A4).

**10. Management page** - Add the management page with its header, banners, prefilled edit form, publish action, cancel action behind a confirmation dialog, the cancelled-state note, the not-found state, and the check-in and dashboard areas that F07 and F08 will fill in (spec §3 D11, D12; A4, A5, A8).

### Stage 4: Documentation

**11. AGENTS.md and README** - Document in AGENTS.md how writes use the Unit of Work and the per-event lock, the prefixed id type, the per-event page guard and the event error codes, and add the two decisions to the README (spec §4 proxy and docs table).
