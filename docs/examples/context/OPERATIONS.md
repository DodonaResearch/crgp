# Tablewise operations index

The routing index for Tablewise, a table-booking service run by a team of six
engineers. It gives a short orientation and a table that sends each kind of
task to the files it needs. Read this file first, then open only the files
your task calls for. Facts live in the topic files under `ops/`; this file
holds routing and nothing else.

**Protocol.** This context follows CRGP 2026-12-05 at Level 2 (Shared) and
implements no extensions yet. Limits: the index stays within 150 lines; a task
load (this index plus the files one row names, at 4 characters a token) stays
within 8,000 tokens; every topic and project file is verified at least every
90 days. Run `crgp audit` for the current measures.

**Companion file.** [ORCHESTRATE.md](ORCHESTRATE.md) covers how agents work:
who leads, how work moves between agents and the standing process rules. This
file answers "how is Tablewise built?"; ORCHESTRATE.md answers "how should
agents work on it?".

**No secret values.** The context records where each secret is kept, never
the secret itself. See [ops/secrets-locations.md](ops/secrets-locations.md).

## Routing table

When no row fits, run `crgp route 'your task'` to rank the topic files, or
`crgp search 'text'` to match titles, purposes, routes and headings.

| If your task involves | Open |
|---|---|
| Deploying, releasing or rolling back any service | [ops/deployment.md](ops/deployment.md) |
| Environments, servers, the database, DNS | [ops/hosting.md](ops/hosting.md) |
| Alerts, dashboards, logs, the on-call rota | [ops/monitoring.md](ops/monitoring.md) |
| Where a secret or credential is kept | [ops/secrets-locations.md](ops/secrets-locations.md) |
| A production incident | [ops/monitoring.md](ops/monitoring.md), then [ops/deployment.md](ops/deployment.md) |
| One project in depth | [ops/projects/README.md](ops/projects/README.md), then that project's file |

## Project files

Project files live in `ops/projects/`: `booking-api`.

## Archive

Dated records live in `ops/archive/`. Open them only when a task needs the
history. Records so far:
[PostgreSQL 16 upgrade, October 2026](ops/archive/2026-10-14-postgres-16-upgrade.md).

## Maintaining this file

* Every change is an amendment. Propose it with `crgp propose --from <working
  copy>` or the `propose_amendment` MCP tool; a steward applies or rejects it
  with `crgp review`.
* When you change something this context describes, propose the update in
  the same session. Do not leave it for later.
* Give every fact one home. A new topic file needs a row in the routing table;
  a new project file needs its name in the list above.
* When a fact turns out to be wrong, correct it in place. Do not append a
  contradiction below it.
* Update `last_verified` only after checking the whole file against the live
  system.
* Prune as you add. Move records that are no longer standing facts to the
  archive, and remove text that is stale or said elsewhere.
