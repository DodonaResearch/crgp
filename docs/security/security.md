# Security

A CRGP context is instruction text that every agent follows, so whoever can
change it can change what every agent does. `crgp` is built around that fact:
agents can read and propose, only a steward can apply, and every apply is
checked, backed up and recoverable. This page sets out the threat model, the
trust boundary, what the MCP server can and cannot do, and the limits of what
`crgp` protects against.

## Threat model

| Threat | Example | How CRGP and `crgp` respond |
|---|---|---|
| **Injected instructions** | A session reads a web page or issue containing text written to make the agent change its own instructions | Agents cannot change the context; they can only propose. The steward sees the exact patch and summary before anything is applied |
| **Wrong facts that spread** | An agent records a mistaken procedure, and every later session follows it | Every change is reviewed; every file carries a verification date; the audit surfaces stale files |
| **Secret leakage** | A credential is pasted into a topic file and then read by every agent and copied to every machine | `crgp check` refuses lines that look like credentials; proposals that add one are flagged |
| **Path escape** | A tool call asks for `../../.ssh/id_ed25519`, or a symbolic link in the context points outside it | Every path is validated and every file is opened beneath a pinned folder handle without following links |
| **Terminal manipulation and hidden text** | A proposal summary contains escape sequences that rewrite what the steward sees, or a patch hides text behind zero-width or bidirectional characters | Every human-readable output escapes control characters and invisible Unicode; such characters in added lines or decoded frontmatter are flagged, and in paths refused. See [What the steward sees](#what-the-steward-sees) |
| **Metadata loss** | An apply rewrites a file that carried an access control list or a restrictive label, silently widening who can read it | `crgp` preserves mode, owner, group and SELinux label, and refuses files whose other metadata it would drop. See [File metadata](#file-metadata) |
| **Resource exhaustion** | A proposer or an MCP client sends huge files, many files, long queries or a flood of requests | Every size, count and queue is bounded. See [Limits](../reference/limits.md) |
| **Torn writes** | The machine loses power half way through an apply | Changes are staged, journalled and committed by rename; an interrupted apply is rolled back or recovered from verified backups |
| **Racing writers** | Someone edits a file while a proposal is being applied | Base hashes, a lock and a check of each target immediately before every change, in apply, rollback and recovery; see [Known limits](#known-limits) for what remains |
| **State confusion** | Two contexts configured with the same state folder, or a state folder copied to another machine | The state folder records the identity of its context root, and every decision refuses on a mismatch |

## The trust boundary

```mermaid
flowchart TB
    subgraph Trusted["Trusted: resolved once, normal filesystem semantics"]
        P["Folders above the context root<br/>(and above an external state folder)"]
    end
    subgraph Pinned["Pinned: opened beneath a held handle, links never followed"]
        R["Context root"]
        C["crgp.toml"]
        F["Index, orchestration file,<br/>topics, projects, archive"]
        S["State folder<br/>(inside the root or external)"]
    end
    P --> R
    R --> C
    R --> F
    R --> S
```

* **Above the root, you are trusted.** `crgp` resolves the path to the context
  root (and to an external state folder) once, following links with normal
  semantics, so system links such as `/tmp` and `/var` on macOS work. Whoever
  can change those folders can point `crgp` elsewhere.
* **From the root down, nothing is followed.** The root is opened once and
  held. A root that is itself a symbolic link is refused. `crgp.toml`, every
  context file and a state folder inside the context are opened beneath that
  handle, component by component, without following links.
* **The state folder is never context.** It is excluded by path and by the
  device and inode numbers of its folder, so it is skipped whatever name it is
  reached by. It may not be, contain or overlap the root, its root files or its
  scope folders; overlap is checked by path and by identity in both
  directions.
* **External state must be external.** An absolute `state` is resolved one
  component at a time from `/`, expanding at most 40 symbolic links, and is
  refused the moment the walk visits the root or any folder inside it, even if
  a later link leads back out.
* **The index and orchestration file are distinct.** A configuration that
  names the same file for both, by path, by case or through a hard link, is
  refused.

## What the MCP server can and cannot do

| The server can | The server cannot |
|---|---|
| List context files as resources and read them | Read anything outside the index, the orchestration file and the three scope folders |
| Route, search, check and audit | Follow a symbolic link, or read a file with more than one hard link |
| List proposals, with each summary's first line and up to 20 file names | Read the state folder as context |
| Write a new proposal folder to the state folder | Write, rename or delete any context file |
| | Apply, reject, sweep or recover a proposal |
| | Return the context root's or state folder's absolute path, or the proposing host's name |
| | Work on more than `mcp_concurrency` requests at once, or send a response over `max_response_bytes` |

`read_file` and `resources/read` validate every path before opening it. A
path that is empty, absolute, names a drive, contains `..`, a backslash, a NUL
byte, a line break or a control or invisible character, or lies outside the
context is refused with a message saying why.

`propose_amendment` validates every path the same way, refuses a file that
would collide by case with an existing one, enforces the size limits and
`max_files_per_proposal`, and publishes the proposal folder by staging it
under a temporary name and renaming it into place, so a reviewer never sees a
half-written proposal. Neither it nor `crgp propose` runs the stall sweep, so
a proposer cannot retire anyone else's proposal.

The server bounds its work: one permit per request from a pool of
`mcp_concurrency`, at most twice that many unanswered requests before it stops
reading, a cap on response size, and refusal of a request id that is already
outstanding. The details are in the
[MCP server reference](../reference/mcp-server.md#limits).

## What the steward sees

Everything a proposal supplies is treated as untrusted when it is shown to the
steward.

* **Escaping.** Every human-readable output that carries context or proposal
  text escapes control characters (including terminal escape sequences),
  every Unicode default-ignorable code point (bidirectional controls,
  zero-width characters, variation selectors, Hangul fillers, the tag block
  and the reserved default-ignorable range up to U+E0FFF), the remaining
  format characters, line and paragraph separators and the blank U+2800, as
  `\u{...}`. Error messages are escaped the same way.
* **A fixed frame.** `crgp review show` prints a fixed header naming the
  proposal, the files it touches and its flags, then the proposer's summary
  as an indented quote (each line prefixed `  > `, cut at 4,000 characters),
  then the patch, then `END OF PROPOSAL` and the flags again. A summary cannot
  pose as part of the header or forge the closing flags.
* **Flags.** A proposal is flagged `adds control or invisible characters` when
  an added line contains such a character, and
  `frontmatter holds control or invisible characters once its JSON is decoded`
  when a frontmatter value does once its JSON escapes are decoded. An emoji
  variation selector (U+FE0F) is escaped and flagged like any other.
* **Paths.** A path containing such a character, or a line break, is refused
  outright.

## File metadata

A CRGP context is plain Markdown, so `crgp` refuses to replace or restore a
file that carries metadata it does not reproduce:

* an access control list;
* any extended attribute other than the file's SELinux label
  (`security.selinux`) and the macOS `com.apple.provenance` marker;
* a setuid, setgid or sticky bit.

It also refuses to create or replace a file in a folder with a default access
control list, which a new file would inherit. On macOS an extended access
control list is detected with `acl_get_fd_np`; any failure to inspect it,
other than the documented "no ACL" and end-of-list results, also refuses, and
any extended ACL on the folder counts as inherited. These checks run in a
preflight before any backup, staging file or journal is written:

```console
$ crgp review apply 20261205-2212
crgp review: ops/hosting.md has extended attributes (user.note); crgp only replaces plain files, and nothing was written
```

```console
$ crgp review apply 20261205-2212
crgp review: ops/hosting.md has a setuid, setgid or sticky bit; crgp only replaces plain files, and nothing was written
```

A replaced or restored file keeps its original mode, owner, group and SELinux
label. The staging file stays private to `crgp` while it is written, then
takes the original owner and group (the apply is refused if that is not
permitted), mode and label, each verified by reading it back, before it is
renamed into place. If the label cannot be set or verified, the apply is
refused and its staging files are removed. On systems without SELinux the
label is absent and nothing extra happens. A file that an apply creates takes
the defaults of its folder: the umask for its mode, and the policy's default
label. Backups are written readable by their owner only.

## Path containment in detail

* Every component is opened with `openat` relative to a held folder handle,
  refusing symbolic links at each step.
* A file with more than one hard link is refused, because a hard link can make
  a file outside the context appear inside it.
* Files must be regular files, valid UTF-8 and within `max_file_bytes`.
* Immediately before each staged file is renamed into place, `crgp` checks
  again that the target's folder, identity, content, mode, owner, group, label
  and metadata are what the preflight saw, and that the staged copy still has
  the identity, permissions, label and content it was written with. It never
  replaces a file that another writer has created in the meantime. A mismatch
  stops the apply, which rolls back what it had already committed.
* `crgp init` creates the root and every file through a pinned handle without
  following links, and with `--force` still refuses a destination that is a
  symbolic link or has more than one hard link.

## Crash recovery

An apply moves through phases recorded in a journal in the state folder:

```mermaid
stateDiagram-v2
    direction LR
    [*] --> prepared: preflight passed, backups written, staging names journalled
    prepared --> committing: journal updated
    committing --> committed: every rename done
    committing --> rolledback: a write failed, rollback worked
    committing --> recover: a write failed, rollback failed, or power lost
    committed --> archived: record saved, proposal archived
    archived --> [*]: journal removed
    rolledback --> [*]: journal removed
    recover --> [*]: crgp review recover
```

* **Preflight first.** Size limits (as they stand when the apply runs) and
  file metadata are checked before any backup, staging file or journal is
  written.
* **Backups next.** Every file an apply will overwrite is copied to a new
  backup folder, and synced, before anything is staged.
* **Names before files.** The journal records the name of every staging file
  before that file is created, so an interruption at any point leaves nothing
  recovery cannot find.
* **Stage, then rename.** New content is written to a temporary file beside its
  target and renamed into place, so each file changes atomically.
* **Roll back on failure.** If a write fails, the rollback journals its own
  staging names, then undoes every change already made, checking each target
  again before it touches it, and the journal is removed.
* **Recover when rollback cannot finish.** If the rollback fails, or the
  process dies, the journal stays in the `committing` phase and every further
  decision is refused until `crgp review recover` runs.
* **Recovery never guesses.** The journal records each file's hash before and
  after the apply, with its mode, owner, group and label. Recovery restores a
  file only when it holds one of those two states, checks each backup against
  its recorded hash before using it, and immediately before each restore or
  removal checks the folder's identity and the target's identity, content,
  mode, owner, group, label and metadata against what it saw when it planned.
  For a restore it also checks the folder's inherited ACL and the copy it
  staged. Anything unexpected is reported for the steward, the file is left as
  it is and the journal is kept.
* **What can remain.** Recovery reverses only the journalled changes. Folders
  created for new files (which `check` ignores while they are empty) and
  backups, including any written just before an interrupted apply recorded its
  journal, can remain and are safe to remove by hand. `crgp` never deletes a
  backup.
* **The identity travels with the journal.** A journal written for another
  context is refused.

Recovery outcomes and messages are listed in
[Review amendments](../guides/review-amendments.md#crgp-review-recover).

## Secrets

* `crgp check` refuses any line in the context that matches common credential
  patterns: API keys in widely used formats, private key headers, and
  `password`, `secret`, `token` or `api_key` followed by a long value.
* A proposal whose added lines match is flagged `may contain a secret value:
  check before applying`.
* Detection is a pattern match. It catches the common mistakes and will miss a
  credential in an unusual format. The protocol's rule is the real control:
  record where a secret is kept, never its value.
* A proposal that held a secret has written it to the state folder. Reject it,
  remove the proposal folder, and rotate the credential.

## Known limits

These are the boundaries of what `crgp` protects against. State them to anyone
adopting it.

* **The governance boundary is the MCP tool surface.** The server offers no
  way to apply a proposal or write to the context. An agent that also has a
  shell or a file-writing tool, running as the same user, can edit context
  files directly or run `crgp review apply` itself. Close that path in the
  host: deny write access to the context folder and deny `crgp review` in the
  host's permission settings, or keep the context in a location the agent's
  user cannot write.
* **`crgp` does not authenticate stewards.** Anyone who can run
  `crgp review apply` against the state folder is acting as a steward.
  Restrict who can, with filesystem permissions.
* **No external editing during an apply or a recovery.** `crgp` serialises
  its own decisions with a lock and checks each target immediately before
  every change, but a change made by another writer in the short interval
  between that final check and the rename or removal cannot be detected. Do
  not edit the context, or synchronise it from another machine, while an
  apply or a recovery runs.
* **Durable storage.** The guarantees assume a filesystem where a rename
  within a folder is atomic and `fsync` on files and folders makes them
  durable. On storage that does not honour `fsync`, a power loss can lose
  recent changes.
* **Local filesystems only.** The state folder is locked with `flock`, which
  is advisory, and network filesystems such as NFS can be configured so that
  locks are local to each client. State shared over a network filesystem or a
  synced folder is not supported.
* **The record's `host` is self-reported.** It is the proposing machine's host
  name, unsigned. Proposals are not signed.
* **Trust above the root.** Links above the context root are followed once,
  by design. Protect those folders as you would the context.
* **Moving a context breaks its binding to the state folder.** A copied or
  restored context has a new root identity. Decide waiting proposals before
  moving one, and give the new copy a fresh state folder.
* **Unix-like systems only.** `crgp` relies on `openat`, `flock` and rename
  semantics, and does not build on other platforms.

## Reporting a vulnerability

Report security issues privately through the repository's security advisory
page on GitHub, and keep them out of public issues. Include the `crgp` version, your
platform and the steps to reproduce.

## Next steps

* [Amendments](../about/amendments.md#why-agents-propose-and-never-apply):
  why the boundary sits where it does.
* [Configuration](../reference/configuration.md#state): placing the state
  folder.
* [Multiple machines](../guides/multiple-machines.md): distribution and the
  local-filesystem requirement.
