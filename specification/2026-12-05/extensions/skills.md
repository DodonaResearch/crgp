# Shared Skills

Skills are packaged instructions that an agent loads on demand, such as a house style
editor or a repeatable workflow. The Shared Skills extension gives every host the same
skills from one source.

## Requirements

* Each skill **MUST** have one source folder, holding a `SKILL.md` file with `name`
  and `description` in its front matter.
* Each host that supports skills **SHOULD** load the source by link, such as a symbolic
  link from the host's skills folder to the source folder.
* A skill whose source lives in a repository **SHOULD** be linked from that repository,
  so it updates with the repository.
* Skills **MUST** be present on every node where agents run.

## Host-specific skills

A host **MAY** keep its own version of a skill where the content must differ by host,
for example a skill that hands work to the other host. Such skills **SHOULD** be
listed in the index, so the difference is deliberate and visible.
