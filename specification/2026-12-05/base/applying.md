# Applying amendments

A proposal changes the context only when a steward applies it, and an apply happens only
when the proposal still applies exactly as reviewed and its result is valid. This page
specifies the governance boundary that keeps decisions out of agents' reach, the
requirements on apply and reject, how file metadata is preserved, how an interrupted
decision is recovered, how concurrent writers are detected, and the requirements on the
state an implementation keeps.

## The governance boundary

Approval is a steward action, taken outside every agent interface.

* An agent interface **MUST NOT** offer apply, reject or sweep, and **MUST NOT** offer
  recovery.
* An agent interface **MUST NOT** offer any operation that writes, renames or deletes a
  context file.
* An agent interface **MAY** offer operations that read the context, read the state, and
  publish proposals. Publishing a proposal writes only to the state.
* Decisions **MUST** be taken through a steward interface that is separate from every
  agent interface. The steward interface **SHOULD** be one a person operates directly,
  such as a command line.
* An implementation **MUST NOT** apply a proposal automatically, whatever its flags,
  size or source.
* Hosts **SHOULD** keep agents' general tools, such as a shell or a file-writing tool,
  away from the context and the state folder. This specification cannot enforce that;
  [Security Considerations](../security.md#the-agent-interface) sets out the
  consequences.

```mermaid
flowchart LR
    subgraph AgentSide["Agent interface"]
        A1["read context"]
        A2["read state"]
        A3["publish proposal"]
    end
    subgraph StewardSide["Steward interface"]
        S1["apply"]
        S2["reject"]
        S3["sweep"]
        S4["recover"]
    end
    C[("Context")]
    ST[("State")]
    A1 --> C
    A2 --> ST
    A3 -- "proposal only" --> ST
    S1 -- "after every check" --> C
    S1 & S2 & S3 & S4 --> ST
    S4 -- "restore from verified backups" --> C
```

## Serialisation

* An implementation **MUST** serialise decisions on a context: no two applies, rejects,
  sweeps or recoveries on the same state may run at once.
* An implementation **MUST** serialise the publication of a proposal with decisions to
  the extent needed to keep the cap on waiting proposals and the uniqueness of ids.

**Non-normative.** `crgp` takes an exclusive `flock` on a lock file in the state folder
for every decision and every publication.

## Apply

To apply a proposal, an implementation **MUST**, in an order that preserves these
guarantees:

1. **Refuse an unfinished decision.** Refuse while an earlier interrupted decision on the
   same state awaits recovery, unless it can be completed or cleaned up safely by itself
   ([Recovery](#recovery)).
2. **Verify the binding.** Refuse if the state does not belong to the context being
   opened ([State](#state)).
3. **Verify the status.** Refuse unless the proposal's status is `proposed`.
4. **Verify the bases.** Refuse unless the proposal applies as reviewed: every file it
   touches still has its recorded digest, and every file it creates still does not
   exist ([Amendments](amendments.md#bases)).
5. **Verify the result.** Apply the patch to a trial copy of the affected files and run
   the [check](validation.md) on the context as it would then be. Refuse if the result
   has any check error, or would exceed the implementation's resource limits.
6. **Verify the metadata.** Refuse if any file to be replaced or restored carries
   metadata the implementation cannot preserve ([File metadata](#file-metadata)), before
   writing anything.
7. **Back up.** Before writing to the context, write a backup of every file the apply
   will replace or delete, make it durable, and keep it.
8. **Record intent.** Record durably, before the first change to the context, enough to
   complete or reverse the apply after an interruption ([Recovery](#recovery)).
9. **Commit atomically per file.** Replace each file so that, at every moment, the file
   holds either its old content or its new content in full. Create and delete files
   likewise.
10. **Detect concurrent change.** Immediately before each change, verify that the target
    is still the file the proposal was reviewed against, in identity, content and
    metadata, and stop if it is not ([Concurrent writers](#concurrent-writers)).
11. **Roll back on failure.** If any change fails, reverse every change already made, from
    the backups, and report.
12. **Record the decision.** Only after every change has been committed, set the status
    to `applied` and record `decided`.

A refusal at any of steps 1 to 6 **MUST** leave the context, and every backup and record,
unchanged. Every refusal **MUST** say why.

```mermaid
flowchart TD
    A["Apply proposal ID"] --> L["Take the decision lock"]
    L --> J{"Unfinished decision<br/>awaiting recovery?"}
    J -- yes --> X1["Refuse: recover first"]
    J -- no --> ID{"State bound to<br/>this context?"}
    ID -- no --> X0["Refuse: state belongs<br/>to another context"]
    ID -- yes --> S{"Status is proposed?"}
    S -- no --> X2["Refuse: already decided"]
    S -- yes --> B{"Every base unchanged?"}
    B -- no --> X3["Refuse: no longer applies as reviewed"]
    B -- yes --> T{"Trial result passes the check<br/>and the limits?"}
    T -- no --> X4["Refuse: the result fails the check"]
    T -- yes --> M{"Metadata preservable?"}
    M -- no --> X5["Refuse: unsupported metadata"]
    M -- yes --> K["Back up every file to be replaced or deleted"]
    K --> G["Stage new content beside each target"]
    G --> W["Record intent durably"]
    W --> C["Commit each file,<br/>re-verifying each target first"]
    C -- "a change fails" --> RB["Roll back from the backups"]
    C -- ok --> R["Record applied and decided"]
```

## Reject

* Rejecting a proposal **MUST** set its status to `rejected` and record `decided`.
* Rejecting a proposal **MUST NOT** change the context.
* A reject **MUST** be serialised with other decisions, and **SHOULD** be recorded so that
  an interruption leaves the proposal either `proposed` or `rejected`, never a record that
  cannot be read.

## Sweep

A sweep supersedes stalled proposals that no longer apply as reviewed. Its requirements
are in [Amendments](amendments.md#the-stall-rule). A sweep **MUST** be serialised with
other decisions.

## File metadata

A context is plain Markdown, and the files in it carry access policy in their metadata.
An apply or a restore must not weaken that policy silently.

* When an apply replaces a file, or a recovery restores one, the new file **MUST** have
  the original file's mode, owner and group.
* When the original file carries a mandatory access control label, such as an SELinux
  label, the new file **MUST** carry the same label. If the label cannot be set and
  verified, the implementation **MUST** refuse the apply or restore.
* An implementation **MUST** refuse to replace or restore a file that carries an access
  control list, an extended attribute other than a label it preserves, or a setuid,
  setgid or sticky bit, unless it preserves that metadata exactly.
* An implementation **MUST** refuse to create or replace a file in a folder whose default
  access control list would be inherited by the new file, unless it reproduces the
  inherited result exactly.
* These refusals **MUST** happen before any backup, staging file or recovery record is
  written.
* An implementation **MAY** support further metadata, but **MUST NOT** silently drop
  metadata it does not reproduce.
* While new content is being written and before it takes its final metadata, it **MUST
  NOT** be readable by anyone the original file's permissions would exclude.
* A file that an apply creates **MAY** take the defaults of its folder.
* Backups **SHOULD** be readable by their owner only.

**Non-normative.** `crgp` preserves `security.selinux` and ignores the macOS
`com.apple.provenance` marker; any other extended attribute, any access control list, and
any setuid, setgid or sticky bit causes a refusal in a preflight that runs before any
backup is written. Each staged file stays private to `crgp` while it is written, then
takes the original owner, group, mode and label, each verified by reading it back, before
it is renamed into place.

## Recovery

An apply that is interrupted, by a crash, a power loss or a failure during rollback,
must never leave the context partly changed without a record of it.

An implementation **MUST**:

* **leave no partial apply unreported.** After an interruption, every subsequent decision
  **MUST** either complete or reverse the interrupted one, or refuse until a steward
  runs recovery.
* **verify backups before restore.** Before restoring a file from a backup, verify the
  backup's content against the digest recorded for it, and refuse to use a backup that
  does not match.
* **detect and report concurrent edits.** Before restoring or removing each file, verify
  that the target is in a state the interrupted apply could have left it in. A file in any
  other state **MUST** be left as it is and reported to the steward.
* **never overwrite silently.** Recovery **MUST NOT** replace content it cannot account
  for, and **MUST** keep its record of the interrupted decision until every file has been
  accounted for.
* **finish recorded decisions.** An apply or reject whose changes were all committed, but
  whose record was not yet updated, **MUST** be finished: the record updated and any
  bookkeeping completed.

Recovery is a steward-side action and **MUST NOT** be offered by an agent interface. An
implementation **MAY** complete or clean up an interrupted decision automatically during
another steward-side operation when doing so cannot overwrite unaccounted content: for
example, discarding staged files when nothing in the context had yet changed, or
finishing the record of a decision that had fully committed.

### One conforming approach

**Non-normative.** `crgp` meets these requirements with a journal in the state folder,
written before the first change and advanced through phases:

```mermaid
stateDiagram-v2
    direction LR
    [*] --> prepared: backups written, files staged
    prepared --> committing: journal advanced
    committing --> committed: every change made
    committing --> rolledback: a change failed, rollback succeeded
    committing --> recovery: rollback failed, or the process died
    committed --> archived: record saved, proposal archived
    archived --> [*]: journal removed
    rolledback --> [*]: journal removed
    recovery --> [*]: steward runs recovery
    [*] --> rejected: a rejection, journalled
    rejected --> [*]: record and archive finished
```

| Phase | Meaning | What the next steward command does |
|---|---|---|
| `prepared` | Backups written and new content staged; nothing in the context has changed | Discards the staged files |
| `committing` | Some files may have been changed | Refuses every decision until recovery runs |
| `committed` | Every file changed; the record not yet updated | Finishes recording the apply |
| `archived` | Recorded and archived; only the journal remains | Removes the journal |
| `rejected` | A rejection whose bookkeeping did not finish | Finishes recording the rejection |

For each file, the journal records whether it existed before and after, the SHA-256 of
its content before and after, its mode, owner, group and label, and the name of every
staging file, each recorded before the staging file is created. Recovery restores each
file the apply had replaced or deleted from its verified backup, removes each file the
apply had created, leaves alone any file still at its original content, removes recorded
staging files, and finishes the record of a decision that had already committed. A
journal names the context it was written for, and recovery refuses a journal written for
another context.

```json
{
  "proposal": "20261205-2222",
  "context": "e3106dbfec83d6bdb314802b",
  "root_dev": 2049,
  "root_ino": 1577831,
  "phase": "committing",
  "backup": "20261205-2222-20261205-230000-abc123",
  "changes": [
    {
      "path": "ops/deployment.md",
      "existed_before": true,
      "exists_after": true,
      "base_sha256": "a71e74509e21c9cc334120ff27da982cc59b00a53ad274c091891a1009315707",
      "after_sha256": "81a89b428390d9e5fc7cda616e60b2a7c61a811d379996c620a199fbd0ff75b7",
      "staged": null
    }
  ]
}
```

These guarantees assume a local filesystem on which a rename within a folder is atomic
and synchronising files and folders makes them durable. On storage that does not honour
synchronisation, a power loss can lose recent changes.

## Concurrent writers

Concurrent edits by writers other than the implementation, during an apply or a
recovery, are out of scope: the protocol does not make other writers atomic with an
apply. They **MUST** be detected and stopped.

* Immediately before each change it makes, whether applying, rolling back or recovering,
  an implementation **MUST** verify that the target's folder, the target's identity,
  content and metadata, and the staged replacement, are what it recorded when it planned
  the change.
* On any mismatch, it **MUST** leave the file as it is, keep its record of the decision,
  and report a conflict to the steward.
* It **MUST NOT** replace a file that another writer created after the apply was planned.
* A change made by another writer in the interval between the final verification and the
  rename or removal cannot be detected. Stewards **MUST NOT** edit or synchronise the
  context while an apply or a recovery runs.

## State

An implementation keeps state for each context: proposals, bases, backups, records of
decisions in progress, and decided records.

* State **MUST** belong to exactly one context and **MUST** be bound to it. An
  implementation **MUST** record the identity of the context its state belongs to, and
  **MUST** refuse every decision and every recovery when the context opened does not
  match.
* An implementation **MUST NOT** overwrite a recorded identity it cannot read; it
  **MUST** stop and say how to recover.
* State **MUST** be on a local filesystem. State shared over a network filesystem or a
  synchronised folder is not supported, because locks and atomic renames cannot be relied
  on there.
* State **MUST NOT** be read as part of the context ([The context](context.md#the-state-folder)).
* Folders in the state **SHOULD** be private to their owner.
* Backups **SHOULD** be kept until a steward removes them.
* Applied and rejected proposals **SHOULD** remain readable after the decision, with
  their records, patches and bases.
* Under the [Distribution](../extensions/distribution.md#state) extension, each node keeps
  its own state, and a proposal is decided on the node that holds it.

The layout of the state is implementation-defined. A context moved or restored to a new
location no longer matches its old state; waiting proposals **SHOULD** be decided before a
context is moved, and the moved context given fresh state.

**Non-normative.** The layout of `crgp`'s state folder:

```text
.crgp/
  context.json
  lock
  proposals/
    20261205-2210/
      20261205-2210.json
      20261205-2210.patch
      20261205-2210.md
      20261205-2210.bases.json
  backups/
    20261205-2210-20261205-221041-8e159e/
      ops/
        deployment.md
  journal/
  archive/
    20261205-2210/
      20261205-2210.json
      20261205-2210.patch
      20261205-2210.md
      20261205-2210.bases.json
```

| Path | Contents |
|---|---|
| `context.json` | The context's identity: a random id and the device and inode numbers of the context root, written once with a no-replace rename |
| `lock` | The lock every decision takes |
| `proposals/<id>/` | One folder per proposal, published by staging it under a temporary name and renaming it into place |
| `proposals/<id>/<id>.json` | The proposal record |
| `proposals/<id>/<id>.patch` | The unified diff |
| `proposals/<id>/<id>.md` | A readable summary: the summary text, files, line counts, flags and any check errors in the result |
| `proposals/<id>/<id>.bases.json` | The bases |
| `backups/<id>-<time>-<random>/` | The files an apply replaced or deleted, at their context paths, as they were before |
| `journal/` | The journal of a decision in progress or interrupted |
| `archive/<id>/` | A copy of each applied or rejected proposal's folder |
