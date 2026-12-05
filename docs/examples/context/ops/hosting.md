---
title: "Hosting and environments"
kind: "topic"
purpose: "Where each Tablewise environment runs, the database, DNS and who may change them."
routes: ["environment", "server", "staging", "production", "database", "postgres", "DNS", "domain"]
last_verified: "2026-12-01"
verified_note: "Database section checked against the provider console after the October upgrade."
---

# Hosting and environments

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

## Environments

| Environment | Where it runs | Who may deploy |
|---|---|---|
| Production | Managed containers, two regions (London primary, Dublin standby) | The release job, after approval |
| Staging | Managed containers, London | The pipeline, on every merge to `main` |
| Preview | One short-lived copy per pull request, deleted on merge | The pipeline |

## Database

* PostgreSQL 16, managed, with a hot standby in Dublin. The upgrade from 14 is
  recorded in [the archive](archive/2026-10-14-postgres-16-upgrade.md).
* The database owner is the platform lead. Ask before any write to production
  outside a migration.
* Point-in-time recovery covers the last 14 days.

## DNS

* `tablewise.example` and its subdomains are managed at the DNS provider.
* Changes go through a pull request on the infrastructure repository; nobody
  edits records by hand in the console.
