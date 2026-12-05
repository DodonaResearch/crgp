# Integrations

The Integrations extension lets third-party tools contribute instructions to a CRGP
context while keeping project files focused on their projects.

## Placement

* An integration's full instructions **MUST** live at user level, in a file or
  section each host loads once per session.
* A project file **MAY** carry a pointer section for the integration of no more than
  10 lines.
* An integration **MUST NOT** write into an alias file that imports the project file.

## Pointer sections

A pointer section starts with a level-two heading naming the integration and carries a
version marker, so the integration can replace it in place:

```markdown
## Example integration

<!-- example-integration: v16 -->

The full Example rule loads at user level; follow it. If it is not in your context,
call `example_status` once.
```

* The version marker **MUST** be an HTML comment of the form
  `<!-- <integration>: v<N> -->`.
* On upgrade, an integration **MUST** replace its section in place and **MUST**
  collapse any duplicate sections it finds.
* On uninstall, an integration **MUST** remove its section and any file it created
  that holds nothing else.

## Review

Integration text is instruction text. A steward **SHOULD** review an integration's
user-level instructions when it is installed and whenever its version changes.
