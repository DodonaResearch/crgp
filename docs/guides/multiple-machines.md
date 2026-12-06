# Multiple machines

Agents often run on more than one computer: a laptop, a build server, a
remote workstation. Every one of them should work from the same context. The
Distribution extension describes how to keep a context identical across
machines, which CRGP calls nodes, and detect when two copies have diverged.
This guide explains the extension and how to run it alongside `crgp`.

## What must be identical

A context implementing Distribution keeps these the same on every node:

* the index, the orchestration file and every topic and archive file;
* the root rules files for each host;
* every hook;
* every shared skill (see [Shared skills](shared-skills.md)).

The state folder is the exception. Each node keeps its own, as explained in
[The local-filesystem requirement](#the-local-filesystem-requirement).

## How synchronisation works

Synchronisation works file by file. For each file it compares three versions
by content hash: this node's copy, the other node's copy and the version
recorded at the last synchronisation.

```mermaid
flowchart TD
    F["For each file"] --> Q1{"Both copies match?"}
    Q1 -- yes --> A1["Record the hash as synchronised"]
    Q1 -- no --> Q2{"Only one side changed<br/>since the last sync,<br/>or the file exists on one side only?"}
    Q2 -- yes --> A2["Copy it across,<br/>backing up any copy being overwritten"]
    Q2 -- no --> A3["Both changed: keep both.<br/>Write the other side's copy beside each as<br/>FILE.conflict-NODE-DATE<br/>and report to the steward"]
```

| Situation | Action |
|---|---|
| Both copies match | Record the hash as synchronised |
| Only one side changed, or the file exists on one side only | Copy it across, backing up any copy being overwritten |
| Both sides changed | Keep both. Write the other side's copy beside each as `<file>.conflict-<node>-<date>` and report to the steward |

Rules that go with it:

* **A steward resolves every conflict.** Merge the two versions into the file
  by hand and delete the conflict copy.
* **Conflict copies never count as context.** `crgp` leaves them out of the
  resources it offers agents, and `crgp check` fails until they are gone:

```console
$ crgp check
error    ops/hosting.md.conflict-buildbox-2026-12-05: unresolved distribution conflict copy
crgp check: 1 error(s), 0 warning(s)
  index_lines: 61
  index_tokens: 742
  task_load_max_tokens: 1,475
  task_load_max_route: ops/monitoring.md + ops/deployment.md
  routes_over_budget: 0
  files: 9
  files_with_frontmatter: 7
  standing_files: 6
  stale_files: 0
```

* **Retire files by archiving them.** Moving a file to the archive is an
  ordinary change and synchronises like any other. A plain deletion on one
  side looks like "exists on one side only" to the other and would be copied
  back.

## Topology

```mermaid
flowchart LR
    P["Primary node<br/>(steward's machine)"] -- "initiates every sync" --> N1["Build server"]
    P -- "initiates every sync" --> N2["Remote workstation"]
```

* **One node initiates.** The primary connects out to each of the others, so
  no node needs to accept inbound connections for this purpose.
* **Sync after every applied proposal, and on a schedule.** An applied change
  should reach every node before the next session starts there.
* **Record each node's name.** Conflict copies are named after the node they
  came from.

Any tool that meets these rules implements the extension: a short script
around `ssh`, hashes and a state file of last-synchronised hashes is enough.

## The local-filesystem requirement

`crgp` keeps proposals, backups, the apply journal and the archive of decided
proposals in the state folder, and serialises every decision with a lock in
that folder. That makes three hard rules for any multi-machine setup.

**1. The state folder must be on a local filesystem.** `crgp` locks it with
`flock`. On network filesystems such as NFS, locks can be local to each
client, so two machines could both believe they hold the lock. File-syncing
services give no lock at all. State shared over a network filesystem or a
synced folder is not supported.

**2. Never synchronise the state folder.** On first use, `crgp` records the
context's identity in the state folder: a random id plus the device and inode
numbers of the context root. A copy of the state folder on another machine
belongs to a different root, and `crgp` refuses every decision there:

```console
$ crgp review reject 20261205-2213
warning  the state folder /home/user/copied/.crgp belongs to the context at /home/user/my-context, not to this one at /home/user/copied; give each context its own state folder
crgp review: the state folder /home/user/copied/.crgp belongs to the context at /home/user/my-context, not to this one at /home/user/copied; give each context its own state folder
```

If the state folder sits inside the context (the default, `.crgp`), exclude it
from synchronisation. Simpler still, put it outside the context on every node:

```toml
state = "~/.local/state/crgp/tablewise"
```

**3. Do not edit the context while an apply or a recovery runs.** That includes a sync
arriving mid-apply. Run synchronisation after decisions, never during them.

## Proposals on several nodes

Because each node keeps its own state folder, a proposal lives on the node
where it was made. Two patterns work well:

**Decide where it was proposed.** The steward reviews each node's proposals
on that node, for example over SSH, and the next sync carries the applied
change everywhere:

```sh
ssh buildbox crgp review --root /home/user/contexts/tablewise
ssh buildbox crgp review apply 20261205-1410 --root /home/user/contexts/tablewise
```

**Propose on the primary.** Agents on other nodes report needed changes
instead of proposing them, and an agent or person on the primary proposes.
This keeps every decision in one place at the cost of a hand-over.

Either way, decide promptly: a proposal waiting on one node while the same
file changes through another goes stale, and the next review supersedes it.

## Moving or restoring a context

Because the state folder is bound to the context root's identity, a context
copied to a new folder, or restored from a backup, does not match its old state
folder. Decide or reject waiting proposals before you move a context, and give
the new copy a fresh state folder.

## Next steps

* [Shared skills](shared-skills.md): the other thing every node must hold.
* [Security](../security/security.md): the trust boundary and the state
  folder.
* [Configuration](../reference/configuration.md#state): placing the state
  folder.
