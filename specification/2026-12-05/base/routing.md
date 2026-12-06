# Routing

Routing brings each task the smallest set of context that serves it. An agent reads one
short index; the index's routing table names the files for the task at hand; the agent
opens those files and nothing else. This page specifies the index, the exact rules by
which the routing table is read from it, how task load is estimated and held to a
budget, and how hosts and agents route.

## The index

The index is the context file, `OPERATIONS.md` by default, that every routed task reads
first.

* The index **MUST** contain at least one routing row, as defined in
  [The routing table](#the-routing-table). An index with none is a check error.
* The index **SHOULD** stay within the configured line limit, `index_lines`, which
  defaults to 150 lines. An index over the limit is a check warning and **MUST NOT** be
  a check error. Lines are counted as in [Line counting](#line-counting).
* The index **SHOULD** hold routing and a short orientation only. Facts belong in topic
  files, where they are routed and verified.
* The index **SHOULD** carry the context's protocol statement
  ([Versioning](versioning.md#declaring-a-version-in-a-context)), the extensions it
  implements, a list of project files, and links to the archive records.
* The index **SHOULD** say how to maintain it: that every change is an amendment, that a
  new topic needs a routing row and a new project needs a listing.

**Non-normative.** An index for Tablewise:

```markdown
# Tablewise operations index

The routing index for Tablewise. Read this file first, then open only the files your
task calls for. Facts live in the topic files under `ops/`.

**Protocol.** This context follows CRGP 2026-12-05 at Level 2 (Shared) and implements
no extensions yet.

**Companion file.** [ORCHESTRATE.md](ORCHESTRATE.md) covers how agents work.

## Routing table

| If your task involves | Open |
|---|---|
| Deploying, releasing or rolling back any service | [ops/deployment.md](ops/deployment.md) |
| Environments, servers, the database, DNS | [ops/hosting.md](ops/hosting.md) |
| Where a secret or credential is kept | [ops/secrets-locations.md](ops/secrets-locations.md) |
| A production incident | [ops/monitoring.md](ops/monitoring.md), then [ops/deployment.md](ops/deployment.md) |
| One project in depth | [ops/projects/README.md](ops/projects/README.md), then that project's file |

## Project files

Project files live in `ops/projects/`: `booking-api`.

## Archive

[PostgreSQL 16 upgrade, October 2026](ops/archive/2026-10-14-postgres-16-upgrade.md).
```

## The routing table

The routing table is the set of routing rows found in the index. It is defined by the
procedure below, which an implementation **MUST** follow exactly, so that every
implementation finds the same rows and the same files in each row.

The first cell of a row describes a kind of task, in the words a person would use. The
other cells name the files to open, in reading order. A row **MAY** name several files,
and **MAY** carry further columns, such as an owner or a legacy section number kept for
existing links. An index **MAY** hold several tables; their rows are combined. Tables
whose rows name no context file, such as a table of contacts, are not part of the
routing table.

### Procedure

The input is the text of the index, the index's own path, and the set of **routable
files**: the context files that meet the [file requirements](context.md#file-requirements).
An implementation **MAY** exclude files whose names break their naming rule from the
routable files, since such files are check errors in any case.

```mermaid
flowchart TD
    A["Split the index into lines"] --> B["Group consecutive lines that begin with | into blocks"]
    B --> C{"At least two lines,<br/>second is a separator row,<br/>header has two or more cells?"}
    C -- no --> X["Not a table: skip the block"]
    C -- yes --> D["For each data row:<br/>split into cells"]
    D --> E["Collect references:<br/>links in every cell,<br/>plain paths in cells after the first"]
    E --> F["Resolve each reference<br/>against the index's folder"]
    F --> G{"A routable file, not the index,<br/>not already in the row?"}
    G -- yes --> H["Append to the row's files"]
    G -- no --> I["Discard"]
    H --> J{"Row names at least one file?"}
    I --> J
    J -- yes --> K["A routing row"]
    J -- no --> L["Not a routing row"]
```

1. **Lines.** Split the index text into lines at each line feed. Remove one carriage
   return from the end of each line, if present.
2. **Blocks.** A **table line** is a line whose first character is `|`. Leading
   whitespace is not permitted. A **block** is a maximal run of consecutive table lines.
3. **Cells.** The cells of a table line are found by removing surrounding whitespace
   from the line, removing one leading `|` and one trailing `|` if present, splitting the
   remainder at every `|`, and removing surrounding whitespace from each part. No escape
   sequence protects a `|`.
4. **Tables.** A block is a **table** when it has at least two lines, its first line has
   at least two cells, and its second line is a **separator row**: a line every cell of
   which matches `^\s*:?-+:?\s*$`. Any other block is skipped.
5. **Data rows.** The data rows of a table are its lines after the second.
6. **References.** For each data row, take its cells in order. For each cell, collect
   first every **link** in the cell, left to right, and then, for every cell except the
   first, every **plain path** in the cell, left to right:
   * A link is a match of `\[([^\]]*)\]\(([^)\s]+)\)`; its reference is the second
     captured group.
   * Plain paths are found in the cell's text after each link match has been replaced
     by a single space. A plain path is a match of
     `` (?<=^|[\s`,(])[A-Za-z0-9_][A-Za-z0-9_./-]*\.md(?=$|[\s`,).;:]) ``, where `\s` is any
     character with the Unicode White_Space property. Matches are found left to right,
     each starting where the previous one ended; the characters before and after a match
     are not part of it, so two plain paths may share the character between them.
7. **Resolution.** Resolve each reference:
   1. Remove everything from the first `#`.
   2. Discard the reference if what remains is empty, begins with a URI scheme matched
      by `^[a-z]+:`, or begins with `~` or `/`.
   3. Join it to the folder containing the index, if the index is not at the root, and
      normalise it lexically: remove empty and `.` segments, and let each `..` segment
      remove the segment before it. Discard the reference if a `..` would leave the
      context root or if no segment remains.
8. **Selection.** Append the resolved path to the row's files if it is a routable file,
   is not the index, and is not already among the row's files.
9. **Rows.** A data row whose files are not empty is a **routing row**. Its **task** is
   the text of its first cell. A data row with no files is not part of the routing table.
10. **Combination.** The routing table is every routing row of every table, in the order
    they appear in the index.

A context **has a routing table** when it has at least one routing row.

### Examples

| Row | Files, in order |
|---|---|
| `\| Deploying \| [ops/deployment.md](ops/deployment.md) \|` | `ops/deployment.md` |
| `\| Servers \| ops/hosting.md \|` | `ops/hosting.md` |
| `` \| Secrets \| `ops/secrets-locations.md`, then ops/hosting.md \| `` | `ops/secrets-locations.md`, `ops/hosting.md` |
| `\| Incident \| ops/monitoring.md ops/deployment.md \|` | `ops/monitoring.md`, `ops/deployment.md` |
| `\| A \| [guide](https://example.org/a.md) ops/missing.md [b](ops/b.md) \|` | `ops/b.md`, when `ops/missing.md` does not exist |
| `\| ops/hosting.md \| Owner \|` | None: a plain path in the first cell is not a reference |
| `\| Index \| [OPERATIONS.md](OPERATIONS.md) \|` | None: the index never routes to itself |

A block without a separator row, a table with a single column, and prose links outside
any table produce no routing rows.

### Line counting

Where this specification counts the lines of a file, a line is terminated by a line
feed (U+000A), a carriage return (U+000D), a carriage return followed by a line feed, a
line tabulation (U+000B), a form feed (U+000C), U+001C, U+001D, U+001E, a next line
(U+0085), a line separator (U+2028) or a paragraph separator (U+2029). Text after the
last terminator counts as a line when it is not empty. An empty file has no lines.

## Task load

Task load is the number of tokens a routed task reads from the context: the index plus
the files one routing row names. It is the cost of following the protocol, paid on every
routed task, so CRGP holds it to a budget.

### Token estimate

The **token estimate** of a text is the number of Unicode scalar values in it, divided by
`chars_per_token` and rounded up:

```text
tokens(text) = ceil(characters(text) / chars_per_token)
```

`chars_per_token` defaults to 4. The estimate is computed over the whole file, including
its frontmatter. It is deliberately simple: stable, identical on every machine and close
enough to compare files and spot growth.

| Text | Characters | Tokens at 4 |
|---|---|---|
| An empty file | 0 | 0 |
| `# Deployment` | 12 | 3 |
| A file of 4,101 characters | 4,101 | 1,026 |

### Load of a routing row

The **task load** of a routing row is the token estimate of the index plus the token
estimate of every file the row names:

```text
load(row) = tokens(index) + sum of tokens(file) for each file in row.files
```

Rows that name the same files in the same order are the same **route**, and are counted
once wherever routes are counted.

### Load budget

* The load budget, `task_load_tokens`, defaults to 10,000 tokens.
* A context **SHOULD** keep the load of every routing row within the budget.
* A routing row whose load exceeds the budget is a check warning and an audit finding.
  It **MUST NOT** be a check error.
* A topic file **SHOULD** keep each routed task within the budget; when it does not, the
  usual remedies are to split the file by subtopic, move dated material to the archive,
  or point the row at fewer files.

**Example.** An index of 742 tokens and a row naming `ops/monitoring.md` (328 tokens)
and `ops/deployment.md` (405 tokens) has a load of 1,475 tokens.

## Host behaviour

When a task touches what the context describes, the agent:

1. **MUST** read the index;
2. **MUST** open the files that the routing row fitting its task names, in order;
3. **SHOULD** open further context files only when the files it has opened point to
   them;
4. **SHOULD** open archive records only when the task needs a historical record.

When no row fits, the agent **MAY** use routing assistance, such as the `route` and
`search` tools of the [MCP binding](../bindings/mcp.md#tools), and **SHOULD** otherwise
choose from the index.

```mermaid
flowchart TD
    S["Task arrives"] --> Q0{"Does it touch what<br/>the context describes?"}
    Q0 -- no --> W["Work from the root rules<br/>and the repository instruction file"]
    Q0 -- yes --> I["Read the index"]
    I --> Q1{"Does a routing row fit?"}
    Q1 -- yes --> O["Open the files the row names, in order"]
    Q1 -- no --> R["Routing assistance:<br/>route or search"]
    R --> O
    O --> Q2{"Do those files point elsewhere<br/>for this task?"}
    Q2 -- yes --> F["Open only what they point to"]
    Q2 -- no --> D["Do the task"]
    F --> D
```

Root rules files **SHOULD** state this behaviour in one sentence, so every host follows
it:

> Read the routing index before work that touches infrastructure, deployment or shared
> services, then open only the files its routing table names for your task.

## Routing assistance

An implementation **MAY** offer routing assistance: ranking context files for a task
described in plain words, or matching text against file metadata and headings.

* Routing assistance **MUST NOT** return file contents beyond the metadata it matched,
  so that it never costs more than the files it suggests.
* Routing assistance that ranks files **SHOULD** report the token estimate of each file
  it returns and whether the index plus those files exceeds the load budget.
* Routing assistance **SHOULD** consider topic files, project files and the readme, and
  **SHOULD NOT** return archive records unless asked to.
* The ranking method is implementation-defined.

**Non-normative.** `crgp route` splits a task into lowercase words, drops common words
such as "the", "where" and "how", and reduces each remaining word to a simple stem, so
that "deploying", "deployed" and "deploys" all match "deploy". Each word scores once per
file, at the weight of the best field it appears in:

| Field | Weight |
|---|---|
| The file's `routes` | 3 |
| The task of the file's routing row | 3 |
| The file's `title` | 2 |
| The file's name without `.md` | 2 |
| The file's `repos` | 2 |
| The file's `purpose` | 1 |

Files are sorted by score and then by path. `crgp search` matches a case-insensitive
substring against each file's title, purpose, routes and repos, and then against its
headings, and returns paths, with the heading when a heading matched.
