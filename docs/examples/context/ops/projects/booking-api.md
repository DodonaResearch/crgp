---
title: "Booking API"
kind: "project"
purpose: "What the booking API does, how it is built and the decisions that shape it."
routes: ["booking", "reservation", "availability", "payments"]
last_verified: "2026-11-28"
repos: ["booking-api"]
---

# Booking API

Part of the context. Index: [OPERATIONS.md](../../OPERATIONS.md).

## What it is

The service behind every booking: availability search, table holds,
confirmation and payment capture. It is live and takes about 4,000 bookings a
day.

## How it runs

* Runs in production and staging as described in
  [hosting.md](../hosting.md#environments).
* Deploys through the shared pipeline in [deployment.md](../deployment.md).
* Payment provider keys: see [secrets-locations.md](../secrets-locations.md).

## Decisions

* **Holds expire after seven minutes.** Longer holds cut availability on busy
  evenings; shorter ones failed slow card checks.
* **Payments are captured at confirmation, never at hold.** Refunds for
  abandoned holds were the largest source of support tickets before this.
* **Every change to payment code gets a second review** by a different model
  and then a named engineer, as set out in the orchestration file.
