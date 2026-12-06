# What is CRGP?

CRGP, the Context Routing Governance Protocol, is an open protocol for the
instructions and facts that AI agents work from. It keeps that context as
plain Markdown files in a folder and adds two disciplines: each task is routed
to the few files it needs, and every change is proposed, reviewed by a person
and recorded.

Three things follow.

**Tasks cost fewer tokens.** An agent reads a short index, then the one or two
files its task needs. In the example context, a rollback reads two files:

```console
$ crgp route "roll back last night's release"
Read OPERATIONS.md (742 tokens), then:
    9      405 tokens  ops/deployment.md  Deploying, releasing or rolling back any service
Load: index plus the top file 1,147 tokens; index plus all 1 shown 1,147 tokens; budget 8,000.
```

The hosting, monitoring and secrets files stay unopened. The saving grows with
the context: across a sample of 53 context files from our own infrastructure,
a typical task loads about 95% fewer tokens than the full collection, and the
heaviest about 92% fewer. Token counts are estimates, and every routing row is measured against a budget, so growth shows
up as a warning before it becomes a habit.

**The context is easier to manage.** There is one shared source, and every
agent host reads it, so a correction is made once. Agents propose changes as
patches with plain-language summaries, and a person, the steward, applies or
rejects each one. Every apply is checked, backed up and recorded. An audit
reports which files are stale, which routes are over budget and which
proposals are waiting.

**It is only files.** A context is ordinary Markdown on an ordinary
filesystem. It needs no database, no hosted service and no account. Any model
can read it, any host can load it and any editor can change it. The
specification is open under CC BY 4.0, and the context remains a readable set
of documents without any tool at all.

`crgp` is the reference implementation: one binary with a command line for
people and an MCP server for agents. The server runs locally, started by the
agent host.

## The problem

Every team that works with coding agents ends up writing instructions for them.
It starts as one file. Then it grows.

* **Sprawl.** The file collects every lesson, deployment note, server name and
  rule anyone thought to write down. A few months in it runs to thousands of
  lines, and every session loads all of it whether the task needs it or not.
* **Drift.** The file describes how things were when someone last edited it.
  Servers move, pipelines change, and nothing tells the file.
* **Divergence.** Each agent host reads its own file: one host reads
  `CLAUDE.md`, another `AGENTS.md`, another `GEMINI.md`. The copies start equal
  and then each is patched separately. Two agents on the same repository end up
  following different rules.
* **No pruning.** Adding a line is easy and feels safe. Removing one needs
  someone to be sure it is stale, so nobody does. The file only grows.
* **Private memory.** Agents keep their own notes. A fact learned by one host
  is invisible to every other host and to the people who own the work.

The result is context that costs tokens on every task, is partly wrong, differs
between agents and cannot be trusted to hold the rules that matter.

## The idea

CRGP treats context as a small codebase of its own, with two disciplines.

**Route, don't load.** Context is split into short topic files, each holding
the facts for one subject. A routing index, short enough to read at the start
of any routed task, says which files serve which kind of task. An agent reads the index,
opens the one or two files its task needs and leaves the rest alone.

**Govern changes.** Agents learn things while they work, and the context should
learn with them. In CRGP an agent records what it learned as a proposal: a
patch with a plain-language summary. A person, the steward, reads the patch and
applies or rejects it. Agents can propose; only a steward can apply. Every
change is checked, backed up and recorded.

```mermaid
flowchart LR
    subgraph Hosts["Agent hosts"]
        A1["Claude Code"]
        A2["Codex"]
        A3["Cursor"]
    end
    subgraph Context["CRGP context (plain Markdown)"]
        I["Routing index<br/>OPERATIONS.md"]
        O["Orchestration file<br/>ORCHESTRATE.md"]
        T["Topic files<br/>ops/*.md"]
        P["Project files<br/>ops/projects/*.md"]
        R["Archive<br/>ops/archive/*.md"]
    end
    S(["Steward"])
    Hosts -- "read index, then only routed files" --> I
    I --> T
    I --> P
    T -.-> R
    Hosts -- "propose_amendment" --> Q["Proposals<br/>.crgp/proposals"]
    S -- "crgp review apply / reject" --> Q
    Q -- "checked, backed up, applied" --> Context
```

## What you get

* **The same rules everywhere.** One `AGENTS.md` per repository, imported by
  every host's own file name, and one set of root rules per host stating the
  same things. See [Hosts](../about/hosts.md).
* **Context that stays true.** Every topic file carries a `last_verified` date.
  `crgp audit` shows what is stale, what is over budget and what is waiting
  for review. See [Audit](../about/audit.md).
* **Changes you can trust.** Proposals are unified diffs with summaries. An
  apply refuses if the files changed since the proposal was made, refuses if the
  result fails `crgp check`, backs up every file it touches and rolls back on
  failure. See [Amendments](../about/amendments.md).

## Who it is for

* **A single developer** with one or two agents who wants a context that stays
  short and correct without rereading it every week.
* **A team** whose engineers use different agent hosts and need them to follow
  the same conventions, deployment rules and review policy.
* **An organisation** running agents across many repositories and machines,
  where changes to shared instructions need an owner, a record and a review.

## How the pieces fit

| Piece | What it is | Where to read more |
|---|---|---|
| The protocol | File conventions, routing, amendment and audit rules, conformance levels | [Architecture](../about/architecture.md), [Versioning](../about/versioning.md) |
| A context | A folder of Markdown that follows the protocol | [The context](../about/context.md) |
| `crgp` | The reference implementation: check, audit, route, search, propose, review, serve | [CLI reference](../reference/cli.md) |
| The MCP server | `crgp serve`, which gives agents read access and a proposal tool | [MCP server reference](../reference/mcp-server.md) |

## Next steps

* [Quickstart](quickstart.md): a working context and your first reviewed
  amendment in five minutes.
* [Architecture](../about/architecture.md): the five layers and how an agent
  moves through them.
* [Example context](../examples/README.md): a complete, fictional context that
  passes `crgp check`.
