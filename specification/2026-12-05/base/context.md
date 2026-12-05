# The context

A context is a folder of Markdown files. This page defines the context root, the
configuration that names the root files and scope folders, which files belong to the
context and which kind each has, the syntax of context paths, how an implementation
opens files without leaving the context, and where the state folder may sit. The rules
for the content of each file are in [Files](files.md).

## The context root

The context root is the folder that holds a context.

* Every context path **MUST** be interpreted relative to the context root.
* An implementation **MUST** open the context root once per operation and reach every
  context file through that open folder, as [Path containment](#path-containment)
  requires.
* A context root that is itself a symbolic link **MUST** be refused.

**Non-normative.** A context at a glance, with the default names:

```text
context/
  crgp.toml                                  implementation configuration
  OPERATIONS.md                              index
  ORCHESTRATE.md                             orchestration file
  ops/
    deployment.md                            topic
    hosting.md                               topic
    secrets-locations.md                     topic
    projects/
      README.md                              readme
      booking-api.md                         project
    archive/
      2026-10-14-postgres-16-upgrade.md      archive
  .crgp/                                     state folder
```

## Configuration

A context's layout is described by six names and a set of limits. The mechanism that
holds them is implementation-defined; an implementation **MUST** use the defaults below
for any name that is not configured.

| Name | Default | Meaning |
|---|---|---|
| `index` | `OPERATIONS.md` | Path of the index |
| `orchestration` | `ORCHESTRATE.md` | Path of the orchestration file, or empty for a context without one |
| `topics` | `ops` | Path of the topics folder |
| `projects` | `ops/projects` | Path of the projects folder |
| `archive` | `ops/archive` | Path of the archive folder |
| `state` | Implementation-defined | Location of the state folder; see [The state folder](#the-state-folder) |

* Every configured path other than `state` **MUST** be a context path as defined in
  [Context paths](#context-paths), and **MUST NOT** contain an empty, `.` or `..`
  segment after normalisation.
* The index and the orchestration file **MUST** be different files. An implementation
  **MUST** refuse a configuration that names the same file twice, whether by the same
  path, by paths that differ only in case, or by paths that reach the same file on disk.
* The projects folder and the archive folder **MAY** lie inside the topics folder, as
  the defaults do, or beside it.
* An implementation **MUST** reject a configuration it cannot parse, or one that sets a
  limit outside its permitted range, before it reads any context file.

The protocol also defines these limits, which a context **MAY** configure:

| Limit | Default | Meaning | Defined in |
|---|---|---|---|
| `index_lines` | 150 | The index line limit | [Routing](routing.md#the-index) |
| `task_load_tokens` | 10,000 | The load budget | [Routing](routing.md#task-load) |
| `chars_per_token` | 4 | The divisor of every token estimate | [Routing](routing.md#token-estimate) |
| `freshness_days` | 90 | The freshness window, in days | [Files](files.md#last_verified) |
| `stall_days` | 3 | The stall period, in days | [Amendments](amendments.md#the-stall-rule) |

`index_lines`, `task_load_tokens` and `chars_per_token` **MUST** be at least 1.
`freshness_days` and `stall_days` **MUST** lie between 0 and 36,500.

**Non-normative.** `crgp` reads its configuration from an optional `crgp.toml` in the
context root, through the same open root folder it uses for every other file. Every key
is optional. With the defaults written out:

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

[text]
banned_chars = []
```

`crgp` adds resource limits of its own under `[limits]`, listed in
[Resource limits](#resource-limits).

## Root files

The root files are the index and, when one is configured, the orchestration file.

* A context **MUST** have an index.
* A context **SHOULD** have an orchestration file. A context without one **MUST** still
  keep conduct apart from facts to conform at Level 1, as
  [Conformance](conformance.md#level-1-routed) requires.
* A configured root file that does not exist is a check error.
* Root files carry no frontmatter.

## Scope folders

The scope folders are the topics, projects and archive folders.

* A scope folder that does not exist is treated as empty.
* Scope folders **MUST** contain only the files their naming rules allow
  ([Files](files.md#naming)), the folders of other scope folders nested inside them, and
  conflict copies awaiting resolution.

## Scope

The **context files** of a context are:

1. the index;
2. the orchestration file, when one is configured;
3. every regular file beneath a scope folder, at any depth;

excluding the state folder and everything beneath it, whatever name it is reached by.

Every other file in the context root, such as an implementation's configuration file, a
`README.md` at the root, a repository instruction file template or a version control
folder, is outside the context. An implementation **MUST** ignore files outside the
context when validating, measuring, routing or offering the context to agents.

Every entry beneath a scope folder is subject to the rules of this specification. A
symbolic link, a file that is not a regular file, a folder in a place no naming rule
allows, and a file whose name breaks its naming rule are each check errors, as
[Validation](validation.md) lists.

## Classification

Every context path has at most one kind, decided by its location alone. An
implementation **MUST** classify a path by applying these tests in order and taking the
first that holds:

| Order | Test | Kind |
|---|---|---|
| 1 | The path equals the configured index path | `index` |
| 2 | The path equals the configured orchestration path | `orchestration` |
| 3 | The path lies beneath the archive folder | `archive` |
| 4 | The path equals the projects folder followed by `/README.md` | `readme` |
| 5 | The path lies beneath the projects folder | `project` |
| 6 | The path lies beneath the topics folder | `topic` |
| 7 | None of the above | Outside the context |

A path lies beneath a folder when it begins with the folder's path followed by `/`.

```mermaid
flowchart TD
    F["A context path"] --> Q1{"The index?"}
    Q1 -- yes --> K1["index"]
    Q1 -- no --> Q2{"The orchestration file?"}
    Q2 -- yes --> K2["orchestration"]
    Q2 -- no --> Q3{"Beneath the archive folder?"}
    Q3 -- yes --> K3["archive"]
    Q3 -- no --> Q4{"The projects folder's README.md?"}
    Q4 -- yes --> K4["readme"]
    Q4 -- no --> Q5{"Beneath the projects folder?"}
    Q5 -- yes --> K5["project"]
    Q5 -- no --> Q6{"Beneath the topics folder?"}
    Q6 -- yes --> K6["topic"]
    Q6 -- no --> K7["outside the context"]
```

The order makes the most specific folder win: with the defaults, `ops/archive/x.md` is an
archive record even though it also lies beneath `ops/`.

## Context paths

A context path names a file or folder relative to the context root.

```abnf
context-path = segment *( "/" segment )
segment      = 1*seg-char
seg-char     = %x01-2E / %x30-5B / %x5D-10FFFF
```

The grammar excludes the NUL character, `/` within a segment, and the backslash.

An implementation that accepts a path from any source, including an agent, a proposal, a
patch or a configuration value, **MUST** refuse it when:

* it is empty, or names no file after normalisation;
* it contains a NUL character or a backslash;
* it begins with `/` or `~`, or is otherwise absolute on the platform;
* its second character is `:`, which names a drive on some platforms;
* any segment is `..`.

An implementation **MAY** normalise a path by removing empty segments and `.` segments
before applying these rules, and **MAY** trim surrounding whitespace. After
normalisation, a path is compared with other paths byte for byte.

A path supplied through an agent interface that names a file outside the context **MUST**
be refused, even when the path is otherwise valid.

```json
[
  { "path": "ops/deployment.md", "result": "accepted" },
  { "path": "./ops/./deployment.md", "result": "accepted as ops/deployment.md" },
  { "path": "../secrets.txt", "result": "refused: contains .." },
  { "path": "/etc/passwd", "result": "refused: absolute" },
  { "path": "C:/notes.md", "result": "refused: names a drive" },
  { "path": "crgp.toml", "result": "refused: outside the context" }
]
```

## Path containment

Containment keeps every operation inside the context, whatever the files on disk say.

* **Relative paths.** Every path an implementation acts on **MUST** be a context path,
  relative to the context root.
* **No links below the root.** The context root and everything beneath it **MUST** be
  opened without following symbolic links. An implementation **MUST** open each path
  component relative to its already-open parent folder, refusing a symbolic link at
  every component. A symbolic link found anywhere in the context is a check error and
  **MUST NOT** be read through.
* **Trust above the root.** The folders above the context root are trusted. An
  implementation **MAY** resolve the path to the context root, including any symbolic
  links in its ancestors, once, with the platform's normal semantics, and then hold the
  root open for the rest of the operation.
* **No hard-linked files.** A file with more than one hard link **MUST NOT** be read as
  part of the context, replaced, or restored. A hard link can make a file outside the
  context appear inside it, so its presence is a check error.
* **No state through the context.** The state folder **MUST NOT** be read as part of the
  context. A state location given as an absolute path that reaches into the context root,
  directly or through any symbolic link, **MUST** be refused.
* **Case aliases.** On a filesystem that compares names without regard to case, two
  paths that differ only in case name the same file. An implementation **MUST** detect
  overlaps by file identity as well as by path, and **MUST** refuse to create a file whose
  path differs only in case from an existing entry in the same folder.

```mermaid
flowchart TB
    subgraph Trusted["Trusted: resolved once, with normal semantics"]
        P["Folders above the context root<br/>and above an external state folder"]
    end
    subgraph Pinned["Pinned: opened beneath a held folder, links never followed"]
        R["Context root"]
        CFG["Configuration file"]
        F["Root files and scope folders"]
        S["State folder, when inside the root"]
    end
    P --> R
    R --> CFG
    R --> F
    R --> S
```

The security rationale for each rule is in
[Security Considerations](../security.md#symbolic-links-hard-links-and-case-aliases).

## File requirements

Every context file **MUST** be:

* a regular file, with exactly one hard link;
* valid UTF-8;
* within the implementation's per-file size limit, if it has one.

A context file that breaks one of these is a check error, and an implementation **MUST
NOT** treat its content as part of the context. Implementations **MAY** enforce a
per-file byte limit; the protocol sets no line limit on any file other than the index.

## Conflict copies

A **conflict copy** is a file whose name contains the string `.conflict-`. Conflict
copies are written when two copies of a context have diverged, as the
[Distribution](../extensions/distribution.md#conflicts) extension describes, and they hold
text no steward has reviewed.

* An implementation **MUST** exclude every conflict copy from the context: it is never
  routed, listed as a resource, searched, measured or offered to an agent.
* An implementation that validates a context **SHOULD** report every conflict copy as a
  check error until a steward resolves it.
* A conflict copy **MUST NOT** satisfy any requirement of this specification, such as a
  routing row or an archive link.

## The state folder

The state folder holds an implementation's state for one context: proposals, backups,
journals and decided records. Its contents and layout are implementation-defined, and
its requirements are in [Applying amendments](applying.md#state). Its location is
constrained here.

* The state folder **MAY** lie inside the context root, given as a context path, or
  outside it, given as an absolute path.
* The state folder **MUST NOT** be, contain, or lie beneath the context root's root
  files or scope folders, and **MUST NOT** be or contain the context root.
* An implementation **MUST** check overlap both by path and by the identity of each
  existing folder on disk, in both directions, so that a symbolic link or a case alias
  cannot disguise an overlap.
* A state location given as an absolute path **MUST** lie outside the context root. An
  implementation **MUST** refuse it if resolving it visits the context root or any folder
  beneath it, even if a later link leads back out.
* A state folder inside the context **MUST** be reached through the open context root,
  without following links, like any other path beneath the root.
* The state folder **MUST** sit on a local filesystem.

**Non-normative.** `crgp` defaults to `.crgp` in the context root. An absolute `state`
is resolved one component at a time from `/`, expanding at most 40 symbolic links, and is
refused the moment the walk visits the root or any folder inside it.

## Resource limits

Implementations **MUST** bound the resources any single operation can consume, including
the size of a file read, the number of files read, the total bytes read into one view of
the context and the size of a proposal. The values are implementation-defined. A
context that exceeds a limit **MAY** be refused, and the refusal **MUST** name the limit.

**Non-normative.** The limits `crgp` applies, with their defaults:

| Key | Default | What it bounds |
|---|---|---|
| `max_file_bytes` | 1,048,576 | Each context file read or proposed |
| `max_files` | 10,000 | Files in the scope folders; reading stops at the limit and reports a check error |
| `max_context_bytes` | 67,108,864 | Total bytes read into one snapshot; a larger context is refused |
| `max_amendment_bytes` | 4,194,304 | The total size of one proposal |
| `max_waiting_proposals` | 20 | Proposals waiting at once |
| `max_search_results` | 200 | Search hits returned |
| `max_route_results` | 20 | Route matches returned |
| `mcp_concurrency` | 2 | MCP requests worked on at once, from 1 to 64 |
| `max_response_bytes` | 8,388,608 | The size of one MCP response |

`max_files` and `max_context_bytes` apply to the result of an apply as well as to the
live context, so an amendment that would cross either is refused before anything is
written.

## Snapshots

An operation that evaluates the whole context, such as a check, an audit, a routing
query or the evaluation of a proposal, **SHOULD** read every context file it uses once,
into a single view, and evaluate that view. An implementation **MAY** read a single file
directly when an operation needs only that file.
