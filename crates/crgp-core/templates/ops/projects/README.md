---
title: "Project files"
kind: "readme"
purpose: "Index of per-project topic files. Load only the project you are working on."
last_verified: "{{today}}"
---

# Project files

Part of the context. Index: [OPERATIONS.md](../../OPERATIONS.md).

Each project that needs more shared context than its own `AGENTS.md` holds
gets one file here: what the project is, where it runs, how it is deployed and
the decisions that shape it.

## Adding a project file

1. Name the file after the project in lower case with hyphens, such as
   `billing-service.md`.
2. Start it with frontmatter: `title`, `kind` set to `"project"`, `purpose`,
   `routes` (the words a task would use), `last_verified` and, optionally,
   `repos` (the repositories it covers).
3. List it in the project files section of the index, by its file name
   without the extension, in backticks.
4. Run `crgp check` and propose the change as an amendment.

Facts that every host must read while working inside a repository belong in
that repository's `AGENTS.md`. This folder holds the cross-cutting context an
agent needs before it gets there.
