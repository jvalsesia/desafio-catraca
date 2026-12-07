# Spec: Ticketing Core

## 1. Technical Overview

**What.** Add tickets, seat occupancy and the simulated payment gateway to Catraca. F04 is the single ledger that the storefront (F05), the partner API (F06), check-in (F07) and the dashboard (F08) read and write through.
- A `tickets` table (public id `tkt_` + 10 lowercase alphanumerics, 8-character code, status `pending` / `confirmed` / `declined` / `cancelled` / `refunded`, check-in flag, price paid in cents, channel and buyer) and a `payment_attempts` table (last 4 card digits, the scheduled decision, its due time and the applied outcome).
- A rich `Ticket` aggregate with the guarded transitions of R08 and R11 and the check-in marking, plus a `PaymentAttempt` aggregate, and value objects for the code, the card number, the buyer, the channel, the status and the occupied seats.
- `PurchaseTicketUseCase`: one ticket per call, created `pending` under the event's row lock (`SELECT … FOR UPDATE`, the same lock F03 takes). The seat count and the insert happen in one transaction, so occupied seats can never exceed capacity (R05, R06, R07). The response never waits for the gateway.
- `ApplyPaymentAnswersUseCase` and a background worker in the API process. Every 500 ms the worker claims due payment attempts (`FOR UPDATE SKIP LOCKED`) and applies each one as a transition out of `pending` only (R08, R11). Attempts that were due while the process was down are applied on its first tick (AC14).
- The two F03 extension points: `EditEventUseCase` rejects a capacity below the occupied seats under the lock (R03), and `CancelEventUseCase` settles every ticket of the event in the cancellation transaction (R11).
- Seat numbers on the organizer event API (`occupiedSeats`, `availableSeats`), and a numeric parameter in the error envelope so the edit form can show "A lotação não pode ser menor que as vagas ocupadas (N)".

**Why.** The first attempt oversold because the capacity check and the insert were not atomic. It also reverted refunds because late gateway answers were applied unconditionally. Both problems are database-level concurrency problems:
- serializing every seat-changing write of one event on its row gives the capacity guarantee whatever the number of processes;
- making every gateway answer a conditional transition out of `pending` makes cancellation final.

F05–F08 then only have to call one purchase operation and read one table.

**Scope.**

**Included:**
- Ticket and payment-attempt schema, domain, repositories, queries and in-memory fakes.
- Purchase operation with the error order `invalid_request` → `event_not_available` → `sold_out` (after the storefront role check), the price snapshot, code generation with up to 5 re-issues on collision, and the channel/buyer rules.
- Seat rules (R05): occupied = `pending` + `confirmed`; available = capacity − occupied, or 0 for a cancelled event.
- Simulated payment gateway (card endings `0001`–`0004` and others), with a time scale that only tests change.
- Background worker applying due answers at least once per second, surviving restarts, logging ignored answers at info level.
- Capacity-edit check (R03) and cancellation cascade (R11) inside F03's use cases and transactions.
- Check-in marking operation on the ticket (conditional, single winner) for F07.
- `occupiedSeats` / `availableSeats` on the organizer event output; envelope parameter `occupiedSeats` on the capacity error; the pt-BR message with N in the F03 edit form.
- `purchase_ticket` registered in `HttpDeps` and wired in the composition root, so that F05 and F06 add only their routes (Preparation Pattern for wave 5).
- Automated tests, including the 30 × 5 concurrency burst over 10 fresh events inside the gates command.
- AGENTS.md and README updates (R07 guarantee, asynchronous gateway, ticket conventions).

**Input contracts (Consumes):**
- F03 event records: `EventRepository::find_by_id_for_update` (lock), `Event::is_published()`, `status()`, `capacity()`, `price()`, `id()`.
- F03 capacity edit flow: `EditEventUseCase`, at the marked point between `event.edit` and `save`.
- F03 cancellation transition: `CancelEventUseCase`, at the marked point between `event.cancel` and `commit`.
- F03 `UnitOfWork` / `Transaction` and `PgTransaction::connection` / `InMemoryTransaction::check`.
- F02 `Actor` (`require_participant`), `UserId`, `Email` value object (partner buyer e-mail) and `ClockGateway`.

**Output contracts (Provides):**
- `PurchaseTicketUseCase` (`usecase::ticket::purchase_ticket`): input `{ event_id, card_number, buyer: Storefront(Actor) | Partner { buyer_email } }`, output `{ ticketId, code, status: "pending" }`; errors `forbidden` (storefront non-participant), `invalid_request`, `event_not_available`, `sold_out`. Used by F05 and F06.
- `tickets` records and `TicketQueries::find_by_id` → `TicketView` (id, code, event id, status, checkedIn, checked-in time, price paid, channel, buyer user id or e-mail, created time). Used by F05, F06, F07, F08.
- Seat availability: `OccupiedSeats` (`domain::ticket`) with `available(capacity, event status)`, `TicketQueries::occupied_seats(event_id)` and `TicketRepository::occupied_seats(tx, event_id)`. Listing queries in F05/F06/F08 reproduce the same SQL rule (`status IN ('pending','confirmed')`; 0 when the event is cancelled). Used by F05, F06, F08.
- Check-in marking: `TicketRepository::find_by_code_for_update(tx, code)` + `Ticket::check_in(now)` (`Ok` only for a `confirmed`, not-yet-checked-in ticket; `TicketError::NotConfirmed` / `AlreadyCheckedIn` otherwise) + `save`, under the ticket's row lock. Used by F07.

**Deferred / not in F04:**
- Storefront purchase route and pages (F05), partner routes and API key (F06), the check-in use case with its message precedence (F07), dashboard numbers (F08).
- A configurable worker interval, a separate worker process, real gateways (PRD §7).

**PRD traceability.**

| PRD block (F04) | Spec destination |
|---|---|
| Consumes (event records, capacity edit flow, cancellation transition) | §1 Input contracts; §2 write sequences; §4 modified F03 use cases |
| Provides (purchase operation, ticket records, seat availability, check-in marking) | §1 Output contracts; §3 D1–D4, D9; §4 domain and use cases |
| Capabilities (seat rules, purchase, validation order, concurrency, capacity edits, price snapshot, code, gateway, async answers, guarded transitions, cascade, check-in flag, test timing) | §3 D1–D12; §4; §6 |
| Experience (no screen; capacity message in F03's edit form; verified by suite and DB) | §3 D8; §4 frontend; §7 |
| Error Handling (race for last seat, late answers, restart, code collision, capacity vs purchase race) | §3 D2, D5, D6, D7, D10; §5 error codes |

## 2. Architecture Impact

```mermaid
graph TD
    F05["F05 storefront handler (later)"] --> PU["PurchaseTicketUseCase"]
    F06["F06 partner handler (later)"] --> PU
    ORG["F03 organizer handlers"] --> ED["EditEventUseCase"]
    ORG --> CA["CancelEventUseCase"]
    ORG --> GE["GetOwnedEventUseCase"]
    PU --> UOW["UnitOfWork"]
    PU --> ER["EventRepository: FOR UPDATE"]
    PU --> TR["TicketRepository"]
    PU --> AR["PaymentAttemptRepository"]
    PU --> GW["PaymentGateway: simulated"]
    ED --> TR
    CA --> TR
    GE --> TQ["TicketQueries"]
    W["payment answer worker: every 500 ms"] --> AP["ApplyPaymentAnswersUseCase"]
    AP --> AR
    AP --> TR
    TR --> DB[("db: tickets, payment_attempts")]
    AR --> DB
    TQ --> DB
    ER --> DB
```

**Purchase sequence** (one transaction):
1. Storefront only: `actor.require_participant()` (`403 forbidden`).
2. `CardNumber::create(raw)`; partner only: `Email::create(raw)`. Any failure is `invalid_request`, before any lookup.
3. `EventId::parse` (a malformed id is `event_not_available`), then `uow.begin()`.
4. `event_repo.find_by_id_for_update(tx, id)` locks the event row. This is the same lock that edit, publish and cancel take, so purchases, capacity edits and the cascade of one event run one at a time.
5. `ticket_repo.occupied_seats(tx, event_id)` counts `pending` + `confirmed` tickets.
6. `Ticket::create(&event, &occupied, buyer, now)` checks that the event exists and is published (`event_not_available`) and that a seat is free (`sold_out`). It snapshots `event.price()`, generates the id and the code, and sets `pending`.
7. `gateway.schedule(&card, now)` returns `{ decision, due_at }`, and `PaymentAttempt::create(ticket_id, card.last4(), scheduled, now)` builds the attempt.
8. `ticket_repo.save(tx, &ticket)`. On `TicketError::CodeTaken` the use case calls `ticket.reissue_code()` and saves again in the same transaction, up to 5 attempts in total; after that it returns an internal error and the transaction is dropped (rolled back).
9. `attempt_repo.save(tx, &attempt)`, `tx.commit()`, then `{ ticketId, code, status: "pending" }`.

**Answer sequence** (worker tick, one transaction per attempt):
1. `begin()`, then `attempt_repo.claim_next_due(tx, now)`: `… WHERE applied_at IS NULL AND due_at <= $now ORDER BY due_at LIMIT 1 FOR UPDATE SKIP LOCKED`. If nothing is due, the tick ends.
2. `ticket_repo.find_by_id_for_update(tx, ticket_id)`, then `ticket.apply_payment(decision, now)`:
   - `pending` + approve → `confirmed`;
   - `pending` + decline → `declined`, which frees the seat;
   - any other status → `Ignored`, and nothing changes.
3. If the ticket changed, `ticket_repo.save`. Then `attempt.mark_applied(outcome, now)`, `attempt_repo.save`, `commit`.
4. The tick repeats until nothing is due, up to 100 attempts per tick. The worker logs each `Ignored` at info level with the ticket id.

**Cancellation sequence** (extends F03, same transaction):
1. Lock the event, then `event.cancel(now)`.
2. `ticket_repo.find_active_for_update(tx, event_id)` locks the event's `pending` and `confirmed` tickets in id order.
3. For each ticket, `settle_for_cancelled_event(now)`: `confirmed` → `refunded`, `pending` → `cancelled`. Then save it.
4. Save the event and commit.

A gateway answer racing this cascade waits on the ticket row. Once the cascade commits, the worker sees a status other than `pending` and ignores the answer.

**Capacity edit** (extends F03): after `event.edit(details, now)`, `ticket_repo.occupied_seats(tx, id)` and `occupied.check_capacity(event.capacity())`. A failure returns `422 validation_failed` with `fields.capacity = capacity_below_occupied` and `occupiedSeats`. If nothing fails, save and commit.

**Lock order and deadlock freedom:**
- purchase, edit, publish and cancel take the event row first;
- cancel then takes ticket rows in id order;
- the worker takes one attempt row and then that one ticket row, and never the event row.

No two transactions acquire the same pair of rows in opposite orders.

**Occupancy invariant:** occupied seats only grow through purchases, and purchases are serialized on the event row. Confirmations do not change occupancy. Declines, cancellations and refunds only shrink it, so a decline racing a capacity edit can only make the check stricter, never looser.

**Affected components:**
- Backend:
  - the new `ticket` feature in `domain`, `usecase` and `infra/{repository,queries}`;
  - the gateway adapters;
  - `infra/src/worker/`;
  - the shared `errors.rs`;
  - F03's edit, publish, cancel and get-owned use cases and `EventOutput`;
  - `router.rs` (`HttpDeps`), `error.rs` (params) and `main.rs` (wiring, worker, pool size).
- Database: one migration.
- Frontend: the client's `ApiError.params`, event messages with N, the event type and form.
- Docs: AGENTS.md, README.

## 3. Technical Decisions

| # | Decision | Chosen Approach | Alternative Considered | Trade-off |
|---|---|---|---|---|
| D1 | Capacity under concurrency (R07) | Purchase locks the event row (`FOR UPDATE`, F03's lock) and counts `pending` + `confirmed` tickets in the same transaction before inserting. | Atomic conditional `UPDATE events SET sold = sold + 1 WHERE sold < capacity` counter | One extra `COUNT` under the lock, indexed by `(event_id, status)`. In return there is no denormalized counter to keep in sync on decline, cancel or refund, and the capacity edit and the cascade share the same lock for free. |
| D2 | Ticket code collision | `TicketRepository::save` runs `UPDATE … WHERE id` and, when no row exists, `INSERT … ON CONFLICT DO NOTHING`. Zero rows inserted means `TicketError::CodeTaken`. The transaction stays usable, so the use case calls `reissue_code()` and retries, 5 attempts in total. | Catching the unique violation (`23505`), which aborts the PostgreSQL transaction | Two statements on the insert path. In return the retry needs no savepoint and no new transaction, and the event lock is held throughout. |
| D3 | Gateway port | `PaymentGateway: Send + Sync { fn schedule(&self, card: &CardNumber, now) -> ScheduledPayment }` in `domain/ticket/payment_gateway.rs`. `SimulatedPaymentGateway` (infra) picks the decision and a uniformly random delay from the last 4 digits (`0001` approve 2–5 s, `0002` decline 2–5 s, `0003` approve 30–40 s, `0004` decline 30–40 s, other decline 2–5 s), multiplied by its `time_scale`. Randomness comes from `getrandom`. | Calling a fake HTTP gateway and waiting | The "answer" is decided at purchase time and persisted, which is exactly what the PRD allows ("only the last 4 digits and the scheduled decision are persisted"). |
| D4 | Persisted attempts | A separate `payment_attempts` table, one row per ticket, holding `card_last4`, `decision`, `due_at`, `applied_at` and `outcome` (`confirmed` / `declined` / `ignored`). | Columns on `tickets` | One more aggregate and table. In return a late answer for a cancelled ticket is still recorded as `ignored`, which makes the R11 evidence observable in the database. |
| D5 | Worker | `infra/src/worker/payment_answer_worker.rs`: `run_payment_answer_worker(use_case, interval, shutdown)` loops on a `tokio::time::interval` of 500 ms (missed ticks are skipped). It calls `ApplyPaymentAnswersUseCase::execute` (up to 100 attempts per tick), logs ignored answers at info and errors at warn, and stops on the shutdown signal. `app/main.rs` spawns it next to the HTTP server and shares the shutdown signal. | A separate container; per-ticket `tokio::sleep` timers | One process to start. `SKIP LOCKED` keeps it correct even with several API replicas. Timers would be lost on restart; polling the table is what makes AC14 hold. |
| D6 | Guarded transitions | `Ticket::apply_payment(decision, now) -> PaymentOutcome` changes the ticket only from `pending`; otherwise it returns `Ignored`. The worker holds the ticket row lock (`FOR UPDATE`) while applying. | A conditional SQL `UPDATE … WHERE status = 'pending'` | The rule lives in the entity (rule 6), and the row lock gives the same atomicity as the conditional update. |
| D7 | Cascade | Entity-driven: lock the event's `pending` / `confirmed` tickets in id order, apply `settle_for_cancelled_event`, save each, all in the cancellation transaction. | One bulk `UPDATE … CASE status` | O(n) statements for n tickets (n ≤ capacity ≤ 100 000; small events in practice). In return the transition rule stays in the domain and everything finishes in the same commit as the cancellation, well within 10 s. |
| D8 | Capacity error with N (agreed in the F04 interview) | `TicketError::CapacityBelowOccupied { occupied }` → `AppError::validation([("capacity", "capacity_below_occupied")]).with_param("occupiedSeats", occupied)`. `AppError` gains `params: Vec<(&'static str, i64)>`, and `error.rs` flattens them into the body: `{"error":"validation_failed","fields":{"capacity":"capacity_below_occupied"},"occupiedSeats":3}`. The frontend's `ApiError` gains `params`, and the event messages interpolate N. | `409` with a top-level code; re-reading the event | The message appears next to the Lotação field like every other field error, and the N is the one counted under the lock. No existing error body changes (params are empty everywhere else). |
| D9 | Seats on the organizer API (agreed in the F04 interview) | `EventOutput` gains `occupiedSeats` and `availableSeats`, built from `OccupiedSeats`. Edit and cancel compute them inside their transaction; publish reads them through `ticket_repo.occupied_seats(tx, id)`; create uses `OccupiedSeats::none()`; get uses `TicketQueries::occupied_seats`. The organizer list (`EventSummary`) is unchanged. | Seats only behind a port for F05/F06/F08 | Two more members in the event body (F03's contract asserts members, not the exact set, for single events). AC02 and AC06 become observable over HTTP on the live stack, and F08 finds the numbers ready. |
| D10 | Purchase validation order | Storefront role → card and e-mail shape (`invalid_request`, no field detail, so the partner body is exactly `{"error":"invalid_request"}`) → event id → lock → existence and `published` (`event_not_available`) → free seat (`sold_out`). | Validating after the lookup | Matches the PRD order. The partner gets `422` even on an unknown event. |
| D11 | Test-only gateway timing | No environment variable. Tests construct `SimulatedPaymentGateway::with_time_scale(0.1)` (or `FixedPaymentGateway`) directly. Production always uses `SimulatedPaymentGateway::new()` (scale 1.0). | A `GATEWAY_TIME_SCALE` setting read in `config.rs` | Nothing that the start command could set by mistake. The evaluator always gets the PRD delays. |
| D12 | Verification surface (agreed in the F04 interview) | Purchase, concurrency, gateway, answer and check-in behavior is verified by named backend integration tests (`#[sqlx::test]`, real PostgreSQL) run by `./scripts/gates.sh`. The capacity edit, the seat numbers, the worker, restart survival and the cascade are also verified on the live stack, through F03's HTTP API and `psql`, with tickets inserted as starting state. | A purchase CLI subcommand; a test-only HTTP route | F04 has no purchase route of its own until F05/F06. This adds no production surface. |

**Assumptions (decisions the PRD did not fix, taken in the F04 interview or applied as defaults):**
- A1. The ticket code alphabet is `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (31 characters). `TicketCode::generate()` writes the random bits of a v4 UUID in base 31, 8 characters. `TicketCode::create(raw)` is strict (exactly 8 alphabet characters); F07 trims and uppercases before calling it.
- A2. `TicketId = PrefixedId<Ticket>` with `impl IdPrefix for Ticket { PREFIX = "tkt_" }`, stored as `TEXT`.
- A3. `CardNumber` never implements `Display`, its `Debug` prints only `****<last4>`, and it is never stored or logged. `card_last4` is the only card data persisted.
- A4. Partner buyer e-mails reuse F02's `Email` value object (format, ≤ 254, lowercased). A partner purchase stores `buyer_email` and no user id. A storefront purchase stores `buyer_user_id` and no e-mail.
- A5. `invalid_request` from the purchase operation carries no `fields`. F05 checks the card length client-side and maps `invalid_request` to "O número do cartão precisa ter 16 dígitos".
- A6. Error precedence on edit is unchanged from F03, with one more step: `401` → `403` → `404` → `409 event_cancelled` → `422` field errors → `422 capacity_below_occupied` → save. `capacity_below_occupied` is reported only when every field is otherwise valid.
- A7. The worker interval is 500 ms and the batch size 100, both constants in `main.rs`. An attempt is applied at most about 0.5 s after its due time while the API is up, well within "due time + 5 s".
- A8. The database pool goes from 10 to 20 connections. Concurrent purchases of one event hold a connection while they wait for the lock, and the 30-request burst must stay within the 3 s acquire timeout.
- A9. `HttpDeps` gains `purchase_ticket: Arc<PurchaseTicketUseCase>` now, so that F05 and F06 (built in parallel) only add their routes and avoid a merge conflict on the struct and the wiring.
- A10. The ticket's `checked_in` flag has a `checked_in_at` timestamp. A ticket checked in and later refunded keeps both, so the database allows `checked_in` on `confirmed` or `refunded`.
- A11. No F04 seed file; the `040–049` range stays reserved. Evaluators create events through F03's API and insert tickets with `psql` (contract Configuration).
- A12. `PublishEventUseCase` and `CancelEventUseCase` gain a `TicketRepository` dependency, and `GetOwnedEventUseCase` gains `TicketQueries`. The in-memory test assembly (`infra/tests/support`) wires the ticket fakes.
- A13. Tests follow F01–F03 conventions: co-located unit tests, `#[sqlx::test(migrations = "../../migrations")]` integration tests in `infra/tests/`, in-memory fakes, `FixedClockGateway::advance` to move time.

## 4. Component Overview

**Backend: shared (`backend/crates/domain/src/shared/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `shared/errors.rs` | Modified | Error parameters | `params: Vec<(&'static str, i64)>`; `with_param(name, value) -> Self`; `params()` (D8) |

**Backend: domain (`backend/crates/domain/src/ticket/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `ticket/mod.rs` | New | Facade | Private modules, named re-exports |
| `ticket/ticket_entity.rs` | New | `Ticket` aggregate, `TicketId` | `create(&Event, &OccupiedSeats, Buyer, now)` checks published (`EventNotAvailable`) and a free seat (`SoldOut`), snapshots the price, generates id and code, sets `pending`. `restore(..)`; `reissue_code()`; `apply_payment(PaymentDecision, now) -> PaymentOutcome`; `settle_for_cancelled_event(now) -> bool`; `check_in(now) -> Result<(), TicketError>`; `occupies_seat()`; getters; `impl IdPrefix for Ticket` |
| `ticket/payment_attempt_entity.rs` | New | `PaymentAttempt` | `create(ticket_id, CardLast4, ScheduledPayment, now)`; `restore(..)`; `mark_applied(PaymentOutcome, now)`; `is_applied()`; getters |
| `ticket/ticket_code_vo.rs` | New | `TicketCode` | `generate()`; `create(&str)` strict (A1); `from_trusted`; `as_str()` |
| `ticket/ticket_status_vo.rs` | New | `TicketStatus` | Five states; `create(&str)`; `as_str()`; `occupies_seat()` (`pending`, `confirmed`) |
| `ticket/sales_channel_vo.rs` | New | `SalesChannel` | `Storefront`, `Partner`; `create(&str)`; `as_str()` |
| `ticket/buyer_vo.rs` | New | `Buyer` | `Participant(UserId)` / `Partner(Email)`; `create(channel, Option<UserId>, Option<Email>)` checks coherence (rehydration); `channel()` |
| `ticket/card_number_vo.rs` | New | `CardNumber` | `create(&str)`: `^\d{16}$`, else `InvalidRequest`; `last4() -> CardLast4`; masked `Debug` (A3) |
| `ticket/card_last4_vo.rs` | New | `CardLast4` | `create(&str)` 4 digits; `from_trusted`; `as_str()` |
| `ticket/payment_decision_vo.rs` | New | `PaymentDecision` | `Approve`, `Decline`; `create(&str)`; `as_str()` |
| `ticket/payment_outcome_vo.rs` | New | `PaymentOutcome` | `Confirmed`, `Declined`, `Ignored`; `create(&str)`; `as_str()` |
| `ticket/occupied_seats_vo.rs` | New | `OccupiedSeats` (R05, R07, R03) | `create(i64)` ≥ 0; `none()`; `value()`; `check_free_seat(Capacity) -> Result<(), TicketError::SoldOut>`; `check_capacity(Capacity) -> Result<(), TicketError::CapacityBelowOccupied>`; `available(Capacity, EventStatus) -> i64` (0 when cancelled) |
| `ticket/payment_gateway.rs` | New | Port | `PaymentGateway::schedule(&CardNumber, now) -> ScheduledPayment { decision, due_at }` |
| `ticket/ticket_repository.rs` | New | Write port | `find_by_id`, `find_by_id_for_update(tx, id)`, `find_by_code_for_update(tx, &TicketCode)`, `find_active_for_update(tx, &EventId) -> Vec<Ticket>` (id order), `occupied_seats(tx, &EventId) -> OccupiedSeats`, `save(tx, &Ticket)` (`CodeTaken` on code collision, D2), `delete(tx, id)` |
| `ticket/payment_attempt_repository.rs` | New | Write port | `find_by_id(&TicketId)`, `claim_next_due(tx, now) -> Option<PaymentAttempt>` (`SKIP LOCKED`), `save(tx, &PaymentAttempt)` (upsert), `delete(tx, id)` |
| `ticket/ticket_queries.rs` | New | Read port + read model | `occupied_seats(&EventId) -> OccupiedSeats`; `find_by_id(&TicketId) -> Option<TicketView>`; `TicketView { id, code, event_id, status, checked_in, checked_in_at, price_paid_cents, channel, buyer_user_id, buyer_email, created_at }` |
| `ticket/errors.rs` | New | `TicketError` | `InvalidRequest`, `EventNotAvailable`, `SoldOut`, `CapacityBelowOccupied { occupied }`, `NotConfirmed`, `AlreadyCheckedIn`, `CodeTaken`, `InvalidStoredValue`; `From<TicketError> for AppError` (§5) |
| `domain/src/lib.rs` | Modified | Facade | `pub mod ticket;` |

**Backend: use cases**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `usecase/src/ticket/purchase_ticket.rs` | New | `PurchaseTicketUseCase` | Purchase sequence (§2); `PurchaseTicketInput { event_id, card_number, buyer: PurchaseBuyer }`, `PurchaseBuyer::{Storefront(Actor), Partner { buyer_email }}`; `PurchaseTicketOutput { ticket_id, code, status }` (`camelCase`) |
| `usecase/src/ticket/apply_payment_answers.rs` | New | `ApplyPaymentAnswersUseCase` | Answer sequence (§2); input `{ max: usize }`; output `{ applied: Vec<AppliedPaymentOutput { ticket_id, outcome }> }` |
| `usecase/src/ticket/mod.rs`, `usecase/src/lib.rs` | New/Modified | Facades | `pub mod ticket;` |
| `usecase/src/event/edit_event.rs` | Modified | Capacity check | Takes `Arc<dyn TicketRepository>`; `occupied_seats` + `check_capacity` before `save` (A6); output with seats |
| `usecase/src/event/cancel_event.rs` | Modified | Cascade | Takes `Arc<dyn TicketRepository>`; settles active tickets before `commit` (§2); output with seats (0 / 0) |
| `usecase/src/event/publish_event.rs` | Modified | Seats in output | Takes `Arc<dyn TicketRepository>`; reads occupied in its transaction |
| `usecase/src/event/create_event.rs` | Modified | Seats in output | `OccupiedSeats::none()` |
| `usecase/src/event/get_owned_event.rs` | Modified | `EventOutput` | Adds `occupied_seats: i64`, `available_seats: i64`. Replaces `From<&Event>` / `From<EventView>` with `EventOutput::of_event(&Event, OccupiedSeats)` / `of_view(EventView, OccupiedSeats)`. `GetOwnedEventUseCase` takes `Arc<dyn TicketQueries>` |

**Backend: infra and app**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `infra/src/repository/ticket/{mod.rs, ticket_row.rs, payment_attempt_row.rs}` | New | Row mapping | Row ↔ entity via `restore` / `from_trusted`; stored values that fail to parse → `InvalidStoredValue` |
| `infra/src/repository/ticket/pg_ticket_repository.rs` | New | Tickets (write) | Locking reads on the transaction's connection; `occupied_seats` = `COUNT(*) … status IN ('pending','confirmed')`; D2 save |
| `infra/src/repository/ticket/in_memory_ticket_repository.rs` | New | Fake | Map shared with `InMemoryTicketQueries`; enforces code uniqueness (returns `CodeTaken`); `force_code_taken(n)` knob for retry tests |
| `infra/src/repository/ticket/pg_payment_attempt_repository.rs`, `in_memory_payment_attempt_repository.rs` | New | Attempts (write) | `claim_next_due` with `FOR UPDATE SKIP LOCKED`; upsert by `ticket_id` |
| `infra/src/queries/ticket/{mod.rs, ticket_view_row.rs, pg_ticket_queries.rs, in_memory_ticket_queries.rs}` | New | Tickets (read) | `occupied_seats`, `find_by_id` |
| `infra/src/gateway/simulated_payment_gateway.rs` | New | Simulator | D3; `new()` (scale 1.0), `with_time_scale(f64)` |
| `infra/src/gateway/fixed_payment_gateway.rs` | New | Test fake | Returns a preset `ScheduledPayment` per call |
| `infra/src/worker/{mod.rs, payment_answer_worker.rs}` | New | Background loop | D5; logs `payment answer ignored: ticket no longer pending` with `ticket_id` at info |
| `infra/src/lib.rs`, `repository/mod.rs`, `queries/mod.rs`, `gateway/mod.rs` | Modified | Facades | New modules |
| `infra/src/persistence/db_error.rs` | Unchanged | — | (D2 avoids unique-violation parsing) |
| `infra/src/http/error.rs` | Modified | Params | `ErrorBody` gains `#[serde(flatten)] params: BTreeMap<&'static str, i64>` |
| `infra/src/http/router.rs` | Modified | Deps | `HttpDeps.purchase_ticket` (A9) |
| `infra/tests/support/mod.rs` | Modified | Test app | Ticket fakes into the event use cases; returns the ticket store |
| `app/src/main.rs` | Modified | Composition | Pool 20 (A8); `PgTicketRepository`, `PgPaymentAttemptRepository`, `PgTicketQueries`, `SimulatedPaymentGateway::new()`; new use cases; spawns the worker with the HTTP shutdown signal and awaits it on exit |

**Database**

| Migration File | Tables Affected | Operation | Notes |
|---|---|---|---|
| `backend/migrations/20261207120000_f04_tickets.sql` | `tickets`, `payment_attempts` | CREATE | §6 |

**Frontend (`frontend/src/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `api/client.ts` | Modified | Params | `ApiError.params: Readonly<Record<string, number>> \| undefined` from numeric top-level members other than `error` / `fields` |
| `api/events.ts` | Modified | Types | `OrganizerEvent.occupiedSeats`, `availableSeats` |
| `events/messages.ts` | Modified | Message with N | `capacity_below_occupied` → `A lotação não pode ser menor que as vagas ocupadas (${occupiedSeats})`; `eventMessageFor(code, params?)` |
| `events/EventForm.tsx` | Modified | Field message | Passes `failure.params` when mapping field codes |

**Docs**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `AGENTS.md` | Modified | Conventions | Purchase operation for F05/F06 (`HttpDeps.purchase_ticket`, input, errors); seat rule SQL; check-in marking for F07; worker; error `params`; `tkt_` ids; ticket error codes |
| `README.md` | Modified | Decisões | How R07 is guaranteed (event row lock + count + insert in one transaction, 30 × 5 test in gates); how the asynchronous gateway works (persisted attempts, 500 ms worker, conditional transitions) |

## 5. API Contracts

F04 adds no route. It changes the organizer event API of F03 and the error envelope.

**Event shape (`EventOutput`), two new members:**

| Field | Type | Description |
|---|---|---|
| `occupiedSeats` | `integer` | `pending` + `confirmed` tickets |
| `availableSeats` | `integer` | `capacity − occupiedSeats`; `0` when `status` is `cancelled` |

```json
{
  "event": {
    "id": "evt_k3m9q2x7ab",
    "name": "Show da Banda X",
    "startsAt": "2030-12-05T21:00:00-03:00",
    "venue": "Bar do Centro",
    "capacity": 5,
    "priceCents": 10000,
    "status": "published",
    "createdAt": "2026-12-07T15:04:05-03:00",
    "cancelledAt": null,
    "occupiedSeats": 3,
    "availableSeats": 2
  }
}
```

**Edit event (`PUT /api/organizer/events/{eventId}`), new rejection:**

```json
{ "error": "validation_failed", "fields": { "capacity": "capacity_below_occupied" }, "occupiedSeats": 3 }
```

Status `422`. The event is unchanged. A new capacity equal to `occupiedSeats` is accepted.

**Cancel event (`POST /api/organizer/events/{eventId}/cancel`):** unchanged statuses. The response is sent after the cascade has committed, so `occupiedSeats` is `0` and `availableSeats` is `0`.

**Purchase operation (in-process, consumed by F05/F06):**

| Input member | Type | Validation | Error |
|---|---|---|---|
| `buyer` | `Storefront(Actor)` / `Partner { buyer_email }` | storefront: `require_participant`; partner: `Email::create` | `forbidden` / `invalid_request` |
| `card_number` | `String` | `^\d{16}$` (F05 strips spaces before calling) | `invalid_request` |
| `event_id` | `String` | `^evt_[a-z0-9]{10}$`, exists, `published` | `event_not_available` |
| — | — | ≥ 1 available seat under the lock | `sold_out` |

Output (`PurchaseTicketOutput`, `camelCase`), which F06 sends as its `202` body:

```json
{ "ticketId": "tkt_51xq0a9b2c", "code": "K7Q2M9XA", "status": "pending" }
```

**Error Codes:**

| Code | Kind → HTTP Status | Description | UI message |
|---|---|---|---|
| `invalid_request` | Invalid → 422 | Card not 16 digits, or partner e-mail malformed | (F05/F06) |
| `event_not_available` | NotFound → 404 | Unknown, malformed, draft or cancelled event | (F05/F06) |
| `sold_out` | Conflict → 409 | No available seat | (F05) "Ingressos esgotados" |
| `validation_failed` + `fields.capacity = capacity_below_occupied` + `occupiedSeats` | Invalid → 422 | Capacity below occupied seats | "A lotação não pode ser menor que as vagas ocupadas (N)" |
| `ticket_not_confirmed` | Conflict → 409 | Check-in marking on a ticket that is not `confirmed` | (F07 maps to its own message) |
| `ticket_already_checked_in` | Conflict → 409 | Check-in marking on a ticket already checked in | (F07) |
| `internal_error` | Internal → 500 | Code collision after 5 attempts, or a stored value out of the model | generic |

## 6. Data Model

**Table: `tickets`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `id` | `text` | No | - | `tkt_` + 10 of `[a-z0-9]`, generated in the domain |
| `code` | `text` | No | - | 8 characters of the 31-character alphabet |
| `event_id` | `text` | No | - | Event the ticket belongs to |
| `status` | `text` | No | - | `pending`, `confirmed`, `declined`, `cancelled`, `refunded` |
| `channel` | `text` | No | - | `storefront`, `partner` |
| `buyer_user_id` | `uuid` | Yes | `NULL` | Storefront buyer (participant) |
| `buyer_email` | `text` | Yes | `NULL` | Partner buyer e-mail, lowercased |
| `price_paid_cents` | `bigint` | No | - | Event price at purchase time |
| `checked_in` | `boolean` | No | `false` | Check-in flag |
| `checked_in_at` | `timestamptz` | Yes | `NULL` | Set together with `checked_in` |
| `created_at` | `timestamptz` | No | `now()` | Purchase time |
| `updated_at` | `timestamptz` | No | `now()` | Last change |

**Table: `payment_attempts`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `ticket_id` | `text` | No | - | One attempt per ticket |
| `card_last4` | `text` | No | - | Last 4 card digits; the full number is never stored |
| `decision` | `text` | No | - | `approve`, `decline` (scheduled answer) |
| `due_at` | `timestamptz` | No | - | When the answer is due |
| `applied_at` | `timestamptz` | Yes | `NULL` | When the worker applied it |
| `outcome` | `text` | Yes | `NULL` | `confirmed`, `declined`, `ignored` |
| `created_at` | `timestamptz` | No | `now()` | Purchase time |

**Indexes:**

| Index Name | Columns | Type | Purpose |
|---|---|---|---|
| `tickets_pkey` | `id` | btree (PK) | Lookup, `FOR UPDATE` |
| `tickets_code_key` | `code` | unique btree | Code uniqueness across events (R09); check-in lookup |
| `tickets_event_status_idx` | `event_id, status` | btree | Occupied count under the lock; cascade; dashboard |
| `tickets_buyer_user_created_idx` | `buyer_user_id, created_at DESC` | btree | "Meus ingressos" (F05) |
| `payment_attempts_pkey` | `ticket_id` | btree (PK) | Lookup |
| `payment_attempts_due_idx` | `due_at` `WHERE applied_at IS NULL` | partial btree | Worker claim |

**Constraints:**

| Constraint | Type | Definition | Purpose |
|---|---|---|---|
| `tickets_id_format_check` | CHECK | `id ~ '^tkt_[a-z0-9]{10}$'` | Public id format |
| `tickets_code_format_check` | CHECK | `code ~ '^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{8}$'` | Code alphabet (R09) |
| `tickets_event_id_fkey` | FOREIGN KEY | `event_id REFERENCES events(id) ON DELETE RESTRICT` | Tickets keep their event |
| `tickets_buyer_user_id_fkey` | FOREIGN KEY | `buyer_user_id REFERENCES users(id) ON DELETE RESTRICT` | Storefront buyer exists |
| `tickets_status_check` | CHECK | `status IN ('pending','confirmed','declined','cancelled','refunded')` | Closed vocabulary |
| `tickets_channel_buyer_check` | CHECK | `(channel = 'storefront' AND buyer_user_id IS NOT NULL AND buyer_email IS NULL) OR (channel = 'partner' AND buyer_email IS NOT NULL AND buyer_user_id IS NULL)` | One buyer per channel |
| `tickets_price_paid_check` | CHECK | `price_paid_cents BETWEEN 1 AND 10000000` | Mirrors `Price` |
| `tickets_checked_in_check` | CHECK | `checked_in = (checked_in_at IS NOT NULL) AND (NOT checked_in OR status IN ('confirmed','refunded'))` | Flag coherence (A10) |
| `payment_attempts_ticket_id_fkey` | FOREIGN KEY | `ticket_id REFERENCES tickets(id) ON DELETE CASCADE` | Attempt belongs to its ticket |
| `payment_attempts_card_last4_check` | CHECK | `card_last4 ~ '^[0-9]{4}$'` | Only 4 digits |
| `payment_attempts_decision_check` | CHECK | `decision IN ('approve','decline')` | Closed set |
| `payment_attempts_outcome_check` | CHECK | `outcome IN ('confirmed','declined','ignored')` | Closed set |
| `payment_attempts_applied_check` | CHECK | `(applied_at IS NULL) = (outcome IS NULL)` | Applied coherence |

**Migration Example:**

```sql
-- F04 ticketing core: tickets and their scheduled payment answers.
CREATE TABLE tickets (
    id               TEXT PRIMARY KEY CONSTRAINT tickets_id_format_check CHECK (id ~ '^tkt_[a-z0-9]{10}$'),
    code             TEXT NOT NULL CONSTRAINT tickets_code_format_check
                         CHECK (code ~ '^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{8}$'),
    event_id         TEXT NOT NULL CONSTRAINT tickets_event_id_fkey REFERENCES events (id) ON DELETE RESTRICT,
    status           TEXT NOT NULL CONSTRAINT tickets_status_check
                         CHECK (status IN ('pending', 'confirmed', 'declined', 'cancelled', 'refunded')),
    channel          TEXT NOT NULL,
    buyer_user_id    UUID CONSTRAINT tickets_buyer_user_id_fkey REFERENCES users (id) ON DELETE RESTRICT,
    buyer_email      TEXT,
    price_paid_cents BIGINT NOT NULL CONSTRAINT tickets_price_paid_check CHECK (price_paid_cents BETWEEN 1 AND 10000000),
    checked_in       BOOLEAN NOT NULL DEFAULT false,
    checked_in_at    TIMESTAMPTZ,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT tickets_code_key UNIQUE (code),
    CONSTRAINT tickets_channel_buyer_check CHECK (
        (channel = 'storefront' AND buyer_user_id IS NOT NULL AND buyer_email IS NULL)
        OR (channel = 'partner' AND buyer_email IS NOT NULL AND buyer_user_id IS NULL)),
    CONSTRAINT tickets_checked_in_check CHECK (
        checked_in = (checked_in_at IS NOT NULL)
        AND (NOT checked_in OR status IN ('confirmed', 'refunded')))
);

CREATE INDEX tickets_event_status_idx ON tickets (event_id, status);
CREATE INDEX tickets_buyer_user_created_idx ON tickets (buyer_user_id, created_at DESC);

CREATE TABLE payment_attempts (
    ticket_id  TEXT PRIMARY KEY CONSTRAINT payment_attempts_ticket_id_fkey REFERENCES tickets (id) ON DELETE CASCADE,
    card_last4 TEXT NOT NULL CONSTRAINT payment_attempts_card_last4_check CHECK (card_last4 ~ '^[0-9]{4}$'),
    decision   TEXT NOT NULL CONSTRAINT payment_attempts_decision_check CHECK (decision IN ('approve', 'decline')),
    due_at     TIMESTAMPTZ NOT NULL,
    applied_at TIMESTAMPTZ,
    outcome    TEXT CONSTRAINT payment_attempts_outcome_check CHECK (outcome IN ('confirmed', 'declined', 'ignored')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT payment_attempts_applied_check CHECK ((applied_at IS NULL) = (outcome IS NULL))
);

CREATE INDEX payment_attempts_due_idx ON payment_attempts (due_at) WHERE applied_at IS NULL;
```

**Key statements (repositories):**

```sql
-- occupied seats, inside the purchase / edit transaction (event row already locked)
SELECT count(*) FROM tickets WHERE event_id = $1 AND status IN ('pending', 'confirmed');

-- ticket save (D2): update an existing row, else insert without aborting on a code collision
UPDATE tickets SET status = $2, checked_in = $3, checked_in_at = $4, updated_at = $5 WHERE id = $1;
INSERT INTO tickets (id, code, event_id, status, channel, buyer_user_id, buyer_email, price_paid_cents,
                     checked_in, checked_in_at, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
ON CONFLICT DO NOTHING;

-- cascade
SELECT … FROM tickets WHERE event_id = $1 AND status IN ('pending', 'confirmed') ORDER BY id FOR UPDATE;

-- worker claim
SELECT ticket_id, card_last4, decision, due_at, applied_at, outcome, created_at
FROM payment_attempts WHERE applied_at IS NULL AND due_at <= $1
ORDER BY due_at LIMIT 1 FOR UPDATE SKIP LOCKED;
```

## 7. Testing Strategy

**Test File Structure:**

| Test File | Test Type | Target | Coverage Goal |
|---|---|---|---|
| `domain/src/ticket/{ticket_code_vo,card_number_vo,card_last4_vo,occupied_seats_vo,ticket_status_vo,buyer_vo,ticket_entity,payment_attempt_entity}.rs` (`mod tests`) | Unit | VOs, transitions | every rule and boundary |
| `domain/src/shared/errors.rs` (`mod tests`) | Unit | params | `with_param` keeps kind, code and fields |
| `infra/src/gateway/simulated_payment_gateway.rs` (`mod tests`) | Unit | schedule table, scale | every ending, ranges |
| `infra/src/http/error.rs` (`mod tests`) | Unit | envelope | params flattened; absent when empty |
| `usecase/src/ticket/*.rs` (`mod tests`) | Unit (in-memory fakes, fixed clock and gateway) | purchase, answers | every branch, error order, retry |
| `usecase/src/event/{edit_event,cancel_event}.rs` (`mod tests`) | Unit | F03 extensions | capacity check, cascade |
| `infra/tests/ticket_purchase.rs` | Integration (`#[sqlx::test]`, real use cases) | purchase over PostgreSQL | AC01, AC03, AC07, AC08, AC11, storage |
| `infra/tests/ticket_purchase_concurrency.rs` | Integration (`#[sqlx::test]`, ≥ 40-connection pool) | R07 | 30 × 5, 10 rounds; capacity edit racing purchases |
| `infra/tests/payment_answers.rs` | Integration (`#[sqlx::test]`) | gateway + worker use case | AC05 (scaled), guarded transitions, overdue on first run, seats on decline |
| `infra/tests/ticket_cancellation.rs` | Integration (`#[sqlx::test]`) | cascade | AC10 |
| `infra/tests/ticket_check_in.rs` | Integration (`#[sqlx::test]`) | check-in marking | AC13 |
| `infra/tests/pg_ticket_repository.rs` | Integration (`#[sqlx::test]`) | repositories, constraints | round trip, D2, AC12 constraints |
| `infra/tests/event_http.rs` | Integration (router oneshot, fakes) | organizer API | seats members, `capacity_below_occupied` body |
| `frontend/src/api/client.test.ts` | Unit | params | numeric top-level members parsed |
| `frontend/src/events/messages.test.ts` | Unit | messages | N interpolated |
| `frontend/src/pages/EventManagementPage.test.tsx` | Component | edit form | capacity message with N |

**Backend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `ticket_code_generate_uses_the_alphabet` | 10 000 codes | all `^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{8}$`; no `I`, `L`, `O`, `0`, `1` |
| `ticket_code_create_is_strict` | `abcdefgh`, `ABCDEFG`, `ABCDEFGI`, `ABCDEFGHJ` | rejected each |
| `card_number_requires_sixteen_digits` | `123`, 15/17 digits, letters, spaces | `invalid_request`; 16 digits → `last4` |
| `card_number_debug_is_masked` | `4000000000000001` | `Debug` has no `400000000000` |
| `occupied_seats_rules` | capacity 2 with 0/1/2 occupied; cancelled | free seat / `SoldOut`; `available` 2/1/0; 0 when cancelled; `check_capacity` 1 vs 2 → `CapacityBelowOccupied { 2 }`, 2 → ok |
| `ticket_create_snapshots_price_and_starts_pending` | published, price 10000 | `pending`, 10000, `tkt_` id |
| `ticket_create_requires_published_event_and_seat` | draft, cancelled, full | `EventNotAvailable` ×2, `SoldOut` |
| `ticket_apply_payment_only_from_pending` | each status × each decision | only `pending` changes |
| `ticket_settle_for_cancelled_event` | each status | confirmed→refunded, pending→cancelled, others unchanged |
| `ticket_check_in_rules` | each status; twice | ok once on confirmed; `AlreadyCheckedIn`; `NotConfirmed` |
| `simulated_gateway_follows_card_endings` | 200 samples × 5 endings | decision and `due_at − now` within the PRD window |
| `simulated_gateway_scales_delays` | scale 0.1 | 0003 in [3 s, 4 s] |
| `app_error_params_are_serialized_flat` | `with_param("occupiedSeats", 3)` | body has `"occupiedSeats":3` |
| `purchase_error_order` (unit) | unknown event + bad card; draft + full | `invalid_request`; `event_not_available` |
| `purchase_storefront_requires_participant` (unit) | organizer actor | `forbidden`; no ticket |
| `purchase_reissues_code_on_collision` (unit) | fake forces 2 / 5 `CodeTaken` | success on 3rd; `internal_error` and no ticket after 5 |
| `edit_event_rejects_capacity_below_occupied` (unit) | 3 occupied; 2 / 3 | `capacity_below_occupied` + `occupiedSeats` 3; accepted |
| `cancel_event_settles_tickets` (unit) | confirmed, pending, declined | refunded, cancelled, declined |
| `purchase_creates_one_pending_ticket_quickly` | PG, published cap 2 | ok < 1 s; 1 row `pending`; `tkt_` id; 8-char code; attempt `due_at` ≥ now + 2 s |
| `storefront_purchase_requires_a_participant` | PG; participant, then organizer, storefront channel | participant ok (`storefront`, buyer user id); organizer `forbidden`; 1 row |
| `purchase_rejects_invalid_card_before_lookup` | `123` on known and unknown event | `invalid_request`; 0 rows |
| `purchase_rejects_malformed_partner_email` | `ana@` | `invalid_request`; 0 rows |
| `purchase_on_unavailable_event_creates_nothing` | draft, cancelled, unknown, malformed | `event_not_available` ×4; 0 rows |
| `purchase_on_draft_succeeds_after_publish` | draft → publish (F03 use case) → purchase | `event_not_available`, then ok |
| `purchase_without_free_seat_is_sold_out` | cap 1 with one pending | `sold_out`; still 1 row |
| `purchase_never_stores_the_full_card` | `4000000000000001` | no text column of either table contains it; `card_last4` `0001` |
| `price_snapshot_survives_price_change` | buy at 100,00; edit to 150,00 (F03); buy | 10000 and 15000 |
| `thirty_concurrent_purchases_never_exceed_capacity` | 10 rounds, fresh cap-5 event, 30 tasks | 5 ok + 25 `sold_out` per round; 5 rows per event |
| `capacity_edit_racing_purchases_never_strands_tickets` | cap 5, 4 occupied; purchase ∥ edit to 4, 20 rounds | occupied ≤ capacity after each round; one of the two allowed outcomes |
| `gateway_answers_follow_card_endings` | scale 0.1; endings 0001–0004, 9999; worker use case every 50 ms | confirmed/declined per ending, applied within the scaled window + 0.2 s |
| `declined_ticket_frees_its_seat` | cap 2: confirmed + pending; decline | available 0 → 1; cancel → 0 |
| `late_answer_after_cancellation_is_ignored` | pending → cancel → due | status `cancelled`; outcome `ignored` |
| `overdue_attempts_are_applied_on_first_run` | attempts due in the past | applied in one `execute` |
| `cancellation_settles_every_ticket_in_one_transaction` | confirmed, pending, declined; cancel | refunded, cancelled, declined; event output seats 0/0 |
| `concurrent_check_in_marks_once` | confirmed ticket; 2 tasks × 20 rounds | exactly one `Ok`, one `AlreadyCheckedIn`; `checked_in_at` set |
| `check_in_requires_confirmed_ticket` | pending, declined, cancelled, refunded | `NotConfirmed`; flag false |
| `ticket_code_is_unique_across_events` | same code on two events (raw SQL) | unique violation on `tickets_code_key` |
| `ticket_code_format_is_enforced` | `ABCDEFGI` (raw SQL) | check violation |
| `ticket_save_reports_code_taken_without_aborting` | insert colliding code, then a new one in the same tx | `CodeTaken`, then ok, commit ok |
| `event_routes_show_seats` (HTTP) | get / edit / cancel | `occupiedSeats`, `availableSeats` present and right |
| `edit_route_reports_capacity_below_occupied` (HTTP) | 3 occupied, capacity 2 | 422 body with `fields.capacity` and `occupiedSeats` 3 |

**Frontend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `ApiError carries numeric params` | body with `occupiedSeats: 3` | `params.occupiedSeats === 3` |
| `capacity_below_occupied message includes N` | params 3 | "A lotação não pode ser menor que as vagas ocupadas (3)" |
| `EventManagementPage shows capacity message` | PUT → 422 with params | message next to Lotação; header capacity unchanged |

**End-to-end checks** run against the live stack with `curl` (cookie jars), a browser, `psql` and `docker compose stop|start api`, as described in `contract.md`.
