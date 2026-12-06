# Conformance

Conformance lets an organisation state how much of CRGP its context meets, and lets an
implementation state which parts of the protocol it implements. A context conforms at
one of three levels, Routed, Shared and Governed, each including the ones below it. This
page defines the levels, the requirements on implementations, a checklist for each
level, and how a claim is made.

## Context conformance levels

```mermaid
flowchart BT
    L1["<b>Level 1: Routed</b><br/>a valid context, root rules,<br/>facts and conduct apart,<br/>an index hosts follow"]
    L2["<b>Level 2: Shared</b><br/>one AGENTS.md per repository, pure aliases,<br/>integrations at user level,<br/>nothing left in private memory,<br/>at least one enforced rule"]
    L3["<b>Level 3: Governed</b><br/>the amendment procedure behind the boundary,<br/>computed measures, pruning,<br/>distribution where needed,<br/>an audit recorded in the last quarter"]
    L1 --> L2 --> L3
```

### Level 1: Routed

The context is split and routed. A context conforms at Level 1 when:

* it is **valid**: a [check](validation.md) reports no check error;
* every host in use has a root rules file that holds only rules and pointers, and the
  root rules files of different hosts state the same rules
  ([Hosts and enforcement](hosts.md#root-rules-files));
* the root rules tell hosts to read the index before work that touches what the context
  describes, and to open only the files its routing table names
  ([Routing](routing.md#host-behaviour));
* facts and conduct are kept in separate files: facts in topic files reached through the
  index, conduct in the orchestration file or, for a context without one, in the root
  rules;
* dated records that are no longer standing facts are kept in the archive.

### Level 2: Shared

Every host reads the same instructions. A context conforms at Level 2 when it conforms
at Level 1 and:

* every repository the context serves has one `AGENTS.md`, and every alias file contains
  only its import ([Hosts and enforcement](hosts.md#alias-files));
* every project fact is readable by every host: it lives in `AGENTS.md` or in the context;
* every integration's instructions are held at user level, with at most a short managed
  section in each repository instruction file
  ([Integrations](../extensions/integrations.md#placement));
* no durable rule, decision or fact is left only in a host's private memory
  ([Hosts and enforcement](hosts.md#private-agent-memory));
* at least one rule is enforced by a hook, installed on every node where agents run
  ([Hosts and enforcement](hosts.md#enforcement)).

### Level 3: Governed

Every change is reviewed and the context is kept healthy. A context conforms at Level 3
when it conforms at Level 2 and:

* every change to the context, other than a steward's direct edit, is made through the
  amendment procedure, by an implementation that meets
  [Amendments](amendments.md) and [Applying amendments](applying.md);
* no agent interface through which agents reach the context offers apply, reject, sweep
  or recovery ([Applying amendments](applying.md#the-governance-boundary));
* stalled proposals are swept and superseded as [the stall rule](amendments.md#the-stall-rule)
  requires;
* proposers prune as well as add, and name every removal
  ([Amendments](amendments.md#pruning));
* the [computed measures](audit.md#computed-measures) are computed by an implementation;
* an audit, with every computed measure and every steward check, has been recorded within
  the last quarter ([Audit](audit.md#recording-an-audit));
* where the context is held on more than one node, it implements the
  [Distribution](../extensions/distribution.md) extension across every node.

## Checklist

The **Verified by** column says who confirms each requirement: **Check** for a
[check](validation.md), **Computed** for an implementation's audit, **Steward** for a
steward by hand, and **Implementation** for the documented behaviour of the
implementations in use.

| Requirement | Level | Verified by |
|---|---|---|
| The context has no check errors | Routed | Check |
| Every file in a scope folder follows its naming rule | Routed | Check |
| Every topic, project, readme and archive file has valid frontmatter | Routed | Check |
| Every topic file has a routing row; every project file is listed; every archive record is linked | Routed | Check |
| Every relative link resolves | Routed | Check |
| No symbolic links, hard-linked files or conflict copies in the context | Routed | Check |
| Every host has a root rules file holding only rules and pointers | Routed | Steward |
| Root rules files of different hosts state the same rules | Routed | Steward |
| Root rules tell hosts to follow the index | Routed | Steward |
| Facts and conduct are in separate files | Routed | Steward |
| One `AGENTS.md` per repository | Shared | Steward |
| Alias files contain only their import (alias purity) | Shared | Steward |
| Every project fact is readable by every host (host parity) | Shared | Steward |
| Repository instruction files are about their projects (project substance) | Shared | Steward |
| Integration instructions are at user level | Shared | Steward |
| No durable entry is left only in private memory (shared memory) | Shared | Steward |
| At least one enforced rule, with hooks on every node | Shared | Steward |
| Changes go through proposals a steward applies | Governed | Implementation |
| No agent interface offers apply, reject, sweep or recovery | Governed | Implementation |
| Apply refuses changed bases and results with check errors, backs up first, and is recoverable | Governed | Implementation |
| Index size, index load, task load, routes over budget, freshness, file count, waiting proposals, stalled proposals and check errors are computed | Governed | Computed |
| Stalled proposals that no longer apply are superseded | Governed | Implementation |
| Proposers prune and name every removal | Governed | Steward |
| An audit recorded within the last quarter | Governed | Steward |
| Distribution across every node, where there is more than one | Governed | Steward |
| Every host on every node loads the same shared skills (skill parity) | With Shared Skills | Steward |

The index line limit, the load budget and freshness are health measures. Exceeding them
produces warnings and audit findings, and does not by itself break conformance at any
level.

## Implementation conformance

An implementation conforms to this specification for each role it performs:

| Role | Must meet |
|---|---|
| **Validator** | [The context](context.md), [Files](files.md), [Routing](routing.md) and [Validation](validation.md) |
| **Measurer** | Everything a validator meets, and the [computed measures](audit.md#computed-measures) |
| **Proposal publisher** | [The context](context.md), [Amendments](amendments.md), and the check of the result |
| **Steward tooling** | Everything a validator and a proposal publisher meet, and [Applying amendments](applying.md) |
| **Agent interface** | [The governance boundary](applying.md#the-governance-boundary), [path containment](context.md#path-containment), and the [MCP binding](../bindings/mcp.md) when it speaks MCP |

* An implementation **MUST** meet every **MUST** of each role it claims, and **SHOULD**
  meet every **SHOULD**.
* An implementation **MUST** document every implementation-defined choice it makes, its
  resource limits, and the specification version it implements.
* An implementation **MAY** implement extensions, and **MUST** meet every requirement of
  each extension it claims.

**Non-normative.** `crgp` performs every role: its command line is a validator, measurer,
proposal publisher and steward tooling, and `crgp serve` is an agent interface over MCP.

## Claiming conformance

* A conformance claim **MUST** name the level and the specification version.
* A claim **SHOULD** be made in the index's protocol statement, where every agent reads
  it, and **SHOULD** name the extensions the context implements.
* Conformance is self-assessed against the criteria on this page.

> This context conforms to CRGP 2026-12-05 at Level 3 (Governed).

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 3 (Governed) and implements
the Distribution and Shared Skills extensions.
```
