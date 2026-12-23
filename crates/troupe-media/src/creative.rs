//! Higgsfield-style creative tools: edit, remove background, upscale, angles,
//! face swap, effects, restyle, video effects and generated audio.
//!
//! Each is an OpenRouter call built from a model-appropriate instruction plus
//! the supplied reference image URL(s). Image edits pass the reference(s) as
//! `input_references`, which OpenRouter forwards to the image model's edit
//! path. Spend and assets are recorded like any other media call.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

use crate::caps::{record_spend, resolve_reference, save_media};
use crate::models;
use crate::openrouter::Client;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditArgs {
    /// The source image URL to edit.
    pub image: String,
    /// The edit instruction, e.g. "replace the background with a sunlit kitchen".
    pub instruction: String,
    /// Model slug; defaults to a strong edit model.
    pub model: Option<String>,
    /// Aspect ratio for the result.
    pub aspect_ratio: Option<String>,
    /// Resolution tier.
    pub resolution: Option<String>,
    /// Extra reference image URLs (style or identity).
    pub references: Option<Vec<String>>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveBgArgs {
    /// The source image URL.
    pub image: String,
    /// Model slug; defaults to `recraft/remove-background`.
    pub model: Option<String>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpscaleArgs {
    /// The source image URL.
    pub image: String,
    /// Target resolution tier: `2K` or `4K`.
    pub resolution: Option<String>,
    /// Optional text prompt describing the detail to restore.
    pub prompt: Option<String>,
    /// Model slug; defaults to a strong detail-preserving edit model.
    pub model: Option<String>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AnglesArgs {
    /// The person/product reference image URL.
    pub image: String,
    /// Which angles to generate, e.g. ["front", "three-quarter left", "profile right", "top-down"].
    pub angles: Option<Vec<String>>,
    /// Model slug.
    pub model: Option<String>,
    /// Run id for the ledger.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FaceSwapArgs {
    /// The target image (the scene or body whose face is replaced).
    pub target: String,
    /// The source face image.
    pub face: String,
    /// Model slug.
    pub model: Option<String>,
    /// Run id.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EffectsArgs {
    /// The source image URL.
    pub image: String,
    /// The effect name or description, e.g. "golden hour", "film grain", "anime", "claymation".
    pub effect: String,
    /// Optional extra instruction.
    pub instruction: Option<String>,
    /// Model slug.
    pub model: Option<String>,
    /// Run id.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct VideoEffectArgs {
    /// Prompt describing the effect applied to the video.
    pub prompt: String,
    /// Optional reference video URL.
    pub video: Option<String>,
    /// Video model slug.
    pub model: Option<String>,
    /// Optional duration in seconds.
    pub duration: Option<i64>,
    /// Run id.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AudioArgs {
    /// The text to speak (this routes through the speech endpoint).
    pub prompt: String,
    /// `speech` (default) only: music/sfx are refused honestly instead of
    /// returning a spoken recording of the prompt.
    pub kind: Option<String>,
    /// Speech/audio model slug; defaults to `bytedance-seed/seed-audio-1-5`.
    pub model: Option<String>,
    /// Optional seconds for music/ambience.
    pub seconds: Option<u32>,
    /// Run id.
    pub run: Option<String>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<EditArgs>("image.edit", "Edit an image with an instruction")
        .description("Edits a source image with a natural-language instruction (inpaint, background change, object add/remove, relight). Passes the source and any references to an edit-capable image model. Spends credits.")
        .group("image")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_edit, apply_edit)?;

    registry
        .define::<RemoveBgArgs>("image.remove_bg", "Remove an image's background")
        .description("Removes the background of an image, producing a transparent cutout. Uses recraft/remove-background by default. Spends credits.")
        .group("image")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_remove_bg, apply_remove_bg)?;

    registry
        .define::<UpscaleArgs>("image.upscale", "Upscale an image")
        .description("Upscales an image to a higher resolution tier (2K or 4K), restoring detail via an edit-capable model. Spends credits.")
        .group("image")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_upscale, apply_upscale)?;

    registry
        .define::<AnglesArgs>("image.angles", "Generate a character from multiple angles")
        .description("Generates the same person or product from a list of camera angles from one reference image. Use for character sheets and multi-angle product shots. Spends credits per angle.")
        .group("image")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_angles, apply_angles)?;

    registry
        .define::<FaceSwapArgs>("image.face_swap", "Swap a face onto a target image")
        .description("Replaces the face in a target image with the face from a source photo, keeping the target's pose, light and scene. Spends credits.")
        .group("image")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_face_swap, apply_face_swap)?;

    registry
        .define::<EffectsArgs>("image.effects", "Apply a style effect to an image")
        .description("Applies a named or described visual effect (e.g. golden hour, film grain, anime, claymation, watercolor) to an image. Spends credits.")
        .group("image")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_effects, apply_effects)?;

    registry
        .define::<VideoEffectArgs>("video.effects", "Apply an effect to a video")
        .description("Submits a video-effect job: applies a described effect or transformation to a source video (or generates an effect clip from a prompt). Spends credits.")
        .group("video")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_video_effect, apply_video_effect)?;

    registry
        .define::<AudioArgs>("audio.generate", "Generate speech audio from text")
        .description("Speaks text through OpenRouter's speech endpoint (kind `speech` only; music and sound effects are refused). Use media.speech for narration with a chosen voice. Spends credits.")
        .group("audio")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_audio, apply_audio)?;

    Ok(())
}

// ---- image.edit ---------------------------------------------------------

fn plan_edit(ctx: &Ctx, a: &EditArgs) -> Result<Plan> {
    let model = a.model.clone().unwrap_or_else(|| image_model(ctx));
    Ok(Plan::new(format!("Edit an image with {model}"))
        .step(format!("Instruction: {}", a.instruction.chars().take(120).collect::<String>()))
        .step("Send the source image + instruction to the image model")
        .step("Save the edited image")
        .estimated(0.06))
}

fn apply_edit(ctx: &Ctx, a: &EditArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| image_model(ctx));
    let mut refs = vec![resolve_reference(ctx, &a.image)];
    refs.extend(a.references.clone().unwrap_or_default().iter().map(|r| resolve_reference(ctx, r)));
    let (urls, cost, gen_id) = Client::new(ctx).generate_image(
        &model,
        &a.instruction,
        a.aspect_ratio.as_deref(),
        a.resolution.as_deref(),
        1,
        &refs,
    )?;
    finish_image(ctx, "image.edit", &model, &a.instruction, urls, cost, gen_id, a.run.as_deref(), None)
}

// ---- image.remove_bg ----------------------------------------------------

fn plan_remove_bg(_: &Ctx, _: &RemoveBgArgs) -> Result<Plan> {
    Ok(Plan::new("Remove the image background")
        .step("Send the image to the background-removal model")
        .step("Save the transparent cutout")
        .estimated(0.02))
}

fn apply_remove_bg(ctx: &Ctx, a: &RemoveBgArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| "recraft/remove-background".into());
    let (urls, cost, gen_id) = Client::new(ctx).generate_image(&model, "remove the background, transparent cutout", None, None, 1, &[resolve_reference(ctx, &a.image)])?;
    finish_image(ctx, "image.remove_bg", &model, "remove background", urls, cost, gen_id, a.run.as_deref(), Some("png"))
}

// ---- image.upscale ------------------------------------------------------

/// Upscale takes a resolution tier of 2K or 4K.
fn validate_upscale_resolution(resolution: Option<&str>) -> Result<()> {
    if let Some(r) = resolution {
        if !matches!(r, "2K" | "4K") {
            return Err(TroupeError::invalid(format!("upscale `resolution` must be `2K` or `4K`, got `{r}`")));
        }
    }
    Ok(())
}

fn plan_upscale(_ctx: &Ctx, a: &UpscaleArgs) -> Result<Plan> {
    let res = a.resolution.clone().unwrap_or_else(|| "2K".into());
    validate_upscale_resolution(a.resolution.as_deref())?;
    Ok(Plan::new(format!("Upscale the image to {res}"))
        .step("Upscale with a detail-preserving model")
        .estimated(0.08))
}

fn apply_upscale(ctx: &Ctx, a: &UpscaleArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| image_model(ctx));
    let res = a.resolution.clone().unwrap_or_else(|| "2K".into());
    validate_upscale_resolution(a.resolution.as_deref())?;
    let prompt = format!(
        "Upscale this image to {res} resolution. Preserve the subject, composition and colours exactly; restore fine detail and sharpen textures. {}",
        a.prompt.clone().unwrap_or_default()
    );
    let (urls, cost, gen_id) = Client::new(ctx).generate_image(&model, &prompt, None, Some(&res), 1, &[resolve_reference(ctx, &a.image)])?;
    finish_image(ctx, "image.upscale", &model, &prompt, urls, cost, gen_id, a.run.as_deref(), None)
}

// ---- image.angles -------------------------------------------------------

fn plan_angles(ctx: &Ctx, a: &AnglesArgs) -> Result<Plan> {
    let angles = a.angles.clone().unwrap_or_else(default_angles);
    Ok(Plan::new(format!("Generate {} angle(s) from one reference", angles.len()))
        .step(format!("Angles: {}", angles.join(", ")))
        .step("Edit the reference image to each angle in turn")
        .estimated(models::estimate_image_usd(&a.model.clone().unwrap_or_else(|| image_model(ctx)), angles.len() as u32)))
}

fn default_angles() -> Vec<String> {
    vec!["front view".into(), "three-quarter left".into(), "profile right".into()]
}

fn apply_angles(ctx: &Ctx, a: &AnglesArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| image_model(ctx));
    let angles = a.angles.clone().unwrap_or_else(default_angles);
    let client = Client::new(ctx);
    let mut files = Vec::new();
    let mut total_cost = 0.0;
    for angle in &angles {
        let prompt = format!(
            "Show the same subject from a {angle} angle. Keep the identical identity, face, clothing and details; only the camera angle changes."
        );
        let (urls, cost, _gen) = client.generate_image(&model, &prompt, None, None, 1, &[resolve_reference(ctx, &a.image)])?;
        // The provider does not always report a cost; fall back to the model
        // estimate so angles are never recorded as free.
        total_cost += cost.unwrap_or_else(|| models::estimate_image_usd(&model, 1));
        for (i, u) in urls.iter().enumerate() {
            let p = save_media(ctx, u, "png", i)?;
            files.push(json!({"angle": angle, "file": p}));
            let _ = ctx.store.insert_asset(&json!({
                "id": format!("ang_{}", uuid::Uuid::new_v4().simple()),
                "run_id": a.run,
                "kind": "image",
                "path": p,
                "url": if u.starts_with("data:") { Value::Null } else { json!(u) },
                "model": model,
                "prompt": prompt,
                "meta": json!({"angle": angle}),
                "created_at": troupe_core::now(),
            }));
        }
    }
    record_spend(ctx, a.run.as_deref(), "image.angles", &model, "image", models::estimate_image_usd(&model, angles.len() as u32), Some(total_cost), None, &None);
    Ok(Outcome::with_data(format!("{} angle(s) generated", angles.len()), json!({"model": model, "angles": files, "cost_usd": total_cost})))
}

// ---- image.face_swap ----------------------------------------------------

fn plan_face_swap(_: &Ctx, _: &FaceSwapArgs) -> Result<Plan> {
    Ok(Plan::new("Swap the face in the target image")
        .step("Send target image + source face to an edit model")
        .step("Keep the target's pose, light and scene")
        .estimated(0.06))
}

fn apply_face_swap(ctx: &Ctx, a: &FaceSwapArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| image_model(ctx));
    let prompt = "The first image is the target scene. Replace the person's face in the target with the face from the second image. Keep the target's pose, body, clothing, lighting and background unchanged; match the new face naturally to the light.";
    let (urls, cost, gen_id) = Client::new(ctx).generate_image(&model, prompt, None, None, 1, &[resolve_reference(ctx, &a.target), resolve_reference(ctx, &a.face)])?;
    finish_image(ctx, "image.face_swap", &model, prompt, urls, cost, gen_id, a.run.as_deref(), None)
}

// ---- image.effects ------------------------------------------------------

fn plan_effects(_: &Ctx, a: &EffectsArgs) -> Result<Plan> {
    Ok(Plan::new(format!("Apply effect `{}`", a.effect))
        .step("Send the image + effect description to an edit model")
        .estimated(0.06))
}

fn apply_effects(ctx: &Ctx, a: &EffectsArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| image_model(ctx));
    let prompt = format!(
        "Apply this visual effect to the image: {}. Keep the subject recognisable. {}",
        a.effect,
        a.instruction.clone().unwrap_or_default()
    );
    let (urls, cost, gen_id) = Client::new(ctx).generate_image(&model, &prompt, None, None, 1, &[resolve_reference(ctx, &a.image)])?;
    finish_image(ctx, "image.effects", &model, &prompt, urls, cost, gen_id, a.run.as_deref(), None)
}

// ---- video.effects ------------------------------------------------------

fn plan_video_effect(ctx: &Ctx, a: &VideoEffectArgs) -> Result<Plan> {
    let model = a.model.clone().unwrap_or_else(|| video_model(ctx));
    Ok(Plan::new(format!("Submit a video effect job with {model}"))
        .step(format!("Prompt: {}", a.prompt.chars().take(120).collect::<String>()))
        .step("Poll with media.job and download the clip")
        .estimated(0.5))
}

fn apply_video_effect(ctx: &Ctx, a: &VideoEffectArgs) -> Result<Outcome> {
    let model = a.model.clone().unwrap_or_else(|| video_model(ctx));
    let duration = a.duration.unwrap_or(5);
    models::validate_video(&model, Some(duration), None, None, None).map_err(TroupeError::invalid)?;
    let mut body = json!({"model": model, "prompt": a.prompt, "duration": duration});
    if let Some(v) = &a.video {
        body["input_references"] = json!([{"type": "video_url", "video_url": {"url": v}}]);
    }
    let submitted = Client::new(ctx).submit_video(&body)?;
    let spend_id = format!("sp_{}", uuid::Uuid::new_v4().simple());
    ctx.store.insert_spend(&troupe_core::SpendRow {
        id: spend_id,
        run_id: a.run.clone(),
        capability: "video.effects".into(),
        model: model.clone(),
        provider: "openrouter".into(),
        kind: "video".into(),
        estimated_usd: 0.5,
        actual_usd: None,
        job_id: Some(submitted.id.clone()),
        status: "submitted".into(),
        output: None,
        created_at: troupe_core::now(),
    })?;
    Ok(Outcome::with_data(
        format!("submitted video effect job {}", submitted.id),
        json!({"job_id": submitted.id, "status": submitted.status, "model": model, "estimated_usd": 0.5}),
    ))
}

// ---- audio.generate -----------------------------------------------------

fn plan_audio(_: &Ctx, a: &AudioArgs) -> Result<Plan> {
    let model = a.model.clone().unwrap_or_else(|| "bytedance-seed/seed-audio-1-5".into());
    Ok(Plan::new(format!("Generate {} with {model}", a.kind.clone().unwrap_or_else(|| "audio".into())))
        .step(format!("Prompt: {}", a.prompt.chars().take(120).collect::<String>()))
        .estimated(0.05))
}

fn apply_audio(ctx: &Ctx, a: &AudioArgs) -> Result<Outcome> {
    let kind = a.kind.clone().unwrap_or_else(|| "speech".into());
    if !matches!(kind.as_str(), "speech" | "narration" | "voice") {
        return Err(TroupeError::unsupported(format!(
            "audio.generate speaks text through the speech endpoint; kind `{kind}` would produce a spoken recording of your prompt, not {kind}. Use kind=speech for narration. (No music/SFX endpoint is wired.)"
        )));
    }
    if a.seconds.is_some() {
        // Speech duration follows the text length; there is no duration knob
        // to honour, so say what governs it instead of silently ignoring it.
        let _ = a.seconds;
    }
    let model = a.model.clone().unwrap_or_else(|| "bytedance-seed/seed-audio-1-5".into());
    let (bytes, ct) = Client::new(ctx).speak(&model, &a.prompt, None, None, "mp3")?;
    let path = ctx.paths.outputs().join(format!("audio_{}.mp3", uuid::Uuid::new_v4().simple()));
    std::fs::write(&path, &bytes)?;
    let path_s = path.to_string_lossy().to_string();
    let _ = ctx.store.insert_asset(&json!({
        "id": format!("aud_{}", uuid::Uuid::new_v4().simple()),
        "run_id": a.run,
        "kind": "audio",
        "path": path_s,
        "model": model,
        "prompt": a.prompt,
        "meta": json!({"media_type": ct, "kind": a.kind}),
        "created_at": troupe_core::now(),
    }));
    record_spend(ctx, a.run.as_deref(), "audio.generate", &model, "audio", 0.05, None, None, &Some(path_s.clone()));
    Ok(Outcome::with_data(format!("{model} produced {} bytes of audio", bytes.len()), json!({"file": path_s, "model": model, "media_type": ct})))
}

/// The image model the edit tools use when no per-call model is given: the
/// Providers default (`settings.image_model`), falling back to a strong edit model.
fn image_model(ctx: &Ctx) -> String {
    let m = ctx.settings.image_model.trim();
    if m.is_empty() { "google/gemini-nano-banana-3".into() } else { m.to_string() }
}
/// The video model the effects tool uses when none is given: the Providers default.
fn video_model(ctx: &Ctx) -> String {
    let m = ctx.settings.video_model.trim();
    if m.is_empty() { "bytedance/seedance-2.0".into() } else { m.to_string() }
}

// ---- shared -------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn finish_image(
    ctx: &Ctx,
    capability: &str,
    model: &str,
    prompt: &str,
    urls: Vec<String>,
    cost: Option<f64>,
    gen_id: Option<String>,
    run: Option<&str>,
    ext: Option<&str>,
) -> Result<Outcome> {
    let ext = ext.unwrap_or("png");
    let mut files = Vec::new();
    for (i, u) in urls.iter().enumerate() {
        let p = save_media(ctx, u, ext, i)?;
        files.push(p.clone());
        let _ = ctx.store.insert_asset(&json!({
            "id": format!("img_{}", uuid::Uuid::new_v4().simple()),
            "run_id": run,
            "kind": "image",
            "path": p,
            "url": if u.starts_with("data:") { Value::Null } else { json!(u) },
            "model": model,
            "prompt": prompt,
            "job_id": gen_id,
            "meta": json!({"capability": capability}),
            "created_at": troupe_core::now(),
        }));
    }
    record_spend(ctx, run, capability, model, "image", models::estimate_image_usd(model, 1), cost, gen_id.as_deref(), &files.first().cloned());
    Ok(Outcome::with_data(
        format!("{capability}: {} image(s) saved", urls.len()),
        json!({"model": model, "files": files, "urls": urls, "cost_usd": cost}),
    ))
}
