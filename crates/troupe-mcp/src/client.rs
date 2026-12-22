//! The MCP client: connect troupe to another program's MCP server.
//!
//! External tools are *not* troupe capabilities and are not trusted like them.
//! A server is configured with a transport (`stdio` or `http`), a command or
//! URL, and a trust level:
//!
//! | Trust | An agent's call |
//! | --- | --- |
//! | `ask` (default) | `mcp.call` is a Remote capability: the dispatcher queues the stored invocation and returns a plan + single-use token; a human approves the token and the replay runs with the granted approval visible to the handler (`ctx.approval_granted`). |
//! | `allow` | The agent may call directly through `mcp.call_trusted` (Exec), which re-reads the stored trust and refuses anything but `allow`. |
//! | `deny` | Refused for every actor on every path, including discovery (`mcp.test`). |
//!
//! Only a person may configure a server (`mcp.add`, `mcp.trust` are human-only).
//! Secrets live in an owner-only file, never in the database or the audit.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use troupe_core::{Ctx, Result, TroupeError};

/// One external server's definition.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ServerDef {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub cwd: Option<String>,
    pub env_path: Option<String>,
    pub timeout_seconds: u64,
    pub trust: String,
    pub enabled: bool,
}

impl ServerDef {
    pub fn from_row(v: &Value) -> Self {
        Self {
            id: v.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
            name: v.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
            transport: v.get("transport").and_then(Value::as_str).unwrap_or("stdio").to_string(),
            command: v.get("command").and_then(Value::as_str).map(str::to_string),
            args: v
                .get("args")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
                .or_else(|| v.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()))
                .unwrap_or_default(),
            url: v.get("url").and_then(Value::as_str).map(str::to_string),
            cwd: v.get("cwd").and_then(Value::as_str).map(str::to_string),
            env_path: v.get("env_path").and_then(Value::as_str).map(str::to_string),
            timeout_seconds: v.get("timeout_seconds").and_then(Value::as_u64).unwrap_or(120),
            trust: v.get("trust").and_then(Value::as_str).unwrap_or("ask").to_string(),
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        }
    }
}

/// One tool advertised by a server.
#[derive(Debug, Clone)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Speak to one stdio MCP server for a single request: start it with a small,
/// named environment (never troupe's own), perform `initialize`, then call.
pub fn stdio_call(def: &ServerDef, method: &str, params: Value) -> Result<Value> {
    let command = def
        .command
        .as_deref()
        .ok_or_else(|| TroupeError::invalid("stdio server has no `command`"))?;
    let env = read_env(def.env_path.as_deref())?;
    let mut cmd = Command::new(command);
    cmd.args(&def.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    for (k, v) in named_env() {
        cmd.env(k, v);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(cwd) = &def.cwd {
        cmd.current_dir(cwd);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| TroupeError::provider(format!("cannot start `{command}`: {e}")))?;
    let mut stdin = child.stdin.take().ok_or_else(|| TroupeError::internal("no stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| TroupeError::internal("no stdout"))?;
    // Drain stderr on a thread so a chatty server cannot block on a full pipe.
    if let Some(mut stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = [0u8; 4096];
            while matches!(stderr.read(&mut buf), Ok(n) if n > 0) {}
        });
    }
    // Responses arrive on a channel with a real deadline: `timeout_seconds`
    // is enforced here, not just stored (a hung server is killed below).
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                        if v.get("id").is_some() && tx.send(v).is_err() {
                            break;
                        }
                    }
                }
            }
        }
    });
    let read_response = |rx: &std::sync::mpsc::Receiver<Value>| -> Option<Value> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(clamp_timeout(def.timeout_seconds));
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return None;
            }
            match rx.recv_timeout(remaining) {
                Ok(v) => return Some(v),
                Err(_) => return None,
            }
        }
    };

    let init = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "troupe", "version": env!("CARGO_PKG_VERSION")}}
    });
    send(&mut stdin, &init)?;
    let _ = read_response(&rx);
    // The initialized notification, then the call.
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    send(&mut stdin, &note)?;
    let call = json!({"jsonrpc": "2.0", "id": 2, "method": method, "params": params});
    send(&mut stdin, &call)?;
    let response = read_response(&rx);
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    response.ok_or_else(|| TroupeError::provider(format!("server `{}` gave no response within {}s", def.name, clamp_timeout(def.timeout_seconds))))
}

fn send(stdin: &mut std::process::ChildStdin, msg: &Value) -> Result<()> {
    writeln!(stdin, "{}", msg).map_err(|e| TroupeError::provider(format!("write failed: {e}")))?;
    stdin.flush().map_err(|e| TroupeError::provider(format!("flush failed: {e}")))?;
    Ok(())
}

/// A minimal named environment: the system basics only, never troupe's keys.
fn named_env() -> Vec<(&'static str, std::ffi::OsString)> {
    let mut out = Vec::new();
    for k in ["PATH", "SystemRoot", "APPDATA", "USERPROFILE", "TEMP", "TMP", "HOME", "LANG"] {
        if let Some(v) = std::env::var_os(k) {
            out.push((k, v));
        }
    }
    out
}

fn read_env(path: Option<&str>) -> Result<Vec<(String, String)>> {
    let Some(path) = path else { return Ok(Vec::new()) };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let map: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap_or_default();
    Ok(map.into_iter().collect())
}

/// Call a tool on an HTTP MCP server (Streamable HTTP): one POST per message.
pub fn http_call(ctx: &Ctx, def: &ServerDef, method: &str, params: Value) -> Result<Value> {
    let url = def
        .url
        .as_deref()
        .ok_or_else(|| TroupeError::invalid("http server has no `url`"))?;
    let env = read_env(def.env_path.as_deref())?;
    let header = env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("header:Authorization"))
        .map(|(_, v)| v.clone());
    let headers: Vec<(String, String)> = env
        .iter()
        .filter(|(k, _)| k.starts_with("header:"))
        .map(|(k, v)| (k.trim_start_matches("header:").to_string(), v.clone()))
        .collect();
    let token = header.as_deref().map(|h| h.trim_start_matches("Bearer ").trim());
    let init = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "troupe", "version": env!("CARGO_PKG_VERSION")}}
    });
    let (_, _init_resp) = ctx.http.post_json_with_headers(url, token, &headers, &init).map_err(TroupeError::provider)?;
    let call = json!({"jsonrpc": "2.0", "id": 2, "method": method, "params": params});
    let (_, v) = ctx.http.post_json_with_headers(url, token, &headers, &call).map_err(TroupeError::provider)?;
    Ok(v)
}

/// Discover the tools a server advertises. Discovery starts the server
/// process too, so it is gated exactly like a call: disabled and `deny`
/// servers are refused for everyone, and an agent needs a granted approval
/// for an `ask` server (`mcp.test` is Remote-tier, so the dispatcher queues
/// the token before this handler ever runs unapproved).
pub fn list_tools(ctx: &Ctx, def: &ServerDef) -> Result<Vec<ToolDef>> {
    if !def.enabled {
        return Err(TroupeError::denied(format!("server `{}` is disabled", def.name)));
    }
    if def.trust == "deny" {
        return Err(TroupeError::denied(format!("server `{}` is denied", def.name)));
    }
    if ctx.actor.is_agent() && def.trust != "allow" && !ctx.approval_granted {
        return Err(TroupeError::ApprovalRequired {
            capability: format!("mcp.test:{}", def.id),
            reason: format!("server `{}` is marked `ask`: a human must approve testing it", def.name),
            token: None,
        });
    }
    let v = if def.transport == "stdio" {
        stdio_call(def, "tools/list", json!({}))?
    } else {
        http_call(ctx, def, "tools/list", json!({}))?
    };
    let tools = v
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(tools
        .into_iter()
        .map(|t| ToolDef {
            name: t.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
            description: t.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
            input_schema: t.get("inputSchema").cloned().unwrap_or(Value::Null),
        })
        .collect())
}

/// Call a tool on a server and return its result as data. Never retried: a
/// tool may already have had its side effect.
pub fn call_tool(ctx: &Ctx, def: &ServerDef, tool: &str, args: Value) -> Result<Value> {
    if !def.enabled {
        return Err(TroupeError::denied(format!("server `{}` is disabled", def.name)));
    }
    let params = json!({"name": tool, "arguments": args});
    let v = if def.transport == "stdio" {
        stdio_call(def, "tools/call", params)?
    } else {
        http_call(ctx, def, "tools/call", params)?
    };
    if let Some(err) = v.get("error") {
        return Err(TroupeError::provider(format!("{}: {err}", def.name)));
    }
    Ok(v.get("result").cloned().unwrap_or(Value::Null))
}

/// Enforce a server's trust level for the calling actor.
/// `deny` refuses every actor. A person is never asked for `ask`/`allow`
/// (they configured the server). An agent needs either the trusted path for
/// an `allow` server, or a human's granted approval on this invocation
/// (`ctx.approval_granted`, set by the dispatcher only for a replayed
/// approval token or an explicit human grant) for `ask` (and for `allow`
/// via the non-trusted path).
pub fn enforce_trust(ctx: &Ctx, def: &ServerDef, trusted_path: bool) -> Result<()> {
    if def.trust == "deny" {
        return Err(TroupeError::denied(format!("server `{}` is denied", def.name)));
    }
    if !ctx.actor.is_agent() {
        return Ok(());
    }
    match def.trust.as_str() {
        "allow" if trusted_path || ctx.approval_granted => Ok(()),
        "allow" => Err(TroupeError::denied(format!(
            "server `{}` is trusted; call the trusted path",
            def.name
        ))),
        _ if ctx.approval_granted => Ok(()),
        _ => Err(TroupeError::ApprovalRequired {
            capability: format!("mcp.call:{}:{}", def.id, def.name),
            reason: format!("server `{}` is marked `ask`: a human must approve this tool call", def.name),
            token: None,
        }),
    }
}

/// Write an env map to an owner-only file under the troupe home.
pub fn write_env_file(ctx: &Ctx, id: &str, env: &std::collections::BTreeMap<String, String>) -> Result<String> {
    let path = ctx.paths.mcp_env(id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string(env).unwrap_or_else(|_| "{}".into()))?;
    Ok(path.to_string_lossy().to_string())
}

/// How long a request may wait, clamped to 5..600 seconds.
pub fn clamp_timeout(t: u64) -> u64 {
    t.clamp(5, 600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_is_clamped() {
        assert_eq!(clamp_timeout(0), 5);
        assert_eq!(clamp_timeout(9999), 600);
        assert_eq!(clamp_timeout(120), 120);
    }

    #[test]
    fn trust_is_enforced_at_call_time() {
        let mut ctx = troupe_core::Ctx::new(
            std::sync::Arc::new(troupe_core::Store::open_in_memory().unwrap()),
            std::sync::Arc::new(troupe_core::Paths::rooted("C:/tmp/troupe-test")),
            std::sync::Arc::new(troupe_core::Settings::default()),
            troupe_core::Actor::agent("claude"),
            troupe_core::Surface::Mcp,
        );
        let mk = |trust: &str| ServerDef {
            id: "s".into(),
            name: "s".into(),
            transport: "stdio".into(),
            command: Some("x".into()),
            args: vec![],
            url: None,
            cwd: None,
            env_path: None,
            timeout_seconds: 30,
            trust: trust.into(),
            enabled: true,
        };
        assert!(enforce_trust(&ctx, &mk("ask"), false).is_err());
        assert!(enforce_trust(&ctx, &mk("deny"), true).is_err());
        assert!(enforce_trust(&ctx, &mk("allow"), true).is_ok());
        assert!(enforce_trust(&ctx, &mk("allow"), false).is_err());
        // Granted approval (a human approved this exact invocation) passes `ask`.
        let mut granted = ctx.clone();
        granted.approval_granted = true;
        assert!(enforce_trust(&granted, &mk("ask"), false).is_ok());
        // A human is never asked for `ask`/`allow`, but `deny` refuses everyone.
        ctx.actor = troupe_core::Actor::human(troupe_core::Surface::Cli);
        assert!(enforce_trust(&ctx, &mk("ask"), false).is_ok());
        assert!(enforce_trust(&ctx, &mk("deny"), false).is_err());
    }
}
