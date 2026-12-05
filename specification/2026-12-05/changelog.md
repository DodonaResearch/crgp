# Key changes

This page lists the changes in each version of the CRGP specification. Version
2026-12-05 is the first published version. Because earlier drafts circulated, this page
also records what changed between those drafts and the published text, so that anyone
who built against a draft can see what to revise.

## 2026-12-05

The initial version of the specification. It defines:

* the base protocol: the context, files and their frontmatter, routing, validation,
  amendments, applying amendments, the audit, hosts and enforcement, and conformance;
* the [MCP binding](bindings/mcp.md);
* the [Distribution](extensions/distribution.md), [Integrations](extensions/integrations.md)
  and [Shared Skills](extensions/shared-skills.md) extensions;
* two JSON Schemas: the proposal record and the frontmatter.

## Changes from the drafts

### Files and the context

1. **Topic file header.** The draft header of `Purpose:` and `Last verified:` lines is
   replaced by a frontmatter block, one `key: <JSON value>` per line, with `title`,
   `kind`, `purpose`, `routes` and `last_verified`, and optional `verified_note` and
   `repos` ([Files](base/files.md#frontmatter)). A new
   [frontmatter.schema.json](../../schema/2026-12-05/frontmatter.schema.json) is published.
2. **Kinds.** Files have kinds decided by location: index, orchestration, topic, project,
   readme and archive. The `readme` kind, the projects folder's `README.md`, is defined.
3. **Index size.** The index **SHOULD** stay within a configured line limit, 150 lines by
   default, in place of the draft's "about 200 lines".
4. **Topic length.** The draft's 600-line guidance is removed. A topic file **SHOULD** keep
   each routed task within the load budget, and implementations **MAY** enforce a per-file
   byte limit.
5. **Discoverability.** Every topic file **MUST** be named in a routing row, and every
   project file **MUST** be named in the index, listed in backticks or in a routing row.
   The draft required the index to list every topic file.
6. **Archive.** An archive record **MUST** be linked from at least one context file, and its
   name **MUST** contain a `YYYY-MM-DD` date.
7. **Naming.** Lowercase hyphenated `.md` names, no subfolders under the topics folder, and
   Markdown only in scope folders, are requirements. File and folder names were
   previously at the implementor's choice.
8. **Conflict copies.** A file whose name contains `.conflict-` **MUST** be excluded from
   the context and **SHOULD** be reported as a check error.
9. **Default names.** The defaults are `OPERATIONS.md` for the index, `ORCHESTRATE.md` for
   the orchestration file, and `ops/`, `ops/projects/` and `ops/archive/` for the scope
   folders, all configurable. The standard header line is "Part of the context.", in place
   of "Part of the operations guide.".
10. **Path containment and file metadata** are specified for the first time
    ([The context](base/context.md#path-containment),
    [Applying amendments](base/applying.md#file-metadata)).

### Routing

11. **The routing table.** The exact parsing rules are specified: any Markdown table in the
    index whose rows name context files, links in any column, plain `.md` paths after the
    first column, and several tables combined ([Routing](base/routing.md#the-routing-table)).
12. **Task load.** Defined per routing row as the index plus every file the row names,
    with tokens estimated as characters divided by `chars_per_token` (default 4), rounded
    up. The draft estimated bytes divided by four. The budget defaults to 10,000 tokens,
    and exceeding it is a warning, never an error.

### Amendments

13. **Capture** is **OPTIONAL**. The record fields only capture fills, `covers_until`,
    `notes` and `drift`, are optional: `covers_until` is no longer required by the proposal
    schema.
14. **Summary.** A proposal **MUST** carry a non-empty summary (the schema now requires at
    least one character) and **SHOULD** name every removal.
15. **Waiting proposals.** At most one **SHOULD** wait. Implementations **MAY** queue more,
    up to a configured cap, and **MUST** flag each extra one.
16. **Stall.** A proposal binds to the content hash of every base file it touches, and can
    no longer be applied as reviewed when any base changes. A stalled proposal that no
    longer applies is superseded by a steward-side sweep, never from the agent interface.
    The draft superseded it "automatically".
17. **Apply.** An implementation **MUST** refuse a proposal whose result would have check
    errors or whose bases have changed, **MUST** back up before writing, and **MUST** be able
    to recover or report an interrupted apply. Recovery, concurrent writers and state are
    specified ([Applying amendments](base/applying.md)).
18. **Proposal storage.** The record schema is normative; the layout of the state folder is
    implementation-defined.
19. **The governance boundary.** An agent interface **MUST NOT** offer apply, reject or
    sweep.

### Audit and conformance

20. **Audit.** Measures are split into computed measures (index size, index load, task
    load, routes over budget, freshness, file count, waiting proposals, stalled proposals,
    check errors) and steward checks made by hand (project substance, alias purity, host
    parity, shared memory, skill parity). The Governed level requires the computed ones.
21. **Freshness** applies to topic, project and readme files; archive records are exempt;
    the window defaults to 90 days; a lapse is a warning, never an error.
22. **Hosts.** Root rules files, alias files, `AGENTS.md` and hooks are conformance
    requirements that a steward checks by hand, and tools **MAY** check.
23. **Level 1** now requires a valid context, meaning one with no check errors.

### Bindings and extensions

24. **MCP binding.** A normative binding onto the Model Context Protocol is added:
    resources, seven tools with input schemas, two prompts, error behaviour and limits.
25. **Integrations marker.** The HTML comment version marker is replaced by a heading of
    the form `## <Integration name> integration` followed by a first line
    `Integration version: <n>`, with procedures to find, update and remove the section.
26. **Distribution.** Each node keeps its own state, and a proposal is decided on the node
    that holds it. The draft shared proposal records between nodes.
27. **Shared Skills.** The extension page is renamed from `skills.md` to `shared-skills.md`.

### Structure

28. The drafts' `base.md`, `routing.md`, `governance.md` and `audit.md` are replaced by
    the pages under `base/`, and a [Security Considerations](security.md) page and a
    [schema reference](schema.md) are added.
