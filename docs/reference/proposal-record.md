# Proposal record reference

Every proposal carries a JSON record that conforms to the CRGP proposal
schema, [`schema/2026-12-05/proposal.schema.json`](../../schema/2026-12-05/proposal.schema.json).
This page describes each field, what `crgp` writes in it, and the layout of the
state folder where records live.

```json
{
  "id": "20261205-2210",
  "date": "2026-12-05T22:10:31+00:00",
  "host": "laptop",
  "status": "applied",
  "decided": "2026-12-05T22:10:41+00:00",
  "summary": "Record the preview environment in ops/deployment.md.",
  "files": [
    "ops/deployment.md"
  ],
  "patch": "20261205-2210.patch",
  "added_lines": 1,
  "removed_lines": 0,
  "flags": []
}
```

## Fields

The schema allows no fields beyond these.

| Field | Type | Required | Meaning | What `crgp` writes |
|---|---|---|---|---|
| `id` | string, `^[0-9]{8}-[0-9]{4}$` | Yes | Unique within the context | The proposal's date and time to the minute, `YYYYMMDD-HHMM`, moved on a minute at a time until free |
| `date` | string, date-time | Yes | When the proposal was made | Local time with its offset, to the second |
| `host` | string | Yes | The node that made the proposal. Self-reported | The machine's host name. The MCP server leaves it out of what it returns to agents |
| `status` | `proposed`, `applied`, `rejected` or `superseded` | Yes | The proposal's state. Only a steward may set `applied` or `rejected` | `proposed`; then the decision |
| `decided` | string, date-time | No | When the status last changed from `proposed` | Set on apply, reject or supersede |
| `summary` | string | Yes | Plain-language summary of the change, naming every removal | The proposer's summary, or one generated from the files, such as `Update ops/deployment.md.` |
| `files` | array of strings, at least one | Yes | Context files the patch touches, relative to the context root | Sorted paths |
| `patch` | string | Yes | File name of the unified diff, beside this record | `<id>.patch` |
| `covers_until` | number | No | Unix timestamp of the newest captured note the proposal considered | Not written: `crgp` does not track captured notes |
| `added_lines` | integer, 0 or more | Yes | Lines the patch adds | Counted from the patch |
| `removed_lines` | integer, 0 or more | Yes | Lines the patch removes | Counted from the patch |
| `notes` | integer, 0 or more | No | Number of captured notes considered | Not written |
| `drift` | integer, 0 or more | No | Observed differences between the systems and the context | Not written |
| `flags` | array of strings | No | Warnings for the steward | Always written; empty when there are none. See [Flags](../about/amendments.md#flags) |

`covers_until`, `notes` and `drift` serve proposers that capture notes from
agent transcripts and compare the context with live systems. All three are
optional. A proposer that captures notes fills them in; `crgp` accepts
records that carry them, and records written by earlier versions with
`"covers_until": 0.0`.

Every record is untrusted input when it is read back, since a proposer wrote
it. `crgp` validates each one and bounds the size it reads. A record that
cannot be read is reported by `crgp review list` (and in the `unreadable`
list of the `list_proposals` tool), skipped by the other commands and left as
it is.

## The state folder

The state folder (`.crgp` in the context root by default, or wherever `state`
points) holds everything about amendments:

```text
.crgp/
  context.json
  lock
  proposals/
    20261205-2210/
      20261205-2210.json
      20261205-2210.patch
      20261205-2210.md
      20261205-2210.bases.json
    20261205-2212/
      ...
  backups/
    20261205-2210-20261205-221041-8e159e/
      ops/
        deployment.md
  journal/
  archive/
    20261205-2210/
      20261205-2210.json
      20261205-2210.patch
      20261205-2210.md
      20261205-2210.bases.json
```

| Path | Contents |
|---|---|
| `context.json` | The context's identity: a random id, the device and inode numbers of the context root, and the root's path |
| `lock` | The lock every decision takes, with `flock` |
| `proposals/<id>/` | One folder per proposal, published atomically. Every proposal stays here, whatever its state |
| `proposals/<id>/<id>.json` | The proposal record |
| `proposals/<id>/<id>.patch` | The unified diff |
| `proposals/<id>/<id>.md` | A readable summary for browsing the state folder: the summary text, the files, the line counts, the flags and any check errors in the result. It holds the proposer's text as written; `crgp review show` prints from the record, escaped, instead |
| `proposals/<id>/<id>.bases.json` | The SHA-256 of every file the patch is based on, or `null` for a file it creates |
| `backups/<id>-<time>-<random>/` | The files an apply overwrote, at their context paths, as they were before. Each backup is readable by its owner only, and `crgp` never deletes one |
| `journal/<id>.json` | Present only while a decision is in progress or after one was interrupted |
| `archive/<id>/` | A copy of each applied or rejected proposal's folder |

Folders inside the state folder are created private to their owner.

### context.json

```json
{
  "id": "e3106dbfec83d6bdb314802b",
  "root_dev": 2049,
  "root_ino": 1577831,
  "root_path": "/home/user/my-context"
}
```

Written once, on first use, by a staged write and a rename that never replaces
an existing file. Every decision and every recovery compares it with the
context being opened and refuses on a mismatch, so two contexts can never
share one state folder. `crgp` never overwrites this file. If it cannot be
read, `crgp` stops and explains how to recover.

### bases.json

```json
{
  "ops/deployment.md": "a71e74509e21c9cc334120ff27da982cc59b00a53ad274c091891a1009315707"
}
```

An apply refuses unless every file still has exactly this hash, and every file
recorded as `null` still does not exist.

### The journal

An apply writes a journal before it changes anything, and removes it when the
apply is fully recorded. It records the name of each staging file before that
file is created, and a rollback records the names of its own staging files
the same way, so recovery can always find and remove them. A journal left
behind tells `crgp review recover` what happened:

```json
{
  "proposal": "20261205-2222",
  "context": "e3106dbfec83d6bdb314802b",
  "root_dev": 2049,
  "root_ino": 1577831,
  "phase": "committing",
  "backup": "20261205-2222-20261205-230000-abc123",
  "changes": [
    {
      "path": "ops/deployment.md",
      "existed_before": true,
      "exists_after": true,
      "base_sha256": "a71e74509e21c9cc334120ff27da982cc59b00a53ad274c091891a1009315707",
      "after_sha256": "81a89b428390d9e5fc7cda616e60b2a7c61a811d379996c620a199fbd0ff75b7",
      "staged": ".crgp-stage-3f9c0a1b7d2e4c5f6a8b9c0d",
      "base_perms": {
        "mode": "644",
        "uid": 1000,
        "gid": 1000
      }
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `existed_before`, `exists_after` | Whether the file existed before the apply and will exist after it |
| `base_sha256`, `after_sha256` | The file's hash before and after the apply, or `null` where it does not exist |
| `staged` | The name of the staging file beside the target, or `null` for a deletion |
| `base_perms` | The original file's mode (in octal), owner and group, which the new content takes. Absent for a file the apply creates |
| `base_label` | The original file's SELinux label, hex encoded. Present only when the file carries one |
| `restore_staged` | The name of the staging file a rollback or recovery writes when it restores this file. Present only once a rollback has begun |

| Phase | Meaning | What the next command does |
|---|---|---|
| `prepared` | Staging names recorded and files being staged; nothing in the context changed | Discards the staged files |
| `committing` | Some files may have been replaced | Refuses every decision until `crgp review recover` restores the backups |
| `committed` | Every file replaced; the record not yet updated | Finishes recording the apply |
| `archived` | Recorded and archived; only the journal remains | Removes the journal |
| `rejected` | A rejection whose archive step did not finish | Finishes recording the rejection |

A rejection writes a journal too, so an archive step that fails is finished
by the next review command.

## Reading records from your own tools

Records are plain JSON, so scripts and dashboards can read them directly. Read
from `proposals/`, which holds every proposal in its current state. For a
consistent view while decisions may be running, use `crgp review` or the
`list_proposals` MCP tool instead.

```sh
jq -r 'select(.status == "proposed") | "\(.id)  \(.summary)"' .crgp/proposals/*/*[0-9].json
```
