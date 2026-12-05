# Shared skills

Skills are packaged instructions an agent loads on demand: a house-style
editor, a release checklist, a repeatable workflow. The Shared Skills extension
gives every host the same skills from one source, so a fix to a skill reaches
every agent at once.

```text
~/skills/
  release-checklist/
    SKILL.md
  house-style/
    SKILL.md
~/.claude/skills/release-checklist  ->  ~/skills/release-checklist
~/.codex/skills/release-checklist   ->  ~/skills/release-checklist
```

## One source, linked everywhere

```mermaid
flowchart LR
    SRC["~/skills/release-checklist/<br/>SKILL.md"]
    C["Claude Code<br/>~/.claude/skills/release-checklist"] -- "symbolic link" --> SRC
    X["Codex<br/>~/.codex/skills/release-checklist"] -- "symbolic link" --> SRC
    O["Any other host<br/>its skills folder"] -- "symbolic link" --> SRC
    REPO["A repository's<br/>skills/ folder"] -. "or the source lives here" .-> SRC
```

The requirements:

* **One source folder per skill**, holding a `SKILL.md` with `name` and
  `description` in its frontmatter.
* **Hosts load the source by link.** Each host that supports skills gets a
  symbolic link from its own skills folder to the source folder. No host keeps
  a copy.
* **Skills that live in a repository are linked from that repository**, so
  they update when the repository does.
* **Every skill is present on every node where agents run.** On several
  machines, skills are distributed with the context; see
  [Multiple machines](multiple-machines.md).

## A skill

```markdown
---
name: release-checklist
description: Walk through the Tablewise release checklist before tagging a production release. Use when asked to release, tag or promote a build.
---

# Release checklist

1. Confirm `main` is green in CI and staging has run the build for at least
   an hour.
2. Read `ops/deployment.md` in the context for the current procedure.
3. Check the error rate dashboard is quiet before you start.
4. Tag the commit as `vYYYY.MM.DD.N` and wait for the release job's approval
   step.
5. Watch the error rate dashboard for 15 minutes after promotion.
```

A skill can point into the context, as step 2 does. The procedure keeps one
home, and the skill supplies the sequence.

Skills use the frontmatter format their hosts expect. The JSON-per-line
format CRGP requires applies to topic, project, readme and archive files only.

## Linking a skill into each host

```sh
mkdir -p ~/.claude/skills ~/.codex/skills
ln -s ~/skills/release-checklist ~/.claude/skills/release-checklist
ln -s ~/skills/release-checklist ~/.codex/skills/release-checklist
```

Each host's documentation names its skills folder. Link the same source into
every one.

Keep skill sources outside the context's topics, projects and archive
folders. `crgp check` holds those folders to its naming and frontmatter rules
and refuses symbolic links there.

## Host-specific skills

Sometimes a skill must differ by host, for example a skill that hands work
from one host to another. A host may keep its own version of such a skill.
List these in the index, so the difference is deliberate and visible:

```markdown
## Host-specific skills

* `hand-off`: each host keeps its own version, because each hands work to the
  other.
```

## Checking skill parity

Skill parity is one of the audit measures you check by hand: every host on
every node loads the same shared skills. Compare the links:

```sh
ls -l ~/.claude/skills ~/.codex/skills
```

Every shared skill should appear under every host, pointing at the same
source. A plain folder instead of a link is a copy that will drift; replace it
with a link.

## Next steps

* [Multiple machines](multiple-machines.md): keeping skills on every node.
* [Audit](../about/audit.md#measures-you-check-by-hand): the skill parity
  measure.
* [Versioning](../about/versioning.md#extensions): declaring the extension.
