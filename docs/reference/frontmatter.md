# Frontmatter reference

Topic, project, readme and archive files start with a frontmatter block. The
index and the orchestration file have none. This page gives the exact format,
every key and the rules for each kind of file. The keys are also published as
a JSON Schema, [`schema/2026-12-05/frontmatter.schema.json`](../../schema/2026-12-05/frontmatter.schema.json).

```markdown
---
title: "Booking API"
kind: "project"
purpose: "What the booking API does, how it is built and the decisions that shape it."
routes: ["booking", "reservation", "availability", "payments"]
last_verified: "2026-11-28"
repos: ["booking-api"]
---
```

## Format

* The file starts with a line holding exactly `---`, at the very first byte.
* The block ends at the next line holding exactly `---`.
* Each line between is one key, a colon, one space and a JSON value:
  `key: <JSON value>`.
* Keys are lower case letters and underscores.
* Each key appears once.
* Only a line feed ends a line. A file whose first line is `---` followed by
  a carriage return has no frontmatter block, and a carriage return before
  the line feed on any later line of the block is an error. A line separator
  (U+2028) or paragraph separator (U+2029) does not end a line.

Values are JSON, so strings are always in double quotes, lists use square
brackets and there is no multi-line syntax. Every tool, and every model, reads
the block the same way.

## Keys

| Key | Type | Topic | Project | Readme | Archive |
|---|---|---|---|---|---|
| [`title`](#title) | non-empty string | Required | Required | Required | Required |
| [`kind`](#kind) | string | `"topic"` | `"project"` | `"readme"` | `"archive"` |
| [`purpose`](#purpose) | non-empty string | Required | Required | Required | Required |
| [`routes`](#routes) | non-empty list of non-empty strings | Required | Required | Not allowed | Not allowed |
| [`last_verified`](#last_verified) | date string, `YYYY-MM-DD` | Required | Required | Required | Required |
| [`verified_note`](#verified_note) | non-empty string | Optional | Optional | Optional | Optional |
| [`repos`](#repos) | non-empty list of non-empty strings | Optional | Optional | Optional | Optional |

Any other key is an error.

### title

The file's subject, as a person would name it. Shown as the resource title
over MCP, weighted 2 by `crgp route` and matched by `crgp search`. For the
index and orchestration file, which have no frontmatter, the first level-one
heading serves as the title.

### kind

The file's kind. It must match the folder the file is in, which is what
decides the kind (see [The context](../about/context.md#files-and-kinds)). The
value makes the kind visible to anyone reading the file.

### purpose

One sentence saying what the file answers. Agents see it in resource listings
and use it to choose files without opening them. Weighted 1 by `crgp route`
and matched by `crgp search`.

### routes

The words a task would use when it needs this file: subjects, service names,
actions. Weighted 3 by `crgp route`, the highest weight, and matched by
`crgp search`. Required for topic and project files; readme and archive files
are reached by links and take none.

```json
["deploy", "release", "rollback", "pipeline", "CI", "hotfix"]
```

### last_verified

The date the whole file was last checked against the live system, as a quoted
`YYYY-MM-DD` string. It must be a real date, and it may not be in the future.
A topic, project or readme file older than `freshness_days` (90 by default)
draws a warning; archive records are exempt.

### verified_note

Optional. A note on what the last verification covered, for a partial or
unusual check:

```json
"Database section checked against the provider console after the October upgrade."
```

### repos

Optional. Repository names the file covers. Weighted 2 by `crgp route` and
matched by `crgp search`, so a task that names a repository finds its file.

## Errors

`crgp check` reports each problem with the file and, for format errors, the
line within the file:

| Message | Cause |
|---|---|
| `frontmatter: no frontmatter block` | The file does not start with `---` |
| `frontmatter: frontmatter block not closed` | No closing `---` line |
| `frontmatter: line N: a carriage return before the line feed is not allowed in frontmatter` | The block was saved with Windows line endings after its first line |
| `frontmatter: line N: expected 'key: <json value>'` | A line without `: `, or a key with capitals, digits or other characters |
| `frontmatter: line N: value for KEY is not a JSON value` | An unquoted string, a trailing comma, single quotes |
| `frontmatter: line N: duplicate key KEY` | A key given twice |
| `frontmatter: missing KEY` | A required key is absent |
| `frontmatter: unknown key KEY` | A key that is not allowed for this kind |
| `frontmatter: kind 'topic' but the folder says 'project'` | `kind` does not match the folder |
| `frontmatter: routes must be a non-empty list of strings` | `routes` (or `repos`) is empty, not a list, or holds a non-string or empty string |
| `frontmatter: title must be a non-empty string` | `title`, `purpose` or `verified_note` is empty, blank or not a string |
| `frontmatter: last_verified must be YYYY-MM-DD` | Not a quoted date in that form, or not a real date |
| `frontmatter: last_verified 2027-01-01 is in the future` | A date after today |

The most common mistake is an unquoted string:

```markdown
---
title: Monitoring
---
```

```text
error    ops/monitoring.md: frontmatter: line 2: value for title is not a JSON value
```

Quote it: `title: "Monitoring"`.

A file saved with Windows line endings throughout fails at the first line:

```text
error    ops/hosting.md: frontmatter: no frontmatter block
```

## Hidden characters in values

Values are JSON, so a string can carry a character as an escape, such as
`"\u200b"` for a zero-width space, that is invisible in the patch. A proposal
whose frontmatter values hold a control or invisible character, or a line
break, once their JSON is decoded is flagged
`frontmatter holds control or invisible characters once its JSON is decoded`,
so the steward sees it in `crgp review show`.

## Templates

Topic:

```markdown
---
title: "Subject"
kind: "topic"
purpose: "One sentence saying what this file answers."
routes: ["word", "another word"]
last_verified: "2026-12-05"
---
```

Project:

```markdown
---
title: "Project name"
kind: "project"
purpose: "What the project is and the decisions that shape it."
routes: ["project-name", "what it does"]
last_verified: "2026-12-05"
repos: ["project-name"]
---
```

Readme (the projects folder's `README.md`):

```markdown
---
title: "Project files"
kind: "readme"
purpose: "Index of per-project files. Load only the project you are working on."
last_verified: "2026-12-05"
---
```

Archive:

```markdown
---
title: "What happened"
kind: "archive"
purpose: "Record of what happened and when."
last_verified: "2026-12-05"
---
```
