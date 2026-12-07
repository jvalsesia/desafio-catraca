---
title: "Storefront reads live in their own read-only feature, and a draft or cancelled event's page is a real 404"
author: Julio
date: 2026-12-07
branch: feat/F04-ticketing-core
cost: { minutes: 14, tokens: 338644 }
id: l-d183c52b
scope: repo
status: active
src: agent
touches:
  - AGENTS.md
  - docker/nginx.conf
---

## Decided
- The public storefront list, the public event detail and "Meus ingressos" are a new read-only feature with its own queries port, instead of new methods on the event and ticket queries. F06, F07 and F08 are built in parallel and will edit the event and ticket traits and fakes, so a separate feature cannot conflict with them.
- A full page load of an event's public URL answers a real HTTP 404 (with the app document, no event data) when the event is a draft, cancelled, unknown or malformed, using a subrequest to the public detail route, the same way the organizer's per-event page already works.
- The storefront list and the participant's ticket list are not paginated: events are small and the PRD has no paging control.
- No migration and no seed for the storefront: existing indexes serve the queries, and a seeded published event would break "empty storefront" checks.
- Spaces in the card number are removed by the page; the API stays strict (exactly 16 digits).

## Tried and ruled out
- Adding list methods to the existing event and ticket queries: fewer files, but guaranteed merge conflicts with the other wave-5 features.
- Serving the SPA with 200 and only showing "Evento não disponível": curl and the browser would see different things than for the organizer pages.
- Paginating with previous/next: extra UI and tests the PRD does not ask for.

## Watch out
- The wave-5 features all touch the router, the composition root, the HTTP test assembly and AGENTS.md; keep both sides when resolving those conflicts.
- Any new page under /events/ answers 404 until nginx learns it.

In the code:
- docs/F05-storefront-and-my-tickets/spec.md (decisions D1, D6, D7, D11, D12), docs/F05-storefront-and-my-tickets/contract.md
- planned: backend/crates/*/src/storefront, docker/nginx.conf (/events/ location), frontend/src/pages/EventPage.tsx
