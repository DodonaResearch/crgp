# Write a routing index

The routing index is the one context file most agents read on most tasks. A
good index is short, sends every kind of task to the right file in one step and
holds no facts of its own. This guide walks through a complete index for
Tablewise, a fictional team running a table-booking service, section by
section.

The full context it belongs to is in [the example](../examples/README.md).

## The complete index

```markdown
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
```

Sixty-one lines and 742 tokens. Every routed task pays for it once.

## Section by section

### Title and orientation

```markdown
# Tablewise operations index

The routing index for Tablewise, a table-booking service run by a team of six
engineers. ...
```

The first paragraph tells an agent arriving cold three things: what this
context covers, how to use the file (read it, then open only what the task
needs) and where facts live. Keep it to a paragraph. An agent that has read it
knows the protocol without having read any documentation.

### The protocol line

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 2 (Shared) and
implements no extensions yet. Limits: ...
```

State the specification version, the conformance level and the extensions the
context implements, as described in [Versioning](../about/versioning.md). Then
state the limits in plain words. Agents that know the budget write shorter
files.

### The companion file

```markdown
**Companion file.** [ORCHESTRATE.md](ORCHESTRATE.md) covers how agents work: ...
```

Facts and conduct live apart. One sentence draws the line ("how is it built?"
against "how should agents work?") so that an agent with a new fact or a new
rule knows which file it belongs in.

### No secret values

A standing reminder, with a link to the file that records where secrets live.
`crgp check` refuses lines that look like credentials, but the reminder stops
an agent trying in the first place.

### The routing table

```markdown
| If your task involves | Open |
|---|---|
| Deploying, releasing or rolling back any service | [ops/deployment.md](ops/deployment.md) |
...
| A production incident | [ops/monitoring.md](ops/monitoring.md), then [ops/deployment.md](ops/deployment.md) |
```

This is the heart of the index. How `crgp` reads it is set out in
[Routing](../about/routing.md#the-routing-table); how to write it well:

* **Describe the task.** The first column uses the words a person
  would use when asking for the work: "rolling back", "the database", "a
  secret". Those words are also what `crgp route` matches.
* **One row per kind of task.** Several rows may point at the same file. Here
  monitoring is reached both for alerts and for incidents.
* **Order matters in multi-file rows.** "A production incident" opens
  monitoring first, to find out what is wrong, then deployment, to roll back.
  The row's task load is the index plus both files.
* **Link with Markdown links.** Links are clickable for people and resolved
  exactly by `crgp`. Plain paths ending in `.md` also work in any column after
  the first.
* **Every topic gets a row.** `crgp check` fails on a topic file with no row.

```mermaid
flowchart LR
    subgraph Rows["Routing rows"]
        R1["Deploying, releasing,<br/>rolling back"]
        R2["Environments, servers,<br/>database, DNS"]
        R3["Alerts, dashboards,<br/>logs, on call"]
        R4["Where a secret is kept"]
        R5["A production incident"]
        R6["One project in depth"]
    end
    R1 --> D["ops/deployment.md"]
    R2 --> H["ops/hosting.md"]
    R3 --> M["ops/monitoring.md"]
    R4 --> S["ops/secrets-locations.md"]
    R5 -- "1" --> M
    R5 -- "2" --> D
    R6 --> P["ops/projects/README.md"]
    P -.-> B["ops/projects/booking-api.md"]
```

The line above the table tells an agent what to do when no row fits. Without
it, an agent that finds no row tends to load everything.

### Project files

```markdown
Project files live in `ops/projects/`: `booking-api`.
```

List every project file by its name without `.md`, in backticks. `crgp check`
fails on a project file that is neither listed here nor routed. Projects are
reached through the projects readme rather than a row each, so the routing
table stays short however many projects there are.

### Archive

List or summarise the archive and link each record. Every archive record must
be linked from at least one context file, or `crgp check` fails. As the
archive grows, summarise by kind ("incident write-ups since June 2026") and
link each record from the topic file it relates to instead.

### Maintaining this file

The last section is the amendment loop, written for the agent that is about to
change the context. It is the most important section for keeping the context
healthy, because it is read at exactly the moment a change is being made:

* propose, do not edit;
* propose in the same session;
* one home per fact;
* correct in place;
* verify before dating;
* prune as you add.

## Check it

```console
$ crgp check
crgp check: 0 error(s), 0 warning(s)
  index_lines: 61
  index_tokens: 742
  task_load_max_tokens: 1,475
  task_load_max_route: ops/monitoring.md + ops/deployment.md
  routes_over_budget: 0
  files: 9
  files_with_frontmatter: 7
  standing_files: 6
  stale_files: 0
```

Then try the routes an agent would take:

```console
$ crgp route "roll back a bad release"
Read OPERATIONS.md (742 tokens), then:
    9      405 tokens  ops/deployment.md  Deploying, releasing or rolling back any service
Load: index plus the top file 1,147 tokens; index plus all 1 shown 1,147 tokens; budget 8,000.
```

If a task you expect to be routine ranks the wrong file first, add its words
to the right row and to that file's `routes`.

## Common mistakes

| Mistake | Why it hurts | Fix |
|---|---|---|
| Facts in the index | Paid for on every task; drift with no verification date | Move them to a topic file and leave a row |
| A row per file instead of per task | Agents have to guess which file a task needs | Describe the task; let several rows share a file |
| Rows naming every file "to be safe" | Task load balloons | Name only what that task needs |
| No line for "no row fits" | Agents load the whole folder | Point to `crgp route` and `crgp search` |
| Section numbers as the only route | Numbers carry no meaning for routing | Keep old numbers in an extra column if links depend on them |

## Next steps

* [Write topic files](write-topic-files.md): the files the index routes to.
* [Write an orchestration file](write-an-orchestration-file.md): the companion
  file.
* [Routing](../about/routing.md): how rows are read and loads computed.
