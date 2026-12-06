# Shared Skills

Skills are packaged instructions that an agent loads on demand, such as a house-style
editor, a release checklist or a repeatable workflow. The Shared Skills extension gives
every host the same skills from one source: each skill has one source folder, and every
host loads it through a link, so a fix to a skill reaches every agent at once. This page
specifies the source, how hosts load it, host-specific skills and skill parity.

## Requirements

* Each skill **MUST** have exactly one source folder, holding a `SKILL.md` file with `name`
  and `description` in its frontmatter, in the format its hosts expect.
* Each host that supports skills **SHOULD** load the source by link, such as a symbolic
  link from the host's skills folder to the source folder. A host **SHOULD NOT** keep a
  copy, which will drift.
* A skill whose source lives in a repository **SHOULD** be linked from that repository, so
  that it updates with the repository.
* Every shared skill **MUST** be present on every node where agents run. Under
  [Distribution](distribution.md), skills are synchronised with the context.
* Skill sources **MUST NOT** be kept inside the context's scope folders, where the naming,
  frontmatter and link rules of the base protocol apply.

The JSON-per-line frontmatter of [Files](../base/files.md#frontmatter) applies to topic,
project, readme and archive files only. Skills use the frontmatter their hosts expect.

```mermaid
flowchart LR
    SRC["Skill source<br/>release-checklist/SKILL.md"]
    A["Host A<br/>skills/release-checklist"] -- "symbolic link" --> SRC
    B["Host B<br/>skills/release-checklist"] -- "symbolic link" --> SRC
    O["Any other host<br/>its skills folder"] -- "symbolic link" --> SRC
    REPO["A repository's<br/>skills folder"] -. "or the source lives here" .-> SRC
```

```markdown
---
name: release-checklist
description: Walk through the Tablewise release checklist before tagging a production release. Use when asked to release, tag or promote a build.
---

# Release checklist

1. Confirm `main` is green in CI and staging has run the build for at least an hour.
2. Read `ops/deployment.md` in the context for the current procedure.
3. Tag the commit as `vYYYY.MM.DD.N` and wait for the release job's approval step.
```

A skill **SHOULD** point into the context for facts, as step 2 does, so that a procedure
keeps one home and the skill supplies only the sequence.

## Host-specific skills

* A host **MAY** keep its own version of a skill where its content must differ by host, for
  example a skill that hands work from one host to another.
* Every host-specific skill **SHOULD** be listed in the index, with the reason, so that the
  difference is deliberate and visible.

```markdown
## Host-specific skills

* `hand-off`: each host keeps its own version, because each hands work to the other.
```

## Skill parity

Skill parity is a [steward check](../base/audit.md#steward-checks): every host on every
node loads the same shared skills. A steward **MUST** confirm it during each audit of a
context implementing this extension. Every shared skill appears under every host, linked
to the same source; a plain folder in place of a link is a copy and **SHOULD** be replaced
with a link.

**Non-normative.** Comparing the links of two hosts:

```sh
ls -l ~/.host-a/skills ~/.host-b/skills
```
