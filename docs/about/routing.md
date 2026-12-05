# Routing

Routing brings each task the smallest set of context that serves it. An agent
reads one short index; the index names the files for the task at hand; the
agent opens those and nothing else. This page covers the routing table, how
task load is measured and the two tools that help when no row fits.

```console
$ crgp route "where is the database password kept"
Read OPERATIONS.md (742 tokens), then:
    6      280 tokens  ops/secrets-locations.md  Where a secret or credential is kept
    3      337 tokens  ops/hosting.md  Environments, servers, the database, DNS
Load: index plus the top file 1,022 tokens; index plus all 2 shown 1,359 tokens; budget 8,000.
```

## The routing table

The routing table lives in the index. It is an ordinary Markdown table whose
rows name context files:

```markdown
| If your task involves | Open |
|---|---|
| Deploying, releasing or rolling back any service | [ops/deployment.md](ops/deployment.md) |
| Environments, servers, the database, DNS | [ops/hosting.md](ops/hosting.md) |
| Alerts, dashboards, logs, the on-call rota | [ops/monitoring.md](ops/monitoring.md) |
| Where a secret or credential is kept | [ops/secrets-locations.md](ops/secrets-locations.md) |
| A production incident | [ops/monitoring.md](ops/monitoring.md), then [ops/deployment.md](ops/deployment.md) |
| One project in depth | [ops/projects/README.md](ops/projects/README.md), then that project's file |
```

The first column describes a kind of task in the words a person would use. The
other columns name the files to open, in reading order.

### How crgp reads it

* **Any table counts.** A routing table is any Markdown table in the index with
  a header row, a separator row and at least one data row that names a context
  file. The index may hold several such tables; their rows are combined.
  Tables whose rows name no context files, such as a table of contacts, are
  ignored.
* **Rows start at the margin.** Each table line must begin with `|` in the
  first column.
* **Links or plain paths.** A row names a file with a Markdown link, such as
  `[ops/hosting.md](ops/hosting.md)`, anywhere in the row, or with a plain path
  ending in `.md`, such as `ops/hosting.md`, in any column after the first.
* **Paths are relative to the index.** If the index sits in a subfolder, write
  paths from there.
* **Only real context files count.** A name that is not an existing file in the
  context is not a route. The index never routes to itself.
* **Several files per row.** A row may name several files, in the order they
  should be read. Its task load is the index plus every file it names.
* **Extra columns are fine.** A row may carry further columns, such as an
  owner or an old section number kept for existing links.

An index without a single routing row fails `crgp check`:

```console
$ crgp check
error    OPERATIONS.md: no routing table (a Markdown table whose rows name context files)
error    ops/deployment.md: no routing row in OPERATIONS.md
crgp check: 2 error(s), 0 warning(s)
```

### Every topic needs a row

A topic file with no routing row is a file no agent will find, so it fails the
check:

```console
$ crgp check
error    ops/monitoring.md: no routing row in OPERATIONS.md
```

Project files are routed through the projects readme and listed in the index
by name, so they need either a row or a mention in backticks. See
[The context](context.md#links-between-files).

## How an agent routes

```mermaid
flowchart TD
    S["Task arrives"] --> Q0{"Does it touch shared<br/>infrastructure or process?"}
    Q0 -- no --> W["Work from the root rules<br/>and the project's AGENTS.md"]
    Q0 -- yes --> I["Read the routing index"]
    I --> Q1{"Does a row fit?"}
    Q1 -- yes --> O["Open the files the row names,<br/>in order"]
    Q1 -- no --> R["crgp route / route tool<br/>crgp search / search tool"]
    R --> O
    O --> Q2{"Do those files point<br/>somewhere else?"}
    Q2 -- yes --> F["Open only what they point to"]
    Q2 -- no --> D["Do the task"]
    F --> D
```

Root rules should say this in one sentence, so every host follows it:

> Read the routing index before work that touches infrastructure, deployment
> or shared services, then open only the files its routing table names for
> your task.

The archive is opened only when a task needs a historical record.

## Task load

Task load is the number of tokens a task reads from the context: the index
plus the files one routing row names. It is the cost of following the
protocol, paid on every routed task, so CRGP keeps it under a budget.

* **Counting.** `crgp` estimates tokens as characters divided by
  `chars_per_token` (4 by default), rounded up. The estimate is deliberately
  simple: it is stable, the same on every machine and close enough to compare
  files and spot growth.
* **Budget.** `task_load_tokens` sets the budget, 10,000 by default. The
  example context sets 8,000.
* **Checking.** `crgp check` computes the load of every routing row and warns
  for each row over budget. Its measures name the heaviest row:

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

When a row goes over budget, the usual fixes are to split the heaviest file by
subtopic, move dated material to the archive, or point the row at fewer files.
See [Audit](audit.md#task-load-largest).

The index itself is part of every task load, which is why it has its own line
limit (150 by default). Keep it to routing and a short orientation.

## crgp route

`crgp route` ranks the topic, project and readme files for a task described in
plain words, and reports what loading them would cost.

```console
$ crgp route "an alert is paging the on-call engineer"
Read OPERATIONS.md (742 tokens), then:
    9      328 tokens  ops/monitoring.md  Alerts, dashboards, logs, the on-call rota
Load: index plus the top file 1,070 tokens; index plus all 1 shown 1,070 tokens; budget 8,000.
```

Each line shows a score, the file's load in tokens, its path, and its routing
row (or its title when it has no row). The final line gives two loads: the
index plus the top file, and the index plus every file shown. If the larger of
the two goes over budget, `route` adds a warning and the advice to open only
what the task needs.

### How files are ranked

The task is split into words. Common words such as "the", "where" and "how"
are dropped, and the rest are reduced to a simple stem, so "deploying",
"deployed" and "deploys" all match "deploy". Each remaining word scores once
per file, at the weight of the best field it appears in:

| Field | Weight |
|---|---|
| The file's `routes` | 3 |
| The task text of the file's routing row | 3 |
| The file's `title` | 2 |
| The file's name | 2 |
| The file's `repos` | 2 |
| The file's `purpose` | 1 |

Files are sorted by score, then by path. `--limit` sets how many are shown (3
by default). Because ranking is by words, the best way to improve it is to add
the words people actually use to a file's `routes` and to its routing row.

When nothing matches, `route` says so and sends the agent to the table:

```console
$ crgp route "buy a domain"
No topic file matches "buy a domain". Read OPERATIONS.md and its routing table.
```

## crgp search

`crgp search` finds files without loading them. It matches a case-insensitive
substring against each file's title, purpose, routes and repos, and then
against its headings:

```console
$ crgp search rolling
ops/deployment.md	Rolling back
```

A match in the frontmatter prints the path alone; a match in a heading prints
the path, a tab and the heading. Topics and projects are searched by default;
`--topics`, `--projects` and `--archive` choose the scopes explicitly.

```console
$ crgp search upgrade --archive
ops/archive/2026-10-14-postgres-16-upgrade.md
```

## Next steps

* [Write a routing index](../guides/write-a-routing-index.md): a full index
  for a fictional team, explained section by section.
* [Audit](audit.md): every measure and what to do when it is over.
* [CLI reference](../reference/cli.md#crgp-route): every flag and the JSON
  output of `route` and `search`.
