---
title: "Money is stored in integer cents, not decimals"
author: Julio
date: 2026-12-07
standing: true
id: l-aa3ef5f8
scope: repo
status: active
src: init-review
---

## Decided
- Event price entered as 100,00 is saved as 10000 cents.
- In the code: Convert pt-BR price input (e.g. '100,00') to integer cents before saving; reject price 0 or negative.

_From PR #6 here, Dec 7._
