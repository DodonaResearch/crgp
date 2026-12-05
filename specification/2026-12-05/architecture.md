# Architecture

CRGP organises an agent's context into layers, each with one job, and defines the
procedures that act on them. This page describes the participants, the layers and
how they fit together.

## Participants

| Participant | Role |
|---|---|
| **Host** | An agent harness. Loads the root rules file at session start, follows the index, and runs hooks around tool calls. |
| **Steward** | A person, or named people, who approve every change to the context. |
| **Integration** | A tool that contributes instructions of its own to the context. |
| **Node** | A machine that holds a copy of the context and on which hosts run. |
| **Proposer** | A process, which may be a model, that drafts changes from captured activity for the steward. |

## Layers

```
  Root rules       one screen, every session, every host
       |
  Index            routes each kind of task to topic files
       |
  Topics           facts (how the estate is built) and conduct (how agents work)
       |
  Archive          dated records, opened only when a task needs them
       |
  Projects         one instruction file per repository or recurring job
```

Each layer changes at its own rate. Rules change rarely and only by a steward's
decision. Facts change whenever the estate does. Conduct changes as the
organisation learns how its agents work best. Separating them lets each be
maintained in the way it needs.

## Procedures

| Procedure | What it does | Page |
|---|---|---|
| **Routing** | Brings each task the smallest set of context that serves it | [Routing](routing.md) |
| **Enforcement** | Refuses breaches of critical rules before they happen | [Governance](governance.md#enforcement) |
| **Amendment** | Captures, proposes, approves and applies changes | [Governance](governance.md#amendment) |
| **Audit** | Measures the health of the context against fixed criteria | [Audit and Conformance](audit.md) |
| **Distribution** | Keeps every node's copy identical | [Distribution](extensions/distribution.md) |

## Session lifecycle

1. The host loads the root rules file at user level, and the project file (through
   its alias file if the host uses a different file name).
2. When a task touches the estate, the agent reads the index and opens only the
   topic files it routes to.
3. Hooks run around each tool call and refuse any call that breaks an enforced rule.
4. After the session, capture reads its transcript for candidate changes to the
   context.
5. The proposer drafts a patch; the steward approves or rejects it; approved
   changes are distributed to every node before the next session begins.

## Design principles

1. **Ownership.** Context lives in plain files the organisation controls, readable by
   any model and loadable by any host.
2. **One source.** Every fact has exactly one home, and every host reads the same
   text.
3. **Least context.** A task loads what it needs and nothing else.
4. **Enforce what matters.** The rules that protect production, publishing and data
   are implemented in code.
5. **Reviewed change.** Context changes only through proposals a steward approves.
6. **Deliberate pruning.** Removing what is stale is as much a part of amendment as
   adding what is new.
