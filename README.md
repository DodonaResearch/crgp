# CRGP

The Context Routing Governance Protocol (CRGP) is an open protocol for managing the
context that AI agents work from: routed to each task, and governed by the people
responsible for it.

This repository holds the specification and `crgp`, its reference implementation. `crgp`
is one binary with two faces: a command line for people, and an MCP server for agents.

## Documentation

Full documentation will live at DOCS_SITE_URL. Until then, this README and the
specification are the reference.

| Path | What it is |
|---|---|
| `specification/2026-12-05/` | The specification, starting at `index.md` |
| `schema/2026-12-05/proposal.schema.json` | JSON Schema for proposal records |
| `schema/proposal.schema.json` | The schema version this implementation validates against |
| `crates/crgp-core/` | The library: configuration, checks, measures, search, routing and amendments |
| `crates/crgp/` | The binary: command line and MCP server |
| `launch/` | The launch post, for publication on xowx.org |

## What a context is

A context is ordinary Markdown in a folder:

* a **routing index** that sends each kind of task to the files it needs;
* an **orchestration file** that says how agents work;
* **topic files**, each starting with frontmatter (one `key: <JSON value>` per line:
  `title`, `kind`, `purpose`, `routes`, `last_verified`, and optionally
  `verified_note` and `repos`);
* **project files** for individual projects;
* an **archive** of dated records;
* an `AGENTS.md` in each repository.

Agents read the index, then open only the files their task needs. Changes go through
amendments: an agent proposes a patch, and a human steward applies or rejects it. An
amendment is applied only if the result passes `crgp check`.

## Install

You need a Rust toolchain (stable) on Linux, macOS or another Unix-like system. Install
with `--locked` so you build the same dependency graph that CI tests. From a clone of
this repository:

```sh
cargo install --locked --path crates/crgp
```

Or straight from the repository:

```sh
cargo install --locked --git https://github.com/DodonaResearch/crgp crgp
```

## Quick start

```sh
crgp init my-context
cd my-context
crgp check
crgp route "roll back a failed release"
```

`crgp init` writes a minimal conforming context: `crgp.toml`, an index with a routing
table, an orchestration file, an example topic file, a project README, an example
archive record and an `AGENTS.md` template. It creates the root and every file through a
pinned folder handle without following links, refuses to overwrite existing files unless
you pass `--force`, and even then refuses a destination that is a symbolic link or has
more than one hard link; with `--force` each file is replaced by a staged write and a
rename.

## Commands

Every command takes `--root DIR`. Without it, `crgp` uses `CRGP_ROOT`, then the nearest
folder upwards that holds `crgp.toml`, then the current folder.

| Command | What it does |
|---|---|
| `crgp init [DIR] [--force]` | Scaffold a minimal conforming context |
| `crgp check [--json] [--strict]` | Validate the context; exits 1 on any error, and `--strict` treats warnings as errors |
| `crgp search TEXT [--topics] [--projects] [--archive] [--json]` | Match text against titles, purposes, routes, repos and headings without loading the files; searches topics and projects by default |
| `crgp audit [--json]` | Print the measures with their limits and a status for each |
| `crgp route TASK [--limit N] [--json]` | Rank the topic files for a task, with their load in tokens, and warn when the index plus those files exceeds the budget |
| `crgp propose --from DIR [--summary TEXT] [--json]` | Diff a working copy against the context and write a proposal |
| `crgp review [list]` | List proposals and their states |
| `crgp review show ID` | Print a proposal's summary, flags and patch |
| `crgp review apply ID` | Apply a proposal (steward only) |
| `crgp review reject ID` | Reject a proposal (steward only) |
| `crgp review sweep` | Supersede stalled proposals whose patch no longer applies (steward only) |
| `crgp review recover` | Recover from an interrupted apply recorded in the journal (steward only) |
| `crgp serve` | Run the MCP server over stdio |

### What `check` validates

Errors (exit 1):

* a file in the topics, projects or archive folder that breaks its naming rule;
* a missing index or orchestration file;
* an index with no routing table;
* a symbolic link, a file with more than one hard link, a file that is not valid UTF-8,
  or a file over `max_file_bytes` anywhere in the context;
* missing or malformed frontmatter, a missing or unknown key, or a `kind` that does not
  match the file's folder;
* a `last_verified` that is not `YYYY-MM-DD` or lies in the future;
* a topic file with no row in the index's routing table;
* a project file not listed in the index by name in backticks;
* an archive record that no context file links to;
* a broken relative link;
* a banned character (see `banned_chars` below);
* a line that looks like a secret value;
* an unresolved distribution conflict copy.

Warnings: the index over its line limit, a task load over the token budget, and a topic
or project file verified longer ago than the freshness window.

### The routing table

The routing table is any Markdown table in the index (a header row, a separator row and
data rows) whose rows name context files. A row names a file with a Markdown link, such
as `[ops/deploy.md](ops/deploy.md)`, or with a plain path, such as `ops/deploy.md`, in
any column after the first. A row may name several files, in reading order; its task load
is the index plus every file it names.

### Measures

| Measure | How it is counted |
|---|---|
| Index size | Lines in the index |
| Task load | Tokens in the index plus the files a routing row names, at `chars_per_token` characters a token |
| Freshness | Standing files whose `last_verified` is older than `freshness_days` |
| Amendment flow | Proposals waiting, and proposals waiting longer than `stall_days` |

### Amendments

1. An agent, or a person, edits a working copy and runs `crgp propose --from DIR`, or
   an agent calls the `propose_amendment` MCP tool, which changes only the files it
   names. Either way `crgp` publishes one folder per proposal in the state folder,
   atomically: a unified patch, a JSON record valid against
   `schema/proposal.schema.json`, a Markdown summary, and a hash of every file the patch
   is based on. A result that fails `check` is flagged in the record.
2. A steward reads it with `crgp review show ID`.
3. `crgp review apply ID` takes the state folder's lock, refuses if any file the patch is
   based on has changed since the proposal was made, patches a trial copy, refuses if
   `check` fails on it, backs up every file it will touch, stages every write, then
   commits. If a write fails part way, every change is rolled back; if the rollback
   itself fails, a journal in the state folder names the backups to restore from, and no
   further decision is taken until it is cleared. `crgp review reject ID` marks a
   proposal `rejected` under the same lock.
4. A proposal still waiting after the stall period whose patch no longer applies is
   marked `superseded` by `crgp review sweep`, which also runs whenever `review` or
   `propose` runs. A proposal that cannot be read is reported and left as it is.

A CRGP context is plain Markdown, so `crgp` refuses to replace or restore a file that
carries security metadata it cannot reproduce exactly: an access control list, any
extended attribute (apart from `security.selinux` labels and the macOS
`com.apple.provenance` marker, which the system sets itself), or a setuid, setgid or
sticky bit. On macOS an extended access control list is detected with `acl_get_fd_np`;
any failure to inspect it, other than the documented "no ACL" and end-of-list results,
also refuses.
It also refuses to create or replace a file in a folder with a default access control
list, which a new file would inherit (on macOS, any extended ACL on the folder). The same
checks run again, together with the file's identity, mode, owner and group, immediately
before each staged file is renamed into place, so a change made during the apply is
detected rather than overwritten. A replaced or restored file keeps its
original mode, owner and group: the staging file stays private to `crgp` while it is
written, then takes the original owner and group (the apply is refused if that is not
permitted) and mode, and is checked before it is renamed into place. The journal records
them, and the names of rollback and recovery staging files, so an interruption at any
point can be recovered. A file that an apply creates takes the parent folder's default, subject to the
umask. Backups are written readable by their owner only. The names of staging files are
recorded in the journal before any of them is created, so an interruption while staging
is cleaned up by the next review command. `max_files` applies to the result of an apply
as well as to the live context.

`crgp review recover` restores the files an interrupted apply touched from its backups,
or finishes recording an apply that had committed but not yet been archived. The journal
records each file's hash before and after the apply, so recovery leaves untouched files
alone, and reports any file whose content is neither, without overwriting it. Each backup
is checked against the recorded hash before it is restored; a damaged backup is reported
and the live file is left as it is. A rejection is journalled too, so an archive step
that fails is finished by the next review command. A proposal
whose journal would be too large for recovery to read is refused before anything is
written.

On first use `crgp` writes the context's identity (a random id plus the root folder's
device and inode numbers) into the state folder, and records it in every journal. Every
decision, and recovery, is refused if the context opened does not match, so two contexts
can never share one state folder. The identity file is staged, synced and published with
a no-replace rename, and `crgp` never overwrites one it cannot read: it stops and says how
to recover. The state folder may not be, contain or overlap the context root, its root
files or its scope folders. Overlap is checked by path and, in both directions, by the
device and inode numbers of every existing folder, so case aliases on case-insensitive
volumes are caught too.

Every state change records a `decided` timestamp.

### Concurrent writers

`crgp` serialises its own decisions with a lock in the state folder, and it detects
edits by other writers. Immediately before every change it makes, whether applying,
rolling back or recovering, it checks that the folder, the file's identity, its content,
its mode, owner and group and its security metadata are still what it expects, and that
the staged copy it is about to publish is the one it wrote. It never replaces a file that
another writer has created. On any mismatch it leaves the file alone, keeps the journal
and reports a conflict for the steward.

### Security notes

* Concurrent edits by other writers during an apply or a recovery are out of scope:
  `crgp` detects them and stops, but it does not guarantee atomicity with other writers.
  Do not edit the context while an apply or a recovery runs.
* A refusal for unsupported metadata, an access control list or a size limit happens
  before any backup, staging file or journal is written.
* The index and the orchestration file must be different files; a configuration that
  names the same file twice, by path, by case or through a hard link, is refused.
* The MCP server never applies or rejects anything.

The state folder must sit on a local filesystem. `crgp` locks it with `flock`, which is
advisory on macOS, and NFS can be configured so that locks are local to each client, so
state shared over a network filesystem is not supported. Applied and rejected records are
copied to the state folder's archive.

## Configuration

A context root may hold `crgp.toml`. Every key is optional, and these are the defaults:

```toml
index = "OPERATIONS.md"
orchestration = "ORCHESTRATE.md"
topics = "ops"
projects = "ops/projects"
archive = "ops/archive"
state = ".crgp"

[limits]
index_lines = 150
task_load_tokens = 10000
freshness_days = 90
chars_per_token = 4
stall_days = 3
max_file_bytes = 1048576
max_amendment_bytes = 4194304
max_files = 10000
max_waiting_proposals = 20
max_context_bytes = 67108864
max_search_results = 200
max_route_results = 20
mcp_concurrency = 2
max_response_bytes = 8388608

[text]
banned_chars = []
```

* Paths are relative to the context root. `state` may also be absolute or start with
  `~`; it holds proposals, backups, the apply journal and the archive of decided
  proposals. An absolute `state` must lie genuinely outside the context. `crgp` resolves
  it one component at a time from `/`, expanding at most 40 symbolic links, and refuses it
  the moment the walk visits the root or any folder inside it, even if a later link leads
  back out; it then asks for a path relative to the root instead. An external state folder is opened once with the context and used
  through that handle.
* **Trust boundary.** You must trust the folders above the configured context root, and
  above an external absolute state folder: `crgp` resolves links there once, with normal
  filesystem semantics, so system links such as `/tmp` and `/var` on macOS work. From the
  context root downwards every component is opened without following links: the root
  itself (a root that is a symbolic link is refused), every context file, and a state
  folder configured inside the context, whether written as a relative path or as an
  absolute path that lands inside the root. `crgp.toml` is read through the same pinned
  root handle that every operation then uses.
* `crgp` never follows a symbolic link inside the context, never reads or writes a file
  with more than one hard link, and never reads the state folder as part of the context,
  whatever name it is reached by.
* `max_file_bytes` caps every file `crgp` reads or proposes; `max_amendment_bytes` caps
  the total size of one proposal; `max_files` caps how many files a context may hold;
  `max_waiting_proposals` caps how many proposals may wait at once. A proposal's
  summary may be at most 512 KiB, and `crgp` refuses a proposal before publishing it if
  any of its files would exceed what a reviewer's command can read.
* `max_context_bytes` caps the total size of the context read for one operation;
  `max_search_results` and `max_route_results` cap the matches returned, and the output
  says when results were cut short. Search and route queries may be at most 1 KiB.
  `mcp_concurrency` is how many MCP requests are worked on at once, from 1 to 64. Both
  `max_files` and `max_context_bytes` apply to the result of an apply as well as to the
  live context, so an amendment that would cross either limit is refused before anything
  is written.
* `stall_days` and `freshness_days` must lie between 0 and 36,500.
* `banned_chars` is a per-context house rule, written as code points. For example,
  `banned_chars = ["U+2013", "U+2014"]` bans en and em dashes.
* Set `orchestration = ""` for a context without an orchestration file.

## MCP server

`crgp serve` speaks the Model Context Protocol over stdio.

* **Resources:** the index, the orchestration file and every context file, with title,
  purpose and kind in each resource's metadata.
* **Tools:** `search`, `route`, `read_file`, `check`, `audit`, `propose_amendment` and
  `list_proposals`. `read_file` takes a context-relative path and refuses absolute
  paths, `..` and symbolic links. Every tool reads the context through the same scoped
  snapshot, so none of them follows a symbolic link or reads the state folder.
* **Prompts:** `amend` (how to record a new fact as an amendment) and `prune` (find stale
  or duplicated text in the files you opened).

The server bounds its work. Each request takes one permit from a pool of
`mcp_concurrency` before it does any work. Below that, the stdio transport admits at most
twice `mcp_concurrency` requests that have not yet had their response written: once that
many are outstanding it stops reading new requests until a response has been written to
stdout, so a client that reads slowly holds back its own requests and neither requests
nor responses queue up without limit. A request keeps its place until its handler has
finished and its response has been written or, if the client cancelled it, discarded; a
request cancelled while waiting for a work permit stops waiting at once. A response
larger than `max_response_bytes` (8 MiB by default) is replaced by an error. The residual
is small and fixed: rmcp still creates one task per admitted request.

There is no tool to apply or reject a proposal. `propose_amendment` writes a proposal and
never applies it; a steward decides from the command line. That separation is the
governance guarantee.

### Claude Code

```sh
claude mcp add crgp -- crgp serve --root /path/to/context
```

Or in a project's `.mcp.json`:

```json
{
  "mcpServers": {
    "crgp": {
      "command": "crgp",
      "args": ["serve", "--root", "/path/to/context"]
    }
  }
}
```

### Codex

In `~/.codex/config.toml`:

```toml
[mcp_servers.crgp]
command = "crgp"
args = ["serve", "--root", "/path/to/context"]
```

### Cursor

In `.cursor/mcp.json` for one project, or `~/.cursor/mcp.json` for all of them:

```json
{
  "mcpServers": {
    "crgp": {
      "command": "crgp",
      "args": ["serve", "--root", "/path/to/context"]
    }
  }
}
```

## Development

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same three steps on Linux and macOS for every push and pull request, plus
`cargo deny` (advisories, bans, licences and sources, configured in `deny.toml`), a
TruffleHog secret scan from a pinned, checksum-verified release, and CodeQL. CodeQL on a
private repository needs GitHub Advanced Security, so the CodeQL job runs only while the
repository is public and is skipped otherwise.

## Licence

The specification is published under CC BY 4.0. The implementation is licensed under the
Apache License, Version 2.0: see `LICENSE` and `NOTICE`.
