# Configuration reference

A context root may hold `crgp.toml`. Every key is optional; a missing file or
a missing key takes the default. This is the complete file with every default,
as `crgp init` writes it:

```toml
index = "OPERATIONS.md"
orchestration = "ORCHESTRATE.md"
topics = "ops"
projects = "ops/projects"
archive = "ops/archive"
state = ".crgp"

[limits]
index_lines = 150
task_load_tokens = 10000
freshness_days = 90
chars_per_token = 4
stall_days = 3
max_file_bytes = 1048576
max_amendment_bytes = 4194304
max_files = 10000
max_waiting_proposals = 20

[text]
banned_chars = []
```

Unknown keys are an error, so a typo never passes silently:

```console
$ crgp check
crgp: configuration: TOML parse error at line 22, column 1
   |
22 | banned_chars = ["U+2014"]
   | ^^^^^^^^^^^^
unknown field `banned_chars`, expected one of `index_lines`, `task_load_tokens`, `freshness_days`, `chars_per_token`, `stall_days`, `max_file_bytes`, `max_amendment_bytes`, `max_files`, `max_waiting_proposals`
```

Here `banned_chars` was written under `[limits]` instead of `[text]`. Every
configuration error exits with code 2.

## Paths

| Key | Type | Default | Meaning |
|---|---|---|---|
| `index` | string | `"OPERATIONS.md"` | The routing index |
| `orchestration` | string | `"ORCHESTRATE.md"` | The orchestration file. Set to `""` for a context without one |
| `topics` | string | `"ops"` | The folder of topic files |
| `projects` | string | `"ops/projects"` | The folder of project files |
| `archive` | string | `"ops/archive"` | The folder of archive records |
| `state` | string | `".crgp"` | The state folder. See [state](#state) |

`index`, `orchestration`, `topics`, `projects` and `archive` are paths
relative to the context root. Each must:

* name a path inside the root (not empty and not `.`);
* be relative: no leading `/` or `~`, and no `\`;
* contain no empty, `.` or `..` parts.

A leading `./` and a trailing `/` are ignored. The projects and archive
folders may sit inside the topics folder, as they do by default.

```console
$ crgp check
crgp: configuration: topics must not contain empty, '.' or '..' parts: ../ops
```

### state

The state folder holds proposals, backups, the apply journal, the archive of
decided proposals, the lock and the context's identity. Its layout is in the
[proposal record reference](proposal-record.md#the-state-folder).

`state` may be:

* **relative**, such as `".crgp"`: a folder inside the context root. It may
  not be, contain or overlap the index, the orchestration file or the topics,
  projects or archive folders.
* **absolute**, or starting with `~`, such as `"~/.local/state/crgp/tablewise"`:
  a folder outside the context. It must lie genuinely outside: if it, or any
  link along it, reaches into the root, `crgp` refuses it and asks for a
  relative path instead:

```console
$ crgp check
crgp: configuration: state /home/alex/my-context/inner lies inside the context root; write it relative to the context root instead, such as ".crgp"
```

Overlap is checked by path and, in both directions, by the device and inode
numbers of every existing folder, so aliases on case-insensitive volumes are
caught too. The state folder must sit on a local filesystem; see
[Multiple machines](../guides/multiple-machines.md#the-local-filesystem-requirement).

An external state folder is opened once, together with the context, and used
through that handle for the rest of the command.

## [limits]

| Key | Type | Default | Allowed | Meaning |
|---|---|---|---|---|
| `index_lines` | integer | `150` | 1 or more | Lines the index may hold before `check` warns |
| `task_load_tokens` | integer | `10000` | 1 or more | The task load budget: the index plus one routing row's files |
| `freshness_days` | integer | `90` | 0 to 36,500 | Days after `last_verified` before a standing file is stale |
| `chars_per_token` | integer | `4` | 1 or more | Characters counted as one token when estimating load |
| `stall_days` | integer | `3` | 0 to 36,500 | Days a proposal may wait before it counts as stalled |
| `max_file_bytes` | integer | `1048576` | 1 or more | The largest file `crgp` reads or proposes (1 MiB) |
| `max_amendment_bytes` | integer | `4194304` | 1 or more | The largest total size of the files in one proposal (4 MiB) |
| `max_files` | integer | `10000` | 1 or more | The most files a context may hold |
| `max_waiting_proposals` | integer | `20` | 1 or more | The most proposals that may wait at once |

A value outside its range is an error:

```console
$ crgp check
crgp: configuration: limits.chars_per_token must be at least 1
```

```console
$ crgp check
crgp: configuration: limits.stall_days must be between 0 and 36500
```

What happens when each limit is reached is listed in [Limits](limits.md).

## [text]

| Key | Type | Default | Meaning |
|---|---|---|---|
| `banned_chars` | array of strings | `[]` | Characters that may not appear in any context file |

`banned_chars` is a per-context house rule. Write each character as a Unicode
code point, `U+` followed by hexadecimal (`u+` also works):

```toml
[text]
banned_chars = ["U+2013", "U+2014"]
```

This bans en and em dashes. `crgp check` reports each line that contains one,
and a proposal that adds one is flagged:

```console
$ crgp check
error    ORCHESTRATE.md:42: banned character U+2014
```

A value that is not a code point is a configuration error:

```console
$ crgp check
crgp: configuration: banned character "2014" must be written as a code point such as "U+2014"
```

## How crgp.toml is read

* `crgp.toml` is read from the context root through the same pinned folder
  handle every operation then uses. It is never read through a symbolic link.
* It must be valid UTF-8 and at most 1 MiB.
* The context root is found as described in the
  [CLI reference](cli.md#finding-the-context-root).

## Examples

A context kept in a repository's `docs/agents/` folder, with its own names:

```toml
index = "INDEX.md"
orchestration = "CONDUCT.md"
topics = "topics"
projects = "topics/projects"
archive = "topics/archive"
state = "~/.local/state/crgp/docs-agents"
```

A context with no orchestration file and a tighter budget:

```toml
orchestration = ""

[limits]
task_load_tokens = 6000
index_lines = 100
```
