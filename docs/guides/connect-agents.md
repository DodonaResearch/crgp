# Connect agents

`crgp serve` is an MCP server. Connect it to an agent host and the agent can
route a task, read context files, check and audit the context, and propose
amendments, all without any tool that could change the context directly. This
guide gives the configuration for Claude Code, Codex and Cursor, then shows
exactly what an agent sees.

Every configuration runs the same command:

```sh
crgp serve --root /absolute/path/to/context
```

The server speaks MCP over stdio. The host starts it, one process per session,
and stops it when the session ends.

## Claude Code

Add it for every project with the CLI:

```sh
claude mcp add --scope user crgp -- crgp serve --root /home/alex/contexts/tablewise
```

Or for one project only, in the project's `.mcp.json`:

```json
{
  "mcpServers": {
    "crgp": {
      "command": "crgp",
      "args": ["serve", "--root", "/home/alex/contexts/tablewise"]
    }
  }
}
```

Start a new session and run `/mcp` to confirm `crgp` is connected.

## Codex

In `~/.codex/config.toml`:

```toml
[mcp_servers.crgp]
command = "crgp"
args = ["serve", "--root", "/home/alex/contexts/tablewise"]
```

Start a new Codex session; the `crgp` tools are available to it.

## Cursor

In `.cursor/mcp.json` for one project, or `~/.cursor/mcp.json` for all of
them:

```json
{
  "mcpServers": {
    "crgp": {
      "command": "crgp",
      "args": ["serve", "--root", "/home/alex/contexts/tablewise"]
    }
  }
}
```

Open Cursor's MCP settings to confirm the server is running.

## Other hosts

Any MCP host that can launch a stdio server works. Give it the command `crgp`
and the arguments `serve`, `--root` and the context's absolute path.

## Getting the command right

* **Use an absolute path for `--root`.** Hosts start servers from a working
  folder of their choosing. Without `--root`, `crgp` falls back to the
  `CRGP_ROOT` environment variable, then the nearest folder upwards holding
  `crgp.toml`, then the current folder, which may not be the context.
* **Make sure the host can find `crgp`.** `cargo install` puts it in
  `~/.cargo/bin`. If the host does not inherit your shell's `PATH`, give the
  full path as the command, such as `/home/alex/.cargo/bin/crgp`.
* **Point every host at the same context.** The value of a shared context is
  that every host reads the same text.

## What the agent sees

### Server instructions

When the host connects, the server introduces itself with instructions that
most hosts show to the model:

```json
{
  "protocolVersion": "2025-06-18",
  "capabilities": {
    "prompts": {},
    "resources": {},
    "tools": {}
  },
  "serverInfo": {
    "name": "crgp",
    "version": "0.1.0"
  },
  "instructions": "This server gives read access to a CRGP context and lets you propose changes to it. Start with the routing index (OPERATIONS.md) or the route tool, then read only the files your task needs. Record new facts with propose_amendment; a steward applies or rejects proposals from the command line, so no tool here can change the context directly."
}
```

### Resources

Every context file is a resource, with a `crgp://context/` URI, its title, a
description built from its purpose and kind, and metadata an agent can use to
choose files without reading them:

```json
{
  "uri": "crgp://context/ops/deployment.md",
  "name": "ops/deployment.md",
  "title": "Deployment",
  "description": "How services are built, released and rolled back, and who approves a release. (topic)",
  "mimeType": "text/markdown",
  "_meta": {
    "kind": "topic",
    "last_verified": "2026-12-05",
    "path": "ops/deployment.md",
    "purpose": "How services are built, released and rolled back, and who approves a release.",
    "routes": [
      "deploy",
      "release",
      "rollback",
      "environments",
      "CI"
    ],
    "tokens": 410
  }
}
```

### Tools

| Tool | What it does | Changes anything? |
|---|---|---|
| `route` | Ranks files for a task and estimates the load | No |
| `search` | Finds files by title, purpose, routes, repos and headings | No |
| `read_file` | Reads one context file by its context-relative path | No |
| `check` | Validates the context and returns errors, warnings and measures | No |
| `audit` | Reports the measures against their limits | No |
| `list_proposals` | Lists proposals and their states | No |
| `propose_amendment` | Writes a proposal for a steward to review | Writes a proposal; never changes the context |

Input schemas and outputs for each are in the
[MCP server reference](../reference/mcp-server.md#tools).

### Prompts

| Prompt | Arguments | What it guides |
|---|---|---|
| `amend` | `fact` (optional) | Recording a new fact or decision: find its one home, make the smallest edit, prune, propose |
| `prune` | `files` (optional) | Finding stale, duplicated or narrative text in the files opened for a task, and proposing its removal |

## A session, end to end

```mermaid
sequenceDiagram
    autonumber
    participant Host as Agent host
    participant Agent
    participant Srv as crgp serve
    participant Ctx as Context files
    participant St as State folder
    Host->>Srv: start (stdio), initialize
    Srv-->>Host: capabilities, instructions
    Host->>Srv: resources/list
    Srv->>Ctx: scoped snapshot
    Srv-->>Host: every context file with title, purpose, kind, tokens
    Agent->>Srv: tools/call route {"task": "where is the database password kept"}
    Srv-->>Agent: ops/secrets-locations.md, ops/hosting.md, 1,359 tokens
    Agent->>Srv: tools/call read_file {"path": "ops/secrets-locations.md"}
    Srv->>Ctx: read, no links followed
    Srv-->>Agent: file text
    Agent->>Srv: tools/call propose_amendment {files, summary}
    Srv->>St: publish proposal folder atomically
    Srv-->>Agent: proposal record, check errors, next step
    Note over St,Ctx: Only crgp review apply, run by a steward, writes to the context.
```

## Tell agents to use it

The MCP server makes the tools available; the root rules make agents use them.
Add a line like this to each host's root rules file:

```markdown
* Before work that touches infrastructure, deployment or shared services, call
  the crgp route tool with the task, then read only the files it returns.
* When you change something the context describes, record it with the crgp
  propose_amendment tool in the same session.
```

## Next steps

* [MCP server reference](../reference/mcp-server.md): every resource, tool
  and prompt in detail.
* [Review amendments](review-amendments.md): what the steward does with a
  proposal.
* [Security](../security/security.md): what the server can and cannot do.
