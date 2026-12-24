//! Connected accounts, scheduling, and visibility for social publishing.
//! No live provider calls: scheduled posts are only ever executed by a tick
//! after their account has been disconnected, which fails locally.

use std::sync::Arc;

use serde_json::json;
use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface};

fn ctx(dir: &std::path::Path) -> Ctx {
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted(dir)),
        Arc::new(Settings::default()),
        Actor::human(Surface::Cli),
        Surface::Cli,
    )
}

fn registry() -> Registry {
    let mut r = Registry::new();
    troupe_persona::register(&mut r).unwrap();
    r
}

fn call(reg: &Registry, c: &Ctx, id: &str, args: serde_json::Value) -> serde_json::Value {
    reg.dispatch(c, &InvokeRequest::new(id).args(args), Approval::NotRequired)
        .unwrap_or_else(|e| panic!("{id}: {e}"))
        .outcome
        .map(|o| o.data)
        .unwrap_or(serde_json::Value::Null)
}

#[test]
fn connect_masks_the_token_and_status_sees_the_account() {
    // Env tokens from the developer machine must not leak into the assertion.
    std::env::remove_var("TIKTOK_ACCESS_TOKEN");
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    let out = call(&reg, &c, "social.connect", json!({"platform": "tiktok", "label": "Main", "access_token": "tok_secret_123456789"}));
    let acct = &out["account"];
    assert_eq!(acct["id"], "tiktok:1");
    assert_eq!(acct["label"], "Main");
    let printed = serde_json::to_string(&out).unwrap();
    assert!(!printed.contains("tok_secret_123456789"), "raw token must never be returned: {printed}");
    assert!(acct["token_hint"].as_str().unwrap().contains('…'), "{acct}");

    let list = call(&reg, &c, "social.accounts", json!({}));
    assert_eq!(list["accounts"].as_array().unwrap().len(), 1);
    assert!(!serde_json::to_string(&list).unwrap().contains("tok_secret"), "list must mask too");

    let st = call(&reg, &c, "social.status", json!({}));
    let tt = st["platforms"].as_array().unwrap().iter().find(|p| p["platform"] == "tiktok").unwrap();
    assert_eq!(tt["configured"], true, "{st}");
    assert_eq!(tt["accounts"].as_array().unwrap().len(), 1);

    // The token lives only in the owner-only social.env file.
    let text = std::fs::read_to_string(dir.path().join("social.env")).unwrap();
    assert!(text.contains("TIKTOK_1_TOKEN=tok_secret_123456789"), "{text}");

    let gone = reg
        .dispatch(&c, &InvokeRequest::new("social.disconnect").args(json!({"account_id": "tiktok:1"})), Approval::Granted)
        .unwrap()
        .outcome
        .unwrap()
        .data;
    assert_eq!(gone["account_id"], "tiktok:1");
    // Slot is freed for reuse by the next connect.
    let again = call(&reg, &c, "social.connect", json!({"platform": "tiktok", "access_token": "tok_second_987654321"}));
    assert_eq!(again["account"]["id"], "tiktok:1");
}

#[test]
fn scheduling_queues_and_cancels_without_posting() {
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    std::fs::create_dir_all(c.paths.outputs()).unwrap();
    let file = c.paths.outputs().join("clip.mp4");
    std::fs::write(&file, b"fake mp4").unwrap();
    call(&reg, &c, "social.connect", json!({"platform": "youtube", "access_token": "yt_token_abcdef0123"}));

    let future = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let out = reg
        .dispatch(
            &c,
            &InvokeRequest::new("social.post")
                .args(json!({"file": file.to_string_lossy(), "caption": "hi", "accounts": [{"platform": "youtube", "account_id": "youtube:1", "visibility": "unlisted"}], "schedule_at": future}))
                .idempotency_key("sched-1"),
            Approval::Granted,
        )
        .unwrap()
        .outcome
        .unwrap()
        .data;
    let results = out["results"].as_array().unwrap();
    assert_eq!(results[0]["status"], "scheduled");
    let post_id = results[0]["id"].as_str().unwrap().to_string();

    let listed = call(&reg, &c, "social.scheduled", json!({}));
    let posts = listed["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0]["visibility"], "unlisted");
    assert_eq!(posts[0]["status"], "scheduled");

    // Not due yet: tick runs nothing.
    let ticked = call(&reg, &c, "social.tick", json!({}));
    assert_eq!(ticked["ran"].as_array().unwrap().len(), 0);

    // Cancel works; a second cancel conflicts.
    let cancelled = call(&reg, &c, "social.cancel_schedule", json!({"id": post_id}));
    assert_eq!(cancelled["status"], "cancelled");
    assert!(reg.dispatch(&c, &InvokeRequest::new("social.cancel_schedule").args(json!({"id": post_id})), Approval::NotRequired).is_err());
}

#[test]
fn tick_marks_a_due_post_failed_when_its_account_is_gone() {
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    // A due post pointing at an account that no longer exists fails locally
    // (no provider call is attempted).
    c.store.upsert_scheduled_post(&json!({
        "id": "post_due", "platform": "tiktok", "account_id": "tiktok:9", "account_label": "Gone",
        "file": "/nonexistent/clip.mp4", "caption": "x", "visibility": "public",
        "publish_at": "2000-01-01T00:00:00Z", "status": "scheduled",
    })).unwrap();
    let ticked = call(&reg, &c, "social.tick", json!({}));
    let ran = ticked["ran"].as_array().unwrap();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0]["status"], "failed");
    let row = c.store.get_scheduled_post("post_due").unwrap().unwrap();
    assert_eq!(row["status"], "failed");
    assert!(row["error"].as_str().unwrap().contains("no connected"), "{row}");
}

#[test]
fn visibility_is_normalized_per_platform() {
    assert_eq!(troupe_persona::social::normalize_visibility("tiktok", "PUBLIC").unwrap(), "public");
    assert_eq!(troupe_persona::social::normalize_visibility("tiktok", "private").unwrap(), "self_only");
    assert_eq!(troupe_persona::social::normalize_visibility("tiktok", "friends").unwrap(), "friends");
    assert_eq!(troupe_persona::social::normalize_visibility("youtube", "unlisted").unwrap(), "unlisted");
    assert!(troupe_persona::social::normalize_visibility("youtube", "friends").is_err());
    assert!(troupe_persona::social::normalize_visibility("tiktok", "everywhere").is_err());
}
