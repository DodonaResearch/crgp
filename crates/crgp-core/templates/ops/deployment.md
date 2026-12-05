---
title: "Deployment"
kind: "topic"
purpose: "How services are built, released and rolled back, and who approves a release."
routes: ["deploy", "release", "rollback", "environments", "CI"]
last_verified: "{{today}}"
---

# Deployment

Part of the context. Index: [OPERATIONS.md](../OPERATIONS.md).

Replace the guidance in each section with the facts for your estate. Keep each
fact here once and point to it from project files instead of repeating it.

## Environments

List every environment, where it runs and who may deploy to it.

| Environment | Where it runs | Who may deploy |
|---|---|---|
| Production | The hosting provider and region | Named people or a release pipeline |
| Staging | Where pre-release builds run | Any engineer |

## Releasing

* How a release is cut: the branch or tag it comes from and the command or
  pipeline that builds it.
* What must pass first: tests, type checks, a security review for sensitive
  changes.
* Who approves a production release, and how that approval is recorded.

## Rolling back

* The fastest safe way to return to the previous release.
* Anything that cannot be rolled back automatically, such as a database
  migration, and what to do about it.

## Continuous integration

* Where CI runs, what it checks on each push and pull request, and where to
  find its logs.
* Deployment stays an explicit action by a person or an approved pipeline;
  CI checks, it does not ship.

## Secrets

Record where each deployment secret is kept (a secrets manager, a host's
environment file), never its value.
