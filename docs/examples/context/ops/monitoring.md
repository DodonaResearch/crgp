---
title: "Monitoring and on call"
kind: "topic"
purpose: "Where Tablewise alerts go, the dashboards to watch and how the on-call rota works."
routes: ["alert", "dashboard", "logs", "on call", "incident", "paging"]
last_verified: "2026-11-20"
---

# Monitoring and on call

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

## Alerts

* Every alert pages the on-call engineer through the paging service.
* An alert that fires twice in a week without needing action is either tuned
  or deleted at the weekly review.

## Dashboards

| Dashboard | Shows | Watch it when |
|---|---|---|
| Error rate | 5xx responses per service, per minute | After every release |
| Booking funnel | Searches, holds and confirmed bookings | After a change to `booking-api` |
| Database | Connections, replication lag, slow queries | During a migration |

## Logs

Logs from every environment go to the hosted log service and are kept for 30
days. Personal data is masked before it leaves the service.

## On call

* One engineer is on call each week, Monday 09:00 to Monday 09:00.
* The on-call engineer may roll back without approval during an incident.
  Every other production change still follows [deployment.md](deployment.md).
* Write up every incident within two working days and link it from the
  archive.
