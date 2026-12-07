# Implementation Plan: Ticketing Core

**Prerequisites:**
- F03 Event Management implemented: the `events` table, `EventRepository::find_by_id_for_update`, the Unit of Work, and the marked extension points in `EditEventUseCase` and `CancelEventUseCase`.
- F02 `Actor::require_participant()`, `Email`, `UserId` and `ClockGateway`.
- No new Rust dependency: `uuid`, `chrono`, `getrandom`, `async-trait`, `sqlx`, `tokio` and `tracing` are already in the workspace.
- No new environment setting and no new frontend dependency.
- Run `ironclad:clean-arch` before the structural backend changes (CLAUDE.md).

### Stage 1: Ticket domain and schema

**1. Error parameters** - Let the shared application error carry named numeric parameters alongside its code and fields, and have the HTTP error mapper put them in the response body. Every existing error body stays the same (spec §3 D8).

**2. Ticket domain** - Create the `ticket` feature in the domain: the ticket aggregate with its purchase, payment-answer, cancellation-settlement and check-in operations, the payment-attempt aggregate, the value objects and error type of the feature, and the gateway, repository and queries ports (spec §3 D2–D10, A1–A4, A10; §4 domain table; §5 error codes).

**3. Schema migration** - Add the migration that creates the tickets and payment-attempts tables with their constraints and indexes (spec §6).

### Stage 2: Adapters

**4. Ticket persistence** - Implement the Postgres and in-memory ticket repositories, payment-attempt repositories and ticket queries. This includes the occupied-seat count, the locking reads, the save that reports a code collision without aborting the transaction, and the worker's skip-locked claim (spec §3 D2, D4; §4 infra table; §6 key statements).

**5. Simulated payment gateway** - Implement the simulated gateway with the card-ending table and a time scale, plus a fixed gateway for unit tests (spec §3 D3, D11).

### Stage 3: Use cases

**6. Purchase** - Implement the purchase use case. It checks the role and input shape, locks the event, counts occupied seats, creates the pending ticket with its price snapshot, schedules the payment and persists both, re-issuing the code on collision. The output shape is the one F06 returns (spec §2 purchase sequence; §3 D1, D2, D10; §5).

**7. Payment answers** - Implement the use case that claims due payment attempts one transaction at a time and applies each answer as a transition out of pending only, reporting ignored answers (spec §2 answer sequence; §3 D5, D6).

**8. Event use case extensions** - Extend F03's event use cases so that the capacity edit is checked against the occupied seats, cancellation settles every active ticket of the event in its own transaction, and every single-event output carries occupied and available seats (spec §2 cancellation and capacity edit; §3 D7, D9; A6, A12).

### Stage 4: Worker, wiring and frontend

**9. Worker and composition root** - Add the background loop that runs the payment-answers use case on a short interval and logs ignored answers, and spawn it from the composition root with the server's shutdown signal. Wire the new repositories, queries, gateway and use cases, register the purchase use case in the HTTP dependencies for F05 and F06, enlarge the database pool, and extend the in-memory test assembly (spec §3 D5, A7–A9, A12).

**10. Capacity message in the edit form** - Teach the shared API client to keep the numeric parameters of an error. Map the new capacity code to its pt-BR message with the number of occupied seats, show it next to the capacity field of the event form, and add the seat members to the event type (spec §4 frontend table; §3 D8).

### Stage 5: Documentation

**11. AGENTS.md and README** - Document in AGENTS.md how F05 and F06 call the purchase operation, the seat rule, the check-in marking for F07, the worker, error parameters and the ticket error codes. Add to the README decisions how R07 is guaranteed under concurrency and how the asynchronous gateway answer is implemented (spec §4 docs table).
