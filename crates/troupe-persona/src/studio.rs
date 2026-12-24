//! The studio capability: one UGC reel from a brief.
//!
//! The preset is a small pipeline of existing capabilities, so every step is
//! audited and every spend is in the ledger. The pipeline never publishes:
//! `studio.publish` is a separate `Remote` capability a human approves after
//! reviewing the reel. A reel is a run (`studio.reel` creates one and threads
//! its id through every call).

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{
    Actor, Approval, Ctx, Effect, InvokeRequest, InvokeResult, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError,
};

/// Everything the reel pipeline needs is already in the shared registry; the
/// studio calls it by id.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReelArgs {
    /// The persona to cast.
    pub persona: String,
    /// The product or topic.
    pub product: String,
    /// The angle or job in the user's words.
    pub brief: String,
    /// Platform: `tiktok`, `reels`, `shorts` (all 9:16).
    pub platform: Option<String>,
    /// Target length in seconds.
    pub seconds: Option<i64>,
    /// `video` (generated clip) or `image` (still + ken-burns style reel).
    pub mode: Option<String>,
    /// Video model override.
    pub video_model: Option<String>,
    /// Image model override.
    pub image_model: Option<String>,
    /// Speech model override.
    pub speech_model: Option<String>,
    /// Whether to generate the voiceover (default true).
    pub voiceover: Option<bool>,
    /// Seconds to wait for a submitted video job to finish before giving up
    /// (default 600). On timeout the run is left `video_pending` and the
    /// job id is returned in the error so the caller can poll `media.job`.
    pub wait_seconds: Option<u64>,
    /// Text model for script and caption.
    pub text_model: Option<String>,
    /// Write the AI-generated label into the caption (default true). Platforms
    /// are not sent a disclosure flag, so the label lives in the caption text.
    pub ai_disclosed: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PublishArgs {
    /// The reel/run id produced by `studio.reel`.
    pub run: String,
    /// Platform to post to.
    pub platform: Option<String>,
    /// Caption to post. When absent, the one stored on the run is used.
    pub caption: Option<String>,
    /// Confirm the asset is labelled as AI-generated.
    pub ai_disclosed: Option<bool>,
    /// The external account/handle being posted to.
    pub account: Option<String>,
    /// Visibility: `public` (default), `friends`/`private` (TikTok), `private`/`unlisted` (YouTube).
    pub visibility: Option<String>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<ReelArgs>("studio.reel", "Produce a UGC reel")
        .description(
            "Runs the UGC pipeline for one persona: writes a script, generates the visual(s) and the voiceover, and writes a caption. Returns the run id and the assets. Publishing is a separate, human-approved step. Spends money, so it requires an idempotency key: a retry with the same key returns the first result instead of producing (and paying for) a second reel.",
        )
        .group("studio")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .idempotent()
        .requires_idempotency_key()
        .handlers(plan_reel, apply_reel)?;

    registry
        .define::<PublishArgs>("studio.publish", "Publish a reel to a platform")
        .description("Publishes a finished reel to a social account. Always requires a human's approval; an agent cannot publish on its own. Requires an idempotency key so a retry cannot post twice. The AI-generated label is written into the caption text (platforms are not sent a separate flag).")
        .group("studio")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .human_only()
        .idempotent()
        .requires_idempotency_key()
        .handlers(plan_publish, apply_publish)?;

    Ok(())
}

fn plan_reel(ctx: &Ctx, a: &ReelArgs) -> Result<Plan> {
    if ctx.store.get_persona(&a.persona)?.is_none() {
        return Err(TroupeError::not_found(format!("no persona `{}`", a.persona)));
    }
    let seconds = a.seconds.unwrap_or(20);
    let mode = a.mode.clone().unwrap_or_else(|| "video".into());
    let est_video = if mode == "video" {
        let model = a.video_model.clone().unwrap_or_else(|| ctx.settings.video_model.clone());
        troupe_media::models::estimate_video_usd(&model, seconds.clamp(4, 15), Some("1080p"))
            .unwrap_or(0.05 * seconds as f64)
            + troupe_media::models::estimate_speech_usd(&"x".repeat((seconds.max(1) * 15) as usize))
            + 0.02
    } else {
        0.15
    };
    Ok(Plan::new(format!("Produce a {seconds}s UGC reel for `{}`", a.persona))
        .step("Write a script with a hook, beats and a CTA")
        .step(format!("Generate the {mode} visual(s) using the persona's identity references"))
        .step("Synthesise the voiceover in the persona's voice")
        .step("Write a caption and hashtags")
        .step("Record the run and its spend; publishing waits for a human")
        .estimated(est_video))
}

fn apply_reel(ctx: &Ctx, a: &ReelArgs) -> Result<Outcome> {
    let persona = ctx
        .store
        .get_persona(&a.persona)?
        .ok_or_else(|| TroupeError::not_found(format!("no persona `{}`", a.persona)))?;
    let run_id = format!("reel_{}", uuid::Uuid::new_v4().simple());
    ctx.store.create_run(&run_id, &format!("UGC reel for {}: {}", a.product, a.brief), "studio")?;

    // The studio calls the other capabilities through the same registry, as an
    // agent with a granted approval: this is the pipeline acting, not a human.
    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    let pipeline_ctx = Ctx {
        store: ctx.store.clone(),
        paths: ctx.paths.clone(),
        settings: ctx.settings.clone(),
        actor: Actor::agent("studio"),
        surface: Surface::Agent,
        run_id: Some(run_id.clone()),
        dry_run: false,
        approval_granted: ctx.approval_granted,
        http: ctx.http.clone(),
    };

    // 1. Script.
    let text_model = a.text_model.clone().unwrap_or_else(|| ctx.settings.text_model.clone());
    let script_prompt = format!(
        "You are a short-form UGC creator writing a {seconds}-second {platform} video about {product}.\n\
         Persona: {name} ({tone}).\n\
         Brief: {brief}\n\
         Write a script with: HOOK (first 2 seconds, spoken), 3 short beats, CTA. \
         Include a 5-point shot list (b-roll, close up, product shot, face to camera, end card). \
         Return strict JSON: {{\"hook\": \"...\", \"beats\": [\"...\"], \"cta\": \"...\", \"shot_list\": [\"...\"]}}.",
        seconds = a.seconds.unwrap_or(20),
        platform = a.platform.clone().unwrap_or_else(|| "tiktok".into()),
        product = a.product,
        name = persona.get("name").and_then(Value::as_str).unwrap_or("creator"),
        tone = persona.pointer("/brand_kit/tone").and_then(Value::as_str).unwrap_or("warm, casual"),
        brief = a.brief,
    );
    let script_raw = inner_call(&inner, &pipeline_ctx, "media.text", json!({
        "prompt": script_prompt,
        "model": text_model,
        "run": run_id,
    })).map_err(|e| fail_run(ctx, &run_id, "script", e))?;
    let script_text = script_raw.pointer("/data/text").and_then(Value::as_str).unwrap_or("").to_string();
    let script: Value = extract_json(&script_text).unwrap_or_else(|| json!({"raw": script_text}));

    // 2. Visual.
    let mode = a.mode.clone().unwrap_or_else(|| "video".into());
    let visual_prompt = format!(
        "{} — {}; shot: vertical 9:16, natural light, handheld, authentic UGC",
        script.get("hook").and_then(Value::as_str).unwrap_or(&a.brief),
        a.product
    );
    let visual_job: Value = if mode == "image" {
        let image_model = a.image_model.clone().unwrap_or_else(|| ctx.settings.image_model.clone());
        inner_call(&inner, &pipeline_ctx, "media.image", json!({
            "prompt": visual_prompt,
            "model": image_model,
            "aspect_ratio": "9:16",
            "resolution": "2K",
            "n": 3,
            "persona": a.persona,
            "run": run_id,
        })).map_err(|e| fail_run(ctx, &run_id, "image", e))?
    } else {
        let video_model = a.video_model.clone().unwrap_or_else(|| ctx.settings.video_model.clone());
        let want_seconds = a.seconds.unwrap_or(20).max(4);
        // One clip is clamped to the model's 15 s. A longer reel is split into
        // shots of up to 15 s each, submitted as separate jobs, so a 30 s brief
        // is not silently turned into a 15 s clip. Shot hints come from the script.
        let (shots, duration) = reel_shots(want_seconds);
        let shot_list: Vec<String> = script.get("shot_list").and_then(Value::as_array).map(|arr| arr.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let mut submitted = Value::Null;
        for i in 0..shots {
            let shot_prompt = shot_prompt(&visual_prompt, shots, i, &shot_list);
            let sub = inner_call(&inner, &pipeline_ctx, "media.video", json!({
                "prompt": shot_prompt,
                "model": video_model,
                "duration": duration,
                "resolution": pick_resolution(&a.video_model.clone().unwrap_or_else(|| ctx.settings.video_model.clone())),
                "aspect_ratio": "9:16",
                "generate_audio": false,
                "persona": a.persona,
                "run": run_id,
            })).map_err(|e| fail_run(ctx, &run_id, "video", e))?;
            // Every shot job is stored on the run so render.reel can join them.
            if let Some(job) = sub.pointer("/data/job_id").and_then(Value::as_str) {
                if i == 0 {
                    submitted = sub.clone();
                }
                let _ = ctx.store.insert_asset(&json!({
                    "id": format!("sh_{}", uuid::Uuid::new_v4().simple()),
                    "run_id": run_id,
                    "kind": "video_job",
                    "path": Value::Null,
                    "model": video_model,
                    "prompt": shot_prompt,
                    "job_id": job,
                    "meta": json!({"shot": i, "shots": shots}),
                    "created_at": troupe_core::now(),
                }));
            }
        }
        // Poll every shot job to completion (or the deadline) before the run
        // can become ready_for_review: a submitted job is not a visual yet.
        // A single-shot reel keeps the first job as its `visual`; every
        // completed shot is stored as a `video` asset so render.reel can join
        // the shots in order.
        let mut stored: Vec<(i64, String)> = ctx
            .store
            .list_assets_for_run(&run_id, 50)?
            .iter()
            .filter(|x| x.get("kind").and_then(Value::as_str) == Some("video_job"))
            .filter_map(|x| {
                let job = x.get("job_id").and_then(Value::as_str)?.to_string();
                let shot = x.pointer("/meta/shot").and_then(Value::as_i64).unwrap_or(0);
                Some((shot, job))
            })
            .collect();
        stored.sort();
        let job_ids: Vec<String> = stored.into_iter().map(|(_, job)| job).collect();
        if job_ids.is_empty() {
            return Err(TroupeError::provider(format!("media.video returned no job_id: {submitted}")));
        }
        let wait = a.wait_seconds.unwrap_or(600);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait.max(1));
        let mut completed: Vec<Value> = Vec::new();
        for job_id in &job_ids {
            loop {
                let job = inner_call(&inner, &pipeline_ctx, "media.job", json!({"job_id": job_id}))?;
                let st = job.pointer("/data/status").and_then(Value::as_str).unwrap_or("").to_string();
                if st == "completed" {
                    if job.pointer("/data/file").and_then(Value::as_str).is_none() {
                        // media.job errors on this now; defence in depth.
                        return Err(TroupeError::provider(format!("video job {job_id} completed without a file")));
                    }
                    completed.push(job);
                    break;
                }
                if matches!(st.as_str(), "failed" | "cancelled" | "expired") {
                    let _ = ctx.store.set_run_state(&run_id, "failed");
                    return Err(TroupeError::provider(format!(
                        "video job {job_id} ended as {st}: {}",
                        job.pointer("/data/error").and_then(Value::as_str).unwrap_or("")
                    )));
                }
                if std::time::Instant::now() >= deadline {
                    let _ = ctx.store.set_run_state(&run_id, "video_pending");
                    return Err(TroupeError::provider(format!(
                        "video job {job_id} is still `{st}` after {wait}s (run {run_id} left video_pending); poll it with media.job job_id={job_id} — the run is not ready_for_review until the clip is downloaded"
                    )));
                }
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
        }
        completed.into_iter().next().unwrap_or(Value::Null)
    };

    // 3. Voiceover.
    let speech_job = if a.voiceover.unwrap_or(true) {
        let spoken = format!(
            "{}\n{}",
            script.get("hook").and_then(Value::as_str).unwrap_or(""),
            script.get("beats").and_then(Value::as_array).map(|b| b.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")).unwrap_or_default()
        );
        inner_call(&inner, &pipeline_ctx, "media.speech", json!({
            "text": spoken.trim(),
            "model": a.speech_model,
            "persona": a.persona,
            "run": run_id,
        })).map_err(|e| fail_run(ctx, &run_id, "speech", e))?
    } else {
        Value::Null
    };

    // 4. Caption.
    let caption_prompt = format!(
        "Write a short {platform} caption for this UGC reel about {product}. Include 4 hashtags. Return strict JSON: {{\"caption\": \"...\", \"hashtags\": [\"...\"]}}.",
        platform = a.platform.clone().unwrap_or_else(|| "tiktok".into()),
        product = a.product
    );
    let caption_raw = inner_call(&inner, &pipeline_ctx, "media.text", json!({
        "prompt": caption_prompt,
        "model": text_model,
        "run": run_id,
    })).map_err(|e| fail_run(ctx, &run_id, "caption", e))?;
    let caption_text = caption_raw.pointer("/data/text").and_then(Value::as_str).unwrap_or("").to_string();
    let caption = caption_with_disclosure(&caption_text, a.ai_disclosed.unwrap_or(true));

    ctx.store.set_run_state(&run_id, "ready_for_review")?;
    // Read the run back after the media calls so the reported cost is the
    // spend recorded during this reel, not the zero from when it was created.
    let run = ctx.store.get_run(&run_id)?.unwrap_or_else(|| troupe_core::RunRow {
        id: run_id.clone(),
        goal: String::new(),
        mode: "studio".into(),
        state: "ready_for_review".into(),
        created_at: String::new(),
        updated_at: String::new(),
        cost_usd: 0.0,
        meta: Value::Null,
    });
    let _ = ctx.store.set_run_meta(&run_id, &json!({
        "caption": caption.get("caption").and_then(Value::as_str).unwrap_or(""),
        "hashtags": caption.get("hashtags").cloned().unwrap_or(Value::Null),
        "platform": a.platform.clone().unwrap_or_else(|| "tiktok".into()),
    }));

    Ok(Outcome::with_data(
        format!("reel {run_id} ready for review"),
        json!({
            "run_id": run_id,
            "status": "ready_for_review",
            "persona": a.persona,
            "platform": a.platform.clone().unwrap_or_else(|| "tiktok".into()),
            "script": script,
            "visual": visual_job,
            "voiceover": speech_job,
            "caption": caption,
            "cost_usd": run.cost_usd,
            "next_step": "Review the assets. Call render.reel to make one .mp4, then either share it yourself (Download) or call studio.publish with the run id; a human must approve publishing.",
        }),
    ))
}

fn plan_publish(ctx: &Ctx, a: &PublishArgs) -> Result<Plan> {
    let run = ctx
        .store
        .get_run(&a.run)?
        .ok_or_else(|| TroupeError::not_found(format!("no run `{}`", a.run)))?;
    if run.state != "ready_for_review" && run.state != "approved" {
        return Err(TroupeError::invalid(format!(
            "run `{}` is {}, not ready to publish",
            a.run, run.state
        )));
    }
    Ok(Plan::new(format!("Publish reel {} to {}", a.run, a.platform.clone().unwrap_or_else(|| "tiktok".into())))
        .step("Post the rendered clip to the account")
        .step("Include the AI-generated label when disclosure is on")
        .requires_approval()
        .data(json!({"run": a.run, "account": a.account})))
}

fn apply_publish(ctx: &Ctx, a: &PublishArgs) -> Result<Outcome> {
    let run = ctx
        .store
        .get_run(&a.run)?
        .ok_or_else(|| TroupeError::not_found(format!("no run `{}`", a.run)))?;
    if run.state != "ready_for_review" && run.state != "approved" && run.state != "rendered" {
        return Err(TroupeError::invalid(format!("run `{}` is not ready to publish", a.run)));
    }
    let platform = a.platform.clone().unwrap_or_else(|| "tiktok".into());
    let caption = a.caption.clone().unwrap_or_else(|| {
        run.meta.get("caption").and_then(Value::as_str).unwrap_or("").to_string()
    });

    // Find the file to post: the render first, then a video asset, then an image.
    let assets = ctx.store.list_assets_for_run(&a.run, 500)?;
    let file = assets
        .iter()
        .filter_map(|x| x.get("path").and_then(Value::as_str).map(|p| (x.get("kind").and_then(Value::as_str).unwrap_or(""), p)))
        .find(|(kind, _)| *kind == "render")
        .or_else(|| {
            assets
                .iter()
                .filter_map(|x| x.get("path").and_then(Value::as_str).map(|p| (x.get("kind").and_then(Value::as_str).unwrap_or(""), p)))
                .find(|(kind, _)| *kind == "video")
        })
        .map(|(_, p)| p.to_string());

    let Some(file) = file else {
        return Err(TroupeError::invalid(format!(
            "run `{}` has no rendered video to publish; call render.reel first",
            a.run
        )));
    };

    let visibility = crate::social::normalize_visibility(&platform, a.visibility.as_deref().unwrap_or("public"))?;
    let result = crate::social::post(ctx, &platform, &file, &caption, a.account.as_deref(), &visibility)?;
    let state = if result.posted { "published" } else { "ready_for_review" };
    ctx.store.set_run_state(&a.run, state)?;
    let _ = ctx.store.insert_asset(&json!({
        "id": format!("pub_{}", uuid::Uuid::new_v4().simple()),
        "run_id": a.run,
        "kind": "publication",
        "path": file,
        "meta": json!({
            "platform": platform,
            "account": a.account,
            "caption": caption,
            "ai_disclosed": a.ai_disclosed.unwrap_or(true),
            "visibility": visibility,
            "posted": result.posted,
            "post_id": result.post_id,
            "post_url": result.post_url,
            "detail": result.detail,
        }),
        "created_at": troupe_core::now(),
    }));
    let summary = if result.posted {
        format!("reel {} published to {}", a.run, platform)
    } else {
        format!("reel {} recorded, not posted: {}", a.run, result.detail)
    };
    Ok(Outcome::with_data(
        summary,
        json!({
            "run": a.run,
            "platform": platform,
            "posted": result.posted,
            "post_id": result.post_id,
            "post_url": result.post_url,
            "detail": result.detail,
            "ai_disclosed": a.ai_disclosed.unwrap_or(true),
        }),
    ))
}

/// The highest resolution the model supports that is no higher than 1080p
/// (unknown models keep the 1080p request; the provider validates).
fn pick_resolution(model: &str) -> String {
    let Some(m) = troupe_media::models::video_model(model) else {
        return "1080p".into();
    };
    // Highest supported resolution at or below 1080p; if the model supports
    // none (a 2K-only model), its lowest.
    let rank = |r: &str| match r {
        "480p" => 480,
        "720p" => 720,
        "768p" => 768,
        "1080p" => 1080,
        "2K" => 2000,
        "4K" => 4000,
        _ => -1,
    };
    let mut ranked: Vec<(i32, &str)> = m.resolutions.iter().map(|r| (rank(r), *r)).filter(|(k, _)| *k > 0).collect();
    ranked.sort_by_key(|(k, _)| *k);
    ranked.iter().rev().find(|(k, _)| *k <= 1080).or_else(|| ranked.first()).map(|(_, r)| r.to_string()).unwrap_or_else(|| "1080p".into())
}

/// Parse the caption model's reply and add the AI-generated label to the
/// caption text when disclosure is on. Platforms get no disclosure flag, so
/// the label is written into the caption itself (once).
fn caption_with_disclosure(caption_text: &str, disclose: bool) -> Value {
    let mut caption = extract_json(caption_text).unwrap_or_else(|| json!({"caption": caption_text, "hashtags": []}));
    if disclose {
        let text = caption.get("caption").and_then(Value::as_str).unwrap_or("").to_string();
        if !text.to_lowercase().contains("ai-generated") {
            let labelled = if text.trim().is_empty() { "#ai-generated".to_string() } else { format!("{text} #ai-generated") };
            caption["caption"] = json!(labelled);
        }
    }
    caption
}

/// How many shots a reel of `want_seconds` is split into: a single generated
/// clip is at most 15 s, so a longer reel is several shots of equal length
/// (each clamped to 4..=15 s). A 30 s brief becomes two 15 s shots.
fn reel_shots(want_seconds: i64) -> (usize, i64) {
    let want = want_seconds.max(4);
    // Smallest shot count whose rounded per-shot length still covers the brief
    // without exceeding 15 s: 20 s -> 2 x 10, 30 s -> 2 x 15, 31 s -> 3 x 11.
    let mut shots = ((want as f64) / 15.0).ceil().max(1.0) as usize;
    let mut per = ((want as f64) / shots as f64).ceil().clamp(4.0, 15.0) as i64;
    while per > 15 && shots < 64 {
        shots += 1;
        per = ((want as f64) / shots as f64).ceil().clamp(4.0, 15.0) as i64;
    }
    (shots, per)
}

/// A short, deterministic prompt for one shot of a multi-shot reel, so the
/// shot list (from the script) is used when present and the shot number is
/// always visible to the model.
fn shot_prompt(visual_prompt: &str, shots: usize, i: usize, shot_list: &[String]) -> String {
    if shots <= 1 {
        return visual_prompt.to_string();
    }
    let hint = shot_list.get(i).map(String::as_str).unwrap_or("");
    if hint.trim().is_empty() {
        format!("{visual_prompt} (shot {} of {shots})", i + 1)
    } else {
        format!("{visual_prompt} (shot {} of {shots}: {hint})", i + 1)
    }
}

/// A mid-reel failure fails the run cleanly: the run state becomes `failed`
/// and the step and error are stored on it, so the spend and the assets
/// already made stay visible instead of the run sitting `active` forever.
fn fail_run(ctx: &Ctx, run_id: &str, step: &str, e: TroupeError) -> TroupeError {
    let _ = ctx.store.set_run_state(run_id, "failed");
    let _ = ctx.store.set_run_meta(run_id, &json!({"failed_at": step, "error": e.to_string()}));
    e
}

/// Call another capability through the registry as a human-approved pipeline
/// step, returning the outcome's data plus a top-level `data` key for callers.
fn inner_call(inner: &Registry, ctx: &Ctx, id: &str, args: Value) -> Result<Value> {
    let req = InvokeRequest::new(id).args(args);
    let r: InvokeResult = inner.dispatch(ctx, &req, Approval::Granted)?;
    let outcome = r.outcome.ok_or_else(|| TroupeError::internal(format!("`{id}` returned no outcome")))?;
    Ok(json!({"summary": outcome.summary, "data": outcome.data}))
}

/// Pull the first JSON object out of a model's reply, tolerating code fences.
fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_extracted_from_fenced_replies() {
        let v = extract_json("here:\n```json\n{\"hook\":\"hi\"}\n```\n").unwrap();
        assert_eq!(v["hook"], "hi");
        assert!(extract_json("no json here").is_none());
    }

    #[test]
    fn disclosure_label_is_written_into_the_caption_once() {
        let c = caption_with_disclosure("{\"caption\": \"Glow up in 3 steps\", \"hashtags\": [\"#skincare\"]}", true);
        assert_eq!(c["caption"], "Glow up in 3 steps #ai-generated");
        assert_eq!(c["hashtags"][0], "#skincare");
        // Running it again does not stack the label.
        let again = caption_with_disclosure(&c.to_string(), true);
        assert_eq!(again["caption"].as_str().unwrap().matches("#ai-generated").count(), 1);
        // An empty or non-JSON reply still gets the label.
        let plain = caption_with_disclosure("just text", true);
        assert_eq!(plain["caption"], "just text #ai-generated");
        let empty = caption_with_disclosure("", true);
        assert_eq!(empty["caption"], "#ai-generated");
        // Disclosure off leaves the caption alone.
        let off = caption_with_disclosure("{\"caption\": \"Plain\", \"hashtags\": []}", false);
        assert_eq!(off["caption"], "Plain");
    }

    #[test]
    fn a_long_reel_is_split_into_shots_of_at_most_15_seconds() {
        assert_eq!(reel_shots(20), (2, 10));
        assert_eq!(reel_shots(30), (2, 15));
        assert_eq!(reel_shots(31), (3, 11)); // never over 15 s per shot
        for want in 4..=90 {
            let (shots, per) = reel_shots(want);
            assert!((4..=15).contains(&per), "want {want}: {per}s per shot");
            assert!(shots * per as usize >= want as usize, "want {want}: {shots} x {per}s is short");
        }
        assert_eq!(reel_shots(45), (3, 15));
        assert_eq!(reel_shots(15), (1, 15));
        assert_eq!(reel_shots(10), (1, 10));
        assert_eq!(reel_shots(3), (1, 4));
    }

    #[test]
    fn shot_prompt_uses_the_script_shot_list() {
        let list = vec!["b-roll".to_string(), "close up".to_string()];
        assert_eq!(shot_prompt("a reel", 1, 0, &list), "a reel");
        assert_eq!(shot_prompt("a reel", 2, 1, &list), "a reel (shot 2 of 2: close up)");
        assert_eq!(shot_prompt("a reel", 3, 2, &list), "a reel (shot 3 of 3)");
    }

    #[test]
    fn a_mid_reel_failure_marks_the_run_failed_with_the_step() {
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::new(
            Arc::new(troupe_core::Store::open_in_memory().unwrap()),
            Arc::new(troupe_core::Paths::rooted(dir.path())),
            Arc::new(troupe_core::Settings::default()),
            troupe_core::Actor::human(troupe_core::Surface::Cli),
            troupe_core::Surface::Cli,
        );
        ctx.store.create_run("reel_t", "UGC reel", "studio").unwrap();
        let err = fail_run(&ctx, "reel_t", "speech", TroupeError::provider("tts down"));
        assert!(err.to_string().contains("tts down"));
        let run = ctx.store.get_run("reel_t").unwrap().unwrap();
        assert_eq!(run.state, "failed");
        assert_eq!(run.meta["failed_at"], "speech");
        assert!(run.meta["error"].as_str().unwrap().contains("tts down"));
    }
}
