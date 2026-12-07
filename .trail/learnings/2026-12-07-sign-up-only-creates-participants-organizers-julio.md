---
title: "Sign-up only creates participants; organizers are seeded, never self-registered"
author: Julio
date: 2026-12-07
standing: true
id: l-23b1a145
scope: repo
status: active
src: init-review
---

## Decided
- There is deliberately no organizer sign-up path, and the organizer area rejects participants with 403 and no event data.
- In the code: Signup endpoint must force role `participant`. Organizer accounts come only from the seed (organizer A, B listed in README). Guard organizer routes: visitor redirects to /login, participant gets 403 'Acesso restrito a organizadores'.

_From PR #5 here, Dec 7._
