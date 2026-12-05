# Extensions overview

Extensions add optional procedures to the base protocol for larger estates and richer
toolchains. A context opts in to an extension by name and then meets every requirement
of that extension. This page defines how extensions are named, declared, versioned and
combined, and lists the extensions of this version.

## Extensions in this version

| Extension | What it adds | Who implements it |
|---|---|---|
| [Distribution](distribution.md) | Keeping a context identical across several nodes, with conflict copies when two copies diverge | A synchronisation tool, outside the core implementation |
| [Integrations](integrations.md) | A managed section format that lets third-party tools contribute instructions, and find, update and remove them | Each integration |
| [Shared Skills](shared-skills.md) | One source for every host's skills, linked into each host | The organisation, through host configuration |

## Requirements

* Extensions are **OPTIONAL**. A context conforms at any level without implementing any
  extension, except that a Governed context held on more than one node **MUST** implement
  Distribution ([Conformance](../base/conformance.md#level-3-governed)).
* A context that implements an extension **MUST** meet every **MUST** of that extension,
  and **SHOULD** meet every **SHOULD**.
* A context **SHOULD** declare the extensions it implements in its index's protocol
  statement ([Versioning](../base/versioning.md#declaring-a-version-in-a-context)), and
  **MUST NOT** declare one it does not implement.
* An extension **MUST NOT** relax a requirement of the base protocol. It **MAY** add
  requirements, and **MAY** define files and procedures outside the context folder.
* Extensions are versioned with the specification they belong to. An extension's
  requirements are those published in the same dated folder as the base protocol the
  context declares.

```markdown
**Protocol.** This context follows CRGP 2026-12-05 at Level 3 (Governed) and implements
the Distribution and Shared Skills extensions.
```

## How extensions relate to the base protocol

```mermaid
flowchart TB
    BASE["Base protocol<br/>context, files, routing, validation,<br/>amendments, applying, audit, hosts"]
    D["Distribution<br/>nodes, synchronisation, conflict copies"]
    I["Integrations<br/>managed sections, user-level instructions"]
    S["Shared Skills<br/>one source, linked into every host"]
    BASE --> D
    BASE --> I
    BASE --> S
    D -. "conflict copies are excluded<br/>and reported by validation" .-> BASE
    I -. "project substance is<br/>a steward check" .-> BASE
    S -. "skill parity is<br/>a steward check" .-> BASE
```
