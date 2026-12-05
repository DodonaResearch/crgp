# Review amendments

The steward is the person who decides what goes into the context. Agents and
people propose; the steward reads each proposal and applies or rejects it with
`crgp review`. This guide is the steward's workflow, every command, and what
each refusal means and what to do about it.

```console
$ crgp review
20261205-2210  applied     +1 -0  Record the preview environment in ops/deployment.md.
20261205-2211  rejected    +13 -0  Add ops/monitoring.md.
20261205-2212  proposed    +1 -1  Name the usual rollback route.
```

## The workflow

```mermaid
flowchart TD
    L["crgp review<br/>list proposals"] --> S["crgp review show ID<br/>summary, flags, patch"]
    S --> Q1{"Is every fact true,<br/>in its one right home?"}
    Q1 -- no --> R["crgp review reject ID"]
    Q1 -- yes --> Q2{"Are the removals<br/>named and justified?"}
    Q2 -- no --> R
    Q2 -- yes --> Q3{"Any flag that<br/>needs action?"}
    Q3 -- "secret, control characters" --> R
    Q3 -- none --> A["crgp review apply ID"]
    A -- applied --> D["Done: backed up, applied, archived"]
    A -- refused --> F["Read the refusal (below)"]
    F --> R
    R --> N["Tell the proposer why;<br/>a corrected proposal follows"]
```

Most reviews take under a minute. Read the summary, then the patch, and ask:

* **Is it true?** Every added fact should match the live system.
* **Is it in the right place?** One home per fact; the right section of the
  right file.
* **Does it prune?** Removals should be named in the summary, and nothing
  should be removed without reason.
* **Is it safe?** No secret values, no instructions that would change agent
  behaviour in a way you did not intend.

A proposal that is mostly right but needs a change is rejected, with a note to
the proposer. There is no edit-in-place: the context only ever receives
patches that someone reviewed exactly as they are.

## crgp review list

```sh
crgp review
crgp review list
```

Both list every proposal, oldest first, with its id, state, line counts and
the first line of its summary. Before listing, `crgp review` sweeps stalled
proposals (see [crgp review sweep](#crgp-review-sweep)) and finishes any
decision an earlier command left half recorded.

## crgp review show

```text
$ crgp review show 20261205-2211
Proposal 20261205-2211 (proposed, 2026-12-05T22:10:48+00:00, from laptop, +13 -0 lines, ops/monitoring.md)
WARNING: fails check with 1 error(s): review will refuse it

# Proposal 20261205-2211

Add ops/monitoring.md.

## Files

* `ops/monitoring.md`

Lines added: 13. Lines removed: 0.

## Flags

* fails check with 1 error(s): review will refuse it

## Check errors in the result

* ops/monitoring.md: no routing row in OPERATIONS.md

--- /dev/null
+++ b/ops/monitoring.md
@@ -0,0 +1,13 @@
+---
+title: "Monitoring"
+kind: "topic"
+purpose: "Where alerts go and who is paged."
+routes: ["alerts", "paging", "on call"]
+last_verified: "2026-12-05"
+---
+
+# Monitoring
+
+Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).
+
+Alerts go to the on-call rota.
```

The header line gives the state, the date, the machine that made it, the line
counts and the files. Each flag is repeated as a `WARNING:` line. Then come the
readable summary and the patch. Control characters in any of them are escaped,
so a proposal cannot rewrite your terminal.

| Flag | What to do |
|---|---|
| `fails check with N error(s): review will refuse it` | Reject. `apply` will refuse it anyway. Tell the proposer which errors to fix |
| `deletes <files>` | Confirm each deletion is intended and named in the summary |
| `adds a banned character (U+...)` | The proposal breaks a house rule. Reject unless the rule is wrong |
| `may contain a secret value: check before applying` | Read every added line. If a credential is there, reject, and rotate the credential: it has been written to disk |
| `adds terminal control characters` | Reject. Context text has no need of them |
| `another proposal is already waiting for review` | Decide the older one first; this one may conflict with it |

## crgp review apply

```console
$ crgp review apply 20261205-2210
Backed up the files it touches to /home/alex/my-context/.crgp/backups/20261205-2210-20261205-221041-8e159e.
Applied 20261205-2210 (1 file(s)).
```

`apply` takes the state folder's lock, confirms every file the patch is based
on is unchanged, patches a trial copy, refuses if that copy fails
`crgp check`, backs up every file it will touch, stages every write and then
commits. The sequence is drawn in [Amendments](../about/amendments.md#4-apply-or-reject).
A proposal that creates files only, with nothing to overwrite, needs no backup,
and the backup line is omitted.

## crgp review reject

```console
$ crgp review reject 20261205-2211
Rejected 20261205-2211.
```

The proposal is marked `rejected`, with a `decided` timestamp, and copied to
the state folder's archive. The context is untouched.

## crgp review sweep

```console
$ crgp review sweep
Proposal 20261205-2212 stalled and no longer applies; marked superseded. Its notes stay open.
Proposal 20261205-2213 stalled and no longer applies; marked superseded. Its notes stay open.
```

A proposal is stalled when it has waited longer than `stall_days` (3 by
default). A stalled proposal that no longer applies, because a file it touches
has changed or a file it creates now exists, is marked `superseded`. A stalled
proposal that still applies is left alone. With nothing to do:

```console
$ crgp review sweep
No stalled proposals to supersede.
```

The sweep also runs at the start of every other `crgp review` command and
every `crgp propose`, so calling it directly is rarely needed. A proposal the
sweep cannot evaluate, for example because its files cannot be read, is
reported and left as it is.

## crgp review recover

`recover` repairs the context after an apply that was interrupted part way
through its commit and could not roll itself back, for example because the
machine lost power. Until it runs, every decision is refused:

```console
$ crgp review apply 20261205-2222
warning  an interrupted apply of 20261205-2222 left the context partly changed; run crgp review recover to restore the files it touched from /home/alex/my-context/.crgp/backups/20261205-2222-20261205-230000-abc123
crgp review: an interrupted apply of 20261205-2222 left the context partly changed; run crgp review recover to restore the files it touched from /home/alex/my-context/.crgp/backups/20261205-2222-20261205-230000-abc123
```

Run it:

```console
$ crgp review recover
Restored the files 20261205-2222 had touched from its backups; it stays proposed.
```

The journal records each file's hash before and after the apply, so recovery
restores only files in one of those two states and leaves everything else
alone. Each backup is checked against its recorded hash before it is used.
The possible outcomes:

| Output | Meaning |
|---|---|
| `Restored the files ID had touched from its backups; it stays proposed.` | The context is back as it was before the apply. The proposal can be applied again |
| `Finished recording ID as applied.` | The apply had fully committed; only its record was unfinished |
| `Discarded the staged files of ID; nothing had been changed.` | The apply stopped before its commit; staged files were removed |
| `Could not recover ID safely; the journal is kept:` | Something needs a person; see below |
| `Nothing to recover.` | No journal was found |

When recovery cannot proceed safely, it says why and exits 1:

```console
$ crgp review recover
Could not recover 20261205-2222 safely; the journal is kept:
  ops/deployment.md holds content that is neither its state before the apply nor after it; left for the steward
```

Here someone edited the file while the apply was running. Compare the live
file with the backup named in the journal (in the state folder's `journal`
folder), put the file into the state you want by hand, and run
`crgp review recover` again. A message that a backup "is missing or does not
match the content recorded before the apply" means the backup itself is
damaged; the live file is left as it is for you to inspect.

## Refusals

When `apply` or `reject` refuses, it prints `crgp review:` and the reason, and
exits 1. Nothing in the context has changed unless the message says so.

| Refusal | Meaning | What to do |
|---|---|---|
| `proposal ID is applied; only a proposed change can be applied` | The proposal was already decided (or `rejected`, `superseded`) | Nothing. Decisions are final |
| `the patch for ID no longer applies cleanly (PATH has changed since the proposal was made); reject it and propose again` | Someone changed a file the proposal touches. The check compares whole files, so any edit counts | Reject; the proposer re-proposes against the current text |
| `the patch for ID no longer applies cleanly (PATH now exists, but the proposal creates it)` | A file the proposal would create has appeared | Reject; re-propose |
| `the patched context fails check; not applying ID:` followed by `error` lines | The result would break the context | Reject, passing on the errors |
| `PATH differs only in case from the existing OTHER` | A new file would clash with an existing one on case-insensitive volumes | Reject; rename the new file |
| `PATH already exists in the context but is not a readable context file` | Something unreadable (a link, a folder) is where the new file would go | Inspect the context; reject |
| `an interrupted apply of ID left the context partly changed; run crgp review recover ...` | An earlier apply was interrupted | Run `crgp review recover` |
| `applying this change would need a journal of N bytes, over the 1048576 byte limit recovery can read; split it into smaller proposals` | The proposal touches too many files to journal safely | Reject; propose in parts |
| `could not stage PATH: ...; nothing was changed` | A new file could not be written beside its target | Fix the cause (permissions, disk space); apply again |
| `applying ID failed at PATH (...); every change was rolled back` | A write failed during the commit, and the context was restored | Fix the cause; apply again |
| `applying ID failed at PATH (...) and the rollback also failed (...); run crgp review recover to restore from BACKUP` | Both the commit and the rollback failed | Run `crgp review recover` |
| `ID was applied, but archiving it failed (...); the journal records the apply as committed and the next review command finishes it` | The change is in; only the record is unfinished | Run `crgp review`; it finishes the record |
| `ID was rejected, but archiving it failed (...); ...` | As above, for a rejection | Run `crgp review` |
| `the state folder ... belongs to the context at ..., not to this one at ...` | Two contexts are configured with the same state folder | Give each context its own `state` |
| `the journal for ID was written for another context; refusing to act on it` | As above, found in a journal | Give each context its own state folder |
| `.../context.json cannot be read (...)` | The state folder's identity file is damaged | Follow the message: delete it if the folder holds no proposals, otherwise restore it from a backup |

Other problems are errors, printed as `crgp:` with exit code 2:

| Error | Meaning |
|---|---|
| `"1234" is not a proposal id (YYYYMMDD-HHMM)` | Ids are a date and a time to the minute |
| `no proposal 20990101-0000` | No proposal with that id exists in this context's state folder |
| `proposal ID touches files its recorded base does not cover` | The proposal's files were altered after it was published; reject it |

## Good habits

* **Decide promptly.** Proposals queue against the same files, and every day
  a proposal waits makes a conflict more likely. The audit flags more than one
  waiting proposal.
* **Reject with a reason.** A rejected proposal's facts are usually still
  worth recording; tell the proposer what to change.
* **Keep cover.** Name a second steward in the orchestration file for
  absences.
* **Never edit during an apply.** `crgp` detects edits by other writers and
  refuses to overwrite them, but it cannot make other editors atomic.

## Next steps

* [Amendments](../about/amendments.md): the lifecycle in full.
* [CLI reference](../reference/cli.md#crgp-review): every subcommand and exit
  code.
* [Security](../security/security.md#crash-recovery): how recovery stays
  safe.
