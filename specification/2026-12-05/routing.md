# Routing

Routing brings each task the smallest set of context that serves it. A host reads one
short index, and the index names the topic files for the task at hand.

## The index

The index is a single file at the top of the context.

* The index **MUST** contain a routing table with at least two columns: the kind of
  task, and the file or files to open for it.
* The index **MUST** list every topic file, including project topic files.
* The index **SHOULD** stay under about 200 lines.
* The index holds routing and a short orientation; facts belong in topic files.
* The index **SHOULD** declare which [extensions](extensions/distribution.md) the
  context implements.

### Routing table

```markdown
| If your task involves | Open |
|---|---|
| Deploying a site or service | topics/deploy.md |
| A production server | topics/servers.md |
| Where a secret is kept | topics/secrets-locations.md |
| One project in depth | topics/projects/README.md, then that project's file |
```

A row **MAY** name more than one file, in the order they should be read. A row
**MAY** carry further columns, such as a legacy section number kept for old links.

## Host behaviour

When a task touches the estate, the agent:

1. **MUST** read the index.
2. **MUST** open the files its routing table names for the task.
3. **SHOULD** open further topic files only when the first ones point to them.
4. Loads the archive only when the task needs a historical record.

Root rules files **SHOULD** state this behaviour in one sentence, for example:

> Read the routing index before work that touches infrastructure or deployment, then
> open only the topic files its routing table names for your task.

## Load budget

A load budget is the number of tokens a typical task loads from the index and topic
files together.

* The steward **SHOULD** set a load budget for the context.
* A starting budget of 10,000 tokens is **RECOMMENDED**.
* Tasks that regularly exceed the budget are an [audit](audit.md) finding, and the
  usual remedy is to split a topic file or archive dated material.

Token counts **MAY** be estimated as the file size in bytes divided by four.
