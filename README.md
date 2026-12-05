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

You need a Rust toolchain (stable). From a clone of this repository:

```sh
cargo install --path crates/crgp
```

Or straight from the repository:

```sh
cargo install --git https://github.com/DodonaResearch/crgp crgp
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
archive record and an `AGENTS.md` template. It refuses to overwrite existing files
unless you pass `--force`.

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
| `crgp serve` | Run the MCP server over stdio |

### What `check` validates

Errors (exit 1):

* a file in the topics, projects or archive folder that breaks its naming rule;
* a missing index or orchestration file;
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

### Measures

| Measure | How it is counted |
|---|---|
| Index size | Lines in the index |
| Task load | Tokens in the index plus one topic file, at `chars_per_token` characters a token |
| Freshness | Standing files whose `last_verified` is older than `freshness_days` |
| Amendment flow | Proposals waiting, and proposals waiting longer than `stall_days` |

### Amendments

1. An agent, or a person, edits a working copy and runs `crgp propose --from DIR`, or
   an agent calls the `propose_amendment` MCP tool. Either way `crgp` writes three files
   to the state folder: a unified patch, a JSON record valid against
   `schema/proposal.schema.json`, and a Markdown summary. A result that fails `check` is
   flagged in the record.
2. A steward reads it with `crgp review show ID`.
3. `crgp review apply ID` patches a trial copy, refuses if `check` fails on it, backs up
   every file it will touch, applies the patch and marks the proposal `applied`.
   `crgp review reject ID` marks it `rejected`.
4. A proposal still waiting after the stall period whose patch no longer applies is
   marked `superseded` the next time `review` or `propose` runs.

Every state change records a `decided` timestamp. Applied and rejected records are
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

[text]
banned_chars = []
```

* Paths are relative to the context root. `state` may also be absolute or start with
  `~`; it holds proposals, backups and the archive of decided proposals.
* `banned_chars` is a per-context house rule, written as code points. For example,
  `banned_chars = ["U+2013", "U+2014"]` bans en and em dashes.
* Set `orchestration = ""` for a context without an orchestration file.

## MCP server

`crgp serve` speaks the Model Context Protocol over stdio.

* **Resources:** the index, the orchestration file and every context file, with title,
  purpose and kind in each resource's metadata.
* **Tools:** `search`, `route`, `read_file`, `check`, `audit`, `propose_amendment` and
  `list_proposals`. `read_file` takes a context-relative path and refuses absolute
  paths, `..` and symbolic links that leave the root.
* **Prompts:** `amend` (how to record a new fact as an amendment) and `prune` (find stale
  or duplicated text in the files you opened).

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

CI runs the same three steps on Linux and macOS for every push and pull request.

## Licence

The specification is published under CC BY 4.0. The implementation is licensed under the
Apache License, Version 2.0: see `LICENSE` and `NOTICE`.
