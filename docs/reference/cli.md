# CLI reference

`crgp` is the reference implementation of CRGP. This page lists every command,
flag, exit code and JSON output shape.

```text
Usage: crgp [OPTIONS] <COMMAND>

Commands:
  init     Scaffold a minimal conforming context
  check    Validate the context; exits 1 on any error
  search   Find the context files for a task without loading them
  audit    Report the context's measures against its limits
  route    Rank the topic files for a task and estimate its load
  propose  Propose an amendment from a working copy of the context
  review   List, show, apply or reject proposals (steward only)
  serve    Run the MCP server over stdio
  help     Print this message or the help of the given subcommand(s)
```

## Global options

| Option | Meaning |
|---|---|
| `--root <DIR>` | The context root. Accepted before or after the command |
| `-h`, `--help` | Print help for `crgp` or for a command |
| `-V`, `--version` | Print the version |

### Finding the context root

Every command except `init` with a folder argument works on one context. `crgp`
finds its root in this order:

1. `--root <DIR>`;
2. the `CRGP_ROOT` environment variable, if set and not empty;
3. the nearest folder, from the current folder upwards, that holds
   `crgp.toml`;
4. the current folder.

A leading `~` in the root is expanded to your home folder. The root itself
must be a real folder: a root whose final component is a symbolic link is
refused.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | The command ran and found a problem: `check` found errors (or warnings, with `--strict`); `init` wrote a context that fails its check; `review apply` or `review reject` refused; `review recover` left a journal unresolved |
| `2` | The command could not run: a usage error, a configuration error, an unreadable context or state folder, a context over `max_context_bytes`, a query over 1 KiB, an unknown proposal, or a refused `propose` |

Errors are printed to standard error as `crgp: <message>`. Review refusals are
printed to standard output as `crgp review: <message>`.

### Escaped output

Every human-readable output that carries text from the context or from a
proposal is escaped, so no file or proposal can rewrite the steward's
terminal or hide text from it. Control characters, every Unicode
default-ignorable code point (bidirectional controls, zero-width characters,
variation selectors, Hangul fillers, the tag block and the reserved
default-ignorable range up to U+E0FFF), the remaining format characters, line
and paragraph separators and the blank U+2800 are printed as `\u{...}`:

```console
$ crgp review show 20261205-2214
...
Summary written by the proposer (quoted):
  > Record the preview environment.
  > Second line \u{001b}[31mred\u{001b}[0m
...
+The preview environment is at preview.example.com\u{200b}.
```

Error messages are escaped the same way. The `--json` outputs are JSON for
programs and carry the text as it is.

## crgp init

```text
crgp init [DIR] [--force]
```

Scaffolds a minimal conforming context in `DIR`, creating the folder if
needed. Without `DIR`, it uses the context root found as above.

| Option | Meaning |
|---|---|
| `DIR` | Folder to create the context in |
| `--force` | Replace files that already exist |

```console
$ crgp init my-context
created  my-context/crgp.toml
created  my-context/OPERATIONS.md
created  my-context/ORCHESTRATE.md
created  my-context/ops/deployment.md
created  my-context/ops/projects/README.md
created  my-context/ops/archive/2026-12-05-context-created.md
created  my-context/AGENTS.md
crgp init: 7 file(s); check reports 0 error(s), 0 warning(s)
```

`init` runs `crgp check` on the result. It creates the root and every file
through a pinned folder handle without following links. Without `--force` it
refuses to overwrite anything:

```console
$ crgp init my-context
crgp: refusing to overwrite existing files in my-context (use --force): crgp.toml, OPERATIONS.md, ORCHESTRATE.md, ops/deployment.md, ops/projects/README.md, ops/archive/2026-12-05-context-created.md, AGENTS.md
```

With `--force`, each file is replaced by a staged write and a rename, and a
destination that is a symbolic link or has more than one hard link is still
refused.

## crgp check

```text
crgp check [--json] [--strict]
```

Validates the context and prints its measures. Exits 1 on any error.

| Option | Meaning |
|---|---|
| `--json` | Print the report as JSON |
| `--strict` | Treat warnings as errors |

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

Each problem is printed on its own line, starting `error` or `warning`:

```console
$ crgp check
error    ops/Old_Notes.md: name breaks the topic naming rule (^ops/[a-z0-9]+(?:-[a-z0-9]+)*\.md$)
error    ops/link.md: is a symbolic link; context files must be regular files
error    ops/projects/billing-service.md:13: looks like a secret value
error    ops/projects/billing-service.md: broken link runbook.md
error    ops/projects/billing-service.md: frontmatter: unknown key owner
error    ops/projects/billing-service.md: frontmatter: kind 'topic' but the folder says 'project'
error    ops/projects/billing-service.md: frontmatter: last_verified must be YYYY-MM-DD
error    ORCHESTRATE.md:42: banned character U+2014
error    ops/archive/2026-11-01-audit.md: archive record that no context file links to
error    ops/projects/billing-service.md: not listed among the project files in OPERATIONS.md
warning  ops/deployment.md: last verified 2026-06-01 (187 days ago, window 90)
crgp check: 10 error(s), 1 warning(s)
  index_lines: 50
  index_tokens: 563
  task_load_max_tokens: 973
  task_load_max_route: ops/deployment.md
  routes_over_budget: 0
  files: 7
  files_with_frontmatter: 5
  standing_files: 2
  stale_files: 1
```

### What check validates

**Errors:**

* a file in the topics, projects or archive folder that breaks its naming
  rule;
* a missing index or orchestration file;
* an index with no routing table;
* a symbolic link, a file with more than one hard link, a file that is not
  valid UTF-8, or a file over `max_file_bytes`, anywhere in the context;
* more files in the topics, projects and archive folders than `max_files`;
* missing or malformed frontmatter (only a line feed ends a frontmatter line,
  and a carriage return before it is an error), a missing or unknown key, a
  value of the wrong type, or a `kind` that does not match the file's folder;
* a `last_verified` that is not `YYYY-MM-DD` or lies in the future;
* a topic file with no row in the index's routing table;
* a project file neither listed in the index by name in backticks nor routed;
* an archive record that no context file links to, counting a record that
  links only to itself as unlinked;
* a broken relative link;
* a banned character;
* a line that looks like a secret value;
* an unresolved distribution conflict copy, in the scope folders or in the
  context root.

A context over `max_context_bytes` is refused outright, with exit code 2,
before any check runs.

**Warnings:**

* the index over `index_lines`;
* a routing row whose task load is over `task_load_tokens`;
* a topic, project or readme file verified longer ago than `freshness_days`.

### Measures

| Measure | Meaning |
|---|---|
| `index_lines` | Lines in the index |
| `index_tokens` | Tokens in the index |
| `task_load_max_tokens` | The largest task load of any routing row (the index alone if there are no rows) |
| `task_load_max_route` | The files of that row, joined with ` + ` |
| `routes_over_budget` | Routing rows over `task_load_tokens` |
| `files` | Readable context files |
| `files_with_frontmatter` | Files of a kind that takes frontmatter, with a valid block |
| `standing_files` | Of those, files that are not archive records and have a valid `last_verified` |
| `stale_files` | Standing files older than `freshness_days` |

### JSON output

```json
{
  "errors": [],
  "warnings": [],
  "measures": {
    "index_lines": 50,
    "index_tokens": 563,
    "task_load_max_tokens": 973,
    "task_load_max_route": "ops/deployment.md",
    "routes_over_budget": 0,
    "files": 5,
    "files_with_frontmatter": 3,
    "standing_files": 2,
    "stale_files": 0
  },
  "limits": {
    "index_lines": 150,
    "task_load_tokens": 10000,
    "freshness_days": 90,
    "chars_per_token": 4,
    "stall_days": 3,
    "max_file_bytes": 1048576,
    "max_amendment_bytes": 4194304,
    "max_files": 10000,
    "max_waiting_proposals": 20,
    "max_context_bytes": 67108864,
    "max_search_results": 200,
    "max_route_results": 20,
    "mcp_concurrency": 2,
    "max_response_bytes": 8388608,
    "max_files_per_proposal": 1000
  }
}
```

`errors` and `warnings` are arrays of the same strings the text output prints.
With `--strict`, warnings are moved into `errors`. `task_load_max_route` is
`null` when the index has no routing rows.

## crgp search

```text
crgp search TEXT [--topics] [--projects] [--archive] [--json]
```

Finds context files without loading them. Matches `TEXT`, case-insensitively,
as a substring of each file's `title`, `purpose`, `routes` and `repos`, and,
when none of those match, of its headings. Searches topics and projects unless
a scope flag is given. `TEXT` may be at most 1 KiB, and at most
`max_search_results` hits (200 by default) are returned.

| Option | Meaning |
|---|---|
| `TEXT` | The text to find |
| `--topics` | Search topic files (files directly in the topics folder) |
| `--projects` | Search project files and the projects readme |
| `--archive` | Search archive records |
| `--json` | Print the matches as JSON |

```console
$ crgp search rolling
ops/deployment.md	Rolling back
```

A frontmatter match prints the path; a heading match prints the path, a tab
and the heading. A file can produce one line per matching heading. When
there are more hits than `max_search_results`, the first ones are printed and
standard error says so:

```console
$ crgp search where
ops/hosting.md
crgp: results truncated at 1 (limits.max_search_results)
```

That output was produced with `max_search_results = 1`.

### JSON output

```json
{
  "hits": [
    {
      "path": "ops/deployment.md",
      "heading": "Rolling back"
    }
  ],
  "truncated": false
}
```

`heading` is `null` for a frontmatter match. `truncated` is `true` when hits
were left out. Search exits 0, with or without matches; a query over 1 KiB is
refused with exit code 2:

```console
$ crgp search "xxxx...x"
crgp: the query is 1025 bytes, over the 1024 byte limit
```

## crgp audit

```text
crgp audit [--json]
```

Reports the context's measures against their limits. Always exits 0.

```console
$ crgp audit
CRGP audit of context on 2026-12-05 (specification 2026-12-05)

Measure                            Value                                          Limit    Status
---------------------------------  ---------------------------------------------  -------  ------
Index size (lines)                 61                                             150      ok
Index load (tokens)                742                                                     info
Task load, largest (tokens)        1,475 (ops/monitoring.md + ops/deployment.md)  8,000    ok
Routes over the load budget        0                                              0        ok
Freshness: stale standing files    0 of 6                                         90 days  ok
Files (with frontmatter)           9 (7)                                                   info
Amendment flow: waiting proposals  0                                              1        ok
Amendment flow: stalled proposals  0                                              3 days   ok
Check errors                       0                                              0        ok

Check: 0 error(s), 0 warning(s). Run crgp check for the details.
```

Each row is explained in [Audit](../about/audit.md#the-measures).

### JSON output

```json
{
  "date": "2026-12-05",
  "measures": {
    "index_lines": 50,
    "index_tokens": 563,
    "task_load_max_tokens": 953,
    "task_load_max_route": "ops/deployment.md",
    "routes_over_budget": 0,
    "files": 5,
    "files_with_frontmatter": 3,
    "standing_files": 2,
    "stale_files": 0
  },
  "amendment": {
    "proposals_waiting": 0,
    "proposals_stalled": 0
  },
  "limits": {
    "index_lines": 150,
    "task_load_tokens": 10000,
    "freshness_days": 90,
    "chars_per_token": 4,
    "stall_days": 3,
    "max_file_bytes": 1048576,
    "max_amendment_bytes": 4194304,
    "max_files": 10000,
    "max_waiting_proposals": 20,
    "max_context_bytes": 67108864,
    "max_search_results": 200,
    "max_route_results": 20,
    "mcp_concurrency": 2,
    "max_response_bytes": 8388608,
    "max_files_per_proposal": 1000
  },
  "errors": 0,
  "warnings": 0,
  "rows": [
    {
      "measure": "Index size (lines)",
      "value": "50",
      "limit": "150",
      "status": "ok"
    },
    {
      "measure": "Index load (tokens)",
      "value": "563",
      "limit": "",
      "status": "info"
    }
  ]
}
```

`rows` holds all nine rows of the table (two are shown here), each with
`status` set to `"ok"`, `"over"` or `"info"`. `errors` and `warnings` are
counts from `crgp check`.

## crgp route

```text
crgp route TASK... [--limit N] [--json]
```

Ranks the topic, project and readme files for a task and estimates the load.
The words of `TASK` are joined with spaces, so quoting is optional.

| Option | Meaning |
|---|---|
| `TASK...` | The task, in plain words |
| `--limit <N>` | How many files to show (default 3, at least 1, at most `max_route_results`) |
| `--json` | Print the plan as JSON |

```console
$ crgp route "where is the database password kept"
Read OPERATIONS.md (742 tokens), then:
    6      280 tokens  ops/secrets-locations.md  Where a secret or credential is kept
    3      337 tokens  ops/hosting.md  Environments, servers, the database, DNS
Load: index plus the top file 1,022 tokens; index plus all 2 shown 1,359 tokens; budget 8,000.
```

Columns: score, tokens, path, and the file's routing row (or its title). When
more files matched than `max_route_results` (20 by default) allows, a `note`
line says so:

```text
note     more files matched; showing 1 (limits.max_route_results caps --limit)
```

When the index plus every file shown exceeds the budget, a final `warning`
line says so. With no match, `route` prints
`No topic file matches <task>. Read OPERATIONS.md and its routing table.`
Ranking is described in [Routing](../about/routing.md#how-files-are-ranked).
Route exits 0; like `search`, it refuses a task over 1 KiB with exit code 2.

### JSON output

```json
{
  "task": "where is the database password kept",
  "index": "OPERATIONS.md",
  "index_tokens": 742,
  "matches": [
    {
      "path": "ops/secrets-locations.md",
      "score": 6,
      "tokens": 280,
      "title": "Where secrets are kept",
      "row": "Where a secret or credential is kept",
      "matched": [
        "kept",
        "password"
      ]
    },
    {
      "path": "ops/hosting.md",
      "score": 3,
      "tokens": 337,
      "title": "Hosting and environments",
      "row": "Environments, servers, the database, DNS",
      "matched": [
        "database"
      ]
    }
  ],
  "total_tokens": 1359,
  "budget": 8000,
  "over_budget": false,
  "truncated": false
}
```

| Field | Meaning |
|---|---|
| `index_tokens` | Tokens in the index |
| `matches[].score` | The file's score |
| `matches[].tokens` | Tokens in the file |
| `matches[].title` | Its title, or `null` |
| `matches[].row` | The task text of its first routing row, or `null` |
| `matches[].matched` | The stemmed task words that matched |
| `total_tokens` | The index plus every file in `matches` |
| `budget` | `task_load_tokens` |
| `over_budget` | Whether `total_tokens` exceeds `budget` |
| `truncated` | Whether more files matched than `max_route_results` allowed |

## crgp propose

```text
crgp propose --from DIR [--summary TEXT] [--json]
```

Diffs a working copy against the context and publishes a proposal.

| Option | Meaning |
|---|---|
| `--from <DIR>` | A working copy with the same layout as the context |
| `--summary <TEXT>` | A plain-language summary, naming every removal. Without it, `crgp` writes one such as `Update ops/deployment.md.` |
| `--json` | Print the proposal record as JSON |

```console
$ crgp propose --from ../work --summary "Record the preview environment in ops/deployment.md."
Proposal 20261205-2210 written to /home/user/my-context/.crgp/proposals (+1 -0 lines, ops/deployment.md).
A steward reviews it with: crgp review show 20261205-2210
```

The whole working copy is compared with the context. A context file missing
from the working copy is proposed as a deletion. Flags and check errors in the
result are printed as `flag` and `error` lines. `propose` never sweeps stalled
proposals, so a proposer cannot retire anyone else's proposal; the sweep is a
steward's command.

`propose` refuses, with exit code 2, when there are no changes, when a file
or the whole amendment is over its size limit, when it would name more than
`max_files_per_proposal` files, when a path holds a control or invisible
character or a line break, when the working copy holds an unreadable file, or
when `max_waiting_proposals` proposals are already waiting:

```console
$ crgp propose --from ../work
crgp: no changes: the proposed files match the context
```

### JSON output

The [proposal record](proposal-record.md):

```json
{
  "id": "20261205-2225",
  "date": "2026-12-05T22:25:39+00:00",
  "host": "laptop",
  "status": "proposed",
  "summary": "Update ops/deployment.md.",
  "files": [
    "ops/deployment.md"
  ],
  "patch": "20261205-2225.patch",
  "added_lines": 1,
  "removed_lines": 1,
  "flags": []
}
```

## crgp review

```text
crgp review [list | show ID | apply ID | reject ID | sweep | recover]
```

Lists and decides proposals. Without a subcommand, `review` lists. Every
subcommand except `recover` first sweeps stalled proposals and finishes any
half-recorded decision; if the sweep is refused, `list`, `show`, `apply` and
`reject` print it as a `warning` line and carry on. These are steward
commands: they exist only on the command line, and neither `crgp propose` nor
the MCP server runs the sweep.

| Subcommand | What it does | Exit codes |
|---|---|---|
| `list` | Lists every proposal: id, state, `+added -removed`, the first line of the summary. A record that cannot be read is listed as `unreadable` with the reason | 0 |
| `show ID` | Prints a fixed header, the files, the flags as `WARNING:` lines, the proposer's summary as a quote, the patch, and the flags again | 0, or 2 for an unknown id |
| `apply ID` | Applies a proposal after a trial check | 0, or 1 if refused |
| `reject ID` | Rejects a proposal | 0, or 1 if refused |
| `sweep` | Supersedes stalled proposals whose patch no longer applies | 0, or 2 if the sweep cannot run |
| `recover` | Recovers from an interrupted apply recorded in the journal | 0, or 1 if a journal is left unresolved |

```console
$ crgp review
20261205-2210  applied     +1 -0  Record the preview environment in ops/deployment.md.
20261205-2211  rejected    +13 -0  Add ops/monitoring.md.
20261205-2212  superseded  +1 -1  Name the usual rollback route.
20261205-2213  superseded  +2 -2  Describe staging.
```

A proposal record that cannot be read is reported by `list` and skipped by
the other subcommands, and left as it is:

```text
20261205-2215  unreadable  /home/user/my-context/.crgp/proposals/20261205-2215: EOF while parsing an object at line 2 column 0
```

Output from `show`, `apply`, `reject`, `sweep` and `recover`, and every
refusal, is covered in [Review amendments](../guides/review-amendments.md).
Text that came from a proposal is printed escaped, as described in
[Escaped output](#escaped-output).

## crgp serve

```text
crgp serve
```

Runs the MCP server over standard input and output, for the context found as
above. The host starts and stops it. See the
[MCP server reference](mcp-server.md).

## Environment

| Variable | Meaning |
|---|---|
| `CRGP_ROOT` | The context root, when `--root` is not given |
