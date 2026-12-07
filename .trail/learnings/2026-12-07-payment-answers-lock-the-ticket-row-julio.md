---
title: "Payment answers lock the ticket row, cancellation locks the event and settles tickets in id order"
author: Julio
date: 2026-12-07
branch: feat/F04-ticketing-core
cost: { minutes: 1, tokens: 2104 }
id: l-e7a59ca6
scope: repo
status: active
src: agent
---

## Decided
- A late gateway answer is applied by the worker under a lock on the ticket row, not the event row. Cancelling an event takes the event lock and settles its tickets in a fixed id order, so the two paths serialize on the same ticket rows and cannot deadlock.
- The simulated gateway decides at purchase time and the decision is stored with its due time; the worker only applies it once due. A restart loses nothing, and a late answer after cancellation is recorded as ignored.
- A ticket code collision is detected by the save returning zero rows; the purchase retries with a new code up to 5 times and the transaction stays usable.

## Tried and ruled out
- Making the worker lock the event row for every answer: it would serialize all answers of an event against purchases for no gain.

## Watch out
- The concurrency tests (30 buyers for 5 seats, capacity edit racing purchases) only mean something while the locking read stays FOR UPDATE; removing it makes both fail, which is the intended proof.
- The two browser-only capacity items cannot be exercised without a real browser; only vitest covers them.

In the code:
- backend/crates/usecase/src/*/purchase_ticket.rs, apply_payment_answers.rs and cancel_event.rs (use cases), backend/crates/infra/src/worker (payment worker), backend/crates/infra/tests (concurrency integration tests).
