# The context

A context is a folder of Markdown files with a small set of naming and
frontmatter rules. Those rules are what let `crgp` route tasks, measure load
and check every change. This page describes the files, how each is classified
and what each must contain.

## A context at a glance

This is the [example context](../examples/README.md) that ships with these
docs:

```text
context/
  crgp.toml                                  configuration
  OPERATIONS.md                              routing index
  ORCHESTRATE.md                             orchestration file
  ops/
    deployment.md                            topic
    hosting.md                               topic
    monitoring.md                            topic
    secrets-locations.md                     topic
    projects/
      README.md                              readme
      booking-api.md                         project
    archive/
      2026-10-14-postgres-16-upgrade.md      archive
  .crgp/                                     state folder, created on first proposal
```

Each repository the context serves carries its own `AGENTS.md`. Project files
live with their code; see [Project files](../guides/project-files.md).

## Files and kinds

Every file `crgp` reads has a kind, decided by where it sits. The folder names
are configurable in [`crgp.toml`](../reference/configuration.md); the defaults
are shown here.

| Kind | Where | Frontmatter | Purpose |
|---|---|---|---|
| `index` | `OPERATIONS.md` | None | Orientation and the routing table |
| `orchestration` | `ORCHESTRATE.md` | None | How agents work: who leads, handing work over, standing rules |
| `topic` | `ops/<name>.md` | Required | Facts about one subject |
| `readme` | `ops/projects/README.md` | Required | The index of project files |
| `project` | `ops/projects/<name>.md` | Required | Shared context for one project |
| `archive` | `ops/archive/<name with a date>.md` | Required | A dated record kept for reference |

`crgp` decides a file's kind in this order, so the more specific folder wins:

```mermaid
flowchart TD
    F["A path inside the context root"] --> Q1{"Is it the index?"}
    Q1 -- yes --> K1["index"]
    Q1 -- no --> Q2{"Is it the orchestration file?"}
    Q2 -- yes --> K2["orchestration"]
    Q2 -- no --> Q3{"Under the archive folder?"}
    Q3 -- yes --> K3["archive"]
    Q3 -- no --> Q4{"The projects folder's README.md?"}
    Q4 -- yes --> K4["readme"]
    Q4 -- no --> Q5{"Under the projects folder?"}
    Q5 -- yes --> K5["project"]
    Q5 -- no --> Q6{"Under the topics folder?"}
    Q6 -- yes --> K6["topic"]
    Q6 -- no --> K7["outside the context: ignored"]
```

Anything outside the index, the orchestration file and the three folders is
ignored: `crgp.toml`, a `README.md` at the root, an `AGENTS.md` template, a
`.git` folder. The state folder is never read as part of the context, whatever
name it is reached by.

## Naming

Names are part of the contract. `crgp check` fails on any file in the three
folders that breaks its rule.

| Kind | Rule | Good | Refused |
|---|---|---|---|
| Topic | Lower case letters and digits in hyphenated words, `.md` | `ops/secrets-locations.md` | `ops/Old_Notes.md`, `ops/notes.txt`, `ops/infra/dns.md` |
| Project | The same, or `README.md` | `ops/projects/booking-api.md` | `ops/projects/BookingAPI.md` |
| Archive | Lower case, digits and hyphens around a `YYYY-MM-DD` date, `.md` | `ops/archive/2026-10-14-postgres-16-upgrade.md` | `ops/archive/postgres-upgrade.md` |

Topic files sit directly in the topics folder; deeper folders other than the
projects and archive folders are refused. When a subject outgrows one file,
split it into sibling files with a shared prefix, such as `hosting.md` and
`hosting-database.md`.

The refusal message names the rule:

```console
$ crgp check
error    ops/Old_Notes.md: name breaks the topic naming rule (^ops/[a-z0-9]+(?:-[a-z0-9]+)*\.md$)
```

## Frontmatter

Topic, project, readme and archive files start with a frontmatter block. Each
line is one key, a colon and a space, then a JSON value:

```markdown
---
title: "Hosting and environments"
kind: "topic"
purpose: "Where each Tablewise environment runs, the database, DNS and who may change them."
routes: ["environment", "server", "staging", "production", "database", "postgres", "DNS", "domain"]
last_verified: "2026-12-01"
verified_note: "Database section checked against the provider console after the October upgrade."
---
```

Values are JSON, so strings are always quoted and lists use square brackets.
That keeps the format unambiguous for every tool and every model that reads it.

| Key | Topic | Project | Readme | Archive |
|---|---|---|---|---|
| `title` | Required | Required | Required | Required |
| `kind` | `"topic"` | `"project"` | `"readme"` | `"archive"` |
| `purpose` | Required | Required | Required | Required |
| `routes` | Required | Required | Not allowed | Not allowed |
| `last_verified` | Required | Required | Required | Required |
| `verified_note` | Optional | Optional | Optional | Optional |
| `repos` | Optional | Optional | Optional | Optional |

`kind` must match the folder the file sits in. Any other key is an error. The
full rules for each key are in the [frontmatter reference](../reference/frontmatter.md).

## The body

After the frontmatter comes ordinary Markdown. Two conventions make topic files
easy to navigate:

* A level-one heading that matches the title.
* A line linking back to the index, such as
  `Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).`

Headings matter beyond readability: `crgp search` and the `search` tool match
headings as well as frontmatter, so a heading such as `## Rolling back` makes
that section findable without loading the file.

## Rules that apply to every file

`crgp check` holds every file in the context to the same standard:

* **Regular files only.** A symbolic link, or a file with more than one hard
  link, is an error. `crgp` never follows a link inside the context.
* **UTF-8.** A file that is not valid UTF-8 is an error.
* **Size.** A file over `max_file_bytes` (1 MiB by default) is an error, and a
  context with more than `max_files` files (10,000 by default) in its topics,
  projects and archive folders stops being read at that point. A context over
  `max_context_bytes` (64 MiB by default) in all is refused outright.
* **Links resolve.** Every relative Markdown link must point at something that
  exists. Links to web addresses, absolute paths, `~` paths and same-page
  anchors are not checked.
* **No secret values.** A line that looks like a credential (common API key
  formats, private key headers, or `password`, `secret`, `token` or `api_key`
  followed by a long value) is an error. Record where a secret is kept, never
  its value.
* **No banned characters.** Each context can ban characters as a house rule,
  with `banned_chars` in `crgp.toml`.
* **No conflict copies.** A file whose name contains `.conflict-`, in the
  scope folders or in the context root beside the index, is an unresolved
  distribution conflict, and an error until a steward resolves it.

## Links between files

Three kinds of link tie the context together, and `crgp check` enforces each:

| Link | Rule |
|---|---|
| Index to topic | Every topic file has at least one row in the routing table |
| Index to project | Every project file is named in the index, either in backticks by its name without `.md` (`` `booking-api` ``) or in a routing row |
| Any file to archive | Every archive record is linked from at least one other context file; a link from the record to itself does not count |

An unrouted topic, an unlisted project or an orphaned archive record is an
error. Each would be a file no agent could find.

## Next steps

* [Routing](routing.md): how the routing table is read and how task load is
  measured.
* [Write topic files](../guides/write-topic-files.md): shaping, splitting and
  pruning topics.
* [Frontmatter reference](../reference/frontmatter.md): every key and its type.
