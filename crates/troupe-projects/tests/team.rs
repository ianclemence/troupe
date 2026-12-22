//! Property tests for the production team and the six-part prompt.

use std::sync::Arc;
use serde_json::json;
use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface};

fn full_registry() -> Registry {
    let mut r = Registry::new();
    troupe_media::register(&mut r).unwrap();
    troupe_projects::register(&mut r).unwrap();
    troupe_packs::register(&mut r).unwrap();
    r
}

fn ctx(dir: &std::path::Path) -> Ctx {
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted(dir)),
        Arc::new(Settings::default()),
        Actor::human(Surface::Cli),
        Surface::Cli,
    )
}

/// Issue 1: the six-part prompt has all six parts in the fixed order, and a
/// script with N lines gets N timestamped lines every 5 seconds.
#[test]
fn prop_six_part_prompt_order_and_timestamps() {
    for n in 1..=7usize {
        let lines: Vec<String> = (0..n).map(|i| format!("Line {i}")).collect();
        let a = troupe_projects::team::PromptArgs { creator: None, camera: None, setting: None, lines: Some(lines.clone()), dialogue: None, action: None, imperfections: None, audio: None };
        let p = troupe_projects::team::build_six_part_prompt(&a);
        let mut last = 0usize;
        for part in ["1. Camera.", "2. Setting.", "3. Creator.", "4. Script.", "5. Imperfections.", "6. Audio."] {
            let pos = p.find(part).unwrap_or_else(|| panic!("missing `{part}` in prompt:\n{p}"));
            assert!(pos >= last, "part `{part}` out of order");
            last = pos;
        }
        // Every line is quoted, and starts a new timestamp 5 seconds later.
        for line in &lines {
            let idx = p.find(&format!("\"{line}\"")).expect("line quoted in prompt");
            assert!(idx > p.find("4. Script.").unwrap() && idx < p.find("5. Imperfections.").unwrap(), "line `{line}` must sit in the script part");
        }
        let script_part = &p[p.find("4. Script.").unwrap()..p.find("5. Imperfections.").unwrap()];
        for i in 0..n {
            let (start, end) = (i * 5, i * 5 + 5);
            let ts = |secs: usize| format!("{:02}:{:02}", secs / 60, secs % 60);
            assert!(script_part.contains(&format!("{}-{} — ", ts(start), ts(end))), "line {i} needs span {}-{}: {script_part}", ts(start), ts(end));
        }
    }
}

/// Issue 1: the roster is complete: a director and the roles the brief
/// names, and only the roles that spend say so.
#[test]
fn prop_team_roster_and_cost_rules() {
    let reg = full_registry();
    let c = ctx(&std::env::temp_dir().join("troupe-team-prop"));
    let out = reg.dispatch(&c, &InvokeRequest::new("production.team").args(json!({})), Approval::NotRequired).unwrap().outcome.unwrap();
    let roles: Vec<String> = out.data["team"].as_array().unwrap().iter().map(|r| r["role"].as_str().unwrap().to_string()).collect();
    for needed in ["director", "scriptwriter", "casting & continuity", "cinematographer", "sound", "editor", "qa", "publisher"] {
        assert!(roles.contains(&needed.to_string()), "missing role `{needed}` in {roles:?}");
    }
    for r in out.data["team"].as_array().unwrap() {
        let role = r["role"].as_str().unwrap();
        if r["spends"].as_bool().unwrap_or(false) {
            assert!(r["spend_note"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "spending role `{role}` must say how it spends");
        }
    }
    // The publisher is human-only in the registry, not just in the roster.
    assert!(reg.get("studio.publish").map(|cap| cap.human_only).unwrap_or(true), "publishing must stay human-only");
}

/// Issue 1: the director plans without spending when the project is already
/// planned, rewrites shot prompts into the six-part format once, and reports
/// tasks per episode and the budget check.
#[test]
fn prop_production_plan_is_free_when_planned_and_idempotent() {
    let reg = full_registry();
    let dir = std::env::temp_dir().join(format!("troupe-team-plan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let c = ctx(&dir);
    let pid = reg
        .dispatch(&c, &InvokeRequest::new("project.create").args(json!({"title": "Hair", "kind": "microdrama", "brief": "a hair oil drama"})), Approval::NotRequired)
        .unwrap()
        .outcome
        .unwrap()
        .data["id"]
        .as_str()
        .unwrap()
        .to_string();
    let eid = reg.dispatch(&c, &InvokeRequest::new("episode.add").args(json!({"project": pid, "title": "Ep 1"})), Approval::NotRequired).unwrap().outcome.unwrap().data["id"].as_str().unwrap().to_string();
    let sid = reg.dispatch(&c, &InvokeRequest::new("scene.add").args(json!({"episode": eid, "setting": "lived-in bedroom", "action": "holds hair oil", "dialogue": "Okay, so humidity declared war on my hair."})), Approval::NotRequired).unwrap().outcome.unwrap().data["id"].as_str().unwrap().to_string();
    reg.dispatch(&c, &InvokeRequest::new("shot.add").args(json!({"scene": sid, "prompt": "close-up, she holds a small amber bottle", "duration": 5})), Approval::NotRequired).unwrap();

    // No episodes → planning call needed, but with a project that already has
    // episodes the plan is free: assert the second pass makes no text call
    // and rewrites nothing.
    let first = reg
        .dispatch(&c, &InvokeRequest::new("production.plan").args(json!({"project": pid, "budget_usd": 5.0})), Approval::Granted)
        .map(|r| r.outcome.unwrap())
        .unwrap();
    assert_eq!(first.data["planned_now"], false, "already-planned project must not call the writer");
    assert_eq!(first.data["prompts_rewritten"], 1);
    assert_eq!(first.data["budget_usd"], 5.0);
    assert_eq!(first.data["over_budget"], false);
    let prompt = reg.dispatch(&c, &InvokeRequest::new("project.get").args(json!({"id": pid})), Approval::NotRequired).unwrap().outcome.unwrap().data["episodes"][0]["scenes"][0]["shots"][0]["prompt"].as_str().unwrap().to_string();
    assert!(prompt.starts_with("1. Camera."), "shot prompt rewritten into six parts: {prompt}");
    assert!(prompt.contains("Okay, so humidity declared war on my hair.") || prompt.contains("close-up, she holds a small amber bottle"));
    let tasks = first.data["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["scenes"].as_array().unwrap().len(), 1);

    // Second pass: nothing left to rewrite (idempotent, still free).
    let second = reg.dispatch(&c, &InvokeRequest::new("production.plan").args(json!({"project": pid})), Approval::Granted).unwrap().outcome.unwrap();
    assert_eq!(second.data["prompts_rewritten"], 0, "six-part prompts must not be rewritten twice");
    // A tight budget is flagged before any spend.
    let tight = reg.dispatch(&c, &InvokeRequest::new("production.plan").args(json!({"project": pid, "budget_usd": 0.01})), Approval::Granted).unwrap().outcome.unwrap();
    assert_eq!(tight.data["over_budget"], true);
}

/// Issue 2: templates: built-ins parse, carry a category and tags, the two
/// UGC samples use all six parts, list filters work, add saves a user
/// template that get/list return, built-in ids cannot be overwritten, and
/// bad ids are refused.
#[test]
fn prop_template_library() {
    let reg = full_registry();
    let dir = std::env::temp_dir().join(format!("troupe-tpl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let c = ctx(&dir);
    let all = reg.dispatch(&c, &InvokeRequest::new("template.list").args(json!({})), Approval::NotRequired).unwrap().outcome.unwrap().data["templates"].as_array().unwrap().clone();
    let ids: Vec<&str> = all.iter().map(|t| t["id"].as_str().unwrap()).collect();
    for needed in ["ugc-hair-oil-chinese-bedroom", "ugc-hair-oil-indian-bedroom", "character-sheet-booktok-margo", "microdrama-reaction-shot"] {
        assert!(ids.contains(&needed), "built-in `{needed}` missing from {ids:?}");
    }
    for t in &all {
        assert!(t["category"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "template without category: {t}");
        assert!(t["tags"].as_array().map(|a| !a.is_empty()).unwrap_or(false), "template without tags: {t}");
    }
    for id in ["ugc-hair-oil-chinese-bedroom", "ugc-hair-oil-indian-bedroom"] {
        let full = reg.dispatch(&c, &InvokeRequest::new("template.get").args(json!({"id": id})), Approval::NotRequired).unwrap().outcome.unwrap().data;
        let p = full["prompt"].as_str().unwrap();
        let mut last = 0;
        for part in ["1. Camera.", "2. Setting.", "3. Creator.", "4. Script.", "5. Imperfections.", "6. Audio."] {
            let pos = p.find(part).unwrap_or_else(|| panic!("{id}: missing `{part}`"));
            assert!(pos >= last);
            last = pos;
        }
        assert!(full["negative"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
    }
    // Filter by category and tag.
    let ugc = reg.dispatch(&c, &InvokeRequest::new("template.list").args(json!({"category": "ugc"})), Approval::NotRequired).unwrap().outcome.unwrap().data["templates"].as_array().unwrap().clone();
    assert_eq!(ugc.len(), 2, "{ugc:?}");
    let tagged = reg.dispatch(&c, &InvokeRequest::new("template.list").args(json!({"tag": "booktok"})), Approval::NotRequired).unwrap().outcome.unwrap().data["templates"].as_array().unwrap().clone();
    assert_eq!(tagged.len(), 1);
    // Add a user template; it shows up with source=user.
    let added = reg.dispatch(&c, &InvokeRequest::new("template.add").args(json!({"id": "my-kitchen-sunscreen", "name": "Kitchen sunscreen", "description": "Sunscreen demo at the kitchen sink", "category": "ugc", "tags": ["UGC", "sunscreen"], "prompt": "1. Camera. ..."})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert_eq!(added["source"], "user");
    assert_eq!(added["tags"], json!(["sunscreen", "ugc"]), "tags are normalised");
    let got = reg.dispatch(&c, &InvokeRequest::new("template.get").args(json!({"id": "my-kitchen-sunscreen"})), Approval::NotRequired).unwrap().outcome.unwrap().data;
    assert_eq!(got["name"], "Kitchen sunscreen");
    assert!(dir.join("templates").join("my-kitchen-sunscreen.json").is_file());
    // Built-in ids are protected; bad ids are refused.
    let err = reg.dispatch(&c, &InvokeRequest::new("template.add").args(json!({"id": "ugc-hair-oil-chinese-bedroom", "name": "x", "description": "x", "prompt": "x"})), Approval::NotRequired).unwrap_err();
    assert_eq!(err.code(), "invalid_request");
    for bad in ["Bad_Id", "../escape", "", "has space"] {
        assert!(reg.dispatch(&c, &InvokeRequest::new("template.add").args(json!({"id": bad, "name": "x", "description": "x", "prompt": "x"})), Approval::NotRequired).is_err(), "id `{bad}` must be refused");
    }
}

/// The probe's `store.asset_counts_by_kind` agrees with counting the rows,
/// and `list_assets_for_run` returns exactly one run's assets.
#[test]
fn prop_asset_queries_agree_with_full_list() {
    let store = Store::open_in_memory().unwrap();
    for (i, run) in ["r1", "r1", "r2", "r3"].iter().enumerate() {
        store
            .insert_asset(&json!({"id": format!("a{i}"), "run_id": run, "kind": if i % 2 == 0 { "image" } else { "video" }, "path": format!("/tmp/{i}.bin"), "meta": {}, "created_at": troupe_core::now()}))
            .unwrap();
    }
    let all = store.list_assets(None, 1000).unwrap();
    let mut manual = std::collections::BTreeMap::new();
    for a in &all {
        *manual.entry(a["kind"].as_str().unwrap().to_string()).or_default() += 1;
    }
    assert_eq!(store.asset_counts_by_kind().unwrap(), manual);
    for run in ["r1", "r2", "r3", "missing"] {
        let expected: Vec<String> = all.iter().filter(|a| a["run_id"] == run).map(|a| a["id"].as_str().unwrap().to_string()).collect();
        let mut got: Vec<String> = store.list_assets_for_run(run, 100).unwrap().iter().map(|a| a["id"].as_str().unwrap().to_string()).collect();
        let mut exp = expected.clone();
        got.sort();
        exp.sort();
        assert_eq!(got, exp, "run {run}");
    }
}
