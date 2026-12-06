# Write topic files

Topic files hold the facts. Each covers one subject, starts with frontmatter
that lets `crgp` route to it and carries the date its facts were last checked.
This guide shows a complete topic file, then how to decide what goes in it and
how to split, prune and archive as it grows.

## A complete topic file

```markdown
---
title: "Hosting and environments"
kind: "topic"
purpose: "Where each Tablewise environment runs, the database, DNS and who may change them."
routes: ["environment", "server", "staging", "production", "database", "postgres", "DNS", "domain"]
last_verified: "2026-12-01"
verified_note: "Database section checked against the provider console after the October upgrade."
---

# Hosting and environments

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

## Environments

| Environment | Where it runs | Who may deploy |
|---|---|---|
| Production | Managed containers, two regions (London primary, Dublin standby) | The release job, after approval |
| Staging | Managed containers, London | The pipeline, on every merge to `main` |
| Preview | One short-lived copy per pull request, deleted on merge | The pipeline |

## Database

* PostgreSQL 16, managed, with a hot standby in Dublin. The upgrade from 14 is
  recorded in [the archive](archive/2026-10-14-postgres-16-upgrade.md).
* The database owner is the platform lead. Ask before any write to production
  outside a migration.
* Point-in-time recovery covers the last 14 days.

## DNS

* `tablewise.example` and its subdomains are managed at the DNS provider.
* Changes go through a pull request on the infrastructure repository; nobody
  edits records by hand in the console.
```

## Anatomy

### Frontmatter

| Key | What to write |
|---|---|
| `title` | The subject, as a person would name it |
| `kind` | `"topic"` for files in the topics folder |
| `purpose` | One sentence: what the file answers. Agents read it in resource listings to decide whether to open the file |
| `routes` | The words a task would use: nouns, service names, verbs. `crgp route` weights these highest |
| `last_verified` | The date the whole file was last checked against the live system, as `YYYY-MM-DD` |
| `verified_note` | Optional. What the check covered, when it was partial or unusual |
| `repos` | Optional. Repository names the file covers |

Every value is JSON, so strings are quoted. The complete rules are in the
[frontmatter reference](../reference/frontmatter.md).

### Body

* A level-one heading matching the title.
* A link back to the index.
* Sections by subtopic, each with a heading that names what it holds.
  Headings are searchable: `crgp search database` finds the `## Database`
  section without loading the file.
* Tables for anything with a repeating shape (environments, owners,
  dashboards); short bullets for rules and facts; numbered steps for
  procedures.

## What belongs in a topic file

Topic files hold durable facts: how things are built, where they are, who owns
them, the procedure that works and the decision behind it. Write the distilled
result, with its reason when the reason is not obvious:

```markdown
* **Payments are captured at confirmation, never at hold.** Refunds for
  abandoned holds were the largest source of support tickets before this.
```

Leave out the story of how it was discovered, unless the story is the lesson.
Leave out anything a person or agent can read straight from the code.

When you are unsure where some text goes, follow it down this tree:

```mermaid
flowchart TD
    Q0["New text for the context"] --> Q1{"A rule that holds<br/>in every session?"}
    Q1 -- yes --> RR["Root rules files<br/>(and a hook, if it matters)"]
    Q1 -- no --> Q2{"About how agents work:<br/>who leads, handing over, process?"}
    Q2 -- yes --> OR["ORCHESTRATE.md"]
    Q2 -- no --> Q3{"Specific to one repository<br/>and needed in every session there?"}
    Q3 -- yes --> AG["That repository's AGENTS.md"]
    Q3 -- no --> Q4{"A dated record:<br/>a run, an audit, an incident?"}
    Q4 -- yes --> AR["ops/archive/YYYY-MM-DD-name.md"]
    Q4 -- no --> Q5{"Does a topic file<br/>already cover the subject?"}
    Q5 -- yes --> TF["That topic file, in the right section"]
    Q5 -- no --> NT["A new topic file<br/>plus a routing row"]
```

Every fact has exactly one home. If a second file needs it, link to the home
in one line.

## Verification

`last_verified` is a promise: on that date someone checked every fact in the
file against the live system. `crgp check` warns when a standing file passes
the freshness window (90 days by default), and `crgp audit` counts them.

* **Only date what you checked.** Changing one line does not re-verify the
  file. Leave the date alone unless you checked the whole file.
* **Use `verified_note` for partial checks.** If you checked one section, say
  so: `"Database section checked against the provider console."`
* **Mark what you could not check.** Inline, write "(unverified 2026-12-05)"
  after a fact you could not confirm, so the next reader knows.
* **Correct in place.** When a fact is wrong, fix it. Do not append a
  correction below the old text.

## Splitting a file

Split a topic file when it covers more than one subject, when one routing row
loads far more than its task needs, or when `crgp check` warns that its task
load is over budget:

```console
$ crgp check
warning  ops/hosting.md: task load 10,935 tokens (index plus the row's files) over the 8,000 budget
crgp check: 0 error(s), 1 warning(s)
  index_lines: 61
  index_tokens: 742
  task_load_max_tokens: 10,935
  task_load_max_route: ops/hosting.md
  routes_over_budget: 1
  files: 9
  files_with_frontmatter: 7
  standing_files: 6
  stale_files: 0
```

To split:

1. Choose the seams. Each new file should answer one kind of task.
2. Name the new files as siblings with a shared prefix, such as
   `ops/hosting.md` and `ops/hosting-inventory.md`. Topic files cannot sit in
   subfolders.
3. Give each new file full frontmatter, with `routes` for its own subject.
4. Add a routing row for each new file, and narrow the old row.
5. Leave a one-line pointer in the old file where the moved text was.
6. Run `crgp check` on your working copy, then propose the change.

Make a working copy of the context:

```sh
cp -R ~/contexts/tablewise /tmp/tablewise-work
```

Edit the copy, check it, and propose the difference:

```sh
crgp check --root /tmp/tablewise-work
crgp propose --root ~/contexts/tablewise --from /tmp/tablewise-work \
  --summary "Split the server inventory out of ops/hosting.md into ops/hosting-inventory.md, with its own routing row."
```

## Pruning

Pruning is half of maintenance. Each time you edit a file, look for:

* **Stale facts:** retired services, old versions, finished migrations, dates
  in the past written as plans.
* **Duplicates:** a fact stated in more than one file. Keep the copy in the
  file the index routes to for that subject, and replace the others with a
  pointer.
* **Narrative:** session history where a one-line rule would do.
* **Dated records:** anything that is a record of a moment rather than a
  standing fact.

Name every removal in the amendment's summary. The steward approves removals
as deliberately as additions. Agents can use the MCP server's `prune` prompt to
do this review; see [MCP server](../reference/mcp-server.md#prompts).

## Archiving

When a record stops being a standing fact, move it to the archive. The
PostgreSQL upgrade notes are a good example: during the upgrade they were the
plan; afterwards only the result (PostgreSQL 16, a standby in Dublin) is a
standing fact.

1. Create `ops/archive/2026-10-14-postgres-16-upgrade.md`. The name must
   contain a `YYYY-MM-DD` date.
2. Give it frontmatter with `kind` set to `"archive"`. Archive files have no
   `routes`; `last_verified` is the date of the record.
3. Move the record's text there.
4. Keep the standing facts in the topic file, and link the record in one line.
5. Every archive record must be linked from at least one context file;
   `crgp check` fails on an orphan.

```markdown
---
title: "PostgreSQL 16 upgrade"
kind: "archive"
purpose: "Record of the October 2026 database upgrade from PostgreSQL 14 to 16."
last_verified: "2026-10-14"
---

# PostgreSQL 16 upgrade

Part of the context. Index: [OPERATIONS.md](../../OPERATIONS.md).

Completed on 14 October 2026 by the platform lead, with the booking API in
read-only mode for 11 minutes.
```

Archive files are exempt from the freshness window, and agents open them only
when a task needs the history.

## Next steps

* [Write a routing index](write-a-routing-index.md): routing to your topics.
* [Frontmatter reference](../reference/frontmatter.md): every key and its
  rules.
* [Review amendments](review-amendments.md): what happens to your proposal.
