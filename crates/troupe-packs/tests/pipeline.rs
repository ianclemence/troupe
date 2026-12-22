//! End-to-end checks of the beat pipeline (preview mode, ffmpeg).
//!
//! These are slow-ish (they actually render MP4s) but need no provider key and
//! no network: they prove that a script becomes a real clip with on-screen text,
//! captions, QA and a cost ledger.

use std::sync::Arc;

use serde_json::json;
use troupe_core::{Actor, Ctx, Paths, Registry, Settings, Store, Surface};
use troupe_packs::render::{generate, GenerateOptions, Mode};

fn setup(dir: &std::path::Path) -> Ctx {
    troupe_packs::pack::seed_builtins(dir).unwrap();
    let store = Arc::new(Store::open_in_memory().unwrap());
    let paths = Arc::new(Paths::rooted(dir));
    let settings = Arc::new(Settings::default());
    Ctx::new(store, paths, settings, Actor::human(Surface::Cli), Surface::Cli)
}

fn short_script() -> serde_json::Value {
    json!({
        "id": "test_short_01",
        "character_id": "margo",
        "look_id": "look1_knit",
        "hook_format": "defence",
        "target_duration": 14,
        "promo_feature": "spoiler_position_lock",
        "promo_window": [8, 14],
        "beats": [
            {"t_start": 0, "t_end": 4, "type": "talking_anchor", "expression": "dead_serious", "vo": "People hate Happy Place and I need you to hear me out.", "on_screen": "People hate Happy Place. Hear me out."},
            {"t_start": 4, "t_end": 10, "type": "still_push_in", "asset": "book_broll_happy_place", "vo": "It's about friendships changing.", "on_screen": "Right book, right time"},
            {"t_start": 10, "t_end": 14, "type": "product_broll", "asset": "kindlebox_spoiler_lock_ui", "vo": "Link in bio.", "on_screen": "Spoilers stay locked."}
        ]
    })
}

#[test]
fn a_short_script_renders_to_a_real_mp4_with_captions_and_qa() {
    if !troupe_packs::assemble::ffmpeg_available() {
        eprintln!("skipping: ffmpeg is not on PATH");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let ctx = setup(dir.path());
    // Speed: render at 360x640.
    let mut script = short_script();
    script["beats"][0]["t_end"] = json!(4);
    let out = generate(
        &ctx,
        &script,
        &GenerateOptions { mode: Mode::Preview, output: None, width: Some(360), height: Some(640), poll: false, wait_seconds: 1, keep_segments: true },
    )
    .unwrap();
    let path = std::path::PathBuf::from(out["output"].as_str().unwrap());
    assert!(path.is_file(), "final mp4 was not written: {}", path.display());
    let probe = troupe_packs::assemble::probe(&path);
    let dur: f64 = probe.pointer("/format/duration").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    assert!((dur - 14.0).abs() < 0.7, "duration {dur}");
    let width = probe.pointer("/streams/0/width").and_then(|v| v.as_u64()).unwrap_or(0);
    let height = probe.pointer("/streams/0/height").and_then(|v| v.as_u64()).unwrap_or(0);
    assert_eq!((width, height), (360, 640), "video stream size: {width}x{height}");
    let captions = std::fs::read_to_string(out["captions"].as_str().unwrap()).unwrap();
    assert!(captions.contains("People hate Happy Place. Hear me out."), "{captions}");
    assert!(captions.contains("Spoilers stay locked."), "{captions}");
    assert!(captions.contains("00:00:10,000 --> 00:00:14,000"), "{captions}");
    // QA: the beat structure is valid; duration_range fails only because the
    // test clip is shorter than the pack's 20-35s range (the report says so).
    let qa = &out["qa"];
    let checks = qa["checks"].as_array().unwrap();
    let get = |name: &str| checks.iter().find(|c| c["name"] == name).cloned().unwrap();
    assert_eq!(get("hook_first_3s")["ok"], true, "{:?}", get("hook_first_3s"));
    assert_eq!(get("promo_window")["ok"], true, "{:?}", get("promo_window"));
    assert_eq!(get("claims")["ok"], true, "{:?}", get("claims"));
    // Preview reports its local stages in the cost ledger with usd 0.
    let rows = troupe_packs::cost::read_rows(&ctx, Some("test_short_01")).unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows.iter().all(|r| r["usd"].as_f64().unwrap() == 0.0));
    assert!(rows.iter().any(|r| r["stage"] == "local"));
}
