# Amendments

Amendment is how a CRGP context changes. A proposer drafts a change as a proposal: the
changed files, a unified diff, a plain-language summary and a record, bound to the exact
content of every file it touches. A steward reads the proposal and applies or rejects
it. This page specifies the lifecycle of a proposal, what a proposal contains, the
proposal record, bases, flags, the stall rule and capture. What happens when a steward
decides is in [Applying amendments](applying.md).

## Roles

| Role | May | May not |
|---|---|---|
| **Proposer** | Publish proposals, through an agent interface or the steward interface; list proposals | Apply, reject or supersede a proposal |
| **Steward** | Everything a proposer may do; apply and reject proposals; sweep; recover | Apply a proposal whose bases have changed or whose result fails the check |

A proposer is anything that drafts a proposal: an agent in a session, a person, or a
scheduled capture job. Every proposal reaches the steward through the same procedure,
whoever drafted it.

## Lifecycle

```mermaid
stateDiagram-v2
    direction LR
    [*] --> proposed: a proposer publishes it
    proposed --> applied: a steward applies it
    proposed --> rejected: a steward rejects it
    proposed --> superseded: a sweep finds it stalled and no longer applicable
    applied --> [*]
    rejected --> [*]
    superseded --> [*]
```

| Status | Meaning | Set by |
|---|---|---|
| `proposed` | Waiting for a steward | The implementation, when the proposal is published |
| `applied` | Approved, checked and written to the context | A steward, through the steward interface |
| `rejected` | Declined | A steward, through the steward interface |
| `superseded` | Retired without a decision: it stalled and no longer applies as reviewed | A sweep, on the steward side |

* A proposal **MUST** be published with status `proposed`.
* Only a steward **MAY** set `applied` or `rejected`, and only through the steward
  interface.
* Only a sweep **MAY** set `superseded`, and a sweep runs only on the steward side
  ([The stall rule](#the-stall-rule)).
* `applied`, `rejected` and `superseded` are final. An implementation **MUST** refuse to
  apply, reject or supersede a proposal whose status is not `proposed`.
* Every change of status **MUST** record the time of the change in the record's
  `decided` field.

## Proposals

A proposal consists of:

1. a set of **file changes**, each naming one context file and saying whether the
   proposal creates it, replaces its content or deletes it;
2. a **patch**: the file changes as a unified diff;
3. a **summary**: a plain-language description of the change;
4. a **record**: the [proposal record](#the-proposal-record);
5. the **bases**: for every file the proposal touches, the content it was written
   against ([Bases](#bases)).

### Publishing a proposal

An implementation that publishes a proposal **MUST**:

* refuse a proposal that changes nothing;
* refuse any file change whose path is not a valid [context path](context.md#context-paths)
  naming a context file: the index, the orchestration file, or a file beneath a scope
  folder;
* refuse a proposal that names the same file more than once;
* refuse a proposal that would create a file whose path differs only in case from an
  existing entry in the same folder, or that would create a file where an entry that is
  not a readable context file already exists;
* refuse a proposal that exceeds its size limits, naming the limit;
* refuse a proposal whose summary is empty, unless it generates a summary as
  [The summary](#the-summary) allows;
* run the [check](validation.md) on the context as it would be after the proposal, and
  record the outcome in the proposal's flags;
* record the bases of every file the proposal touches;
* publish the proposal atomically, so that no reader ever observes a partly written
  proposal;
* refuse to publish when doing so would exceed its cap on waiting proposals
  ([Waiting proposals](#waiting-proposals)).

A proposal whose result fails the check **MUST** still be published if it meets every
other requirement, flagged so that the steward sees what was attempted and the proposer
can correct it. Applying it will be refused ([Applying amendments](applying.md#apply)).

An implementation **MAY** accept proposals as a complete working copy of the context, as
full-file replacements of named files, or both. An implementation that accepts a
working copy **MUST** compare only context files, and **MUST** treat a context file
missing from the working copy as a deletion. An implementation **MAY** decline to offer
deletion through an agent interface.

**Non-normative.** `crgp propose --from DIR` compares a working copy with the live
context. The `propose_amendment` tool of the [MCP binding](../bindings/mcp.md#propose_amendment)
takes full-file replacements and new files, changes only the files it names, skips any
file whose new content equals its current content, and cannot delete.

### The patch

* The patch **MUST** be a unified diff whose file headers name context paths.
* Applying the patch to the bases **MUST** yield exactly the proposed content of every
  changed file, and the files the patch touches **MUST** be exactly the files named in
  the bases.
* The record's `added_lines` and `removed_lines` **MUST** equal the number of added and
  removed lines in the patch.
* An implementation **MAY** bound the work spent computing a minimal diff. When the bound
  is reached it **MAY** write a single hunk that replaces the whole file, which is a
  correct diff of the same change.

**Non-normative.** `crgp` writes a single whole-file hunk when the line counts of the old
and new text multiply to more than 4,000,000, so that no proposal can keep diff
generation running for long.

### The summary

* Every proposal **MUST** carry a non-empty summary.
* The summary **SHOULD** name every removal: every file deleted, and every passage
  removed or shortened, so that the steward can see what goes.
* An implementation **MAY** generate a summary from the file changes when the proposer
  supplies none, such as `Update ops/deployment.md.`
* An implementation **MUST** bound the length of a summary and refuse a longer one.
* The summary is untrusted text. An implementation **MUST** display it to a steward with
  control characters and bidirectional formatting characters escaped
  ([Security Considerations](../security.md#malicious-proposals)).

## The proposal record

The proposal record is a JSON object that describes a proposal. Every record **MUST** be
valid against [proposal.schema.json](../../../schema/2026-12-05/proposal.schema.json). The
schema allows no fields beyond those below.

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | String, `^[0-9]{8}-[0-9]{4}$` | Yes | Unique among the proposals of the context |
| `date` | Date-time string | Yes | When the proposal was made |
| `host` | String | Yes | The node that made the proposal, as it reports itself |
| `status` | `proposed`, `applied`, `rejected` or `superseded` | Yes | The proposal's status |
| `decided` | Date-time string | No | When the status last changed from `proposed` |
| `summary` | Non-empty string | Yes | The [summary](#the-summary) |
| `files` | Array of strings, at least one | Yes | Context paths of the files the patch touches |
| `patch` | String | Yes | File name of the unified diff, stored beside the record |
| `covers_until` | Number | No | Filled by capture: the Unix timestamp of the newest captured note the proposal considered |
| `added_lines` | Integer, 0 or more | Yes | Lines the patch adds |
| `removed_lines` | Integer, 0 or more | Yes | Lines the patch removes |
| `notes` | Integer, 0 or more | No | Filled by capture: the number of captured notes considered |
| `drift` | Integer, 0 or more | No | Filled by capture: the number of observed differences between the estate and the context |
| `flags` | Array of strings | No | Warnings for the steward ([Flags](#flags)) |

* The `id` **SHOULD** be the date and time the proposal was made, to the minute, in the
  form `YYYYMMDD-HHMM`. When that id is taken, an implementation **MAY** use the next
  free minute.
* `decided` **MUST** be present whenever `status` is not `proposed`.
* `files` **SHOULD** be sorted.
* Date-time strings follow RFC 3339 and **SHOULD** carry an offset.

```json
{
  "id": "20261205-2210",
  "date": "2026-12-05T22:10:31+00:00",
  "host": "tablewise-laptop-04",
  "status": "applied",
  "decided": "2026-12-05T22:10:41+00:00",
  "summary": "Record the preview environment in ops/deployment.md. Nothing removed.",
  "files": ["ops/deployment.md"],
  "patch": "20261205-2210.patch",
  "added_lines": 1,
  "removed_lines": 0,
  "flags": []
}
```

The [schema reference](../schema.md#the-proposal-record) gives further examples,
including a record filled by capture.

## Bases

A proposal is bound to the content it was written against.

* For every file a proposal touches, an implementation **MUST** record the file's base:
  a content digest of the file's bytes when the proposal was made, or the fact that the
  file did not exist.
* The digest **MUST** be a cryptographic hash. SHA-256 is **RECOMMENDED**.
* The bases **MUST** cover exactly the files the patch touches.
* A proposal **applies as reviewed** when every file it touches still has its recorded
  digest, and every file it creates still does not exist. When any base has changed, the
  proposal can no longer be applied as reviewed.

The comparison is of whole files. An edit anywhere in a file a proposal touches, even in
a section the proposal does not change, means the proposal no longer applies as
reviewed, and it should be proposed again against the current text. Bases are what let
direct edits, other proposals and distribution mix safely with waiting proposals:
nothing is ever overwritten unseen.

**Non-normative.** `crgp` stores the bases as a JSON object beside the record, mapping
each path to the lowercase hexadecimal SHA-256 of its content, or to `null` for a file
the proposal creates:

```json
{
  "ops/deployment.md": "a71e74509e21c9cc334120ff27da982cc59b00a53ad274c091891a1009315707",
  "ops/staging.md": null
}
```

## Flags

Flags are short warnings in the record for the steward. An implementation:

* **MUST** flag a proposal whose result fails the check, with the number of errors;
* **MUST** flag a proposal published while another proposal is waiting
  ([Waiting proposals](#waiting-proposals));
* **SHOULD** flag a proposal that deletes files, naming them;
* **SHOULD** flag a proposal that adds a line containing a banned character;
* **SHOULD** flag a proposal that adds a line that looks like a secret value;
* **SHOULD** flag a proposal that adds control characters or bidirectional formatting
  characters;
* **MAY** raise further flags of its own.

The wording of flags is implementation-defined.

**Non-normative.** The flags `crgp` raises:

| Flag | Raised when |
|---|---|
| `fails check with N error(s): review will refuse it` | The result would fail the check |
| `deletes <files>` | The proposal removes files |
| `adds a banned character (U+...)` | An added line contains a banned character |
| `may contain a secret value: check before applying` | An added line looks like a credential |
| `adds terminal control characters` | An added line contains control or bidirectional formatting characters |
| `another proposal is already waiting for review` | Another proposal is `proposed` |

## Waiting proposals

Proposals queue against the same files, and the second one waiting is often already in
conflict with the first.

* A context **SHOULD** have at most one waiting proposal at a time.
* An implementation **MAY** accept further proposals while one is waiting, up to a
  configured cap, and **MUST** flag each proposal published while another is waiting.
* An implementation **MUST** refuse a proposal that would take the number of waiting
  proposals past its cap, and the refusal **MUST** say that a steward must decide some
  first.
* The audit reports more than one waiting proposal as over its limit
  ([Audit](audit.md#computed-measures)).

**Non-normative.** `crgp` caps waiting proposals with `max_waiting_proposals`, 20 by
default.

## The stall rule

A proposal that waits too long goes stale.

* A proposal is **stalled** when its status is `proposed` and more than `stall_days`
  days (3 by default) have passed since its `date`.
* A stalled proposal that no longer applies as reviewed ([Bases](#bases)) is
  **superseded** by a sweep.
* A stalled proposal that still applies as reviewed **MUST** stay `proposed`. It is late,
  and the audit reports it, but it is still valid.
* A sweep is a steward-side action. It **MUST NOT** be offered by, or triggered from, any
  agent interface. An implementation **MAY** run a sweep automatically as part of other
  steward-side operations.
* A sweep **MUST** record status `superseded` and `decided` for each proposal it
  supersedes, and **MUST** leave unchanged, and report, any proposal it cannot evaluate.
* Superseding a proposal **MUST NOT** change the context.

```mermaid
flowchart TD
    A["A proposal with status proposed"] --> B{"Waited more than stall_days?"}
    B -- no --> W["Waiting: not stalled"]
    B -- yes --> C{"Every base unchanged,<br/>every created file still absent?"}
    C -- yes --> L["Stalled but valid:<br/>stays proposed, audit reports it"]
    C -- no --> D{"Can the proposal be evaluated?"}
    D -- no --> R["Left as it is and reported"]
    D -- yes --> S["Superseded by the sweep:<br/>decided recorded, notes reopened"]
```

When a proposal is superseded, the facts it tried to record have not been handled. A
proposer **SHOULD** cover them again, against the current text. Under capture, the notes
the proposal covered return to the queue ([Capture](#capture)).

## Pruning

Contexts fail by growing. Every amendment can remove as well as add, and should.

* A proposer **SHOULD** remove or shorten text that its change makes stale, superseded or
  duplicated.
* A proposer **SHOULD** move records that are no longer standing facts to the archive,
  with a one-line link from the topic file that held them.
* A proposer **SHOULD** name every removal in the summary.
* A proposer that changes the estate in a way the context describes **SHOULD** propose
  the update in the same session.

## Capture

Capture is an **OPTIONAL** procedure that collects candidate changes from agent activity,
for a proposer to turn into proposals. An implementation that offers capture:

* **MUST** treat agent transcripts and private agent memory as untrusted input;
* **MUST** redact anything that looks like a secret before writing a note;
* **MUST** give each note a timestamp;
* **SHOULD** record, in each proposal it drafts, `covers_until`, `notes` and, where it
  compares the context with the estate, `drift`.

`covers_until` gives the record's relationship to the notes. When a proposal is applied
or rejected, every note up to `covers_until` is handled. When a proposal is superseded,
its notes are not handled, and return to the queue for the next proposal.

Private agent memory is visible to one host only. A durable rule, decision or fact found
there **SHOULD** be proposed for the shared context, and the memory entry **SHOULD** then
point to its shared copy.

**Non-normative.** `crgp` does not capture. It starts at the proposal, writes
`covers_until` as `0.0`, meaning that no captured note was considered, and writes neither
`notes` nor `drift`.

## Direct edits

A steward **MAY** edit the context directly, outside the amendment procedure, or approve
an agent's edit within a session.

* After a direct edit, the steward **SHOULD** run the check.
* A direct edit to a file that a waiting proposal touches changes that proposal's base,
  so the proposal can no longer be applied as reviewed ([Bases](#bases)).
* A direct edit **MUST NOT** be made while an apply or a recovery is running
  ([Applying amendments](applying.md#concurrent-writers)).
