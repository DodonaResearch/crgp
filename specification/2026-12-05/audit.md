# Audit and Conformance

The audit gives a steward a fixed, repeatable view of the health of a context.
Conformance levels let an organisation state how much of CRGP it implements.

## Audit

The steward **MUST** audit the context at least quarterly, and **SHOULD** audit it
after any large change to the estate.

### Measures

| Measure | Healthy when |
|---|---|
| **Index size** | About 200 lines or fewer |
| **Task load** | Typical tasks stay within the load budget |
| **Project substance** | Project files hold more project content than integration text |
| **Alias purity** | Every alias file contains only its import |
| **Host parity** | Every host can read every project's facts |
| **Shared memory** | No durable rule or fact exists only in private agent memory |
| **Amendment flow** | No proposal has waited longer than the stall period |
| **Skill parity** | Every host on every node loads the same shared skills |
| **Freshness** | Every topic file was verified within the last 90 days |

### Report

An audit report **SHOULD** record each measure before and after any fixes, the date,
the steward and the specification version. Findings **SHOULD** be fixed within the
same audit cycle.

## Conformance

A context conforms at one of three levels. Each level includes those below it.

### Level 1: Routed

* Root rules files for every host ([Base Protocol](base.md#root-rules-files))
* Facts and conduct in separate files
* A routing index that hosts are told to follow ([Routing](routing.md))
* Topic file headers and an archive

### Level 2: Shared

* One `AGENTS.md` per project, with alias files that only import it
* Integration instructions held at user level ([Integrations](extensions/integrations.md))
* No durable entries left only in private memory
* At least one enforced rule ([Enforcement](governance.md#enforcement))

### Level 3: Governed

* The full amendment procedure, including proposal states and the stall rule
  ([Amendment](governance.md#amendment))
* Pruning by the proposer
* [Distribution](extensions/distribution.md) across every node, where there is more
  than one
* A recorded audit within the last quarter

### Claiming conformance

A conformance claim **MUST** name the level and the specification version, for
example:

> This context conforms to CRGP 2026-12-05 at Level 3 (Governed).

Conformance is self-assessed against the criteria on this page.
