//! The production hierarchy: a project holds episodes, episodes hold scenes,
//! scenes hold shots. Every mutation sits behind the one registry.

use std::sync::Arc;

use serde_json::{json, Value};

use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface, Tier};

fn registry() -> Registry {
    let mut r = Registry::new();
    troupe_projects::register(&mut r).unwrap();
    r
}

fn ctx() -> Ctx {
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted("C:/tmp/troupe-projects-test")),
        Arc::new(Settings::default()),
        Actor::human(Surface::Cli),
        Surface::Cli,
    )
}

fn call(reg: &Registry, c: &Ctx, id: &str, args: Value) -> Value {
    reg.dispatch(c, &InvokeRequest::new(id).args(args), Approval::NotRequired)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
        .outcome
        .map(|o| o.data)
        .unwrap_or(Value::Null)
}

#[test]
fn a_project_holds_episodes_scenes_and_shots() {
    let reg = registry();
    let c = ctx();
    let project = call(&reg, &c, "project.create", json!({"title": "Glow Up", "kind": "microdrama", "brief": "a skincare drama"}));
    let pid = project["id"].as_str().unwrap();
    assert_eq!(project["state"], "draft");

    let ep = call(&reg, &c, "episode.add", json!({"project": pid, "title": "Episode 1"}));
    let eid = ep["id"].as_str().unwrap();
    assert_eq!(ep["seq"], 1);

    let sc = call(&reg, &c, "scene.add", json!({"episode": eid, "setting": "bathroom", "action": "looks in mirror", "dialogue": "Is that really me?"}));
    let sid = sc["id"].as_str().unwrap();
    assert_eq!(sc["setting"], "bathroom");

    let sh = call(&reg, &c, "shot.add", json!({"scene": sid, "prompt": "close-up of a woman at a bathroom mirror, morning light", "duration": 5}));
    assert_eq!(sh["state"], "draft");

    // project.get returns the whole tree.
    let tree = call(&reg, &c, "project.get", json!({"id": pid}));
    assert_eq!(tree["episodes"].as_array().unwrap().len(), 1);
    assert_eq!(tree["episodes"][0]["scenes"][0]["shots"][0]["prompt"], "close-up of a woman at a bathroom mirror, morning light");

    // project.list finds it.
    let list = call(&reg, &c, "project.list", json!({}));
    assert_eq!(list["projects"].as_array().unwrap().len(), 1);
}

#[test]
fn adding_to_a_missing_parent_is_a_clear_not_found() {
    let reg = registry();
    let c = ctx();
    let err = reg
        .dispatch(&c, &InvokeRequest::new("episode.add").args(json!({"project": "nope", "title": "x"})), Approval::NotRequired)
        .unwrap_err();
    assert_eq!(err.code(), "not_found");
    assert!(err.to_string().contains("no project"));
}

#[test]
fn deleting_a_project_is_destructive_and_needs_approval_for_an_agent() {
    let reg = registry();
    let mut c = ctx();
    let project = call(&reg, &c, "project.create", json!({"title": "Temp"}));
    let pid = project["id"].as_str().unwrap().to_string();

    c.actor = Actor::agent("claude");
    let err = reg
        .dispatch(&c, &InvokeRequest::new("project.delete").args(json!({"id": pid})), Approval::NotRequired)
        .unwrap_err();
    assert_eq!(err.code(), "approval_required");

    // The human approves the stored invocation (same store); an agent
    // presenting the token must be refused.
    let token = c.store.list_approvals(Some("pending")).unwrap()[0].token.clone();
    assert!(reg.approve(&c, &token).is_err(), "an agent must not approve");
    let mut hc = c.clone();
    hc.actor = Actor::human(Surface::Cli);
    hc.surface = Surface::Cli;
    reg.approve(&hc, &token).unwrap();
    assert!(c.store.get_project(&pid).unwrap().is_none());
}

#[test]
fn series_plan_is_a_remote_capability_with_a_plan() {
    let reg = registry();
    let c = ctx();
    let project = call(&reg, &c, "project.create", json!({"title": "Mini series", "kind": "series"}));
    let pid = project["id"].as_str().unwrap();
    let r = reg.dispatch(&c, &InvokeRequest::new("series.plan").args(json!({"project": pid, "episodes": 2})).dry_run(true), Approval::NotRequired).unwrap();
    assert!(r.dry_run);
    let plan = r.plan.unwrap();
    assert!(plan.estimated_usd.is_some());
    assert!(plan.requires_approval);
    assert_eq!(reg.get("series.plan").unwrap().tier, Tier::Remote);
}
