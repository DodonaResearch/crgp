# Schema reference

CRGP publishes two JSON Schemas, both written in JSON Schema draft 2020-12 and both
normative: one for the proposal record and one for the parsed frontmatter of a context
file. This page explains each schema field by field, gives valid and invalid examples,
and lists the rules that apply alongside each schema but cannot be expressed in it.

| Schema | Location | `$id` |
|---|---|---|
| Proposal record | [schema/2026-12-05/proposal.schema.json](../../schema/2026-12-05/proposal.schema.json) | `https://dodonaresearch.com/crgp/schema/2026-12-05/proposal.schema.json` |
| Frontmatter | [schema/2026-12-05/frontmatter.schema.json](../../schema/2026-12-05/frontmatter.schema.json) | `https://dodonaresearch.com/crgp/schema/2026-12-05/frontmatter.schema.json` |

A copy of each schema also sits at the root of the `schema/` folder, for implementations
that validate against the current version.

## The proposal record

Every proposal carries a record that **MUST** be valid against the proposal schema
([Amendments](base/amendments.md#the-proposal-record)). The schema allows no properties
beyond those listed.

| Field | Schema | Required |
|---|---|---|
| `id` | `string`, pattern `^[0-9]{8}-[0-9]{4}$` | Yes |
| `date` | `string`, format `date-time` | Yes |
| `host` | `string` | Yes |
| `status` | `string`, one of `proposed`, `applied`, `rejected`, `superseded` | Yes |
| `decided` | `string`, format `date-time` | No |
| `summary` | `string`, at least one character | Yes |
| `files` | `array` of `string`, at least one item | Yes |
| `patch` | `string` | Yes |
| `covers_until` | `number` | No |
| `added_lines` | `integer`, minimum 0 | Yes |
| `removed_lines` | `integer`, minimum 0 | Yes |
| `notes` | `integer`, minimum 0 | No |
| `drift` | `integer`, minimum 0 | No |
| `flags` | `array` of `string` | No |

### Rules beside the schema

These rules apply to every record and are not expressed in the schema:

* `decided` **MUST** be present whenever `status` is not `proposed`.
* `id` **MUST** be unique among the proposals of the context.
* Every entry of `files` **MUST** be a context path naming a context file, and the
  entries **MUST** be exactly the files the patch touches and the bases cover.
* `added_lines` and `removed_lines` **MUST** equal the counts in the patch.
* `covers_until`, `notes` and `drift` are filled by capture
  ([Amendments](base/amendments.md#capture)), and are optional.
* Format assertions for `date-time` follow RFC 3339; a validator **SHOULD** enable format
  checking.

### A waiting proposal

```json
{
  "id": "20261205-1410",
  "date": "2026-12-05T14:10:07+00:00",
  "host": "tablewise-laptop-04",
  "status": "proposed",
  "summary": "Correct the rollback time in ops/deployment.md from two minutes to ten, after a cold-cache rollback today. Nothing removed.",
  "files": ["ops/deployment.md"],
  "patch": "20261205-1410.patch",
  "added_lines": 1,
  "removed_lines": 1,
  "flags": []
}
```

### A superseded proposal, flagged

```json
{
  "id": "20261201-0930",
  "date": "2026-12-01T09:30:44+00:00",
  "host": "tablewise-build-01",
  "status": "superseded",
  "decided": "2026-12-05T08:02:13+00:00",
  "summary": "Add ops/monitoring.md for the new alerting service.",
  "files": ["ops/monitoring.md"],
  "patch": "20261201-0930.patch",
  "added_lines": 13,
  "removed_lines": 0,
  "flags": [
    "fails check with 1 error(s): review will refuse it",
    "another proposal is already waiting for review"
  ]
}
```

### A proposal drafted by capture

```json
{
  "id": "20261204-0600",
  "date": "2026-12-04T06:00:02+00:00",
  "host": "tablewise-build-01",
  "status": "rejected",
  "decided": "2026-12-04T09:15:40+00:00",
  "summary": "Record the new staging database host in ops/hosting.md and remove the retired replica.",
  "files": ["ops/hosting.md"],
  "patch": "20261204-0600.patch",
  "covers_until": 1764826800,
  "added_lines": 2,
  "removed_lines": 3,
  "notes": 7,
  "drift": 1,
  "flags": []
}
```

### Invalid records

| Record | Why it is invalid |
|---|---|
| `"summary": ""` | The summary is empty |
| `"files": []` | A proposal touches at least one file |
| `"status": "approved"` | Not one of the four statuses |
| `"id": "2026-12-05-1410"` | Does not match `^[0-9]{8}-[0-9]{4}$` |
| `"reviewer": "alex"` | No properties beyond those listed are allowed |
| `"added_lines": -1` | Below the minimum |

## Frontmatter

The frontmatter block of a topic, project, readme or archive file is parsed into a JSON
object, one key per line ([Files](base/files.md#format)). That object **MUST** be valid
against the frontmatter schema.

| Key | Schema | Required |
|---|---|---|
| `title` | `string` containing a non-whitespace character | Yes |
| `kind` | `string`, one of `topic`, `project`, `readme`, `archive` | Yes |
| `purpose` | `string` containing a non-whitespace character | Yes |
| `routes` | `array` of non-empty `string`, at least one item | For `topic` and `project`; not allowed for `readme` and `archive` |
| `last_verified` | `string`, pattern `^[0-9]{4}-[0-9]{2}-[0-9]{2}$`, format `date` | Yes |
| `verified_note` | `string` containing a non-whitespace character | No |
| `repos` | `array` of non-empty `string`, at least one item | No |

The schema expresses the per-kind rule for `routes` with `if` and `then`: when `kind` is
`topic` or `project`, `routes` is required; when `kind` is `readme` or `archive`, it is
not allowed.

### Rules beside the schema

* `kind` **MUST** equal the kind the file's location gives it
  ([The context](base/context.md#classification)).
* `last_verified` **MUST** name a real calendar date and **MUST NOT** be later than the
  current date where the check runs. A validator **SHOULD** enable format checking, and
  **MUST** apply the calendar rule whether or not it does.
* The block itself **MUST** follow the line format of [Files](base/files.md#format): a
  block that cannot be parsed has no object to validate, and is a check error.

### Parsing a block

The block

```markdown
---
title: "Booking API"
kind: "project"
purpose: "What the booking API does, how it is built and the decisions that shape it."
routes: ["booking", "reservation", "availability", "payments"]
last_verified: "2026-11-28"
repos: ["booking-api"]
---
```

parses to the object

```json
{
  "title": "Booking API",
  "kind": "project",
  "purpose": "What the booking API does, how it is built and the decisions that shape it.",
  "routes": ["booking", "reservation", "availability", "payments"],
  "last_verified": "2026-11-28",
  "repos": ["booking-api"]
}
```

which is valid. So is this readme:

```json
{
  "title": "Project files",
  "kind": "readme",
  "purpose": "Index of per-project files. Load only the project you are working on.",
  "last_verified": "2026-12-05"
}
```

### Invalid frontmatter

| Block or object | Why it is invalid |
|---|---|
| `title: Monitoring` | Not a JSON value: strings are quoted |
| `"kind": "archive"` with `"routes": ["upgrade"]` | `routes` is not allowed on an archive record |
| `"kind": "topic"` without `routes` | `routes` is required on a topic file |
| `"routes": []` | At least one route |
| `"title": "   "` | Blank |
| `"last_verified": "28/11/2026"` | Not `YYYY-MM-DD` |
| `"owner": "platform"` | No keys beyond those listed are allowed |

## Validating

**Non-normative.** Both schemas validate with any draft 2020-12 validator. With Python's
`jsonschema` package:

```sh
python3 -c '
import json, sys
from jsonschema import Draft202012Validator, FormatChecker
schema = json.load(open("schema/2026-12-05/proposal.schema.json"))
record = json.load(open(sys.argv[1]))
Draft202012Validator(schema, format_checker=FormatChecker()).validate(record)
print("valid")
' .crgp/proposals/20261205-1410/20261205-1410.json
```

Turning a frontmatter block into the object to validate takes one JSON parse per line:

```python
import json
import re

def frontmatter(text):
    if not text.startswith("---\n"):
        raise ValueError("no frontmatter block")
    end = text.find("\n---\n", 4)
    if end < 0:
        raise ValueError("frontmatter block not closed")
    head = text[4:end]
    fields = {}
    for line in head.split("\n") if head else []:
        key, sep, raw = line.partition(": ")
        if not sep or not re.fullmatch(r"[a-z_]+", key):
            raise ValueError("expected 'key: <json value>'")
        if key in fields:
            raise ValueError("duplicate key " + key)
        fields[key] = json.loads(raw)
    return fields
```
