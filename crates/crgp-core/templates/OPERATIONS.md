# Operations index

The routing index for this context. It gives a short orientation and a table
that sends each kind of task to the topic files it needs. Agents read this
file first, then open only the files their task calls for. Facts live in the
topic files under `ops/`; this file holds routing and nothing else.

**Protocol.** This context follows CRGP 2026-12-05. Limits: the index stays
within 150 lines; a task load (this index plus one topic file, at 4 characters
a token) stays within 10,000 tokens; every topic file is verified at least
every 90 days. Run `crgp audit` to see the current measures.

**Companion file.** [ORCHESTRATE.md](ORCHESTRATE.md) covers how agents work:
who leads, how work is divided and the standing process rules. This file
answers "how is it built?"; ORCHESTRATE.md answers "how should agents work?".

**No secret values.** The context records where a secret is kept, never the
secret itself.

## Routing table

When no row fits, run `crgp route 'your task'` to rank the topic files, or
`crgp search 'text'` to match titles, purposes, routes and headings.

| If your task involves | Open |
|---|---|
| Deploying a service, cutting a release, rolling back | [ops/deployment.md](ops/deployment.md) |
| One project in depth | [ops/projects/README.md](ops/projects/README.md), then that project's file |

## Project files

Project files live in `ops/projects/`. There are none yet. When you add one,
list it here by its file name without the extension, in backticks.

## Archive

Dated records live in `ops/archive/`. Open them only when a task needs the
history. Records so far: [context created](ops/archive/{{today}}-context-created.md).

## Changing this context

* Every change is an amendment. Propose it with `crgp propose --from <working
  copy>` or the `propose_amendment` MCP tool; a steward applies or rejects it
  with `crgp review`.
* Give every fact one home. A new topic file needs a row in the routing table;
  a new project file needs a place in the list above.
* Update `last_verified` in a file's frontmatter only after checking the whole
  file against reality.
* Prune as you add. Move records that are no longer standing facts to the
  archive, and remove text that is stale or said elsewhere.
