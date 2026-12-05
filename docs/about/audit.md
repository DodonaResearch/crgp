# Audit

The audit gives a steward a fixed, repeatable view of a context's health: how
big the index is, what a task costs, what has gone stale and whether proposals
are being decided. Run it after any large change and at least once a quarter.

```console
$ crgp audit
CRGP audit of context on 2026-12-05 (specification 2026-12-05)

Measure                            Value                    Limit    Status
---------------------------------  -----------------------  -------  ------
Index size (lines)                 61                       150      ok
Index load (tokens)                742                               info
Task load, largest (tokens)        10,935 (ops/hosting.md)  8,000    over
Routes over the load budget        1                        0        over
Freshness: stale standing files    1 of 6                   90 days  over
Files (with frontmatter)           9 (7)                             info
Amendment flow: waiting proposals  2                        1        over
Amendment flow: stalled proposals  0                        3 days   ok
Check errors                       0                        0        ok

Check: 0 error(s), 2 warning(s). Run crgp check for the details.
```

This is the [example context](../examples/README.md) after a quarter of
neglect: someone pasted a server inventory into the hosting file, nobody
re-verified the monitoring file, and two proposals are waiting. Each `over`
row has a standard remedy, set out below.

Every row has a status: `ok`, `over` (past its limit) or `info` (reported
without a limit). `crgp audit` always exits 0; it reports, and leaves the
decisions to you. For a gate in CI, use `crgp check --strict`, which fails on
warnings as well as errors.

## The measures

### Index size

| | |
|---|---|
| **Counts** | Lines in the index |
| **Limit** | `index_lines`, 150 by default |
| **Why** | The index is read on every routed task, so every line in it is paid for again and again |

**When it is over:** the index is holding facts. Move every fact into the
topic file it belongs to and leave a routing row behind. Shorten the
orientation to a few sentences. If the routing table itself is long, merge rows
that send different tasks to the same file.

### Index load

| | |
|---|---|
| **Counts** | Tokens in the index, at `chars_per_token` characters a token |
| **Limit** | None; reported for information |
| **Why** | It is the fixed part of every task load |

### Task load, largest

| | |
|---|---|
| **Counts** | The heaviest routing row: the index plus every file that row names, in tokens, with the row's files in brackets |
| **Limit** | `task_load_tokens`, 10,000 by default |
| **Why** | It is the most a single routed task can cost |

**When it is over:** look at the files the row names.

* A file holding several subjects: split it by subtopic into sibling files,
  each with its own routing row.
* A file holding dated material (run logs, audit results, migration notes):
  move that material to the archive and link it in one line.
* A file holding reference data (inventories, long tables): ask whether agents
  need it on every task. If they need it rarely, give it its own file and its
  own row.
* A row naming several files: check that every task the row describes needs
  all of them.

### Routes over the load budget

| | |
|---|---|
| **Counts** | Routing rows whose task load exceeds `task_load_tokens` |
| **Limit** | 0 |

**When it is over:** treat each row as above. `crgp check` prints one warning
per row, naming its files:

```console
$ crgp check
warning  ops/monitoring.md: last verified 2026-07-30 (128 days ago, window 90)
warning  ops/hosting.md: task load 10,935 tokens (index plus the row's files) over the 8,000 budget
crgp check: 0 error(s), 2 warning(s)
```

### Freshness

| | |
|---|---|
| **Counts** | Standing files (topic, project and readme files) whose `last_verified` is older than the window, out of all standing files |
| **Limit** | `freshness_days`, 90 by default |
| **Why** | A fact nobody has checked for a quarter is a guess |

**When it is over:** check each stale file against the live system. Correct
what is wrong, remove what no longer exists, and then update `last_verified`
in the same amendment. If a file is stale because its subject is gone, archive
or delete it. Never bump the date without checking the whole file; a fresh
date on stale facts is worse than an old date.

Archive records are exempt: they are dated history, and their facts are not
expected to stay true.

### Files

| | |
|---|---|
| **Counts** | Files in the context, and in brackets those with frontmatter |
| **Limit** | None; reported for information |

### Amendment flow: waiting proposals

| | |
|---|---|
| **Counts** | Proposals in the `proposed` state |
| **Limit** | 1 |
| **Why** | Proposals queue against the same files. The second one waiting is often already in conflict with the first |

**When it is over:** decide the oldest first. Applying one proposal usually
makes others that touch the same file refuse to apply; reject those and let
their facts be proposed again against the new text.

### Amendment flow: stalled proposals

| | |
|---|---|
| **Counts** | Proposals still `proposed` after the stall period |
| **Limit** | 0, with the period set by `stall_days` (3 days by default) |

**When it is over:** a stalled proposal that no longer applies is superseded at
the next `crgp review`. One that still applies is waiting on a decision; make
it. If proposals stall routinely, the steward rota needs attention more than
the context does.

### Check errors

| | |
|---|---|
| **Counts** | Errors from `crgp check` |
| **Limit** | 0 |

**When it is over:** run `crgp check` and fix each error. An amendment cannot
be applied while the patched context fails the check, so errors left in place
block every proposal.

## Measures you check by hand

The protocol defines some measures that sit outside the context folder, so
`crgp` cannot see them. Check these during each quarterly audit:

| Measure | Healthy when | How to check |
|---|---|---|
| **Project substance** | Project files hold more project content than integration text | Read each repository's `AGENTS.md`; tool-installed sections should be short pointers |
| **Alias purity** | Every alias file contains only its import | Each `CLAUDE.md` or `GEMINI.md` beside an `AGENTS.md` holds the single line `@AGENTS.md` |
| **Host parity** | Every host can read every project's facts | Each project's facts are in `AGENTS.md` or the context, never only in one host's file |
| **Shared memory** | No durable rule or fact exists only in private agent memory | Read each host's memory folder and propose anything durable |
| **Skill parity** | Every host on every machine loads the same shared skills | See [Shared skills](../guides/shared-skills.md) |

Alias purity is quick to check across a folder of repositories:

```sh
find ~/code -maxdepth 2 \( -name CLAUDE.md -o -name GEMINI.md \) \
  -exec sh -c '[ "$(cat "$1")" = "@AGENTS.md" ] || echo "$1"' _ {} \;
```

The command prints every alias file that holds anything other than the
import line.

## Recording an audit

An audit report is a dated record, so it belongs in the archive. Save the
output with the date, the steward and what was fixed, link it from the index's
archive section, and propose it like any other change:

```markdown
---
title: "Quarterly audit, December 2026"
kind: "archive"
purpose: "Measures before and after the December 2026 audit, and what was fixed."
last_verified: "2026-12-05"
---

# Quarterly audit, December 2026

Part of the context. Index: [OPERATIONS.md](../../OPERATIONS.md).

Steward: the platform lead. Specification: CRGP 2026-12-05.

| Measure | Before | After |
|---|---|---|
| Task load, largest (tokens) | 10,935 | 1,180 |
| Routes over the load budget | 1 | 0 |
| Freshness: stale standing files | 1 of 6 | 0 of 7 |
| Amendment flow: waiting proposals | 2 | 0 |

## Fixed

* Moved the server inventory out of `ops/hosting.md` into its own file,
  `ops/hosting-inventory.md`, with its own routing row.
* Re-verified `ops/monitoring.md`; removed the retired status page.
* Applied one waiting proposal and rejected the other, which conflicted.
```

## Next steps

* [Routing](routing.md#task-load): how task load is counted.
* [Limits](../reference/limits.md): every limit and what happens past it.
* [Versioning](versioning.md#conformance-levels): where a recorded audit fits
  in conformance.
