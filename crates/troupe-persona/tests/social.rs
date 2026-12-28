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

#[test]
fn retrying_a_failed_post_reruns_it_and_records_the_new_failure_local() {
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    c.store.upsert_scheduled_post(&json!({
        "id": "post_retry", "platform": "tiktok", "account_id": "tiktok:9", "account_label": "Gone",
        "file": "/nonexistent/clip.mp4", "caption": "x", "visibility": "public",
        "publish_at": "2000-01-01T00:00:00Z", "status": "failed", "error": "earlier failure",
    })).unwrap();
    let out = reg
        .dispatch(
            &c,
            &InvokeRequest::new("social.retry_post").args(json!({"id": "post_retry"})).idempotency_key("retry-1"),
            Approval::Granted,
        )
        .unwrap()
        .outcome
        .unwrap()
        .data;
    assert_eq!(out["result"]["status"], "failed");
    let row = c.store.get_scheduled_post("post_retry").unwrap().unwrap();
    assert_eq!(row["status"], "failed");
    assert!(row["error"].as_str().unwrap().contains("no connected"), "{row}");

    // Retrying a non-failed post conflicts instead of double-posting.
    c.store.set_scheduled_post_status("post_retry", "posted", Some("abc"), None, None).unwrap();
    let err = reg
        .dispatch(
            &c,
            &InvokeRequest::new("social.retry_post").args(json!({"id": "post_retry"})).idempotency_key("retry-2"),
            Approval::Granted,
        )
        .unwrap_err();
    assert_eq!(err.code(), "conflict");
}

#[test]
fn stats_are_empty_and_only_three_publishing_platforms_are_supported() {
    std::env::remove_var("BLUESKY_APP_PASSWORD");
    std::env::remove_var("BLUESKY_HANDLE");
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    let st = call(&reg, &c, "social.stats", json!({}));
    assert_eq!(st["posts"].as_array().unwrap().len(), 0);

    // Previously connected credentials must not appear or enable publishing.
    std::env::set_var("BLUESKY_APP_PASSWORD", "legacy-placeholder");
    std::env::set_var("BLUESKY_HANDLE", "legacy.example");
    std::fs::write(dir.path().join("social.env"), "BLUESKY_1_TOKEN=legacy-placeholder\nBLUESKY_1_LABEL=Old account\nBLUESKY_1_USERID=legacy.example\n").unwrap();
    let status = call(&reg, &c, "social.status", json!({}));
    let platforms: Vec<_> = status["platforms"].as_array().unwrap().iter().map(|p| p["platform"].as_str().unwrap()).collect();
    assert_eq!(platforms, ["tiktok", "youtube", "instagram"]);
    assert_eq!(call(&reg, &c, "social.accounts", json!({}))["accounts"].as_array().unwrap().len(), 0);
    let err = reg.dispatch(&c, &InvokeRequest::new("social.connect").args(json!({"platform": "bluesky", "access_token": "legacy-placeholder"})), Approval::NotRequired).unwrap_err();
    assert_eq!(err.code(), "invalid_request");
    std::env::remove_var("BLUESKY_APP_PASSWORD");
    std::env::remove_var("BLUESKY_HANDLE");
    let yt = call(&reg, &c, "social.connect", json!({"platform": "youtube", "access_token": "yt_token_abcdef0123"}));
    assert_eq!(yt["account"]["platform"], "youtube");
    let err = reg.dispatch(&c, &InvokeRequest::new("social.connect").args(json!({"platform": "bluesky", "access_token": "legacy-placeholder"})), Approval::NotRequired).unwrap_err();
    assert_eq!(err.code(), "invalid_request");
    assert!(std::fs::read_to_string(dir.path().join("social.env")).unwrap().contains("YOUTUBE_1_TOKEN="), "unsupported connects must not overwrite credentials");
}

#[test]
fn bulk_scheduling_queues_every_item_spaced_by_the_interval() {
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    std::fs::create_dir_all(c.paths.outputs()).unwrap();
    let mut files = Vec::new();
    for i in 0..3 {
        let f = c.paths.outputs().join(format!("clip_{i}.mp4"));
        std::fs::write(&f, b"fake mp4").unwrap();
        files.push(f.to_string_lossy().to_string());
    }
    call(&reg, &c, "social.connect", json!({"platform": "youtube", "access_token": "yt_token_abcdef0123"}));
    let start = (chrono::Utc::now() + chrono::Duration::hours(3)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let out = reg
        .dispatch(
            &c,
            &InvokeRequest::new("social.schedule_batch")
                .args(json!({
                    "items": files.iter().map(|f| json!({"file": f, "caption": "bulk"})).collect::<Vec<_>>(),
                    "accounts": [{"platform": "youtube", "account_id": "youtube:1"}],
                    "schedule_at": start, "interval_seconds": 3600,
                }))
                .idempotency_key("bulk-1"),
            Approval::Granted,
        )
        .unwrap()
        .outcome
        .unwrap()
        .data;
    assert_eq!(out["scheduled"].as_array().unwrap().len(), 3, "{out}");
    let rows = c.store.list_scheduled_posts(10).unwrap();
    assert_eq!(rows.len(), 3);
    let t0 = rows.iter().find(|r| r["id"] == out["scheduled"][0]["id"]).unwrap()["publish_at"].as_str().unwrap().to_string();
    let t2 = rows.iter().find(|r| r["id"] == out["scheduled"][2]["id"]).unwrap()["publish_at"].as_str().unwrap().to_string();
    let p = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp();
    assert_eq!(p(&t2) - p(&t0), 7200, "third item lands two intervals after the first: {t0} -> {t2}");
}

#[test]
fn carousel_on_a_video_platform_fails_cleanly_without_a_network_call() {
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    std::fs::create_dir_all(c.paths.outputs()).unwrap();
    let a = c.paths.outputs().join("a.mp4");
    let b = c.paths.outputs().join("b.mp4");
    std::fs::write(&a, b"x").unwrap();
    std::fs::write(&b, b"y").unwrap();
    let out = reg
        .dispatch(
            &c,
            &InvokeRequest::new("social.post")
                .args(json!({"files": [a.to_string_lossy(), b.to_string_lossy()], "caption": "two", "accounts": [{"platform": "youtube", "account_id": "youtube:9"}]}))
                .idempotency_key("car-1"),
            Approval::Granted,
        )
        .unwrap()
        .outcome
        .unwrap()
        .data;
    let results = out["results"].as_array().unwrap();
    assert_eq!(results[0]["posted"], false);
    assert!(results[0]["detail"].as_str().unwrap().contains("carousel"), "{results:?}");
    // Instagram is the only carousel platform, and a missing account fails locally.
    let out2 = reg
        .dispatch(
            &c,
            &InvokeRequest::new("social.post")
                .args(json!({"files": [a.to_string_lossy(), b.to_string_lossy()], "caption": "two", "accounts": [{"platform": "instagram", "account_id": "instagram:9"}]}))
                .idempotency_key("car-2"),
            Approval::Granted,
        )
        .unwrap()
        .outcome
        .unwrap()
        .data;
    let detail = out2["results"][0]["detail"].as_str().unwrap();
    assert_eq!(out2["results"][0]["posted"], false);
    assert!(detail.contains("no connected instagram") && !detail.contains("not supported"), "{out2:?}");

    let out3 = reg.dispatch(
        &c,
        &InvokeRequest::new("social.post")
            .args(json!({"file": a.to_string_lossy(), "caption": "two", "platform": "bluesky", "account_id": "bluesky:1"}))
            .idempotency_key("car-3"),
        Approval::Granted,
    ).unwrap().outcome.unwrap().data;
    assert_eq!(out3["results"][0]["posted"], false);
    assert!(out3["results"][0]["detail"].as_str().unwrap().contains("not supported"), "{out3:?}");
    c.store.upsert_scheduled_post(&json!({
        "id": "post_legacy", "platform": "bluesky", "account_id": "bluesky:1", "account_label": "Old account",
        "file": "/nonexistent/clip.mp4", "caption": "x", "visibility": "public",
        "publish_at": "2000-01-01T00:00:00Z", "status": "scheduled",
    })).unwrap();
    let ticked = call(&reg, &c, "social.tick", json!({}));
    assert_eq!(ticked["ran"][0]["status"], "failed");
    assert_eq!(ticked["ran"][0]["platform"], "bluesky", "history keeps the original platform name");
    assert!(ticked["ran"][0]["error"].as_str().unwrap().contains("not supported"), "{ticked:?}");
    let stats = call(&reg, &c, "social.stats", json!({}));
    // Existing records are preserved, but only posted content is included in stats.
    assert_eq!(stats["posts"].as_array().unwrap().len(), 0);
    assert_eq!(c.store.get_scheduled_post("post_legacy").unwrap().unwrap()["platform"], "bluesky");
    let records = c.store.list_scheduled_posts(100).unwrap();
    assert!(records.iter().any(|p| p["id"] == "post_legacy"), "existing post records stay in history");
}


#[test]
fn connecting_beyond_sixteen_accounts_per_platform_is_refused() {
    let reg = registry();
    let dir = tempfile::tempdir().unwrap();
    let c = ctx(dir.path());
    for i in 1..=16 {
        call(&reg, &c, "social.connect", json!({"platform": "tiktok", "label": format!("T{i}"), "access_token": format!("tok-{i:02}")}));
    }
    let err = reg
        .dispatch(&c, &InvokeRequest::new("social.connect").args(json!({"platform": "tiktok", "access_token": "tok-17"})), Approval::NotRequired)
        .unwrap_err();
    assert!(err.to_string().contains("16 connected accounts"), "{err}");
    let list = call(&reg, &c, "social.accounts", json!({}));
    assert_eq!(list["accounts"].as_array().unwrap().len(), 16);
}
