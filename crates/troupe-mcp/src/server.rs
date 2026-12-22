//! The MCP server: five discovery tools that read the registry.
//!
//! The surface is a constant, not a function of the catalogue. A capability
//! registered tomorrow is discoverable and invocable immediately, with no
//! change here:
//!
//! | Tool | Purpose |
//! | --- | --- |
//! | `troupe_groups` | Domains and how many capabilities each holds |
//! | `troupe_capabilities` | Search within a domain or across all |
//! | `troupe_describe` | One capability, with the JSON Schema of its arguments |
//! | `troupe_invoke` | Run one, by id |
//! | `troupe_doctor` | Environment check |
//!
//! `McpServer::new` discards any actor it is handed and installs an agent
//! actor: a claim is not evidence. The agent is never given an approval: a
//! gated call is refused, returns the plan and a token, and says so plainly.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Value};

use troupe_core::{
    Actor, Approval, Ctx, InvokeRequest, Registry, Surface, Tier, TroupeError,
};

pub const PROTOCOL_VERSION: &str = "2025-06-18";
pub const SERVER_NAME: &str = "troupe";

pub const INSTRUCTIONS: &str = "\
troupe produces AI UGC videos from personas. Its capabilities are organised into \
domains. Start with troupe_groups to see the domains, then troupe_capabilities to \
list what a domain offers, then troupe_describe before you invoke anything, so \
you know the tier and the exact argument shape. Read-tier capabilities run \
directly. An operation that spends credits or publishers requires a human's \
approval: it is refused here, recorded, and returned with a plan and an approval \
token. A human approves it in the troupe CLI, never an agent. Use troupe_invoke \
with dry_run true to see what an operation would do without doing it. Never \
report a refused operation as having happened.";

/// What a tool call produced.
pub enum ToolOutcome {
    Content(String),
    Failed(String),
    Protocol(i32, String),
}

/// The MCP server over the shared registry.
pub struct McpServer {
    registry: Arc<Registry>,
    ctx: Ctx,
    client: String,
}

impl McpServer {
    /// Build a server. The actor in `ctx` is **discarded** and replaced with an
    /// agent actor, so no caller can hand this server a human's authority.
    pub fn new(registry: Arc<Registry>, mut ctx: Ctx, client: impl Into<String>) -> Self {
        let client = client.into();
        ctx.actor = Actor::agent(client.clone());
        ctx.surface = Surface::Mcp;
        Self { registry, ctx, client }
    }

    /// Run one tool and return `(is_error, text)`.
    pub fn call(&self, name: &str, args: &Value) -> (bool, String) {
        match self.call_tool(name, args) {
            ToolOutcome::Content(t) => (false, t),
            ToolOutcome::Failed(t) => (true, t),
            ToolOutcome::Protocol(_, m) => (true, m),
        }
    }

    /// Handle one JSON-RPC message. Returns `None` for a notification.
    pub fn handle(&self, request: &Value) -> Option<Value> {
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let id = request.get("id").cloned();
        if id.is_none() || method.starts_with("notifications/") {
            return None;
        }
        let id = id?;
        match method {
            "initialize" => Some(Self::ok(id, self.initialize_result(request))),
            "ping" => Some(Self::ok(id, json!({}))),
            "tools/list" => Some(Self::ok(id, json!({"tools": tools()}))),
            "tools/call" => Some(self.tools_call(id, request.get("params").cloned().unwrap_or_else(|| json!({})))),
            "resources/list" => Some(Self::ok(id, json!({"resources": []}))),
            "resources/templates/list" => Some(Self::ok(id, json!({"resourceTemplates": []}))),
            "prompts/list" => Some(Self::ok(id, json!({"prompts": []}))),
            _ => Some(Self::error(id, -32601, &format!("unknown method `{method}`"))),
        }
    }

    fn initialize_result(&self, request: &Value) -> Value {
        let requested = request
            .pointer("/params/protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(PROTOCOL_VERSION);
        json!({
            "protocolVersion": requested,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        })
    }

    fn tools_call(&self, id: Value, params: Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        match self.call_tool(name, &args) {
            ToolOutcome::Content(t) => Self::ok(id, json!({"content": [{"type": "text", "text": t}], "isError": false})),
            ToolOutcome::Failed(t) => Self::ok(id, json!({"content": [{"type": "text", "text": t}], "isError": true})),
            ToolOutcome::Protocol(code, msg) => Self::error(id, code, &msg),
        }
    }

    fn call_tool(&self, name: &str, args: &Value) -> ToolOutcome {
        match name {
            "troupe_groups" => ToolOutcome::Content(self.groups()),
            "troupe_capabilities" => ToolOutcome::Content(self.capabilities(args)),
            "troupe_describe" => self.describe(args),
            "troupe_invoke" => self.invoke(args),
            "troupe_doctor" => ToolOutcome::Content(self.doctor()),
            other => ToolOutcome::Protocol(-32602, format!("unknown tool `{other}`")),
        }
    }

    fn groups(&self) -> String {
        let data = json!({ "groups": self.registry.groups(), "next_step": "Call troupe_capabilities with a group, or troupe_describe with an id." });
        data.to_string()
    }

    fn capabilities(&self, args: &Value) -> String {
        let query = args.get("query").and_then(Value::as_str);
        let group = args.get("group").and_then(Value::as_str);
        let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
        let caps = self.registry.search(query, group, limit);
        json!({
            "capabilities": caps,
            "next_step": "Call troupe_describe with an id to see its tier and argument schema, then troupe_invoke."
        })
        .to_string()
    }

    fn describe(&self, args: &Value) -> ToolOutcome {
        let Some(id) = args.get("id").and_then(Value::as_str) else {
            return ToolOutcome::Failed("`id` is required".into());
        };
        match self.registry.get(id) {
            Some(cap) => {
                let mut info = cap.info();
                info["next_step"] = json!("Call troupe_invoke with this id and arguments matching args_schema.");
                ToolOutcome::Content(info.to_string())
            }
            None => ToolOutcome::Failed(format!("no capability `{id}`")),
        }
    }

    fn invoke(&self, args: &Value) -> ToolOutcome {
        let Some(id) = args.get("id").and_then(Value::as_str) else {
            return ToolOutcome::Failed("`id` is required".into());
        };
        let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
        let capability_args = args.get("args").cloned().unwrap_or_else(|| json!({}));
        let req = InvokeRequest::new(id).args(capability_args).dry_run(dry_run);
        match self.registry.dispatch(&self.ctx, &req, Approval::NotRequired) {
            Ok(r) => {
                let mut data = r.to_json();
                if dry_run {
                    data["next_step"] = json!("This was a dry run; nothing changed. Call again with dry_run false to apply it.");
                }
                ToolOutcome::Content(data.to_string())
            }
            Err(e @ TroupeError::ApprovalRequired { .. }) => {
                // Refused, not failed silently: hand back the plan and the exact
                // token the dispatcher queued for this invocation.
                let token = match &e {
                    TroupeError::ApprovalRequired { token: Some(t), .. } => Some(t.clone()),
                    _ => None,
                };
                let mut body = json!({
                    "ok": false,
                    "error": e.to_json(),
                    "next_step": "A human must approve this in the troupe CLI before it can run. An agent cannot approve its own operation, and you must not report this operation as having happened.",
                });
                if let Some(plan) = token.as_ref().and_then(|t| self.ctx.store.get_approval(t).ok().flatten()).map(|a| a.plan) {
                    body["plan"] = plan;
                }
                if let Some(t) = token {
                    body["approval_token"] = json!(t);
                    body["next_step"] = json!(format!(
                        "A human must approve this: run `troupe approvals approve {t}`. An agent cannot approve its own operation, and you must not report this operation as having happened."
                    ));
                }
                ToolOutcome::Failed(body.to_string())
            }
            Err(e) => {
                let mut body = json!({"ok": false, "error": e.to_json()});
                if e.code() == "denied" {
                    body["next_step"] = json!("This capability is not available to agents. A human can run it from the CLI.");
                }
                ToolOutcome::Failed(body.to_string())
            }
        }
    }

    fn doctor(&self) -> String {
        let key_set = self.ctx.settings.api_key().map(|k| !k.is_empty()).unwrap_or(false);
        let checks = json!([
            {"name": "openrouter_key", "ok": key_set, "detail": if key_set { "OPENROUTER_API_KEY is set" } else { "OPENROUTER_API_KEY is not set" }},
            {"name": "capabilities", "ok": !self.registry.is_empty(), "detail": format!("{} capabilities", self.registry.len())},
            {"name": "budget_cap", "ok": true, "detail": format!("budget cap ${:.2}", self.ctx.settings.budget_cap_usd)},
        ]);
        json!({
            "ok": key_set,
            "server": SERVER_NAME,
            "version": env!("CARGO_PKG_VERSION"),
            "client": self.client,
            "checks": checks,
        })
        .to_string()
    }

    fn ok(id: Value, result: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }

    fn error(id: Value, code: i32, message: &str) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
    }
}

/// The tool list. Every tool has a schema; the list never grows with the registry.
pub fn tools() -> Vec<Value> {
    let empty = json!({"type": "object", "properties": {}});
    vec![
        json!({
            "name": "troupe_groups",
            "description": "List the capability domains and how many capabilities each contains.",
            "inputSchema": empty,
        }),
        json!({
            "name": "troupe_capabilities",
            "description": "Search capabilities, optionally within one domain or by free text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "group": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                }
            },
        }),
        json!({
            "name": "troupe_describe",
            "description": "Describe one capability: tier, risk flags, and the JSON Schema of its arguments.",
            "inputSchema": {
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"]
            },
        }),
        json!({
            "name": "troupe_invoke",
            "description": "Invoke a capability by id. A capability that requires approval is refused and returns its plan and an approval token for a human.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "args": {"type": "object"},
                    "dry_run": {"type": "boolean"}
                },
                "required": ["id"]
            },
        }),
        json!({
            "name": "troupe_doctor",
            "description": "Report the environment: whether the OpenRouter key is set, the capability count and the budget cap.",
            "inputSchema": empty,
        }),
    ]
}

/// A registry's capabilities grouped by domain, for a caller that wants a map.
pub fn catalogue(registry: &Registry) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for info in registry.search(None, None, 10_000) {
        let group = info.get("group").and_then(Value::as_str).unwrap_or("").to_string();
        let id = info.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        out.entry(group).or_default().push(id);
    }
    out
}

/// Whether a capability is remote and therefore approval-gated, for a caller
/// that wants to branch on it.
pub fn is_gated(registry: &Registry, id: &str) -> bool {
    registry
        .get(id)
        .map(|c| c.tier == Tier::Remote)
        .unwrap_or(false)
}
