# Governance

Governance covers how the rules in a context are upheld and how the context changes.
It has two parts: enforcement and amendment.

## Enforcement

Every rule in a CRGP context belongs to one of two classes:

| Class | How it is upheld |
|---|---|
| **Requested** | Written in prose. The agent is asked to follow it. |
| **Enforced** | Implemented as a hook that runs before the relevant tool call and refuses or pauses it when the rule would be broken. |

### Promotion to a hook

A rule **SHOULD** be enforced when either:

1. a breach would be costly or hard to reverse, such as a production write, a
   publication or a deletion; or
2. a machine can detect a breach reliably, such as a forbidden character, file type or
   commit trailer.

### Requirements

* An enforced rule **MUST** also be stated in prose, so that an agent knows why a call
  was refused.
* A hook that pauses for confirmation **MUST** name the rule it is applying.
* Every hook **MUST** be installed on every node where agents run.

## Amendment

Amendment is how the context changes. It runs in four steps: capture, proposal,
decision and application.

### Capture

Capture collects candidate changes from agent activity.

* Each node **SHOULD** run a scheduled capture over recent agent transcripts and any
  private agent memory.
* Capture records notes about anything the context covers: new repositories,
  changed services, new scheduled jobs, rules a steward stated in conversation.
* Capture **MUST** redact anything resembling a secret before writing a note.
* Each note **MUST** carry a timestamp.

Private agent memory is visible to one host only. Any durable rule, decision or fact
found there **MUST** be proposed for the shared context, and the memory entry
**SHOULD** then link to its shared copy.

### Proposal

A proposer drafts changes from the captured notes.

* The proposer works on scratch copies of the context and produces:
  * a patch in unified diff format,
  * a plain-language summary, and
  * a proposal record conforming to
    [proposal.schema.json](../../schema/2026-12-05/proposal.schema.json).
* The proposer **MUST** draw only on captured notes and the observed state of the
  estate.
* The proposer **MUST** prune as well as add: it removes or archives text the
  evidence shows is stale, superseded or duplicated, and names every removal in its
  summary.
* At most one proposal **SHOULD** be waiting at a time.

### Proposal states

| State | Meaning | Covered notes |
|---|---|---|
| `proposed` | Waiting for the steward | Open |
| `applied` | Approved and applied | Handled |
| `rejected` | Declined by the steward | Handled |
| `superseded` | Retired without a decision | Open: they return to the queue |

* Only a steward **MAY** move a proposal to `applied` or `rejected`.
* A proposal that has waited longer than the stall period (3 days is
  **RECOMMENDED**) and no longer applies cleanly **MUST** move to `superseded`
  automatically. Its notes stay open, so the next proposal covers them.
* Every change of state **MUST** record a `decided` timestamp.

### Application

* Applying a proposal **MUST** back up every file it changes first.
* Applying **MUST** leave the context unchanged if the patch does not apply cleanly.
* An applied change **MUST** reach every node before the next scheduled session,
  through [distribution](extensions/distribution.md) where several nodes are in use.

### Direct edits

A steward **MAY** edit the context directly, or approve an agent's edit within a
session. An agent that changes the estate in a way the context describes **SHOULD**
update the context in the same session, and **MUST** remove or archive anything its
change makes stale.
