# Versioning

CRGP is versioned by date. Each version of the specification is named by the date it
was published, and a context states the version it follows, the conformance level it
meets and the extensions it implements. This page defines the version identifier, how
a context and an implementation declare a version, and how versions relate to one
another.

## Version identifiers

A specification version is identified by a string of the form `YYYY-MM-DD`, the date on
which that version was published. This version is **2026-12-05**.

```abnf
version = 4DIGIT "-" 2DIGIT "-" 2DIGIT
```

* A version identifier **MUST** be a valid calendar date.
* Versions are ordered by date. A later date is a later version.
* A version, once published, is not changed. Corrections that change requirements are
  published as a new version.

Each version is published in its own folder, with its schemas in a matching folder:

| Item | Location |
|---|---|
| The specification | `specification/2026-12-05/` |
| The proposal record schema | `schema/2026-12-05/proposal.schema.json` |
| The frontmatter schema | `schema/2026-12-05/frontmatter.schema.json` |

Each schema's `$id` contains the version, so a record or frontmatter object can always be
validated against exactly the rules of the version it was written for.

## Declaring a version in a context

A context **SHOULD** declare the specification version it follows, its conformance
level and the extensions it implements, in a protocol statement in the orientation of
its index, where every agent reads it:

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 2 (Shared) and implements
no extensions yet.
```

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 3 (Governed) and implements
the Distribution and Shared Skills extensions.
```

* A context that makes a conformance claim **MUST** name the specification version, as
  [Conformance](conformance.md#claiming-conformance) requires.
* A context **MUST NOT** claim an extension it does not implement.
* A context declares exactly one specification version at a time.

## Declaring a version in an implementation

* An implementation **MUST** document the specification version or versions it
  implements.
* An implementation that reports measures, such as an audit, **SHOULD** report the
  specification version it applied.
* An implementation **MAY** support several versions. When it does, it **MUST** apply
  the version a context declares, and **SHOULD** refuse or warn when a context declares a
  version it does not support.

**Non-normative.** `crgp` names the version in its audit header:

```text
CRGP audit of context on 2026-12-05 (specification 2026-12-05)
```

## Versions of the agent interface

The [MCP binding](../bindings/mcp.md) is versioned with this specification. The MCP
protocol revision a server speaks is negotiated separately, through MCP's own
initialisation, and is independent of the CRGP version.

## Extensions

Extensions add optional procedures. They are specified alongside the base protocol and
versioned with the specification they belong to: the Distribution extension of version
2026-12-05 is the one published in `specification/2026-12-05/extensions/`. The
[extensions overview](../extensions/overview.md) defines how a context declares and
implements them.

## Evolution

```mermaid
flowchart LR
    V1["2026-12-05<br/>specification and schemas"] --> V2["a later version<br/>new dated folder"]
    V1 -. "stays published" .-> A1["contexts that declare 2026-12-05"]
    V2 -. "adopted by declaring it" .-> A2["contexts that move on"]
```

* A context moves to a later version by meeting its requirements and changing its
  protocol statement, through an amendment like any other change.
* Earlier versions stay published, so a context that names a version can always be read
  against exactly the rules it claims.
* Each version's [Key changes](../changelog.md) page lists what changed from the version
  before it.
