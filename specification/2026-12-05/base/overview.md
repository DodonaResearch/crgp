# Base protocol overview

The base protocol is the part of CRGP every context and every implementation shares. It
defines the files of a context and how they are named, classified and validated, how
the routing index sends a task to its files, how amendments are proposed and decided,
and what the audit measures. This page defines the terms the rest of the specification
uses, lists the components of the base protocol, and summarises its requirements.

## Terminology

### The context

* **Context**: The body of instruction text an organisation maintains for its agents, held as files
  beneath one folder, the context root.

* **Context root**: The folder that holds a context. Every path in this specification is relative to it.

* **Context file**: A file the protocol reads as part of the context: the index, the orchestration file,
  or a regular file beneath a scope folder, excluding the state folder. See
  [The context](context.md#scope).

* **Index**: The routing index. A context file, `OPERATIONS.md` by default, that holds a short
  orientation and the routing table.

* **Orchestration file**: A context file, `ORCHESTRATE.md` by default, that holds conduct: how agents work, who
  leads, how work moves between agents and machines, and standing process rules.

* **Root files**: The index and the orchestration file.

* **Scope folders**: The topics folder (`ops/` by default), the projects folder (`ops/projects/`) and the
  archive folder (`ops/archive/`).

* **Kind**: The class of a context file, decided by where it sits: `index`, `orchestration`,
  `topic`, `project`, `readme` or `archive`. See
  [The context](context.md#classification).

* **Topic file**: A context file of kind `topic`, holding facts about one subject.

* **Project file**: A context file of kind `project`, holding the shared context for one project.

* **Readme**: The context file of kind `readme`: the file named `README.md` directly in the projects
  folder, which indexes the project files.

* **Archive record**: A context file of kind `archive`: a dated record kept for reference.

* **Standing file**: A topic file, project file or readme. Standing files state facts expected to remain
  true and are subject to freshness.

* **Frontmatter**: The block at the start of a topic, project, readme or archive file that holds its
  metadata, one key and one JSON value per line. See
  [Files](files.md#frontmatter).

* **Conflict copy**: A file whose name contains `.conflict-`, written when two copies of a context have
  diverged. See [The context](context.md#conflict-copies).

### Routing

* **Routing table**: The routing rows of the index, taken together. See [Routing](routing.md#the-routing-table).

* **Routing row**: A row of a Markdown table in the index that names at least one context file. Its first
  cell describes a kind of task.

* **Token estimate**: The number of characters in a text divided by `chars_per_token`, rounded up.

* **Task load**: The token estimate of the index plus every file one routing row names.

* **Load budget**: The task load a routing row should stay within, `task_load_tokens`.

### Amendment

* **Amendment**: A change to a context made through the amendment procedure.

* **Proposal**: A proposed amendment: a set of file changes, a unified diff patch, a summary, a record
  and the bases it was written against.

* **Proposal record**: The JSON object that describes a proposal, valid against
  [proposal.schema.json](../../../schema/2026-12-05/proposal.schema.json).

* **Base**: For each file a proposal touches, the content digest of that file when the proposal was
  made, or the fact that the file did not exist.

* **Waiting proposal**: A proposal whose status is `proposed`.

* **Stalled proposal**: A waiting proposal that has waited longer than the stall period, `stall_days`.

* **Apply**: The steward action that writes an approved proposal into the context.

* **Reject**: The steward action that declines a proposal.

* **Sweep**: The steward-side action that marks stalled proposals that no longer apply as
  `superseded`.

* **Recover**: The steward-side action that completes or reverses an interrupted decision.

* **State**: Everything an implementation keeps about a context's amendments: proposals, backups,
  journals and decided records. The folder that holds it is the **state folder**.

### Participants and interfaces

* **Steward**: A named person, or a small named group, who applies or rejects proposals and runs the
  audit.

* **Agent**: A model working in a session.

* **Host**: An agent harness that loads instructions and runs an agent.

* **Implementation**: Software that performs some or all of the procedures in this specification.

* **Agent interface**: Any interface an implementation offers to agents, such as an MCP server.

* **Steward interface**: The interface through which stewards take decisions, such as a command line run by a
  person. It is separate from every agent interface.

* **Node**: A machine that holds a copy of the context and on which hosts run.

* **Check**: The validation procedure defined in [Validation](validation.md). It produces **check
  errors**, which make a context non-conforming, and **check warnings**, which are
  health findings.

### Outside the context folder

* **Root rules file**: A file a host loads at user level in every session, holding the rules that apply
  everywhere and pointers to the index and the orchestration file.

* **Repository instruction file**: The file `AGENTS.md` at the root of a repository, holding everything specific to that
  repository. The documentation calls it the repository's project file.

* **Alias file**: A file whose entire content imports the repository instruction file, for hosts that
  read a different file name.

* **Integration**: A third-party tool that contributes instructions of its own. See
  [Integrations](../extensions/integrations.md).

## Components

```mermaid
flowchart TB
    subgraph Files["Context and files"]
        CX["The context<br/>root, scope, kinds, state, containment"]
        FI["Files<br/>naming, frontmatter, links"]
    end
    subgraph Procedures
        RO["Routing<br/>routing table, task load"]
        VA["Validation<br/>check errors and warnings"]
        AM["Amendments<br/>lifecycle, record, bases, stall"]
        AP["Applying<br/>boundary, apply, recovery"]
        AU["Audit<br/>computed measures, steward checks"]
    end
    subgraph Outside["Outside the context folder"]
        HO["Hosts and enforcement<br/>root rules, AGENTS.md, aliases, hooks"]
    end
    CF["Conformance<br/>Routed, Shared, Governed"]
    CX --> FI
    FI --> VA
    RO --> VA
    VA --> AP
    AM --> AP
    VA --> AU
    AM --> AU
    HO --> CF
    AU --> CF
    VA --> CF
```

| Component | Page | Required for |
|---|---|---|
| The context | [The context](context.md) | Every context and implementation |
| Files | [Files](files.md) | Every context and implementation |
| Routing | [Routing](routing.md) | Every context; implementations that validate or measure |
| Validation | [Validation](validation.md) | Every context; implementations that validate or apply |
| Amendments | [Amendments](amendments.md) | Governed contexts; implementations that publish proposals |
| Applying amendments | [Applying amendments](applying.md) | Governed contexts; implementations that decide proposals |
| Audit | [Audit](audit.md) | Governed contexts; implementations that report measures |
| Hosts and enforcement | [Hosts and enforcement](hosts.md) | Shared and Governed contexts |
| Versioning | [Versioning](versioning.md) | Every context and implementation |
| Conformance | [Conformance](conformance.md) | Every conformance claim |

## Requirements at a glance

This summary is non-normative; each line links to the normative text.

| Area | Requirement |
|---|---|
| Paths | Every path is relative to the context root; nothing below the root is reached through a link ([The context](context.md#path-containment)) |
| Naming | Lowercase hyphenated `.md` names, no subfolders under the topics folder, Markdown only in scope folders ([Files](files.md#naming)) |
| Frontmatter | One `key: <JSON value>` per line; `title`, `kind`, `purpose`, `last_verified`, and `routes` for topic and project files ([Files](files.md#frontmatter)) |
| Discoverability | Every topic file has a routing row; every project file is listed in the index; every archive record is linked ([Files](files.md#discoverability)) |
| Routing | The index holds at least one routing row and stays within its line limit ([Routing](routing.md)) |
| Task load | Each routing row stays within the load budget; exceeding it is a warning ([Routing](routing.md#task-load)) |
| Freshness | Standing files are verified within the freshness window; a lapse is a warning ([Files](files.md#last_verified)) |
| Proposals | Every proposal carries a summary and binds to the content of every base file ([Amendments](amendments.md)) |
| Boundary | No agent interface offers apply, reject or sweep ([Applying amendments](applying.md#the-governance-boundary)) |
| Apply | Refused when bases changed or the result fails the check; backed up first; recoverable ([Applying amendments](applying.md#apply)) |
| State | Bound to one context, on a local filesystem ([Applying amendments](applying.md#state)) |

## Data formats

| Data | Format | Defined in |
|---|---|---|
| Context files | UTF-8 Markdown | [Files](files.md) |
| Frontmatter | One `key: <JSON value>` per line, between `---` lines | [Files](files.md#frontmatter), [frontmatter.schema.json](../../../schema/2026-12-05/frontmatter.schema.json) |
| Patches | Unified diff | [Amendments](amendments.md#the-patch) |
| Proposal records | JSON | [Amendments](amendments.md#the-proposal-record), [proposal.schema.json](../../../schema/2026-12-05/proposal.schema.json) |
| Configuration | Implementation-defined | [The context](context.md#configuration) |
| State layout | Implementation-defined | [Applying amendments](applying.md#state) |
