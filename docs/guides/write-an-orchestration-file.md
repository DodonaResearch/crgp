# Write an orchestration file

The orchestration file holds conduct: who leads a piece of work, how work
moves between agents, how background agents behave and the process rules every
session follows. Topic files say how things are built; the orchestration file
says how agents should work on them. This guide walks through a complete
example and the reasoning behind each section.

## The complete file

```markdown
# Tablewise orchestration

How agents work on Tablewise: who leads, how work moves between agents, how
background agents behave and the standing rules every session follows. Facts
about how Tablewise is built live in the topic files routed from
[OPERATIONS.md](OPERATIONS.md).

## Who leads

* **The session the engineer is talking to leads.** It holds the plan, talks
  to the engineer, checks the work and makes the commits. Any other agent
  involved is a worker or a reviewer.
* **Workers never commit, push or deploy.** A worker edits the working tree or
  answers a question; the lead reviews the diff, runs the tests and commits.
* **Second opinions are cheap.** For a design choice, a risky change or a bug
  that resists, ask a different model to review before committing to a
  direction.

| Work | Leads | Reviews |
|---|---|---|
| Everyday changes in a repository | The lead session | The engineer who asked |
| Payments, authentication or personal data | The lead session | A different model, then a named engineer |
| Database migrations | The lead session | The database owner named in `ops/hosting.md` |
| Changes to this context | Any agent, as a proposal | A steward |

## Handing work between agents

1. Write the brief before handing anything over: the goal, the files to read,
   what is already ruled out and what "done" looks like.
2. Give the worker one repository and one branch. Two agents never edit the
   same working tree at the same time.
3. The worker reports what it changed and what it could not finish. The lead
   reads the diff itself; a summary is not a review.
4. When two agents disagree, the lead sets out both positions and the engineer
   decides.

## Background agents

* Use a background agent for work that is independent of the main thread,
  such as a broad search or a long test run.
* Keep the scope narrow and the brief complete; it knows only what the brief
  says.
* Never let a background agent deploy, run a migration or change the context
  directly. It may propose an amendment like any other agent.
* Check its result before anything ships.

## Standing process rules

* Read the routing index before work that touches deployment, hosting,
  monitoring or secrets, then open only the files it names for the task.
* Ask before anything destructive or hard to reverse: deleting data, writing
  to the production database, changing DNS or access controls.
* Never write a secret value into the context, a commit, an issue or a log.
* Deployment is always an explicit action by an engineer or the release
  pipeline. CI checks; it does not ship.
* The commit hook refuses en and em dashes in documentation, so write ranges
  with "to" and use commas or brackets for asides.
* When a session changes something the context describes, propose an
  amendment in the same session and remove anything the change makes stale.

## Stewards

Stewards approve every change to this context. Agents propose; only a steward
applies or rejects, with `crgp review`.

* The platform lead (primary)
* The engineering manager (cover)

## Maintaining this file

* Rules about how agents behave belong here. Facts about systems belong in a
  topic file.
* State each rule once, with the reason when the reason is not obvious.
* When a rule stops being followed in practice, either enforce it with a hook
  or remove it. A rule nobody follows teaches agents to ignore the file.
```

The orchestration file has no frontmatter. It is one of the two root files of
the context, with the index, and root rules files may point to it directly so
that every session reads it.

## Section by section

### Who leads

Most multi-agent trouble comes from two agents each believing it is in charge.
Name the lead in one sentence, and say what the lead alone does: holds the
plan, talks to the person, commits. Everything else follows from that.

The table names a reviewer for each kind of work. Put sensitive work
(payments, authentication, personal data, migrations) in its own rows, with a
stronger review: a different model first, because a second model catches
different mistakes, then a named person.

The last row puts the context itself under the same discipline: any agent may
propose, a steward decides.

### Handing work between agents

A hand-over is where context is lost. The worker knows only what the brief
says, and the lead knows only what the worker reports. The four steps close
both gaps:

```mermaid
sequenceDiagram
    autonumber
    actor Eng as Engineer
    participant Lead as Lead session
    participant Worker as Worker agent
    participant Repo as Working tree
    Eng->>Lead: "Add rate limiting to the search endpoint"
    Lead->>Lead: plan, read AGENTS.md and the routed topic files
    Lead->>Worker: brief: goal, files, ruled out, definition of done
    Worker->>Repo: edits on one branch
    Worker-->>Lead: report: changed, not finished, open questions
    Lead->>Repo: read the diff, run the tests
    alt Diff is right
        Lead->>Repo: commit
        Lead-->>Eng: done, with what changed
    else Diff needs work
        Lead->>Worker: follow-up brief
    end
```

"A summary is not a review" is worth stating outright. A worker's report is a
claim about the diff; the lead reads the diff.

### Background agents

Background agents run without a person watching, so they get the narrowest
permissions: no deploys, no migrations, no direct context edits. They may
still propose amendments, because a proposal changes nothing until a steward
applies it.

### Standing process rules

These are the rules for every session that are about process: when to read
the index, when to ask first, what never to write. Two patterns are worth
copying:

* **Pair each rule with its reason or its enforcement.** "The commit hook
  refuses en and em dashes" tells the agent the rule is enforced, so it gets
  it right first time instead of discovering the hook by failing.
* **Make the amendment loop a standing rule.** "When a session changes
  something the context describes, propose an amendment in the same session"
  is what keeps the context current.

A rule here that also appears in the root rules files is fine when the root
rules state it briefly and this file adds the detail. Do not let the two drift
apart.

### Stewards

Name who applies and rejects proposals, by role, with cover for absences.
Proposals that wait longer than the stall period are superseded, so a steward
on holiday with no cover means lost amendments.

### Maintaining this file

Conduct files decay differently from fact files. Facts go stale when systems
change; rules go stale when people stop following them. The last bullet is the
remedy: enforce a rule that matters, or remove a rule that does not.

## Where conduct ends and facts begin

| Question | File |
|---|---|
| Who leads work on the booking API? | `ORCHESTRATE.md` |
| How is the booking API deployed? | `ops/deployment.md` |
| Must a payments change get a second review? | `ORCHESTRATE.md` |
| Where are the payment provider keys kept? | `ops/secrets-locations.md` |
| Should a background agent run the migration? | `ORCHESTRATE.md` |
| What database version runs in production? | `ops/hosting.md` |

## Next steps

* [Write a routing index](write-a-routing-index.md): the companion file.
* [Hosts](../about/hosts.md): root rules files that point here.
* [Amendments](../about/amendments.md#enforcement): promoting a rule to a
  hook.
