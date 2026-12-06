# Security Considerations

A CRGP context is instruction text that every agent follows, so whoever can change it can
change what every agent does. The protocol is built around that fact: agents read and
propose, only a steward applies, and every apply is checked, backed up and recoverable.
This page sets out the threat model, the security properties the protocol provides, the
requirements that provide them, and the limits of what the protocol can protect against.
Every requirement here also appears, or is referenced, on the page that specifies the
behaviour it constrains.

## Assets

| Asset | Why it matters |
|---|---|
| **The context** | Every agent on every host follows it. A change to it is a change to every agent's behaviour. |
| **The state** | It holds proposals, which may contain anything a proposer wrote, and backups of the context. Its records decide what the steward sees and what an apply writes. |
| **The steward's decision** | It is the only path by which a proposal becomes instruction. |
| **Secrets** | Contexts record where secrets are kept. A secret value written into a context or a proposal is read by every agent and copied to every node. |
| **Files around the context** | An implementation that follows a link or a hard link could read or overwrite files far outside the context. |

## Threat model

| Adversary or event | Capability assumed | Example |
|---|---|---|
| **Injected instructions** | Writes text that an agent later reads: a web page, an issue, a file, a tool result | Text crafted to make an agent rewrite its own instructions or exfiltrate a secret through a proposal |
| **Misbehaving agent** | Full use of the agent interface; may be manipulated or simply wrong | An agent records a mistaken procedure, or proposes a change designed to mislead the steward |
| **Malicious proposal content** | Controls every byte of a proposal: paths, contents and summary | Escape sequences that rewrite what the steward's terminal shows; a summary that hides a removal; a diff built to exhaust the reviewer's tools |
| **Filesystem tricks** | Can create entries inside the context folder | A symbolic link from `ops/` to a private key; a hard link to a file outside the context; a name differing only in case |
| **Concurrent writer** | Edits context files while an apply runs | A person saving a file in an editor, or a synchronisation arriving mid-apply |
| **Crash and power loss** | Stops the implementation at any instruction | A power cut between replacing two files of one proposal |
| **Misconfiguration** | Sets configuration values | A state folder pointed at the context, or shared between two contexts or over a network |

The protocol assumes that the stewards, the implementation's binary and the folders
above the context root are trusted, and that the operating system enforces file
permissions.

## Security properties

1. **Reviewed change.** Nothing proposed through an agent interface reaches the context
   until a steward applies it, and a steward applies only what was reviewed: an apply is
   refused if any base has changed.
2. **Valid results.** An apply is refused if its result would have any check error.
3. **Containment.** No operation reads or writes outside the context through a path, a
   symbolic link, a hard link or a case alias.
4. **No silent loss.** An apply either completes, is rolled back, or is recorded for
   recovery; recovery never overwrites content it cannot account for; metadata is kept or
   the apply is refused.
5. **Bounded cost.** No input can make an implementation consume unbounded memory, disk
   or time.

## The agent interface

The governance boundary is the protocol's central control. An agent interface **MUST
NOT** offer apply, reject, sweep or recovery, and **MUST NOT** offer any operation that
writes a context file ([Applying amendments](base/applying.md#the-governance-boundary)).
An agent can therefore read and propose, and a proposal is the point where a person sees
what any injected text would have changed, before it reaches anyone else.

The boundary is drawn around the agent interface, and this specification cannot draw it
anywhere else:

* **General tools bypass it.** An agent that also has a shell or a file-writing tool,
  running as a user who can write the context or run the steward interface, can edit
  context files directly or take a decision itself. Hosts **SHOULD** keep agents' general
  tools away from the context and the state folder: deny write access to both, deny the
  steward interface in the host's permission settings, or run agents as a user that
  cannot write either. This specification cannot enforce that, and a context whose agents
  can write it directly has no governance boundary.
* **Stewards are not authenticated.** Anyone who can run the steward interface against
  the state is acting as a steward. Who may do so **SHOULD** be restricted with filesystem
  permissions.
* **Records are not signed.** A record's `host` is self-reported and unsigned. Proposals
  carry no proof of who drafted them.
* **Proposals are untrusted.** A steward **SHOULD** read the patch as well as the summary,
  since the summary is written by the proposer. An implementation **MUST NOT** apply a
  proposal automatically.

## Malicious proposals

Every byte of a proposal is controlled by its proposer. Implementations **MUST** treat
paths, contents and summaries as hostile.

* **Control characters.** A summary or content may carry terminal escape sequences, other
  control characters, or bidirectional formatting characters (U+200E, U+200F, U+202A to
  U+202E, U+2066 to U+2069) that change what the steward sees. An implementation **MUST**
  display every piece of proposal text to a steward with control characters other than
  line feed and tab, and bidirectional formatting characters, escaped. It **SHOULD** flag
  a proposal that adds such characters.
* **Oversized input.** An implementation **MUST** bound the size of each proposed file,
  of each proposal, and of each summary, and **MUST** refuse a proposal over a bound
  before writing anything. It **SHOULD** refuse a proposal whose artefacts would be larger
  than its own steward tools can read, so that a published proposal can always be
  reviewed.
* **Pathological diffs.** Computing a minimal diff can take time quadratic in the size of
  the input. An implementation **MUST** bound the work spent on a diff and **MAY** fall
  back to a single hunk that replaces the whole file
  ([Amendments](base/amendments.md#the-patch)).
* **Paths.** Every path in a proposal and in its patch **MUST** be validated as a
  [context path](base/context.md#context-paths) naming a context file, when the proposal
  is published and again when it is applied. The files the patch touches **MUST** be
  exactly the files the bases cover.
* **Case collisions.** A proposal **MUST NOT** create a file whose path differs only in
  case from an existing entry, which on some filesystems would replace it.
* **Hiding a removal.** The summary **SHOULD** name every removal, and an implementation
  **SHOULD** flag deletions independently of the summary, so that a removal is visible
  even when the summary omits it.
* **Results that fail the check.** Such a proposal is published and flagged, and its apply
  is refused, so an invalid change cannot reach the context.
* **Secrets.** A proposal that holds a secret value has written it to the state. The
  steward **SHOULD** reject it, remove the proposal from the state, and rotate the
  secret. An implementation **SHOULD** flag added lines that look like secret values.
* **Untrusted records.** An implementation **MUST** validate every record, bases file and
  recovery record it reads from the state, refuse one it cannot parse, and bound the size
  it reads, since the state may have been written by a proposer.

## Symbolic links, hard links and case aliases

* **Symbolic links.** Everything from the context root down **MUST** be opened without
  following symbolic links, one component at a time beneath an open folder
  ([The context](base/context.md#path-containment)). A link inside the context could
  otherwise expose a file outside it to every agent, or redirect an apply onto it.
* **Hard links.** A file with more than one hard link **MUST NOT** be read, replaced or
  restored. A hard link makes a file outside the context appear inside it, and replacing
  through it could change that outside file.
* **Case aliases.** On a filesystem that compares names without regard to case, distinct
  paths can name one file. Overlap between the state folder and the context **MUST** be
  checked by file identity as well as by path, in both directions, and a proposal **MUST
  NOT** create a case alias of an existing entry.
* **The state folder.** The state **MUST NOT** be read as context, whatever name it is
  reached by, so a proposal's content can never be offered to agents as instruction. An
  absolute state path that reaches into the context **MUST** be refused.
* **The configuration.** An implementation that reads configuration from the context root
  **SHOULD** read it through the same open root folder it uses for every other file.

## File metadata

The files of a context carry access policy in their mode, owner, group and labels. An
apply that rewrote a file with default metadata could silently widen who may read or
change it.

* An apply or restore **MUST** preserve mode, owner and group, and an existing mandatory
  access control label, or refuse
  ([Applying amendments](base/applying.md#file-metadata)).
* Files with access control lists, other extended attributes or setuid, setgid or sticky
  bits **MUST** be refused unless the implementation preserves that metadata exactly. An
  implementation **MUST NOT** silently drop metadata.
* New content **MUST NOT** be readable by anyone the original's permissions exclude while
  it is being written.
* Refusals for metadata **MUST** happen before any backup, staging file or recovery record
  is written.

## Crash and power loss

* Before changing the context, an apply **MUST** write and make durable a backup of every
  file it will replace or delete, and a record sufficient to complete or reverse it.
* Each file **MUST** change atomically, so that it holds its old or its new content in
  full at every moment.
* After an interruption, an implementation **MUST NOT** take a further decision until the
  interrupted one has been completed, reversed, or reported for recovery
  ([Applying amendments](base/applying.md#recovery)).
* Recovery **MUST** verify each backup against its recorded digest before restoring it.
* These guarantees rest on a local filesystem on which a rename within a folder is atomic
  and synchronising files and folders makes them durable. Storage that does not honour
  synchronisation can lose recent changes in a power loss; the state **MUST** be on a
  local filesystem.

## Concurrent writers

Concurrent writers are out of scope: the protocol does not make an apply atomic with
writers outside the implementation. They are detected and stopped.

* An implementation **MUST** serialise its own decisions.
* Immediately before each change it makes, it **MUST** verify that the target and its
  folder are still what it planned against, and on any mismatch **MUST** leave the file as
  it is, keep its record and report a conflict
  ([Applying amendments](base/applying.md#concurrent-writers)).
* A change made between the final verification and the rename cannot be detected.
  Stewards **MUST NOT** edit or synchronise the context while an apply or a recovery runs.
* Bases make edits between proposal and apply safe: any change to a file a proposal
  touches makes the apply refuse.

## Trust above the root

The folders above the context root, and above an external state folder, are trusted. An
implementation **MAY** resolve links there once, with normal semantics, so that system
links such as a temporary folder that is itself a link keep working. Whoever can change
those folders can point an implementation at a different context or state, so they
**SHOULD** be protected as the context is. A context root that is itself a symbolic link
**MUST** be refused.

## State binding

* State **MUST** belong to one context and record its identity, and every decision and
  recovery **MUST** be refused when the context opened does not match
  ([Applying amendments](base/applying.md#state)). Two contexts can then never share state,
  and a state folder copied to another machine or restored from a backup cannot take
  decisions against the wrong files.
* A recorded identity that cannot be read **MUST NOT** be overwritten.
* State **MUST** be on a local filesystem. Advisory locks may be local to each client on a
  network filesystem, and a synchronised folder offers no lock at all.
* Under the [Distribution](extensions/distribution.md#state) extension, the state is never
  synchronised: each node keeps its own.

## Secrets

* A context **MUST NOT** contain a secret value; it records where a secret is kept
  ([Files](base/files.md#text-rules)).
* An implementation **SHOULD** report lines that look like secret values as check errors
  and flag proposals that add them. Detection is a pattern match: it catches common
  mistakes and misses credentials in unusual formats. The rule itself is the control.
* Capture, where offered, **MUST** redact anything that looks like a secret before writing
  a note ([Amendments](base/amendments.md#capture)).
* Backups and conflict copies are held to the same standard as the context.

## Denial of service

* An implementation **MUST** bound file sizes, file counts, the bytes read into one view of
  the context, proposal sizes, summary lengths, the size of records it reads, query
  lengths and result counts ([The context](base/context.md#resource-limits)).
* An MCP server **MUST** bound concurrent work, unanswered requests and response size, and
  **MUST** refuse a request that reuses the id of an outstanding request
  ([MCP binding](bindings/mcp.md#limits)).
* An implementation **SHOULD** cap the number of waiting proposals, so that a proposer
  cannot fill the state ([Amendments](base/amendments.md#waiting-proposals)).

## Extensions

* **Distribution.** A node that can write to another node's copy of the context can change
  what agents there follow. Synchronisation **SHOULD** be initiated by one node, over an
  authenticated channel, and conflict copies **MUST** be excluded from the context until a
  steward resolves them ([Distribution](extensions/distribution.md)).
* **Integrations.** An integration's instructions are instruction text. A steward
  **SHOULD** review them on installation and on every version change
  ([Integrations](extensions/integrations.md#review)).
* **Shared Skills.** A skill is instruction text loaded on demand, and a skill linked from
  a repository changes when the repository does. Skill sources **SHOULD** be reviewed like
  any other instruction text.

## Summary of requirements

| Area | Requirement | Level |
|---|---|---|
| Agent interface | No apply, reject, sweep, recovery or context write | **MUST** |
| Agent interface | Keep agents' general tools away from the context and state | **SHOULD** (hosts) |
| Display | Escape control and bidirectional characters in proposal text shown to stewards | **MUST** |
| Input | Bound file, proposal and summary sizes; refuse before writing | **MUST** |
| Diffs | Bound diff work | **MUST** |
| Paths | Validate every path; open below the root without following links | **MUST** |
| Hard links | Refuse files with more than one link | **MUST** |
| Case | Detect overlap by identity; refuse case-alias creation | **MUST** |
| Metadata | Preserve mode, owner, group and label, or refuse; never drop silently | **MUST** |
| Durability | Back up and record before writing; atomic per file; recoverable | **MUST** |
| Concurrency | Serialise decisions; verify before each change; stop on mismatch | **MUST** |
| State | Bound to one context; local filesystem; never read as context | **MUST** |
| Secrets | Never in a context; detect and flag | **MUST**, **SHOULD** |
