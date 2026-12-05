# Integrations

The Integrations extension lets third-party tools contribute instructions to the files
agents read, while keeping repository instruction files about their repositories. An
integration keeps its full instructions at user level and places, at most, a short
managed section in a repository instruction file. The section is marked by a heading and
a version line, so the integration can find, update and remove it without touching
anything else. This page specifies placement, the managed section format, and the
procedures for finding, updating and removing a section.

## Placement

* An integration's full instructions **MUST** live at user level, in a file or section
  that each host loads once per session.
* An integration **MAY** place one managed section in a repository instruction file. The
  section, from its heading to its last non-blank line, **MUST NOT** exceed 10 lines.
* An integration **MUST NOT** write into an alias file. An alias file contains only its
  import ([Hosts and enforcement](../base/hosts.md#alias-files)).
* An integration **MUST NOT** write into the context folder, except through a proposal.
* A managed section **SHOULD** be a pointer: it says that the full instructions load at
  user level and what to do if they are absent.

## The managed section

A managed section is a level-two heading naming the integration, followed by a version
line, followed by the section's body.

```markdown
## Lantern integration

Integration version: 16

The full Lantern rule loads at user level; follow it. If it is not in your context,
call `lantern_status` once.
```

```abnf
section-heading = "## " integration-name " integration"
version-line    = "Integration version: " version-number
version-number  = %x31-39 *DIGIT
integration-name = name-char *( *" " name-char )
name-char       = %x21-7E / %x80-10FFFF
```

* The **heading line** **MUST** be exactly `## `, the integration's name, and
  ` integration`. The name is the integration's own, in the capitalisation it chooses, and
  **MUST** be the same in every section the integration writes.
* The first non-blank line after the heading **MUST** be the **version line**:
  `Integration version: ` followed by a positive decimal integer without leading zeros.
  The integration **MUST** increase the number whenever the section's text changes.
* The section **extends** from its heading line up to, and excluding, the next line that
  is an ATX heading of level one or two (a line beginning with `# ` or `## `) outside a
  fenced code block, or to the end of the file.
* The body **MUST NOT** contain a heading of level one or two, and **SHOULD NOT** contain
  any heading.
* No comment syntax is used. The heading and the version line are the whole marker.

A fenced code block begins with a line of three or more backticks or tildes and ends with
the next line of at least as many of the same character. Lines inside a fenced code block
are never headings, version lines or section boundaries.

## Finding a section

An integration finds its sections in a file as follows:

1. Read the file as lines, tracking fenced code blocks.
2. A line outside any fenced code block whose text, with trailing whitespace removed,
   equals the integration's heading line begins one of its sections.
3. Each section extends as [The managed section](#the-managed-section) defines.
4. The section's version is the number on its version line. A section without a valid
   version line has version 0, which marks a section written before this format, or
   damaged.

An integration **MUST** recognise only sections whose heading names it. It **MUST NOT**
treat a section of another integration, or any other heading, as its own.

## Updating a section

```mermaid
flowchart TD
    A["Find the integration's sections"] --> B{"How many?"}
    B -- none --> C["Append the new section at the end of the file,<br/>separated by one blank line"]
    B -- "one or more" --> D{"Highest version found<br/>newer than the integration's own?"}
    D -- yes --> E["Leave the file unchanged and report"]
    D -- no --> F["Replace the first section in place<br/>with the new section"]
    F --> G["Remove every other section of this integration"]
    G --> H["Collapse the blank lines left at each join to one"]
    C --> I["Write the file atomically"]
    H --> I
```

* To install or upgrade, an integration **MUST** replace its first section in place with
  the new section and **MUST** remove every further section of its own, so that exactly one
  remains. When it finds none, it **MUST** append the section at the end of the file,
  separated from the preceding text by one blank line.
* It **MUST NOT** change any line outside its own sections, other than collapsing to a
  single blank line the blank lines left where a section was removed.
* It **SHOULD NOT** replace a section whose version is higher than its own, and **SHOULD**
  report that a newer version is installed.
* It **MUST** write the file atomically, and **MUST** preserve the file's metadata as
  [Applying amendments](../base/applying.md#file-metadata) requires of an apply.
* An integration that finds an earlier marker format inside its section, such as a
  comment, **MUST** remove it as part of replacing the section.

**Example.** Before and after an upgrade from version 15 to version 16, with a stray
duplicate collapsed:

```markdown
## Testing

Run `make test`.

## Lantern integration

Integration version: 15

The Lantern rule loads at user level.

## Lantern integration

Integration version: 15

The Lantern rule loads at user level.
```

```markdown
## Testing

Run `make test`.

## Lantern integration

Integration version: 16

The full Lantern rule loads at user level; follow it. If it is not in your context,
call `lantern_status` once.
```

## Removing a section

* To uninstall, an integration **MUST** remove every one of its sections from every file
  it wrote to, collapsing the blank lines left at each join to one.
* If a file the integration created holds nothing but whitespace after its sections are
  removed, the integration **MUST** delete that file.
* It **MUST NOT** delete a file it did not create, even when that file becomes empty.

## Review

Integration text is instruction text.

* A steward **SHOULD** review an integration's user-level instructions when it is installed
  and whenever its version changes.
* Repository instruction files **SHOULD** hold more about their project than about the
  integrations installed in them; the steward checks this as
  [project substance](../base/audit.md#steward-checks).
