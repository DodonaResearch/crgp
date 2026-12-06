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
    Q3 -- "secret, invisible characters" --> R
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

A proposal record that cannot be read, for example because it was damaged or
written by hand, is listed as `unreadable` with the reason, and every other
review command skips it. It is left as it is for you to inspect or remove:

```text
20261205-2215  unreadable  /home/user/my-context/.crgp/proposals/20261205-2215: EOF while parsing an object at line 2 column 0
20261205-2210  applied     +1 -0  Record the preview environment in ops/deployment.md.
```

## crgp review show

```text
$ crgp review show 20261205-2211
========================================================================
CRGP PROPOSAL 20261205-2211 | proposed | 2026-12-05T22:10:48+00:00 | +13 -0 lines
========================================================================
Files:
  - ops/monitoring.md
WARNING: fails check with 1 error(s): review will refuse it

Summary written by the proposer (quoted):
  > Add ops/monitoring.md.

Patch for proposal 20261205-2211:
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
========================================================================
END OF PROPOSAL 20261205-2211
WARNING: fails check with 1 error(s): review will refuse it
========================================================================
```

The output has a fixed frame, so text from the proposal cannot pose as part
of it:

* **The header** gives the id, the state, the date and the line counts, then
  a `Decided:` line once the proposal is decided, the files it touches and
  each flag as a `WARNING:` line.
* **The summary** is the proposer's text, quoted: each line is prefixed with
  `  > `, and a summary longer than 4,000 characters is cut, with a note that
  the full text is in the proposal record.
* **The patch** follows, then `END OF PROPOSAL` and the flags again, or
  `No flags.`, so a long patch cannot push a warning off the screen unseen.

Everything from the proposal is escaped: control characters, terminal escape
sequences, zero-width and bidirectional characters, variation selectors, the
tag block, the other default-ignorable code points, format characters, line
and paragraph separators and the blank U+2800 are printed as `\u{...}`. Here
a summary carries a terminal colour sequence and an added line hides a
zero-width space:

```text
$ crgp review show 20261205-2214
========================================================================
CRGP PROPOSAL 20261205-2214 | proposed | 2026-12-05T22:14:15+00:00 | +2 -0 lines
========================================================================
Files:
  - ops/deployment.md
WARNING: adds control or invisible characters

Summary written by the proposer (quoted):
  > Record the preview environment.
  > Second line \u{001b}[31mred\u{001b}[0m

Patch for proposal 20261205-2214:
--- a/ops/deployment.md
+++ b/ops/deployment.md
@@ -42,3 +42,5 @@

 Branch from the production tag, fix, tag as the next `N` for the day and
 release through the same job. Merge the fix back to `main` the same day.
+
+The preview environment is at preview.example.com\u{200b}.
========================================================================
END OF PROPOSAL 20261205-2214
WARNING: adds control or invisible characters
========================================================================
```

| Flag | What to do |
|---|---|
| `fails check with N error(s): review will refuse it` | Reject. `apply` will refuse it anyway. Tell the proposer which errors to fix |
| `deletes <files>` | Confirm each deletion is intended and named in the summary |
| `adds a banned character (U+...)` | The proposal breaks a house rule. Reject unless the rule is wrong |
| `may contain a secret value: check before applying` | Read every added line. If a credential is there, reject, and rotate the credential: it has been written to disk |
| `adds control or invisible characters` | Find the `\u{...}` in the patch. Reject unless it is plainly harmless, such as the emoji variation selector U+FE0F |
| `frontmatter holds control or invisible characters once its JSON is decoded` | A frontmatter value hides a character behind a JSON escape such as `\u200b`. Reject |
| `another proposal is already waiting for review` | Decide the older one first; this one may conflict with it |

The check errors of a failing proposal are printed when it is proposed and
again by `apply` when it refuses. They are also kept in the readable summary,
`<id>.md`, beside the record in the state folder.

## crgp review apply

```console
$ crgp review apply 20261205-2210
Backed up the files it touches to /home/user/my-context/.crgp/backups/20261205-2210-20261205-221041-8e159e.
Applied 20261205-2210 (1 file(s)).
```

`apply` takes the state folder's lock, confirms every file the patch is based
on is unchanged, checks the changed files against the size limits as they
stand now, patches a trial copy, refuses if that copy fails `crgp check` or
would cross `max_files` or `max_context_bytes`, checks each target's metadata,
backs up every file it will touch, journals its staging names, stages every
write and then commits, checking each target again just before it is
replaced. Each replaced file keeps its mode, owner, group and SELinux label. The sequence is drawn in [Amendments](../about/amendments.md#4-apply-or-reject).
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

The sweep also runs at the start of every other `crgp review` command except
`crgp review recover`, so calling it directly is rarely needed. It is a
steward's command: `crgp propose` and the MCP server never run it, so a
proposer cannot retire anyone else's proposal. A proposal the sweep cannot
evaluate, for example because its files cannot be read, is reported and left
as it is:

```text
Proposal 20261205-2213 stalled but could not be evaluated (REASON); left as proposed.
```

## crgp review recover

`recover` repairs the context after an apply that was interrupted part way
through its commit and could not roll itself back, for example because the
machine lost power. Other review commands finish a committed apply or
rejection, and clean up one that stopped before its commit, by themselves.
For a partly committed apply, every decision is refused until `recover`
runs:

```console
$ crgp review apply 20261205-2222
warning  an interrupted apply of 20261205-2222 left the context partly changed; run crgp review recover to restore the files it touched from /home/user/my-context/.crgp/backups/20261205-2222-20261205-230000-abc123
crgp review: an interrupted apply of 20261205-2222 left the context partly changed; run crgp review recover to restore the files it touched from /home/user/my-context/.crgp/backups/20261205-2222-20261205-230000-abc123
```

Run it:

```console
$ crgp review recover
Restored the files 20261205-2222 had touched from its backups; it stays proposed.
```

The journal records each file's hash before and after the apply, with its
mode, owner, group and label, so recovery restores only files in one of those
two states and leaves everything else alone. Each backup is checked against
its recorded hash before it is used, and each target is checked again
immediately before it is restored or removed. A restored file gets back its
original mode, owner, group and label. The possible outcomes:

| Output | Meaning |
|---|---|
| `Restored the files ID had touched from its backups; it stays proposed.` | The context is back as it was before the apply. The proposal can be applied again |
| `Finished recording ID as applied.` | The apply had fully committed; only its record was unfinished |
| `Finished recording ID as rejected.` | A rejection's archive step had not finished |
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
damaged; the live file is left as it is for you to inspect. A message ending
`changed during recovery; left for the steward` means the file changed
between recovery planning its step and taking it.

Recovery reverses only the journalled changes. Folders created for new files,
which `check` ignores while they are empty, and backups under the state
folder's `backups` folder can remain afterwards; remove them by hand once you
are satisfied. `crgp` keeps backups deliberately and never deletes them.

## Refusals

When `apply` or `reject` refuses, it prints `crgp review:` and the reason, and
exits 1. Nothing in the context has changed unless the message says so.

| Refusal | Meaning | What to do |
|---|---|---|
| `proposal ID is applied; only a proposed change can be applied` | The proposal was already decided (or `rejected`, `superseded`) | Nothing. Decisions are final |
| `the patch for ID no longer applies cleanly (PATH has changed since the proposal was made); reject it and propose again` | Someone changed a file the proposal touches. The check compares whole files, so any edit counts | Reject; the proposer re-proposes against the current text |
| `the patch for ID no longer applies cleanly (PATH now exists, but the proposal creates it)` | A file the proposal would create has appeared | Reject; re-propose |
| `ID is not applied under the current limits: ...; reject it, or raise the limit in crgp.toml` | A file or the whole amendment is over a size limit lowered since the proposal was made | Reject, or raise the limit if the proposal is wanted |
| `the context holds more than N bytes (limits.max_context_bytes); raise the limit or split the context` | The live context is over its byte budget | Raise `max_context_bytes`, or split the context |
| `the patched context fails check; not applying ID:` followed by `error` lines | The result would break the context, or cross `max_files` or `max_context_bytes` | Reject, passing on the errors |
| `PATH has an access control list; crgp only replaces plain files, and nothing was written` | The file carries metadata `crgp` would not reproduce. The same refusal names extended attributes or a setuid, setgid or sticky bit | Remove the metadata if it is not needed and apply again, or edit the file by hand |
| `PATH: its folder carries an access control list that a new file would inherit; nothing was written` | A new file would inherit a default ACL | Remove the default ACL, or create the file by hand |
| `PATH differs only in case from the existing OTHER` | A new file would clash with an existing one on case-insensitive volumes | Reject; rename the new file |
| `PATH already exists in the context but is not a readable context file` | Something unreadable (a link, a folder) is where the new file would go | Inspect the context; reject |
| `an interrupted apply of ID left the context partly changed; run crgp review recover ...` | An earlier apply was interrupted | Run `crgp review recover` |
| `applying this change would need a journal of N bytes, over the 1048576 byte limit recovery can read; split it into smaller proposals` | The proposal touches too many files to journal safely | Reject; propose in parts |
| `could not prepare PATH: ...; nothing was changed` | The target could not be inspected before staging | Fix the cause; apply again |
| `could not stage PATH: ...; nothing was changed` | A new file could not be written beside its target, or could not take the original owner, group or label | Fix the cause (permissions, disk space, a label the policy refuses); apply again |
| `applying ID failed at PATH (PATH was changed by another writer during the apply); every change was rolled back` | Another writer changed the target or the staged copy between the preflight and the rename | Find out who edited the context; apply again once it is quiet |
| `applying ID failed at PATH (...); every change was rolled back` | A write failed during the commit, and the context was restored | Fix the cause; apply again |
| `applying ID failed at PATH (...) and the rollback also failed (...); run crgp review recover to restore from BACKUP` | Both the commit and the rollback failed | Run `crgp review recover` |
| `applying ID failed at PATH (...) and the rollback could not be journalled (...); run crgp review recover` | The rollback's staging names could not be recorded, so it did not start | Run `crgp review recover` |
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
| `index and orchestration both name FILE; give each its own file` | `crgp.toml` names one file for both; give each its own |

## Good habits

* **Decide promptly.** Proposals queue against the same files, and every day
  a proposal waits makes a conflict more likely. The audit flags more than one
  waiting proposal.
* **Reject with a reason.** A rejected proposal's facts are usually still
  worth recording; tell the proposer what to change.
* **Keep cover.** Name a second steward in the orchestration file for
  absences.
* **Never edit during an apply or a recovery.** `crgp` checks each file
  immediately before it changes it and stops on any mismatch, but an edit in
  the instant between that check and the rename cannot be detected.

## Next steps

* [Amendments](../about/amendments.md): the lifecycle in full.
* [CLI reference](../reference/cli.md#crgp-review): every subcommand and exit
  code.
* [Security](../security/security.md#crash-recovery): how recovery stays
  safe.
