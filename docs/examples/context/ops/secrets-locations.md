---
title: "Where secrets are kept"
kind: "topic"
purpose: "Where each Tablewise credential lives and who can read it. Never the values."
routes: ["secret", "credential", "key", "password", "vault", "rotation"]
last_verified: "2026-11-25"
---

# Where secrets are kept

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

This file records where each secret lives. It never holds a value. If you
find a value in any context file, remove it, rotate the secret and tell a
steward.

| Secret | Kept in | Who can read it |
|---|---|---|
| Database credentials | The secrets manager, one entry per environment | The services and the platform lead |
| Payment provider keys | The secrets manager, production entry only | The `booking-api` service |
| CI deploy credential | The code host's protected environment settings | The release job |
| Paging service integration | The secrets manager | The monitoring stack |

## Rotation

* Rotate database credentials every 90 days and after anyone with access
  leaves.
* Rotate payment provider keys only with the payments owner present; a
  mistake stops bookings.
