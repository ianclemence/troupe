//! Property tests for automation mode: limits, plan_first vs go, the next task the director picks.

use std::sync::Arc;
use serde_json::json;
use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface};

fn full_registry() -> Registry {
    let mut r = Registry::new();
    troupe_media::register(&mut r).unwrap();
    troupe_edit::register(&mut r).unwrap();
    troupe_projects::register(&mut r).unwrap();
    r
}

fn ctx(dir: &std::path::Path) -> Ctx {
    Ctx::new(Arc::new(Store::open_in_memory().unwrap()), Arc::new(Paths::rooted(dir)), Arc::new(Settings::default()), Actor::human(Surface::Cli), Surface::Cli)
}

fn call(reg: &Registry, c: &Ctx, id: &str, args: serde_json::Value) -> serde_json::Value {
    reg.dispatch(c, &InvokeRequest::new(id).args(args), Approval::NotRequired).unwrap_or_else(|e| panic!("{id}: {e}")).outcome.map(|o| o.data).unwrap_or(serde_json::Value::Null)
}

fn project_with_episode(reg: &Registry, c: &Ctx, state: &str) -> (String, String) {
    let pid = call(reg, c, "project.create", json!({"title": "Hair drama", "kind": "microdrama", "brief": "a serum swap"})).get("id").unwrap().as_str().unwrap().to_string();
    let eid = call(reg, c, "episode.add", json!({"project": pid, "title": "Episode 1"})).get("id").unwrap().as_str().unwrap().to_string();
    let sid = call(reg, c, "scene.add", json!({"episode": eid, "setting": "bedroom", "action": "holds the bottle", "dialogue": "It's personal now."})).get("id").unwrap().as_str().unwrap().to_string();
    call(reg, c, "shot.add", json!({"scene": sid, "prompt": "close-up", "duration": 5}));
    let mut ep = c.store.get_episode(&eid).unwrap().unwrap();
    ep["state"] = json!(state);
    c.store.upsert_episode(&ep).unwrap();
    (pid, eid)
}

#[test]
fn prop_automation_add_validates_and_lists() {
    let reg = full_registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    let (pid, _) = project_with_episode(&reg, &c, "planned");
    // Bad schedule is refused, nothing saved.
    let err = reg.dispatch(&c, &InvokeRequest::new("automation.add").args(json!({"project": pid, "spec": "whenever"})), Approval::NotRequired).unwrap_err();
    assert_eq!(err.code(), "invalid_request");
    assert!(c.store.list_automations(Some(&pid)).unwrap().is_empty());
    assert!(reg.dispatch(&c, &InvokeRequest::new("automation.add").args(json!({"project": "nope", "spec": "daily 09:00"})), Approval::NotRequired).is_err());
    // Good one: saved with next run computed, limits clamped, mode parsed.
    let a = call(&reg, &c, "automation.add", json!({"project": pid, "spec": "daily 09:00", "mode": "go", "max_runs_per_day": 99, "budget_usd": 4.0, "max_failures": 0}));
    assert_eq!(a["mode"], "go");
    assert_eq!(a["max_runs_per_day"], 50, "clamped to 50");
    assert_eq!(a["max_failures"], 1, "clamped to at least 1");
    assert!(a["next_run_at"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "next run computed");
    let list = call(&reg, &c, "automation.list", json!({"project": pid}));
    assert_eq!(list["automations"].as_array().unwrap().len(), 1);
    // Update + pause/resume + remove.
    let upd = call(&reg, &c, "automation.update", json!({"id": a["id"], "spec": "every 6h", "max_runs_per_day": 2}));
    assert_eq!(upd["spec"], "every 6h"); assert_eq!(upd["max_runs_per_day"], 2);
    let paused = call(&reg, &c, "automation.enable", json!({"id": a["id"], "enabled": false}));
    assert_eq!(paused["enabled"], false);
    assert_eq!(c.store.due_automations("9999-01-01T00:00:00Z").unwrap().len(), 0, "paused automation is never due");
    let resumed = call(&reg, &c, "automation.enable", json!({"id": a["id"], "enabled": true}));
    assert_eq!(resumed["enabled"], true);
    call(&reg, &c, "automation.remove", json!({"id": a["id"]}));
    assert!(reg.dispatch(&c, &InvokeRequest::new("automation.remove").args(json!({"id": a["id"]})), Approval::NotRequired).is_err());
}

#[test]
fn prop_plan_first_queues_an_approval_and_never_spends() {
    let reg = full_registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    let (pid, _eid) = project_with_episode(&reg, &c, "planned");
    let a = call(&reg, &c, "automation.add", json!({"project": pid, "spec": "daily 09:00", "mode": "plan_first"}));
    // Make it due now and run the tick: it should produce a run and a pending approval, no spend.
    let mut row = c.store.get_automation(a["id"].as_str().unwrap()).unwrap().unwrap();
    row["next_run_at"] = json!("2000-01-01T00:00:00Z");
    c.store.upsert_automation(&row).unwrap();
    let ticked = call(&reg, &c, "automation.tick", json!({}));
    let ran = ticked["ran"].as_array().unwrap();
    assert_eq!(ran.len(), 1, "{ticked}");
    assert_eq!(ran[0]["mode"], "plan_first");
    assert_eq!(ran[0]["state"], "waiting_for_approval", "{ticked}");
    assert!(ran[0]["approval_token"].as_str().map(|t| t.starts_with("apr_")).unwrap_or(false), "plan_first queues an approval token: {ticked}");
    assert_eq!(ran[0]["task"]["task"], "produce", "the director picks the unproduced episode: {ticked}");
    assert_eq!(c.store.spend_total(None).unwrap(), 0.0, "plan_first spends nothing before approval");
    // The approval list has it waiting.
    let pending = c.store.list_approvals(Some("pending")).unwrap();
    assert!(pending.iter().any(|p| p.capability == "production.produce"), "{pending:?}");
    // Running again immediately: the previous run is not active (needs_approval), the next run was moved on, so no double start.
    let again = call(&reg, &c, "automation.tick", json!({}));
    assert_eq!(again["ran"].as_array().unwrap().len(), 0, "not due again until the next schedule: {again}");
}

#[test]
fn prop_limits_block_a_run() {
    let reg = full_registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    let (pid, _) = project_with_episode(&reg, &c, "planned");
    // Daily limit of 1: the first run uses it, a forced second run the same day is skipped.
    let a = call(&reg, &c, "automation.add", json!({"project": pid, "spec": "every 6h", "mode": "plan_first", "max_runs_per_day": 1}));
    let id = a["id"].as_str().unwrap().to_string();
    // A manual-run helper respects limits too.
    let first = reg.dispatch(&c, &InvokeRequest::new("automation.run_now").args(json!({"id": id})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert!(first.get("skipped").is_none(), "first run starts: {first}");
    let second = reg.dispatch(&c, &InvokeRequest::new("automation.run_now").args(json!({"id": id})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert_eq!(second["skipped"], true);
    assert!(second["why"].as_str().unwrap().contains("daily limit"), "{second}");
    // Failure pause: after max_failures the tick disables the automation.
    let a2 = call(&reg, &c, "automation.add", json!({"project": pid, "spec": "every 6h", "mode": "plan_first", "max_failures": 2, "max_runs_per_day": 10}));
    let id2 = a2["id"].as_str().unwrap().to_string();
    c.store.record_automation_attempt(&id2, None, Some("boom"), None, true).unwrap();
    c.store.record_automation_attempt(&id2, None, Some("boom"), None, true).unwrap();
    let r = reg.dispatch(&c, &InvokeRequest::new("automation.run_now").args(json!({"id": id2})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert_eq!(r["skipped"], true);
    assert_eq!(c.store.get_automation(&id2).unwrap().unwrap()["enabled"], false, "paused after max failures");
    // A per-automation budget counts only that automation's own runs. Spend on another
    // run does not use up its allowance.
    c.store.insert_spend(&troupe_core::SpendRow { id: "s1".into(), run_id: None, capability: "x".into(), model: "m".into(), provider: "p".into(), kind: "image".into(), estimated_usd: 5.0, actual_usd: Some(5.0), job_id: None, status: "completed".into(), output: None, created_at: troupe_core::now() }).unwrap();
    let a3 = call(&reg, &c, "automation.add", json!({"project": pid, "spec": "every 6h", "mode": "plan_first", "budget_usd": 5.1}));
    let r_other = reg.dispatch(&c, &InvokeRequest::new("automation.run_now").args(json!({"id": a3["id"]})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert!(r_other.get("skipped").is_none(), "spend outside the automation must not block it: {r_other}");
    // Now put spend on that automation's own run: its budget blocks the next task.
    let auto_mode = format!("automation:{}", a3["id"].as_str().unwrap());
    // Raise the settings cap so the global cap does not interfere with this check.
    let mut settings2 = (*c.settings).clone();
    settings2.budget_cap_usd = 100.0;
    let c = Ctx { settings: Arc::new(settings2), ..c.clone() };
    c.store.create_run("r_auto_spend", "auto", &auto_mode).unwrap();
    c.store.insert_spend(&troupe_core::SpendRow { id: "s2".into(), run_id: Some("r_auto_spend".into()), capability: "x".into(), model: "m".into(), provider: "p".into(), kind: "image".into(), estimated_usd: 5.0, actual_usd: Some(5.0), job_id: None, status: "completed".into(), output: None, created_at: troupe_core::now() }).unwrap();
    let r3 = reg.dispatch(&c, &InvokeRequest::new("automation.run_now").args(json!({"id": a3["id"]})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert_eq!(r3["skipped"], true, "budget block: {r3}");
    assert!(r3["why"].as_str().unwrap().contains("budget"), "{r3}");
}

#[test]
fn prop_director_picks_the_next_task_from_the_project_state() {
    let reg = full_registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    // No episodes -> plan.
    let pid = call(&reg, &c, "project.create", json!({"title": "Empty", "kind": "microdrama", "brief": "x"})).get("id").unwrap().as_str().unwrap().to_string();
    let a = call(&reg, &c, "automation.add", json!({"project": pid, "spec": "daily 09:00", "mode": "plan_first"}));
    // plan_first calls production.plan which is Remote: through run_now as a human it will queue an approval for production.plan, not error
    let r = reg.dispatch(&c, &InvokeRequest::new("automation.run_now").args(json!({"id": a["id"]})), Approval::NotRequired); 
    // The automation's director actor is an agent; plan is Remote → the tick surfaces the task. Either it produced a waiting report or bounced an approval-required error text; it must not report a generic failure.
    match r { Ok(o) => { let d = o.outcome.unwrap().data; assert!(d["task"]["task"] == "plan" || d["state"] == "waiting_for_approval" || d["error"].as_str().map(|s| s.contains("approval")).unwrap_or(false), "{d}"); }, Err(e) => assert!(e.code() == "approval_required" || e.to_string().contains("approval"), "{e}") }
}
