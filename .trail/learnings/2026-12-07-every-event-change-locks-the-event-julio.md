---
title: Every event change locks the event row and saves in one transaction
author: Julio
date: 2026-12-07
standing: true
id: l-3680de9b
scope: repo
status: active
src: init-review
---

## Decided
- Event edits, publishing and cancelling must not race with each other, so the team reads the event with a row lock and saves within the same unit of work.
- In the code: When adding event-mutating code, load the event with `SELECT ... FOR UPDATE` inside the Unit of Work and persist in that same transaction. Do not read outside the transaction.

_From PR #6 here, Dec 7._
