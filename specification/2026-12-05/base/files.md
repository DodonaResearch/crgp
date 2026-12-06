# Files

Every context file has a kind, a name that follows the rule for its kind, and, except
for the index and the orchestration file, a frontmatter block that describes it. This
page defines the kinds, the naming rules, the frontmatter format and its keys, the
conventions for the body, links between files, and the rules that make every file
discoverable. [Validation](validation.md) lists the check error or warning each rule
produces.

## Kinds

| Kind | Location (defaults) | Frontmatter | Holds |
|---|---|---|---|
| `index` | `OPERATIONS.md` | None | Orientation and the routing table |
| `orchestration` | `ORCHESTRATE.md` | None | Conduct: who leads, handing work over, standing process rules |
| `topic` | `ops/<name>.md` | Required | Facts about one subject |
| `project` | `ops/projects/<name>.md` | Required | Shared context for one project |
| `readme` | `ops/projects/README.md` | Required | The index of project files |
| `archive` | `ops/archive/<name with a date>.md` | Required | A dated record kept for reference |

The kind of a file is decided by its location, as
[The context](context.md#classification) defines. The `kind` frontmatter key restates it
so that a reader of the file alone can see it.

### Topic files

A topic file holds the facts about one subject: how something in the estate is built,
where it runs, how it is operated, who may change it. Topic files are the main body of a
context and the files routing rows name.

* A topic file **SHOULD** cover one subject. When a subject outgrows one file, it
  **SHOULD** be split into sibling files with a shared prefix, such as `hosting.md` and
  `hosting-database.md`, each with its own routing row.
* A topic file **SHOULD** keep each task routed to it within the load budget
  ([Routing](routing.md#task-load)). The protocol sets no line limit on a topic file.
* A topic file records where a secret is kept and **MUST NOT** contain its value.

### Project files

A project file holds the context for one project that tasks outside its repository need:
what the project is, where it runs, and the decisions that shape it. It complements the
project's repository instruction file, which holds how to build, test and work in the
code ([Hosts and enforcement](hosts.md#repository-instruction-files)). Neither repeats the
other.

### The readme

The readme is the file named `README.md` directly in the projects folder. It indexes the
project files: one line per project, saying what each is and when to open it. It is a
standing file, so it carries frontmatter and a verification date, and it is reached
through the index, usually by a routing row such as "One project in depth". It takes no
`routes` key.

### Archive records

An archive record is a dated record kept for reference: a completed audit, a migration, a
one-off qualification run, an incident write-up, a superseded procedure.

* When a record stops being a standing fact, it **SHOULD** move to the archive, with a
  one-line link from the topic file that held it.
* Archive records are exempt from freshness: their facts are history and are not
  expected to stay true.
* Hosts open archive records only when a task needs the history.

## Naming

Names are part of the contract. A file's name tells an implementation its kind and keeps
the context navigable by people and agents alike.

* Every file in a scope folder **MUST** be a Markdown file whose name ends in `.md`.
* A topic file **MUST** sit directly in the topics folder. Subfolders of the topics
  folder are not allowed, other than the projects and archive folders when they are
  configured there.
* A project file and the readme **MUST** sit directly in the projects folder. An archive
  record **MUST** sit directly in the archive folder.
* Names **MUST** follow the rule for their kind:

| Kind | File name pattern | Example |
|---|---|---|
| `topic` | `^[a-z0-9]+(-[a-z0-9]+)*\.md$` | `secrets-locations.md` |
| `project` | `^[a-z0-9]+(-[a-z0-9]+)*\.md$` | `booking-api.md` |
| `readme` | `^README\.md$` | `README.md` |
| `archive` | `^[a-z0-9-]*[0-9]{4}-[0-9]{2}-[0-9]{2}[a-z0-9-]*\.md$` | `2026-10-14-postgres-16-upgrade.md` |

The pattern applies to the file name; the folder is fixed by the rules above. Expressed
on the full context path with the default folders, the topic rule is
`^ops/[a-z0-9]+(-[a-z0-9]+)*\.md$`.

* The date in an archive record's name **SHOULD** be the date of the event the record
  describes, and **SHOULD** be a real calendar date.
* A name that contains `.conflict-` is a conflict copy, governed by
  [The context](context.md#conflict-copies) whatever its other characters.

| Path | Result |
|---|---|
| `ops/secrets-locations.md` | A valid topic file |
| `ops/Old_Notes.md` | Refused: capitals and an underscore |
| `ops/notes.txt` | Refused: not Markdown |
| `ops/infra/dns.md` | Refused: a subfolder of the topics folder |
| `ops/projects/BookingAPI.md` | Refused: capitals |
| `ops/archive/postgres-upgrade.md` | Refused: no date |
| `ops/hosting.md.conflict-buildbox-2026-12-05` | A conflict copy: excluded and reported |

## Frontmatter

Topic files, project files, the readme and archive records begin with a frontmatter
block. The index and the orchestration file have none.

```markdown
---
title: "Hosting and environments"
kind: "topic"
purpose: "Where each Tablewise environment runs, the database, DNS and who may change them."
routes: ["environment", "server", "staging", "production", "database", "DNS"]
last_verified: "2026-12-01"
verified_note: "Database section checked against the provider console after the October upgrade."
---
```

### Format

```abnf
frontmatter = delimiter *field-line delimiter
delimiter   = "---" LF
field-line  = key ": " json-text LF
key         = 1*( %x61-7A / "_" )
json-text   = 1*( %x01-09 / %x0B-10FFFF )
LF          = %x0A
```

* The block **MUST** begin at the first byte of the file with a line holding exactly
  `---`, terminated by a line feed.
* The block ends at the first subsequent line holding exactly `---`, terminated by a
  line feed. A file with no such line has an unclosed block, which is a check error.
* Each line between the delimiters **MUST** consist of a key, a colon, one space, and a
  JSON text. The line is split at the first occurrence of `": "`.
* A key **MUST** consist only of lowercase ASCII letters and underscores, and **MUST NOT**
  appear more than once in a block.
* The JSON text **MUST** be exactly one JSON value as defined by RFC 8259, optionally
  surrounded by JSON whitespace. Strings are always in double quotes and lists use square
  brackets; there is no multi-line value.
* Lines **MUST** end with a line feed alone. An implementation **MUST NOT** recognise a
  block whose opening line ends with a carriage return and line feed.
* The parsed block is a JSON object mapping each key to its value. That object **MUST**
  be valid against [frontmatter.schema.json](../../../schema/2026-12-05/frontmatter.schema.json),
  and **MUST** also meet the rules for each key below that a schema cannot express.

Values are JSON so that every tool and every model reads the block the same way, with no
dialect to guess.

### Keys

| Key | Type | Topic | Project | Readme | Archive |
|---|---|---|---|---|---|
| `title` | Non-blank string | Required | Required | Required | Required |
| `kind` | String, the file's kind | `"topic"` | `"project"` | `"readme"` | `"archive"` |
| `purpose` | Non-blank string | Required | Required | Required | Required |
| `routes` | Non-empty list of non-empty strings | Required | Required | Not allowed | Not allowed |
| `last_verified` | Date string, `YYYY-MM-DD` | Required | Required | Required | Required |
| `verified_note` | Non-blank string | Optional | Optional | Optional | Optional |
| `repos` | Non-empty list of non-empty strings | Optional | Optional | Optional | Optional |

Any other key is a check error. A string is non-blank when it contains at least one
character other than whitespace.

### title

The file's subject, as a person would name it. Agents see it in resource listings, and
routing assistance weighs it. The body **SHOULD** begin with a level-one heading that
matches it.

### kind

The file's kind. It **MUST** equal the kind the file's location gives it.

### purpose

One sentence saying what the file answers. Agents use it to choose a file without opening
it, so it **SHOULD** name the questions the file settles.

### routes

The words a task would use when it needs this file: subjects, service names, actions,
and the synonyms people actually use. Required for topic and project files, which are
routed; the readme and archive records are reached by links and take none.

```json
["deploy", "release", "rollback", "pipeline", "CI", "hotfix"]
```

### last_verified

The date on which the whole file was last checked against the estate it describes.

* The value **MUST** be a string of the form `YYYY-MM-DD` naming a real calendar date.
* The date **MUST NOT** be later than the current date where the check runs.
* A file **SHOULD** have its `last_verified` updated only after the whole file has been
  checked. A fresh date on unchecked facts misleads every reader.
* A standing file whose `last_verified` is more than `freshness_days` days before the
  current date (90 by default) is **stale**. Staleness is a check warning and **MUST
  NOT** be a check error. Archive records are exempt.

### verified_note

What the last verification covered, for a partial or unusual check. A section of a file
**MAY** also record its own verification date in its body where it differs from the
file's.

### repos

The names of the repositories the file covers, so that a task naming a repository finds
its file.

## The body

After the frontmatter comes ordinary Markdown.

* A topic file, project file, readme or archive record **SHOULD** begin its body with a
  level-one heading matching its `title`.
* It **SHOULD** follow the heading with the standard header line, which ties the file
  back to the index:

```markdown
Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).
```

* The index and the orchestration file **SHOULD** begin with a level-one heading, which
  serves as their title.
* Headings **SHOULD** name what a section answers, such as `## Rolling back`, because
  search and routing assistance match headings.
* A file records where a secret is kept (the name of the secret store, the entry and who
  can read it) and never the secret itself, as [Text rules](#text-rules) requires.

A complete topic file:

```markdown
---
title: "Deployment"
kind: "topic"
purpose: "How Tablewise services are built, released and rolled back, and who approves a release."
routes: ["deploy", "release", "rollback", "pipeline", "CI", "hotfix"]
last_verified: "2026-11-28"
---

# Deployment

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

## Releasing to production

1. Tag the commit on `main` as `vYYYY.MM.DD.N`.
2. The tag runs the release job, which promotes the staging image to production.
3. The release job waits for one approval from an engineer on the release rota.

## Rolling back

Re-run the release job for the previous tag. Rolling back takes about ten minutes.
```

## Links

A **link** is a Markdown inline link, matched in a file's text by the pattern
`\]\(([^)\s]+)\)`, whose captured group is the link's target.

A target is **checked** unless it:

* begins with a URI scheme, matched by `^[a-z]+:`;
* begins with `#`, which refers to the same file;
* begins with `/` or `~`.

A checked target is resolved as follows:

1. Remove everything from the first `#`.
2. If nothing remains, the target names the folder containing the file.
3. Otherwise, join the remainder to the folder containing the file and normalise it
   lexically: remove empty and `.` segments, and let each `..` segment remove the
   segment before it.
4. If a `..` segment would leave the context root, the target lies outside the context
   and is not checked.

A checked target that stays within the context root **MUST** name an existing file or
folder beneath the root. A link to anything else is a broken link, which is a check
error. Links to web addresses, absolute paths and same-file anchors are not checked.

## Discoverability

Every file in the context must be reachable by an agent that starts at the index.

* Every topic file **MUST** be named in at least one routing row of the index
  ([Routing](routing.md#the-routing-table)).
* Every project file **MUST** be named in the index, either listed, meaning that the
  index contains the file's name without `.md` enclosed in backticks, such as
  `` `booking-api` ``, or named in a routing row.
* Every archive record **MUST** be the resolved target of a link in at least one context
  file.

An unrouted topic, an unlisted project or an unlinked archive record is a check error.

```markdown
## Project files

Project files live in `ops/projects/`: `booking-api`.

## Archive

Records so far:
[PostgreSQL 16 upgrade, October 2026](ops/archive/2026-10-14-postgres-16-upgrade.md).
```

## Text rules

* **Secrets.** A context file **MUST NOT** contain a secret value. An implementation that
  validates a context **SHOULD** report each line that looks like a secret value as a
  check error. The detection patterns are implementation-defined; detection is a backstop
  and the rule itself is the control.
* **Banned characters.** A context **MAY** ban characters as a house rule, configured as
  a list of Unicode code points written `U+XXXX`. Each line that contains a banned
  character is a check error.

**Non-normative.** `crgp` reports as a likely secret any line matching common credential
formats (API keys in widely used formats, private key headers, and `password`, `secret`,
`token` or `api_key` followed by a long value). A context that bans en and em dashes
configures:

```toml
[text]
banned_chars = ["U+2013", "U+2014"]
```
