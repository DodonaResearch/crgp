# Architecture

A CRGP context is organised in five layers, each with one job and its own rate
of change. Agents move down through the layers only as far as their task needs.
Around the layers sit four procedures: routing, enforcement, amendment and
audit.

## The five layers

```mermaid
flowchart TD
    R["<b>Root rules</b><br/>one screen, loaded by every host in every session"]
    I["<b>Routing index</b><br/>OPERATIONS.md: routes each kind of task to its files"]
    T["<b>Topic files</b><br/>ops/*.md: facts for one subject each"]
    O["<b>Orchestration file</b><br/>ORCHESTRATE.md: how agents work"]
    A["<b>Archive</b><br/>ops/archive/*.md: dated records, opened only on demand"]
    P["<b>Project files</b><br/>AGENTS.md in each repository"]
    R --> I
    R --> O
    I --> T
    T -. "history, when a task needs it" .-> A
    P -. "points to topic files instead of repeating them" .-> T
```

| Layer | Holds | Loaded | Changes |
|---|---|---|---|
| **Root rules** | The rules that hold in every session, plus pointers to the index and the orchestration file | Every session, by every host, at user level | Rarely, by a steward's decision |
| **Routing index** | A short orientation and a routing table from kinds of task to files | Whenever a task touches shared infrastructure or process | When a topic is added, split or retired |
| **Topic files** | Facts about one subject: deployment, hosting, secrets locations, one project | Only when the index routes a task to them | Whenever the systems they describe change |
| **Archive** | Dated records kept for reference: completed audits, migrations, incident write-ups | Only when a task needs the history | Records are added, rarely edited |
| **Project files** | Instructions for one repository: how to build, test and work in it | Every session started inside that repository | With the project |

The orchestration file sits beside the index. It holds conduct (who leads, how
work moves between agents, standing process rules) where topic files hold
facts. Root rules may point to it directly, because conduct applies to every
session.

Separating the layers lets each be kept in the way it needs. Rules are few,
short and stable, so they can be loaded everywhere. Facts change often, so they
live in small files with verification dates. History is kept, out of the way.
Project instructions travel with the project.

## Participants

| Participant | Role |
|---|---|
| **Host** | An agent harness such as Claude Code, Codex or Cursor. Loads the root rules and the project file at session start, follows the index and runs hooks around tool calls. |
| **Agent** | The model working in a session. Reads context, does the task and proposes amendments. |
| **Steward** | A named person, or a small group, who applies or rejects every proposed change. |
| **Proposer** | Anything that drafts a change for the steward: an agent in a session, a person, or a scheduled job. |
| **Node** | A machine that holds a copy of the context and on which hosts run. |

## How an agent moves through a task

A session starts with the root rules and the project file. Most tasks need
nothing more. When a task touches shared infrastructure or process, the agent
reads the index, opens the files its routing row names and does the work. If
the work changed something the context describes, the agent proposes an
amendment before it finishes.

```mermaid
sequenceDiagram
    autonumber
    actor Eng as Engineer
    participant Host as Agent host
    participant Agent
    participant MCP as crgp serve
    actor Steward
    Host->>Agent: root rules + AGENTS.md
    Eng->>Agent: "Roll back last night's release"
    Agent->>MCP: route("roll back last night's release")
    MCP-->>Agent: OPERATIONS.md + ops/deployment.md, 1,147 tokens
    Agent->>MCP: read_file("ops/deployment.md")
    MCP-->>Agent: the rollback procedure
    Agent->>Eng: rolls back, following the procedure
    Note over Agent: The procedure said about two minutes,<br/>it took ten because of a cold cache.
    Agent->>MCP: propose_amendment(ops/deployment.md, summary)
    MCP-->>Agent: proposal 20261205-1410, status proposed
    Agent->>Eng: done, with one amendment waiting for review
    Steward->>Steward: crgp review show 20261205-1410
    Steward->>Steward: crgp review apply 20261205-1410
```

The agent never needed the hosting, monitoring or secrets files, and it never
wrote to the context. The lesson it learned reaches every future session, on
every host, once the steward applies it.

## Procedures

| Procedure | What it does | In `crgp` | Page |
|---|---|---|---|
| **Routing** | Brings each task the smallest set of context that serves it | `crgp route`, `crgp search`, the `route` and `search` tools | [Routing](routing.md) |
| **Enforcement** | Refuses breaches of critical rules before they happen | Outside `crgp`: host hooks, CI and `crgp check` in pre-commit | [Amendments](amendments.md#enforcement) |
| **Amendment** | Captures, proposes, reviews and applies changes | `crgp propose`, `crgp review`, the `propose_amendment` tool | [Amendments](amendments.md) |
| **Audit** | Measures the health of the context against fixed limits | `crgp audit`, `crgp check` | [Audit](audit.md) |
| **Distribution** | Keeps every node's copy identical (an extension) | Outside `crgp` | [Multiple machines](../guides/multiple-machines.md) |

## Where crgp fits

`crgp` is one binary. People use its command line; agents use its MCP server.
Both read the same context through the same checks.

```mermaid
flowchart LR
    subgraph People
        Dev["Engineer or steward"]
    end
    subgraph Agents
        H["Agent host"]
    end
    subgraph crgp["crgp binary"]
        CLI["Command line<br/>init, check, audit, route,<br/>search, propose, review"]
        SRV["MCP server<br/>crgp serve"]
        CORE["crgp-core<br/>config, checks, measures,<br/>routing, amendments"]
    end
    CTX[("Context folder<br/>Markdown files")]
    ST[("State folder<br/>.crgp: proposals, backups,<br/>journal, archive")]
    Dev --> CLI
    H -- "stdio, MCP" --> SRV
    CLI --> CORE
    SRV --> CORE
    CORE -- "read" --> CTX
    CORE -- "apply, only from review" --> CTX
    CORE -- "read and write" --> ST
```

The MCP server reads the context and writes proposals to the state folder. Only
`crgp review apply`, run by a person at a terminal, writes to the context.

## Design principles

1. **Ownership.** Context lives in plain files the organisation controls,
   readable by any model and loadable by any host.
2. **One source.** Every fact has exactly one home, and every host reads the
   same text.
3. **Least context.** A task loads what it needs and nothing else.
4. **Enforce what matters.** Rules that protect production, publishing and data
   are implemented as hooks that refuse a breach before it happens.
5. **Reviewed change.** Context changes only through proposals a steward
   approves.
6. **Deliberate pruning.** Removing what is stale is as much a part of
   amendment as adding what is new.

## Next steps

* [The context](context.md): files, folders, naming and frontmatter.
* [Routing](routing.md): the routing table and task load.
* [Amendments](amendments.md): the lifecycle of a change.
