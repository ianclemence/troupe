//! The beat pipeline: take a validated script, generate or pick a visual for
//! each beat, synthesise the per-beat voice, assemble the MP4 with the on-screen
//! text and the voice track, run QA and write the cost ledger.
//!
//! Modes:
//! - `live`: uses the provider router (OpenRouter video/images/speech) through
//!   the shared registry; needs `OPENROUTER_API_KEY`.
//! - `preview`: no provider calls at all. Local assets are used as they are,
//!   generated stills/anchor shots fall back to the character's own reference
//!   stills so the whole timeline, overlays, captions and QA can be checked
//!   before spending anything.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use troupe_core::{Actor, Approval, Ctx, InvokeRequest, InvokeResult, Plan, Registry, Result, Surface, TroupeError};

use crate::assemble::{self, Segment, Source};
use crate::cost::{self, CostRow};
use crate::identity::build_identity;
use crate::models::{Beat, Character, Script};
use crate::pack;
use crate::qa::{self, GenLog};
use crate::router;

/// How the pipeline decides where visuals and voice come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Live,
    Preview,
}

impl Mode {
    /// Resolve the effective mode for a context: an explicit choice always
    /// wins; the default is live when a provider key is configured either
    /// in the environment or in settings (a key only in settings.toml must
    /// not silently turn an explicit live render into a preview plan).
    pub fn parse_for(ctx: &Ctx, s: &Option<String>) -> Mode {
        match s.as_deref().map(str::trim) {
            Some("live") => Mode::Live,
            Some("preview") => Mode::Preview,
            _ => {
                let env_key = std::env::var("OPENROUTER_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false);
                let settings_key = ctx.settings.api_key().map(|k| !k.trim().is_empty()).unwrap_or(false);
                if env_key || settings_key {
                    Mode::Live
                } else {
                    Mode::Preview
                }
            }
        }
    }

    pub fn parse(s: &Option<String>) -> Mode {
        match s.as_deref().map(str::trim) {
            Some("live") => Mode::Live,
            Some("preview") => Mode::Preview,
            _ => {
                // Default: live when a provider key is configured, else preview.
                if std::env::var("OPENROUTER_API_KEY").map(|v| !v.is_empty()).unwrap_or(false) {
                    Mode::Live
                } else {
                    Mode::Preview
                }
            }
        }
    }
}

/// Everything the caller can choose for one clip.
pub struct GenerateOptions<'a> {
    pub mode: Mode,
    pub output: Option<&'a str>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub poll: bool,
    pub wait_seconds: u64,
    pub keep_segments: bool,
}

/// Where the work for one clip goes.
pub fn clip_dir(ctx: &Ctx, character: &str, clip: &str) -> PathBuf {
    ctx.paths.outputs().join("clips").join(character).join(clip)
}

fn parse_resolution(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Pick a model-supported video duration closest to `want` (whole seconds).
fn video_duration_for(model: &str, want: f64) -> i64 {
    let secs = want.round().max(1.0) as i64;
    if let Some(m) = troupe_media::models::video_model(model) {
        if m.durations.contains(&secs) {
            return secs;
        }
        return *m.durations.iter().min_by_key(|d| (**d - secs).abs()).unwrap_or(&5);
    }
    secs
}

fn inner_registry() -> Result<Registry> {
    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    Ok(inner)
}

fn inner_call(inner: &Registry, ctx: &Ctx, id: &str, args: Value) -> Result<Value> {
    let req = InvokeRequest::new(id).args(args);
    let r: InvokeResult = inner.dispatch(ctx, &req, Approval::Granted)?;
    let outcome = r.outcome.ok_or_else(|| TroupeError::internal(format!("`{id}` returned no outcome")))?;
    Ok(json!({"summary": outcome.summary, "data": outcome.data}))
}

fn pipeline_ctx(ctx: &Ctx, run_id: &str) -> Ctx {
    Ctx {
        store: ctx.store.clone(),
        paths: ctx.paths.clone(),
        settings: ctx.settings.clone(),
        actor: Actor::agent("packs"),
        surface: Surface::Agent,
        run_id: Some(run_id.to_string()),
        dry_run: false,
        approval_granted: ctx.approval_granted,
        http: ctx.http.clone(),
    }
}

/// What the renderer decided per beat, saved for the report.
struct BeatOutcome {
    segment: Segment,
    log: GenLog,
    /// "generated", "local", "placeholder" or "fallback:<reason>"
    status: String,
    notes: Vec<String>,
}

fn identity_for(ctx: &Ctx, c: &Character, script: &Script, beat: &Beat) -> Result<Value> {
    let _ = ctx;
    let expr = beat.expression.as_deref();
    build_identity(c, &script.look_id, expr).map_err(TroupeError::invalid)
}

/// Build the prompt handed to an image/video model for one beat.
fn generation_prompt(character: &Character, script: &Script, beat: &Beat, ident: &Value) -> String {
    let _ = script;
    let positive = ident["positive"].as_str().unwrap_or("");
    let mut extra = String::new();
    if let Some(p) = beat.extra.get("prompt").and_then(Value::as_str) {
        extra.push_str(p);
        extra.push(' ');
    }
    if let Some(expr) = &beat.expression {
        extra.push_str(&format!("Expression: {expr}. "));
    }
    let base = match beat.kind.as_str() {
        "talking_anchor" => format!(
            "Vertical 9:16 UGC video. {name} speaks to camera: \"{vo}\". {extra}",
            name = character.display_name,
            vo = beat.vo.clone().unwrap_or_default(),
        ),
        _ => format!(
            "Vertical 9:16 UGC still frame for a short video. {extra}Scene beat: {}.",
            beat.vo.clone().unwrap_or_default()
        ),
    };
    let negative = ident["negative"].as_str().unwrap_or("").trim();
    if negative.is_empty() {
        format!("{base} {positive}")
    } else {
        // Providers used here take no separate negative-prompt field, so the
        // pack's negative prompt rides along as an explicit avoid instruction
        // instead of being silently dropped.
        format!("{base} {positive} Avoid: {negative}.")
    }
}

/// The highest resolution the model supports that is no higher than 1080p
/// (unknown models keep the 1080p request; the provider validates).
fn anchor_resolution(model: &str) -> String {
    let Some(m) = troupe_media::models::video_model(model) else {
        return "1080p".into();
    };
    // The highest resolution the model supports at or below 1080p; if it
    // supports none at or below 1080p (e.g. a 2K-only model), its lowest.
    let rank = |r: &str| match r { "480p" => 480, "720p" => 720, "768p" => 768, "1080p" => 1080, "2K" => 2000, "4K" => 4000, _ => -1 };
    let mut ranked: Vec<(i32, &str)> = m.resolutions.iter().map(|r| (rank(r), *r)).filter(|(k, _)| *k > 0).collect();
    ranked.sort_by_key(|(k, _)| *k);
    ranked.iter().rev().find(|(k, _)| *k <= 1080).or_else(|| ranked.first()).map(|(_, r)| r.to_string()).unwrap_or_else(|| "1080p".into())
}

/// Test hook for the generation prompt (not a public API).
pub fn generation_prompt_for_test(character: &Character, script: &Script, beat: &Beat, ident: &Value) -> String {
    generation_prompt(character, script, beat, ident)
}

/// Test hook: the anchor resolution chosen for a model.
pub fn anchor_resolution_for_test(model: &str) -> String {
    anchor_resolution(model)
}

/// Sleep helper for polling a video job.
fn sleep_secs(s: u64) {
    std::thread::sleep(std::time::Duration::from_secs(s));
}

/// Generate the whole clip. Returns the outcome data and the QA report.
pub fn generate(ctx: &Ctx, a_script: &Value, opts: &GenerateOptions<'_>) -> Result<Value> {
    let mut script = crate::models::parse_script(a_script)?;
    // Validate the script structure and against the pack.
    let script_errors = crate::models::validate_script(a_script);
    if !script_errors.is_empty() {
        return Err(TroupeError::invalid(format!("script does not validate: {}", script_errors.join("; "))));
    }
    let mut character = pack::load_character(ctx, &script.character_id)?;
    // Validate the pack's structure enough to build identity.
    let pack_errors = crate::models::validate_character(&pack::load_character_value(ctx, &script.character_id)?);
    let blocking: Vec<&String> = pack_errors.iter().filter(|e| e.starts_with("look `")).collect();
    if !blocking.is_empty() {
        return Err(TroupeError::invalid(format!("character pack has problems: {}", blocking.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("; "))));
    }
    let _ = &mut character;
    let _ = &mut script;
    let promo = script.promo_feature.as_deref().filter(|p| !p.trim().is_empty()).and_then(|id| pack::promo_feature(ctx, id).ok());

    if !assemble::ffmpeg_available() {
        return Err(TroupeError::unsupported("ffmpeg was not found on PATH; install ffmpeg to assemble a clip"));
    }

    let run_id = format!("clip_{}_{}", script.character_id, uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect::<String>());
    ctx.store.create_run(&run_id, &format!("clip {} ({})", script.id, script.character_id), "packs")?;
    let _ = ctx.store.set_run_meta(&run_id, &json!({
        "script_id": script.id, "character_id": script.character_id, "look_id": script.look_id,
        "mode": match opts.mode { Mode::Live => "live", Mode::Preview => "preview" },
    }));

    let dir = match opts.output {
        Some(o) => PathBuf::from(o),
        None => clip_dir(ctx, &script.character_id, &script.id),
    };
    std::fs::create_dir_all(&dir).map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", dir.display())))?;
    let seg_dir = dir.join("segments");
    std::fs::create_dir_all(&seg_dir).map_err(|e| TroupeError::internal(e.to_string()))?;

    let (w, h) = opts
        .width
        .zip(opts.height)
        .or_else(|| character.generation_defaults.get("resolution").and_then(Value::as_str).and_then(parse_resolution))
        .unwrap_or((1080, 1920));
    let loudness = character.generation_defaults.get("loudness_lufs").and_then(Value::as_f64).unwrap_or(-14.0);

    let pctx = pipeline_ctx(ctx, &run_id);
    let inner = inner_registry()?;
    let mut outcomes: Vec<BeatOutcome> = Vec::new();
    let mut cost_rows: Vec<CostRow> = Vec::new();
    let refs_look = |ident: &Value| -> Vec<String> {
        ident["references"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
    };

    for (i, beat) in script.beats.iter().enumerate() {
        let ident = identity_for(ctx, &character, &script, beat)?;
        let route = router::route_beat(ctx, &character, &script, beat, promo.as_ref())?;
        let tts = router::route_tts(ctx, &character, beat)?;
        let mut notes: Vec<String> = Vec::new();
        let render_kind = route["render"].as_str().unwrap_or("unknown").to_string();
        let mut log = GenLog {
            beat: i,
            kind: beat.kind.clone(),
            provider: route["provider"].as_str().unwrap_or("local").to_string(),
            model: route["model"].as_str().unwrap_or("").to_string(),
            references: Vec::new(),
            look_id: None,
            generated: false,
            usd: 0.0,
            seconds: beat.t_end - beat.t_start,
        };
        let status: String;
        let mut usd_visual = 0.0_f64;
        let mut models_used = Vec::new();
        let source: Source;

        match render_kind.as_str() {
            "anchor_video" => {
                let provider = route["provider"].as_str().unwrap_or("openrouter").to_string();
                let preview_still = |ident: &Value, character: &Character, script: &Script| -> Option<Source> {
                    let expr_ref = ident["expression_ref"].as_str().map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                    let look_img = character.looks.get(&script.look_id).and_then(|l| l.get("image")).and_then(Value::as_str).map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                    expr_ref.filter(|p| Path::new(p).is_file()).or_else(|| look_img.filter(|p| Path::new(p).is_file())).map(|p| Source::Still { image: p, zoom: 1.03 })
                };
                if opts.mode == Mode::Live && provider == "beatapi" {
                    // BeatAPI Muse Video 2: local refs are uploaded, then the task is
                    // polled and its output downloaded.
                    let mut refs = refs_look(&ident);
                    if let Some(e) = ident["expression_ref"].as_str() {
                        refs.push(e.to_string());
                    }
                    let want = beat.t_end - beat.t_start;
                    let dur = crate::beatapi::duration_for(want);
                    let aspect = character.generation_defaults.get("aspect_ratio").and_then(Value::as_str).unwrap_or("9:16");
                    let prompt = generation_prompt(&character, &script, beat, &ident);
                    let ref_files: Vec<String> = refs.iter().map(|r| pack::ref_path(ctx, &character.id, r).display().to_string()).collect();
                    match crate::beatapi::create_video(ctx, &prompt, dur, aspect, &ref_files, &log.model) {
                        Ok(task) => {
                            log.generated = true;
                            log.references = refs.clone();
                            log.look_id = Some(script.look_id.clone());
                            let est_usd = crate::beatapi::estimate_usd(dur as f64);
                            models_used.push(("video", log.model.clone(), dur as f64, est_usd));
                            let task_id = task.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                            // BeatAPI spend belongs in the same DB ledger the
                            // budget cap reads (the CSV is a per-clip record,
                            // not the enforcement ledger).
                            if !task_id.is_empty() {
                                let _ = ctx.store.insert_spend(&troupe_core::SpendRow {
                                    id: format!("sp_{}", uuid::Uuid::new_v4().simple()),
                                    run_id: Some(run_id.clone()),
                                    capability: "beat.generate".into(),
                                    model: log.model.clone(),
                                    provider: "beatapi".into(),
                                    kind: "video".into(),
                                    estimated_usd: est_usd,
                                    actual_usd: None,
                                    job_id: Some(task_id.clone()),
                                    status: "submitted".into(),
                                    output: None,
                                    created_at: troupe_core::now(),
                                });
                                let _ = ctx.store.add_run_cost(&run_id, est_usd);
                            }
                            let mut file: Option<String> = None;
                            if opts.poll && !task_id.is_empty() {
                                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(opts.wait_seconds.max(1));
                                loop {
                                    match crate::beatapi::get_task(ctx, &task_id) {
                                        Ok(t) => {
                                            let st = t.get("status").and_then(Value::as_str).unwrap_or("").to_string();
                                            if st == "succeeded" {
                                                if let Some(u) = crate::beatapi::output_url(&t) {
                                                    let dest = dir.join(format!("anchor_{i:02}.mp4"));
                                                    match crate::beatapi::download(ctx, &u, &dest) {
                                                        Ok(_) => {
                                                            file = Some(dest.display().to_string());
                                                            if let Ok(Some(row)) = ctx.store.get_spend_by_job(&task_id) {
                                                                let _ = ctx.store.update_spend(&row.id, "completed", Some(row.estimated_usd), Some(&dest.display().to_string()));
                                                            }
                                                        }
                                                        Err(e) => notes.push(format!("downloading Muse Video {task_id} failed: {e}")),
                                                    }
                                                } else {
                                                    notes.push(format!("Muse Video task {task_id} succeeded without an output URL"));
                                                }
                                                break;
                                            }
                                            if st == "failed" {
                                                notes.push(format!("Muse Video task {task_id} failed: {} {}", t.get("error_code").and_then(Value::as_str).unwrap_or(""), t.get("error_message").and_then(Value::as_str).unwrap_or("")));
                                                break;
                                            }
                                        }
                                        Err(e) => {
                                            notes.push(format!("polling Muse Video {task_id} failed: {e}"));
                                            break;
                                        }
                                    }
                                    if std::time::Instant::now() >= deadline {
                                        notes.push(format!("Muse Video task {task_id} still running after {}s; not in this clip", opts.wait_seconds));
                                        break;
                                    }
                                    sleep_secs(5);
                                }
                            } else if !task_id.is_empty() {
                                notes.push(format!("Muse Video task {task_id} submitted; polling disabled (poll=false)"));
                            }
                            if let Some(f) = file {
                                source = Source::Video { path: f };
                                status = "generated".into();
                            } else {
                                notes.push("anchor video not available; using a still stand-in for this beat".into());
                                match preview_still(&ident, &character, &script) {
                                    Some(s) => {
                                        source = s;
                                        status = "fallback".into();
                                    }
                                    None => {
                                        source = Source::Placeholder { label: format!("{} (anchor pending)", beat.kind) };
                                        status = "placeholder".into();
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            notes.push(format!("Muse Video generation failed: {e}"));
                            match preview_still(&ident, &character, &script) {
                                Some(s) => {
                                    source = s;
                                    status = "fallback".into();
                                }
                                None => {
                                    source = Source::Placeholder { label: format!("{} (generation failed)", beat.kind) };
                                    status = "placeholder".into();
                                }
                            }
                        }
                    }
                } else if opts.mode == Mode::Live && provider == "openrouter" {
                    // References: hero, face, look, and the expression ref if set.
                    let mut refs = refs_look(&ident);
                    if let Some(e) = ident["expression_ref"].as_str() {
                        refs.push(e.to_string());
                    }
                    let urls: Result<Vec<String>> = refs.iter().map(|r| crate::identity::to_reference_url(&pack::ref_path(ctx, &character.id, r).display().to_string()).map_err(TroupeError::invalid)).collect();
                    let urls = match urls {
                        Ok(u) => u,
                        Err(e) => {
                            notes.push(format!("could not prepare reference URLs: {e}"));
                            Vec::new()
                        }
                    };
                    let want = beat.t_end - beat.t_start;
                    let dur = video_duration_for(&log.model, want);
                    let prompt = generation_prompt(&character, &script, beat, &ident);
                    let args = json!({
                        "prompt": prompt,
                        "model": log.model,
                        "duration": dur,
                        "aspect_ratio": character.generation_defaults.get("aspect_ratio").and_then(Value::as_str).unwrap_or("9:16"),
                        "resolution": anchor_resolution(&log.model),
                        "generate_audio": false,
                        "references": urls,
                        "run": run_id,
                    });
                    match inner_call(&inner, &pctx, "media.video", args.clone()) {
                        Ok(sub) => {
                            log.generated = true;
                            log.references = refs.clone();
                            log.look_id = Some(script.look_id.clone());
                            let est_row = models_used.len();
                            models_used.push(("video", log.model.clone(), dur as f64, sub.pointer("/data/estimated_usd").and_then(Value::as_f64).unwrap_or(0.0)));
                            let job_id = sub.pointer("/data/job_id").and_then(Value::as_str).unwrap_or("").to_string();
                            let mut file: Option<String> = None;
                            if opts.poll && !job_id.is_empty() {
                                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(opts.wait_seconds.max(1));
                                loop {
                                    match inner_call(&inner, &pctx, "media.job", json!({"job_id": job_id})) {
                                        Ok(j) => {
                                            let st = j.pointer("/data/status").and_then(Value::as_str).unwrap_or("").to_string();
                                            if st == "completed" {
                                                file = j.pointer("/data/file").and_then(Value::as_str).map(str::to_string);
                                                if let Some(c) = j.pointer("/data/cost_usd").and_then(Value::as_f64) {
                                                    // Replace the estimate row with the actual:
                                                    // counting both double-counts every anchor.
                                                    if let Some(row) = models_used.get_mut(est_row) {
                                                        row.3 = c;
                                                    }
                                                }
                                                break;
                                            }
                                            if matches!(st.as_str(), "failed" | "cancelled" | "expired") {
                                                notes.push(format!("video job {job_id} ended as {st}: {}", j.pointer("/data/error").and_then(Value::as_str).unwrap_or("")));
                                                break;
                                            }
                                        }
                                        Err(e) => {
                                            notes.push(format!("polling {job_id} failed: {e}"));
                                            break;
                                        }
                                    }
                                    if std::time::Instant::now() >= deadline {
                                        notes.push(format!("video job {job_id} was still running after {}s; the output is not in this clip", opts.wait_seconds));
                                        break;
                                    }
                                    sleep_secs(2);
                                }
                            } else if !job_id.is_empty() {
                                notes.push(format!("job {job_id} submitted; polling disabled (poll=false)"));
                            }
                            if let Some(f) = file {
                                source = Source::Video { path: f };
                                status = "generated".into();
                            } else {
                                // Fall back to a still for this beat so an assembled preview still exists.
                                let expr_ref = ident["expression_ref"].as_str().map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                                let look_img = character.looks.get(&script.look_id).and_then(|l| l.get("image")).and_then(Value::as_str).map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                                let fallback = expr_ref.filter(|p| Path::new(p).is_file()).or_else(|| look_img.filter(|p| Path::new(p).is_file()));
                                match fallback {
                                    Some(p) => {
                                        notes.push("anchor video not available; using a still stand-in for this beat".into());
                                        source = Source::Still { image: p, zoom: 1.03 };
                                        status = "fallback".into();
                                    }
                                    None => {
                                        source = Source::Placeholder { label: format!("{} (anchor pending)", beat.kind) };
                                        status = "placeholder".into();
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            notes.push(format!("video generation failed: {e}"));
                            let expr_ref = ident["expression_ref"].as_str().map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                            let look_img = character.looks.get(&script.look_id).and_then(|l| l.get("image")).and_then(Value::as_str).map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                            let fallback = expr_ref.filter(|p| Path::new(p).is_file()).or_else(|| look_img.filter(|p| Path::new(p).is_file()));
                            match fallback {
                                Some(p) => {
                                    source = Source::Still { image: p, zoom: 1.03 };
                                    status = "fallback".into();
                                }
                                None => {
                                    source = Source::Placeholder { label: format!("{} (generation failed)", beat.kind) };
                                    status = "placeholder".into();
                                }
                            }
                        }
                    }
                } else {
                    // Preview (or non-openrouter provider): use the character's still.
                    let expr_ref = ident["expression_ref"].as_str().map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                    let look_img = character.looks.get(&script.look_id).and_then(|l| l.get("image")).and_then(Value::as_str).map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                    let fallback = expr_ref.filter(|p| Path::new(p).is_file()).or_else(|| look_img.filter(|p| Path::new(p).is_file()));
                    match fallback {
                        Some(p) => {
                            if opts.mode == Mode::Preview {
                                notes.push("preview: anchor rendered from the character's own still".into());
                            } else {
                                notes.push(format!("provider `{}` has no live adapter; anchor rendered from the character's own still", route["provider"]));
                            }
                            source = Source::Still { image: p, zoom: 1.03 };
                            status = "preview".into();
                        }
                        None => {
                            source = Source::Placeholder { label: format!("{} (no anchor still)", beat.kind) };
                            status = "placeholder".into();
                        }
                    }
                }
            }
            "local_still" => {
                let p = route["asset_path"].as_str().unwrap_or("").to_string();
                if !p.is_empty() && Path::new(&p).is_file() {
                    // A plain still gets a gentle push-in; an expression reference
                    // is already a "reaction still" and gets the same treatment.
                    source = Source::Still { image: p.clone(), zoom: 1.0 + (beat.extra.get("zoom").and_then(Value::as_f64).unwrap_or(1.06) - 1.0).max(0.0) };
                    status = "local".into();
                } else {
                    source = Source::Placeholder { label: format!("{} (still missing)", beat.kind) };
                    status = "placeholder".into();
                    notes.push(format!("routed still `{p}` does not exist"));
                }
            }
            "generated_still" => {
                let can_generate = opts.mode == Mode::Live && route["provider"] == "openrouter";
                if can_generate {
                    let mut refs = refs_look(&ident);
                    if let Some(e) = ident["expression_ref"].as_str() {
                        refs.push(e.to_string());
                    }
                    let urls: Result<Vec<String>> = refs.iter().map(|r| crate::identity::to_reference_url(&pack::ref_path(ctx, &character.id, r).display().to_string()).map_err(TroupeError::invalid)).collect();
                    let urls = urls.unwrap_or_else(|e| {
                        notes.push(format!("could not prepare reference URLs: {e}"));
                        Vec::new()
                    });
                    let prompt = generation_prompt(&character, &script, beat, &ident);
                    let args = json!({
                        "prompt": prompt, "model": log.model,
                        "aspect_ratio": character.generation_defaults.get("aspect_ratio").and_then(Value::as_str).unwrap_or("9:16"),
                        "resolution": "2K", "n": 1, "references": urls, "run": run_id,
                    });
                    match inner_call(&inner, &pctx, "media.image", args) {
                        Ok(img) => {
                            let file = img.pointer("/data/files/0").and_then(Value::as_str).map(str::to_string);
                            log.generated = true;
                            log.references = refs.clone();
                            log.look_id = Some(script.look_id.clone());
                            let est = troupe_media::models::estimate_image_usd(&log.model, 1);
                            let actual = img.pointer("/data/cost_usd").and_then(Value::as_f64);
                            models_used.push(("image", log.model.clone(), 1.0, actual.unwrap_or(est)));
                            match file {
                                Some(f) => {
                                    source = Source::Still { image: f, zoom: 1.06 };
                                    status = "generated".into();
                                }
                                None => {
                                    notes.push("image returned no file".into());
                                    source = Source::Placeholder { label: format!("{} (no image)", beat.kind) };
                                    status = "placeholder".into();
                                }
                            }
                        }
                        Err(e) => {
                            notes.push(format!("image generation failed: {e}"));
                            let look_img = character.looks.get(&script.look_id).and_then(|l| l.get("image")).and_then(Value::as_str).map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                            match look_img.filter(|p| Path::new(p).is_file()) {
                                Some(p) => {
                                    source = Source::Still { image: p, zoom: 1.06 };
                                    status = "fallback".into();
                                }
                                None => {
                                    source = Source::Placeholder { label: format!("{} (generation failed)", beat.kind) };
                                    status = "placeholder".into();
                                }
                            }
                        }
                    }
                } else {
                    let look_img = character.looks.get(&script.look_id).and_then(|l| l.get("image")).and_then(Value::as_str).map(|r| pack::ref_path(ctx, &character.id, r).display().to_string());
                    match look_img.filter(|p| Path::new(p).is_file()) {
                        Some(p) => {
                            notes.push(if opts.mode == Mode::Preview { "preview: beat drawn from the look's reference still".into() } else { "provider has no live adapter; beat drawn from the look's reference still".into() });
                            source = Source::Still { image: p, zoom: 1.06 };
                            status = "preview".into();
                        }
                        None => {
                            source = Source::Placeholder { label: format!("{} (no still)", beat.kind) };
                            status = "placeholder".into();
                        }
                    }
                }
            }
            "local_video_or_still" => {
                let p = route["asset_path"].as_str().unwrap_or("").to_string();
                let is_video = matches!(Path::new(&p).extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("mp4") | Some("mov"));
                if !p.is_empty() && Path::new(&p).is_file() {
                    if is_video {
                        source = Source::Video { path: p };
                    } else {
                        source = Source::Still { image: p, zoom: 1.0 };
                    }
                    status = "local".into();
                } else {
                    source = Source::Placeholder { label: format!("{} (asset missing: {})", beat.kind, beat.asset.clone().unwrap_or_default()) };
                    status = "placeholder".into();
                    notes.push(format!("routed asset `{p}` does not exist"));
                }
            }
            _ => {
                source = Source::Placeholder { label: format!("{} (unroutable)", beat.kind) };
                status = "placeholder".into();
                if let Some(p) = route["problem"].as_str() {
                    notes.push(p.to_string());
                }
            }
        }

        let mut voiced = false;
        let mut vo_file: Option<String> = None;
        if opts.mode == Mode::Live && !tts["empty"].as_bool().unwrap_or(true) {
            let text = beat.vo.clone().unwrap_or_default();
            let char_voice = tts["voice"].as_str().unwrap_or("");
            let voice_opt = if char_voice.is_empty() { None } else { Some(char_voice) };
            let args = json!({"text": text, "model": tts["model"], "voice": voice_opt, "instructions": tts["instructions"], "format": "mp3", "run": run_id});
            match inner_call(&inner, &pctx, "media.speech", args) {
                Ok(s) => {
                    if let Some(f) = s.pointer("/data/file").and_then(Value::as_str) {
                        vo_file = Some(f.to_string());
                        voiced = true;
                        let chars = text.chars().count() as f64;
                        models_used.push(("tts", tts["model"].as_str().unwrap_or("").to_string(), chars, tts["estimated_usd"].as_f64().unwrap_or(0.0)));
                    }
                }
                Err(e) => notes.push(format!("speech synthesis failed: {e}")),
            }
        } else if opts.mode == Mode::Preview {
            notes.push("preview: no TTS call; the beat is silent".into());
        }

        // Cost rows for the stages of this beat.
        let now = troupe_core::now();
        for (stage, model, units, usd) in &models_used {
            cost_rows.push(CostRow { clip_id: script.id.clone(), character_id: script.character_id.clone(), stage: stage.to_string(), provider: log.provider.clone(), model: model.clone(), units: *units, usd: *usd, retries: 0, timestamp: now.clone() });
            usd_visual += usd;
        }
        if usd_visual == 0.0 {
            let stage = match status.as_str() {
                "local" | "preview" => "local",
                _ => "placeholder",
            };
            cost_rows.push(CostRow { clip_id: script.id.clone(), character_id: script.character_id.clone(), stage: stage.to_string(), provider: "local".into(), model: String::new(), units: beat.t_end - beat.t_start, usd: 0.0, retries: 0, timestamp: now.clone() });
        }
        log.usd = usd_visual;

        let seg = Segment {
            index: i,
            kind: beat.kind.clone(),
            t_start: beat.t_start,
            t_end: beat.t_end,
            on_screen: beat.on_screen.clone(),
            vo: beat.vo.clone(),
            source,
            vo_file: vo_file.clone(),
        };
        let _ = voiced;
        outcomes.push(BeatOutcome { segment: seg, log, status, notes });
    }

    // 2. Build the segment files, then assemble.
    // Build the beat segments in parallel (each is an independent ffmpeg
    // process); stdout/stderr order is unchanged because segments are
    // concatenated in beat order below.
    let seg_files: Vec<PathBuf> = std::thread::scope(|scope| -> Result<Vec<PathBuf>> {
        let handles: Vec<_> = outcomes
            .iter()
            .map(|o| {
                let seg = &o.segment;
                let seg_dir = seg_dir.clone();
                scope.spawn(move || assemble::build_segment(seg, &seg_dir, w, h, assemble::FPS))
            })
            .collect();
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            out.push(h.join().map_err(|_| TroupeError::internal("segment builder panicked"))??);
        }
        Ok(out)
    })?;
    let total_dur = script.beats.last().map(|b| b.t_end).unwrap_or(0.0);
    let vo_files: Vec<(usize, String, f64)> = outcomes
        .iter()
        .enumerate()
        .filter_map(|(i, o)| o.segment.vo_file.as_ref().map(|f| (i, f.clone(), o.segment.t_start)))
        .collect();
    let final_mp4 = dir.join("final.mp4");
    assemble::assemble(&outcomes.iter().map(|o| o.segment.clone()).collect::<Vec<_>>(), &seg_files, &dir, &final_mp4, w, h, total_dur, &vo_files, loudness)?;
    let captions = dir.join("captions.srt");
    assemble::write_srt(&outcomes.iter().map(|o| o.segment.clone()).collect::<Vec<_>>(), &captions)?;

    // 3. QA against the real assembled duration.
    let probe = assemble::probe(&final_mp4);
    let real_dur = probe.pointer("/format/duration").and_then(Value::as_str).and_then(|s| s.parse::<f64>().ok()).unwrap_or(total_dur);
    let logs: Vec<GenLog> = outcomes.iter().map(|o| o.log.clone()).collect();
    let report = qa::run_qa(ctx, &character, &script, &logs, Some(real_dur));
    std::fs::write(dir.join("qa.json"), serde_json::to_string_pretty(&report).unwrap()).map_err(|e| TroupeError::internal(e.to_string()))?;

    // 4. Cost ledger.
    let rows_for_log: Vec<&CostRow> = cost_rows.iter().collect();
    cost::append_rows(ctx, &rows_for_log.iter().map(|r| (*r).clone()).collect::<Vec<_>>())?;
    cost::write_clip_cost(&dir, &cost_rows)?;
    let total_cost: f64 = cost_rows.iter().map(|r| r.usd).sum();

    // 5. Record assets: the final clip, captions and any per-beat visuals.
    let first_generated = outcomes.iter().find(|o| o.log.generated).and_then(|o| match &o.segment.source {
        Source::Video { path } => Some(path.clone()),
        Source::Still { image, .. } => Some(image.clone()),
        _ => None,
    });
    // QA gates promotion: a clip that fails QA is renamed out of the final
    // slot and never recorded as a video asset (so publish/render flows
    // cannot pick it up as finished work).
    let qa_ok = report["ok"].as_bool().unwrap_or(false);
    let promoted_mp4 = if qa_ok {
        final_mp4.clone()
    } else {
        let rejected = dir.join("qa_failed.mp4");
        let _ = std::fs::rename(&final_mp4, &rejected);
        rejected
    };
    if qa_ok {
    let _ = ctx.store.insert_asset(&json!({
        "id": format!("clip_{}", uuid::Uuid::new_v4().simple()),
        "run_id": run_id,
        "kind": "video",
        "path": final_mp4.display().to_string(),
        "model": "ffmpeg",
        "prompt": script.id,
        "meta": json!({"character_id": script.character_id, "clip_id": script.id, "qa_ok": report["ok"], "mode": match opts.mode { Mode::Live => "live", Mode::Preview => "preview" }}),
        "created_at": troupe_core::now(),
    }));
    }
    let _ = first_generated;
    let _ = ctx.store.set_run_state(&run_id, if qa_ok { "rendered" } else { "qa_failed" });
    let _ = ctx.store.set_run_meta(&run_id, &json!({
        "script_id": script.id, "character_id": script.character_id, "look_id": script.look_id,
        "prompt": ident_of(ctx, &character, &script),
        "output": promoted_mp4.display().to_string(),
        "captions": captions.display().to_string(),
        "qa_ok": report["ok"],
        "cost_usd": (total_cost * 1e6).round() / 1e6,
        "clip_id": script.id,
        "mode": match opts.mode { Mode::Live => "live", Mode::Preview => "preview" },
    }));

    let beats_report: Vec<Value> = outcomes
        .iter()
        .enumerate()
        .map(|(i, o)| {
            json!({
                "index": i,
                "type": o.segment.kind,
                "t_start": o.segment.t_start,
                "t_end": o.segment.t_end,
                "status": o.status,
                "render": match &o.segment.source {
                    Source::Still { image, .. } => json!({"kind": "still", "path": image}),
                    Source::Video { path } => json!({"kind": "video", "path": path}),
                    Source::Placeholder { label } => json!({"kind": "placeholder", "label": label}),
                },
                "provider": o.log.provider,
                "model": o.log.model,
                "generated": o.log.generated,
                "references": o.log.references,
                "look_id": o.log.look_id,
                "on_screen": o.segment.on_screen,
                "vo_file": o.segment.vo_file,
                "usd": (o.log.usd * 1e6).round() / 1e6,
                "notes": o.notes,
            })
        })
        .collect();

    let fallbacks = outcomes.iter().filter(|o| o.status == "fallback").count();
    let placeholders = outcomes.iter().filter(|o| o.status == "placeholder").count();
    let result = json!({
        "run_id": run_id,
        "clip_id": script.id,
        "character_id": script.character_id,
        "look_id": script.look_id,
        "mode": match opts.mode { Mode::Live => "live", Mode::Preview => "preview" },
        "output": promoted_mp4.display().to_string(),
        "qa_failed": !qa_ok,
        "captions": captions.display().to_string(),
        "resolution": format!("{w}x{h}"),
        "duration": real_dur,
        "downloaded": seg_files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
        "beats": beats_report,
        "qa": report,
        "cost": {"total_usd": (total_cost * 1e6).round() / 1e6, "rows": cost_rows.len()},
        // Live-only: beats that could not be generated and fell back to a still
        // (or a placeholder). In preview mode the stills are the expected source.
        "fallbacks": fallbacks,
        "placeholders": placeholders,
        "degraded": opts.mode == Mode::Live && (fallbacks + placeholders) > 0,
        "next_step": if !qa_ok {
            "QA failed: the clip was NOT promoted to final.mp4 (see qa_failed.mp4 and qa.json). Fix the failing checks and render again."
        } else if placeholders > 0 {
            "Some beats have a placeholder card: add the named asset under assets/ (or fix the asset name), then render again."
        } else if opts.mode == Mode::Live && fallbacks > 0 {
            "Some beats fell back to the character's own still because a provider call failed; see each beat's notes, set the keys (BEATAPI_API_KEY for anchors, OPENROUTER_API_KEY for stills and speech) and render again."
        } else {
            "Review the clip, the captions and qa.json."
        },
    });
    Ok(result)
}

fn ident_of(ctx: &Ctx, c: &Character, s: &Script) -> Value {
    identity_for(ctx, c, s, &s.beats[0]).unwrap_or(Value::Null)
}

/// A plan (estimate + checks) for a script without rendering anything.
pub fn plan(ctx: &Ctx, script_value: &Value, mode_override: Option<Mode>) -> Result<Plan> {
    let mut errors = crate::models::validate_script(script_value);
    let script: Option<Script> = crate::models::parse_script(script_value).ok();
    let Some(script) = script else {
        return Err(TroupeError::invalid(format!("script does not parse: {}", errors.join("; "))));
    };
    let character = match pack::load_character(ctx, &script.character_id) {
        Ok(c) => c,
        Err(e) => return Err(TroupeError::invalid(format!("cannot load character `{}`: {e}", script.character_id))),
    };
    // Look must exist.
    if !character.looks.contains_key(&script.look_id) {
        errors.push(format!("character `{}` has no look `{}` (looks: {})", character.id, script.look_id, character.looks.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    if let Some(f) = &script.promo_feature {
        if !f.trim().is_empty() && pack::promo_feature(ctx, f).is_err() {
            errors.push(format!("promo_feature `{f}` is not in config/promo_features.json"));
        }
    }
    if !errors.is_empty() {
        return Err(TroupeError::invalid(format!("script does not validate: {}", errors.join("; "))));
    }
    let live = mode_override.unwrap_or_else(|| Mode::parse_for(ctx, &None)) == Mode::Live;
    let routes = router::plan_script(ctx, &character, &script)?;
    let est = routes["estimated"]["total_usd"].as_f64().unwrap_or(0.0);
    let warnings: Vec<String> = routes["beats"]
        .as_array()
        .map(|a| a.iter().filter_map(|b| b.get("problem").and_then(Value::as_str).map(str::to_string)).collect())
        .unwrap_or_default();
    let mut p = Plan::new(format!("Render clip `{}` for `{}` ({} beats, {:.1}s) in {} mode", script.id, character.display_name, script.beats.len(), script.beats.last().map(|b| b.t_end).unwrap_or(0.0), if live { "live" } else { "preview" }))
        .step(format!("Identity: look `{}`; refs hero_scene, face_lock, look image (+ expression ref when set)", script.look_id))
        .step("Per beat: anchor video (talking_anchor) / push-in still / local product or b-roll asset")
        .step("Per beat: TTS voice line in the character's voice")
        .step("ffmpeg: per-beat segments, overlay text, concat, voice mix, loudness normalisation, captions.srt")
        .step("QA: duration, hook, promo window, claims, identity refs, collage guard; write the cost ledger");
    if est > 0.0 && live {
        p = p.estimated(est);
    }
    Ok(p.data(json!({
        "script": script.id, "character": character.display_name, "look": script.look_id,
        "mode": if live { "live" } else { "preview" },
        "estimated_usd": est,
        "routes": routes,
        "warnings": warnings,
    })))
}

/// Run a live generation only: this is the pipeline entry. `mode` defaults to
/// live when OPENROUTER_API_KEY is set, else preview.
pub fn generate_from_args(ctx: &Ctx, args: &Value) -> Result<Value> {
    let script_val: Value = match args.get("script") {
        Some(Value::String(s)) => {
            // A script id (content/<character>/<id>.json) or a path to a JSON file.
            let p = Path::new(s);
            if p.is_file() {
                crate::models::read_json(p)?
            } else {
                let character = args.get("character").and_then(Value::as_str);
                pack::load_script_value(ctx, character, s)?
            }
        }
        Some(v @ Value::Object(_)) => v.clone(),
        _ => return Err(TroupeError::invalid("`script` must be a script id, a path, or an inline script object")),
    };
    let mut script_val = script_val;
    if let Some(ch) = args.get("character").and_then(Value::as_str) {
        if script_val.get("character_id").and_then(Value::as_str) != Some(ch) {
            script_val["character_id"] = json!(ch);
        }
    }
    if let Some(look) = args.get("look").and_then(Value::as_str) {
        script_val["look_id"] = json!(look);
    }
    let mode = if args.get("mode").and_then(Value::as_str) == Some("preview") {
        Mode::Preview
    } else if args.get("mode").and_then(Value::as_str) == Some("live") {
        Mode::Live
    } else {
        Mode::parse_for(ctx, &None)
    };
    let (w, h) = args
        .get("resolution")
        .and_then(Value::as_str)
        .and_then(parse_resolution)
        .map(|(w, h)| (Some(w), Some(h)))
        .unwrap_or((None, None));
    let opts = GenerateOptions {
        mode,
        output: args.get("output").and_then(Value::as_str),
        width: w,
        height: h,
        poll: args.get("poll").and_then(Value::as_bool).unwrap_or(true),
        wait_seconds: args.get("wait_seconds").and_then(Value::as_u64).unwrap_or(600),
        keep_segments: true,
    };
    generate(ctx, &script_val, &opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_default_to_preview_without_a_key() {
        assert_eq!(Mode::parse(&Some("preview".into())), Mode::Preview);
        assert_eq!(Mode::parse(&Some("live".into())), Mode::Live);
        // No key in the test environment -> the default is preview.
        if std::env::var("OPENROUTER_API_KEY").map(|v| v.is_empty()).unwrap_or(true) {
            assert_eq!(Mode::parse(&None), Mode::Preview);
        }
    }

    #[test]
    fn resolutions_parse() {
        assert_eq!(parse_resolution("1080x1920"), Some((1080, 1920)));
        assert_eq!(parse_resolution("nope"), None);
    }
}
