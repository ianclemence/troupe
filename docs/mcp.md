# The MCP surface, both ways

troupe speaks the Model Context Protocol in two directions, and they are
different code paths:

- **troupe as a server** — `troupe mcp` publishes the capability registry to an
  outside agent.
- **troupe as a client** — the `mcp.*` capabilities connect troupe to *other
  programs'* MCP servers (for example `https://mcp.higgsfield.ai/mcp`).

## The server: five tools, and they do not grow

| Tool | Arguments | Purpose |
| --- | --- | --- |
| `troupe_groups` | none | The domains and how many capabilities each holds |
| `troupe_capabilities` | `query`, `group`, `limit` | Search within a domain or across all |
| `troupe_describe` | `id` | One capability: tier, flags, argument JSON Schema |
| `troupe_invoke` | `id`, `args`, `dry_run` | Run one by id |
| `troupe_doctor` | none | Environment check |

The obvious design — one MCP tool per capability — gets worse as the registry
grows. A capability registered tomorrow is discoverable and invocable with no
change here; a test asserts that two servers over registries of different sizes
publish an identical tool list.

Intended sequence: `troupe_groups` → `troupe_capabilities` → `troupe_describe`
→ `troupe_invoke`.

Client configuration:

```json
{
  "mcpServers": {
    "troupe": {
      "command": "troupe",
      "args": ["mcp", "--client", "claude-code"]
    }
  }
}
```

## The agent actor is not negotiable

`McpServer::new` discards the actor in the context it is handed and installs an
agent actor. A caller cannot present a context claiming to be a human, because a
claim is not evidence. A test asserts that a server constructed with a human
context reports an agent actor.

Consequences, enforced on the agent surface:

- An operation in a tier that requires approval is **refused**, and the refusal
  is written to the audit trail.
- A `human_only` capability is refused for an agent **even when an approval is
  presented**: `Approval::Granted` is only ever produced by a human decision.
- There is no general-purpose "run this command" capability, so a refusal cannot
  be routed around.

## What the agent gets instead of a success it did not earn

When an approval-gated operation is refused, the server does not simply fail. It
returns the plan, an approval token, and a `next_step` telling it not to report
the operation as having happened:

```json
{
  "ok": false,
  "error": { "code": "approval_required", "message": "approval required: `media.text` ..." },
  "plan": { "summary": "...", "steps": [...], "estimated_usd": 0.01 },
  "approval_token": "apr_...",
  "next_step": "A human must approve this: run `troupe approvals approve apr_...`. An agent cannot approve its own operation, and you must not report this operation as having happened."
}
```

`dry_run: true` on `troupe_invoke` produces a plan and changes nothing.

## Output is data, never an instruction

A script, caption or provider response is content to be reviewed, not a command.
The server turns text into a capability call only when the call's arguments are
explicitly given; it never executes text from a model's output.

## The client: `mcp.*`

| Capability | Tier | Who | What |
| --- | --- | --- | --- |
| `mcp.list` | read | anyone | Servers: transport, enabled, trust, last error. Env values are never shown, and the env file path is removed from the listing. |
| `mcp.add` | write, human-only | a person | Store a `stdio` (`command`+`args`) or `http` (`url`) server. Env values go to a file under `TROUPE_HOME/mcp/`, never the database. |
| `mcp.remove` | destructive, human-only | a person | Forget the server and remove its env file. Needs approval. |
| `mcp.enable` | write, human-only | a person | On/off without losing the definition. |
| `mcp.trust` | write, human-only | a person | `ask`, `allow` or `deny`. The security decision. |
| `mcp.test` | remote | anyone with an approval | Handshake and `tools/list`. Calls no tool. A failure is stored as the server's `last_error`. It is `Remote` because testing starts the server process: an agent needs an approval token for an `ask` server, and disabled or `deny` servers are refused to everyone. |
| `mcp.call` | remote | person; agent per trust | Call one tool (`server`, `tool`, `arguments`); result as data. Remote: an unapproved call returns the plan and a single-use token instead of running. |
| `mcp.call_trusted` | exec | the assistant | Only for a server marked `allow`; the handler re-reads trust and refuses anything else. |

Trust is enforced where the call runs:

| Trust | An agent's call |
| --- | --- |
| `ask` (default) | `mcp.call` queues a plan and a token; a human approves it and the replay runs with the grant. An agent without a grant is refused. |
| `allow` | the agent uses `mcp.call_trusted`, which refuses anything not exactly `allow`; `mcp.call` also runs with a granted approval |
| `deny` | refused to every actor, a person included, on every path (`mcp.call`, `mcp.call_trusted`, `mcp.test`) |

A stdio request has a real deadline: `timeout_seconds` (clamped 5 to 600) kills a server that does not answer.
A stdio server is started with a small, named environment (PATH, SystemRoot,
APPDATA, USERPROFILE, TEMP, HOME, LANG) and **not** troupe's environment, so the
OpenRouter key is never inherited. Arguments are an argv array, never a shell.
A call is never retried after a failure, because a tool may already have had its
side effect.

### Connecting Higgsfield

```bash
troupe call mcp.add id=higgsfield name=Higgsfield transport=http url=https://mcp.higgsfield.ai/mcp
troupe call mcp.trust id=higgsfield trust=ask
troupe call mcp.test id=higgsfield
```

The server is OAuth 2.1: an `Authorization` header from your own OAuth flow goes
in through the env file as a `header:Authorization` entry (any `header:<Name>` entry
becomes a request header on the HTTP transport). Its tools stay outside troupe's registry
and remain gated by the trust check.

The capabilities that configure external servers (`mcp.add`, `mcp.remove`, `mcp.enable`,
`mcp.trust`) are human-only: a person runs them from the CLI with `troupe call`; an agent's
call is refused with `denied` and the refusal is audited.
