# MCP server reference

`crgp serve` runs a Model Context Protocol server over stdio. It offers every
context file as a resource, seven tools and two prompts. `search`, `route`,
`check`, `audit`, resource listing and `propose_amendment` read the context
through one scoped snapshot, as the command line does; `read_file` and
resource reads open a single file through the same guarded opener. None of
them follows a symbolic link or reads the state folder as context. One tool
writes proposals; none changes the context.

```sh
crgp serve --root /home/user/contexts/tablewise
```

Configuration for each host is in [Connect agents](../guides/connect-agents.md).

## Server

| Field | Value |
|---|---|
| `serverInfo.name` | `crgp` |
| `serverInfo.version` | The `crgp` version, such as `0.1.0` |
| Capabilities | `tools`, `prompts`, `resources` |
| Transport | stdio |

The server's `instructions`, which hosts pass to the model:

```text
This server gives read access to a CRGP context and lets you propose changes to it. Start with the routing index (OPERATIONS.md) or the route tool, then read only the files your task needs. Record new facts with propose_amendment; a steward applies or rejects proposals from the command line, so no tool here can change the context directly.
```

The index file name in the instructions follows `crgp.toml`.

## Resources

`resources/list` returns one resource for the index, one for the orchestration
file and one for every Markdown file in the topics, projects and archive
folders. Conflict copies are left out.

| Field | Value |
|---|---|
| `uri` | `crgp://context/<path>`, such as `crgp://context/ops/deployment.md` |
| `name` | The context-relative path |
| `title` | The frontmatter `title`, or the first level-one heading |
| `description` | `<purpose> (<kind>)`, or `The context's <kind> file` without a purpose |
| `mimeType` | `text/markdown` |
| `_meta.kind` | `index`, `orchestration`, `topic`, `project`, `readme` or `archive` |
| `_meta.path` | The context-relative path |
| `_meta.tokens` | Estimated tokens in the file |
| `_meta.purpose` | The frontmatter `purpose`, when present |
| `_meta.last_verified` | The frontmatter `last_verified`, when present |
| `_meta.routes` | The frontmatter `routes`, when not empty |

```json
{
  "uri": "crgp://context/ops/projects/README.md",
  "name": "ops/projects/README.md",
  "title": "Project files",
  "description": "Index of per-project topic files. Load only the project you are working on. (readme)",
  "mimeType": "text/markdown",
  "_meta": {
    "kind": "readme",
    "last_verified": "2026-12-05",
    "path": "ops/projects/README.md",
    "purpose": "Index of per-project topic files. Load only the project you are working on.",
    "tokens": 277
  }
}
```

`resources/read` takes a `crgp://context/` URI and returns the file's text, as
`text/markdown`. It applies the same path rules as `read_file`; a URI outside
the context returns a "resource not found" error.

## Tools

Every tool returns its result as text content. Tools that return data return
pretty-printed JSON. A tool that fails returns `isError: true` with the reason
as text. Errors given to an agent name files by their context-relative paths:
the context root and the state folder never appear as absolute paths, and
are written `<context root>` and `<state folder>` where a message would
otherwise name them. The proposing machine's host name is not returned
either.

The input schemas below are as `tools/list` returns them, with the
`"$schema"` key left out and, for `propose_amendment`, the `FileReplacement`
definition written in place of its `$ref`.

### route

Ranks the topic, project and readme files by how well a task's words match
their routes, titles and purposes. Returns the top matches with their
estimated load in tokens and whether the index plus those files exceeds the
task load budget.

```json
{
  "type": "object",
  "properties": {
    "task": {
      "type": "string",
      "description": "The task, in plain words"
    },
    "limit": {
      "type": ["integer", "null"],
      "format": "uint",
      "minimum": 0,
      "default": null,
      "description": "How many files to return (default 3)"
    }
  },
  "required": ["task"]
}
```

Returns the same plan as `crgp route --json`:

```json
{
  "task": "roll back a failed release",
  "index": "OPERATIONS.md",
  "index_tokens": 563,
  "matches": [
    {
      "path": "ops/deployment.md",
      "score": 9,
      "tokens": 410,
      "title": "Deployment",
      "row": "Deploying a service, cutting a release, rolling back",
      "matched": [
        "back",
        "release",
        "roll"
      ]
    }
  ],
  "total_tokens": 973,
  "budget": 10000,
  "over_budget": false,
  "truncated": false
}
```

Field meanings are in the [CLI reference](cli.md#crgp-route). At most
`max_route_results` files (20 by default) are returned, whatever `limit` asks
for, and `truncated` says when more matched. A task over 1 KiB is refused.

### search

Finds context files for a task without loading them. Matches a
case-insensitive substring against each file's title, purpose, routes, repos
and headings.

```json
{
  "type": "object",
  "properties": {
    "text": {
      "type": "string",
      "description": "Case-insensitive text matched against titles, purposes, routes, repos and headings"
    },
    "topics": {
      "type": "boolean",
      "default": false,
      "description": "Search topic files (the default scope is topics and projects)"
    },
    "projects": {
      "type": "boolean",
      "default": false,
      "description": "Search project files"
    },
    "archive": {
      "type": "boolean",
      "default": false,
      "description": "Search dated archive records"
    }
  },
  "required": ["text"]
}
```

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

`heading` is `null` for a frontmatter match. At most `max_search_results` hits
(200 by default) are returned, and `truncated` is `true` when more matched. A
query over 1 KiB is refused.

### read_file

Reads one context file: the index, the orchestration file, or a file under the
topics, projects or archive folders.

```json
{
  "type": "object",
  "properties": {
    "path": {
      "type": "string",
      "description": "Path of a context file relative to the context root, for example ops/deployment.md"
    }
  },
  "required": ["path"]
}
```

Returns the file's text. Paths outside the context are refused:

| Input | Result |
|---|---|
| `ops/deployment.md` | The file's text |
| `../secrets.txt` | `path "../secrets.txt" contains '..'; traversal is not allowed` |
| `/etc/passwd` | `path "/etc/passwd" is absolute; give a path relative to the context root` |
| `crgp.toml` | `path "crgp.toml" is not a context file (the index, the orchestration file, or a file under ops, ops/projects or ops/archive)` |
| `ops/a\u200b.md` (with a zero-width space) | `path "ops/a\u{200b}.md" contains a forbidden character` |

Symbolic links, files with more than one hard link, files over
`max_file_bytes` and anything inside the state folder are refused too, as is a
path holding a control or invisible character or a line break.

### check

Validates the context: naming, frontmatter, routing rows, project listings,
archive links, broken links, banned characters and likely secret values.

```json
{
  "type": "object",
  "properties": {
    "strict": {
      "type": "boolean",
      "default": false,
      "description": "Treat warnings as errors"
    }
  }
}
```

Returns the same report as `crgp check --json`: `errors`, `warnings`,
`measures` and `limits`. A context with errors is a successful tool call whose
report lists them.

### audit

Reports the context's measures (index size, task load, freshness, amendment
flow) against their limits, with a status for each. Takes no arguments.

```json
{
  "type": "object",
  "properties": {}
}
```

Returns the same report as `crgp audit --json`.

### list_proposals

Lists the amendment proposals and their states. Read only.

```json
{
  "type": "object",
  "properties": {
    "status": {
      "type": ["string", "null"],
      "default": null,
      "description": "Only list proposals in this state: proposed, applied, rejected or superseded"
    }
  }
}
```

```json
{
  "proposals": [
    {
      "added_lines": 1,
      "date": "2026-12-05T22:10:31+00:00",
      "decided": "2026-12-05T22:10:41+00:00",
      "files": [
        "ops/deployment.md"
      ],
      "files_total": 1,
      "flags": [],
      "id": "20261205-2210",
      "removed_lines": 0,
      "status": "applied",
      "summary": "Record the preview environment in ops/deployment.md."
    }
  ],
  "unreadable": []
}
```

| Field | Meaning |
|---|---|
| `proposals[].summary` | The first line of the summary, cut at 200 characters |
| `proposals[].files` | At most the first 20 files the proposal touches |
| `proposals[].files_total` | How many files it touches in all |
| `proposals[].decided` | When it was decided, or `null` for a waiting proposal |
| `unreadable` | Each proposal record that cannot be read, with its `id` and the `problem`, such as `<state folder>/proposals/20261205-2215: EOF while parsing an object at line 2 column 0` |

The host name of the proposing machine is left out.

### propose_amendment

Proposes a change to the context as full-file replacements or new files, with
a plain-language summary. Writes a proposal for a steward to review. It never
applies the change.

```json
{
  "type": "object",
  "properties": {
    "files": {
      "type": "array",
      "description": "Full-file replacements or new files",
      "items": {
        "type": "object",
        "properties": {
          "path": {
            "type": "string",
            "description": "Context file path relative to the root; an existing file is replaced in full, a new path creates a file"
          },
          "content": {
            "type": "string",
            "description": "The complete new content of the file"
          }
        },
        "required": ["path", "content"]
      }
    },
    "summary": {
      "type": "string",
      "description": "Plain-language summary of the change, naming every removal"
    }
  },
  "required": ["files", "summary"]
}
```

The tool changes only the files it names. A file whose new content equals its
current content is skipped. It cannot delete a file; a deletion is proposed
from a working copy with `crgp propose`.

On success it returns the proposal record, any check errors the change would
cause, and the next step:

```json
{
  "check_errors": [],
  "next_step": "A steward reviews it with: crgp review show 20261205-2212",
  "proposal": {
    "added_lines": 1,
    "date": "2026-12-05T22:12:38+00:00",
    "files": [
      "ops/deployment.md"
    ],
    "flags": [],
    "id": "20261205-2212",
    "patch": "20261205-2212.patch",
    "removed_lines": 0,
    "status": "proposed",
    "summary": "Add the preview environment to the environments table in ops/deployment.md. Nothing removed."
  }
}
```

The record is the [proposal record](proposal-record.md) without its `host`
field, which stays in the state folder for the steward.

A proposal whose result fails the check is still written, flagged, with the
errors in `check_errors`, so the agent can correct it and propose again. The
tool fails with `isError: true` when `files` is empty, a path is given twice,
a path is outside the context or holds a control or invisible character,
nothing would change, a size limit is exceeded, the proposal names more than
`max_files_per_proposal` files (checked before any other work) or too many
proposals are already waiting. Writing a proposal never sweeps or retires
another one.

## Prompts

### amend

How to record a new fact or decision in the context as an amendment.

| Argument | Required | Meaning |
|---|---|---|
| `fact` | No | The new fact or decision to record |

With `fact` set to "Staging now runs nightly data refreshes.", the prompt is:

```text
The fact to record: Staging now runs nightly data refreshes.

Record this in the context as an amendment.

1. Read the routing index (OPERATIONS.md) with read_file, or call route with a short description of the fact, to find the one topic file that should hold it. Every fact has exactly one home.
2. Read that file with read_file. Make the smallest precise edit in the right section; do not rewrite or reorder unrelated text.
3. Prune as you add: remove or shorten anything in the same file that the new fact makes stale, superseded or duplicated, and move finished dated records to ops/archive/.
4. Never write a secret value. Record only where a secret is kept.
5. Change last_verified in the frontmatter only if you checked the whole file against reality.
6. A genuinely new topic needs a new file under ops/ with full frontmatter (title, kind, purpose, routes, last_verified) and a row in the routing table of OPERATIONS.md. A new project file under ops/projects/ must be listed in OPERATIONS.md by name in backticks.
7. Call propose_amendment with the complete new content of every file you changed and a plain-language summary that names every removal.
8. Stop there. A steward reviews and applies the proposal from the command line; you cannot apply it.
```

### prune

Finds stale or duplicated text in the context files you opened, and proposes
its removal.

| Argument | Required | Meaning |
|---|---|---|
| `files` | No | Comma-separated context files to review; defaults to the files opened for the task |

```text
Look for text to remove in the context files you opened for this task.

* Stale: facts the estate no longer matches, such as retired services, old versions, finished migrations or past dates presented as plans.
* Duplicated: a fact stated in more than one file. Keep it in the file the routing index (OPERATIONS.md) names for that topic and replace the other copies with a one-line pointer.
* Dated records: run logs, audits and one-off results that are no longer standing facts belong in ops/archive/, linked in one line from the topic file.
* Narrative: session history where a distilled rule or fact would do.

Only remove what the evidence shows is stale or duplicated; if you are unsure, leave it and mention it in your summary. Then call propose_amendment with the complete new content of each changed file and a summary that names every removal. A steward decides whether it is applied.
```

Folder and file names in both prompts follow `crgp.toml`.

## Limits

The server bounds its own work, so a client cannot make it queue requests or
responses without limit:

* **Work.** Each request takes one permit from a pool of `mcp_concurrency`
  (2 by default, at most 64) before it does any work. The work of `search`,
  `route`, `check`, `audit` and `propose_amendment` runs off the asynchronous
  executor while it holds its permit.
* **Unanswered requests.** The stdio transport admits at most twice
  `mcp_concurrency` requests that have not yet had their response written.
  Once that many are outstanding it stops reading new requests until a
  response has been written to standard output, so a client that reads
  slowly holds back only its own requests.
* **Cancellation.** A request keeps its place until its handler has finished
  and its response has been written or, if the client cancelled it,
  discarded. A request cancelled while waiting for a work permit stops
  waiting as soon as the transport reads the cancellation, which it does
  when it has a free slot.
* **Response size.** A response larger than `max_response_bytes` (8 MiB by
  default) is replaced by an error:
  `the response would be N bytes, over limits.max_response_bytes (M)`.
* **Request ids.** A request whose id matches one that is still outstanding
  is refused with a JSON-RPC error,
  `request id ID is already in use by an outstanding request`, and the first
  request keeps its place.
* **Queries and results.** Search and route queries may be at most 1 KiB.
  `search` returns at most `max_search_results` hits and `route` at most
  `max_route_results` files, each saying when results were cut short.
* **Context and proposals.** Every snapshot is bounded by `max_context_bytes`
  and every file by `max_file_bytes`. A diff whose old and new line counts
  multiply to more than 4,000,000 is written as one hunk that replaces the
  whole file, so no proposal can keep the diff running for long.

The residual is small and fixed: the MCP library still creates one task per
admitted request. Every limit is listed in [Limits](limits.md).

## The governance boundary

```mermaid
flowchart LR
    subgraph Agent["What an agent can do (MCP)"]
        R1["route, search"]
        R2["read_file, resources"]
        R3["check, audit, list_proposals"]
        W1["propose_amendment"]
    end
    subgraph Steward["What only a steward can do (CLI)"]
        D1["crgp review apply"]
        D2["crgp review reject"]
        D3["crgp review sweep / recover"]
    end
    CTX[("Context")]
    ST[("State folder")]
    R1 & R2 & R3 -- read --> CTX
    R3 -- read --> ST
    W1 -- "writes a proposal" --> ST
    D1 -- "writes, after checks" --> CTX
    D1 & D2 & D3 -- "records decisions" --> ST
```

There is no tool to apply or reject a proposal, and no tool writes to the
context. `propose_amendment` writes a proposal folder in the state folder and
nothing else. A steward decides from the command line. That separation is the
governance guarantee; the reasoning is in
[Amendments](../about/amendments.md#why-agents-propose-and-never-apply), and
its limits in [Security](../security/security.md).
