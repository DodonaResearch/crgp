# Distribution

The Distribution extension keeps a CRGP context identical across several nodes, so that
an agent on any machine works from the same rules, facts, hooks and skills. It
synchronises file by file against the last synchronised version, copies a change made on
one side, and keeps both copies when both sides changed, for a steward to resolve. Each
node keeps its own state. This page specifies what is synchronised, the synchronisation
procedure, conflicts, topology and how proposals are decided across nodes.

## Scope

A context implementing Distribution **MUST** keep these identical on every node:

* the index, the orchestration file and every topic, project, readme and archive file;
* the root rules file of each host;
* every hook;
* every shared skill, when the context implements [Shared Skills](shared-skills.md).

It **MUST NOT** synchronise the state folder, nor any conflict copy as though it were a
context file.

## Synchronisation

Synchronisation compares each file across two nodes and the last synchronised version.

* Synchronisation **MUST** work file by file.
* For each file, it **MUST** compare three versions by content hash: this node's copy,
  the other node's copy, and the version recorded at the last successful synchronisation.
* It **MUST** act as the table below requires.

| Situation | Action |
|---|---|
| Both copies match | Record the hash as synchronised |
| Only one side changed since the last synchronisation | Copy it to the other side, backing up any copy being overwritten |
| The file exists on one side only, and is not recorded as synchronised | Copy it to the other side |
| Both sides changed, differently | Keep both. Write the other side's copy beside each as a conflict copy, and report to the steward |

```mermaid
flowchart TD
    F["For each file"] --> Q1{"Both copies match?"}
    Q1 -- yes --> A1["Record the hash as synchronised"]
    Q1 -- no --> Q2{"Only one side changed since<br/>the last synchronisation,<br/>or exists on one side only?"}
    Q2 -- yes --> A2["Copy it across,<br/>backing up any copy overwritten"]
    Q2 -- no --> A3["Both changed: keep both,<br/>write conflict copies,<br/>report to the steward"]
```

* A file is retired by moving it to the archive, which synchronises like any other change.
  A plain deletion on one side is indistinguishable from a file that exists on one side
  only, and would be copied back.
* Synchronisation **MUST** copy each file atomically, so that a reader never sees a partly
  copied file, and **SHOULD** preserve file metadata as
  [Applying amendments](../base/applying.md#file-metadata) requires of an apply.
* Synchronisation **MUST NOT** follow symbolic links within the context, and **MUST NOT**
  create a file with more than one hard link.

## Conflicts

* When both sides changed a file differently, synchronisation **MUST** write the other
  side's copy beside each node's copy, named `<file>.conflict-<node>-<date>`, where
  `<file>` is the file's name, `<node>` names the node the copy came from and `<date>` is
  the date of the synchronisation in the form `YYYY-MM-DD`.
* Every conflict **MUST** be reported to the steward.
* A steward **MUST** resolve each conflict, by merging the two versions into the file and
  deleting the conflict copy. The merged file is a change like any other and **SHOULD** be
  checked before the next synchronisation.
* Conflict copies **MUST** be excluded from the context, and a validator **SHOULD** report
  each one as a check error until it is resolved
  ([The context](../base/context.md#conflict-copies)).

```text
ops/hosting.md
ops/hosting.md.conflict-buildbox-2026-12-05
```

```text
error    ops/hosting.md.conflict-buildbox-2026-12-05: unresolved distribution conflict copy
```

## Topology

```mermaid
flowchart LR
    P["Primary node<br/>(the steward's machine)"] -- "initiates every synchronisation" --> N1["Build server"]
    P -- "initiates every synchronisation" --> N2["Remote workstation"]
```

* One node **SHOULD** initiate every synchronisation, so that the others need accept no
  inbound connections for this purpose.
* Synchronisation **SHOULD** run over an authenticated, encrypted channel.
* Synchronisation **SHOULD** run after every applied proposal and on a schedule, so that an
  applied change reaches every node before the next session starts there.
* Every node **MUST** have a stable name, used in the names of conflict copies.
* Synchronisation **MUST NOT** run while an apply or a recovery is running on either node
  ([Applying amendments](../base/applying.md#concurrent-writers)).

## State

* Each node **MUST** keep its own state, on a local filesystem. State **MUST NOT** be
  synchronised, shared over a network filesystem, or kept in a synchronised folder.
* A state folder inside the context **MUST** be excluded from synchronisation. Placing it
  outside the context on every node is **RECOMMENDED**.
* A proposal lives on the node where it was published, and **MUST** be decided on the node
  that holds it. The applied change then reaches the other nodes by synchronisation.
* Because each proposal is bound to its bases, a proposal waiting on one node while the
  same file changes through another no longer applies as reviewed, and is refused on apply
  and superseded by the next sweep once stalled.

**Non-normative.** Two patterns work well. In the first, the steward decides each node's
proposals on that node, for example over a remote shell, and the next synchronisation
carries the change everywhere. In the second, agents on other nodes report needed changes,
and an agent or person on the primary node proposes them, keeping every decision in one
place at the cost of a hand-over.

```toml
state = "~/.local/state/crgp/tablewise"
```

## Capture across nodes

Where capture is implemented, capture notes are owned by the node that wrote them and
**MAY** be copied one way to the node where proposals are drafted. They are never merged
into the context directly.
