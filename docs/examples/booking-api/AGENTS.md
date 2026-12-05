# AGENTS.md

Instructions for agents working in the `booking-api` repository. Every agent
host reads this file. Rules that apply everywhere live in the root rules
files; shared facts about hosting and deployment live in the Tablewise
context.

## What this project is

The service behind every Tablewise booking: availability search, table holds,
confirmation and payment capture. It is live. Background and the decisions
that shape it: `ops/projects/booking-api.md` in the context.

## Build, test and run

* `make setup` installs the toolchain and dependencies.
* `make test` runs the unit and integration tests against a local database.
* `make run` starts the API on port 8080 with seeded data.
* Before a change is ready: `make lint` and `make test` pass, and new
  behaviour has a test.

## Conventions

* Handlers live in `internal/http/`, business rules in `internal/booking/`,
  database access in `internal/store/`.
* Money is always an integer number of pence. Never use floating point.
* Every database migration is backwards compatible for one release.

## Deployment

Read `ops/deployment.md` in the context. Do not deploy from a session; the
release job does that after an engineer approves.

## Things to avoid

* Do not edit `internal/payments/` without a second review, as the
  orchestration file requires.
* Do not change hold expiry (seven minutes) without the product owner.
* Never commit a credential. Payment keys live in the secrets manager.
