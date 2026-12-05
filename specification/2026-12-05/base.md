# Base Protocol

The base protocol defines the files that make up a CRGP context, where they live and
what each must contain.

## Root rules files

Each host in use **MUST** have a root rules file that it loads at user level in every
session.

* A root rules file **MUST** hold only rules, plus pointers to the index and the
  conduct file.
* A root rules file **SHOULD** fit on one screen, about 60 lines.
* Where several hosts are in use, their root rules files **MUST** state the same
  rules, in whatever wording suits each host.

## Facts and conduct

Facts describe how the estate is built: machines, services, deployments, domains,
mirrors, scheduled jobs and where secrets are kept. Conduct describes how agents
work: who leads, who owns which repository, how work is divided between agents and
machines.

* Facts and conduct **MUST** be kept in separate files.
* Facts **MUST** be reached through the [index](routing.md).
* The conduct file **MAY** be loaded directly from the root rules files.

## Topic files

A topic file holds the facts for one topic or one project. Topic files live in a
folder beside the index, with project topics in a subfolder.

Each topic file **MUST** begin with this header:

```markdown
# <Topic>

Purpose: <one line>

Last verified: <date>

Part of the operations guide. Index: <relative link to the index>
```

* `Last verified` records when the file's facts were last checked against the
  estate. A section **MAY** carry its own date where it differs.
* A topic file **SHOULD** stay under about 600 lines; a longer file **SHOULD** be
  split by subtopic.
* A topic file records where a secret is kept and **MUST NOT** contain its value.

## Archive

The archive holds dated records that are kept for reference: completed audits,
one-off qualification runs, run logs and superseded procedures.

* When a record stops being a standing fact, it **MUST** move to the archive.
* A topic file **MAY** link to an archive file in one line.
* Hosts load archive files only when a task calls for them.

## Project files

Each repository or recurring job has one instruction file holding everything
specific to it.

* The project file **MUST** be named `AGENTS.md`.
* A host that reads a different file name **MUST** be given an alias file whose
  entire content imports the project file. For example, a `CLAUDE.md` containing:

  ```markdown
  @AGENTS.md
  ```

* Project facts **MUST** live in the project file, so that every host reads them.
* A project file **SHOULD** hold only what is specific to its project; rules that
  apply everywhere belong in the root rules files.

## Example layout

```
~/.claude/CLAUDE.md            root rules, host A
~/.codex/AGENTS.md             root rules, host B
~/context/
  INDEX.md                     routing index
  CONDUCT.md                   how agents work
  topics/
    deploy.md
    servers.md
    secrets-locations.md
    projects/
      README.md
      billing-service.md
  archive/
    server-audit-2026-08.md
~/code/billing-service/
  AGENTS.md                    project file
  CLAUDE.md                    alias: @AGENTS.md
```

File and folder names other than `AGENTS.md` are at the implementor's choice, provided
the index and the root rules files point to them.
