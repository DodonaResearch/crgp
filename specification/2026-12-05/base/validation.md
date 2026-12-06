# Validation

Validation, the **check**, decides whether a context meets the rules of this
specification that a machine can test. It produces check errors, which mean the context
does not conform and which block every amendment, and check warnings, which are health
findings for the steward. This page lists every finding, how the check is run, and how
its results are reported.

## Requirements

* An implementation that validates a context **MUST** report every check error this page
  defines as **MUST**, and **SHOULD** report those defined as **SHOULD**.
* The check **MUST** be read-only: it **MUST NOT** change any context file or any state.
* The check **MUST** read the context as [The context](context.md) defines, honouring
  [path containment](context.md#path-containment) and excluding the state folder and
  conflict copies from the context.
* A context with no check errors is **valid**. Check warnings do not affect validity.
* Each finding **SHOULD** name the context path it concerns and, where a finding concerns
  one line, the line number, counted from 1.
* An implementation **MAY** offer a strict mode in which warnings are treated as errors,
  for use as a gate. Strict mode **MUST** be explicitly requested; the default check
  **MUST NOT** treat a warning as an error.
* The same check **MUST** be applied to the result of a proposal before it is applied
  ([Applying amendments](applying.md#apply)).

The current date, against which `last_verified` is compared, is the date where the check
runs. Which time zone defines it is implementation-defined.

## Check errors

### Files and names

| Finding | Rule |
|---|---|
| A file in a scope folder whose name breaks the naming rule for its kind, including a file that is not Markdown and a file in a subfolder no rule allows | **MUST** ([Files](files.md#naming)) |
| A configured root file that does not exist | **MUST** ([The context](context.md#root-files)) |
| A symbolic link anywhere in the context | **MUST** ([The context](context.md#path-containment)) |
| An entry that is neither a regular file nor a folder | **MUST** ([The context](context.md#file-requirements)) |
| A file with more than one hard link | **MUST** ([The context](context.md#path-containment)) |
| A file that is not valid UTF-8 | **MUST** ([The context](context.md#file-requirements)) |
| A file over the implementation's per-file size limit, or a file that cannot be read | **MUST** ([The context](context.md#file-requirements)) |
| More files in the scope folders than the implementation's file limit | **MUST**, when the implementation has such a limit ([The context](context.md#resource-limits)) |
| A conflict copy | **SHOULD** ([The context](context.md#conflict-copies)) |

### Frontmatter

These apply to topic files, project files, the readme and archive records.

| Finding | Rule |
|---|---|
| No frontmatter block at the first byte | **MUST** |
| A frontmatter block that is not closed | **MUST** |
| A line that is not a key, `": "` and a value, or a key with characters other than lowercase letters and underscores | **MUST** |
| A value that is not exactly one JSON value | **MUST** |
| A key that appears more than once | **MUST** |
| A required key that is missing for the file's kind | **MUST** |
| A key that is not allowed for the file's kind, including `routes` on the readme or an archive record | **MUST** |
| A `kind` that differs from the kind the file's location gives it | **MUST** |
| A `title`, `purpose` or `verified_note` that is not a non-blank string | **MUST** |
| A `routes` or `repos` that is not a non-empty list of non-empty strings | **MUST** |
| A `last_verified` that is not a `YYYY-MM-DD` string naming a real date | **MUST** |
| A `last_verified` later than the current date | **MUST** |

All of these are defined in [Files](files.md#frontmatter). Each **SHOULD** be reported
with the line within the file where the format permits.

### Routing and discoverability

| Finding | Rule |
|---|---|
| An index with no routing row | **MUST** ([Routing](routing.md#the-index)) |
| A topic file named in no routing row | **MUST** ([Files](files.md#discoverability)) |
| A project file neither listed in the index nor named in a routing row | **MUST** ([Files](files.md#discoverability)) |
| An archive record that no link in any context file resolves to | **MUST** ([Files](files.md#discoverability)) |
| A checked link whose target, within the context root, does not exist | **MUST** ([Files](files.md#links)) |

### Text

| Finding | Rule |
|---|---|
| A line containing a character the context bans | **MUST** ([Files](files.md#text-rules)) |
| A line that looks like a secret value | **SHOULD** ([Files](files.md#text-rules)) |

## Check warnings

| Finding | Rule |
|---|---|
| An index with more lines than `index_lines` | **MUST** be reported as a warning ([Routing](routing.md#the-index)) |
| A route whose task load exceeds `task_load_tokens`, reported once per route | **MUST** be reported as a warning ([Routing](routing.md#task-load)) |
| A standing file whose `last_verified` is more than `freshness_days` days old | **MUST** be reported as a warning ([Files](files.md#last_verified)) |

An implementation **MUST NOT** report any of these as a check error outside strict mode.
An implementation
**MAY** report further warnings of its own, and **MUST NOT** report further errors that
this specification does not define, except for limits of its own that it documents.

## Running the check

```mermaid
flowchart TD
    A["Open the context root"] --> B["Read the root files and walk the scope folders,<br/>without following links, skipping the state folder"]
    B --> C["File findings:<br/>names, links on disk, encoding, size, conflict copies"]
    C --> D["Per-file findings:<br/>frontmatter, banned characters, secrets, links"]
    D --> E["Parse the routing table from the index"]
    E --> F["Discoverability findings:<br/>routing rows, project listings, archive links"]
    F --> G["Measures and warnings:<br/>index size, task load, freshness"]
    G --> H["Report: errors, warnings, measures, limits"]
```

The order is non-normative, except that a file excluded by a file finding contributes
no content to later steps: a file that cannot be read has no frontmatter to check and
cannot satisfy a routing row.

## Reporting

An implementation **SHOULD** offer the check's result in a machine-readable form. The
form is implementation-defined.

**Non-normative.** `crgp check --json`, and the `check` tool of the
[MCP binding](../bindings/mcp.md#check), return:

```json
{
  "errors": [
    "ops/monitoring.md: no routing row in OPERATIONS.md"
  ],
  "warnings": [
    "ops/hosting.md: last verified 2026-07-30 (128 days ago, window 90)"
  ],
  "measures": {
    "index_lines": 61,
    "index_tokens": 742,
    "task_load_max_tokens": 1475,
    "task_load_max_route": "ops/monitoring.md + ops/deployment.md",
    "routes_over_budget": 0,
    "files": 9,
    "files_with_frontmatter": 7,
    "standing_files": 6,
    "stale_files": 1
  },
  "limits": {
    "index_lines": 150,
    "task_load_tokens": 10000,
    "freshness_days": 90,
    "chars_per_token": 4,
    "stall_days": 3
  }
}
```

`crgp` reports more limits than shown here; the list is abridged. The measures are
defined in [Audit](audit.md#computed-measures).
