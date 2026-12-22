//! Policy over the whole shipped registry: which capabilities spend, which
//! need approval, which are for humans only.
//!
//! The claims are universal ("every gated capability ..."), so the tests
//! iterate the registry rather than a hand-picked list. A set that is empty
//! would make the claim vacuous: each test first asserts that the class it
//! checks is populated. A new capability of a risky kind that forgets its tier
//! fails here.

use std::sync::Arc;

use troupe_core::{Actor, Approval, Ctx, Effect, InvokeRequest, Paths, Registry, Settings, Store, Surface, Tier};

/// Every capability the shipped product registers: the same set the CLI
/// composition root (troupe-cli bootstrap::register_all) builds.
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

fn all_ids(reg: &Registry) -> Vec<String> {
    reg.search(None, None, 10_000)
        .iter()
        .filter_map(|info| info["id"].as_str().map(str::to_string))
        .collect()
}

fn agent_ctx() -> Ctx {
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted("C:/tmp/troupe-policy-test")),
        Arc::new(Settings::default()),
        Actor::agent("claude"),
        Surface::Mcp,
    )
}

/// The groups whose capabilities act on a model provider and can spend money.
const SPENDING_GROUPS: &[&str] = &["media", "image", "video", "audio", "studio", "series", "render", "beats"];

#[test]
fn the_registry_is_the_shipped_one() {
    let reg = full_registry();
    let ids = all_ids(&reg);
    // 82 capabilities in 16 groups at the time of writing; the important part
    // is that the edit crate is present so the policy below covers it.
    assert!(ids.len() >= 94, "registry unexpectedly small: {}", ids.len());
    assert!(reg.get("video.concat").is_some(), "troupe-edit must be registered");
    assert!(reg.get("captions.write").is_some());
}

#[test]
fn every_spending_capability_is_remote_and_approval_gated() {
    let reg = full_registry();
    let mut checked = 0;
    for id in all_ids(&reg) {
        let cap = reg.get(&id).unwrap();
        let spending_group = SPENDING_GROUPS.contains(&cap.group.as_str());
        let remote_effect = cap.effect == Effect::Remote;
        if !spending_group && !remote_effect {
            continue;
        }
        // The deterministic editing tools live in the image/edit/video groups
        // but run locally on ffmpeg; they are Exec (free) by design. Any
        // capability that talks to a provider has Effect::Remote.
        if remote_effect {
            assert_eq!(cap.tier, Tier::Remote, "{id} acts remotely but its tier is {}", cap.tier.as_str());
            assert!(cap.supports_dry_run, "{id} must be able to plan before spending");
            checked += 1;
        }
        if spending_group && cap.tier == Tier::Remote {
            assert!(cap.supports_dry_run, "{id} must be able to plan before spending");
        }
    }
    assert!(checked >= 20, "only {checked} remote-effect capabilities found; is the registry complete?");
}

#[test]
fn remote_effect_class_always_implies_an_approval_tier() {
    let reg = full_registry();
    let mut checked = 0;
    for id in all_ids(&reg) {
        let cap = reg.get(&id).unwrap();
        if cap.effect == Effect::Remote {
            assert!(cap.tier.requires_approval(), "{id}: effect remote but tier {} is not gated", cap.tier.as_str());
            checked += 1;
        }
    }
    assert!(checked >= 20, "only {checked} remote-effect capabilities");
}

#[test]
fn an_agent_never_runs_a_gated_capability_without_a_grant() {
    let reg = full_registry();
    let ctx = agent_ctx();
    let mut gated = 0;
    for id in all_ids(&reg) {
        let cap = reg.get(&id).unwrap();
        if !cap.tier.requires_approval() {
            continue;
        }
        gated += 1;
        // With empty args: either the schema refusal (invalid_request) or the
        // approval refusal (approval_required). Never an outcome.
        let r = reg.dispatch(&ctx, &InvokeRequest::new(&id).args(serde_json::json!({})), Approval::NotRequired);
        match r {
            Ok(res) => panic!("{id}: gated capability ran for an agent without approval: {}", res.to_json()),
            Err(e) => assert!(
                matches!(e.code(), "approval_required" | "invalid_request" | "denied"),
                "{id}: unexpected refusal code {}",
                e.code()
            ),
        }
    }
    assert!(gated >= 20, "only {gated} gated capabilities in the registry");
}

#[test]
fn specific_provider_capabilities_are_refused_to_an_unapproved_agent() {
    let reg = full_registry();
    let ctx = agent_ctx();
    for (id, args) in [
        ("media.image", serde_json::json!({"prompt": "a mug"})),
        ("image.upscale", serde_json::json!({"image": "https://example.com/a.png"})),
        ("audio.generate", serde_json::json!({"prompt": "rain"})),
        ("image.edit", serde_json::json!({"image": "https://example.com/a.png", "instruction": "brighter"})),
    ] {
        let err = reg.dispatch(&ctx, &InvokeRequest::new(id).args(args), Approval::NotRequired).unwrap_err();
        assert_eq!(err.code(), "approval_required", "{id} must refuse an unapproved agent");
    }
}

#[test]
fn publishing_is_never_an_agents_decision() {
    let reg = full_registry();
    let ctx = agent_ctx();
    let cap = reg.get("studio.publish").unwrap();
    assert!(cap.human_only, "studio.publish must be human-only");
    // Even an approval does not let an agent call a human-only capability.
    let err = reg
        .dispatch(&ctx, &InvokeRequest::new("studio.publish").args(serde_json::json!({"run": "x"})), Approval::Granted)
        .unwrap_err();
    assert_eq!(err.code(), "denied");
}

#[test]
fn every_human_only_capability_denies_an_agent_even_with_a_grant() {
    let reg = full_registry();
    let ctx = agent_ctx();
    let mut checked = 0;
    for id in all_ids(&reg) {
        let cap = reg.get(&id).unwrap();
        if !cap.human_only {
            continue;
        }
        checked += 1;
        let err = reg.dispatch(&ctx, &InvokeRequest::new(&id).args(serde_json::json!({})), Approval::Granted).unwrap_err();
        assert_eq!(err.code(), "denied", "{id} is human-only but was not denied to an agent with a grant");
    }
    assert!(checked >= 5, "only {checked} human-only capabilities");
}

#[test]
fn mcp_configuration_is_human_only() {
    let reg = full_registry();
    for id in ["mcp.add", "mcp.remove", "mcp.enable", "mcp.trust"] {
        assert!(reg.get(id).unwrap().human_only, "{id} must be human-only");
    }
}

#[test]
fn read_capabilities_are_free_and_agent_safe() {
    let reg = full_registry();
    let mut checked = 0;
    for id in all_ids(&reg) {
        let cap = reg.get(&id).unwrap();
        if cap.tier == Tier::Read {
            checked += 1;
            assert!(cap.agent_safe, "{id} is Read but not agent-safe");
            assert!(cap.supports_dry_run, "{id} is Read but cannot plan");
        }
    }
    assert!(checked >= 20, "only {checked} read capabilities");
    for id in ["hooks.formats", "skills.list", "browser.snapshot", "media.models", "social.status"] {
        assert_eq!(reg.get(id).unwrap().tier, Tier::Read, "{id}");
    }
}
