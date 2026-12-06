# CRGP

**Documentation and specification: [dodonaresearch.com/crgp](https://dodonaresearch.com/crgp/)**

The Context Routing Governance Protocol (CRGP) is an open protocol for organising,
sharing and governing the context from which AI agents work. Across a sample of Dodona
Research's own infrastructure, a typical task requires approximately 95% fewer context
tokens than loading everything we hold.

![95% fewer context tokens per task: loading the full collection costs about 87,600 tokens, the heaviest routed task about 7,200 (92% fewer) and the typical routed task about 4,100 (95% fewer)](assets/crgp-token-saving.png)

* **Fewer tokens per task.** A short routing index sends each task to the few files it
  needs. In that sample of 53 context files, even the most context-intensive task
  requires 92% fewer tokens than the full collection. Every route is measured against
  a token budget, so growth can be seen and managed. (Estimates, at four characters per
  token.)
* **One context to manage.** Every agent host reads the same files, so a change is made
  in one place. Agents propose amendments; a person, the steward, applies or rejects
  them, and every apply is checked, backed up and recorded.
* **Only files and folders.** A context is plain Markdown on an ordinary filesystem. It
  needs no database, hosted service or account, fits in a Git repository and opens in
  any editor.

This repository holds the specification and `crgp`, its reference implementation: one
binary with a command line for people and an MCP server for agents.

## Documentation

The documentation and specification are published at
[dodonaresearch.com/crgp](https://dodonaresearch.com/crgp/), with the
[quickstart](https://dodonaresearch.com/crgp/docs/get-started/quickstart.html) and
[What is CRGP?](https://dodonaresearch.com/crgp/docs/get-started/what-is-crgp.html) as
good places to start. Their sources are in this repository:

| Path | What it is |
|---|---|
| `docs/` | The documentation, starting at `README.md` |
| `specification/2026-12-05/` | The specification, starting at `index.md` |
| `schema/2026-12-05/proposal.schema.json` | JSON Schema for proposal records |
| `schema/proposal.schema.json` | The schema version this implementation validates against |
| `crates/crgp-core/` | The library: configuration, checks, measures, search, routing and amendments |
| `crates/crgp/` | The binary: command line and MCP server |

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
amendment is applied only if the result has no `crgp check` errors.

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
| `crgp search TEXT [--topics] [--projects] [--archive] [--json]` | Match text against titles, purposes, routes, repos and headings, printing paths rather than file contents; searches topics and projects by default |
| `crgp audit [--json]` | Print the measures with their limits and a status for each |
| `crgp route TASK [--limit N] [--json]` | Rank the topic files for a task, with their load in tokens, and warn when the index plus those files exceeds the budget |
| `crgp propose --from DIR [--summary TEXT] [--json]` | Diff a working copy against the context and write a proposal |
| `crgp review [list]` | List proposals and their states |
| `crgp review show ID` | Print a proposal's files, flags, quoted summary and patch, with the flags repeated at the end |
| `crgp review apply ID` | Apply a proposal (command line only, for the steward) |
| `crgp review reject ID` | Reject a proposal (command line only, for the steward) |
| `crgp review sweep` | Supersede stalled proposals whose patch no longer applies (command line only, for the steward) |
| `crgp review recover` | Recover from an interrupted apply recorded in the journal (command line only, for the steward) |
| `crgp serve` | Run the MCP server over stdio |

### What `check` validates

Errors (exit 1):

* a file in the topics, projects or archive folder that breaks its naming rule;
* a missing index or orchestration file;
* an index with no routing table;
* a symbolic link, a file with more than one hard link, a file that is not valid UTF-8,
  or a file over `max_file_bytes` anywhere in the context;
* more files in the topics, projects and archive folders than `max_files` (a context over
  `max_context_bytes` is refused outright rather than checked);
* missing or malformed frontmatter (only a line feed ends a frontmatter line, and a
  carriage return before it is an error), a missing or unknown key, or a `kind` that does not
  match the file's folder;
* a `last_verified` that is not `YYYY-MM-DD` or lies in the future;
* a topic file with no row in the index's routing table;
* a project file not listed in the index by name in backticks or in a routing row;
* an archive record that no context file links to;
* a broken relative link;
* a banned character (see `banned_chars` below);
* a line that looks like a secret value;
* an archive record that links only to itself;
* an unresolved distribution conflict copy, in the scope folders or in the context root.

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
   marked `superseded` by `crgp review sweep`, which also runs at the start of every
   other steward review command except `crgp review recover`. `crgp propose` and the MCP
   server never run it, so a proposer cannot retire other proposals. A proposal record
   that cannot be read is reported by `crgp review list` and skipped by the others; it is
   left as it is.

#### Reviewing a proposal safely

Everything a proposal supplies is treated as untrusted when it is shown to the steward.
Every human-readable command line output that carries context or proposal text (the
`--json` outputs are JSON for programs) escapes control
characters, every Unicode default-ignorable code point (including bidirectional controls,
zero-width characters, variation selectors, Hangul fillers, the tag block and the
reserved default-ignorable range up to U+E0FFF), the remaining format characters, line
and paragraph separators and the blank U+2800 as `\u{...}`. An emoji variation selector
is escaped and flagged like any other, so a proposal that adds an emoji with U+FE0F
carries a flag. `crgp review
show` prints a fixed header naming the proposal, the files it touches, its flags, the
proposer's summary as an indented quote (each line prefixed with `  > `, cut at 4,000
characters), the patch, and then the flags again. A proposal is flagged when its added
lines, or its decoded frontmatter values, contain such characters, and a path containing
them, or a line break, is refused outright.

#### File metadata

A CRGP context is plain Markdown, so `crgp` refuses to replace or restore a file that
carries metadata it does not reproduce: an access control list, any extended attribute
other than the file's SELinux label (`security.selinux`) and the macOS
`com.apple.provenance` marker, or a setuid, setgid or sticky bit. On macOS an extended
access control list is detected with `acl_get_fd_np`; any failure to inspect it, other
than the documented "no ACL" and end-of-list results, also refuses. It also refuses to
create or replace a file in a folder with a default access control list, which a new file
would inherit (on macOS, any extended ACL on the folder). These checks run in a preflight
before any backup, staging file or journal is written.

A replaced or restored file keeps its original mode, owner, group and SELinux label. An
administrator-assigned label is part of the file's access policy, so it is never left to
the default: the staging file stays private to `crgp` while it is written, then takes
the original owner and group (the apply is refused if that is not permitted), mode and
label, each verified by reading it back, before it is renamed into place. If the label
cannot be set or verified, the apply is refused and its staging files are removed. On
systems without SELinux the label is absent and nothing extra happens. A file that an
apply creates keeps the defaults of its folder: the umask for its mode, and the policy's
default label. Backups are written readable by their owner only.

Immediately before each staged file is renamed into place, apply checks again that the
target's folder, identity, content, mode, owner, group, label and metadata are what the
preflight saw, and that the staged copy still has the identity, permissions, label and
content it was written with. A mismatch stops the apply, which rolls back what it had
already committed.

#### Journal and recovery

Before an apply changes anything it writes a journal to the state folder. The journal
records, for each file, its hash before and after the apply, its mode, owner, group and
label, and the names of the staging files, each recorded before the file is created.
Rollback and recovery record the names of their own staging files the same way.

`crgp review recover` acts on that journal. Other review commands finish a committed
apply or rejection and clean up a prepared one by themselves, and otherwise refuse to take
a decision until recovery has run. Recovery restores each file the apply had replaced or deleted from its backup (after checking the
backup against the recorded hash), removes each file the apply had created, leaves alone
any file still at its original content, removes recorded staging files, and finishes the
record and archive of an apply or rejection that had already committed. Immediately
before each restore or removal it checks the folder's identity and the target's identity,
content, mode, owner, group, label and metadata against what it saw when it planned; for
a restore it also checks the parent folder's inherited ACL and the copy it staged.
Inline rollback during an apply makes the same checks, again after writing each restore
copy. Anything unexpected is reported to the steward, the file is left as it is and the
journal is kept.

Recovery reverses only the journalled changes. Some artefacts can remain after an
interruption and are safe to remove by hand once you are satisfied: folders created for
new files, which `check` ignores while they are empty, and backups under the state
folder's `backups` folder, including backups written just before an interrupted apply
recorded its journal. `crgp` keeps backups deliberately and never deletes them. These
guarantees assume a local filesystem with POSIX semantics, where a rename within a folder
is atomic and `fsync` on files and folders makes them durable; on storage that does not
honour `fsync`, a power loss can lose recent changes.

A rejection is journalled too, so an archive step that fails is finished by the next
review command. A proposal whose journal would be too large for recovery to read is
refused before anything is written. `max_files` and `max_context_bytes` apply to the
result of an apply as well as to the live context.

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
rolling back or recovering, it checks the folder, the file's identity, content, mode,
owner, group, label and security metadata, and the staged copy it is about to publish, as
described above. It never replaces a file that another writer has created. On any
mismatch it leaves the file alone, keeps the journal and reports a conflict for the
steward. A change made by another writer in the short interval between that final check
and the rename or removal cannot be detected.

### Security notes

* Concurrent edits by other writers during an apply or a recovery are out of scope:
  `crgp` detects them at each check and stops, but it does not guarantee atomicity with
  other writers. Do not edit the context while an apply or a recovery runs.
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
max_files_per_proposal = 1000

[text]
banned_chars = []
```

* Paths are relative to the context root. `state` may also be absolute or start with
  `~`; it holds proposals, backups, the apply journal and the archive of decided
  proposals. An absolute `state` must lie genuinely outside the context. `crgp` resolves
  it one component at a time from `/`, expanding at most 40 symbolic links, and refuses it
  the moment the walk visits the root or any folder inside it, even if a later link leads
  back out; it then asks for a path relative to the root instead. An external state
  folder that exists when the context is opened is opened once and used through that
  handle; one created later is opened on first use and kept.
* **Trust boundary.** You must trust the folders above the configured context root, and
  above an external absolute state folder: `crgp` resolves links there once, with normal
  filesystem semantics, so system links such as `/tmp` and `/var` on macOS work. From the
  context root downwards every component is opened without following links: the root
  itself (a root that is a symbolic link is refused), every context file, and a state
  folder configured inside the context, which must be written as a relative path: an
  absolute state path that reaches into the context is refused. `crgp.toml` is read
  through the same pinned root handle that every operation then uses.
* `crgp` never follows a symbolic link inside the context, never reads or writes a file
  with more than one hard link, and never reads the state folder as part of the context,
  whatever name it is reached by.
* `max_file_bytes` caps every context file `crgp` reads or proposes; `max_amendment_bytes` caps
  the total size of one proposal; `max_files` caps how many files a context may hold;
  `max_waiting_proposals` caps how many proposals may wait at once;
  `max_files_per_proposal` caps how many files one proposal may name. A proposal's
  summary may be at most 512 KiB, and `crgp` refuses a proposal before publishing it if
  any of its files would exceed what a reviewer's command can read.
* `max_context_bytes` caps the total bytes read into one snapshot of the context, which
  `check`, `audit`, `search`, `route`, resource listing, `propose` and `apply` take;
  `read_file` and reading a single resource open just that file, bounded by
  `max_file_bytes`.
  `max_search_results` and `max_route_results` cap the matches returned, and the output
  says when results were cut short. Search and route queries may be at most 1 KiB.
  `mcp_concurrency` is how many MCP requests are worked on at once, from 1 to 64.
  `max_response_bytes` caps the size of one MCP response. Both `max_files` and
  `max_context_bytes` apply to the result of an apply as well as to the live context, so
  an amendment that would cross either limit is refused before anything is written.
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
  paths, `..` and symbolic links. `search`, `route`, `check`, `audit`, resource listing
  and `propose_amendment` read the context through one scoped snapshot; `read_file` and
  resource reads open a single file through the same guarded opener. None of them follows
  a symbolic link or reads the state folder as part of the context; `audit`,
  `list_proposals` and `propose_amendment` do read proposal records in the state folder.
  `list_proposals` returns each summary's first line, cut at 200 characters, and at most 20
  file names per proposal. Errors given to an agent use context-relative paths, and the
  proposing host's name is not returned.
* **Prompts:** `amend` (how to record a new fact as an amendment) and `prune` (find stale
  or duplicated text in the files you opened).

The server bounds its work. Each request takes one permit from a pool of
`mcp_concurrency` before it does any work. Below that, the stdio transport admits at most
twice `mcp_concurrency` requests that have not yet had their response written: once that
many are outstanding it stops reading new requests until a response has been written to
stdout, so a client that reads slowly holds back its own requests and neither requests
nor responses queue up without limit. A request keeps its place until its handler has
finished and its response has been written or, if the client cancelled it, discarded; a
request cancelled while waiting for a work permit stops waiting as soon as the transport
reads the cancellation, which it does only when it has a free slot. A response
larger than `max_response_bytes` (8 MiB by default) is replaced by an error. A request
whose id matches one that is still outstanding is refused with a JSON-RPC error, and the
first request keeps its place. The work of `search`, `route`, `check`, `audit` and
`propose_amendment` runs off the async executor while holding its permit. A proposal
naming more than `max_files_per_proposal` files (1,000 by default) is refused before any
other work, and a diff whose line counts multiply to more than 4,000,000 is written as a
single hunk that replaces the whole file, so no proposal can keep the diff running for
long. The residual is small and fixed: rmcp still creates
one task per admitted request.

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
