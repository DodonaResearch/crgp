# Orchestration

How agents work here: who leads, how work is divided and the standing rules
that hold in every session. Facts about how things are built live in the topic
files routed from [OPERATIONS.md](OPERATIONS.md).

## Who leads

Name who leads each kind of work and who reviews it. Edit the table to match
your team.

| Work | Leads | Reviews |
|---|---|---|
| Everyday changes in a repository | The agent in the session | The person who asked for the work |
| Security, authentication, payments or personal data | The agent in the session | A second reviewer, ideally a different model or a named person |
| Changes to this context | Any agent, as a proposal | A steward |

## Dividing work

* One agent works in a repository at a time unless the work is split by
  directory or branch in advance.
* Background agents get a narrow brief: the goal, the files to read and what
  is already ruled out. Their results are checked before anything ships.
* When two agents disagree, the person who asked for the work decides.

## Standing rules

* Read the routing index before work that touches infrastructure, deployment
  or shared services, then open only the topic files it names for the task.
* Never write a secret value into the context, a commit or a log.
* Ask before anything destructive or hard to reverse: deleting data, writing
  to a production database, changing DNS, firewall rules or access controls.
* When a session changes something the context describes, propose an
  amendment in the same session and remove anything the change makes stale.

## Stewards

Stewards approve every change to the context. Agents propose; only a steward
applies or rejects, with `crgp review`. List the stewards here by name or role.

* The context owner
