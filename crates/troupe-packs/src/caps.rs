//! Capabilities for the character-agnostic mini studio.
//!
//! Group `cast`: character packs and clip scripts (all Read except composition
//! and generation). Group `beats`: planning, generating and costing a clip.
//!
//! `beat.generate` is `Remote` (it can spend through the provider router and
//! assemble the clip). `script.compose` is `Remote` too: it asks the text model
//! for a validated beat script.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Actor, Approval, Ctx, Effect, InvokeRequest, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError};

use crate::identity::build_identity;
use crate::models;
use crate::pack;
use crate::render;

// ---- cast -----------------------------------------------------------------

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Empty {}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CastIdArgs {
    /// Character pack id (the folder name under `characters/`).
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CastResolveArgs {
    /// Character pack id.
    pub character: String,
    /// Look id from the pack's `looks` (e.g. `look1_knit`).
    pub look: String,
    /// Optional expression name from `references.expressions` (e.g. `skeptical`).
    pub expression: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CastValidateArgs {
    /// A specific pack id; omit to validate every pack found.
    pub id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScriptIdArgs {
    /// Script id under `content/<character>/<id>.json`, or a path to a JSON file.
    pub id: String,
    /// Optional character id to narrow the lookup.
    pub character: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScriptListArgs {
    /// Filter to one character id.
    pub character: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScriptValidateArgs {
    /// A script id under `content/` or a path to a script JSON file.
    pub script: Option<String>,
    /// An inline script object (takes precedence over `script`).
    pub value: Option<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PromoGetArgs {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BeatPlanArgs {
    /// A script id under `content/<character>/<id>.json`, a path, or an inline script.
    pub script: Value,
    /// Character id override.
    pub character: Option<String>,
    /// Look id override.
    pub look: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BeatGenerateArgs {
    /// A script id under `content/<character>/<id>.json`, a path, or an inline script object.
    pub script: Value,
    /// Character id override.
    pub character: Option<String>,
    /// Look id override.
    pub look: Option<String>,
    /// `preview` (no provider calls; local stills stand in) or `live` (provider
    /// router: video anchors, generated stills, speech). Defaults to `live`
    /// when a provider key is set, else `preview`.
    pub mode: Option<String>,
    /// Output directory for the clip; defaults to `<outputs>/clips/<character>/<script-id>/`.
    pub output: Option<String>,
    /// `WxH` resolution override (defaults to the pack's `generation_defaults.resolution`).
    pub resolution: Option<String>,
    /// Wait for submitted video jobs to finish (`poll`, default true).
    pub poll: Option<bool>,
    /// Maximum seconds to wait for a video job.
    pub wait_seconds: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BeatClipsArgs {
    /// Filter to one character id.
    pub character: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BeatCostArgs {
    /// Clip (script) id; omit for the whole ledger.
    pub clip: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScriptComposeArgs {
    /// Raw idea, outline, transcript or brief to turn into a beat script.
    pub brief: String,
    /// Character id whose pack shapes the script.
    pub character: String,
    /// Look id from the pack.
    pub look: Option<String>,
    /// Hook format id (e.g. `defence`, `pov`, `ranking`).
    pub hook_format: Option<String>,
    /// Target clip duration in seconds.
    pub target_duration: Option<f64>,
    /// Promo feature id (from `config/promo_features.json`); omit for a clean clip.
    pub promo_feature: Option<String>,
    /// Script id to assign; defaults to a generated id.
    pub id: Option<String>,
    /// Text model override.
    pub model: Option<String>,
    /// When true, only return the composed script without saving it to `content/`.
    pub dry_preview: Option<bool>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<Empty>("cast.list", "List character packs")
        .description("Lists every character pack found under `characters/` with its looks, reference count and validation state. A pack is a folder + character.json + refs: no code changes to add a creator.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_simple("List character packs"), apply_cast_list)?;

    registry
        .define::<Empty>("cast.sync", "Sync character packs into Characters")
        .description("Upserts every character pack under `characters/` as a Character (persona row tagged source=pack) so one Characters list shows packs and hand-made Elements together. A hand-made Element is never overwritten. Free.")
        .group("cast")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .idempotent()
        .handlers(plan_simple("Sync character packs"), |ctx, _| {
            let n = crate::character_personas(ctx)?;
            Ok(Outcome::with_data(format!("{n} character pack(s) synced"), json!({"synced": n})))
        })?;

    registry
        .define::<CastIdArgs>("cast.get", "Read a character pack")
        .description("Returns one character pack (character.json plus the reference files present in its refs folder).")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_named("Read character pack"), apply_cast_get)?;

    registry
        .define::<CastResolveArgs>("cast.resolve", "Resolve a character + look into prompts and references")
        .description("Builds the identity prompt (face + accessories + look + scene + camera + texture), the negative prompt and the ordered references [hero_scene, face_lock, look image, optional expression ref] for a character and look. Read-only.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_ok::<CastResolveArgs>("Resolve identity prompt and references"), apply_cast_resolve)?;

    registry
        .define::<CastValidateArgs>("cast.validate", "Validate character packs")
        .description("Checks character.json structure (identity blocks, negative prompt, hero_scene and face_lock distinct, looks, scene, aspect ratio) and whether the reference files it names exist.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_ok::<CastValidateArgs>("Validate character packs"), apply_cast_validate)?;

    registry
        .define::<ScriptListArgs>("script.list", "List clip scripts")
        .description("Lists every beat script under `content/` (optionally for one character) with its validity and beat count.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_ok::<ScriptListArgs>("List clip scripts"), apply_script_list)?;

    registry
        .define::<ScriptIdArgs>("script.get", "Read a clip script")
        .description("Returns one beat script by id (from content/<character>/) or path, with its validation state.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_ok::<ScriptIdArgs>("Read a clip script"), apply_script_get)?;

    registry
        .define::<ScriptValidateArgs>("script.validate", "Validate a clip script")
        .description("Validates a beat script: beat types, contiguous timeline, start at 0, required lines, promo window, and that the look and promo feature exist.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_ok::<ScriptValidateArgs>("Validate a clip script"), apply_script_validate)?;

    registry
        .define::<Empty>("promo.list", "List promo features")
        .description("Lists the promo features in `config/promo_features.json` (KindleBox spoiler lock, vote, pace, ...). Scripts pick one by id; the product is not hardcoded.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_simple("List promo features"), apply_promo_list)?;

    registry
        .define::<PromoGetArgs>("promo.get", "Read a promo feature")
        .description("Returns one promo feature: its ui_asset, vo_template and on_screen text.")
        .group("cast")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_named("Read a promo feature"), apply_promo_get)?;

    registry
        .define::<BeatPlanArgs>("beat.plan", "Route a clip script into a per-beat plan")
        .description("Routes each beat to a provider/model (talking_anchor -> video, still_push_in -> image or local still, product_broll -> local asset, per-beat TTS) and estimates the cost. Validates the script and the character pack. Changes nothing.")
        .group("beats")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .handlers(plan_beat_plan, apply_beat_plan)?;

    registry
        .define::<BeatGenerateArgs>("beat.generate", "Generate and assemble a clip from a beat script")
        .description("Runs the character-agnostic pipeline for one script: per-beat anchor video / push-in still / local product or b-roll asset, per-beat TTS in the character's voice, ffmpeg assembly with on-screen text and loudness normalisation, captions.srt, QA report and a per-clip cost ledger. Remote: it can spend; needs a human approval. `mode=preview` makes no provider calls and uses the pack's own stills so the timeline, overlays, captions and QA can be checked for free first.")
        .group("beats")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_generate, apply_generate)?;

    registry
        .define::<BeatClipsArgs>("beat.clips", "List rendered beat clips")
        .description("Lists the clips rendered by beat.generate under <outputs>/clips/<character>/<clip>/: final.mp4, captions.srt, qa.json and the cost summary, with QA ok and cost when present.")
        .group("beats")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_ok::<BeatClipsArgs>("List rendered beat clips"), apply_beat_clips)?;

    registry
        .define::<BeatCostArgs>("beat.cost", "Read the per-clip cost ledger")
        .description("Returns cost rows from data/cost_log.csv: clip, character, stage, provider, model, units, usd, retries, timestamp. Filter by clip id.")
        .group("beats")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_beat_cost, apply_beat_cost)?;

    registry
        .define::<ScriptComposeArgs>("script.compose", "Compose a beat script from a brief with an LLM")
        .description("Turns a raw idea, outline or transcript into a validated beat script for a character pack and hook format (beats with timings, on-screen text, one promo feature inside its window) using the text model. Saves it under content/<character>/ unless dry_preview. Remote: spends.")
        .group("cast")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_compose, apply_compose)?;

    Ok(())
}

fn plan_simple(summary: &'static str) -> impl Fn(&Ctx, &Empty) -> Result<Plan> {
    move |_, _| Ok(Plan::new(summary))
}

fn plan_ok<T>(verb: &'static str) -> impl Fn(&Ctx, &T) -> Result<Plan> {
    move |_, _| Ok(Plan::new(verb))
}

fn plan_named<T>(verb: &'static str) -> impl Fn(&Ctx, &T) -> Result<Plan> {
    move |_, _| Ok(Plan::new(verb))
}

// ---- apply: cast ----------------------------------------------------------

fn apply_cast_list(ctx: &Ctx, _: &Empty) -> Result<Outcome> {
    let list = pack::list_characters(ctx)?;
    Ok(Outcome::with_data(format!("{} character pack(s)", list.len()), json!({"characters": list})))
}

fn apply_cast_get(ctx: &Ctx, a: &CastIdArgs) -> Result<Outcome> {
    let v = pack::load_character_full(ctx, &a.id)?;
    Ok(Outcome::with_data(format!("character {}", a.id), v))
}

fn apply_cast_resolve(ctx: &Ctx, a: &CastResolveArgs) -> Result<Outcome> {
    let c = pack::load_character(ctx, &a.character)?;
    let data = build_identity(&c, &a.look, a.expression.as_deref()).map_err(TroupeError::invalid)?;
    Ok(Outcome::with_data(format!("resolved {} / {}", a.character, a.look), data))
}

fn apply_cast_validate(ctx: &Ctx, a: &CastValidateArgs) -> Result<Outcome> {
    let root = pack::packs_root(ctx);
    let ids: Vec<String> = match &a.id {
        Some(id) => vec![id.clone()],
        None => {
            let mut ids = Vec::new();
            if let Ok(rd) = std::fs::read_dir(root.join("characters")) {
                for e in rd.flatten() {
                    if e.path().join("character.json").is_file() {
                        ids.push(e.file_name().to_string_lossy().to_string());
                    }
                }
            }
            ids.sort();
            ids
        }
    };
    let mut reports = Vec::new();
    let mut all_ok = true;
    for id in &ids {
        let dir = root.join("characters").join(id);
        let path = dir.join("character.json");
        let value = match models::read_json(&path) {
            Ok(v) => v,
            Err(e) => {
                all_ok = false;
                reports.push(json!({"id": id, "ok": false, "errors": [e.to_string()], "missing_files": []}));
                continue;
            }
        };
        let mut errors = models::validate_character(&value);
        // Every reference file the pack names must exist under its folder.
        let mut named: Vec<String> = Vec::new();
        let refs = &value["references"];
        for key in ["hero_scene", "face_lock"] {
            if let Some(p) = refs.get(key).and_then(Value::as_str) {
                named.push(p.to_string());
            }
        }
        for arr_key in ["angles"] {
            for p in refs.get(arr_key).and_then(Value::as_array).cloned().unwrap_or_default() {
                if let Some(p) = p.as_str() {
                    named.push(p.to_string());
                }
            }
        }
        if let Some(expr) = refs.get("expressions").and_then(Value::as_object) {
            for p in expr.values().filter_map(Value::as_str) {
                named.push(p.to_string());
            }
        }
        if let Some(looks) = value.get("looks").and_then(Value::as_object) {
            for l in looks.values() {
                if let Some(p) = l.get("image").and_then(Value::as_str) {
                    named.push(p.to_string());
                }
            }
        }
        let mut missing = Vec::new();
        for p in &named {
            let pp = std::path::Path::new(p);
            let full = if pp.is_absolute() { pp.to_path_buf() } else { dir.join(p) };
            if !full.is_file() {
                missing.push(p.clone());
            }
        }
        let template = id.starts_with('_');
        let ok = errors.is_empty() && (missing.is_empty() || template);
        if !ok && !template {
            all_ok = false;
        }
        if !missing.is_empty() && !template {
            errors.push(format!("{} referenced file(s) are missing under {}: {}", missing.len(), dir.display(), missing.join(", ")));
        }
        reports.push(json!({"id": id, "ok": ok, "template": template, "errors": errors, "named_files": named.len(), "missing_files": missing}));
    }
    Ok(Outcome::with_data(
        format!("{} pack(s) checked, {}", reports.len(), if all_ok { "all valid" } else { "problems found" }),
        json!({"ok": all_ok, "reports": reports, "packs_root": root.display().to_string()}),
    ))
}

// ---- apply: scripts -------------------------------------------------------

fn apply_script_list(ctx: &Ctx, a: &ScriptListArgs) -> Result<Outcome> {
    let list = pack::list_scripts(ctx, a.character.as_deref())?;
    Ok(Outcome::with_data(format!("{} script(s)", list.len()), json!({"scripts": list})))
}

fn resolve_script_arg(ctx: &Ctx, id: &str, character: Option<&str>) -> Result<Value> {
    let p = std::path::Path::new(id);
    if p.is_file() {
        models::read_json(p)
    } else {
        pack::load_script_value(ctx, character, id)
    }
}

fn apply_script_get(ctx: &Ctx, a: &ScriptIdArgs) -> Result<Outcome> {
    let v = resolve_script_arg(ctx, &a.id, a.character.as_deref())?;
    let errors = models::validate_script(&v);
    let data = json!({"script": v, "valid": errors.is_empty(), "errors": errors});
    Ok(Outcome::with_data(format!("script {}", a.id), data))
}

fn validate_against_pack(ctx: &Ctx, v: &Value) -> Vec<String> {
    let mut errors = models::validate_script(v);
    if let Some(s) = models::parse_script(v).ok() {
        match pack::load_character(ctx, &s.character_id) {
            Err(e) => errors.push(format!("character pack: {e}")),
            Ok(c) => {
                if !c.looks.contains_key(&s.look_id) {
                    errors.push(format!("look `{}` does not exist in character `{}` (looks: {})", s.look_id, s.character_id, c.looks.keys().cloned().collect::<Vec<_>>().join(", ")));
                }
                if let Some(f) = s.promo_feature.as_deref().filter(|f| !f.trim().is_empty()) {
                    if pack::promo_feature(ctx, f).is_err() {
                        errors.push(format!("promo_feature `{f}` is not in config/promo_features.json"));
                    }
                }
            }
        }
    }
    errors
}

fn apply_script_validate(ctx: &Ctx, a: &ScriptValidateArgs) -> Result<Outcome> {
    let v = match (&a.value, &a.script) {
        (Some(v), _) => v.clone(),
        (None, Some(id)) => resolve_script_arg(ctx, id, None)?,
        _ => return Err(TroupeError::invalid("give a script id/path in `script` or an inline object in `value`")),
    };
    let errors = validate_against_pack(ctx, &v);
    let ok = errors.is_empty();
    Ok(Outcome::with_data(
        if ok { "script is valid".to_string() } else { format!("script has {} problem(s)", errors.len()) },
        json!({"ok": ok, "errors": errors, "script": v}),
    ))
}

fn apply_promo_list(ctx: &Ctx, _: &Empty) -> Result<Outcome> {
    let all = pack::promo_features(ctx)?;
    let map = all.get("features").and_then(Value::as_object).cloned().unwrap_or_default();
    let list: Vec<Value> = map.iter().map(|(id, v)| {
        let mut o = v.clone();
        if let Some(obj) = o.as_object_mut() {
            obj.insert("id".into(), json!(id));
        }
        o
    }).collect();
    Ok(Outcome::with_data(format!("{} promo feature(s)", list.len()), json!({"product": all.get("product"), "features": list})))
}

fn apply_promo_get(ctx: &Ctx, a: &PromoGetArgs) -> Result<Outcome> {
    let mut f = pack::promo_feature(ctx, &a.id)?;
    if let Some(obj) = f.as_object_mut() {
        obj.insert("id".into(), json!(a.id));
    }
    Ok(Outcome::with_data(format!("promo feature {}", a.id), f))
}

// ---- apply: beats ---------------------------------------------------------

fn script_value_for(ctx: &Ctx, script: &Value, character: Option<&str>, look: Option<&str>) -> Result<Value> {
    let mut v: Value = match script {
        Value::String(s) => {
            let p = std::path::Path::new(s);
            if p.is_file() {
                models::read_json(p)?
            } else {
                pack::load_script_value(ctx, character, s)?
            }
        }
        v @ Value::Object(_) => v.clone(),
        _ => return Err(TroupeError::invalid("`script` must be a script id, a path, or an inline object")),
    };
    if let Some(ch) = character {
        v["character_id"] = json!(ch);
    }
    if let Some(l) = look {
        v["look_id"] = json!(l);
    }
    Ok(v)
}

fn plan_beat_plan(ctx: &Ctx, a: &BeatPlanArgs) -> Result<Plan> {
    let v = script_value_for(ctx, &a.script, a.character.as_deref(), a.look.as_deref())?;
    render::plan(ctx, &v, None)
}

fn apply_beat_plan(ctx: &Ctx, a: &BeatPlanArgs) -> Result<Outcome> {
    let v = script_value_for(ctx, &a.script, a.character.as_deref(), a.look.as_deref())?;
    let p = render::plan(ctx, &v, None)?;
    let data = p.data.clone();
    let est = p.estimated_usd.unwrap_or(0.0);
    Ok(Outcome::with_data(format!("{} (est ${est:.2})", p.summary), data))
}

fn plan_generate(ctx: &Ctx, a: &BeatGenerateArgs) -> Result<Plan> {
    let v = script_value_for(ctx, &a.script, a.character.as_deref(), a.look.as_deref())?;
    if let Some(m) = &a.mode {
        if m != "live" && m != "preview" {
            return Err(TroupeError::invalid("`mode` must be `live` or `preview`"));
        }
    }
    // The plan must describe the mode that will actually run.
    let mode = a.mode.as_ref().map(|m| render::Mode::parse_for(ctx, &Some(m.clone())));
    render::plan(ctx, &v, mode)
}

fn apply_generate(ctx: &Ctx, a: &BeatGenerateArgs) -> Result<Outcome> {
    let v = script_value_for(ctx, &a.script, a.character.as_deref(), a.look.as_deref())?;
    let mut args = json!({
        "script": v,
        "character": a.character,
        "look": a.look,
        "mode": a.mode,
        "output": a.output,
        "resolution": a.resolution,
        "poll": a.poll,
        "wait_seconds": a.wait_seconds,
    });
    let _ = &mut args;
    let out = render::generate_from_args(ctx, &args)?;
    let degraded = out["degraded"].as_bool().unwrap_or(false);
    let summary = format!(
        "clip {} rendered to {} ({} beats, {} mode, {} QA, ${:.4}){}",
        out["clip_id"].as_str().unwrap_or(""),
        out["output"].as_str().unwrap_or(""),
        out["beats"].as_array().map(|a| a.len()).unwrap_or(0),
        out["mode"].as_str().unwrap_or(""),
        if out["qa"]["ok"].as_bool().unwrap_or(false) { "passed" } else { "found problems in" },
        out["cost"]["total_usd"].as_f64().unwrap_or(0.0),
        if degraded { format!(" - degraded: {} beat(s) fell back, {} placeholder(s); see next_step", out["fallbacks"], out["placeholders"]) } else { String::new() },
    );
    Ok(Outcome::with_data(summary, out))
}

fn apply_beat_clips(ctx: &Ctx, a: &BeatClipsArgs) -> Result<Outcome> {
    let root = ctx.paths.outputs().join("clips");
    let mut out: Vec<Value> = Vec::new();
    let Ok(chars) = std::fs::read_dir(&root) else { return Ok(Outcome::with_data(String::from("no clips yet"), json!({"clips": []}))) };
    let mut ch_dirs: Vec<_> = chars.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    ch_dirs.sort();
    for ch_dir in ch_dirs {
        let ch = ch_dir.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        if let Some(f) = &a.character {
            if f != &ch {
                continue;
            }
        }
        let Ok(clips) = std::fs::read_dir(&ch_dir) else { continue };
        let mut clip_dirs: Vec<_> = clips.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        clip_dirs.sort();
        for c in clip_dirs {
            let id = c.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let final_mp4 = c.join("final.mp4");
            if !final_mp4.is_file() {
                continue;
            }
            let qa = models::read_json(&c.join("qa.json")).unwrap_or(Value::Null);
            let cost = models::read_json(&c.join("cost.json")).unwrap_or(Value::Null);
            let meta = std::fs::metadata(&final_mp4).map(|m| m.modified().ok()).ok().flatten();
            out.push(json!({
                "clip_id": id,
                "character_id": ch,
                "dir": c.display().to_string(),
                "final": format!("clips/{ch}/{id}/final.mp4"),
                "captions": if c.join("captions.srt").is_file() { Some(format!("clips/{ch}/{id}/captions.srt")) } else { None },
                "qa_ok": qa.get("ok").cloned().unwrap_or(Value::Null),
                "checks": qa.get("checks").cloned().unwrap_or(Value::Null),
                "duration": qa.get("duration").cloned().unwrap_or(Value::Null),
                "cost_usd": cost.get("total_usd").cloned().unwrap_or(Value::Null),
                "modified": meta.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()),
            }));
        }
    }
    Ok(Outcome::with_data(format!("{} clip(s)", out.len()), json!({"clips": out})))
}

fn plan_beat_cost(_: &Ctx, _: &BeatCostArgs) -> Result<Plan> {
    Ok(Plan::new("Read the per-clip cost ledger"))
}

fn apply_beat_cost(ctx: &Ctx, a: &BeatCostArgs) -> Result<Outcome> {
    let rows = crate::cost::read_rows(ctx, a.clip.as_deref())?;
    let total: f64 = rows.iter().filter_map(|r| r.get("usd").and_then(Value::as_f64)).sum();
    let total = if total == 0.0 { 0.0 } else { (total * 1e6).round() / 1e6 };
    Ok(Outcome::with_data(format!("{} cost row(s), ${total:.4}", rows.len()), json!({"rows": rows, "total_usd": total})))
}

// ---- compose --------------------------------------------------------------

fn plan_compose(_: &Ctx, a: &ScriptComposeArgs) -> Result<Plan> {
    let target = a.target_duration.unwrap_or(31.0);
    // A short chat completion; order-of-magnitude estimate only (the real cost
    // is recorded by media.text in the spend ledger).
    let est = 0.002;
    Ok(Plan::new(format!("Compose a {target:.0}s beat script for `{}` from a {} char brief with the text model", a.character, a.brief.chars().count()))
        .step("Send the character pack, hook format and promo feature to media.text")
        .step("Parse the returned beats, validate the timeline and the pack references")
        .step("Save under content/<character>/<id>.json unless dry_preview")
        .estimated(est))
}

fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok()
}

fn apply_compose(ctx: &Ctx, a: &ScriptComposeArgs) -> Result<Outcome> {
    let character = pack::load_character(ctx, &a.character)?;
    let look = a.look.clone().or_else(|| character.looks.keys().next().cloned()).ok_or_else(|| TroupeError::invalid("character has no looks"))?;
    if !character.looks.contains_key(&look) {
        return Err(TroupeError::invalid(format!("character `{}` has no look `{look}`", a.character)));
    }
    let target = a.target_duration.unwrap_or(31.0);
    let hook = a.hook_format.clone().unwrap_or_else(|| "defence".into());
    let promo = a.promo_feature.clone().filter(|p| !p.trim().is_empty());
    let mut promo_brief = String::new();
    if let Some(p) = &promo {
        let f = pack::promo_feature(ctx, p)?;
        promo_brief = format!(
            "One promo feature `{p}`: {}. Put it in the LAST beat (a product_broll beat) inside the promo window. Its vo_template is: \"{}\"; on_screen: \"{}\".",
            f.get("title").and_then(Value::as_str).unwrap_or(""),
            f.get("vo_template").and_then(Value::as_str).unwrap_or(""),
            f.get("on_screen").and_then(Value::as_str).unwrap_or(""),
        );
    }
    let schema_hint = r#"Return strict JSON only: {"id":"...","character_id":"...","look_id":"...","hook_format":"...","target_duration":N,"promo_feature":"id or null","promo_window":[start,end] or null,"beats":[{"t_start":0,"t_end":4,"type":"talking_anchor|still_push_in|product_broll|b_roll","expression":"optional expr name","asset":"optional asset name for non-anchor beats","vo":"spoken line","on_screen":"short overlay text"}]}"#;
    let expressions: Vec<String> = character.references.pointer("/expressions").and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let prompt = format!(
        "You write short-form UGC video beat scripts for the creator `{name}` ({niche}).\n\
         Brief: {brief}\n\
         Target duration: {target:.0} seconds. Hook format: {hook}.\n\
         {promo_brief}\n\
         Rules: the first beat starts at 0 and is a talking_anchor of 4-6s whose spoken `vo` says the hook almost verbatim to its `on_screen` text (first 1.5s is the on-screen hook). Beats are contiguous (t_start equals the previous t_end) and end at about {target:.0}. Allowed beat types: talking_anchor (opening and possibly a closing line), still_push_in (a book/cover or still image beat), product_broll (only the promo beat), b_roll. Expression names available: {expressions:?}. Prefer 3-5 beats. Do not mention raw image file names; use ids/names only.\n\
         {schema_hint}",
        name = character.display_name,
        niche = character.niche.clone().unwrap_or_default(),
        brief = a.brief,
        hook = hook,
        expressions = expressions,
        target = target,
    );
    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    let run_id = format!("compose_{}", uuid::Uuid::new_v4().simple());
    let pctx = Ctx { store: ctx.store.clone(), paths: ctx.paths.clone(), settings: ctx.settings.clone(), actor: Actor::agent("packs"), surface: Surface::Agent, run_id: Some(run_id.clone()), dry_run: false, approval_granted: ctx.approval_granted, http: ctx.http.clone() };
    let _ = ctx.store.create_run(&run_id, &format!("script.compose for {}", a.character), "compose");
    let text = {
        let req = InvokeRequest::new("media.text").args(json!({"prompt": prompt, "model": a.model.clone(), "max_tokens": 2500, "run": run_id}));
        let r = inner.dispatch(&pctx, &req, Approval::Granted)?;
        r.outcome.ok_or_else(|| TroupeError::internal("media.text returned no outcome"))?.data.get("text").and_then(Value::as_str).map(str::to_string).unwrap_or_default()
    };
    let parsed = extract_json(&text).ok_or_else(|| TroupeError::provider(format!("the text model did not return a JSON script: {}", text.chars().take(200).collect::<String>())))?;
    let mut script = parsed;
    // Enforce the fields the model cannot know better than the caller.
    script["character_id"] = json!(a.character);
    script["look_id"] = json!(look);
    script["hook_format"] = json!(hook);
    script["target_duration"] = json!(target);
    script["promo_feature"] = match &promo { Some(p) => json!(p), None => Value::Null };
    if promo.is_some() && script.get("promo_window").map(|v| v.is_null()).unwrap_or(true) {
        // Default window: the final beat's span.
        if let Some(beats) = script.get("beats").and_then(Value::as_array) {
            if let Some(last) = beats.last() {
                script["promo_window"] = json!([last.get("t_start").cloned().unwrap_or(json!(0.0)), last.get("t_end").cloned().unwrap_or(json!(target))]);
            }
        }
    }
    if script.get("id").map(|v| !v.is_string()).unwrap_or(true) || script["id"].as_str().map(|s| s.is_empty()).unwrap_or(true) {
        script["id"] = json!(a.id.clone().unwrap_or_else(|| format!("{}_{}", a.character, uuid::Uuid::new_v4().simple().to_string().chars().take(6).collect::<String>())));
    }
    if let Some(id) = &a.id {
        script["id"] = json!(id);
    }
    let errors = validate_against_pack(ctx, &script);
    let ok = errors.is_empty();
    let mut saved: Option<String> = None;
    if ok && !a.dry_preview.unwrap_or(false) {
        let root = pack::packs_root(ctx);
        let dir = root.join("content").join(&a.character);
        std::fs::create_dir_all(&dir).map_err(|e| TroupeError::internal(e.to_string()))?;
        let path = dir.join(format!("{}.json", script["id"].as_str().unwrap_or("clip")));
        std::fs::write(&path, serde_json::to_string_pretty(&script).unwrap()).map_err(|e| TroupeError::internal(e.to_string()))?;
        saved = Some(path.display().to_string());
    }
    Ok(Outcome::with_data(
        if ok { format!("composed script {}", script["id"].as_str().unwrap_or("")) } else { format!("composed script has {} validation problem(s)", errors.len()) },
        json!({"ok": ok, "errors": errors, "script": script, "saved": saved, "run_id": run_id}),
    ))
}
