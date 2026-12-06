---
title: "Deployment"
kind: "topic"
purpose: "How Tablewise services are built, released and rolled back, and who approves a release."
routes: ["deploy", "release", "rollback", "pipeline", "CI", "hotfix"]
last_verified: "2026-11-28"
---

# Deployment

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

## Pipeline

Every service builds and deploys through the same pipeline in the code host's
CI. A push to any branch runs formatting, linting, unit tests and a container
image build. A merge to `main` deploys to staging automatically.

## Releasing to production

1. Tag the commit on `main` as `vYYYY.MM.DD.N`, for example `v2026.11.28.1`.
2. The tag runs the release job, which promotes the staging image to
   production. It does not rebuild.
3. The release job waits for one approval from an engineer on the release
   rota before it promotes.
4. Watch the error rate dashboard for 15 minutes after the promotion. See
   [monitoring.md](monitoring.md#dashboards).

Releases go out Monday to Thursday, 09:00 to 16:00 UK time. Outside those
hours, release only to fix an incident.

## Rolling back

* Re-run the release job for the previous tag. It promotes the earlier image
  in about two minutes.
* A rollback does not reverse a database migration. Migrations are written to
  be backwards compatible for one release, so the previous image runs against
  the new schema. If a migration must be reversed, ask the database owner
  first.

## Hotfixes

Branch from the production tag, fix, tag as the next `N` for the day and
release through the same job. Merge the fix back to `main` the same day.
