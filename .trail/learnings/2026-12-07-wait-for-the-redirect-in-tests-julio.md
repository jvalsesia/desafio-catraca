---
title: Wait for the redirect in tests instead of reading the URL right after the page renders
author: Julio
date: 2026-12-07
standing: true
id: l-1a598d48
scope: repo
status: active
src: init-review
---

## Watch out
- A login test failed intermittently because the header showed the logged-in link before the redirect effect had changed the URL. The app was correct; the test read the URL too early.
- In the code: In frontend tests (LoginPage.test.tsx, SignupPage.test.tsx) wrap URL/location assertions after a redirect in `waitFor`. Do not assert right after `findBy` of 'Sair'. Verify with repeated frontend runs.

_From PR #7 here, Dec 7._
