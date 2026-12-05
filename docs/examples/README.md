# Example context

A complete, fictional CRGP context for Tablewise, a small team running a
table-booking service. It passes `crgp check` with no errors or warnings, and
every guide in these docs draws on it. Copy it as a starting point, or read it
alongside the guides.

## What is here

```text
examples/
  context/                                      the context root
    crgp.toml                                   configuration
    OPERATIONS.md                               routing index
    ORCHESTRATE.md                              orchestration file
    ops/
      deployment.md                             topic: pipeline, releases, rollbacks
      hosting.md                                topic: environments, database, DNS
      monitoring.md                             topic: alerts, dashboards, on call
      secrets-locations.md                      topic: where each credential lives
      projects/
        README.md                               readme: index of project files
        booking-api.md                          project: the booking API
      archive/
        2026-10-14-postgres-16-upgrade.md       archive: a completed upgrade
  booking-api/                                  a repository the context serves
    AGENTS.md                                   project file
    CLAUDE.md                                   alias: @AGENTS.md
    GEMINI.md                                   alias: @AGENTS.md
```

| File | Shows | Guide |
|---|---|---|
| [`context/crgp.toml`](context/crgp.toml) | A tighter budget and banned characters | [Configuration](../reference/configuration.md) |
| [`context/OPERATIONS.md`](context/OPERATIONS.md) | A full routing index, including a two-file row | [Write a routing index](../guides/write-a-routing-index.md) |
| [`context/ORCHESTRATE.md`](context/ORCHESTRATE.md) | Who leads, hand-overs, background agents, standing rules, stewards | [Write an orchestration file](../guides/write-an-orchestration-file.md) |
| [`context/ops/hosting.md`](context/ops/hosting.md) | A topic file with `verified_note` and an archive link | [Write topic files](../guides/write-topic-files.md) |
| [`context/ops/secrets-locations.md`](context/ops/secrets-locations.md) | Recording where secrets live, never their values | [Security](../security/security.md#secrets) |
| [`context/ops/projects/booking-api.md`](context/ops/projects/booking-api.md) | A project file with `repos` and recorded decisions | [Project files](../guides/project-files.md) |
| [`context/ops/archive/2026-10-14-postgres-16-upgrade.md`](context/ops/archive/2026-10-14-postgres-16-upgrade.md) | A dated record, linked from its topic and the index | [Write topic files](../guides/write-topic-files.md#archiving) |
| [`booking-api/AGENTS.md`](booking-api/AGENTS.md) | A complete project file with its aliases | [Hosts](../about/hosts.md) |

## Verified with crgp

These are the outputs of `crgp` 0.1.0 against this folder, run from
`docs/examples`. The context was last verified on 5 December 2026, so from
March 2027 `crgp check` will warn that its files are past the 90-day
freshness window; that warning is the protocol working as intended.

```console
$ crgp check --root context
crgp check: 0 error(s), 0 warning(s)
  index_lines: 61
  index_tokens: 742
  task_load_max_tokens: 1,475
  task_load_max_route: ops/monitoring.md + ops/deployment.md
  routes_over_budget: 0
  files: 9
  files_with_frontmatter: 7
  standing_files: 6
  stale_files: 0
```

```console
$ crgp audit --root context
CRGP audit of context on 2026-12-05 (specification 2026-12-05)

Measure                            Value                                          Limit    Status
---------------------------------  ---------------------------------------------  -------  ------
Index size (lines)                 61                                             150      ok
Index load (tokens)                742                                                     info
Task load, largest (tokens)        1,475 (ops/monitoring.md + ops/deployment.md)  8,000    ok
Routes over the load budget        0                                              0        ok
Freshness: stale standing files    0 of 6                                         90 days  ok
Files (with frontmatter)           9 (7)                                                   info
Amendment flow: waiting proposals  0                                              1        ok
Amendment flow: stalled proposals  0                                              3 days   ok
Check errors                       0                                              0        ok

Check: 0 error(s), 0 warning(s). Run crgp check for the details.
```

```console
$ crgp route --root context "an alert is paging the on-call engineer"
Read OPERATIONS.md (742 tokens), then:
    9      328 tokens  ops/monitoring.md  Alerts, dashboards, logs, the on-call rota
Load: index plus the top file 1,070 tokens; index plus all 1 shown 1,070 tokens; budget 8,000.
```

```console
$ crgp route --root context "where is the database password kept"
Read OPERATIONS.md (742 tokens), then:
    6      280 tokens  ops/secrets-locations.md  Where a secret or credential is kept
    3      337 tokens  ops/hosting.md  Environments, servers, the database, DNS
Load: index plus the top file 1,022 tokens; index plus all 2 shown 1,359 tokens; budget 8,000.
```

```console
$ crgp search --root context "on call"
ops/monitoring.md
```

The heaviest task in this context, a production incident, loads 1,475 tokens:
the index plus two topic files. An agent handling an alert reads 1,070.

## Try it

Copy the context somewhere writable and work through a full amendment:

```sh
cp -R docs/examples/context ~/tablewise-context
cd ~/tablewise-context
crgp check
crgp route "roll back a bad release"
```

Connect an agent as described in [Connect agents](../guides/connect-agents.md),
ask it to record a change, then review it with `crgp review`. The state folder,
`.crgp`, is created on the first proposal.
