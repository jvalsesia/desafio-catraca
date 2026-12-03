# Catraca

## 1. Executive Summary

Catraca is a ticketing product for small events: bar shows, workshops and meetups with tens to a few hundred seats. Organizers create and run their own events. Participants buy tickets on a public storefront and see them in "Meus ingressos". External partner systems sell the same inventory through a fixed-contract HTTP API. On the day of the event, the organizer checks people in by ticket code.

The core value is **consistency where features meet**. The previous attempt shipped features that each worked alone but broke together: a cancelled event still let people in, the dashboard counted refunds as revenue, and a 100-seat show sold 112 tickets during a sales peak. Catraca keeps one source of truth for ticket state and seat occupancy. Every sales channel (storefront and partner API) and every reader (check-in, dashboard, availability) goes through that source. Capacity is enforced at the database level so that it holds under concurrent purchases.

At a high level, an organizer (seeded account) creates an event as a draft, publishes it, and from then on it is visible and sellable. Each purchase is one ticket. It is created as `pending`, takes a seat immediately and is answered without waiting for payment. A simulated payment gateway answers asynchronously, 2 to 40 seconds later depending on the card number, and the ticket becomes `confirmed` or `declined`. When an event is cancelled, the change is irreversible: confirmed tickets become `refunded`, pending ones become `cancelled`, and late gateway answers are ignored. Each event has a management page with its own URL for editing, publishing, cancelling, check-in and the dashboard. Each organizer can see only their own events. The product starts with one command, seeds itself, and ships with a harness (start, stop and gates commands, an AGENTS.md, and per-feature specs, contracts and independent evaluation reports) so that coding agents and evaluators can work without human setup.

## 2. Problem and Opportunity

### The Problem

**Features that work alone but break together**
- In the first attempt, a cancelled event still admitted people at the door, because check-in did not look at the event's status.
- The dashboard summed refunded tickets as revenue, because the dashboard and the cancellation code used different definitions of a "sale".
- With two sales channels (storefront and partner API), nothing guaranteed that partner purchases count in capacity, dashboard, check-in and cancellation exactly like storefront purchases. That risks two sources of truth for the same inventory.

**Overselling under load**
- A 100-seat show sold 112 tickets during a sales peak: 12% oversold, which meant turning people away at the door.
- The capacity check and the ticket insert were not atomic, so simultaneous buyers all saw "1 seat left".
- Nobody had a repeatable test that proved capacity holds under concurrency. A single green run was taken as proof.

**Slow and uncertain payments**
- The payment gateway takes 2 to 40 seconds to answer. Blocking the purchase on it makes the storefront and the partner API feel broken.
- Gateway answers that arrive after an event is cancelled can overwrite a refund back to "confirmed".
- Declined payments that do not release the seat shrink sellable inventory with tickets that will never be paid.

**Self-declared "done"**
- Each implementing agent declared its own feature finished, and it was, but only in isolation. Nobody verified the features against each other.
- There was no environment that started reproducibly from a clean clone, so verification depended on whoever happened to have a working setup.

**Organizers without control**
- Small organizers need to create, edit, publish and cancel events without engineering help, and to see live numbers: confirmed, pending, check-ins, seats, revenue and refunds.
- Organizers share the platform, so one organizer must never see another's events, buyers or numbers.

### The Opportunity

- **Integration breakage → single ticket ledger.** One Ticketing Core owns ticket status, seat occupancy, the check-in flag and the cancellation cascade. Storefront, partner API, check-in and dashboard all read and write through it, and every feature boundary has a cross-feature acceptance criterion.
- **Overselling → database-level capacity guarantee.** Seat reservation is serialized per event inside the database: occupied seats are counted and the ticket is inserted under the same lock. This is proven by a repeatable burst of 30 concurrent purchases against 5 seats, run in automated tests and in the evaluator flow.
- **Slow payments → asynchronous gateway with guarded transitions.** Purchases answer immediately with `pending`. The gateway answer is applied later, and only as a transition out of `pending`, so a late answer can never undo a cancellation or a refund.
- **Self-declared done → independent evaluation and harness.** Every feature has a spec, a plan and a contract. An evaluator with a separate context verifies each one, and a one-command environment (start, stop, gates, seed) lets anyone reproduce the result from a clean clone.
- **Organizer control → per-event management page with ownership enforcement.** Each event has a management page with its own URL that holds edit, publish, cancel, check-in and the dashboard. Ownership is enforced on every read and write.

## 3. Target Audience

### Primary Users

**Visitor**
- Anonymous person browsing the storefront; no account and no login.
- Needs to see which events are on sale (name, date and time, venue, price, seats left) at a glance.
- Must be guided to sign up or log in before buying, and must never reach the organizer area.

**Participant**
- Creates their own account (name, e-mail, password), logs in and logs out.
- Buys one ticket per purchase on the storefront with a card number, and sees each ticket's event, status and code in "Meus ingressos".
- Expects clear feedback: pending right after the purchase, confirmed or declined after reloading, and "Ingressos esgotados" when sold out.

**Organizer**
- Runs small events. The account comes from the seed; organizers never sign up through the product.
- Creates, edits, publishes and cancels their own events, and checks attendees in at the door by ticket code.
- Relies on the event dashboard for exact numbers (confirmed, pending, check-ins, available seats, revenue, refunds) and must see only their own events.

**Partner System**
- External reseller that integrates over HTTP, authenticated with an API key sent in the `X-Api-Key` header.
- Lists events on sale with live available seats, buys one ticket per call for a buyer e-mail, and polls ticket status.
- Depends on a fixed contract (fields, HTTP status codes, error codes) and on purchases that answer immediately with `pending`.

**Project Contributor (coding agent, evaluator, grader)**
- Implements, evaluates or grades the product from a clean clone, with Docker, Git and Node.js LTS only.
- Needs one command each to start, stop and run the gates, a re-runnable seed, and documented credentials and partner key.
- Uses AGENTS.md as the entry point to the commands, the rules and the map of the artifacts.

### Behavioral Profile

All human users interact through a browser on desktop or mobile web. They reload the page to see updates; no real-time push is expected. They read the interface in Brazilian Portuguese with amounts in reais (`R$ 1.234,56`). They are not technical: messages must be short, exact and actionable. Machine users (partners, evaluators) interact through HTTP and the command line and depend on exact, stable contracts and messages.

## 4. Objectives

### Product Objectives

1. **Guarantee** that occupied seats never exceed an event's capacity, including under simultaneous purchases from any channel.
2. **Keep** ticket state consistent across purchase, payment, check-in, cancellation and dashboard, whichever channel sold the ticket.
3. **Make** event cancellation safe and final: tickets are settled within 10 seconds, and no later gateway answer reverts them.
4. **Deliver** a reproducible environment that starts from a clean clone with one command and stops completely with another.
5. **Prove** each feature through a contract evaluated by an agent independent of the implementer, with all items passing in the latest report.

### Success Metrics

| Objective | Metric | Measurement condition |
|-----------|--------|-----------------------|
| Guarantee capacity | Exactly 5 responses `202` and 25 responses `409` in 10 out of 10 rounds; 0 events with occupied seats above capacity | Bursts of 30 concurrent partner API purchases (`xargs -P 30`) against freshly created events with capacity 5, and the same scenario in the automated test suite |
| Consistent ticket state | 17 of 17 evaluator flow steps pass | The full evaluator flow is run against `main` from a clean clone after the last merge |
| Safe cancellation | 100% of confirmed tickets become `refunded` and 100% of pending tickets become `cancelled` within 10 s; 0 status changes in the next 45 s | Event cancelled while it holds one confirmed ticket and one pending ticket on a 30–40 s card |
| Reproducible environment | Start completes in ≤ 10 minutes on a cold Docker cache and ≤ 2 minutes once images are built, with 0 manual steps; after stop, 0 project containers and 0 responding product ports; 3 consecutive stop/start cycles without error | Clean clone on Linux or macOS with only Docker, Git and Node.js LTS installed |
| Independent proof | 8 of 8 features have a latest evaluation report that passes every contract item, and each report appears in exactly one commit | `git log` on each report path; the state file lists every feature as done with a report path that exists |

## 5. User Stories

### F01. Foundation and Harness
- As a project contributor, I want to run a single start command on a clean clone so that the database, the application and the seed are up without any other step.
- As a project contributor, I want a single stop command so that every container and port the start command opened is released.
- As a project contributor, I want a single gates command so that lint, type checks and the automated tests run and fail the build on any error.
- As a project contributor, I want the seed to run on every start without errors or duplicates so that I can stop and start the environment freely.
- As a coding agent, I want an AGENTS.md at the repository root with the commands, the rules and the map of the artifacts so that I can start working without asking anyone.
- As a project contributor, I want the default configuration to use the simulated gateway with no secrets so that the product sells out of the box.

### F02. Accounts and Access
- As a visitor, I want to sign up with name, e-mail and password so that I become a participant and can buy tickets.
- As a participant, I want to log in and log out so that my tickets stay private to me.
- As an organizer, I want to log in with my seeded account so that I can reach the organizer area.
- As a participant, I want to be kept out of the organizer area so that the platform's private data stays protected.
- As a visitor, I want to be redirected to login when I open an organizer URL so that I know authentication is required.
- As the system, I want to seed two organizers and one participant idempotently so that evaluators always have known credentials.

### F03. Event Management
- As an organizer, I want to create an event with name, start date and time, venue, capacity and price so that I can prepare it before selling.
- As an organizer, I want new events to start as drafts so that nothing is sold before I publish.
- As an organizer, I want to publish a draft so that it appears on the storefront and in the partner API.
- As an organizer, I want to edit an event's details, capacity and price so that I can fix mistakes or sell more seats.
- As an organizer, I want to cancel a published event so that it leaves sale and its tickets are settled.
- As an organizer, I want each event to have a management page with its own URL so that I can bookmark it and operate the event from one place.
- As an organizer, I want to see only my own events in my list and on direct URLs so that other organizers' data stays private and mine does too.

### F04. Ticketing Core
- As the system, I want to create each purchase as one `pending` ticket that immediately takes a seat so that buyers get an instant answer and capacity is protected.
- As the system, I want to reserve seats atomically per event so that simultaneous purchases never exceed capacity.
- As the system, I want to send each purchase to the simulated gateway asynchronously so that responses never wait for payment.
- As the system, I want to confirm or decline tickets when the gateway answers, releasing the seat on decline, so that inventory reflects only payable tickets.
- As the system, I want to record the event's price on each ticket at purchase time so that later price changes do not alter past sales.
- As the system, I want to settle every ticket of a cancelled event (confirmed to refunded, pending to cancelled) and ignore late gateway answers so that cancellation is final.
- As an organizer, I want capacity reductions below the occupied seats to be rejected so that I never strand tickets that were already sold.
- As the system, I want to generate a unique ticket code and keep the check-in flag on the ticket so that check-in and the dashboard share one record.

### F05. Storefront and My Tickets
- As a visitor, I want to browse the events on sale with date, venue, price and seats left so that I can choose what to attend.
- As a participant, I want to buy a ticket on the event page with my card number so that I can secure a seat.
- As a participant, I want to see "Ingressos esgotados" when no seat is left so that I know I cannot buy.
- As a participant, I want "Meus ingressos" to list each ticket's event, status and code so that I can track payment and present my code at the door.
- As a participant, I want to reload "Meus ingressos" and see my pending ticket become confirmed or declined so that I know the payment result.

### F06. Partner API
- As a partner system, I want to list the events on sale with live available seats so that I only offer what can be bought.
- As a partner system, I want to buy a ticket for a buyer e-mail and get an immediate `202` with the ticket id, code and `pending` status so that my checkout never waits for payment.
- As a partner system, I want to query a ticket by id so that I can poll its status and check-in flag.
- As a partner system, I want stable error codes (`unauthorized`, `invalid_request`, `event_not_available`, `sold_out`, `ticket_not_found`) so that my integration handles every failure.

### F07. Check-in
- As an organizer, I want to type a ticket code on the event's management page so that I can admit attendees.
- As an organizer, I want one exact message per situation (invalid, event cancelled, not confirmed, already used, entry granted) so that door decisions are unambiguous.
- As an organizer, I want a code to work only once so that a ticket cannot admit two people.

### F08. Event Dashboard
- As an organizer, I want the management page to show Confirmados, Pendentes, Check-ins, Vagas disponíveis, Receita and Estornados so that I know exactly where my event stands.
- As an organizer, I want revenue to use the price each ticket was actually sold at so that price changes do not distort past sales.
- As an organizer, I want sales from the storefront and from partners counted together so that I see one consistent picture.

## 6. Functionalities

### F01. Foundation and Harness

**Provides:**
- Seed pipeline: an idempotent seed step that the start command runs after migrations on every start, into which features register their seed data (used by F02)

**Capabilities:**
- Prerequisites on the host: Linux or macOS with Docker (Compose v2), Git and Node.js LTS only. Any other runtime (database, application runtime if not Node) runs in containers.
- Three commands, each a single invocation from the repository root and documented in README and AGENTS.md:
  - **Start**: builds and starts every service, waits until the database and the application report healthy, applies migrations and runs the seed, then prints `$WEB` and `$API`. Must complete in ≤ 10 minutes on a clean clone with a cold Docker cache (≤ 2 minutes once images are built) and must not require `npm install`, a `.env` file or any other manual step.
  - **Stop**: stops and removes every container and network the start command created; afterwards `docker ps` lists no project container and no product port responds. Data volumes may persist.
  - **Gates**: runs lint, type checks and the full automated test suite (unit, integration, including the concurrency test of F04); exits `0` only when all pass.
- A health endpoint (`GET /health` → `200 {"status":"ok"}`) that the start command uses to report readiness.
- Default configuration works with no secrets. The simulated gateway is the default and only built-in gateway mode; the partner API key has a documented default value and can be overridden by environment.
- The seed is idempotent: running it any number of times produces the same data without errors or duplicates (upsert by natural key).
- The database schema is managed by versioned migrations that run forward-only on start.
- Repository artifacts: `AGENTS.md` at the root (commands, project rules R01–R13 summary, artifact map, working conventions); `CLAUDE.md` containing only a pointer to `AGENTS.md`; `README.md` with how to run, addresses, credentials, artifact map, decisions and delivery rules; `docs/prd.md`; `docs/prd_progress.json` (project state file); `docs/F0X-<slug>/` per feature with spec, plan, contract and evaluation reports.
- Timezone: the application uses `America/Sao_Paulo` for display and for the API's `startsAt` offsets (`-03:00`).

**Experience:**
- A contributor clones the repository and runs the start command. The terminal shows build progress, then "Catraca is up" with the `$WEB` and `$API` URLs and a pointer to README for the credentials.
- If a port is busy or Docker is not running, the command stops with a clear message naming the cause and a non-zero exit code.
- The stop command prints which containers were removed and exits `0` even when nothing was running.
- The gates command prints each stage (lint, typecheck, tests) with pass/fail and a final summary line.

**Error Handling:**
- Docker not running: start exits non-zero with "Docker is not running. Start Docker and run the command again."
- Product port already in use: start exits non-zero naming the port and the process hint, without leaving half-started containers.
- Health check not green within 180 s: start prints the last 50 log lines of the failing service and exits non-zero.
- Seed failure: start exits non-zero with the seed error. Because the seed is idempotent, re-running start after the fix succeeds with no cleanup.
- Gates: any failing stage makes the command exit non-zero and name the stage.

### F02. Accounts and Access

**Consumes:**
- F01: seed pipeline, to register the seeded accounts

**Provides:**
- Organizer accounts (user id, name, e-mail, role `organizer`), used as event owners; seeded organizers A and B (used by F03)
- Participant accounts (user id, name, e-mail, role `participant`), used as ticket buyers on the storefront; seeded participant (used by F05)

**Capabilities:**
- Roles: `participant` and `organizer`. Sign-up always creates a `participant`; there is no organizer sign-up path in the product.
- Sign-up fields: name (2–100 characters), e-mail (valid format, ≤ 254 characters, unique case-insensitively, stored lowercased), password (8–72 characters). Passwords are stored only as a slow salted hash (bcrypt or argon2).
- Login with e-mail and password for both roles, with a server-side session in an HTTP-only cookie. Sessions expire after 7 days of inactivity. Logout invalidates the session server-side.
- Access guard for the organizer area (all routes under `/organizer`):
  - visitor → redirect to `/login`;
  - participant → `403` page "Acesso restrito a organizadores", with no event data;
  - organizer → access granted (ownership of individual events is enforced by F03).
- Access guard for the participant area (`/my-tickets`, purchase actions): a visitor is redirected to `/login`.
- Seed accounts (idempotent, credentials documented in README):
  - Organizer A — `organizador.a@catraca.dev` / `catraca123`
  - Organizer B — `organizador.b@catraca.dev` / `catraca123`
  - Participant — `participante@catraca.dev` / `catraca123`

**Experience:**
- The header shows "Entrar" and "Criar conta" to visitors. A logged-in participant sees their name, "Meus ingressos" and "Sair". A logged-in organizer sees their name, "Meus eventos" and "Sair".
- Sign-up (`/signup`): the form shows name, e-mail and password. On success the user is logged in and redirected to the storefront. Validation errors appear next to each field, and the typed values except the password are kept.
- Login (`/login`): on success a participant goes to the storefront and an organizer goes to `/organizer/events`. If login was triggered by a redirect, the user returns to the original URL when their role allows it.
- Logout ("Sair") ends the session and returns to the storefront as a visitor.

**Error Handling:**
- Duplicate e-mail on sign-up: "E-mail já cadastrado"; no account is created.
- Invalid fields on sign-up: "Informe seu nome", "E-mail inválido", "A senha precisa ter pelo menos 8 caracteres".
- Wrong e-mail or password on login: the generic "E-mail ou senha inválidos", which does not reveal whether the e-mail exists.
- Expired or invalid session on a protected page: redirect to `/login`, with no partial data rendered.
- Participant on an organizer URL: `403` "Acesso restrito a organizadores", with no event name, numbers or tickets in the response body.

### F03. Event Management

**Consumes:**
- F02: organizer accounts (user id), used as the event owner

**Provides:**
- Event records: event id (`evt_` + 10 lowercase alphanumerics), name, start date and time, venue, capacity, current price in cents, status (`draft`, `published`, `cancelled`), owner id, cancellation timestamp (used by F04, F05, F06, F07, F08)
- Event capacity edit flow, through which F04 enforces capacity ≥ occupied seats (used by F04)
- Event cancellation transition (published → cancelled, irreversible), on which F04 runs the ticket cascade (used by F04)
- Event management page at `/organizer/events/{eventId}`, with ownership enforced, into which the check-in section (F07) and the dashboard section (F08) are mounted (used by F07, F08)

**Capabilities:**
- Fields and validation (R01), applied both when creating and when editing:
  - name: 3–120 characters, required;
  - start date and time: required, strictly in the future at the moment of saving;
  - venue: 3–200 characters, required;
  - capacity: integer, 1–100,000;
  - price: amount in reais, > 0 and ≤ R$ 100.000,00, at most 2 decimals, accepting `100`, `100,00` or `100.00`; stored as integer cents.
- Lifecycle (R02, R11): every event is created as `draft`. `draft → published` via "Publicar". `published → cancelled` via "Cancelar evento", which is irreversible. A draft cannot be cancelled. A cancelled event cannot be edited, published or cancelled again.
- Only `published` events are visible on the storefront (F05), listed in the partner API (F06) and purchasable (F04).
- Editing is allowed while the event is `draft` or `published`. Capacity increases are always accepted. Capacity reductions are validated by F04 against occupied seats (R03). Price changes apply only to purchases made after the change (the price snapshot is taken by F04).
- Ownership (R13): the organizer list, the management page and every mutation (edit, publish, cancel) only operate on events whose owner is the logged-in organizer. Another organizer's event is treated as non-existent (`404`).
- Routes: `/organizer/events` (list), `/organizer/events/new` (create), `/organizer/events/{eventId}` (management page, R04).

**Experience:**
- **List** ("Meus eventos"): a table of the organizer's events sorted by start date, showing name, start date and time (`05/12/2026 21:00`), venue, status label (Rascunho / Publicado / Cancelado) and a link to the management page. Empty state: "Você ainda não criou eventos" with a "Criar evento" button.
- **Create**: a form with the five fields. On success the organizer is redirected to the new event's management page with the banner "Evento criado como rascunho".
- **Management page**: a header with the name, status label, date, venue, capacity and current price (`R$ 100,00`), followed by:
  - the edit form, prefilled (hidden for cancelled events);
  - "Publicar" (drafts only), which publishes immediately with the banner "Evento publicado";
  - "Cancelar evento" (published only), which opens a confirmation "Cancelar é irreversível: o evento sai da venda e os ingressos serão estornados ou cancelados. Confirmar?"; on confirmation the banner reads "Evento cancelado";
  - the check-in section (F07) and the dashboard section (F08).
- A cancelled event's management page shows "Evento cancelado — não pode mais ser editado" in place of the edit form and of the publish and cancel buttons.

**Error Handling:**
- Start date in the past or now, on create or edit: "A data de início precisa estar no futuro"; nothing is saved.
- Invalid capacity or price: "A lotação precisa ser um número inteiro maior ou igual a 1" / "O preço precisa ser maior que zero"; nothing is saved.
- Editing, publishing or cancelling a cancelled event (including by a direct request): rejected with "Evento cancelado não pode ser alterado"; the event is unchanged.
- Another organizer's event by list, URL or direct request: `404` page "Evento não encontrado", which contains no name, numbers or tickets of that event; mutations are rejected and change nothing.
- Concurrent publish and cancel, or a double submit: transitions are conditional on the current status, so exactly one succeeds and the other receives the matching rejection message.

### F04. Ticketing Core

**Consumes:**
- F03: event records (event id, status, capacity, current price in cents, owner id)
- F03: event capacity edit flow, to enforce capacity ≥ occupied seats
- F03: event cancellation transition, to run the ticket cascade

**Provides:**
- Purchase operation: input event id, channel (`storefront` or `partner`), buyer (participant user id for the storefront, buyer e-mail for partners) and card number; output ticket id, code and status `pending`; failures `invalid_request`, `event_not_available` and `sold_out`, checked in that order (used by F05, F06)
- Ticket records: ticket id (`tkt_` + 10 lowercase alphanumerics), code, event id, status (`pending`, `confirmed`, `declined`, `cancelled`, `refunded`), checkedIn flag and timestamp, price paid in cents, channel, buyer participant id or buyer e-mail, creation timestamp (used by F05, F06, F07, F08)
- Seat availability per event: occupied seats (pending + confirmed) and available seats (capacity − occupied, or 0 if the event is cancelled) (used by F05, F06, F08)
- Check-in marking operation: atomically sets checkedIn on a confirmed, not-yet-checked-in ticket and reports whether it was this call that set it (used by F07)

**Capabilities:**
- **Seat rules (R05):** occupied seats = tickets with status `pending` or `confirmed`. Available seats = capacity − occupied. For a cancelled event, available seats are 0.
- **Purchase (R06):** one ticket per purchase, created as `pending`, occupying a seat immediately. The response returns within 1 s and never waits for the gateway.
- **Validation before any ticket is created:** the card number must be exactly 16 digits (`^\d{16}$`) and the buyer e-mail (partner channel) must be valid; otherwise `invalid_request`. The event must exist and be `published`; otherwise `event_not_available`. There must be at least 1 available seat; otherwise `sold_out` (R07).
- **Capacity under concurrency (R07):** the availability check and the ticket insert run in one transaction, serialized per event at the database level (a row lock on the event, or an equivalent atomic conditional update). Occupied seats can never exceed capacity, whatever the number of concurrent requests or application processes. The automated suite includes a test that fires 30 concurrent purchases at a capacity-5 event and asserts exactly 5 successes and 25 `sold_out`, repeated over at least 10 fresh events.
- **Capacity edits (R03):** a capacity change requested through F03 is validated under the same per-event serialization as purchases. If the new capacity is below the occupied seats it is rejected, and the event keeps its previous capacity.
- **Price snapshot (R03):** each ticket stores the event's current price in cents at the moment it is created. Later price changes never alter existing tickets.
- **Ticket code (R09):** 8 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no `I`, `L`, `O`, `0`, `1`), unique across all events (enforced by a unique constraint, with regeneration on collision).
- **Simulated gateway (default mode, R08):** the decision is taken from the last 4 digits of the card:
  - `0001` → approved after a random 2–5 s;
  - `0002` → declined after 2–5 s;
  - `0003` → approved after 30–40 s;
  - `0004` → declined after 30–40 s;
  - any other ending → declined after 2–5 s.
  The full card number is never stored; only the last 4 digits and the scheduled decision are persisted.
- **Asynchronous answers:** each purchase schedules a persisted gateway attempt with a due time. A background worker in the application applies due answers at least once per second. Pending tickets survive a restart and still receive their answer afterwards.
- **Guarded transitions (R08, R11):** the gateway answer moves the ticket `pending → confirmed` or `pending → declined` only if the ticket is still `pending`, so a late answer changes nothing. Declined tickets stop occupying a seat.
- **Cancellation cascade (R11):** when F03 cancels an event, all its `confirmed` tickets become `refunded` and all its `pending` tickets become `cancelled`, in the same transaction as the cancellation. This sits well within the 10 s limit. Subsequent gateway answers for those tickets are ignored.
- **Check-in flag:** `checkedIn` defaults to `false`. Only the check-in marking operation sets it, and only on a `confirmed` ticket whose flag is still `false`, as a conditional update.
- **Test-only gateway timing:** an environment setting read only by the test suite may scale gateway delays down. The start command never sets it, so the evaluator always gets the delays listed above.

**Experience:**
- F04 has no screen of its own. Its behavior surfaces through the storefront (F05), the partner API (F06), check-in (F07), the dashboard (F08) and the edit form of F03.
- In F03's edit form, a capacity reduction below the occupied seats shows "A lotação não pode ser menor que as vagas ocupadas (N)", where N is the current number of occupied seats, and nothing is saved.
- The contract for this feature is verified through the automated test suite, run by the gates command, and through direct database inspection.

**Error Handling:**
- Concurrent purchases racing for the last seat: exactly one succeeds; the others get `sold_out` and no ticket row is created for them.
- Gateway answer for a ticket that is no longer `pending` (cancelled, refunded or already decided): ignored, and logged at info level with the ticket id.
- Worker crash or restart while tickets are pending: on restart, overdue gateway attempts are applied immediately; no ticket stays `pending` past its due time plus 5 s while the application is up.
- Ticket code collision: the insert is retried with a new code (up to 5 times) before failing the purchase with a server error.
- Capacity reduction racing with a purchase: both are serialized; the reduction is evaluated against the occupied seats after the purchase commits.

### F05. Storefront and My Tickets

**Consumes:**
- F02: participant accounts (user id, name), used as the storefront buyer
- F03: event records (event id, name, start date and time, venue, current price in cents, status)
- F04: purchase operation, ticket records (ticket id, code, event id, status, buyer participant id) and seat availability per event (available seats)

**Capabilities:**
- The storefront (`/`) lists only `published` events (no drafts, no cancelled events), sorted by start date ascending. It is visible to visitors and logged-in users alike.
- Each card shows name, start date and time (`05/12/2026 21:00`), venue, price (`R$ 100,00`) and "N vagas disponíveis" (R05). When available seats are 0, it shows "Ingressos esgotados" (R07).
- The event page (`/events/{eventId}`) is only reachable for published events. A draft, cancelled or unknown id shows `404` "Evento não disponível".
- Purchase (R06), for a logged-in participant only: the event page shows a form with "Número do cartão" (16 digits; spaces are stripped before validation) and a "Comprar" button. Each purchase buys exactly 1 ticket.
- When available seats are 0, the purchase form is replaced by "Ingressos esgotados". When a purchase attempt gets `sold_out` from F04, the page shows "Ingressos esgotados" as the response (R07).
- "Meus ingressos" (`/my-tickets`, R09) lists every ticket bought by the logged-in participant on the storefront, newest first, with event name, event date, status label and code. Partner purchases are never listed, even if the buyer e-mail matches the participant's e-mail.
- Status labels: `pending` → pendente, `confirmed` → confirmado, `declined` → recusado, `cancelled` → cancelado, `refunded` → estornado.
- The page reflects the current state on reload; no live update is needed.

**Experience:**
- A visitor opens the storefront, clicks an event and sees "Entre para comprar" with links to login and sign-up in place of the form.
- A participant enters the card number and clicks "Comprar". The button is disabled while submitting. On success they are redirected to "Meus ingressos" with the banner "Compra recebida — aguardando confirmação do pagamento", and the new ticket shows as pendente.
- After reloading 2–5 s later (card ending 0001), the ticket shows confirmado. A declined card shows recusado, and the seat is released.
- An organizer browsing the storefront sees events but no purchase form ("Compra disponível apenas para participantes").

**Error Handling:**
- Card number not exactly 16 digits: "O número do cartão precisa ter 16 dígitos"; no ticket is created and the form keeps focus.
- Sold out at submit time: "Ingressos esgotados"; no ticket is created.
- The event was cancelled or unpublished between page load and submit: "Este evento não está mais à venda"; no ticket is created.
- Session expired at submit: redirect to `/login`, returning to the event page afterwards; no ticket is created.
- Double click on "Comprar": the button is disabled after the first click, so a single submission creates a single ticket.

### F06. Partner API

**Consumes:**
- F03: event records (event id, name, start date and time, current price in cents, status)
- F04: purchase operation, ticket records (ticket id, code, event id, status, checkedIn) and seat availability per event (available seats)

**Capabilities:**
- Base address `$API` (documented in README). JSON in and out, `Content-Type: application/json`.
- Authentication: every route requires the `X-Api-Key` header to equal the configured partner key (documented default in README, overridable by environment). A missing or wrong key returns `401 {"error":"unauthorized"}`, checked before anything else on all three routes.
- `GET /api/partner/events` → `200` with an array of events that are `published` (drafts and cancelled events excluded, R02 and R11). Each item has exactly `id`, `name`, `startsAt` (ISO 8601 with offset, e.g. `2026-12-05T21:00:00-03:00`), `priceCents` (current price, integer) and `availableSeats` (F04 availability, R05). Sorted by `startsAt` ascending.
- `POST /api/partner/events/{eventId}/purchases` with `{"buyerEmail": string, "cardNumber": string}` → `202 {"ticketId","code","status":"pending"}` (R06). Errors are checked in this order after the key:
  1. `422 {"error":"invalid_request"}`: body not JSON, `buyerEmail` or `cardNumber` missing, e-mail malformed, or card not exactly 16 digits;
  2. `404 {"error":"event_not_available"}`: event unknown, `draft` or `cancelled`;
  3. `409 {"error":"sold_out"}`: no available seat (R07).
- `GET /api/partner/tickets/{ticketId}` → `200 {"ticketId","code","eventId","status","checkedIn"}` for tickets from any channel. An unknown id returns `404 {"error":"ticket_not_found"}`. `status` is the API value (`pending`, `confirmed`, `declined`, `cancelled`, `refunded`).
- Partner purchases are not linked to participant accounts, but count toward capacity, dashboard, check-in and cancellation exactly like storefront purchases.
- IDs are strings with prefixes `evt_` and `tkt_`.

**Experience:**
- A partner integrates with `curl` or any HTTP client: lists events, buys with a buyer e-mail and a card number, receives `202` with `pending` immediately, then polls `GET /api/partner/tickets/{ticketId}` until the status is `confirmed` or `declined`.
- Every error body is exactly `{"error":"<code>"}`, with no extra fields, so partners can branch on it.

**Error Handling:**
- Missing or invalid `X-Api-Key` on any route: `401 {"error":"unauthorized"}`, with no data leaked.
- Malformed body or invalid fields: `422 {"error":"invalid_request"}`, even if the event does not exist (validation runs before the event lookup).
- Unknown, draft or cancelled event on purchase: `404 {"error":"event_not_available"}`.
- No seat left, including when racing other requests: `409 {"error":"sold_out"}`; no ticket is created.
- Unknown ticket id: `404 {"error":"ticket_not_found"}`.

### F07. Check-in

**Consumes:**
- F03: event records (event id, status, owner id) and the event management page, where the check-in section is mounted
- F04: ticket records (code, event id, status, checkedIn) and the check-in marking operation

**Capabilities:**
- A check-in section on the event management page, with a "Código do ingresso" field and a "Validar" button. It is available to the event's owner only (R13).
- The input is trimmed and uppercased before lookup.
- The message is chosen by the first true condition, in this exact order (R10):
  1. the code does not exist, or belongs to another event → **Ingresso inválido para este evento**;
  2. the event is cancelled → **Evento cancelado**;
  3. the ticket is not `confirmed` (pending, declined, cancelled or refunded) → **Ingresso não confirmado**;
  4. the ticket was already checked in → **Ingresso já utilizado**;
  5. otherwise → **Entrada liberada**, and the ticket is marked checked in through F04's marking operation.
- The field stays available for cancelled events, so the ordered list above always applies.
- Tickets from both channels (storefront and partner API) are checked in identically.
- Concurrent submissions of the same valid code produce exactly one "Entrada liberada"; every other submission gets "Ingresso já utilizado".

**Experience:**
- The organizer types or pastes the code and presses Enter or "Validar". The page shows the message prominently: green for "Entrada liberada", red for every other message. The code that was checked is shown next to it, and the field is cleared and refocused for the next attendee.
- The dashboard on the same page reflects the new check-in after the reload that the form submission triggers.

**Error Handling:**
- Empty code: "Informe o código do ingresso"; nothing is checked.
- Code of another organizer's event: "Ingresso inválido para este evento"; the response reveals nothing about the other event.
- Another organizer submitting check-in on this event's URL: `404` "Evento não encontrado"; no ticket is marked.
- Double submit or two doors at once: the conditional marking guarantees a single entry.

### F08. Event Dashboard

**Consumes:**
- F03: event records (event id, status, owner id) and the event management page, where the dashboard section is mounted
- F04: ticket records (status, checkedIn, price paid in cents, event id) and seat availability per event (available seats)

**Capabilities:**
- A dashboard section on the event management page (R12), visible to the owner only (R13). It shows six numbers, computed from current ticket state on every page load, across both sales channels:
  - **Confirmados**: tickets with status `confirmed`, including those checked in;
  - **Pendentes**: tickets with status `pending`;
  - **Check-ins**: tickets with status `confirmed` and `checkedIn = true`;
  - **Vagas disponíveis**: F04 available seats (R05), 0 for a cancelled event;
  - **Receita**: sum of the price paid (per-ticket price snapshot) over `confirmed` tickets, formatted `R$ 350,00`;
  - **Estornados**: tickets with status `refunded`.
- `declined` and `cancelled` tickets count in none of the six numbers. Refunded tickets never count as revenue.

**Experience:**
- Six labeled tiles appear in a single row on desktop and wrap on mobile, with the labels exactly as above. Reloading the page refreshes the numbers.
- A new event shows Confirmados 0, Pendentes 0, Check-ins 0, Vagas disponíveis = capacity, Receita R$ 0,00 and Estornados 0.

## 7. Out of Scope

**Environments and operations**
- Deploying anywhere other than the local machine; staging and production environments; monitoring and alerting.
- High availability and horizontal scaling beyond what is needed to keep R07 valid (the guarantee itself is database-level, so it holds with multiple processes).

**Payments and communication**
- Real payment gateways or real card processing; storing full card numbers.
- Actual money movement for refunds: "estornado" is a ticket status only.
- E-mail, SMS, push notifications and receipts.

**Accounts**
- Organizer sign-up through the product: organizers come from the seed only.
- Password reset, e-mail verification, profile editing, social login and two-factor authentication.
- Partner key management UI, multiple partner keys and per-partner reporting.

**Events and tickets**
- More than one ticket per purchase, seat maps and seat categories or tiers.
- Ticket cancellation or transfer by the participant.
- Unpublishing a published event (back to draft), cancelling a draft, reopening a cancelled event, and deleting events.
- Filtering out events whose start date has already passed; the storefront and API rules depend only on the publication status.
- Undoing a check-in; check-in through the partner API.

**Experience**
- Native mobile apps and visual design quality: no criterion evaluates design.
- Real-time updates: reloading the page to see a new status is enough.
- Time zone selection: the product uses `America/Sao_Paulo` throughout.
- Internationalization: the interface is in Brazilian Portuguese only.

## 8. Dependency Graph

### Part 1: Dependency Table

| # | Feature | Priority | Dependencies |
|---|---------|----------|--------------|
| F01 | Foundation and Harness | 1 | None |
| F02 | Accounts and Access | 1 | F01 |
| F03 | Event Management | 1 | F02 |
| F04 | Ticketing Core | 1 | F03 |
| F05 | Storefront and My Tickets | 1 | F02, F03, F04 |
| F06 | Partner API | 1 | F03, F04 |
| F07 | Check-in | 1 | F03, F04 |
| F08 | Event Dashboard | 1 | F03, F04 |

### Part 2: Foundation Features
These features set up shared project infrastructure. In a greenfield project they must be implemented sequentially before or alongside any feature that depends on them:
- **F01 Foundation and Harness** — project scaffolding, container setup (Docker Compose), database and migrations, the start, stop and gates commands, the idempotent seed pipeline, the health endpoint, the test runner, AGENTS.md, CLAUDE.md and the README skeleton
- **F02 Accounts and Access** — users table and roles, password hashing, session middleware, login and logout, and the route guards for the organizer area and the participant area that every later feature relies on

### Part 3: Execution Waves
Features within the same wave can be built in parallel. A wave starts only after every feature in earlier waves is complete.

**Note:** Foundation features (see "Foundation Features" above) cannot run in parallel in a greenfield project even if they appear together in a wave — they share scaffolding files and must be implemented sequentially until the base is in place.

- **Wave 1**: F01
- **Wave 2**: F02
- **Wave 3**: F03
- **Wave 4**: F04
- **Wave 5**: F05, F06, F07, F08

### Part 4: Priority levels
- **1** = Essential — product does not work without it
- **2** = Important — significant value addition
- **3** = Desirable — incremental improvement

### Part 5: Mermaid Diagram

```mermaid
graph TD
  F01[F01 Foundation] --> F02[F02 Accounts]
  F02 --> F03[F03 Events]
  F03 --> F04[F04 Ticketing]
  F02 --> F05[F05 Storefront]
  F03 --> F05
  F04 --> F05
  F03 --> F06[F06 Partner API]
  F04 --> F06
  F03 --> F07[F07 Check-in]
  F04 --> F07
  F03 --> F08[F08 Dashboard]
  F04 --> F08
```

## 9. Acceptance Criteria

Each criterion has an ID that contracts map to. Rule references (R01–R13) point to the founder's brief.

### F01. Foundation and Harness
- [ ] **F01-AC01** — On a clean clone with only Docker, Git and Node.js LTS installed, the single start command makes `$WEB/health` return `200` and the storefront load at `$WEB`, with migrations applied and the seed loaded, in ≤ 10 minutes on a cold Docker cache and with no other step.
- [ ] **F01-AC02** — After the stop command, no port opened by the start command responds and `docker ps` lists no project container.
- [ ] **F01-AC03** — Running start → stop → start succeeds with no errors, including the seed step. Running the seed twice in a row produces no errors and no duplicate rows.
- [ ] **F01-AC04** — The gates command runs lint, type checks and the automated test suite and exits `0` on `main`. When a test is deliberately broken, it exits non-zero and names the failing stage.
- [ ] **F01-AC05** — With no `.env` file and no payment key configured, the default configuration starts and uses the simulated gateway.
- [ ] **F01-AC06** — `AGENTS.md` at the root contains the start, stop and gates commands, the project rules (R01–R13 summary) and the map of the artifacts. `CLAUDE.md` exists and points to `AGENTS.md`.
- [ ] **F01-AC07** — Start fails with a non-zero exit code and a message naming the cause when Docker is not running, and leaves no half-started containers.

### F02. Accounts and Access
- [ ] **F02-AC01** — Sign-up with name, e-mail and password creates a participant, logs them in and shows their name in the header.
- [ ] **F02-AC02** — Sign-up with an e-mail already registered (in any letter case) shows "E-mail já cadastrado" and creates no account. An invalid e-mail or a password under 8 characters is rejected with the field message.
- [ ] **F02-AC03** — Organizer A, organizer B and the seeded participant log in with the README credentials. A wrong password shows "E-mail ou senha inválidos".
- [ ] **F02-AC04** — After "Sair", opening `/my-tickets` redirects to `/login`.
- [ ] **F02-AC05** — (R13) A visitor opening any `/organizer/...` URL is redirected to `/login`. A logged-in participant gets `403` "Acesso restrito a organizadores", with no event data in the response body.
- [ ] **F02-AC06** — There is no route or form that creates an organizer. Every sign-up results in role `participant`.
- [ ] **F02-AC07** — The seed yields exactly 2 organizers and 1 participant with the README credentials, and re-running it does not duplicate them.

### F03. Event Management
- [ ] **F03-AC01** — (R01, R02, R04) Creating an event with a valid name, a future start, a venue, capacity 2 and price `100,00` saves it as Rascunho with price 10000 cents and redirects to its management page at `/organizer/events/{eventId}`.
- [ ] **F03-AC02** — (R01) Creating an event with yesterday's date is rejected with "A data de início precisa estar no futuro". Editing an existing event to a past date is rejected the same way, and nothing is saved.
- [ ] **F03-AC03** — (R01) Capacity 0, a non-integer capacity, price 0 or a negative price is rejected with the field message, and nothing is saved.
- [ ] **F03-AC04** — (R02) "Publicar" moves a draft to Publicado. The publish action is unavailable, and is rejected by direct request, for cancelled events.
- [ ] **F03-AC05** — (R03) Increasing the capacity is accepted and saved. Changing the price to `150,00` is accepted and the management page shows `R$ 150,00`.
- [ ] **F03-AC06** — (R11) "Cancelar evento" on a published event asks for confirmation and moves it to Cancelado. Afterwards the edit form, "Publicar" and "Cancelar evento" are not shown, and direct edit, publish or cancel requests are rejected with "Evento cancelado não pode ser alterado", leaving the event unchanged. Drafts show no cancel action.
- [ ] **F03-AC07** — (R13) Organizer B's "Meus eventos" does not list organizer A's events. Opening A's management URL as B shows `404` "Evento não encontrado", with none of A's event name, numbers or tickets in the response body. Direct edit, publish or cancel requests from B on A's event are rejected and change nothing.
- [ ] **F03-AC08** — (R04) The management page URL is stable across reloads and sessions, and holds the edit, publish and cancel controls plus the areas for check-in and dashboard.

### F04. Ticketing Core
- [ ] **F04-AC01** — (R06) A purchase on a published event with free seats creates exactly one ticket with status `pending`, a `tkt_` id and an 8-character code. It returns in < 1 s, before the gateway answers.
- [ ] **F04-AC02** — (R05) With capacity 2, one `pending` ticket and one `confirmed` ticket, the available seats are 0. When the pending ticket is declined, the available seats become 1. For a cancelled event, the available seats are 0.
- [ ] **F04-AC03** — (R07) A purchase when the available seats are 0 fails with `sold_out` and creates no ticket.
- [ ] **F04-AC04** — (R07) An automated test fires 30 concurrent purchases at a fresh capacity-5 event and gets exactly 5 successes and 25 `sold_out`, with 5 tickets in the database. It repeats on at least 10 fresh events with no failure, and runs inside the gates command.
- [ ] **F04-AC05** — (R08) The simulated gateway answers according to the card's last 4 digits: `0001` confirmed in 2–5 s, `0002` declined in 2–5 s, `0003` confirmed in 30–40 s, `0004` declined in 30–40 s, any other ending declined in 2–5 s. Each answer is verified on the ticket's status and timing.
- [ ] **F04-AC06** — (R08) A declined ticket no longer occupies a seat, and the event's available seats increase by 1.
- [ ] **F04-AC07** — A card number that is not exactly 16 digits (e.g. `123`) fails with `invalid_request` and creates no ticket. The full card number is not persisted anywhere.
- [ ] **F04-AC08** — (R03) A ticket bought at R$ 100,00 keeps a price paid of 10000 cents after the event's price changes to R$ 150,00. A ticket bought after the change has 15000.
- [ ] **F04-AC09** — (R03) Reducing the capacity below the occupied seats is rejected with "A lotação não pode ser menor que as vagas ocupadas (N)" and the capacity is unchanged. Reducing it to exactly the occupied seats is accepted.
- [ ] **F04-AC10** — (R11) Cancelling an event that holds 1 confirmed ticket and 1 pending ticket (card `0003`) leaves them `refunded` and `cancelled` within 10 s. After the gateway's due time passes (≥ 45 s after the purchase), the pending one is still `cancelled`.
- [ ] **F04-AC11** — (R02, R11) A purchase on a draft, cancelled or unknown event fails with `event_not_available` and creates no ticket.
- [ ] **F04-AC12** — (R09) Ticket codes are unique across all events (enforced by a database constraint) and use only the 31-character alphabet defined above.
- [ ] **F04-AC13** — The check-in marking operation sets `checkedIn` only on a `confirmed` ticket whose flag is `false`. Two concurrent calls on the same ticket result in exactly one success.
- [ ] **F04-AC14** — A ticket still `pending` when the application is stopped and started again receives its gateway answer after the restart.

### F05. Storefront and My Tickets
- [ ] **F05-AC01** — (R02) Logged out, the storefront lists published events with name, date and time, venue, `R$` price and available seats. Drafts and cancelled events are not listed, and their `/events/{eventId}` URL shows "Evento não disponível".
- [ ] **F05-AC02** — (R06) A logged-in participant buying with `4000000000000001` is redirected to "Meus ingressos", where the ticket shows pendente.
- [ ] **F05-AC03** — (R08, R09) After reloading "Meus ingressos" within 5 s, that ticket shows confirmado, with the event name and the 8-character code.
- [ ] **F05-AC04** — (R09) "Meus ingressos" lists only the logged-in participant's storefront tickets. Another participant's tickets and partner-API tickets are never shown.
- [ ] **F05-AC05** — (R07) When the event has 0 available seats, the event page shows "Ingressos esgotados" in place of the purchase form. A purchase submitted when the event sells out between page load and submit shows "Ingressos esgotados" and creates no ticket.
- [ ] **F05-AC06** — A card number with fewer or more than 16 digits shows "O número do cartão precisa ter 16 dígitos" and creates no ticket.
- [ ] **F05-AC07** — A visitor sees "Entre para comprar" in place of the purchase form, and a direct purchase request without a session creates no ticket.
- [ ] **F05-AC08** — Status labels shown are exactly pendente, confirmado, recusado, cancelado and estornado for `pending`, `confirmed`, `declined`, `cancelled` and `refunded`.

### F06. Partner API
- [ ] **F06-AC01** — Each of the three routes returns `401 {"error":"unauthorized"}` without the `X-Api-Key` header and with a wrong key.
- [ ] **F06-AC02** — (R02) `GET /api/partner/events` returns only published, non-cancelled events, each with exactly `id`, `name`, `startsAt` (ISO 8601 with offset), `priceCents` and `availableSeats`. A draft is absent; after publishing, it appears.
- [ ] **F06-AC03** — (R06) `POST /api/partner/events/{eventId}/purchases` with a valid body returns `202 {"ticketId","code","status":"pending"}`.
- [ ] **F06-AC04** — Purchase errors follow the order 422 → 404 → 409: `cardNumber` `"123"` returns `422 invalid_request` (even on an unknown event); a valid body on an unknown, draft or cancelled event returns `404 event_not_available`; a valid body on a sold-out event returns `409 sold_out`.
- [ ] **F06-AC05** — (R08) `GET /api/partner/tickets/{ticketId}` returns `200` with `ticketId`, `code`, `eventId`, `status` and `checkedIn` for tickets from both channels. The status moves from `pending` to `confirmed` within 5 s for card `0001`. An unknown id returns `404 {"error":"ticket_not_found"}`.
- [ ] **F06-AC06** — (R07) Two rounds, each on a fresh capacity-5 event, of 30 simultaneous purchases with `xargs -P 30` each return exactly 5 `202` and 25 `409`.
- [ ] **F06-AC07** — (R05) Immediately after a `202` with a `0004` card on a capacity-1 event, `availableSeats` is 0. After the decline (≤ 45 s), it is 1 again.

### F07. Check-in
- [ ] **F07-AC01** — (R10) A code that does not exist (e.g. `ZZZZZZZZ`), or a code of another event, shows "Ingresso inválido para este evento".
- [ ] **F07-AC02** — (R10, R11) On a cancelled event, a code of that event shows "Evento cancelado".
- [ ] **F07-AC03** — (R10) A code of this event whose ticket is pending, declined, cancelled or refunded, on a non-cancelled event, shows "Ingresso não confirmado".
- [ ] **F07-AC04** — (R10) A confirmed ticket shows "Entrada liberada" the first time and "Ingresso já utilizado" the second time.
- [ ] **F07-AC05** — (R10) Precedence holds: a code of another event shows "Ingresso inválido para este evento" even when the current event is cancelled, and a refunded ticket of a cancelled event shows "Evento cancelado", not "Ingresso não confirmado".
- [ ] **F07-AC06** — Lowercase input or input with surrounding spaces resolves to the same ticket. An empty input shows "Informe o código do ingresso".
- [ ] **F07-AC07** — (R13) Only the event owner can submit check-in. Another organizer submitting on the event's URL gets "Evento não encontrado", and no ticket is marked.

### F08. Event Dashboard
- [ ] **F08-AC01** — (R12) The management page shows the six labels Confirmados, Pendentes, Check-ins, Vagas disponíveis, Receita and Estornados. A brand-new event with capacity 5 shows 0, 0, 0, 5, R$ 0,00 and 0.
- [ ] **F08-AC02** — (R12) Confirmados counts confirmed tickets including checked-in ones. Check-ins counts only confirmed tickets with `checkedIn = true`. Pendentes counts pending tickets.
- [ ] **F08-AC03** — (R03, R12) Receita is the sum of each confirmed ticket's price paid. Two tickets at R$ 100,00 and one at R$ 150,00 show `R$ 350,00`.
- [ ] **F08-AC04** — (R12) Refunded tickets appear only in Estornados and never in Receita. Declined and cancelled tickets appear in none of the six numbers.
- [ ] **F08-AC05** — (R05, R12) Vagas disponíveis equals the capacity minus pending and confirmed tickets, and shows 0 for a cancelled event.
- [ ] **F08-AC06** — (R13) Organizer B opening organizer A's management URL sees none of the dashboard numbers.

### Cross-Feature Integration
Each dependency edge in Section 8 has at least one criterion below. The edge is written as `provider → consumer`.

- [ ] **XF01** (F01 → F02) — On a clean clone, the start command alone loads F02's seeded accounts: organizer A, organizer B and the participant log in with the README credentials. After stop and start, they still log in and are not duplicated.
- [ ] **XF02** (F02 → F03) — An event created by seeded organizer A belongs to A (owner id = A) and appears only in A's "Meus eventos". F02's guard keeps the participant and the visitor out of F03's pages (`403` and redirect, respectively) (R13).
- [ ] **XF03** (F03 → F04) — A draft created in F03 is rejected by F04's purchase with `event_not_available`. After publishing it in F03, the same purchase succeeds (R02).
- [ ] **XF04** (F03 → F04) — With occupied seats from F04 purchases, F03's edit form rejects a capacity below the occupied seats and accepts a higher one (R03). A price changed in F03 applies only to tickets bought afterwards (R03).
- [ ] **XF05** (F03 → F04) — Cancelling in F03 triggers F04's cascade: confirmed tickets become refunded and pending tickets become cancelled within 10 s, and a later gateway answer does not change them (R11).
- [ ] **XF06** (F02 → F05) — A participant created through F02's sign-up buys on the storefront and sees the ticket in "Meus ingressos". The seeded participant does not see it (R09).
- [ ] **XF07** (F03 → F05) — An event published in F03 appears on the storefront with its current price. After it is cancelled in F03, it disappears from the storefront and its event page no longer offers a purchase (R02, R11).
- [ ] **XF08** (F04 → F05) — A storefront purchase creates an F04 ticket shown as pendente and then confirmado within 5 s for card `0001`, with its code (R06, R08, R09). When F04 reports 0 available seats, the storefront shows "Ingressos esgotados", including when the seats are taken by partner-API purchases (R07). After cancellation, the participant's tickets show estornado or cancelado (R11).
- [ ] **XF09** (F03 → F06) — The partner listing follows F03's lifecycle: a draft is absent, the event is present after publishing with `priceCents` equal to the current price, and it is absent after cancellation, when a purchase returns `404 event_not_available` (R02, R11).
- [ ] **XF10** (F04 → F06) — `availableSeats` equals F04's available seats, counting pending tickets (R05). A `0004` decline frees the seat (R08). F04's per-event serialization holds over HTTP: 30 concurrent API purchases on capacity 5 give 5 `202` and 25 `409` (R07). `GET /api/partner/tickets/{ticketId}` reflects every F04 transition, including `refunded` and `cancelled` after cancellation (R11).
- [ ] **XF11** (F03 → F07) — The check-in section works on F03's management page for the owner only (R13). After the event is cancelled in F03, a code of that event shows "Evento cancelado" (R10, R11).
- [ ] **XF12** (F04 → F07) — Tickets created by F04 through either channel are checked in the same way: a confirmed partner-API ticket shows "Entrada liberada", a pending one shows "Ingresso não confirmado", and the F04 ticket's `checkedIn` becomes `true`, as visible through the partner API (R10).
- [ ] **XF13** (F03 → F08) — The dashboard appears on F03's management page for the owner only, and shows Vagas disponíveis 0 after F03 cancels the event (R05, R12, R13).
- [ ] **XF14** (F04 → F08) — The dashboard numbers equal F04's ticket state across both channels. For a capacity-3 event with 2 tickets at R$ 100,00 and 1 at R$ 150,00, all confirmed, it shows Confirmados 3, Pendentes 0, Check-ins 0, Vagas disponíveis 0 and Receita R$ 350,00 (R03, R12). After one ticket is marked checked in through F04's marking operation, Check-ins shows 1. After cancellation, Estornados equals the number of formerly confirmed tickets and Receita is R$ 0,00 (R11, R12).
