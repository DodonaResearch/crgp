# Project files

Every repository gets one instruction file, `AGENTS.md`, that every agent host
reads. It holds what is specific to that repository; shared facts stay in the
context and are reached by a pointer. This guide gives a template, a complete
example and the alias files that make every host read it.

```console
$ ls booking-api
AGENTS.md  CLAUDE.md  GEMINI.md
$ cat booking-api/CLAUDE.md
@AGENTS.md
```

## Two kinds of project file

CRGP has two places for project knowledge, and they do different jobs:

| File | Lives in | Read | Holds |
|---|---|---|---|
| `AGENTS.md` | The repository | Every session started in that repository | How to build, test and work in the code |
| `ops/projects/<name>.md` | The context | When a task needs the project in depth | Cross-cutting context: what the project is, where it runs, the decisions behind it |

An agent working inside the repository reads `AGENTS.md` and goes no further
for most tasks. An agent elsewhere, planning a change that affects the
project, reaches the context's project file through the index. Neither repeats
the other: each points to the other where they meet.

## The template

`crgp init` writes this template. Copy it into each repository and replace the
guidance under each heading.

```markdown
# AGENTS.md

Instructions for agents working in this repository. Every host reads this
file. A host that reads a different file name gets an alias file whose whole
content imports this one, for example a `CLAUDE.md` that contains only
`@AGENTS.md`.

Copy this file into each repository and replace the guidance under each
heading. Keep only what is specific to the project: rules that apply
everywhere belong in the root rules files, and facts about shared
infrastructure belong in the context's topic files.

## What this project is

One paragraph: what it does, who uses it and whether it is live.

## Build, test and run

* The commands to install dependencies, build, test and run locally.
* What must pass before a change is ready: formatting, linting, tests.

## Conventions

* Language, framework and style decisions an agent would otherwise guess.
* Where things live in the repository.

## Deployment

Point to the context instead of repeating it, for example: "Deploy rules:
read `ops/deployment.md` in the context."

## Things to avoid

* Actions that need a person's approval first.
* Files or directories an agent must not edit.
```

## A complete example

```markdown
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
```

What makes it work:

* **Commands an agent can run.** "`make test` runs the unit and integration
  tests" saves every session from discovering it.
* **Decisions an agent would otherwise guess.** Money in pence, migrations
  backwards compatible: each prevents a plausible mistake.
* **Pointers for shared facts.** Deployment is one line pointing at the topic
  file, so the procedure has one home.
* **Explicit limits.** The things to avoid name paths and people.

## Alias files

Hosts that read another file name get an alias whose entire content imports
`AGENTS.md`:

```sh
printf '@AGENTS.md\n' > CLAUDE.md
printf '@AGENTS.md\n' > GEMINI.md
```

Commit the aliases with the repository. Never add anything else to them; see
[Hosts](../about/hosts.md#alias-files) for why.

## Pointing at the context

Write pointers as context-relative paths, such as `ops/deployment.md`. Agents
connected to the MCP server read them with the `read_file` tool, and people can
find them in the context folder. If your agents have no MCP connection, use the
context's absolute location instead, for example
`~/contexts/tablewise/ops/deployment.md`.

A repository that needs one topic on every task can point straight at it:

```markdown
Deploy rules for this repository: read `ops/deployment.md` in the context
before any release work.
```

## Large repositories

In a monorepo, put the shared instructions in the root `AGENTS.md` and give a
subproject its own `AGENTS.md` only when it differs: another language, another
test command, another owner. Hosts that support nested instruction files read
the nearest one for the files they are working on. Give each nested file its
aliases too.

## Tools that add instructions

Some tools install instructions into project files when you set them up. Keep
such sections short: a heading naming the tool and a few lines pointing at the
tool's full instructions, which belong at user level where every host loads
them once. A project file should hold more about its project than about its
tools; the quarterly [audit](../about/audit.md#measures-you-check-by-hand)
checks this as project substance.

## The project file in the context

When a project needs more shared context than its `AGENTS.md` should carry,
give it a file under `ops/projects/`:

```markdown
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
```

Then list it in the index's project files section, by name in backticks:

```markdown
Project files live in `ops/projects/`: `booking-api`.
```

`crgp check` fails on a project file that is not listed.

## Next steps

* [Hosts](../about/hosts.md): how each host finds its instructions.
* [Connect agents](connect-agents.md): give each host the MCP server.
* [Migrate to CRGP](migrate.md): split an existing instruction file.
