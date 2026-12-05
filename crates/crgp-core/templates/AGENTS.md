# AGENTS.md

Instructions for agents working in this repository. Every host reads this
file. A host that reads a different file name gets an alias file whose whole
content imports this one, for example a `CLAUDE.md` that contains only
`@AGENTS.md`.

Copy this file into each repository and replace the guidance under each
heading. Keep only what is specific to the project: rules that apply
everywhere belong in the root rules files, and facts about shared
infrastructure belong in the context's topic files.

## What this project is

One paragraph: what it does, who uses it and whether it is live.

## Build, test and run

* The commands to install dependencies, build, test and run locally.
* What must pass before a change is ready: formatting, linting, tests.

## Conventions

* Language, framework and style decisions an agent would otherwise guess.
* Where things live in the repository.

## Deployment

Point to the context instead of repeating it, for example: "Deploy rules:
read `ops/deployment.md` in the context."

## Things to avoid

* Actions that need a person's approval first.
* Files or directories an agent must not edit.
