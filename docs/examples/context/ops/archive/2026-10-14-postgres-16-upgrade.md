---
title: "PostgreSQL 16 upgrade"
kind: "archive"
purpose: "Record of the October 2026 database upgrade from PostgreSQL 14 to 16."
last_verified: "2026-10-14"
---

# PostgreSQL 16 upgrade

Part of the context. Index: [OPERATIONS.md](../../OPERATIONS.md).

Completed on 14 October 2026 by the platform lead, with the booking API in
read-only mode for 11 minutes.

## What was done

1. Restored the previous night's backup to a scratch instance and ran the
   upgrade there first. The full test suite passed against it.
2. Put the booking API into read-only mode at 06:00.
3. Upgraded the primary in place, then rebuilt the Dublin standby from it.
4. Lifted read-only mode at 06:11. No bookings were lost.

## What changed for agents

The standing facts moved to [hosting.md](../hosting.md#database). This record
is kept only for history.
