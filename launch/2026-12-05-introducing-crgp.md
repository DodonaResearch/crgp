---
title: Introducing CRGP
date: 2026-12-05
tagline: An open protocol for the context AI agents work from. Routed to the task, governed by the people responsible for it, and owned by the organisation.
---

Today we're releasing **CRGP**, the Context Routing Governance Protocol: an open protocol
for managing the context that AI agents work from.

Every agent begins a task by reading. It reads its instructions, the facts about the
systems it is about to touch, and the conventions it is expected to follow. CRGP gives
that context a standard shape. Each agent is routed to the part of the context its task
needs, every agent works from the same text whichever lab built it, the rules that matter
most are enforced in code, and the context changes only through proposals a person
approves.

## The context problem

Agents now deploy services, change production systems and review each other's work. The
quality of that work depends on what they are told, and for most organisations what they
are told has grown up by accident.

Instructions live in files named for one product or another. Facts about servers sit in
the same long file as rules about commit messages and notes from a migration last spring.
One agent reads one file, a second agent reads another, and the two drift apart. Lessons
from a session that went badly stay in one agent's private memory. Changes happen when
someone remembers to make them, and nobody prunes. The file every agent loads grows by the
week, and the cost of loading it grows with it.

CRGP brings to this context the discipline teams already apply to code: one source, clear
structure, reviewed change and regular audit.

## How it works

A CRGP context is a set of plain Markdown files in five layers. **Root rules** fit on one
screen and load in every session. A short **index** routes each kind of task to the
**topic files** it needs. Dated records move to an **archive** that agents open only when
asked. Each repository has one **project file**, `AGENTS.md`, which every agent harness
reads directly or through a one-line import.

Around those files, CRGP defines how the context is governed. Rules whose breach would be
costly are **enforced** by hooks that refuse the action before it happens. Changes are
**captured** from agent sessions, **proposed** as patches, and **applied** only when a
steward approves them. A fixed **audit** shows whether the context is staying lean,
current and identical across every agent and machine.

## What it means for teams running agents

- **Any model, same rules.** The context is plain text you own. Switch models or harnesses
  and nothing is lost; run several at once and they all work from the same page.
- **Smaller, sharper context.** Agents load what the task needs. Routing a deployment task
  through the index means reading a few thousand tokens instead of an entire operations
  manual.
- **Rules that hold.** The rules that protect production, publishing and data become
  hooks, so they hold even when a model would have strayed.
- **Change you can trust.** The context keeps itself current from agent activity, and every
  change passes a person before it lands.
- **A clear health check.** Nine audit measures, from index size to whether any agent is
  missing facts another can see, show where the context needs attention.

## What it means for tool makers

**Harness builders** get a predictable layout: root rules at user level, an index to
follow, and `AGENTS.md` as the project file every harness can share.

**Integration builders** get a clean way to add instructions. CRGP's Integrations extension
places a tool's full instructions at user level, loaded once, with a short versioned pointer
in each project. Projects stay readable, and the tool can upgrade its text in place.

## In practice

We run CRGP across our own estate: two coding agents from different labs, two machines,
and more than forty repositories. Routing cut the facts a deployment task loads from about
59,000 tokens to about 5,700. Moving integration text to user level replaced a 140-line
block in 121 project files with a four-line pointer. A single `AGENTS.md` per project gave
our second agent the project facts for 28 repositories it previously could not see.

## What you can use today

The [specification](https://xowx.org/crgp/) is published in full, free for anyone to
implement, together with the JSON Schema for proposal records. It covers the base protocol,
routing, governance, audit and conformance, and three extensions: Distribution across
several machines, Integrations and Shared Skills.

CRGP is a draft, dated 2026-12-05. Contexts can claim conformance at three levels,
Routed, Shared and Governed, and the first takes an afternoon to reach.

If you run AI agents and want to pilot CRGP in your own organisation, or build tools that
should support it, [tell us](../contact.html). It's early, and it's yours as much as ours.
