//! The media capabilities: text, image, video (submit/poll), speech, catalogue.
//!
//! Spending capabilities (`media.image`, `media.video`, `media.speech`,
//! `media.text`) are `Remote`: they cost money on OpenRouter, so the dispatcher
//! refuses them without a human's approval and records the estimate in the
//! plan. `media.models` and `media.job` are `Read`.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Approval, Ctx, Effect, InvokeRequest, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError};

use crate::models;
use crate::openrouter::Client;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TextArgs {
    /// What to write.
    pub prompt: String,
    /// Optional system instruction.
    pub system: Option<String>,
    /// Model slug; defaults to the configured text model.
    pub model: Option<String>,
    /// Cap on output tokens.
    pub max_tokens: Option<u32>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImageArgs {
    /// Image prompt.
    pub prompt: String,
    /// Model slug; defaults to `settings.image_model`.
    pub model: Option<String>,
    /// Aspect ratio, e.g. `9:16`.
    pub aspect_ratio: Option<String>,
    /// Resolution tier, e.g. `2K`.
    pub resolution: Option<String>,
    /// How many images, 1-10.
    pub n: Option<u32>,
    /// Reference image URLs for identity or style.
    pub references: Option<Vec<String>>,
    /// Persona to attach the asset to and to pull references from.
    pub persona: Option<String>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct VideoArgs {
    /// Video prompt.
    pub prompt: String,
    /// Model slug; defaults to `settings.video_model`.
    pub model: Option<String>,
    /// Duration in seconds; must be one the model supports.
    pub duration: Option<i64>,
    /// Resolution tier, e.g. `1080p`.
    pub resolution: Option<String>,
    /// Aspect ratio, e.g. `9:16`.
    pub aspect_ratio: Option<String>,
    /// Generate audio with the video when the model allows.
    pub generate_audio: Option<bool>,
    /// First/last frame image URLs: `{ first_frame: url }` or `{ last_frame: url }`.
    pub frame_images: Option<Value>,
    /// Reference image URLs (identity consistency).
    pub references: Option<Vec<String>>,
    /// Persona whose reference images are used when `references` is empty.
    pub persona: Option<String>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct JobArgs {
    /// OpenRouter job id returned by `media.video`.
    pub job_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SpeechArgs {
    /// Text to speak.
    pub text: String,
    /// Model slug; defaults to `settings.speech_model`.
    pub model: Option<String>,
    /// Voice id; defaults to `settings.speech_voice`.
    pub voice: Option<String>,
    /// Delivery instructions where the model supports them.
    pub instructions: Option<String>,
    /// Audio format: `mp3`, `pcm` or `wav`.
    pub format: Option<String>,
    /// Persona whose voice settings are used when `voice` is absent.
    pub persona: Option<String>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ModelsArgs {
    /// Restrict to one provider prefix, e.g. `google/`.
    pub prefix: Option<String>,
}

/// Register every media capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<TextArgs>("media.text", "Write text with an LLM")
        .description("Calls OpenRouter's chat completions endpoint. Used for scripts, hooks, captions and copy. Spends credits.")
        .group("media")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_text, apply_text)?;

    registry
        .define::<ImageArgs>("media.image", "Generate an image")
        .description("Generates one or more images through OpenRouter's Image API. The persona's identity references are attached automatically. Spends credits.")
        .group("media")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_image, apply_image)?;

    registry
        .define::<VideoArgs>("media.video", "Submit a video generation job")
        .description("Submits an asynchronous video job to OpenRouter's Video API and returns its job id. Use media.job to poll it. Spends credits when it runs.")
        .group("media")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_video, apply_video)?;

    registry
        .define::<JobArgs>("media.job", "Poll a video job")
        .description("Polls an OpenRouter video job; on completion, downloads the output into the troupe outputs folder and records the actual cost. Costs nothing.")
        .group("media")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(plan_job, apply_job)?;

    registry
        .define::<SpeechArgs>("media.speech", "Generate speech")
        .description("Synthesises speech with OpenRouter's Text-to-Speech API and saves the audio. Spends credits.")
        .group("media")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_speech, apply_speech)?;

    registry
        .define::<ModelsArgs>("media.models", "List video models")
        .description("Lists the video models OpenRouter advertises, with their durations, resolutions, aspect ratios and input modalities. Costs nothing.")
        .group("media")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_models, apply_models)?;

    registry
        .define::<ModelsArgs>("image.models", "List image models")
        .description("Lists the image models OpenRouter advertises, with the resolutions and aspect ratios each accepts and how many reference images it takes (edit-capable models). Costs nothing.")
        .group("image")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List image models")),
            |ctx, a| {
                let prefix = a.prefix.clone().unwrap_or_default();
                let mut live: Vec<Value> = Vec::new();
                let mut live_error: Option<String> = None;
                match Client::new(ctx).image_models() {
                    Ok(v) => {
                    for m in v {
                        let id = m.get("id").and_then(Value::as_str).unwrap_or("");
                        if !prefix.is_empty() && !id.starts_with(&prefix) {
                            continue;
                        }
                        let sp = m.get("supported_parameters").cloned().unwrap_or(Value::Null);
                        live.push(json!({
                            "id": id,
                            "name": m.get("name"),
                            "resolutions": sp.get("resolution").and_then(|r| r.get("values")).cloned().unwrap_or(Value::Null),
                            "aspect_ratios": sp.get("aspect_ratio").and_then(|r| r.get("values")).cloned().unwrap_or(Value::Null),
                            "references": sp.get("input_references"),
                            "seed": sp.get("seed").is_some(),
                        }));
                    }
                    }
                    Err(e) => live_error = Some(e.to_string()),
                }
                let mut data = json!({"models": live});
                if let Some(e) = &live_error {
                    data["openrouter_error"] = json!(e);
                }
                Ok(Outcome::with_data(format!("{} image model(s){}", data["models"].as_array().map(|a| a.len()).unwrap_or(0), if live_error.is_some() { " (online catalogue failed; see openrouter_error)" } else { "" }), data))
            },
        )?;

    registry
        .define::<ModelsArgs>("audio.models", "List speech and audio models")
        .description("Lists the speech/audio models OpenRouter advertises (voices for the text-to-speech models). Costs nothing.")
        .group("audio")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List speech and audio models")),
            |ctx, a| {
                let prefix = a.prefix.clone().unwrap_or_default();
                let mut live = Vec::new();
                let mut live_error: Option<String> = None;
                match Client::new(ctx).speech_models() {
                    Ok(v) => {
                    for m in v {
                        let id = m.get("id").and_then(Value::as_str).unwrap_or("");
                        if !prefix.is_empty() && !id.starts_with(&prefix) {
                            continue;
                        }
                        live.push(json!({"id": id, "name": m.get("name")}));
                    }
                    }
                    Err(e) => live_error = Some(e.to_string()),
                }
                let mut data = json!({"models": live});
                if let Some(e) = &live_error {
                    data["openrouter_error"] = json!(e);
                }
                Ok(Outcome::with_data(format!("{} audio model(s){}", data["models"].as_array().map(|a| a.len()).unwrap_or(0), if live_error.is_some() { " (online catalogue failed; see openrouter_error)" } else { "" }), data))
            },
        )?;

    Ok(())
}

fn text_model(ctx: &Ctx, model: Option<&str>) -> String {
    model.unwrap_or(&ctx.settings.text_model).to_string()
}

// ---- text ---------------------------------------------------------------

fn plan_text(ctx: &Ctx, a: &TextArgs) -> Result<Plan> {
    let model = text_model(ctx, a.model.as_deref());
    Ok(Plan::new(format!("Ask {model} to write {} characters", a.prompt.chars().count()))
        .step("Send the prompt to OpenRouter chat completions")
        .step("Return the generated text")
        .estimated(0.01))
}

fn apply_text(ctx: &Ctx, a: &TextArgs) -> Result<Outcome> {
    let model = text_model(ctx, a.model.as_deref());
    let text = Client::new(ctx).chat(&model, a.system.as_deref(), &a.prompt, a.max_tokens)?;
    let id = format!("sp_{}", uuid::Uuid::new_v4().simple());
    let _ = ctx.store.insert_spend(&troupe_core::SpendRow {
        id,
        run_id: a.run.clone(),
        capability: "media.text".into(),
        model: model.clone(),
        provider: "openrouter".into(),
        kind: "text".into(),
        estimated_usd: 0.01,
        actual_usd: None,
        job_id: None,
        status: "completed".into(),
        output: None,
        created_at: troupe_core::now(),
    });
    Ok(Outcome::with_data(format!("{model} wrote {} characters", text.chars().count()), json!({"model": model, "text": text})))
}

// ---- images -------------------------------------------------------------

/// The largest local file inlined as a data URL (20 MB, base64 adds a third:
/// about 27 MB, under the 30 MB per-image limit of the image models).
pub(crate) const MAX_INLINE_REFERENCE_BYTES: u64 = 20 * 1024 * 1024;

/// Turn a reference into something OpenRouter can fetch: http(s) URLs and
/// data URLs pass through; a local file path, an absolute output path, or an
/// `/api/media/...` web path becomes a base64 data URL from the file on disk.
/// A reference that cannot be read is returned unchanged (the provider reports it).
pub(crate) fn resolve_reference(ctx: &Ctx, r: &str) -> String {
    use base64::Engine as _;
    let t = r.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("data:") {
        return t.to_string();
    }
    let outputs = ctx.paths.outputs();
    let root = &ctx.paths.root;
    let candidates: Vec<std::path::PathBuf> = if let Some(rest) = t.strip_prefix("/api/media/") {
        let clean = rest.split('?').next().unwrap_or(rest);
        vec![outputs.join(clean)]
    } else {
        let p = std::path::Path::new(t);
        if p.is_absolute() {
            vec![p.to_path_buf()]
        } else if let Some(rest) = t.strip_prefix("/outputs/").or_else(|| t.strip_prefix("outputs/")) {
            vec![outputs.join(rest)]
        } else {
            vec![root.join("characters").join(t), outputs.join(t), root.join(t)]
        }
    };
    for c in candidates {
        let canon = c.canonicalize().ok();
        let Some(canon) = canon else { continue };
        // only files under the troupe home (characters, outputs, assets) are read.
        let inside = [root.canonicalize().ok(), outputs.canonicalize().ok()].into_iter().flatten().any(|base| canon.starts_with(&base));
        if !inside || !canon.is_file() {
            continue;
        }
        // A reference larger than this is not inlined as a data URL: it would
        // exceed the provider's request limit and fail the whole call with an
        // opaque 400. It is returned unchanged so the provider reports it.
        let Ok(meta) = std::fs::metadata(&canon) else { continue };
        if meta.len() > MAX_INLINE_REFERENCE_BYTES {
            return t.to_string();
        }
        let Ok(bytes) = std::fs::read(&canon) else { continue };
        let mime = match canon.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("jpg") | Some("jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            Some("mp4") => "video/mp4",
            Some("mov") => "video/quicktime",
            _ => "image/png",
        };
        return format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes));
    }
    t.to_string()
}

pub(crate) fn persona_references(ctx: &Ctx, persona: Option<&str>) -> (Vec<String>, Option<String>) {
    let Some(id) = persona else { return (Vec::new(), None) };
    let Some(p) = ctx.store.get_persona(id).ok().flatten() else { return (Vec::new(), Some(id.to_string())) };
    let refs = p
        .pointer("/identity/reference_images")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    (refs, Some(id.to_string()))
}

/// Validate the shared image arguments against the limits troupe documents
/// (n 1-10, a W:H aspect ratio, a known resolution tier). A bad value is
/// refused before a model would see it.
pub(crate) fn validate_image_args(n: Option<u32>, aspect_ratio: Option<&str>, resolution: Option<&str>) -> Result<()> {
    if let Some(n) = n {
        if !(1..=10).contains(&n) {
            return Err(TroupeError::invalid(format!("`n` must be between 1 and 10, got {n}")));
        }
    }
    if let Some(ar) = aspect_ratio {
        let ok = matches!(ar, "1:1" | "16:9" | "9:16" | "4:3" | "3:4" | "3:2" | "2:3" | "21:9" | "9:21" | "5:4" | "4:5" | "2:1" | "5:2");
        if !ok {
            return Err(TroupeError::invalid(format!("`aspect_ratio` `{ar}` is not one of 1:1, 16:9, 9:16, 4:3, 3:4, 3:2, 2:3, 21:9, 5:4, 4:5, 2:1 or 5:2")));
        }
    }
    if let Some(r) = resolution {
        let ok = matches!(r, "512" | "768" | "1K" | "1.5K" | "2K" | "2.5K" | "3.5K" | "4K" | "8K");
        if !ok {
            return Err(TroupeError::invalid(format!("`resolution` `{r}` is not one of 512, 768, 1K, 1.5K, 2K, 2.5K, 3.5K, 4K or 8K")));
        }
    }
    Ok(())
}

fn plan_image(ctx: &Ctx, a: &ImageArgs) -> Result<Plan> {
    let model = a.model.clone().unwrap_or_else(|| ctx.settings.image_model.clone());
    let n = a.n.unwrap_or(1);
    validate_image_args(Some(n), a.aspect_ratio.as_deref(), a.resolution.as_deref())?;
    let est = models::estimate_image_usd(&model, n);
    Ok(Plan::new(format!("Generate {n} image(s) with {model}"))
        .step(format!("Prompt: {}", a.prompt.chars().take(140).collect::<String>()))
        .step("Send to OpenRouter Image API")
        .step("Save each result to the outputs folder and record its cost")
        .estimated(est)
        .data(json!({"model": model, "n": n, "aspect_ratio": a.aspect_ratio})))
}

fn apply_image(ctx: &Ctx, a: &ImageArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| ctx.settings.image_model.clone());
    let n = a.n.unwrap_or(1);
    validate_image_args(Some(n), a.aspect_ratio.as_deref(), a.resolution.as_deref())?;
    let (persona_refs, persona_id) = persona_references(ctx, a.persona.as_deref());
    let mut refs = a.references.clone().unwrap_or_default();
    refs.extend(persona_refs);
    // Uploaded files, generated images and character photos become data URLs
    // so the provider can read them without a public link.
    let refs: Vec<String> = refs.iter().map(|r| resolve_reference(ctx, r)).collect();
    let client = Client::new(ctx);
    let (urls, cost, gen_id) = client.generate_image(
        &model,
        &a.prompt,
        a.aspect_ratio.as_deref(),
        a.resolution.as_deref(),
        n,
        &refs,
    )?;
    let mut paths = Vec::new();
    for (i, u) in urls.iter().enumerate() {
        let path = save_media(ctx, u, "png", i)?;
        paths.push(path.clone());
        let asset_id = format!("img_{}", uuid::Uuid::new_v4().simple());
        let _ = ctx.store.insert_asset(&json!({
            "id": asset_id,
            "persona_id": persona_id,
            "run_id": a.run,
            "kind": "image",
            "path": path,
            "url": if u.starts_with("data:") { Value::Null } else { json!(u) },
            "model": model,
            "prompt": a.prompt,
            "job_id": gen_id,
            "created_at": troupe_core::now(),
        }));
    }
    record_spend(ctx, a.run.as_deref(), "media.image", &model, "image", models::estimate_image_usd(&model, n), cost, gen_id.as_deref(), &paths.first().cloned());
    Ok(Outcome::with_data(
        format!("{model} produced {} image(s)", urls.len()),
        json!({"model": model, "files": paths, "urls": urls, "cost_usd": cost}),
    ))
}

// ---- video --------------------------------------------------------------

fn plan_video(ctx: &Ctx, a: &VideoArgs) -> Result<Plan> {
    let model = a.model.clone().unwrap_or_else(|| ctx.settings.video_model.clone());
    let duration = a.duration.unwrap_or(5);
    models::validate_video(&model, Some(duration), a.resolution.as_deref(), a.aspect_ratio.as_deref(), a.generate_audio)
        .map_err(TroupeError::invalid)?;
    let est = models::estimate_video_usd(&model, duration, a.resolution.as_deref()).unwrap_or(0.5);
    Ok(Plan::new(format!("Generate a {duration}s video with {model}"))
        .step(format!("Prompt: {}", a.prompt.chars().take(140).collect::<String>()))
        .step("Submit to OpenRouter Video API (asynchronous)")
        .step("Poll with media.job until complete, then download the clip")
        .estimated(est)
        .data(json!({"model": model, "duration": duration, "resolution": a.resolution, "aspect_ratio": a.aspect_ratio})))
}

fn apply_video(ctx: &Ctx, a: &VideoArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| ctx.settings.video_model.clone());
    let duration = a.duration.unwrap_or(5);
    let (persona_refs, _) = persona_references(ctx, a.persona.as_deref());
    let mut refs = a.references.clone().unwrap_or_default();
    refs.extend(persona_refs);
    let refs: Vec<String> = refs.iter().map(|r| resolve_reference(ctx, r)).collect();

    let mut body = json!({
        "model": model,
        "prompt": a.prompt,
        "duration": duration,
    });
    if let Some(r) = &a.resolution {
        body["resolution"] = json!(r);
    }
    if let Some(ar) = &a.aspect_ratio {
        body["aspect_ratio"] = json!(ar);
    }
    if let Some(ga) = a.generate_audio {
        body["generate_audio"] = json!(ga);
    }
    if let Some(frames) = &a.frame_images {
        let mut list = Vec::new();
        for kind in ["first_frame", "last_frame"] {
            if let Some(u) = frames.get(kind).and_then(Value::as_str) {
                list.push(json!({"type": "image_url", "image_url": {"url": resolve_reference(ctx, u)}, "frame_type": kind}));
            }
        }
        if !list.is_empty() {
            body["frame_images"] = Value::Array(list);
        }
    }
    if !refs.is_empty() {
        body["input_references"] = refs
            .iter()
            .map(|u| json!({"type": "image_url", "image_url": {"url": u}}))
            .collect();
    }

    let submitted = Client::new(ctx).submit_video(&body)?;
    let est = models::estimate_video_usd(&model, duration, a.resolution.as_deref()).unwrap_or(0.5);
    let spend_id = format!("sp_{}", uuid::Uuid::new_v4().simple());
    ctx.store.insert_spend(&troupe_core::SpendRow {
        id: spend_id,
        run_id: a.run.clone(),
        capability: "media.video".into(),
        model: model.clone(),
        provider: "openrouter".into(),
        kind: "video".into(),
        estimated_usd: est,
        actual_usd: None,
        job_id: Some(submitted.id.clone()),
        status: "submitted".into(),
        output: None,
        created_at: troupe_core::now(),
    })?;
    // The estimate belongs on the run now: this is what the person sees as the
    // run's spend while the job renders. media.job then reconciles the run to
    // the actual charge (it must not add the actual on top of this estimate).
    if let Some(run) = &a.run {
        let _ = ctx.store.add_run_cost(run, est);
    }
    Ok(Outcome::with_data(
        format!("submitted video job {} ({})", submitted.id, submitted.status),
        json!({
            "job_id": submitted.id,
            "polling_url": submitted.polling_url,
            "status": submitted.status,
            "model": model,
            "estimated_usd": est,
        }),
    ))
}

fn plan_job(_: &Ctx, a: &JobArgs) -> Result<Plan> {
    Ok(Plan::new(format!("Poll video job {}", a.job_id))
        .step("GET the OpenRouter job status")
        .step("If completed, download the video into the outputs folder")
        .step("Record the actual cost from the job"))
}

fn apply_job(ctx: &Ctx, a: &JobArgs) -> Result<Outcome> {
    let client = Client::new(ctx);
    let poll = format!("{}/api/v1/videos/{}", ctx.settings.openrouter_origin.trim_end_matches('/'), a.job_id);
    let status = client.poll_video(&poll)?;
    let mut output = None;
    if status.status == "completed" {
        // Unsigned URLs first, then the provider-signed ones. A completed
        // job with no downloadable URL is an error, never a silent
        // "completed" outcome with file=null.
        let url = status.unsigned_urls.first().or_else(|| status.signed_urls.first());
        match url {
            Some(url) => {
                let bytes = client.download_video(url)?;
                let path = ctx.paths.outputs().join(format!("{}.mp4", a.job_id));
                std::fs::write(&path, &bytes)?;
                output = Some(path.to_string_lossy().to_string());
            }
            None => {
                if let Some(row) = ctx.store.get_spend_by_job(&a.job_id)? {
                    ctx.store.update_spend(&row.id, "completed_no_file", status.cost, None)?;
                }
                return Err(TroupeError::provider(format!(
                    "video job {} completed but returned no download URL (unsigned_urls and signed urls both empty); the spend is recorded as completed_no_file",
                    a.job_id
                )));
            }
        }
        // Record the actual cost against the ledger row.
        if let Some(row) = ctx.store.get_spend_by_job(&a.job_id)? {
            ctx.store.update_spend(&row.id, "completed", status.cost, output.as_deref())?;
            // The clip is now a first-class asset of the run: render.reel and
            // studio.publish find a run's video through the assets table.
            if let Some(p) = &output {
                let _ = ctx.store.insert_asset(&json!({
                    "id": format!("vid_{}", uuid::Uuid::new_v4().simple()),
                    "run_id": row.run_id,
                    "kind": "video",
                    "path": p,
                    "model": row.model,
                    "job_id": a.job_id,
                    "meta": json!({"capability": "media.job"}),
                    "created_at": troupe_core::now(),
                }));
            }
            // media.video added the estimate to the run when the job was
            // submitted. Reconcile the run's cost with the actual charge by
            // adding only the difference (adding the whole actual on top of
            // the estimate would count the job twice).
            if let (Some(run), Some(actual)) = (&row.run_id, status.cost) {
                let _ = ctx.store.add_run_cost(run, actual - row.estimated_usd);
            }
        }
    } else if matches!(status.status.as_str(), "failed" | "cancelled" | "expired") {
        if let Some(row) = ctx.store.get_spend_by_job(&a.job_id)? {
            ctx.store.update_spend(&row.id, &status.status, status.cost, None)?;
        }
    }
    Ok(Outcome::with_data(
        format!("job {} is {}", a.job_id, status.status),
        json!({
            "job_id": a.job_id,
            "status": status.status,
            "file": output,
            "cost_usd": status.cost,
            "error": status.error,
        }),
    ))
}

// ---- speech -------------------------------------------------------------

fn plan_speech(ctx: &Ctx, a: &SpeechArgs) -> Result<Plan> {
    let model = a.model.clone().unwrap_or_else(|| ctx.settings.speech_model.clone());
    let est = models::estimate_speech_usd(&a.text);
    Ok(Plan::new(format!("Synthesise {} characters with {model}", a.text.chars().count()))
        .step("Call OpenRouter Text-to-Speech")
        .step("Save the audio to the outputs folder")
        .estimated(est))
}

fn apply_speech(ctx: &Ctx, a: &SpeechArgs) -> Result<Outcome> {
    // A DB persona's voice block is {model, voice, instructions}: fill any
    // argument the caller left unset from it (previously model/instructions
    // were dead configuration). A persona voice that is a pack-local label
    // rather than a provider voice falls back to the settings voice.
    let persona = a.persona.as_ref().and_then(|id| ctx.store.get_persona(id).ok().flatten());
    let persona_voice = |key: &str| persona.as_ref().and_then(|p| p.pointer(&format!("/voice/{key}")).and_then(Value::as_str).map(str::to_string));
    let model = a
        .model
        .clone()
        .or_else(|| persona_voice("model").filter(|m| !m.trim().is_empty()))
        .unwrap_or_else(|| ctx.settings.speech_model.clone());
    let instructions = a.instructions.clone().or_else(|| persona_voice("instructions").filter(|i| !i.trim().is_empty()));
    let voice = a
        .voice
        .clone()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| persona_voice("voice").filter(|v| models::is_provider_voice(v)))
        .unwrap_or_else(|| ctx.settings.speech_voice.clone());
    let format = a.format.clone().unwrap_or_else(|| "mp3".into());
    let (bytes, ct) = Client::new(ctx).speak(&model, &a.text, Some(&voice), instructions.as_deref(), &format)?;
    let ext = if format == "mp3" { "mp3" } else { format.as_str() };
    let path = ctx.paths.outputs().join(format!("speech_{}.{}", uuid::Uuid::new_v4().simple(), ext));
    std::fs::write(&path, &bytes)?;
    let path = path.to_string_lossy().to_string();
    let _ = ctx.store.insert_asset(&json!({
        "id": format!("aud_{}", uuid::Uuid::new_v4().simple()),
        "persona_id": a.persona,
        "run_id": a.run,
        "kind": "audio",
        "path": path,
        "model": model,
        "prompt": a.text,
        "meta": json!({"voice": voice, "media_type": ct}),
        "created_at": troupe_core::now(),
    }));
    record_spend(ctx, a.run.as_deref(), "media.speech", &model, "speech", models::estimate_speech_usd(&a.text), None, None, &Some(path.clone()));
    Ok(Outcome::with_data(
        format!("{model} produced {} bytes of {format}", bytes.len()),
        json!({"file": path, "model": model, "voice": voice, "media_type": ct}),
    ))
}

// ---- models -------------------------------------------------------------

fn plan_models(_: &Ctx, _: &ModelsArgs) -> Result<Plan> {
    Ok(Plan::new("List video models advertised by OpenRouter"))
}

fn apply_models(ctx: &Ctx, a: &ModelsArgs) -> Result<Outcome> {
    let prefix = a.prefix.clone().unwrap_or_default();
    let mut live: Vec<Value> = Vec::new();
    let mut live_error: Option<String> = None;
    match Client::new(ctx).video_models() {
        Ok(v) => {
            for m in v {
                if prefix.is_empty() || m.get("id").and_then(Value::as_str).unwrap_or("").starts_with(&prefix) {
                    live.push(m);
                }
            }
        }
        Err(e) => live_error = Some(e.to_string()),
    }
    let known: Vec<Value> = models::video_models_json()
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| prefix.is_empty() || m.get("id").and_then(Value::as_str).unwrap_or("").starts_with(&prefix))
        .collect();
    let mut data = json!({"known": known, "openrouter": live});
    if let Some(e) = &live_error {
        // A failed catalogue fetch is reported, not silently turned into
        // "0 models online" success.
        data["openrouter_error"] = json!(e);
    }
    Ok(Outcome::with_data(format!("{} known, {} online{}", data["known"].as_array().map(|a| a.len()).unwrap_or(0), data["openrouter"].as_array().map(|a| a.len()).unwrap_or(0), if live_error.is_some() { " (online catalogue failed; see openrouter_error)" } else { "" }), data))
}

// ---- helpers ------------------------------------------------------------

pub(crate) fn save_media(ctx: &Ctx, url: &str, ext: &str, index: usize) -> Result<String> {
    let path = ctx.paths.outputs().join(format!("img_{}_{}.{}", uuid::Uuid::new_v4().simple(), index, ext));
    if let Some(rest) = url.strip_prefix("data:") {
        // data:<mime>;base64,<bytes>
        use base64::Engine as _;
        let b64 = rest.split_once(',').map(|(_, b)| b).unwrap_or("");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| TroupeError::provider(format!("bad data URL: {e}")))?;
        std::fs::write(&path, bytes)?;
    } else {
        // Signed URL: no bearer token; an expiration or fetch failure is an error.
        let bytes = ctx.http.download(url, None).map_err(TroupeError::provider)?;
        std::fs::write(&path, bytes)?;
    }
    Ok(path.to_string_lossy().to_string())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record_spend(
    ctx: &Ctx,
    run: Option<&str>,
    capability: &str,
    model: &str,
    kind: &str,
    estimated: f64,
    actual: Option<f64>,
    job_id: Option<&str>,
    output: &Option<String>,
) {
    let _ = ctx.store.insert_spend(&troupe_core::SpendRow {
        id: format!("sp_{}", uuid::Uuid::new_v4().simple()),
        run_id: run.map(str::to_string),
        capability: capability.into(),
        model: model.into(),
        provider: "openrouter".into(),
        kind: kind.into(),
        estimated_usd: estimated,
        actual_usd: actual,
        job_id: job_id.map(str::to_string),
        status: "completed".into(),
        output: output.clone(),
        created_at: troupe_core::now(),
    });
    if let Some(run_id) = run {
        let _ = ctx.store.add_run_cost(run_id, actual.unwrap_or(estimated));
    }
}

/// A tiny helper the CLI uses to run a capability through the registry with
/// the given actor. Kept here so the media crate's tests can drive it too.
pub fn invoke(ctx: &Ctx, id: &str, args: Value) -> Result<troupe_core::InvokeResult> {
    let mut reg = Registry::new();
    register(&mut reg)?;
    let req = InvokeRequest::new(id).args(args);
    reg.dispatch(ctx, &req, Approval::NotRequired)
}

/// Which surface a ctx is on, for tests and the CLI.
pub fn human_cli_ctx(store: std::sync::Arc<troupe_core::Store>, paths: std::sync::Arc<troupe_core::Paths>, settings: std::sync::Arc<troupe_core::Settings>) -> Ctx {
    Ctx::new(store, paths, settings, troupe_core::Actor::human(Surface::Cli), Surface::Cli)
}

#[cfg(test)]
mod reference_tests {
    use super::*;
    use std::sync::Arc;

    fn ctx_in(dir: &std::path::Path) -> Ctx {
        Ctx::new(
            Arc::new(troupe_core::Store::open_in_memory().unwrap()),
            Arc::new(troupe_core::Paths::rooted(dir)),
            Arc::new(troupe_core::Settings::default()),
            troupe_core::Actor::human(troupe_core::Surface::Cli),
            troupe_core::Surface::Cli,
        )
    }

    #[test]
    fn a_local_reference_becomes_a_data_url_and_an_oversized_file_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx_in(dir.path());
        std::fs::create_dir_all(c.paths.outputs()).unwrap();
        let small = c.paths.outputs().join("small.png");
        std::fs::write(&small, b"\x89PNG small").unwrap();
        let url = resolve_reference(&c, "/api/media/small.png");
        assert!(url.starts_with("data:image/png;base64,"), "{url}");
        // A file above the inline cap is returned as the original reference.
        let big = c.paths.outputs().join("big.png");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_INLINE_REFERENCE_BYTES + 1).unwrap();
        assert_eq!(resolve_reference(&c, &big.display().to_string()), big.display().to_string());
        // Only files under the troupe home are read; outside paths pass through.
        let outside = std::env::temp_dir().join("troupe_outside_ref.png");
        std::fs::write(&outside, b"x").unwrap();
        assert_eq!(resolve_reference(&c, &outside.display().to_string()), outside.display().to_string());
        let _ = std::fs::remove_file(outside);
    }
}
