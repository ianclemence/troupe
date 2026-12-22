---
name: mcp-client
description: >-
  Connect troupe to another program's MCP server with a trust level. Use when: "add an MCP
  server", "connect a tool", "trust an MCP server", "test an MCP server", "list MCP servers".
argument-hint: "[server-id] [tool]"
allowed-tools: troupe
---

# MCP client

Troupe can call tools on external MCP servers. Only a person configures them.

## Capabilities

- `mcp.list` shows configured servers (enabled, trust, last error; environment names only).
- `mcp.add`, `mcp.remove`, `mcp.enable`, `mcp.trust` are human-only. An agent asks the
  person to run them.
- `mcp.test` starts the server, performs the handshake and lists its tools. It is
  Remote: an unapproved call returns a plan and a token. Disabled and `deny` servers
  are refused.
- `mcp.call` is Remote. On an `ask` server it queues a single-use approval token; the
  human-approved replay carries the grant the handler checks. On an `allow` server use
  `mcp.call_trusted`, which only works for `allow`.
- `deny` refuses every actor on every path.

## Flow

1. The person adds a server with `mcp.add` (transport `stdio` with a command, or `http`
   with a URL). Secrets go in `env` and stay in an owner-only file, never the database.
2. `mcp.test` to see its tools.
3. The person sets `mcp.trust` to `ask`, `allow` or `deny`.
4. Call tools with `mcp.call`. Expect `approval_required` on `ask` for an agent.
