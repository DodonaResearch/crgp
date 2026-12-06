# Amendments

Amendment is how a CRGP context changes. Agents and people propose changes as
patches with plain-language summaries; a steward reads each one and applies or
rejects it. Every applied change is checked, backed up and recorded. This page
covers the whole lifecycle and the reasoning behind it.

```console
$ crgp review
20261205-2210  applied     +1 -0  Record the preview environment in ops/deployment.md.
20261205-2211  rejected    +13 -0  Add ops/monitoring.md.
20261205-2212  superseded  +1 -1  Name the usual rollback route.
20261205-2213  superseded  +2 -2  Describe staging.
```

## The lifecycle

```mermaid
stateDiagram-v2
    direction LR
    [*] --> proposed: propose
    proposed --> applied: steward applies
    proposed --> rejected: steward rejects
    proposed --> superseded: stalled, no longer applies
    applied --> [*]
    rejected --> [*]
    superseded --> [*]
```

| State | Meaning | Who sets it |
|---|---|---|
| `proposed` | Waiting for the steward | The proposer |
| `applied` | Approved, checked and written to the context | A steward, with `crgp review apply` |
| `rejected` | Declined | A steward, with `crgp review reject` |
| `superseded` | Retired without a decision: it waited past the stall period and no longer applies | `crgp`, during a sweep |

Every change of state records a `decided` timestamp. Decided states are final:
an applied, rejected or superseded proposal cannot be applied or rejected
again.

## 1. Capture

Capture is noticing that the context should change. Most capture happens in
the session where the change happened: an agent deploys a service, finds the
procedure out of date and proposes the fix before it finishes. The
orchestration file should make that a standing rule:

> When a session changes something the context describes, propose an
> amendment in the same session and remove anything the change makes stale.

The protocol also describes scheduled capture: a job that reads recent agent
transcripts and private agent memory for durable facts, redacts anything that
looks like a secret, and hands its notes to a proposer. `crgp` leaves capture
to you and starts at the proposal. Whatever drafts the change, it reaches the
steward through the same door.

Private memory deserves a word. Many hosts keep notes that only that host can
see. Any durable rule, decision or fact found there belongs in the shared
context, where every host and every person can read it.

## 2. Propose

There are two ways to propose a change. Both produce the same proposal.

**From a working copy.** Copy the context, edit the copy with any tools you
like, and diff it against the live context:

```console
$ crgp propose --from ../work --summary "Record the preview environment in ops/deployment.md."
Proposal 20261205-2210 written to /home/user/my-context/.crgp/proposals (+1 -0 lines, ops/deployment.md).
A steward reviews it with: crgp review show 20261205-2210
```

The working copy is compared file by file across the whole context. A file
present in the context and missing from the working copy is proposed as a
deletion, so start from a complete copy. Files outside the context (such as
`crgp.toml` or a `.git` folder) are ignored.

**From an agent, over MCP.** The `propose_amendment` tool takes the complete
new content of each file it changes, and a summary. It changes only the files
it names. See the [MCP server reference](../reference/mcp-server.md#propose_amendment).

### What a proposal holds

Each proposal is a folder in the state folder, published atomically:

| File | Contents |
|---|---|
| `<id>.patch` | The change as a unified diff |
| `<id>.json` | The [proposal record](../reference/proposal-record.md): id, date, host, status, summary, files, line counts, flags |
| `<id>.md` | A readable summary for browsing the state folder: the summary text, the files, the line counts, the flags and any check errors in the result. `crgp review show` prints from the record instead, escaped |
| `<id>.bases.json` | A SHA-256 hash of every file the patch is based on |

The id is the proposal's date and time to the minute, `YYYYMMDD-HHMM`. If that
minute is taken, `crgp` uses the next free minute.

A proposal may name at most `max_files_per_proposal` files (1,000 by
default), and a path holding a control or invisible character or a line
break is refused outright.

### Flags

`crgp` runs the change through `crgp check` before publishing it, and raises
flags for anything the steward should look at:

| Flag | Raised when |
|---|---|
| `fails check with N error(s): review will refuse it` | The context would fail `crgp check` after the change |
| `deletes <files>` | The change removes files |
| `adds a banned character (U+...)` | An added line contains a character banned in `crgp.toml` |
| `may contain a secret value: check before applying` | An added line looks like a credential |
| `adds control or invisible characters` | An added line contains a control character, a terminal escape, or an invisible Unicode character such as a zero-width space, a bidirectional control or a variation selector |
| `frontmatter holds control or invisible characters once its JSON is decoded` | A frontmatter value, once its JSON escapes are decoded, holds such a character or a line break |
| `another proposal is already waiting for review` | Another proposal is still `proposed` |

A flagged proposal is still published, so the steward sees exactly what was
attempted:

```console
$ crgp propose --from ../work --summary "Add ops/monitoring.md."
Proposal 20261205-2211 written to /home/user/my-context/.crgp/proposals (+13 -0 lines, ops/monitoring.md).
flag     fails check with 1 error(s): review will refuse it
error    ops/monitoring.md: no routing row in OPERATIONS.md
A steward reviews it with: crgp review show 20261205-2211
```

### One at a time

The protocol recommends at most one waiting proposal. A second proposal is
accepted and flagged, and `crgp audit` reports more than one waiting proposal
as over its limit. `max_waiting_proposals` (20 by default) is a hard cap:
beyond it, `crgp` refuses new proposals until a steward decides some.

## 3. Review

The steward reads the summary, the flags and the patch:

```sh
crgp review show 20261205-2210
```

Then decides. The full workflow, with every refusal and what it means, is in
[Review amendments](../guides/review-amendments.md).

## 4. Apply or reject

`crgp review apply` takes a lock on the state folder and then works through a
fixed sequence. If any step before the commit fails, nothing in the context has
changed.

```mermaid
flowchart TD
    A["crgp review apply ID"] --> L["Take the state folder's lock"]
    L --> J{"Unfinished journal<br/>from an earlier apply?"}
    J -- "yes, partly committed" --> X1["Refuse: run crgp review recover"]
    J -- no --> S{"Status is proposed?"}
    S -- no --> X2["Refuse: only a proposed change can be applied"]
    S -- yes --> B{"Every base file unchanged<br/>since the proposal?"}
    B -- no --> X3["Refuse: the patch no longer applies cleanly"]
    B -- yes --> Z{"Within the current<br/>size limits?"}
    Z -- no --> X5["Refuse: not applied under the current limits"]
    Z -- yes --> T{"Patched trial copy<br/>passes crgp check?"}
    T -- no --> X4["Refuse: the patched context fails check"]
    T -- yes --> M{"Every target free of<br/>ACLs, xattrs, special bits?"}
    M -- no --> X6["Refuse: crgp only replaces plain files"]
    M -- yes --> K["Back up every file it will touch"]
    K --> W["Write the journal, naming every staging file"]
    W --> G["Stage every new file beside its target,<br/>with the original mode, owner, group and label"]
    G --> C["Commit: rename each staged file into place,<br/>checking each target and staged copy again first"]
    C -- "a write fails" --> RB["Roll back every change"]
    C -- ok --> R["Record applied, archive the proposal,<br/>clear the journal"]
```

The base check compares whole files: if anyone has edited a file the proposal
touches, even in a different section, the proposal is refused and should be
proposed again against the current text.

`crgp review reject` marks the proposal `rejected` under the same lock. Applied
and rejected proposals are copied to the state folder's archive.

If a commit is interrupted part way and the rollback itself fails, the journal
names the backups, and every further decision is refused until
`crgp review recover` restores the context. See
[Security](../security/security.md#crash-recovery).

## Superseded: the stall rule

A proposal that waits too long goes stale. If it has waited longer than the
stall period (`stall_days`, 3 by default) and no longer applies, because a file
it touches has changed or a file it creates now exists, it is marked
`superseded`:

```console
$ crgp review sweep
Proposal 20261205-2212 stalled and no longer applies; marked superseded. Its notes stay open.
Proposal 20261205-2213 stalled and no longer applies; marked superseded. Its notes stay open.
```

The sweep runs at the start of every `crgp review` command except
`crgp review recover`, so a steward rarely needs to call it directly. It never
runs from `crgp propose` or the MCP server, so a proposer cannot retire
anyone else's proposal. A stalled proposal that still applies cleanly
stays `proposed`: it is late, and the audit says so, but it is still valid.

"Its notes stay open" means the facts the proposal tried to record have not
been handled. The next proposal should cover them again, against the current
text.

## The pruning duty

Every amendment can remove as well as add, and should. A proposer:

* removes or shortens text the change makes stale, superseded or duplicated;
* moves records that are no longer standing facts to the archive, with a
  one-line link from the topic file;
* names every removal in the summary, so the steward can see what goes.

Contexts fail by growing. Adding a line feels safe and removing one needs
confidence, so without a duty to prune, every file only gets longer and the
task load creeps up. The MCP server's `prune` prompt walks an agent through
finding text to remove; see [MCP server](../reference/mcp-server.md#prompts).

## Why agents propose and never apply

`crgp serve` has no tool to apply or reject a proposal. That is the governance
guarantee, and it is deliberate:

* **Context is instruction.** Whatever is in the context, every future session
  on every host will follow. A change to it is a change to every agent's
  behaviour, and deserves a person's judgement.
* **Agents read untrusted text.** A session may have read a web page, an issue
  or a file containing text written to manipulate it. A proposal is the point
  where a person sees what such text would have changed, before it reaches
  anyone else.
* **Mistakes compound.** A wrong fact in the context is repeated by every agent
  that reads it. Review is cheap; unlearning a bad instruction across a team is
  not.
* **Accountability.** Every change has a record: who proposed it, when, what it
  changed, who decided and when.

Agents still do most of the work. They notice what changed, find the right
file, write the patch and the summary, and prune. The steward reads and
decides, usually in under a minute.

## Enforcement

Some rules are too important to leave to a model's attention. CRGP sorts every
rule into one of two classes:

| Class | How it is upheld |
|---|---|
| **Requested** | Written in prose. The agent is asked to follow it. |
| **Enforced** | Implemented as a hook that runs before the relevant action and refuses or pauses it when the rule would be broken. |

Promote a rule to a hook when a breach would be costly or hard to reverse (a
production write, a publication, a deletion), or when a machine can detect it
reliably (a forbidden character, a file type, a commit trailer). An enforced
rule is still written in prose, so the agent knows why a call was refused, and
its hook is installed on every machine where agents run.

`crgp check` is itself a good hook. Run it in a pre-commit hook or in CI for
any repository that holds a context, and the context's own rules are enforced
on every change, including direct edits.

## Direct edits

A steward may edit the context directly, or approve an agent's edit inside a
session. Run `crgp check` afterwards. Direct edits and proposals mix safely:
an edit to a file makes any waiting proposal that touches that file refuse to
apply, so nothing is overwritten unseen.

Do not edit the context while an apply or a recovery is running. See
[Security](../security/security.md#known-limits).

## Next steps

* [Review amendments](../guides/review-amendments.md): the steward's workflow
  and every refusal.
* [Proposal record](../reference/proposal-record.md): the schema and the state
  folder layout.
* [Audit](audit.md): how amendment flow is measured.
