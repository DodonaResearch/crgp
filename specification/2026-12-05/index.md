# Specification

The Context Routing Governance Protocol (CRGP) is an open protocol for managing the
context that AI agents work from. Whether you run one coding agent on a single
repository or several agents from different labs across an estate of machines and
services, CRGP provides a standard way to route each agent to the context its task
needs, and to govern how that context is enforced, changed and kept in step.

This specification defines the authoritative protocol requirements, based on the
JSON Schema in
[proposal.schema.json](../../schema/2026-12-05/proposal.schema.json) and the file
conventions set out in the pages below.

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD", "SHOULD
NOT", "RECOMMENDED", "NOT RECOMMENDED", "MAY", and "OPTIONAL" in this document are to be
interpreted as described in [BCP 14](https://datatracker.ietf.org/doc/html/bcp14)
\[[RFC2119](https://datatracker.ietf.org/doc/html/rfc2119)]
\[[RFC8174](https://datatracker.ietf.org/doc/html/rfc8174)] when, and only when, they
appear in all capitals, as shown here.

## Overview

CRGP provides a standard way for organisations to:

* Give every agent the same rules, facts and conventions, whichever model or harness it runs on
* Route each task to the smallest set of context that serves it
* Enforce the rules that must hold, and change the rest only with approval

The protocol uses plain Markdown files on a filesystem, unified diff patches and JSON
records to coordinate:

* **Hosts**: agent harnesses that load context and run agents
* **Stewards**: the people who approve changes to the context
* **Integrations**: tools that contribute instructions of their own
* **Nodes**: machines that hold a copy of the context

CRGP takes some inspiration from code review, where changes to a codebase are
proposed as patches and merged only after a person has read them. In a similar way,
CRGP treats an organisation's context as a codebase of its own: one body of text that
every agent works from, changed only through reviewed proposals.

## Key Details

### Base Protocol

* Plain text files, owned by the organisation and readable by any model
* Five layers: root rules, routing index, topic files, archive and project files
* One instruction file per project, imported by every host

### Features

The context offers the following to hosts:

* **Rules**: Absolute instructions that hold in every session
* **Index**: A routing table from each kind of task to the files it needs
* **Topics**: Facts about how the estate is built, and conduct for how agents work
* **Projects**: Instructions for one repository or recurring job

Governance offers the following to stewards:

* **Enforcement**: Rules implemented as hooks that refuse a breach before it happens
* **Amendment**: Changes captured from agent activity, proposed as patches and approved by a steward
* **Audit**: A fixed set of measures that show whether the context is healthy

### Additional Utilities

* Load budgets
* Verification dates
* Archiving
* Redaction
* Backups
* Proposal states
* Conformance levels

### Extensions

Beyond the core protocol, CRGP defines optional extensions for larger estates.
Extensions are opt-in, and a context declares the ones it implements in its index.
Notable extensions include:

* **[Distribution](extensions/distribution.md)**: Keeping the context identical across several nodes, with conflict detection
* **[Integrations](extensions/integrations.md)**: Letting third-party tools contribute instructions without bloating project files
* **[Shared Skills](extensions/skills.md)**: Giving every host the same packaged instructions from a single source

## Security and Trust & Safety

CRGP shapes what agents are told and what they are allowed to do. Context is read by
every agent, often synchronised between machines, and partly drafted by models from
agent transcripts. These paths carry important security and trust considerations
that all implementors must carefully address.

### Key Principles

1. **Steward Consent and Control**
   * Every change to the context must be approved by a steward
   * Stewards must be able to see exactly what a change does before approving it
   * Implementors should make approving, rejecting and editing a proposal a single step

2. **Secret Hygiene**
   * Context must never contain secret values; it may record where a secret is kept
   * Capture must redact anything resembling a secret before it is written
   * Backups and conflict copies must be held to the same standard

3. **Untrusted Input**
   * Agent transcripts can contain text from web pages, files and other untrusted sources, and must be treated as untrusted
   * Instructions contributed by integrations should be reviewed like any other change
   * Proposals must never be applied automatically

4. **Enforcement**
   * Rules that protect production, publishing or data should be enforced by hooks
   * Hooks must be installed on every node where agents run
   * The configuration that loads hooks should be protected from agent edits

### Implementation Guidelines

While CRGP itself cannot make a model follow a requested rule, implementors
**SHOULD**:

1. Promote every rule whose breach would be costly or machine-detectable to a hook
2. Keep the routing index small enough to load in every relevant session
3. Run the audit at least quarterly and after any large change to the estate
4. Record the steward's decision on every proposal
5. Prune the context as deliberately as they add to it

## Learn More

Explore the detailed specification for each protocol component:

* [Architecture](architecture.md)
* [Base Protocol](base.md)
* [Routing](routing.md)
* [Governance](governance.md)
* [Audit and Conformance](audit.md)
* [Extensions](extensions/distribution.md)
