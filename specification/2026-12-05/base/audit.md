# Audit

The audit gives a steward a fixed, repeatable view of the health of a context. It has two
parts: computed measures, which an implementation derives from the context and its
state, and steward checks, which a steward makes by hand because they concern files
outside the context folder. This page defines every measure, its limit and its status,
the steward checks, and how an audit is recorded.

## Requirements

* A steward of a Governed context **MUST** audit it at least once a quarter, and
  **SHOULD** audit it after any large change to the estate it describes.
* An implementation that offers an audit **MUST** compute every computed measure on this
  page, exactly as defined.
* The audit **MUST** be read-only: computing it **MUST NOT** change the context or the
  state. In particular, an audit **MUST NOT** sweep.
* Each computed measure **SHOULD** be reported with its value, its limit where it has one,
  and a status: `ok` when within the limit, `over` when past it, or `info` when it has no
  limit.
* An audit **SHOULD** report the date and the specification version it applied.
* An audit **MAY** be offered through an agent interface, since it only reads.

## Computed measures

| Measure | Value | Limit | Status `over` when |
|---|---|---|---|
| Index size | Lines in the index | `index_lines`, default 150 | Value exceeds the limit |
| Index load | Token estimate of the index | None | Never; status `info` |
| Task load | The largest task load of any routing row, with the files of that row | `task_load_tokens`, default 10,000 | Value exceeds the limit |
| Routes over budget | Routes whose task load exceeds the budget | 0 | Value exceeds 0 |
| Freshness | Stale standing files, out of all standing files with a valid `last_verified` | `freshness_days`, default 90 | Any standing file is stale |
| File count | Context files read, and those among them with a valid frontmatter block | None | Never; status `info` |
| Waiting proposals | Proposals with status `proposed` | 1 | Value exceeds 1 |
| Stalled proposals | Proposals with status `proposed` that have waited more than `stall_days` | 0, with the period `stall_days`, default 3 | Value exceeds 0 |
| Check errors | Check errors in the context | 0 | Value exceeds 0 |

The definitions in detail:

* **Index size** counts lines as [Routing](routing.md#line-counting) defines.
* **Index load** is `tokens(index)` as [Routing](routing.md#token-estimate) defines.
* **Task load** is the maximum of `load(row)` over every routing row. When the index has
  no routing rows, it is the index load and names no row.
* **Routes over budget** counts routes, so rows that name the same files in the same
  order count once ([Routing](routing.md#load-of-a-routing-row)).
* **Freshness** counts a standing file as stale when the number of whole days from its
  `last_verified` to the current date exceeds `freshness_days`. Files without a valid
  `last_verified` are counted by the check as errors and are left out of this measure.
  Archive records are exempt.
* **File count** counts the context files that met the file and naming requirements, and,
  separately, those among them whose frontmatter block parsed.
* **Waiting proposals** counts proposals in the state with status `proposed`.
* **Stalled proposals** counts waiting proposals that have waited more than `stall_days`
  days since their `date`, whether or not they still apply as reviewed.
* **Check errors** counts the errors of a [check](validation.md) of the context, in its
  default mode.

A Governed context **MUST** have these measures computed by an implementation
([Conformance](conformance.md#level-3-governed)).

**Non-normative.** `crgp audit` on a context after a quarter of neglect:

```text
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
```

The same audit as JSON, abridged:

```json
{
  "date": "2026-12-05",
  "amendment": { "proposals_waiting": 2, "proposals_stalled": 0 },
  "errors": 0,
  "warnings": 2,
  "rows": [
    { "measure": "Index size (lines)", "value": "61", "limit": "150", "status": "ok" },
    { "measure": "Task load, largest (tokens)", "value": "10,935 (ops/hosting.md)", "limit": "8,000", "status": "over" },
    { "measure": "Amendment flow: waiting proposals", "value": "2", "limit": "1", "status": "over" }
  ]
}
```

## Remedies

These remedies are non-normative.

| Measure over | Usual remedy |
|---|---|
| Index size | The index is holding facts. Move each fact to the topic file it belongs to and leave a routing row behind; merge rows that send different tasks to the same file |
| Task load, routes over budget | Split the heaviest file by subtopic into sibling files with their own rows; move dated material to the archive; give rarely needed reference data its own file and row; check that every task a row describes needs every file it names |
| Freshness | Check each stale file against the estate, correct what is wrong, remove what no longer exists, then update `last_verified` in the same amendment. Archive or delete a file whose subject is gone |
| Waiting proposals | Decide the oldest first. Applying one usually makes others that touch the same file no longer apply; reject those and let their facts be proposed again |
| Stalled proposals | A stalled proposal that no longer applies is superseded at the next sweep. One that still applies awaits a decision; make it |
| Check errors | Fix each error. No amendment can be applied while the result fails the check |

## Steward checks

These measures concern files outside the context folder, which an implementation reading
the context cannot see. A steward **MUST** make them by hand during each audit of a
Shared or Governed context. A tool **MAY** check them.

| Check | Healthy when | Applies from |
|---|---|---|
| **Project substance** | Every repository instruction file holds more about its project than about integrations: tool-installed sections are short pointers | Shared |
| **Alias purity** | Every alias file contains only its import of the repository instruction file | Shared |
| **Host parity** | Every host can read every project's facts: no project fact lives only in one host's file | Shared |
| **Shared memory** | No durable rule, decision or fact exists only in a host's private agent memory | Shared |
| **Skill parity** | Every host on every node loads the same shared skills | Contexts implementing [Shared Skills](../extensions/shared-skills.md) |

The requirements behind these checks are in [Hosts and enforcement](hosts.md) and
[Shared Skills](../extensions/shared-skills.md#requirements).

**Non-normative.** Alias purity can be checked across a folder of repositories with:

```sh
find ~/code -maxdepth 2 \( -name CLAUDE.md -o -name GEMINI.md \) \
  -exec sh -c '[ "$(cat "$1")" = "@AGENTS.md" ] || echo "$1"' _ {} \;
```

## Recording an audit

* An audit of a Governed context **MUST** be recorded.
* An audit record **SHOULD** give the date, the steward, the specification version, each
  measure before and after any fixes, the outcome of each steward check, and what was
  fixed.
* An audit record **SHOULD** be an archive record in the context, linked from the index
  and proposed like any other change.
* Findings **SHOULD** be fixed within the same audit cycle.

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

Steward checks: project substance, alias purity, host parity and shared memory all
healthy.

## Fixed

* Moved the server inventory out of `ops/hosting.md` into `ops/hosting-inventory.md`,
  with its own routing row.
* Re-verified `ops/monitoring.md` and removed the retired status page.
```
