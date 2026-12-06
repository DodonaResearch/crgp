# Hosts

Every agent host reads instructions from its own file name. CRGP makes them all
read the same text: one `AGENTS.md` per project, imported by every host that
expects a different name, and one set of root rules per host stating the same
rules. Switch hosts, or run several side by side, and every agent works from
the same instructions.

```text
booking-api/
  AGENTS.md      the project file: everything specific to this repository
  CLAUDE.md      @AGENTS.md
  GEMINI.md      @AGENTS.md
```

## How each host finds its instructions

```mermaid
flowchart LR
    subgraph User["User level, loaded in every session"]
        RC["~/.claude/CLAUDE.md"]
        RX["~/.codex/AGENTS.md"]
        RG["~/.gemini/GEMINI.md"]
    end
    subgraph Repo["Repository, loaded inside the project"]
        AG["AGENTS.md"]
        CL["CLAUDE.md<br/>@AGENTS.md"]
        GE["GEMINI.md<br/>@AGENTS.md"]
    end
    CC["Claude Code"] --> RC
    CC --> CL
    CL --> AG
    CX["Codex"] --> RX
    CX --> AG
    CU["Cursor"] --> AG
    GM["Gemini CLI"] --> RG
    GM --> GE
    GE --> AG
    RC & RX & RG -. "same rules,<br/>pointer to the index" .-> IDX["OPERATIONS.md"]
```

| Host | Project file it reads | Root rules file | How it gets `AGENTS.md` |
|---|---|---|---|
| Codex | `AGENTS.md` | `~/.codex/AGENTS.md` | Natively |
| Cursor | `AGENTS.md` | User rules in Cursor's settings | Natively |
| Claude Code | `CLAUDE.md` | `~/.claude/CLAUDE.md` | An alias `CLAUDE.md` containing `@AGENTS.md` |
| Gemini CLI | `GEMINI.md` | `~/.gemini/GEMINI.md` | An alias `GEMINI.md` containing `@AGENTS.md` |

Other hosts follow the same pattern. If a host reads `AGENTS.md`, it needs
nothing more. If it reads another name and supports imports, give it an alias
file. If it supports neither, configure it to read `AGENTS.md` by name.

## One project file

The project file is always named `AGENTS.md` and holds everything specific to
its repository: what the project is, how to build and test it, its
conventions, how it deploys and what to avoid. Every host reads it, so every
project fact belongs in it. A fact kept only in `CLAUDE.md` is a fact Codex and
Cursor never see.

Keep it to what is specific to the project. Rules that apply everywhere belong
in the root rules files; facts about shared infrastructure belong in the
context, with a one-line pointer from the project file:

```markdown
## Deployment

Read `ops/deployment.md` in the context. Do not deploy from a session; the
release job does that after an engineer approves.
```

Templates and a complete example are in [Project files](../guides/project-files.md).

## Alias files

An alias file exists only to import the project file. Its whole content is one
line:

```markdown
@AGENTS.md
```

Keep it that way. Anything else written into an alias file is read by one host
only, which is exactly the divergence the alias exists to prevent. Tools that
install their own instructions sometimes append to `CLAUDE.md`; move that text
into `AGENTS.md` or into user-level rules, and restore the alias. The quarterly
[audit](audit.md#measures-you-check-by-hand) checks alias purity.

Create the aliases once per repository:

```sh
printf '@AGENTS.md\n' > CLAUDE.md
printf '@AGENTS.md\n' > GEMINI.md
```

## Root rules files

Each host also loads a file at user level in every session, whatever
repository it is in. In CRGP these hold the root rules: the few rules that
apply everywhere, and pointers to the index and the orchestration file.

```markdown
# Rules for every session

## Hard rules

* Never commit a secret value. Record where a secret is kept, never the value.
* Ask before anything destructive or hard to reverse: deleting data, writing
  to a production database, changing DNS or access controls.
* Deployment is always an explicit action by an engineer or the release
  pipeline.
* Never write en or em dashes in documentation; a commit hook enforces it.

## Context

* Read the routing index at ~/contexts/tablewise/OPERATIONS.md before work that
  touches infrastructure, deployment or shared services, then open only the
  files its routing table names for your task.
* How agents work here (who leads, handing work over, standing rules):
  ~/contexts/tablewise/ORCHESTRATE.md.
* When you change something the context describes, propose an amendment with
  the crgp MCP server's propose_amendment tool in the same session.
```

The rules for root rules files:

* **Rules only.** Root rules hold rules and pointers. Facts go in topic files,
  reached through the index.
* **One screen.** About 60 lines at most. Every line is loaded in every session
  on every host.
* **The same rules everywhere.** Where several hosts are in use, their root
  rules files state the same rules, in whatever wording suits each host. When
  you change one, change them all.
* **Enforce what matters.** A root rule whose breach would be costly or is easy
  to detect should also be a hook. The prose says why; the hook makes sure. See
  [Enforcement](amendments.md#enforcement).

## Several hosts on one task

When two hosts work on the same project, for example one leading and one
reviewing, they read the same `AGENTS.md`, the same root rules and the same
context. What differs is their role, and roles belong in the orchestration
file: who leads, who reviews, how work is handed over. See
[Write an orchestration file](../guides/write-an-orchestration-file.md).

## Next steps

* [Project files](../guides/project-files.md): `AGENTS.md` templates.
* [Connect agents](../guides/connect-agents.md): give each host the MCP server.
* [Shared skills](../guides/shared-skills.md): the same skills on every host.
