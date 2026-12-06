# CRGP documentation

The Context Routing Governance Protocol (CRGP) is an open protocol for the
context AI agents work from: the rules, facts and conventions they follow. A
context is a folder of plain Markdown files. A short routing index sends each
task to the few files it needs, every agent host reads the same text, and
agents propose changes that a person reviews and applies. `crgp` is the
reference implementation: one binary with a command line for people and an MCP
server for agents.

* **Fewer tokens per task.** An agent reads the index and the files its task
  needs. In the example context, a rollback loads the index and one topic
  file: an estimated 1,147 tokens against a budget of 8,000. The load depends
  on those files alone, however large the rest of the context grows. Across
  a sample of 53 context files from our own infrastructure, a typical task
  loads about 95% fewer tokens than the full collection, and the heaviest
  about 92% fewer.
  `crgp route` reports it before anything is read, and `crgp check` warns when
  a route goes over budget.
* **One context to manage.** Every host reads the same files, so there is one
  copy to keep current. Every change is a proposal with a patch and a summary.
  A steward applies or rejects it, and each apply is checked, backed up and
  recorded. `crgp audit` reports what is stale, what is over budget and what
  is waiting for a decision.
* **Only files and folders.** A context needs no database, no hosted service
  and no account. It lives on an ordinary filesystem, fits in a git repository
  and opens in any editor. The MCP server is a local process that the agent
  host starts. Stop using `crgp` and the context is still a readable set of
  documents.

```sh
cargo install --locked --git https://github.com/DodonaResearch/crgp crgp
crgp init my-context
cd my-context
crgp check
```

Published by Dodona Research. The specification is licensed under CC BY 4.0
and `crgp` under the Apache License, Version 2.0.

## Get started

| Page | What you will learn |
|---|---|
| [What is CRGP?](get-started/what-is-crgp.md) | The problem it solves, the idea behind it and who it is for |
| [Quickstart](get-started/quickstart.md) | Install `crgp`, create a context, connect an agent and apply your first reviewed change, in five minutes |

## About CRGP

| Page | What you will learn |
|---|---|
| [Architecture](about/architecture.md) | The five layers, the participants and how an agent moves through a task |
| [The context](about/context.md) | Files, folders, naming, frontmatter and kinds |
| [Routing](about/routing.md) | The routing table, task load, budgets, `crgp route` and `crgp search` |
| [Amendments](about/amendments.md) | Proposing, reviewing, applying, rejecting and superseding changes, and why agents never apply |
| [Audit](about/audit.md) | Every measure, its limit and what to do when it is over |
| [Hosts](about/hosts.md) | One `AGENTS.md` per project, alias files and root rules, so every host reads the same instructions |
| [Versioning](about/versioning.md) | Dated specification versions, conformance levels and extensions |

## Use CRGP

| Page | What you will learn |
|---|---|
| [Write a routing index](guides/write-a-routing-index.md) | A complete index for a fictional team, explained section by section |
| [Write topic files](guides/write-topic-files.md) | A complete topic file, and how to split, prune and archive |
| [Write an orchestration file](guides/write-an-orchestration-file.md) | Who leads, handing work between agents, background agents and standing rules |
| [Project files](guides/project-files.md) | `AGENTS.md` templates, aliases and pointers into the context |
| [Connect agents](guides/connect-agents.md) | MCP configuration for Claude Code, Codex and Cursor, and what the agent sees |
| [Review amendments](guides/review-amendments.md) | The steward's workflow, every `crgp review` command and every refusal |
| [Migrate to CRGP](guides/migrate.md) | Turning one large instruction file into a context |
| [Multiple machines](guides/multiple-machines.md) | The Distribution extension and the local-filesystem requirement |
| [Shared skills](guides/shared-skills.md) | The Shared Skills extension: one source for every host's skills |

## Reference

| Page | What it covers |
|---|---|
| [CLI](reference/cli.md) | Every command and flag, exit codes and JSON output shapes |
| [MCP server](reference/mcp-server.md) | Every resource, tool (with its input schema) and prompt, and the governance boundary |
| [Configuration](reference/configuration.md) | Every `crgp.toml` key with its default |
| [Frontmatter](reference/frontmatter.md) | Every key, its type and its rules for each kind of file |
| [Proposal record](reference/proposal-record.md) | The record schema and the layout of the state folder |
| [Limits](reference/limits.md) | Every limit and what happens when it is reached |

## Security

| Page | What it covers |
|---|---|
| [Security](security/security.md) | The threat model, the trust boundary, what the MCP server can and cannot do, crash recovery and the known limits |

## Examples

| Page | What it holds |
|---|---|
| [Example context](examples/README.md) | A complete fictional context that passes `crgp check`, with a project repository and verified output |

## The specification

The normative specification lives beside these docs, in
[`specification/2026-12-05/`](../specification/2026-12-05/index.md), with the
proposal record and frontmatter schemas in
[`schema/2026-12-05/proposal.schema.json`](../schema/2026-12-05/proposal.schema.json)
and
[`schema/2026-12-05/frontmatter.schema.json`](../schema/2026-12-05/frontmatter.schema.json).
These docs describe the protocol as `crgp` 0.1.0 implements it.
