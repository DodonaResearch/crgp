# Migrate to CRGP

Most teams arrive with one large instruction file: a `CLAUDE.md` or
`AGENTS.md` that started small and now holds everything. This guide turns it
into a CRGP context in an afternoon: sort its contents into layers, write the
topic files and the index, check, audit and switch over.

## What you start with

A typical file mixes five kinds of text, often in the same section:

```markdown
# CLAUDE.md

Never commit secrets. Always ask before touching production.

## Deploying
We deploy by tagging main. On 3 March the pipeline broke because the cache
filled up, so now we clear it first: run `make clear-cache` before tagging.
The staging database is postgres 14 on the London cluster.

## Working with other agents
The main session leads; a second model reviews payments changes.

## booking-api
Run `make test`. Money is in pence.

## Old notes
2025-11: migrated from Heroku. Steps were: ...
```

There is a rule ("never commit secrets"), a procedure with its history
attached, a hosting fact hiding in the deploy section, conduct about which
agent leads, project instructions, and a dated record nobody needs on a normal
day. CRGP gives each its own home.

## 1. Sort every section

Read the old file once, top to bottom, and label each paragraph:

```mermaid
flowchart LR
    OLD["One large<br/>instruction file"] --> S{"Sort each<br/>paragraph"}
    S -- "rule for every session" --> RR["Root rules files"]
    S -- "how agents work" --> OR["ORCHESTRATE.md"]
    S -- "fact about a system" --> TF["Topic files<br/>ops/*.md"]
    S -- "specific to one repo" --> AG["That repo's AGENTS.md"]
    S -- "dated record" --> AR["ops/archive/"]
    S -- "stale or duplicated" --> X["Delete"]
```

| Old text | Label | New home |
|---|---|---|
| "Never commit secrets. Always ask before touching production." | Rule | Root rules files |
| "We deploy by tagging main ... run `make clear-cache` before tagging." | Fact (procedure) | `ops/deployment.md`, without the story |
| "The staging database is postgres 14 on the London cluster." | Fact (hosting) | `ops/hosting.md` |
| "The main session leads; a second model reviews payments changes." | Conduct | `ORCHESTRATE.md` |
| "Run `make test`. Money is in pence." | Project | `booking-api/AGENTS.md` |
| "2025-11: migrated from Heroku ..." | Record | `ops/archive/2025-11-01-heroku-migration.md` |

Be ruthless about the last row of the flowchart. Anything you cannot verify,
anything said twice and anything about systems that no longer exist does not
need to move.

## 2. Create the context

```console
$ crgp init team-context
created  team-context/crgp.toml
created  team-context/OPERATIONS.md
created  team-context/ORCHESTRATE.md
created  team-context/ops/deployment.md
created  team-context/ops/projects/README.md
created  team-context/ops/archive/2026-12-05-context-created.md
created  team-context/AGENTS.md
crgp init: 7 file(s); check reports 0 error(s), 0 warning(s)
```

The scaffold is a working context; you will replace its example content. Put
the folder under version control if you like. `crgp` works the same either
way.

## 3. Write the topic files

Group the facts by the kind of task that needs them: one file for deployment,
one for hosting, one for where secrets are kept, one for monitoring. Each
starts with frontmatter:

```markdown
---
title: "Hosting and environments"
kind: "topic"
purpose: "Where each environment runs, the database and DNS."
routes: ["environment", "server", "staging", "production", "database", "DNS"]
last_verified: "2026-12-05"
---

# Hosting and environments

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).
```

Write each fact once, as the distilled result. "Clear the cache before
tagging" carries the lesson; the story of the March outage does not need to
come along. Set `last_verified` only on files you have actually checked
against the live systems; for the rest, use the date you last know they were
right, and let the freshness warning prompt a proper check.

See [Write topic files](write-topic-files.md) for the full anatomy.

## 4. Write the index

Replace the scaffold's routing table with a row for each kind of task, naming
your new files. List project files by name in backticks, and link each archive
record. See [Write a routing index](write-a-routing-index.md).

## 5. Check until clean

`crgp check` tells you exactly what is left to do. Halfway through a migration
it might say:

```console
$ crgp check
error    ops/hosting.md: frontmatter: no frontmatter block
error    OPERATIONS.md: broken link ops/deployment.md
error    ops/deploy.md: no routing row in OPERATIONS.md
error    ops/hosting.md: no routing row in OPERATIONS.md
crgp check: 4 error(s), 0 warning(s)
  index_lines: 50
  index_tokens: 563
  task_load_max_tokens: 840
  task_load_max_route: ops/projects/README.md
  routes_over_budget: 0
  files: 6
  files_with_frontmatter: 3
  standing_files: 2
  stale_files: 0
```

Each error names its fix: add frontmatter to `ops/hosting.md`, point the
index at `ops/deploy.md` instead of the deleted scaffold file, and give both
topics a routing row. Repeat until the check reports no errors.

## 6. Audit the result

```sh
crgp audit
```

Look at the largest task load. If a single routing row loads most of what the
old file held, the split was too coarse; divide the heaviest file by subtopic.
See [Audit](../about/audit.md).

## 7. Root rules and project files

* Write the root rules for each host (for example `~/.claude/CLAUDE.md` and
  `~/.codex/AGENTS.md`): the rules from step 1, a pointer to the index and a
  pointer to the orchestration file. Keep them to one screen. See
  [Hosts](../about/hosts.md#root-rules-files).
* In each repository, move project instructions into `AGENTS.md` and replace
  any host-specific file with an alias:

```sh
cd ~/code/booking-api
git mv CLAUDE.md AGENTS.md
printf '@AGENTS.md\n' > CLAUDE.md
printf '@AGENTS.md\n' > GEMINI.md
```

Then trim the new `AGENTS.md` to what is specific to the project. See
[Project files](project-files.md).

## 8. Connect and switch over

Connect each host to `crgp serve`, as in [Connect agents](connect-agents.md).
Then retire the old file. Keep a copy if you want one, outside every path a
host loads, so no agent reads both.

From here on, changes arrive as proposals. Name your stewards in the
orchestration file and review the first few proposals closely; they show
whether agents have understood where each kind of fact belongs.

## Checklist

* [ ] Every paragraph of the old file sorted, moved or deliberately dropped
* [ ] `crgp check` reports no errors
* [ ] `crgp audit` shows every task load under budget
* [ ] Root rules files written for every host, stating the same rules
* [ ] Every repository has `AGENTS.md` and pure alias files
* [ ] Every host connected to `crgp serve`
* [ ] Stewards named in `ORCHESTRATE.md`
* [ ] The old file retired

## Next steps

* [Review amendments](review-amendments.md): the steward's side.
* [Multiple machines](multiple-machines.md): when the context lives on more
  than one computer.
