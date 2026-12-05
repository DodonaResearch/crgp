# MCP binding

The MCP binding maps CRGP onto the Model Context Protocol, the agent interface through
which models reach a context. A CRGP MCP server offers every context file as a
resource, seven tools that read, route, check, audit, list and propose, and two prompts
that guide an agent through amending and pruning. It offers nothing that applies,
rejects or sweeps a proposal. This page specifies the server, its resources, tools and
prompts with their JSON input schemas, its error behaviour and its limits.

## Requirements

* A CRGP MCP server **MUST** conform to the Model Context Protocol, revision 2025-06-18 or
  a later revision it negotiates with the client.
* A CRGP MCP server is an agent interface. It **MUST** meet
  [the governance boundary](../base/applying.md#the-governance-boundary): it **MUST NOT**
  offer any tool, prompt, resource or other operation that applies, rejects, sweeps or
  recovers a proposal, or that writes, renames or deletes a context file.
* It **MUST** offer the resources, tools and prompts this page defines, with the names
  given, and **MUST** accept the input each tool's schema allows.
* It **MAY** offer further tools, prompts or resources, provided each only reads the
  context or the state, or publishes a proposal.
* It **MUST** apply [path containment](../base/context.md#path-containment) to every path
  it receives, through any tool or resource.
* It **MUST** serve one context, fixed when the server starts.

## Server

| Field | Value |
|---|---|
| Capabilities | `resources`, `tools` and `prompts` |
| `serverInfo.name` | Implementation-defined |
| `instructions` | **SHOULD** tell the model to start from the index or the `route` tool, to read only the files its task needs, to record new facts with `propose_amendment`, and that a steward applies or rejects proposals outside this server |

* The server **SHOULD** use the stdio transport. A server offered over a network
  transport **MUST** authorise its clients as the MCP specification requires for that
  transport.
* The server **SHOULD NOT** declare the `subscribe` or `listChanged` resource
  capabilities unless it implements them.

**Non-normative.** `crgp serve` initialises with:

```json
{
  "protocolVersion": "2025-06-18",
  "capabilities": { "prompts": {}, "resources": {}, "tools": {} },
  "serverInfo": { "name": "crgp", "version": "0.1.0" },
  "instructions": "This server gives read access to a CRGP context and lets you propose changes to it. Start with the routing index (OPERATIONS.md) or the route tool, then read only the files your task needs. Record new facts with propose_amendment; a steward applies or rejects proposals from the command line, so no tool here can change the context directly."
}
```

```mermaid
sequenceDiagram
    autonumber
    participant Host
    participant Server as CRGP MCP server
    participant Ctx as Context
    participant State
    Host->>Server: initialize
    Server-->>Host: capabilities, instructions
    Host->>Server: resources/list
    Server->>Ctx: one snapshot
    Server-->>Host: every context file, with metadata
    Host->>Server: tools/call route {task}
    Server-->>Host: ranked files, loads, budget
    Host->>Server: tools/call read_file {path}
    Server->>Ctx: open beneath the root, no links
    Server-->>Host: file text
    Host->>Server: tools/call propose_amendment {files, summary}
    Server->>State: publish proposal
    Server-->>Host: record, check errors, next step
```

## Resources

### Listing

`resources/list` **MUST** return one resource for the index, one for the orchestration
file when the context has one, and one for every other context file whose name ends in
`.md`. It **MUST NOT** return conflict copies, files outside the context, or anything in
the state folder. The server **MAY** paginate the list.

Each resource **MUST** carry:

| Field | Value |
|---|---|
| `uri` | `crgp://context/` followed by the context path, such as `crgp://context/ops/deployment.md` |
| `name` | The context path |
| `title` | The frontmatter `title` or, without one, the text of the file's first level-one heading; omitted when neither exists |
| `description` | `<purpose> (<kind>)`, or `The context's <kind> file` when the file has no `purpose` |
| `mimeType` | `text/markdown` |
| `_meta.kind` | The file's kind: `index`, `orchestration`, `topic`, `project`, `readme` or `archive` |
| `_meta.path` | The context path |
| `_meta.tokens` | The file's [token estimate](../base/routing.md#token-estimate) |
| `_meta.purpose` | The frontmatter `purpose`, when present |
| `_meta.last_verified` | The frontmatter `last_verified`, when present |
| `_meta.routes` | The frontmatter `routes`, when present and not empty |

Metadata is read leniently for listing: a file whose frontmatter fails the check is still
listed, with whatever metadata can be read from it.

```json
{
  "uri": "crgp://context/ops/deployment.md",
  "name": "ops/deployment.md",
  "title": "Deployment",
  "description": "How Tablewise services are built, released and rolled back, and who approves a release. (topic)",
  "mimeType": "text/markdown",
  "_meta": {
    "kind": "topic",
    "last_verified": "2026-11-28",
    "path": "ops/deployment.md",
    "purpose": "How Tablewise services are built, released and rolled back, and who approves a release.",
    "routes": ["deploy", "release", "rollback", "pipeline", "CI", "hotfix"],
    "tokens": 410
  }
}
```

### Reading

`resources/read` takes a `crgp://context/` URI.

* The server **MUST** take the part of the URI after `crgp://context/` as a context path
  and apply the same rules as `read_file` to it.
* It **MUST** return the file's full text as a single text content item with
  `mimeType` `text/markdown`.
* A URI that does not begin with `crgp://context/`, or whose path is refused or names no
  readable context file, **MUST** produce a JSON-RPC error with code `-32002` (resource
  not found) and a message saying why.

## Tools

Every tool returns its result as text content. A tool that returns data **MUST** return it
as a single JSON text. A tool that fails for a reason within its domain, such as a refused
path or a refused proposal, **MUST** return a result with `isError: true` and the reason
as text, as [Errors](#errors) requires.

The input schemas below are normative. A server **MAY** add `"$schema"`, descriptions and
annotations such as `"format"`, and **MAY** express `FileReplacement` through `$defs` and
`$ref`, provided the set of accepted inputs is the same.

| Tool | Reads | Writes |
|---|---|---|
| [`search`](#search) | Context | Nothing |
| [`route`](#route) | Context | Nothing |
| [`read_file`](#read_file) | One context file | Nothing |
| [`check`](#check) | Context | Nothing |
| [`audit`](#audit) | Context and state | Nothing |
| [`list_proposals`](#list_proposals) | State | Nothing |
| [`propose_amendment`](#propose_amendment) | Context and state | One new proposal in the state |

### search

Finds context files without loading them, by matching a case-insensitive substring
against each file's title, purpose, routes, repos and headings.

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

* When no scope is set, the server **MUST** search topic files and project files.
* The result **MUST** list matching files by path, with the matching heading when the
  match was a heading, and **MUST NOT** include file contents beyond that heading.
* The result **MUST** say whether it was cut short by a limit.

```json
{
  "hits": [
    { "path": "ops/deployment.md", "heading": "Rolling back" },
    { "path": "ops/hosting.md", "heading": null }
  ],
  "truncated": false
}
```

### route

Ranks topic files, project files and the readme by how well a task's words match them,
and reports what loading them would cost.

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
      "minimum": 0,
      "default": null,
      "description": "How many files to return (default 3)"
    }
  },
  "required": ["task"]
}
```

* `limit` defaults to 3. The server **MAY** cap it, and treats 0 as 1.
* The result **MUST** give the index path and its token estimate, the matched files in
  rank order with each file's token estimate, the total of the index and every file
  returned, the load budget, whether the total exceeds the budget, and whether the list
  was cut short.
* The ranking method is implementation-defined ([Routing](../base/routing.md#routing-assistance)).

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
      "row": "Deploying, releasing or rolling back any service",
      "matched": ["back", "release", "roll"]
    }
  ],
  "total_tokens": 973,
  "budget": 10000,
  "over_budget": false,
  "truncated": false
}
```

### read_file

Reads one context file.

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

* The server **MUST** refuse, with `isError: true`, a path that
  [Context paths](../base/context.md#context-paths) refuses, a path that names no context
  file, a symbolic link at any component, a file with more than one hard link, a file
  that is not valid UTF-8, a file over its size limit, and anything in the state folder.
* On success it **MUST** return the file's full text as a single text content item.

| Input | Result |
|---|---|
| `ops/deployment.md` | The file's text |
| `../secrets.txt` | Refused: contains `..` |
| `/etc/passwd` | Refused: absolute |
| `crgp.toml` | Refused: not a context file |

### check

Validates the context.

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

* The result **MUST** list every check error and every check warning, as
  [Validation](../base/validation.md) defines, and **SHOULD** include the measures and the
  limits applied.
* With `strict`, warnings **MUST** be reported as errors.
* A context with check errors is a successful tool call whose result lists them.

The result shape `crgp` uses is shown in [Validation](../base/validation.md#reporting).

### audit

Reports the computed measures against their limits. It takes no arguments.

```json
{
  "type": "object",
  "properties": {}
}
```

* The result **MUST** give every [computed measure](../base/audit.md#computed-measures)
  with its value, limit and status.
* The tool **MUST NOT** sweep or otherwise change the state.

The result shape `crgp` uses is shown in [Audit](../base/audit.md#computed-measures).

### list_proposals

Lists proposals and their statuses. Read only.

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

* The result **MUST** be a JSON array with one object per proposal, giving at least its
  `id`, `status`, `date`, `decided` (`null` while waiting), `summary`, `files`,
  `added_lines`, `removed_lines` and `flags`, with the meanings of the
  [proposal record](../base/amendments.md#the-proposal-record).
* With `status`, the server **MUST** return only proposals with that status.
* The tool **MUST NOT** sweep or otherwise change the state.

```json
[
  {
    "id": "20261205-2210",
    "status": "applied",
    "date": "2026-12-05T22:10:31+00:00",
    "decided": "2026-12-05T22:10:41+00:00",
    "summary": "Record the preview environment in ops/deployment.md. Nothing removed.",
    "files": ["ops/deployment.md"],
    "added_lines": 1,
    "removed_lines": 0,
    "flags": []
  }
]
```

### propose_amendment

Publishes a proposal of full-file replacements and new files, with a summary, for a
steward to review. It never applies the change.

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

* The server **MUST** publish the proposal as [Amendments](../base/amendments.md#publishing-a-proposal)
  requires, changing only the files named.
* A file whose new content equals its current content **MUST** be left out of the
  proposal.
* The tool cannot delete a file.
* The server **MUST** refuse, with `isError: true`, an empty `files`, a path given twice,
  a path outside the context, a proposal that changes nothing, a case collision, a
  proposal over a size limit, and a proposal that would exceed the cap on waiting
  proposals.
* A proposal whose result fails the check **MUST** still be published and flagged, and the
  result **MUST** list the check errors, so the agent can correct the change and propose
  again.
* On success the result **MUST** include the proposal record, valid against
  [proposal.schema.json](../../../schema/2026-12-05/proposal.schema.json), and the check
  errors of the result, and **SHOULD** say what happens next.

```json
{
  "proposal": {
    "id": "20261205-2212",
    "date": "2026-12-05T22:12:38+00:00",
    "host": "tablewise-laptop-04",
    "status": "proposed",
    "summary": "Add the preview environment to the environments table in ops/deployment.md. Nothing removed.",
    "files": ["ops/deployment.md"],
    "patch": "20261205-2212.patch",
    "covers_until": 0.0,
    "added_lines": 1,
    "removed_lines": 0,
    "flags": []
  },
  "check_errors": [],
  "next_step": "A steward reviews it with: crgp review show 20261205-2212"
}
```

## Prompts

### amend

How to record a new fact or decision in the context as an amendment.

| Argument | Required | Meaning |
|---|---|---|
| `fact` | No | The new fact or decision to record |

The prompt **MUST** return one user message. Its text is implementation-defined and
**SHOULD** instruct the agent to:

1. find the one file that should hold the fact, through the index or `route`;
2. read that file and make the smallest precise edit;
3. prune what the new fact makes stale, superseded or duplicated, and move finished dated
   records to the archive;
4. never write a secret value;
5. change `last_verified` only after checking the whole file;
6. give a genuinely new topic a new file with full frontmatter and a routing row, and
   list a new project file in the index;
7. call `propose_amendment` with the complete new content of every changed file and a
   summary that names every removal;
8. stop there, because a steward decides.

The text **SHOULD** use the context's configured index and folder names.

### prune

Find stale or duplicated text in the context files the agent opened, and propose its
removal.

| Argument | Required | Meaning |
|---|---|---|
| `files` | No | Comma-separated context files to review; defaults to the files opened for the task |

The prompt **MUST** return one user message. Its text is implementation-defined and
**SHOULD** describe stale facts, duplicated facts, dated records that belong in the
archive and narrative that a distilled fact would replace, tell the agent to remove only
what the evidence shows is stale or duplicated, and end with a call to
`propose_amendment` whose summary names every removal.

**Non-normative.** The `amend` prompt from `crgp` with `fact` set to "Staging now runs
nightly data refreshes.":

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

## Errors

| Situation | Behaviour |
|---|---|
| A tool fails within its domain: a refused path, an unreadable file, a refused proposal, a query over its limit | Result with `isError: true` and the reason as text |
| A tool call whose arguments do not match the input schema | Result with `isError: true`, or JSON-RPC error `-32602` (invalid params) |
| An unknown tool or prompt | JSON-RPC error `-32602` (invalid params) |
| `resources/read` for a URI outside the context, or a refused or missing file | JSON-RPC error `-32002` (resource not found) |
| A request whose id matches a request still outstanding | JSON-RPC error `-32600` (invalid request), carrying that id; the first request keeps its place |
| A response that would exceed the server's response limit | JSON-RPC error `-32603` (internal error) in place of the response |
| The context cannot be read at all, such as a context over a resource limit | JSON-RPC error `-32603`, or `isError: true` for a tool |
| A request cancelled by the client | Handled as the MCP specification requires; the server stops waiting for capacity at once and discards the response |

* Error messages **SHOULD** say why a request was refused, and **MUST NOT** include the
  content of files outside the context.
* A server **MUST** refuse a request whose id is already in use by an outstanding request,
  with the error above, and **MUST NOT** let the refusal affect the outstanding request.

## Limits

A server **MUST** bound the work any client can cause:

* the number of requests it works on at once;
* the number of requests admitted but not yet answered, by ceasing to read new requests
  from the transport while that many are outstanding;
* the size of a response, replacing a larger one with an error;
* the length of a search or route query;
* the number of search hits and route matches, saying when results were cut short;
* the size of a file read, of the context read into one snapshot, and of a proposal, as
  [The context](../base/context.md#resource-limits) requires.

The values are implementation-defined and **MUST** be documented.

**Non-normative.** `crgp serve` works on `mcp_concurrency` requests at once (2 by
default), admits at most twice that many unanswered requests before it stops reading
stdin, replaces any response over `max_response_bytes` (8 MiB) with an error, refuses
search and route queries over 1 KiB, returns at most `max_search_results` hits (200) and
`max_route_results` matches (20), and runs diff generation and other heavy work off its
asynchronous executor while holding a work permit.

## Host configuration

**Non-normative.** A host typically launches the server over stdio, with the context
root as an argument:

```json
{
  "mcpServers": {
    "crgp": {
      "command": "crgp",
      "args": ["serve", "--root", "/srv/contexts/tablewise"]
    }
  }
}
```

A host that also gives the agent a shell or file-writing tools **SHOULD** deny those tools
write access to the context and the state folder, and **SHOULD** deny them the steward
interface, as [Security Considerations](../security.md#the-agent-interface) explains.
