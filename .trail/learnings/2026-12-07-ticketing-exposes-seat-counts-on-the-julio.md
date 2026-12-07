---
title: Ticketing exposes seat counts on the organizer event API and reports the capacity error with the occupied number
author: Julio
date: 2026-12-07
branch: main
cost: { minutes: 1, tokens: 1445 }
id: l-437b062b
scope: repo
status: active
src: agent
---

## Decided
- The organizer's single-event answer carries the occupied and available seats, so the seat rule can be checked over HTTP before the storefront and partner API exist, and the dashboard finds the numbers ready.
- Reducing capacity below the occupied seats is a field error on capacity that also carries the current occupied number, so the edit form can say "A lotação não pode ser menor que as vagas ocupadas (N)" next to the field, with the N counted under the event lock.
- Purchases, the gateway and check-in marking are proven by named backend integration tests run by the gates command; the live stack is checked through the organizer API and psql with tickets inserted directly. No purchase route or CLI is added just for verification.
- In the code: `EventOutput` gains `occupiedSeats` / `availableSeats`; rejection body is `422 {"error":"validation_failed","fields":{"capacity":"capacity_below_occupied"},"occupiedSeats":N}`, via a numeric `params` list on `AppError` flattened only in `infra/src/http/error.rs`; frontend `ApiError.params`.

## Tried and ruled out
- A 409 with its own code: the message would show as a banner instead of next to the Lotação field.
- Re-reading the event after a plain field error to get N: a purchase between the two calls makes N stale.
- Keeping seats behind an internal port only: nothing on the live stack could show availability until wave 5.
- A purchase subcommand in the API binary, or a test-only purchase route behind a flag: both add production surface and overlap the storefront and partner features.

## Watch out
- Every other error body must stay unchanged: `params` is empty everywhere except the capacity error, and partner errors must stay exactly `{"error":"<code>"}`.
