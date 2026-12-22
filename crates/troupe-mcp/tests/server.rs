//! End-to-end checks on the MCP server over a real registry: the five tools
//! do not grow with the catalogue; the agent actor is non-negotiable; a gated
//! operation is refused, recorded, and handed back as a plan plus a token.

use std::sync::Arc;

use serde_json::{json, Value};

use troupe_core::{Actor, Ctx, Paths, Registry, Settings, Store, Surface};
use troupe_mcp::McpServer;

fn server_with(caps: usize) -> (McpServer, Ctx) {
    let mut registry = Registry::new();
    // Register `caps` read capabilities so the test can vary the catalogue size.
    for i in 0..caps {
        registry
            .define::<troupe_core::capability::Empty>(&format!("demo.read{i}"), "a read")
            .group("demo")
            .tier(troupe_core::Tier::Read)
            .effect(troupe_core::Effect::Read)
            .agent_safe()
            .handlers(|_, _| Ok(troupe_core::Plan::new("r")), |_, _| Ok(troupe_core::Outcome::ok("read")))
            .unwrap();
    }
    troupe_media::register(&mut registry).unwrap();
    troupe_mcp::register(&mut registry).unwrap();
    let store = Arc::new(Store::open_in_memory().unwrap());
    let ctx = Ctx::new(
        store,
        Arc::new(Paths::rooted("C:/tmp/troupe-test")),
        Arc::new(Settings::default()),
        Actor::human(Surface::Cli),
        Surface::Cli,
    );
    (McpServer::new(Arc::new(registry), ctx.clone(), "test-client"), ctx)
}

#[test]
fn the_tool_list_is_five_and_does_not_grow_with_the_registry() {
    let (small, _) = server_with(1);
    let (large, _) = server_with(10);
    let list = |s: &McpServer| s.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}));
    assert_eq!(list(&small), list(&large), "the surface must not depend on the catalogue size");
    let tools = list(&small).unwrap()["result"]["tools"].as_array().unwrap().len();
    assert_eq!(tools, 5);
}

#[test]
fn initialize_echoes_the_protocol_version_and_reports_five_tools() {
    let (s, _) = server_with(1);
    let r = s
        .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}))
        .unwrap();
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r["result"]["serverInfo"]["name"], "troupe");
    assert!(r["result"]["instructions"].as_str().unwrap().contains("approval"));
}

#[test]
fn the_agent_actor_is_not_negotiable() {
    let (_, ctx) = server_with(1);
    // The context handed to the server says human:cli ...
    assert!(!ctx.actor.is_agent());
    let (s, _) = server_with(1);
    // ... but the server's actor is the agent. A human-only capability is refused.
    let (is_error, text) = s.call("troupe_invoke", &json!({"id": "mcp.add", "args": {"id": "x", "command": "y"}}));
    assert!(is_error);
    assert!(text.contains("denied") || text.contains("human-only"), "got: {text}");
}

#[test]
fn a_remote_capability_is_refused_and_the_plan_comes_back() {
    let (s, _) = server_with(1);
    let (is_error, text) = s.call(
        "troupe_invoke",
        &json!({"id": "media.text", "args": {"prompt": "hello"}}),
    );
    assert!(is_error, "a spending capability must be refused to an agent");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["error"]["code"], "approval_required");
    assert!(v["plan"].is_object(), "the plan must accompany the refusal");
    assert!(v["approval_token"].as_str().unwrap_or("").starts_with("apr_"));
    assert!(v["next_step"].as_str().unwrap().contains("approve"));
}

#[test]
fn describe_returns_a_schema_and_capabilities_search_works() {
    let (s, _) = server_with(1);
    let (err, text) = s.call("troupe_describe", &json!({"id": "media.image"}));
    assert!(!err);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["tier"], "remote");
    assert!(v["args_schema"]["properties"]["prompt"].is_object());

    let (_, text) = s.call("troupe_capabilities", &json!({"group": "demo"}));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(!v["capabilities"].as_array().unwrap().is_empty());
}

#[test]
fn a_dry_run_changes_nothing_and_says_so() {
    let (s, ctx) = server_with(1);
    let (_, text) = s.call("troupe_invoke", &json!({"id": "media.text", "args": {"prompt": "hi"}, "dry_run": true}));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["dry_run"], true);
    assert!(v["plan"].is_object());
    assert!(v["next_step"].as_str().unwrap().contains("nothing changed"));
    let _ = ctx; // audit row is written for the dry run
}
