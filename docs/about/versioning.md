# Versioning

CRGP is versioned by date. A context states the version it follows and the
conformance level it meets, and opts in to extensions by name. This page
explains all three.

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 2 (Shared) and
implements no extensions yet.
```

## Specification versions

Each version of the specification is named by the date it was published, in
the form `YYYY-MM-DD`. The current version is **2026-12-05**.

| Item | Where it lives |
|---|---|
| The specification | [`specification/2026-12-05/`](../../specification/2026-12-05/index.md) in the repository |
| The proposal record schema | [`schema/2026-12-05/proposal.schema.json`](../../schema/2026-12-05/proposal.schema.json) |
| The frontmatter schema | [`schema/2026-12-05/frontmatter.schema.json`](../../schema/2026-12-05/frontmatter.schema.json) |
| The version `crgp` implements | Printed by `crgp audit` |

```console
$ crgp audit
CRGP audit of context on 2026-12-05 (specification 2026-12-05)
```

A new version gets a new dated folder. Earlier versions stay published, so a
context that names a version can always be read against exactly the rules it
claims.

## Conformance levels

A context conforms at one of three levels. Each level includes the ones below
it.

```mermaid
flowchart BT
    L1["<b>Level 1: Routed</b><br/>root rules, routing index,<br/>facts and conduct apart,<br/>topic frontmatter, archive"]
    L2["<b>Level 2: Shared</b><br/>one AGENTS.md per project,<br/>pure alias files, integrations at user level,<br/>nothing left in private memory,<br/>at least one enforced rule"]
    L3["<b>Level 3: Governed</b><br/>full amendment procedure,<br/>stall rule, pruning,<br/>distribution where needed,<br/>an audit in the last quarter"]
    L1 --> L2 --> L3
```

### Level 1: Routed

The context is split and routed.

* Root rules files for every host in use, holding rules and pointers.
* Facts (topic files) and conduct (the orchestration file) in separate files.
* A routing index that the root rules tell hosts to follow.
* Topic files with frontmatter and verification dates, and an archive for
  dated records.

`crgp check` passing is strong evidence for this level: it confirms the index
has a routing table, every topic is routed, every file has valid frontmatter
and every archive record is linked. The root rules files live outside the
context, so confirm them by hand.

### Level 2: Shared

Every host reads the same instructions.

* One `AGENTS.md` per project, with alias files that only import it. See
  [Hosts](hosts.md).
* Integration instructions held at user level, with at most a short pointer in
  project files (the Integrations extension describes the format).
* No durable rule, decision or fact left only in a host's private memory.
* At least one rule enforced by a hook. See
  [Enforcement](amendments.md#enforcement).

### Level 3: Governed

Every change is reviewed and the context is kept healthy.

* The full amendment procedure: proposals, steward decisions, recorded states
  and the stall rule. `crgp propose` and `crgp review` implement it. See
  [Amendments](amendments.md).
* Proposers prune as well as add, naming every removal.
* Distribution across every machine, where there is more than one. See
  [Multiple machines](../guides/multiple-machines.md).
* A recorded audit within the last quarter. See
  [Recording an audit](audit.md#recording-an-audit).

### Claiming conformance

Conformance is self-assessed. A claim names the level and the specification
version:

> This context conforms to CRGP 2026-12-05 at Level 3 (Governed).

Put the claim in the index's orientation, where every agent reads it.

## Extensions

Extensions add optional procedures for larger estates. A context declares the
extensions it implements in its index.

| Extension | What it adds | Guide |
|---|---|---|
| **Distribution** | Keeping a context identical across several machines, with conflict detection | [Multiple machines](../guides/multiple-machines.md) |
| **Shared Skills** | Giving every host the same packaged skills from a single source | [Shared skills](../guides/shared-skills.md) |
| **Integrations** | Letting third-party tools contribute instructions while keeping project files about their projects | [The specification](../../specification/2026-12-05/extensions/integrations.md) |

Extensions are versioned with the specification they belong to. A context that
implements one says so in its protocol line:

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 3 (Governed) and
implements the Distribution and Shared Skills extensions.
```

## Next steps

* [Architecture](architecture.md): the layers and procedures each level builds
  on.
* [Audit](audit.md): the measures behind a recorded audit.
