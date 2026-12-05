# Limits reference

Every limit `crgp` applies, its default, where to change it and what happens
when it is reached. Configurable limits live under `[limits]` in
[`crgp.toml`](configuration.md#limits); fixed limits protect the state folder
and the steward's tools.

## Health limits

These describe a healthy context. Going past one produces a warning and an
`over` row in the audit; nothing is refused.

| Limit | Default | Key | When it is reached |
|---|---|---|---|
| Index size | 150 lines | `index_lines` | `check` warns `OPERATIONS.md: N lines, limit 150`; the audit marks *Index size* `over` |
| Task load budget | 10,000 tokens | `task_load_tokens` | `check` warns once per routing row over budget; the audit marks *Task load* and *Routes over the load budget* `over`; `route` warns when the files it shows exceed it |
| Freshness window | 90 days | `freshness_days` | `check` warns for each topic, project or readme file whose `last_verified` is older; the audit marks *Freshness* `over`. Archive records are exempt |
| Waiting proposals | 1 | Fixed | The audit marks *Amendment flow: waiting proposals* `over`; new proposals are flagged `another proposal is already waiting for review` |
| Stall period | 3 days | `stall_days` | A proposal waiting longer is stalled: the audit marks it `over`, and the next sweep supersedes it if it no longer applies |
| Token estimate | 4 characters a token | `chars_per_token` | Not a limit: the divisor for every token estimate, rounded up |

## Hard limits

These refuse. A refused `propose` exits 2; a refused file in the context is a
`check` error.

| Limit | Default | Key | When it is reached |
|---|---|---|---|
| File size | 1 MiB (1,048,576 bytes) | `max_file_bytes` | A context file over it is a `check` error (`is larger than the 1048576 byte limit`) and is not read; `read_file` and resources refuse it; `propose` refuses a working copy file or proposed file over it |
| Amendment size | 4 MiB (4,194,304 bytes) | `max_amendment_bytes` | `propose` refuses: `the amendment is N bytes, over the M byte limit` |
| Files in a context | 10,000 | `max_files` | Reading stops at the limit; `check` reports `the context holds more than N files; the rest were not read` |
| Proposals waiting at once | 20 | `max_waiting_proposals` | `propose` refuses: `N proposals are already waiting (limit M); a steward must decide some first` |
| Summary length | 512 KiB | Fixed | `propose` refuses: `the summary is N bytes, over the 524288 byte limit` |
| Proposal record and bases file | 1 MiB each | Fixed | `propose` refuses before publishing, so a reviewer's commands can always read what was written |
| Patch and readable summary | 4 times `max_amendment_bytes`, at least 1 MiB | Derived | `propose` refuses before publishing, for the same reason |
| Apply journal | 1 MiB | Fixed | `propose` and `apply` refuse a change whose journal would be larger, with advice to split it into smaller proposals |
| `crgp.toml` | 1 MiB | Fixed | A configuration error |
| `freshness_days`, `stall_days` | 0 to 36,500 | Fixed range | A configuration error |
| Every other limit | 1 or more | Fixed range | A configuration error |

Examples of the refusals:

```console
$ crgp propose --from ../work
crgp: working copy: ops/deployment.md is larger than the 1500 byte limit
```

```console
$ crgp propose --from ../work
crgp: 1 proposals are already waiting (limit 1); a steward must decide some first
```

These two were produced with `max_file_bytes = 1500` and
`max_waiting_proposals = 1`.

## Guidance the protocol gives without enforcing

| Guidance | Size | Where |
|---|---|---|
| Root rules files | About 60 lines, one screen | [Hosts](../about/hosts.md#root-rules-files) |
| Topic files | About 600 lines; split a longer file by subtopic | [Write topic files](../guides/write-topic-files.md#splitting-a-file) |
| Integration pointer sections in project files | 10 lines at most | [Project files](../guides/project-files.md#tools-that-add-instructions) |
| Audit frequency | At least quarterly | [Audit](../about/audit.md) |

`crgp` does not count lines in topic files; the task load budget catches a
file that has grown too large for its routing row.
