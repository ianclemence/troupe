//! The `mcp.*` capabilities: troupe as a client of other programs' MCP servers.
//!
//! Configuration (`mcp.add`, `mcp.trust`, `mcp.remove`, `mcp.enable`) is
//! human-only: an agent can never add a server for troupe to run or widen its
//! own access. `mcp.call` is Remote: for an `ask` server the dispatcher
//! queues a single-use approval token before the handler runs, and the
//! human-approved replay carries `approval_granted` for the trust check.
//! `mcp.call_trusted` stays Exec for `allow` servers. `mcp.test` is Remote
//! too, because testing starts the server process.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

use crate::client::{self, ServerDef};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListArgs {
    /// Optional: only servers for which this is true/false.
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddArgs {
    /// Stable id for the server.
    pub id: String,
    /// Display name.
    pub name: Option<String>,
    /// `stdio` or `http`.
    pub transport: Option<String>,
    /// Command for a stdio server.
    pub command: Option<String>,
    /// Arguments for a stdio server.
    pub args: Option<Vec<String>>,
    /// URL for an http server.
    pub url: Option<String>,
    /// Working directory.
    pub cwd: Option<String>,
    /// Environment: name -> value. Written to an owner-only file, never the database.
    pub env: Option<BTreeMap<String, String>>,
    /// Request timeout in seconds (5-600).
    pub timeout_seconds: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IdArgs {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EnableArgs {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TrustArgs {
    pub id: String,
    /// `ask`, `allow` or `deny`.
    pub trust: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CallArgs {
    /// Server id.
    pub server: String,
    /// Tool name on that server.
    pub tool: String,
    /// Tool arguments.
    pub arguments: Option<Value>,
    /// Use the trusted path (only for a server marked `allow`).
    pub trusted: Option<bool>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<ListArgs>("mcp.list", "List configured MCP servers")
        .description("Lists the external MCP servers troupe can call: transport, enabled, trust, and last error. Environment names only, never values.")
        .group("mcp")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_list, apply_list)?;

    registry
        .define::<AddArgs>("mcp.add", "Add or update an MCP server")
        .description("Validates and stores an external MCP server definition. A person only: an agent cannot configure a server for troupe to run.")
        .group("mcp")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .human_only()
        .handlers(plan_add, apply_add)?;

    registry
        .define::<IdArgs>("mcp.remove", "Remove an MCP server")
        .description("Forgets an MCP server and deletes its environment file. The program itself is not uninstalled.")
        .group("mcp")
        .tier(Tier::Destructive)
        .effect(Effect::Data)
        .human_only()
        .handlers(plan_remove, apply_remove)?;

    registry
        .define::<EnableArgs>("mcp.enable", "Enable or disable an MCP server")
        .description("Turns a configured server on or off without losing its definition.")
        .group("mcp")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .human_only()
        .handlers(plan_enable, apply_enable)?;

    registry
        .define::<TrustArgs>("mcp.trust", "Set a server's trust level")
        .description("Sets how an agent may call a server: `ask` (default, a human approves each call), `allow` (the agent may call its tools directly) or `deny` (not offered). This is the security decision.")
        .group("mcp")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .human_only()
        .handlers(plan_trust, apply_trust)?;

    registry
        .define::<IdArgs>("mcp.test", "Test an MCP server")
        .description("Starts or reaches the server, performs the initialize handshake and asks for its tools. Calls no tool. Costs nothing. Refuses disabled/denied servers; an agent testing an `ask` server needs a human's approval token like a call.")
        .group("mcp")
        .tier(Tier::Remote)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(plan_test, apply_test)?;

    registry
        .define::<CallArgs>("mcp.call", "Call a tool on an MCP server")
        .description("Calls one tool on an external server and returns its result as data. Remote-tier: an unapproved call (agent or human without a grant) returns the plan and a single-use approval token instead of running. On an `ask` server the human-approved replay carries the grant the handler checks; `allow` servers should use mcp.call_trusted; `deny` always refuses.")
        .group("mcp")
        .tier(Tier::Remote)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(plan_call, apply_call)?;

    registry
        .define::<CallArgs>("mcp.call_trusted", "Call a tool on a trusted MCP server")
        .description("The path for a server marked `allow`. Its handler re-reads the stored trust and refuses anything that is not exactly `allow`.")
        .group("mcp")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(plan_call, apply_call_trusted)?;

    Ok(())
}

fn find(ctx: &Ctx, id: &str) -> Result<ServerDef> {
    let row = ctx
        .store
        .get_mcp_server(id)?
        .ok_or_else(|| TroupeError::not_found(format!("no MCP server `{id}`")))?;
    Ok(ServerDef::from_row(&row))
}

fn plan_list(_: &Ctx, _: &ListArgs) -> Result<Plan> {
    Ok(Plan::new("List configured MCP servers"))
}

fn apply_list(ctx: &Ctx, a: &ListArgs) -> Result<Outcome> {
    let mut servers: Vec<Value> = ctx
        .store
        .list_mcp_servers()?
        .into_iter()
        .filter(|s| a.enabled.map(|want| s.get("enabled").and_then(Value::as_bool) == Some(want)).unwrap_or(true))
        .map(|mut s| {
            if let Some(obj) = s.as_object_mut() {
                // Never expose the env file path's contents; names only.
                obj.remove("env_path");
            }
            s
        })
        .collect();
    servers.sort_by(|a, b| a.get("name").and_then(Value::as_str).cmp(&b.get("name").and_then(Value::as_str)));
    Ok(Outcome::with_data(format!("{} server(s)", servers.len()), json!({"servers": servers})))
}

fn plan_add(ctx: &Ctx, a: &AddArgs) -> Result<Plan> {
    let transport = a.transport.clone().unwrap_or_else(|| if a.url.is_some() { "http".into() } else { "stdio".into() });
    if transport == "stdio" && a.command.is_none() {
        return Err(TroupeError::invalid("a stdio server needs a `command`"));
    }
    if transport == "http" && a.url.is_none() {
        return Err(TroupeError::invalid("an http server needs a `url`"));
    }
    let exists = ctx.store.get_mcp_server(&a.id)?.is_some();
    Ok(Plan::new(format!("{} MCP server `{}` ({transport})", if exists { "Update" } else { "Add" }, a.id))
        .step("Store the definition; values in `env` go to an owner-only file, never the database"))
}

fn apply_add(ctx: &Ctx, a: &AddArgs) -> Result<Outcome> {
    let transport = a.transport.clone().unwrap_or_else(|| if a.url.is_some() { "http".into() } else { "stdio".into() });
    let env_path = match &a.env {
        Some(env) => Some(client::write_env_file(ctx, &a.id, env)?),
        None => ctx.store.get_mcp_server(&a.id)?.and_then(|s| s.get("env_path").and_then(Value::as_str).map(str::to_string)),
    };
    let existing = ctx.store.get_mcp_server(&a.id)?;
    let row = json!({
        "id": a.id,
        "name": a.name.clone().or_else(|| existing.as_ref().and_then(|e| e.get("name").and_then(Value::as_str).map(str::to_string))).unwrap_or_else(|| a.id.clone()),
        "transport": transport,
        "command": a.command.clone(),
        "args": a.args.clone().map(|v| json!(v)).unwrap_or_else(|| json!([])),
        "url": a.url.clone(),
        "cwd": a.cwd.clone(),
        "env_path": env_path,
        "timeout_seconds": client::clamp_timeout(a.timeout_seconds.unwrap_or(120)),
        "trust": existing.as_ref().and_then(|e| e.get("trust").and_then(Value::as_str)).unwrap_or("ask"),
        "enabled": existing.as_ref().and_then(|e| e.get("enabled")).cloned().unwrap_or(json!(true)),
    });
    ctx.store.upsert_mcp_server(&row)?;
    Ok(Outcome::with_data(format!("server `{}` saved", a.id), row))
}

fn plan_remove(_: &Ctx, a: &IdArgs) -> Result<Plan> {
    Ok(Plan::new(format!("Remove MCP server `{}`", a.id))
        .step("The server definition is deleted and its environment file removed")
        .step("The program itself is not uninstalled")
        .destructive())
}

fn apply_remove(ctx: &Ctx, a: &IdArgs) -> Result<Outcome> {
    let def = find(ctx, &a.id)?;
    if let Some(path) = &def.env_path {
        let _ = std::fs::remove_file(path);
    }
    ctx.store.delete_mcp_server(&a.id)?;
    Ok(Outcome::with_data(format!("server `{}` removed", a.id), json!({"id": a.id})))
}

fn plan_enable(_: &Ctx, a: &EnableArgs) -> Result<Plan> {
    Ok(Plan::new(format!("{} server `{}`", if a.enabled { "Enable" } else { "Disable" }, a.id)))
}

fn apply_enable(ctx: &Ctx, a: &EnableArgs) -> Result<Outcome> {
    let row = ctx
        .store
        .get_mcp_server(&a.id)?
        .ok_or_else(|| TroupeError::not_found(format!("no MCP server `{}`", a.id)))?;
    let mut row = row;
    row["enabled"] = json!(a.enabled);
    ctx.store.upsert_mcp_server(&row)?;
    Ok(Outcome::with_data(format!("server `{}` enabled={}", a.id, a.enabled), row))
}

fn plan_trust(_: &Ctx, a: &TrustArgs) -> Result<Plan> {
    if !matches!(a.trust.as_str(), "ask" | "allow" | "deny") {
        return Err(TroupeError::invalid("trust must be `ask`, `allow` or `deny`"));
    }
    Ok(Plan::new(format!("Set server `{}` trust to `{}`", a.id, a.trust)))
}

fn apply_trust(ctx: &Ctx, a: &TrustArgs) -> Result<Outcome> {
    if !matches!(a.trust.as_str(), "ask" | "allow" | "deny") {
        return Err(TroupeError::invalid("trust must be `ask`, `allow` or `deny`"));
    }
    let mut row = ctx
        .store
        .get_mcp_server(&a.id)?
        .ok_or_else(|| TroupeError::not_found(format!("no MCP server `{}`", a.id)))?;
    row["trust"] = json!(a.trust);
    ctx.store.upsert_mcp_server(&row)?;
    Ok(Outcome::with_data(format!("server `{}` trust is `{}`", a.id, a.trust), json!({"id": a.id, "trust": a.trust})))
}

fn plan_test(_: &Ctx, a: &IdArgs) -> Result<Plan> {
    Ok(Plan::new(format!("Test server `{}`", a.id))
        .step("Start or reach the server and perform the initialize handshake")
        .step("List its tools; call none"))
}

fn apply_test(ctx: &Ctx, a: &IdArgs) -> Result<Outcome> {
    let def = find(ctx, &a.id)?;
    match client::list_tools(ctx, &def) {
        Ok(tools) => Ok(Outcome::with_data(
            format!("{} tools", tools.len()),
            json!({"server": def.id, "tools": tools.iter().map(|t| json!({"name": t.name, "description": t.description})).collect::<Vec<_>>()}),
        )),
        Err(e) => {
            let mut row = ctx.store.get_mcp_server(&def.id)?.unwrap_or(Value::Null);
            if let Some(obj) = row.as_object_mut() {
                obj.insert("last_error".into(), json!(e.to_string()));
            }
            let _ = ctx.store.upsert_mcp_server(&row);
            Err(e)
        }
    }
}

fn plan_call(_: &Ctx, a: &CallArgs) -> Result<Plan> {
    let args = a.arguments.clone().unwrap_or_else(|| json!({}));
    Ok(Plan::new(format!("Call `{}` on MCP server `{}`", a.tool, a.server))
        .step("Start or reach the server and invoke the tool")
        .step("Return its result as data")
        .data(json!({"server": a.server, "tool": a.tool, "arguments": args})))
}

fn apply_call(ctx: &Ctx, a: &CallArgs) -> Result<Outcome> {
    let def = find(ctx, &a.server)?;
    // `deny` refuses everyone; an agent on `ask` runs only with a granted
    // approval on this invocation (Remote tier queued the token; the
    // dispatcher set ctx.approval_granted on the approved replay).
    client::enforce_trust(ctx, &def, a.trusted.unwrap_or(false))
        .map_err(|e| match e {
            TroupeError::ApprovalRequired { reason, .. } => TroupeError::ApprovalRequired {
                capability: format!("mcp.call:{}:{}", a.server, a.tool),
                reason,
                token: None,
            },
            other => other,
        })?;
    let result = client::call_tool(ctx, &def, &a.tool, a.arguments.clone().unwrap_or_else(|| json!({})))?;
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .map(|c| c.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
    if is_error {
        return Err(TroupeError::provider(text));
    }
    Ok(Outcome::with_data(
        format!("`{}` returned", a.tool),
        json!({"server": a.server, "tool": a.tool, "text": text, "raw": result}),
    ))
}

fn apply_call_trusted(ctx: &Ctx, a: &CallArgs) -> Result<Outcome> {
    let def = find(ctx, &a.server)?;
    if def.trust != "allow" {
        return Err(TroupeError::denied(format!(
            "server `{}` is not trusted (`{}`); mcp.call_trusted only works for `allow`",
            def.id, def.trust
        )));
    }
    let result = client::call_tool(ctx, &def, &a.tool, a.arguments.clone().unwrap_or_else(|| json!({})))?;
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .map(|c| c.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
    if is_error {
        return Err(TroupeError::provider(text));
    }
    Ok(Outcome::with_data(
        format!("`{}` returned", a.tool),
        json!({"server": a.server, "tool": a.tool, "text": text, "raw": result}),
    ))
}
