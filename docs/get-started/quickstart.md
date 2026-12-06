# Quickstart

In five minutes you will install `crgp`, create a context, connect an agent to
it and take a change from proposal to applied. Every command and output on this
page is real.

## Before you start

You need a stable Rust toolchain on Linux, macOS or another Unix-like system.
If `cargo --version` prints a version, you are ready. Otherwise install Rust
from [rustup.rs](https://rustup.rs).

## 1. Install crgp

```sh
cargo install --locked --git https://github.com/DodonaResearch/crgp crgp
```

`--locked` builds the exact dependency graph that CI tests. Check the install:

```console
$ crgp --version
crgp 0.1.0
```

## 2. Create a context

```console
$ crgp init my-context
created  my-context/crgp.toml
created  my-context/OPERATIONS.md
created  my-context/ORCHESTRATE.md
created  my-context/ops/deployment.md
created  my-context/ops/projects/README.md
created  my-context/ops/archive/2026-12-05-context-created.md
created  my-context/AGENTS.md
crgp init: 7 file(s); check reports 0 error(s), 0 warning(s)
```

You now have a minimal conforming context:

| File | Role |
|---|---|
| `crgp.toml` | Configuration, with every default written out |
| `OPERATIONS.md` | The routing index: a short orientation and a routing table |
| `ORCHESTRATE.md` | The orchestration file: how agents work |
| `ops/deployment.md` | An example topic file, with frontmatter |
| `ops/projects/README.md` | The index of project files |
| `ops/archive/2026-12-05-context-created.md` | An example archive record |
| `AGENTS.md` | A template to copy into each repository |

`crgp init` never overwrites an existing file unless you pass `--force`.

## 3. Check it

```console
$ cd my-context
$ crgp check
crgp check: 0 error(s), 0 warning(s)
  index_lines: 50
  index_tokens: 563
  task_load_max_tokens: 953
  task_load_max_route: ops/deployment.md
  routes_over_budget: 0
  files: 5
  files_with_frontmatter: 3
  standing_files: 2
  stale_files: 0
```

`crgp check` validates names, frontmatter, routing rows, links and more, then
prints the context's measures. It exits 1 on any error, so it fits in CI and in
pre-commit hooks.

## 4. Route a task

Ask which files a task needs, and what loading them costs:

```console
$ crgp route "roll back a failed release"
Read OPERATIONS.md (563 tokens), then:
    9      390 tokens  ops/deployment.md  Deploying a service, cutting a release, rolling back
Load: index plus the top file 953 tokens; index plus all 1 shown 953 tokens; budget 10,000.
```

An agent working on a rollback reads two files, under a thousand tokens, and
nothing else.

## 5. Connect Claude Code

Register `crgp serve` as an MCP server. Give it the absolute path of the
context:

```sh
claude mcp add --scope user crgp -- crgp serve --root "$PWD"
```

Start a new Claude Code session and run `/mcp`: `crgp` is listed with seven
tools (`search`, `route`, `read_file`, `check`, `audit`, `propose_amendment`
and `list_proposals`), two prompts and every context file as a resource. For
Codex, Cursor and other hosts, see [Connect agents](../guides/connect-agents.md).

## 6. Let the agent propose a change

Tell the agent something the context should know:

> We now run a preview environment for every pull request, deployed by CI.
> Record that in the context.

The agent reads the index, opens `ops/deployment.md`, adds one row to the
environments table and calls `propose_amendment` with the file's new content
and a summary. The tool returns:

```json
{
  "check_errors": [],
  "next_step": "A steward reviews it with: crgp review show 20261205-2212",
  "proposal": {
    "added_lines": 1,
    "date": "2026-12-05T22:12:38+00:00",
    "files": [
      "ops/deployment.md"
    ],
    "flags": [],
    "id": "20261205-2212",
    "patch": "20261205-2212.patch",
    "removed_lines": 0,
    "status": "proposed",
    "summary": "Add the preview environment to the environments table in ops/deployment.md. Nothing removed."
  }
}
```

The context itself is unchanged. The agent has no tool that could change it.

## 7. Review and apply

You are the steward. List the waiting proposals:

```console
$ crgp review
20261205-2212  proposed    +1 -0  Add the preview environment to the environments table in ops/deployment.md. Nothing removed.
```

Read the summary and the patch:

```text
$ crgp review show 20261205-2212
========================================================================
CRGP PROPOSAL 20261205-2212 | proposed | 2026-12-05T22:12:38+00:00 | +1 -0 lines
========================================================================
Files:
  - ops/deployment.md

Summary written by the proposer (quoted):
  > Add the preview environment to the environments table in ops/deployment.md. Nothing removed.

Patch for proposal 20261205-2212:
--- a/ops/deployment.md
+++ b/ops/deployment.md
@@ -21,6 +21,7 @@
 |---|---|---|
 | Production | The hosting provider and region | Named people or a release pipeline |
 | Staging | Where pre-release builds run | Any engineer |
+| Preview | One short-lived copy per pull request | The CI pipeline |

 ## Releasing

========================================================================
END OF PROPOSAL 20261205-2212
No flags.
========================================================================
```

Apply it:

```console
$ crgp review apply 20261205-2212
Backed up the files it touches to /home/user/my-context/.crgp/backups/20261205-2212-20261205-221238-b0ddc2.
Applied 20261205-2212 (1 file(s)).
```

Before writing anything, `apply` confirmed that `ops/deployment.md` had not
changed since the proposal was made and that the patched context passes
`crgp check`. It backed up the file, then committed the change. To decline a
proposal instead, run `crgp review reject <id>`.

```console
$ crgp review
20261205-2212  applied     +1 -0  Add the preview environment to the environments table in ops/deployment.md. Nothing removed.
```

## What you have now

* A context that passes `crgp check`.
* An agent that routes before it reads and proposes instead of editing.
* A record of the change, its patch and a backup, in `.crgp/`.

## Next steps

* Replace the example content with your own facts:
  [Write a routing index](../guides/write-a-routing-index.md) and
  [Write topic files](../guides/write-topic-files.md).
* Coming from one large instruction file? [Migrate to CRGP](../guides/migrate.md).
* Put one `AGENTS.md` in each repository: [Project files](../guides/project-files.md).
* Learn the steward's full workflow: [Review amendments](../guides/review-amendments.md).
