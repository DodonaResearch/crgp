# Specification

**Version:** 2026-12-05

The Context Routing Governance Protocol (CRGP) is an open protocol for the context
that AI agents work from: the rules, facts and conventions an organisation wants every
agent to follow. CRGP defines how that context is laid out as plain files, how each task
is routed to the few files it needs, how every agent host is given the same
instructions, and how every change to the context is proposed by anyone and applied
only by an accountable person. This specification defines the authoritative
requirements for contexts, for the implementations that read and change them, and for
the agent interface through which models reach them.

This specification is published by Dodona Research under the Creative Commons
Attribution 4.0 International licence (CC BY 4.0). Its two JSON Schemas,
[proposal.schema.json](../../schema/2026-12-05/proposal.schema.json) and
[frontmatter.schema.json](../../schema/2026-12-05/frontmatter.schema.json), are part of
it.

## Overview

CRGP provides a standard way for an organisation to:

* give every agent the same rules, facts and conventions, whichever model or host it
  runs on;
* route each task to the smallest set of context that serves it, and measure what that
  costs;
* change the context only through reviewed proposals, with every change checked, backed
  up, recorded and recoverable;
* measure the health of the context against fixed criteria.

The protocol uses Markdown files on a filesystem, one JSON value per frontmatter line,
unified diff patches and JSON records to coordinate four participants:

* **Stewards**: the people who apply or reject every change to the context.
* **Agents**: the models that read the context, do the work and propose changes.
* **Hosts**: the agent harnesses that load the context and run agents.
* **Implementations**: the software that validates, routes, measures and changes a
  context, and offers it to agents.

```mermaid
flowchart LR
    S["Steward"] -- "steward interface:<br/>apply, reject, sweep, recover" --> I["Implementation"]
    A["Agent"] -- "agent interface:<br/>read, route, check, propose" --> I
    H["Host"] -- "loads root rules,<br/>runs the agent" --> A
    I -- "reads and, on a steward's<br/>decision, writes" --> C[("Context")]
    I -- "records proposals<br/>and decisions" --> ST[("State")]
```

## Key details

### Base protocol

* A context is a folder: a routing index, an orchestration file, topic files, project
  files, a readme for the project files, and an archive of dated records.
* Every file has a kind decided by where it sits, and every kind except the index and
  the orchestration file carries a frontmatter block.
* The routing index holds a routing table whose rows name the files for each kind of
  task. Every topic file is routed; every project file is listed; every archive record
  is linked.
* Task load, the cost of following a routing row, is estimated in tokens and held to a
  budget.
* Amendments are proposals bound to the exact content they were written against. Only
  a steward applies or rejects them, outside the agent interface.
* An audit reports computed measures and lists the checks a steward makes by hand.

### Bindings

* **[MCP](bindings/mcp.md)**: the context as Model Context Protocol resources, seven
  tools and two prompts, with no tool that can apply, reject or sweep a proposal.

### Extensions

* **[Distribution](extensions/distribution.md)**: keeping a context identical across
  several nodes, with conflict detection.
* **[Integrations](extensions/integrations.md)**: letting third-party tools contribute
  instructions through a managed section that they find, update and remove.
* **[Shared Skills](extensions/shared-skills.md)**: giving every host the same skills
  from a single source.

## Security and trust

A CRGP context is instruction text that every agent follows, so whoever can change it
can change what every agent does. Agents read untrusted text in the course of their
work, and the protocol treats anything an agent proposes as untrusted until a steward
has read it. The governance boundary, which keeps approval outside the agent interface,
is the protocol's central security property. Implementors **MUST** read
[Security Considerations](security.md) in full.

### Key principles

1. **Steward consent.** Every change to the context is applied only by a steward, who
   sees exactly what it does first.
2. **No approval from the agent interface.** No interface offered to agents can apply,
   reject or supersede a proposal.
3. **Fail closed.** An apply that cannot be completed exactly as reviewed is refused
   before anything is written, or rolled back, or reported for recovery.
4. **Containment.** Every path is relative to the context root, and nothing below the
   root is reached through a link.
5. **Secret hygiene.** A context records where a secret is kept and never its value.

## Conventions

### Requirements language

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD", "SHOULD
NOT", "RECOMMENDED", "NOT RECOMMENDED", "MAY", and "OPTIONAL" in this document are to be
interpreted as described in [BCP 14](https://datatracker.ietf.org/doc/html/bcp14)
\[[RFC2119](https://datatracker.ietf.org/doc/html/rfc2119)\]
\[[RFC8174](https://datatracker.ietf.org/doc/html/rfc8174)\] when, and only when, they
appear in all capitals, as shown here.

### Normative and non-normative text

Every page is normative unless it says otherwise. Examples, diagrams, notes headed
**Non-normative**, and descriptions of the reference implementation are non-normative.
Where an example and the normative text disagree, the normative text governs.

### Reference implementation

`crgp` is the reference implementation of this specification. Where this specification
describes how `crgp` behaves, it does so to illustrate one conforming choice. Behaviour
marked **implementation-defined** may differ between implementations, and an
implementation **MUST** document its choice.

### Notation

* Paths are written relative to the context root, with `/` as the separator, such as
  `ops/deployment.md`.
* Default names are used throughout: `OPERATIONS.md` for the index, `ORCHESTRATE.md` for
  the orchestration file, and `ops/`, `ops/projects/` and `ops/archive/` for the scope
  folders. All are configurable.
* Regular expressions use ECMAScript syntax
  \[[ECMA-262](https://tc39.es/ecma262/)\] and are matched against Unicode text. A
  pattern anchored with `^` and `$` matches a whole string.
* Grammar is written in ABNF \[[RFC5234](https://datatracker.ietf.org/doc/html/rfc5234)\].
* JSON is as defined in \[[RFC8259](https://datatracker.ietf.org/doc/html/rfc8259)\],
  and JSON Schemas use draft 2020-12.
* Examples use a fictional team, Tablewise, which runs a table-booking service.

## How to read this specification

Start with [Architecture](architecture.md) for the participants, the layers and the
flows. The [base protocol overview](base/overview.md) defines the terms every other page
uses. Implementors of a validator need [The context](base/context.md),
[Files](base/files.md), [Routing](base/routing.md) and [Validation](base/validation.md).
Implementors of steward tooling also need [Amendments](base/amendments.md) and
[Applying amendments](base/applying.md). Implementors of an agent interface need the
[MCP binding](bindings/mcp.md). Everyone needs [Security
Considerations](security.md). Organisations adopting CRGP will find what they must do in
[Hosts and enforcement](base/hosts.md) and [Conformance](base/conformance.md).

## Pages

| Page | What it specifies |
|---|---|
| [Key changes](changelog.md) | The initial version, and what changed from the drafts |
| [Architecture](architecture.md) | Participants, the five layers, the procedures and the flows between them |
| **Base protocol** | |
| [Overview](base/overview.md) | Terminology, the components of the base protocol and its requirements at a glance |
| [Versioning](base/versioning.md) | Dated versions, declaring a version, and extensions |
| [The context](base/context.md) | The context root, configuration, scope, classification, the state folder and path containment |
| [Files](base/files.md) | Naming, kinds, the frontmatter block, the body, links and discoverability |
| [Routing](base/routing.md) | The index, the routing table and its parsing rules, task load and host behaviour |
| [Validation](base/validation.md) | Every check error and warning, and how a check is run |
| [Amendments](base/amendments.md) | The proposal lifecycle, the record, bases, the stall rule and capture |
| [Applying amendments](base/applying.md) | The governance boundary, apply requirements, file metadata, recovery and state |
| [Audit](base/audit.md) | Computed measures and steward checks |
| [Hosts and enforcement](base/hosts.md) | Root rules files, repository instruction files, alias files, private memory and hooks |
| [Conformance](base/conformance.md) | The Routed, Shared and Governed levels, implementation conformance and the checklist |
| **Bindings** | |
| [MCP](bindings/mcp.md) | Resources, tools, prompts, errors and limits over the Model Context Protocol |
| [Security Considerations](security.md) | The threat model and every security requirement in one place |
| **Extensions** | |
| [Extensions overview](extensions/overview.md) | How extensions are declared and versioned |
| [Distribution](extensions/distribution.md) | Identical contexts across nodes, with conflict copies |
| [Integrations](extensions/integrations.md) | Managed sections contributed by third-party tools |
| [Shared Skills](extensions/shared-skills.md) | One source for every host's skills |
| **Schema** | |
| [Schema reference](schema.md) | The proposal record and frontmatter JSON Schemas, with examples |
