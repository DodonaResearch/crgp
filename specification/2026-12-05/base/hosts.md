# Hosts and enforcement

Every agent host reads instructions from its own file names, at user level and in each
repository. CRGP makes them all read the same text: one set of root rules per host
stating the same rules, one repository instruction file per repository, and alias files
for hosts that expect another name. It also sorts every rule into those a model is asked
to follow and those a hook enforces. These files live outside the context folder, so a
steward checks them by hand; this page states the requirements a steward checks.

## Scope of these requirements

The requirements on this page are conformance requirements for the
[Shared and Governed levels](conformance.md), except that root rules files are required
from the Routed level. They concern files an implementation reading the context cannot
see.

* A steward **MUST** confirm them by hand during each audit, as the
  [steward checks](audit.md#steward-checks) list.
* A tool **MAY** check them, and its findings are advisory.

## Root rules files

A root rules file is the file a host loads at user level in every session, whatever
repository it works in.

* Every host in use **MUST** have a root rules file that it loads at user level in every
  session.
* A root rules file **MUST** hold only rules, and pointers to the index and the
  orchestration file. Facts belong in topic files, reached through the index.
* A root rules file **SHOULD** fit on one screen, about 60 lines.
* Where several hosts are in use, their root rules files **MUST** state the same rules,
  in whatever wording suits each host. A change to one **MUST** be made to all.
* A root rules file **SHOULD** state the routing behaviour of
  [Routing](routing.md#host-behaviour) in one sentence, and **SHOULD** tell the agent to
  propose an amendment when its work changes something the context describes.

```markdown
# Rules for every session

## Hard rules

* Never commit a secret value. Record where a secret is kept, never the value.
* Ask before anything destructive or hard to reverse: deleting data, writing to a
  production database, changing DNS or access controls.
* Deployment is always an explicit action by an engineer or the release pipeline.

## Context

* Read the routing index at ~/contexts/tablewise/OPERATIONS.md before work that touches
  infrastructure, deployment or shared services, then open only the files its routing
  table names for your task.
* How agents work here: ~/contexts/tablewise/ORCHESTRATE.md.
* When you change something the context describes, propose an amendment in the same
  session.
```

## Repository instruction files

Each repository, or recurring job with its own folder, has one instruction file holding
everything specific to it.

* The repository instruction file **MUST** be named `AGENTS.md` and sit at the root of
  the repository.
* Every fact specific to a repository **MUST** live in its `AGENTS.md` or in the context,
  so that every host reads it. A fact kept only in one host's file is a fact other hosts
  never see.
* A repository instruction file **SHOULD** hold only what is specific to its repository:
  what the project is, how to build, test and run it, its conventions, and what to avoid.
  Rules that apply everywhere belong in the root rules files; facts about shared
  infrastructure belong in the context, with a one-line pointer from the repository
  instruction file.
* A repository instruction file **SHOULD** hold more about its project than about the
  tools installed in it. Sections contributed by integrations **SHOULD** be short
  pointers ([Integrations](../extensions/integrations.md)).
* In a repository with nested projects, a nested project **MAY** have its own
  `AGENTS.md` where it differs, with its own alias files.

The documentation calls the repository instruction file the repository's project file.
It is distinct from a project file in the context, which holds cross-cutting context
about the project and is reached through the index.

```markdown
# AGENTS.md

Instructions for agents working in the `booking-api` repository.

## What this project is

The service behind every Tablewise booking. Background: `ops/projects/booking-api.md` in
the context.

## Build, test and run

* `make test` runs the unit and integration tests against a local database.

## Deployment

Read `ops/deployment.md` in the context. Do not deploy from a session.
```

## Alias files

A host that reads a file name other than `AGENTS.md` is given an alias file.

* A host that reads a different file name **MUST** be given an alias file, beside
  `AGENTS.md`, whose entire content imports `AGENTS.md` in the host's import syntax.
* An alias file **MUST NOT** contain anything else. Text written into an alias file is
  read by one host only.
* A host that supports neither `AGENTS.md` nor imports **MUST** be configured to read
  `AGENTS.md` by name.

```markdown
@AGENTS.md
```

```mermaid
flowchart LR
    subgraph User["User level, every session"]
        RA["Host A root rules"]
        RB["Host B root rules"]
    end
    subgraph Repo["Repository"]
        AG["AGENTS.md"]
        AL["Alias file<br/>@AGENTS.md"]
    end
    HA["Host A<br/>reads its own file name"] --> RA
    HA --> AL
    AL --> AG
    HB["Host B<br/>reads AGENTS.md"] --> RB
    HB --> AG
    RA & RB -. "same rules,<br/>pointer to the index" .-> IDX["OPERATIONS.md"]
```

## Private agent memory

Many hosts keep notes that only that host can read.

* A durable rule, decision or fact **MUST NOT** be left only in a host's private memory.
  A durable entry **MUST** be proposed for the shared context, and the memory entry
  **SHOULD** then point to its shared copy.
* This applies to Shared and Governed contexts.

## Enforcement

Every rule in a CRGP context belongs to one of two classes:

| Class | How it is upheld |
|---|---|
| **Requested** | Written in prose. The agent is asked to follow it. |
| **Enforced** | Implemented as a hook that runs before the relevant action and refuses or pauses it when the rule would be broken. |

* A rule **SHOULD** be enforced when a breach would be costly or hard to reverse, such as
  a production write, a publication or a deletion, or when a machine can detect a breach
  reliably, such as a forbidden character, a file type or a commit trailer.
* An enforced rule **MUST** also be stated in prose, so that an agent knows why an action
  was refused.
* A hook that pauses for confirmation **MUST** name the rule it applies.
* Every hook **MUST** be installed on every node where agents run.
* The configuration that loads hooks **SHOULD** be protected from agent edits.
* A Shared or Governed context **MUST** have at least one enforced rule.

Running the [check](validation.md) as a hook, for example before every commit to a
repository that holds a context, enforces the context's own rules on every change,
including direct edits.

```mermaid
sequenceDiagram
    participant Agent
    participant Host
    participant Hook
    participant System as Production system
    Agent->>Host: tool call: write to the production database
    Host->>Hook: before the call
    Hook-->>Host: refuse: "Ask before writing to a production database"
    Host-->>Agent: refused, with the rule's text
    Agent->>Agent: asks the engineer instead
    Note over System: never reached
```
