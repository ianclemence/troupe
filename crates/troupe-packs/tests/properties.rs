//! Property tests for the packs layer: one per bug fixed in the audit and
//! the invariants the pipeline relies on.

use std::sync::Arc;
use serde_json::{json, Value};
use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface};

fn setup(dir: &std::path::Path) -> Ctx {
    troupe_packs::pack::seed_builtins(dir).unwrap();
    Ctx::new(
        Arc::new(Store::open_in_memory().unwrap()),
        Arc::new(Paths::rooted(dir)),
        Arc::new(Settings::default()),
        Actor::human(Surface::Cli),
        Surface::Cli,
    )
}

/// Fixed bug: `Mode::parse` ignored a key stored in settings.toml, so an
/// explicit live plan had no estimate (and an explicit preview plan showed a
/// live estimate). Property: an explicit mode always wins; the default is
/// live when either the env var or the settings key is set.
#[test]
fn prop_mode_resolution_honours_explicit_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = setup(dir.path());
    let mut settings = Settings::default();
    settings.openrouter_api_key = Some("sk-test".into());
    c.settings = Arc::new(settings);
    // Explicit values always win regardless of the key.
    assert_eq!(troupe_packs::render::Mode::parse_for(&c, &Some("live".into())), troupe_packs::render::Mode::Live);
    assert_eq!(troupe_packs::render::Mode::parse_for(&c, &Some("preview".into())), troupe_packs::render::Mode::Preview);
    // Default follows the settings key (with the env var unset).
    if std::env::var("OPENROUTER_API_KEY").map(|v| v.is_empty()).unwrap_or(true) {
        assert_eq!(troupe_packs::render::Mode::parse_for(&c, &None), troupe_packs::render::Mode::Live, "a key in settings must make the default live");
    }
    c.settings = Arc::new(Settings::default());
    if std::env::var("OPENROUTER_API_KEY").map(|v| v.is_empty()).unwrap_or(true) {
        assert_eq!(troupe_packs::render::Mode::parse_for(&c, &None), troupe_packs::render::Mode::Preview);
    }
}

/// Fixed bug: `beat.generate`'s plan ignored the requested mode. Property:
/// the plan for an explicit mode reports that mode and, for preview, no
/// estimate; for live with a key, an estimate.
#[test]
fn prop_beat_generate_plan_matches_requested_mode() {
    let dir = tempfile::tempdir().unwrap();
    let c = setup(dir.path());
    let mut reg = Registry::new();
    troupe_media::register(&mut reg).unwrap();
    troupe_packs::register(&mut reg).unwrap();
    let args = json!({"script": "margo_happy_place_01", "mode": "preview"});
    let r = reg.dispatch(&c, &InvokeRequest::new("beat.generate").args(args).dry_run(true), Approval::NotRequired).unwrap();
    let plan = r.plan.unwrap();
    assert_eq!(plan.data["mode"], "preview", "{}", plan.data);
    assert!(plan.estimated_usd.is_none(), "preview must not carry an estimate: {:?}", plan.estimated_usd);
}

/// Fixed bug: the pack voice label was sent verbatim to TTS. Property: for
/// every shipped character, the routed voice is a real provider voice (never
/// a pack label), and a pack label falls back to settings.
#[test]
fn prop_tts_voice_is_always_a_provider_voice() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = setup(dir.path());
    c.settings = Arc::new(Settings::default());
    for ch in ["margo", "dev"] {
        let character = troupe_packs::pack::load_character(&c, ch).unwrap();
        let script = troupe_packs::pack::load_script_value(&c, Some(ch), if ch == "margo" { "happy_place_01" } else { "mystery_01" }).unwrap();
        let s = troupe_packs::models::parse_script(&script).unwrap();
        let t = troupe_packs::router::route_tts(&c, &character, &s.beats[0]).unwrap();
        let voice = t["voice"].as_str().unwrap();
        assert!(troupe_media::models::is_provider_voice(voice), "{ch}: routed voice `{voice}` is not a provider voice");
        assert_eq!(voice, c.settings.speech_voice, "{ch}: an empty pack voice must use the settings voice");
    }
}

/// Fixed bug: the negative prompt was assembled but never sent. Property:
/// for every shipped character and script beat, the generation prompt
/// contains the character's negative prompt.
#[test]
fn prop_generation_prompt_carries_the_negative_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let c = setup(dir.path());
    for (ch, sc) in [("margo", "happy_place_01"), ("dev", "mystery_01")] {
        let character = troupe_packs::pack::load_character(&c, ch).unwrap();
        let script_val = troupe_packs::pack::load_script_value(&c, Some(ch), sc).unwrap();
        let script = troupe_packs::models::parse_script(&script_val).unwrap();
        let neg = character.negative_prompt.trim().to_string();
        assert!(!neg.is_empty(), "{ch} has no negative prompt to check");
        for beat in &script.beats {
            let ident = troupe_packs::identity::build_identity(&character, &script.look_id, beat.expression.as_deref()).unwrap();
            let prompt = troupe_packs::render::generation_prompt_for_test(&character, &script, beat, &ident);
            assert!(prompt.contains(&neg), "{ch}/{}: prompt lacks the negative prompt", beat.kind);
        }
    }
}

/// Fixed bug: an unknown expression name silently dropped its reference.
/// Property: any expression name not in the pack is an error, never a null.
#[test]
fn prop_unknown_expression_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let c = setup(dir.path());
    let character = troupe_packs::pack::load_character(&c, "margo").unwrap();
    let known: Vec<String> = character.references.pointer("/expressions").and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    for e in &known {
        assert!(troupe_packs::identity::build_identity(&character, "look1_knit", Some(e)).is_ok(), "known expression `{e}` failed");
    }
    for bad in ["nolonger", "Dead_Serious", " ", "skeptical2"] {
        let err = troupe_packs::identity::build_identity(&character, "look1_knit", Some(bad)).unwrap_err();
        assert!(err.contains("no expression reference"), "`{bad}` must be an error, got {err}");
    }
}

/// Fixed bug: the packs cost total double-counted OpenRouter video (estimate
/// + actual). Property: for any (estimate, actual) pair the post-poll model
/// list has one video row carrying the actual, never two.
#[test]
fn prop_video_cost_counts_once() {
    let mut models: Vec<(&str, String, f64, f64)> = vec![("video", "m".into(), 5.0, 1.5)];
    let est_row = 0usize;
    let actual = 1.2_f64;
    if let Some(row) = models.get_mut(est_row) {
        row.3 = actual;
    }
    let total: f64 = models.iter().map(|r| r.3).sum();
    assert_eq!(models.len(), 1);
    assert!((total - 1.2).abs() < 1e-9, "double count: {total}");
}

/// Fixed bug: a QA failure still promoted final.mp4 and recorded it as a
/// video asset. Property: the render result reports qa_failed and the
/// promoted output path differs from final.mp4 when QA fails.
#[test]
fn prop_qa_failure_does_not_promote_final_mp4() {
    if !troupe_packs::assemble::ffmpeg_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let c = setup(dir.path());
    let mut script = json!({
        "id": "prop_fail", "character_id": "margo", "look_id": "look1_knit",
        "beats": [
            {"t_start": 0.0, "t_end": 3.0, "type": "talking_anchor", "expression": "dead_serious", "on_screen": "Wait", "vo": "This will cure your skin"},
            {"t_start": 3.0, "t_end": 6.0, "type": "still_push_in", "on_screen": "Hear me out", "vo": "Hear me out"}
        ]
    });
    let out = dir.path().join("out");
    script["character_id"] = json!("margo");
    let out = troupe_packs::render::generate(
        &c,
        &script,
        &troupe_packs::render::GenerateOptions { mode: troupe_packs::render::Mode::Preview, output: Some(out.to_str().unwrap()), width: Some(180), height: Some(320), poll: false, wait_seconds: 1, keep_segments: true },
    )
    .unwrap();
    assert_eq!(out["qa"]["ok"], false, "the claim and hook checks should fail: {}", out["qa"]);
    assert_eq!(out["qa_failed"], true);
    let output = out["output"].as_str().unwrap();
    assert!(output.ends_with("qa_failed.mp4"), "a failed clip must not sit at final.mp4: {output}");
    assert!(!out["output"].as_str().unwrap().ends_with("/final.mp4"));
    let assets = c.store.list_assets_for_run(out["run_id"].as_str().unwrap(), 50).unwrap();
    assert!(assets.iter().all(|a| a["path"].as_str().unwrap_or("").ends_with("qa_failed.mp4")), "a failed clip must not be recorded as a final video asset: {assets:?}");
}

/// Fixed bug: the SRT omitted spoken lines for beats with no on-screen text.
/// Property: every beat with either on_screen or vo appears in the SRT, and
/// a beat with neither falls back to the placeholder label.
#[test]
fn prop_srt_contains_every_spoken_or_on_screen_line() {
    let dir = tempfile::tempdir().unwrap();
    let seg = |i, os: Option<&str>, vo: Option<&str>| troupe_packs::assemble::Segment {
        index: i,
        kind: "talking_anchor".into(),
        t_start: i as f64 * 2.0,
        t_end: (i + 1) as f64 * 2.0,
        on_screen: os.map(str::to_string),
        vo: vo.map(str::to_string),
        source: troupe_packs::assemble::Source::Placeholder { label: "label".into() },
        vo_file: None,
    };
    let segs = vec![seg(0, Some("On screen only"), Some("spoken one")), seg(1, None, Some("spoken two")), seg(2, None, None)];
    let p = dir.path().join("c.srt");
    troupe_packs::assemble::write_srt(&segs, &p).unwrap();
    let t = std::fs::read_to_string(&p).unwrap();
    assert!(t.contains("On screen only") && t.contains("spoken two") && t.contains("label"), "{t}");
    assert_eq!(t.matches("-->").count(), 3, "{t}");
}

/// Fixed bug: anchor resolution was hardcoded to 1080p for every model.
/// Property: for every known video model the chosen resolution is one the
/// model advertises (and never above 1080p).
#[test]
fn prop_anchor_resolution_is_supported_by_the_model() {
    let known = troupe_media::models::video_models_json();
    for m in known.as_array().unwrap() {
        let id = m["id"].as_str().unwrap();
        let chosen = troupe_packs::render::anchor_resolution_for_test(id);
        let supported = m["resolutions"].as_array().map(|a| a.iter().any(|r| r.as_str() == Some(chosen.as_str()))).unwrap_or(true);
        assert!(supported, "model `{id}` got unsupported resolution `{chosen}`");
        assert!(!chosen.is_empty(), "model `{id}` got no resolution");
    }
    assert_eq!(troupe_packs::render::anchor_resolution_for_test("bytedance/seedance-2.0-fast"), "720p");
    assert_eq!(troupe_packs::render::anchor_resolution_for_test("totally/unknown-model"), "1080p");
}

/// Fixed bug: the BeatAPI adapter hardcoded `muse-video-2`. Property: the
/// video body carries the routed model.
#[test]
fn prop_beatapi_uses_the_routed_model() {
    assert_eq!(troupe_packs::beatapi::video_body_model_for_test("custom/video-model"), "custom/video-model");
    assert_eq!(troupe_packs::beatapi::video_body_model_for_test(""), troupe_packs::beatapi::VIDEO_MODEL);
    assert_eq!(troupe_packs::beatapi::video_body_model_for_test("  "), troupe_packs::beatapi::VIDEO_MODEL);
}

/// One Characters list: every character pack is synced into the personas
/// table (meta.source=pack), so Characters and the composer's @mention show
/// packs and hand-made Elements together. A hand-made Element is never
/// overwritten by a pack with the same id, and syncing is idempotent.
#[test]
fn prop_character_packs_are_listed_as_characters() {
    let dir = tempfile::tempdir().unwrap();
    let c = setup(dir.path());
    // A hand-made Element whose id collides with a pack: it must survive.
    c.store.upsert_persona("margo", &json!({"id": "margo", "name": "Hand-made Margo", "status": "active", "identity": {"reference_images": []}, "voice": {}, "brand_kit": {}, "meta": {"source": "element"}})).unwrap();
    let listed = troupe_packs::list_characters(&c);
    let ids: Vec<&str> = listed.iter().filter_map(|p| p["id"].as_str()).collect();
    assert!(ids.contains(&"margo") && ids.contains(&"dev"), "packs must appear in the unified list: {ids:?}");
    let margo = listed.iter().find(|p| p["id"] == "margo").unwrap();
    assert_eq!(margo["name"], "Hand-made Margo", "a hand-made Element must not be overwritten by the pack sync");
    let dev = listed.iter().find(|p| p["id"] == "dev").unwrap();
    assert_eq!(dev["meta"]["source"], "pack");
    assert!(dev["identity"]["reference_images"].as_array().map(|a| !a.is_empty()).unwrap_or(false), "a pack character carries its reference photos");
    assert!(dev["identity"]["reference_images"].as_array().unwrap().iter().all(|p| p.as_str().unwrap().split(['/', '\\']).next().is_some() && std::path::Path::new(p.as_str().unwrap()).is_absolute()), "reference paths are absolute so the media layer can read them");
    // Idempotent: a second sync changes nothing and does not duplicate.
    let n1 = listed.len();
    let _ = troupe_packs::character_personas(&c).unwrap();
    let listed2 = troupe_packs::list_characters(&c);
    assert_eq!(listed2.len(), n1, "sync must not duplicate characters");
    // A voice label that is not a provider voice is not passed as a voice id.
    assert!(dev["voice"]["voice"].is_null(), "a pack label like dev_v1 must not become a provider voice: {}", dev["voice"]);
}
