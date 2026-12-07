---
title: "Another organizer's event returns 404, even on a full page load"
author: Julio
date: 2026-12-07
standing: true
id: l-bec7d378
scope: repo
status: active
src: init-review
---

## Decided
- Hiding the existence of other organizers' events was a deliberate rule, and it applies to direct page loads as well as API calls.
- In the code: For /organizer/events/{eventId}, respond 404 (not 403) when the event belongs to another organizer, in both API and server-rendered/full-load paths.

_From PR #6 here, Dec 7._
