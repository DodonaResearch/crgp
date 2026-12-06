# Architecture

A CRGP context is organised in five layers, each with one job and its own rate of
change, and four procedures act on it: routing, enforcement, amendment and audit.
Four participants take part: stewards, agents, hosts and implementations. This page
describes each, and the flows that connect them. It is non-normative except where it
uses requirement keywords; the normative detail lives in the pages it links to.

## Participants

```mermaid
flowchart TB
    subgraph People
        ST["Steward"]
        PR["Proposer<br/>(a person or a scheduled job)"]
    end
    subgraph Session["Agent session"]
        H["Host"]
        AG["Agent"]
    end
    subgraph Impl["Implementation"]
        AI["Agent interface"]
        SI["Steward interface"]
        CORE["Validation, routing,<br/>measures, amendments"]
    end
    CTX[("Context")]
    STATE[("State")]
    H -- "loads root rules and the<br/>repository instruction file" --> AG
    AG -- "read, route, check, propose" --> AI
    PR -- "propose" --> SI
    ST -- "review, apply, reject,<br/>sweep, recover" --> SI
    AI --> CORE
    SI --> CORE
    CORE -- "read" --> CTX
    CORE -- "write, on a steward's decision only" --> CTX
    CORE -- "read and write" --> STATE
```

| Participant | Role |
|---|---|
| **Steward** | A named person, or a small named group, accountable for the context. A steward reviews proposals and applies or rejects them, and runs the audit. |
| **Agent** | A model working in a session. It reads the context, does its task and proposes amendments when its work changes something the context describes. |
| **Host** | An agent harness. It loads the root rules file at user level and the repository instruction file in every session, gives the agent its tools, and runs hooks around tool calls. |
| **Implementation** | Software that validates a context, routes tasks, computes measures, publishes proposals and applies decisions. It offers an agent interface and a steward interface, which are separate. |

Two further roles appear in some pages:

| Role | Description |
|---|---|
| **Proposer** | Anything that drafts a proposal: an agent through the agent interface, a person, or a scheduled capture job. Proposers have no authority to decide. |
| **Node** | A machine that holds a copy of the context and on which hosts run. Under the [Distribution](extensions/distribution.md) extension, a context has several. |

## The five layers

```mermaid
flowchart TD
    R["<b>Root rules</b><br/>one screen, every session, every host"]
    I["<b>Routing index</b><br/>OPERATIONS.md: routes each kind of task to its files"]
    O["<b>Orchestration file</b><br/>ORCHESTRATE.md: how agents work"]
    T["<b>Topic files</b><br/>ops/*.md and ops/projects/*.md: facts, one subject each"]
    A["<b>Archive</b><br/>ops/archive/*.md: dated records, opened on demand"]
    P["<b>Repository instruction files</b><br/>AGENTS.md in each repository"]
    R --> I
    R --> O
    I --> T
    T -. "history, when a task needs it" .-> A
    P -. "points into the context<br/>instead of repeating it" .-> T
```

| Layer | Holds | Loaded | Changes |
|---|---|---|---|
| **Root rules** | The rules that hold in every session, and pointers to the index and the orchestration file | Every session, by every host, at user level | Rarely, by a steward's decision |
| **Routing index** | A short orientation and the routing table | When a task touches what the context describes | When a topic is added, split or retired |
| **Topic files** | Facts about one subject, including one file per project and a readme for the project files | Only when the index routes a task to them | Whenever the systems they describe change |
| **Archive** | Dated records kept for reference | Only when a task needs the history | Records are added and rarely edited |
| **Repository instruction files** | Instructions for one repository: what it is, how to build, test and work in it | Every session started inside that repository | With the repository |

The orchestration file sits beside the index. It holds conduct, meaning who leads, how
work moves between agents and machines, and the standing process rules, where topic
files hold facts. The root rules point to it directly, because conduct applies to every
session.

The root rules files, the repository instruction files and their alias files live
outside the context folder. The base protocol constrains them through
[Hosts and enforcement](base/hosts.md) and [Conformance](base/conformance.md); everything
inside the context folder is specified by [The context](base/context.md) and
[Files](base/files.md).

## Procedures

| Procedure | What it does | Specified in |
|---|---|---|
| **Routing** | Brings each task the smallest set of context that serves it | [Routing](base/routing.md) |
| **Enforcement** | Refuses breaches of critical rules before they happen, through host hooks | [Hosts and enforcement](base/hosts.md#enforcement) |
| **Amendment** | Captures, proposes, reviews, applies, rejects and supersedes changes | [Amendments](base/amendments.md), [Applying amendments](base/applying.md) |
| **Audit** | Measures the health of the context against fixed limits | [Audit](base/audit.md) |
| **Distribution** | Keeps every node's copy identical (an extension) | [Distribution](extensions/distribution.md) |

## Flows

### A routed task

A session starts with the root rules and the repository instruction file. Most tasks
need nothing more. When a task touches what the context describes, the agent reads the
index, opens the files its routing row names and does the work. If the work changed
something the context describes, the agent proposes an amendment before it finishes.

```mermaid
sequenceDiagram
    autonumber
    actor Eng as Engineer
    participant Host
    participant Agent
    participant AI as Agent interface
    actor Steward
    Host->>Agent: root rules and AGENTS.md
    Eng->>Agent: "Roll back last night's release"
    Agent->>AI: read the index (or route the task)
    AI-->>Agent: row: ops/deployment.md
    Agent->>AI: read_file("ops/deployment.md")
    AI-->>Agent: the rollback procedure
    Agent->>Eng: rolls back, following the procedure
    Note over Agent: The procedure is out of date
    Agent->>AI: propose_amendment(ops/deployment.md, summary)
    AI-->>Agent: proposal 20261205-1410, status proposed
    Steward->>Steward: reviews the patch and summary
    Steward->>Steward: applies it through the steward interface
```

The agent never loaded the hosting, monitoring or secrets files, and it never wrote to
the context. What it learned reaches every future session on every host once the
steward applies it.

### An amendment

```mermaid
sequenceDiagram
    autonumber
    participant P as Proposer
    participant I as Implementation
    participant S as State
    actor St as Steward
    participant C as Context
    P->>I: changed files and a summary
    I->>C: read the current content (the bases)
    I->>I: validate the result, compute flags
    I->>S: publish proposal: patch, record, bases
    St->>I: review
    I-->>St: summary, flags and patch
    St->>I: apply
    I->>C: compare every base with the current content
    I->>I: validate the patched result
    I->>S: back up, journal
    I->>C: commit each file atomically
    I->>S: record "applied" and the decision time
```

Every step before the commit can refuse, and a refusal leaves the context unchanged.
Every step after the commit is recorded, so an interruption is either rolled back or
reported for recovery. [Applying amendments](base/applying.md) gives the requirements.

### The governance boundary

```mermaid
flowchart LR
    subgraph Agent["Agent interface"]
        R1["read, list resources"]
        R2["search, route"]
        R3["check, audit, list proposals"]
        W1["propose"]
    end
    subgraph Steward["Steward interface"]
        D1["apply"]
        D2["reject"]
        D3["sweep, recover"]
    end
    CTX[("Context")]
    ST[("State")]
    R1 & R2 & R3 -- read --> CTX
    R3 -- read --> ST
    W1 -- "writes a proposal" --> ST
    D1 -- "writes, after every check" --> CTX
    D1 & D2 & D3 -- "record decisions" --> ST
```

An agent interface **MUST NOT** offer apply, reject or sweep. Approval is a steward
action taken outside the agent interface. The boundary is specified in
[Applying amendments](base/applying.md#the-governance-boundary) and its limits are set out in
[Security Considerations](security.md#the-agent-interface).

## Design principles

1. **Ownership.** Context lives in plain files the organisation controls, readable by
   any model and loadable by any host.
2. **One source.** Every fact has exactly one home, and every host reads the same text.
3. **Least context.** A task loads what it needs and nothing else.
4. **Enforce what matters.** Rules that protect production, publishing and data are
   implemented as hooks that refuse a breach before it happens.
5. **Reviewed change.** Context changes only through proposals a steward applies.
6. **Deliberate pruning.** Removing what is stale is as much a part of amendment as
   adding what is new.
