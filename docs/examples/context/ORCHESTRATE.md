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
