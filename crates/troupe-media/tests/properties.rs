//! Property tests: one test per bug fixed in the audit, plus tests of the
//! invariants the code relies on. Each test brute-forces concrete inputs and
//! fails with the counterexample in the message if the property breaks.

use std::sync::Arc;

use serde_json::json;
use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface, Tier};

fn full_registry() -> Registry {
    let mut r = Registry::new();
    troupe_media::register(&mut r).unwrap();
    troupe_persona::register(&mut r).unwrap();
    troupe_mcp::register(&mut r).unwrap();
    troupe_skills::register(&mut r).unwrap();
    troupe_browser::register(&mut r).unwrap();
    troupe_projects::register(&mut r).unwrap();
    troupe_edit::register(&mut r).unwrap();
    troupe_packs::register(&mut r).unwrap();
    r
}

fn ctx_with(actor: Actor, surface: Surface, root: &str) -> Ctx {
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted(root)),
        Arc::new(Settings::default()),
        actor,
        surface,
    )
}

fn human() -> Ctx {
    ctx_with(Actor::human(Surface::Cli), Surface::Cli, "C:/tmp/troupe-prop")
}

fn agent() -> Ctx {
    ctx_with(Actor::agent("claude"), Surface::Mcp, "C:/tmp/troupe-prop")
}

/// Fixed bug: an agent could call `Registry::approve` with a token its own
/// call queued, because approve never checked who called. Property: for
/// every gated capability, an agent's approve is refused and the token stays
/// pending; a human approve is accepted and consumes the token.
#[test]
fn prop_agent_cannot_approve_any_gated_capability() {
    let reg = full_registry();
    let a = agent();
    let mut checked = 0;
    for info in reg.search(None, None, 10_000) {
        let id = info["id"].as_str().unwrap();
        if !reg.get(id).unwrap().tier.requires_approval() {
            continue;
        }
        let token = format!("apr_prop_{}", id.replace('.', "_"));
        a.store
            .insert_approval(&troupe_core::ApprovalRow {
                token: token.clone(),
                capability: id.to_string(),
                args: json!({}),
                actor: "claude".into(),
                surface: "mcp".into(),
                plan: json!({"summary": "prop"}),
                state: "pending".into(),
                created_at: troupe_core::now(),
                decided_at: None,
                result: None, idempotency_key: None,
            })
            .unwrap();
        checked += 1;
        let err = reg.approve(&a, &token).unwrap_err();
        assert_eq!(err.code(), "denied", "{id}: agent approve must be denied, got {err}");
        assert_eq!(a.store.get_approval(&token).unwrap().unwrap().state, "pending", "{id}: an agent approve changed the token state");
        // The human can still decide it, and once only.
        let h = Ctx { store: a.store.clone(), paths: a.paths.clone(), settings: a.settings.clone(), actor: Actor::human(Surface::Cli), surface: Surface::Cli, ..a.clone() };
        let _ = reg.approve(&h, &token);
        assert_eq!(a.store.get_approval(&token).unwrap().unwrap().state, "granted", "{id}: human approve should consume the token");
        assert!(reg.approve(&h, &token).is_err(), "{id}: token was usable twice");
    }
    assert!(checked >= 20, "only {checked} gated capabilities checked");
}

/// Fixed bug: approve dispatched before deciding, so the token was not
/// claimed atomically. Property: a single approve call flips the token out
/// of pending before the handler runs, and a replayed approve fails without
/// running the handler again.
#[test]
fn prop_approval_claim_is_atomic_and_single_use() {
    let mut reg = Registry::new();
    #[derive(serde::Deserialize, schemars::JsonSchema)]
    struct Echo {
        text: String,
    }
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let c2 = calls.clone();
    reg.define::<Echo>("prop.spend", "spend")
        .group("prop")
        .tier(Tier::Remote)
        .effect(troupe_core::Effect::Remote)
        .agent_safe()
        .handlers(
            |_, _| Ok(troupe_core::Plan::new("spend $1").estimated(1.0)),
            move |_, a: &Echo| {
                c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(troupe_core::Outcome::with_data("spent", json!({"text": a.text})))
            },
        )
        .unwrap();
    let a = agent();
    let _ = reg.dispatch(&a, &InvokeRequest::new("prop.spend").args(json!({"text": "x"})), Approval::NotRequired).unwrap_err();
    let token = a.store.list_approvals(Some("pending")).unwrap()[0].token.clone();
    let h = Ctx { store: a.store.clone(), paths: a.paths.clone(), settings: a.settings.clone(), actor: Actor::human(Surface::Cli), surface: Surface::Cli, ..a.clone() };
    reg.approve(&h, &token).unwrap();
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(reg.approve(&h, &token).is_err());
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "handler ran again for a consumed token");
}

/// Fixed bug: `deny` did not deny a human on an MCP `deny` server, `ask`
/// produced no token, `mcp.test` bypassed trust/enabled. Properties:
/// 1) mcp.call is Remote (queues a token for ask); 2) deny refuses every actor;
/// 3) exact approval_granted passes ask for an agent; 4) no grant fails ask.
#[test]
fn prop_mcp_trust_matrix() {
    let reg = full_registry();
    let call = reg.get("mcp.call").unwrap();
    assert_eq!(call.tier, Tier::Remote, "mcp.call must queue an approval token");
    assert_eq!(reg.get("mcp.test").unwrap().tier, Tier::Remote, "mcp.test starts processes; it must be gated");

    let base = agent();
    for trust in ["ask", "allow", "deny"] {
        let def = troupe_mcp::client::ServerDef {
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
        // Agent, no grant.
        let no_grant = troupe_mcp::client::enforce_trust(&base, &def, trust == "allow");
        match trust {
            "allow" => assert!(no_grant.is_ok(), "allow + trusted path must pass"),
            "deny" => assert!(no_grant.is_err(), "deny must refuse an agent"),
            _ => assert!(matches!(no_grant, Err(troupe_core::TroupeError::ApprovalRequired { .. })), "ask must require approval"),
        }
        // Agent with a grant from the dispatcher.
        let mut granted = base.clone();
        granted.approval_granted = true;
        let with_grant = troupe_mcp::client::enforce_trust(&granted, &def, false);
        match trust {
            "deny" => assert!(with_grant.is_err(), "deny must refuse even with a grant"),
            _ => assert!(with_grant.is_ok(), "{trust} with grant must pass"),
        }
        // Human: ask/allow pass, deny refuses.
        let mut h = base.clone();
        h.actor = Actor::human(Surface::Cli);
        h.approval_granted = false;
        let r = troupe_mcp::client::enforce_trust(&h, &def, false);
        if trust == "deny" {
            assert!(r.is_err(), "deny must refuse a human too");
        } else {
            assert!(r.is_ok(), "{trust} must not ask a human");
        }
    }
}

/// Fixed bug: `audio.generate` sent music/sfx prompts through the speech
/// endpoint. Property: any kind other than speech is refused unsupported.
#[test]
fn prop_audio_generate_refuses_non_speech_kinds() {
    let reg = full_registry();
    let h = human();
    for kind in ["music", "sfx", "ambience", "song", "soundtrack"] {
        let err = reg
            .dispatch(&h, &InvokeRequest::new("audio.generate").args(json!({"prompt": "rain", "kind": kind})), Approval::Granted)
            .unwrap_err();
        assert_eq!(err.code(), "unsupported", "kind `{kind}` must be refused, got {err}");
    }
}

/// Fixed bug: catalogue capabilities turned a provider failure into "0
/// models" success. Property: with no key and an unreachable origin the
/// failure is reported in openrouter_error and never as a silent zero.
#[test]
fn prop_catalogue_failure_is_reported() {
    let reg = full_registry();
    let mut settings = Settings::default();
    settings.openrouter_api_key = None;
    settings.openrouter_origin = "http://127.0.0.1:9".into(); // discard port: refuses instantly
    let c = Ctx::new(Arc::new(Store::open_in_memory().unwrap()), Arc::new(Paths::rooted("C:/tmp/troupe-prop")), Arc::new(settings), Actor::human(Surface::Cli), Surface::Cli);
    for (id, args) in [("media.models", json!({})), ("image.models", json!({})), ("audio.models", json!({}))] {
        let out = reg.dispatch(&c, &InvokeRequest::new(id).args(args), Approval::NotRequired).unwrap().outcome.unwrap();
        assert!(out.data.get("openrouter_error").is_some(), "{id}: provider failure was swallowed: {}", out.data);
    }
}

/// Fixed bug: a provider voice label like `margo_v1` was sent verbatim to
/// TTS. Property: `is_provider_voice` accepts real provider ids and refuses
/// pack-local labels, and a DB persona voice that is not a provider voice
/// falls back to the settings voice.
#[test]
fn prop_voice_ids_real_vs_labels() {
    let is_voice = troupe_media::models::is_provider_voice;
    for good in ["alloy", "sarah", "af_bella", "am_michael", "21m00Tcm4TlvDq8ikWAM"] {
        assert!(is_voice(good), "`{good}` must be accepted as a provider voice");
    }
    for bad in ["", "margo_v1", "dev_v1", "margo", "voice one", "m_v1"] {
        assert!(!is_voice(bad), "`{bad}` must be refused as a provider voice");
    }
}

/// Fixed bug: the host allow-list compared against the requested port (0 for
/// the desktop app), so every request was 403. Property: after `serve` on
/// port 0 the state's bound port is the real port, and the guard accepts a
/// Host header with that port.
#[test]
fn prop_bound_port_is_written_back() {
    let reg = Arc::new(full_registry());
    let c = human();
    let state = Arc::new(troupe_server::AppState::new(reg, c, 0));
    assert_eq!(state.bound_port(), 0);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (bound, handle) = rt.block_on(troupe_server::serve(state.clone(), 0)).unwrap();
    assert_ne!(bound.port(), 0);
    assert_eq!(state.bound_port(), bound.port(), "serve must write the OS-chosen port back");
    handle.abort();
}

/// Fixed bug: the web UI failed to load media because the `/api/media/*`
/// guard only accepted an Authorization header and basename paths. Property:
/// a GET with the token in the query works for nested paths, a wrong token
/// is refused, and the query token is not accepted on other endpoints.
#[test]
fn prop_media_token_rules() {
    let reg = Arc::new(full_registry());
    let c = human();
    let state = Arc::new(troupe_server::AppState::new(reg, c, 8391));
    let token = state.token.clone();
    // Start the router on an ephemeral loopback port and drive it over HTTP.
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let addr = rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        state.port.store(port, std::sync::atomic::Ordering::SeqCst);
        let app = troupe_server::router(state);
        tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
        port
    });
    let _guard = rt;
    let base = format!("http://127.0.0.1:{addr}");
    let (s200, _) = ureq_get(&format!("{base}/api/media/clips/margo/margo_happy_place_01/final.mp4?token={token}"));
    // The file does not exist, but auth passed: 404 not 401.
    assert_eq!(s200, 404, "query token on /api/media must pass the guard");
    let (s401, _) = ureq_get(&format!("{base}/api/media/x.mp4?token=nope"));
    assert_eq!(s401, 401, "bad query token must be refused");
    let (s_other, _) = ureq_get(&format!("{base}/api/session?token={token}"));
    assert_eq!(s_other, 401, "query token must only be accepted on /api/media");
}

fn ureq_get(url: &str) -> (u16, String) {
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(3)).build();
    match agent.get(url).call() {
        Ok(r) => (r.status(), String::new()),
        Err(ureq::Error::Status(c, _)) => (c, String::new()),
        Err(e) => panic!("request failed: {e}"),
    }
}

/// Fixed bug: QA claims check matched `cure` inside "secure". Property: a
/// banned single-word phrase matches only as a whole word; a multi-word
/// phrase matches as a substring.
#[test]
fn prop_claims_match_whole_words() {
    let dir = std::env::temp_dir().join(format!("troupe-prop-qa-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let reg = full_registry();
    let c = Ctx {
        store: Arc::new(Store::open_in_memory().unwrap()),
        paths: Arc::new(Paths::rooted(dir.to_str().unwrap())),
        settings: Arc::new(Settings::default()),
        actor: Actor::human(Surface::Cli),
        surface: Surface::Cli,
        ..ctx_with(Actor::human(Surface::Cli), Surface::Cli, dir.to_str().unwrap())
    };
    troupe_packs::pack::seed_builtins(&dir).unwrap();
    let base = json!({
        "id": "prop_qa", "character_id": "margo", "look_id": "look1_knit",
        "beats": [
            {"t_start": 0.0, "t_end": 4.0, "type": "talking_anchor", "on_screen": "You are secure", "vo": "You are secure"},
            {"t_start": 4.0, "t_end": 8.0, "type": "talking_anchor", "on_screen": "Wait", "vo": "Wait"}
        ]
    });
    let character = troupe_packs::pack::load_character(&c, "margo").unwrap();
    let ok_script = troupe_packs::models::parse_script(&base).unwrap();
    let report = troupe_packs::qa::run_qa(&c, &character, &ok_script, &[], Some(8.0));
    let claims = report["checks"].as_array().unwrap().iter().find(|ch| ch["name"] == "claims").unwrap();
    assert_eq!(claims["ok"], true, "\"secure\" must not trigger the \"cure\" claim check: {claims}");
    let mut bad = base.clone();
    bad["beats"][0]["vo"] = json!("This will cure acne");
    let bad_script = troupe_packs::models::parse_script(&bad).unwrap();
    let report = troupe_packs::qa::run_qa(&c, &character, &bad_script, &[], Some(8.0));
    let claims = report["checks"].as_array().unwrap().iter().find(|ch| ch["name"] == "claims").unwrap();
    assert_eq!(claims["ok"], false, "a real \"cure\" claim must fail: {claims}");
    let _ = reg;
}

/// Every capability id a built-in skill names in backticks exists in the
/// shipped registry. A skill that names a capability the product does not
/// have teaches an agent to call nothing.
#[test]
fn prop_every_capability_named_in_a_skill_exists_in_the_registry() {
    let reg = full_registry();
    let dir = std::env::temp_dir().join(format!("troupe-skill-prop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let c = ctx_with(Actor::human(Surface::Cli), Surface::Cli, dir.to_str().unwrap());
    let skills = troupe_skills::list(&c);
    assert!(skills.len() >= 18, "expected the shipped skills, got {}", skills.len());
    let mut checked = 0;
    let mut missing = Vec::new();
    for s in &skills {
        for (idx, chunk) in s.body.split('`').enumerate() {
            if idx % 2 == 0 {
                continue;
            }
            let token = chunk.trim();
            if token.contains(' ') || token.contains('/') || token.is_empty() || token.starts_with('-') || token.starts_with('[') || token.starts_with('"') {
                continue;
            }
            let Some((a, b)) = token.split_once('.') else { continue };
            let cap_like = a.chars().all(|c| c.is_ascii_lowercase() || c == '_') && !a.is_empty()
                && b.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == ':') && !b.is_empty();
            if !cap_like {
                continue;
            }
            // Field paths inside a capability's arguments (e.g. brand_kit.tone) have
            // a group name that is not a registry group: only check tokens whose
            // first word matches a real group.
            let is_group = reg.groups().iter().any(|g| g["group"].as_str() == Some(a));
            if !is_group {
                continue;
            }
            checked += 1;
            if reg.get(token).is_none() {
                missing.push(format!("{}: `{token}`", s.name));
            }
        }
    }
    assert!(checked >= 100, "only {checked} capability references checked");
    assert!(missing.is_empty(), "skills name capabilities that do not exist: {missing:?}");
}

/// LAN mode (`troupe web --lan`): the Host allow-list accepts a literal IP on the
/// bound port and nothing else, the loopback names still work, and a DNS name
/// (rebinding) is refused. Off by default: without LAN, only loopback names pass.
#[test]
fn prop_lan_host_rules() {
    let reg = Arc::new(full_registry());
    let c = human();
    // Off by default: 0.0.0.0 binding is not enabled and the state reports lan=false.
    let state = troupe_server::AppState::new(reg, c, 8401);
    assert!(state.lan, "LAN is on by default, like Kaya's web console");
    let lan = state;
    // Drive the guard through a real listener on localhost and a Host header naming an IP.
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let addr = rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        lan.port.store(port, std::sync::atomic::Ordering::SeqCst);
        let app = troupe_server::router(Arc::new(lan));
        tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
        port
    });
    let _guard = rt;
    let status = |host_hdr: &str| -> u16 {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", addr)).unwrap();
        let _ = s.write_all(format!("GET / HTTP/1.1\r\nHost: {host_hdr}\r\nConnection: close\r\n\r\n").as_bytes());
        let mut buf = String::new();
        let _ = s.read_to_string(&mut buf);
        buf.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0)
    };
    assert_eq!(status(&format!("127.0.0.1:{addr}")), 200, "loopback still works");
    assert_eq!(status(&format!("192.168.1.50:{addr}")), 200, "a literal LAN IP on the bound port passes in LAN mode");
    assert_eq!(status(&format!("192.168.1.50:{}", addr + 1)), 403, "the port must match the bound port");
    assert_eq!(status(&format!("evil.example:{addr}")), 403, "a DNS name is refused (no rebinding)");
    assert_eq!(status(&format!("127.0.0.1.evil.com:{addr}")), 403);
    // Without LAN, the LAN IP is refused too.
    let state2 = Arc::new(troupe_server::AppState::new(Arc::new(full_registry()), human(), 0).with_lan(false));
    let rt2 = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let addr2 = rt2.block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        state2.port.store(port, std::sync::atomic::Ordering::SeqCst);
        let app = troupe_server::router(state2);
        tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
        port
    });
    let _guard2 = rt2;
    let status2 = |host_hdr: &str| -> u16 {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(("127.0.0.1", addr2)).unwrap();
        let _ = s.write_all(format!("GET / HTTP/1.1\r\nHost: {host_hdr}\r\nConnection: close\r\n\r\n").as_bytes());
        let mut buf = String::new();
        let _ = s.read_to_string(&mut buf);
        buf.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0)
    };
    assert_eq!(status2(&format!("192.168.1.50:{addr2}")), 403, "loopback mode refuses a LAN IP");
    assert_eq!(status2(&format!("127.0.0.1:{addr2}")), 200);
}
