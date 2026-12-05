# Distribution

Distribution keeps a CRGP context identical across several nodes, so that an agent
on any machine works from the same rules, facts, hooks and skills.

## Scope

A context implementing Distribution **MUST** keep these identical on every node:

* the index, the conduct file and every topic and archive file;
* the root rules files for each host;
* every hook;
* every shared skill.

## Synchronisation

* Synchronisation **MUST** work file by file.
* For each file, it compares three versions by content hash: this node's copy, the
  other node's copy, and the last synchronised version.

| Situation | Action |
|---|---|
| Both copies match | Record the hash as synchronised |
| Only one side changed, or the file exists on one side only | Copy it across, backing up any copy being overwritten |
| Both sides changed | Keep both. Write the other side's copy beside each as `<file>.conflict-<node>-<date>`, and report to the steward |

* Conflicts **MUST** be resolved by a steward.
* Conflict files **MUST** be excluded from the context.
* A file is retired by moving it to the archive, which synchronises like any other
  change.

## Topology

* One node **SHOULD** initiate every synchronisation, so that the others need accept
  no inbound connections for this purpose.
* Synchronisation **SHOULD** run after every applied proposal and on a schedule.
* Capture notes are owned by the node that wrote them and copied one way. Proposal
  records are shared, and the newer copy wins.
