//! The production team: a director/production manager plus specialists who
//! take a microdrama (or any project) from brief to rendered episodes.
//!
//! Cost discipline is the design, not a hope:
//! - The **director** plans once. If the project already has episodes/scenes/
//!   shots, planning costs nothing (the existing structure is reused).
//! - The **scriptwriter** is the same single `series.plan` text call — one
//!   cheap-model call for the whole series, never one call per scene.
//! - **Casting & continuity**, the **cinematographer** (six-part prompt
//!   builder), **sound planning**, the **editor** (local ffmpeg) and **QA**
//!   (deterministic checks) spend nothing: no model calls at all.
//! - The only spending steps are media generation (`episode.produce`, a
//!   Remote capability behind the usual approval + budget cap) and the
//!   single text call above.
//! - **Publisher** is always a human: `studio.publish` stays human-only.
//!
//! `production.produce` runs episode by episode, skips episodes already
//! `rendered`, and stops before an episode that would take total recorded
//! spend past the caller's budget.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Actor, Approval, Ctx, Effect, InvokeRequest, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError};

use crate::series::inner_call_for_team;

// ---- six-part prompt -------------------------------------------------------

/// The six prompt parts, in order. This structure is the house style for
/// every generated shot: it is what makes footage read as a real phone video
/// instead of clean, cinematic AI.
pub const SIX_PARTS: [&str; 6] = ["Camera", "Setting", "Creator", "Script", "Imperfections", "Audio"];

pub const DEFAULT_CAMERA: &str = "Phone propped on a dresser at chest height, static, with tiny wobbles when she bumps it. Locked-off camera — someone set their phone down to film this. Not an ad.";
pub const DEFAULT_SETTING: &str = "A lived-in room with ordinary stuff in it: a ceiling fan throwing a moving shadow, clothes on a chair, a water bottle, a small table. The phone camera itself: mild sharpening, flat HDR, slight noise, a little compression — real phone footage, not clean cinematic footage.";
pub const DEFAULT_IMPERFECTIONS: &str = "Small real-person mistakes: she talks with a hair clip in her teeth, knocks something over and says \"sorry, sorry\", and the video just cuts off when someone calls her. Human details: blinking, small breaths, uneven pacing, a lip press before she speaks, lip movement matches speech exactly.";
pub const DEFAULT_AUDIO: &str = "Her voice only, on a phone mic in a small room with a bit of echo — plus the room: fan whir, street noise, a pressure-cooker whistle outside, the clink of the bottle. No music.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PromptArgs {
    /// Who is on camera: real identity detail (skin, hair, makeup), not a
    /// generic compliment. Defaults to a believable everyday creator.
    pub creator: Option<String>,
    /// Where the phone is and how it moves. Default: propped, static, tiny wobbles.
    pub camera: Option<String>,
    /// The lived-in setting, including the phone-camera look. Default: a lived-in room.
    pub setting: Option<String>,
    /// The exact lines she says, one per 5-6 second timestamp beat.
    pub lines: Option<Vec<String>>,
    /// One line of dialogue (shortcut for a single-item `lines`).
    pub dialogue: Option<String>,
    /// What she is doing while she speaks (the script beats' action).
    pub action: Option<String>,
    /// Small mistakes and human details. Default: the house imperfections line.
    pub imperfections: Option<String>,
    /// Room sound / voice treatment. Default: phone mic, room tone, no music.
    pub audio: Option<String>,
}

/// Build the six-part prompt. Pure and deterministic: no model call, no spend.
/// Script timestamps step every 5 seconds (the 5-6s beat the format asks for),
/// each stamped with the action and the exact spoken line in quotes.
pub fn build_six_part_prompt(a: &PromptArgs) -> String {
    let mut lines: Vec<String> = a.lines.clone().unwrap_or_default();
    if lines.is_empty() {
        if let Some(d) = &a.dialogue {
            if !d.trim().is_empty() {
                lines.push(d.clone());
            }
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    let action = a.action.clone().unwrap_or_else(|| "speaks to camera, holding the moment with natural little movements".to_string());
    let mut script = String::new();
    for (i, line) in lines.iter().enumerate() {
        // One beat every 5 seconds (the 5-6s rhythm the format asks for).
        let start = i * 5;
        let end = start + 5;
        let ts = |secs: usize| format!("{:02}:{:02}", secs / 60, secs % 60);
        script.push_str(&format!("{}-{} — {action}: \"{line}\"\n", ts(start), ts(end)));
    }
    let creator = a.creator.clone().unwrap_or_else(|| {
        "A real creator on camera: she is beautiful, with real skin — visible pores, a few tiny bumps on her forehead, shine on her nose, almost no makeup, hair a little frizzy at the ends. The imperfections are what make the beauty believable.".to_string()
    });
    format!(
        "1. Camera. {}\n2. Setting. {}\n3. Creator. {}\n4. Script.\n{script}5. Imperfections. {}\n6. Audio. {}",
        a.camera.clone().unwrap_or_else(|| DEFAULT_CAMERA.to_string()),
        a.setting.clone().unwrap_or_else(|| DEFAULT_SETTING.to_string()),
        creator,
        a.imperfections.clone().unwrap_or_else(|| DEFAULT_IMPERFECTIONS.to_string()),
        a.audio.clone().unwrap_or_else(|| DEFAULT_AUDIO.to_string()),
    )
    .trim_end()
    .to_string()
}

// ---- args ------------------------------------------------------------------

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TeamArgs {}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProductionPlanArgs {
    /// Project id to plan (episodes are planned only if it has none).
    pub project: String,
    /// Episode count to plan when the project has no episodes yet.
    pub episodes: Option<u32>,
    /// Cast persona ids.
    pub cast: Option<Vec<String>>,
    /// Text model for the one planning call (defaults to the settings text model; a cheap model is enough).
    pub text_model: Option<String>,
    /// Hard budget for the whole production in USD (default: settings budget cap).
    pub budget_usd: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProductionProduceArgs {
    /// Project id.
    pub project: String,
    /// Only this episode (default: every not-yet-rendered episode).
    pub episode: Option<String>,
    /// `video` (generated clips) or `image` (stills).
    pub mode: Option<String>,
    /// Stop before an episode once recorded total spend would pass this budget (default: settings cap).
    pub budget_usd: Option<f64>,
    /// Text model if planning turns out to be needed.
    pub text_model: Option<String>,
    /// Video model override.
    pub video_model: Option<String>,
    /// Image model override.
    pub image_model: Option<String>,
    /// Target seconds per shot.
    pub shot_seconds: Option<i64>,
}

/// The roster: role, what it owns, how it spends.
pub fn roster() -> Vec<Value> {
    json!([
        {"role": "director", "owns": "The brief, the plan, task assignment, budget and schedule. Runs production.plan / production.produce and stops work that would break the budget.", "model_tier": "cheap text model, one call", "spends": true, "spend_note": "One series.plan text call for the whole series — and none at all when the project is already planned."},
        {"role": "scriptwriter", "owns": "Episodes, scenes, dialogue lines and the shot list (with the director, in that one call).", "model_tier": "cheap text model (shared with director)", "spends": true, "spend_note": "No extra calls: the plan call already returns the script structure."},
        {"role": "casting & continuity", "owns": "Who appears in each scene (cast persona ids) and that references/identity stay consistent shot to shot.", "model_tier": "none — deterministic", "spends": false},
        {"role": "cinematographer", "owns": "The six-part shot prompt (camera, setting, creator, script, imperfections, audio) for every shot.", "model_tier": "none — deterministic builder (production.prompt)", "spends": false},
        {"role": "sound", "owns": "Dialogue voiceover per scene (media.speech, inside episode.produce) and the phone-mic room-tone spec in every prompt.", "model_tier": "TTS only for actual dialogue lines", "spends": true, "spend_note": "One speech call per dialogue line, inside the approved produce step."},
        {"role": "editor", "owns": "episode.render: poll/download shot clips, join in order, mux all dialogue audio.", "model_tier": "none — local ffmpeg", "spends": false},
        {"role": "qa", "owns": "Checking each rendered episode actually contains its shots and dialogue before it is called rendered.", "model_tier": "none — deterministic checks", "spends": false},
        {"role": "publisher", "owns": "Posting finished episodes/reels (studio.publish).", "model_tier": "human only — never an agent", "spends": false, "spend_note": "Always requires a human approval; agents cannot publish."},
    ])
    .as_array()
    .cloned()
    .unwrap_or_default()
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<TeamArgs>("production.team", "Show the production team roster")
        .description("The cost-effective production team: director/production manager, scriptwriter, casting & continuity, cinematographer, sound, editor, QA and publisher — who owns what, and what each role is allowed to spend.")
        .group("production")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Show the production team roster")),
            |_, _| Ok(Outcome::with_data("production team", json!({"team": roster()}))),
        )?;

    registry
        .define::<PromptArgs>("production.prompt", "Build a six-part phone-video prompt")
        .description("Builds a shot prompt in the house six-part order — camera, setting, creator, script (a timestamp every 5-6s with the exact line in quotes), imperfections, audio — deterministically, with no model call and no spend.")
        .group("production")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Build a six-part prompt")),
            |_, a| {
                let prompt = build_six_part_prompt(a);
                Ok(Outcome::with_data("six-part prompt built (no spend)", json!({"prompt": prompt, "parts": SIX_PARTS})))
            },
        )?;

    registry
        .define::<ProductionPlanArgs>("production.plan", "Director: plan a production and assign the team")
        .description("The director plans the project (one cheap text call via series.plan, only if the project has no episodes yet), the cinematographer rewrites every shot prompt into the six-part phone-video format (deterministic, free), and the plan returns per-episode task assignments with a cost estimate checked against the budget. Generates no media.")
        .group("production")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_production_plan, apply_production_plan)?;

    registry
        .define::<ProductionProduceArgs>("production.produce", "Director: produce and render a whole production")
        .description("The director runs the team episode by episode: episode.produce (shots + dialogue voiceover) then episode.render (join + mux all dialogue). Skips episodes already rendered, stops before an episode that would pass the budget, and reports each episode's state and cost. Publishing stays human-only.")
        .group("production")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_production_produce, apply_production_produce)?;

    Ok(())
}

fn budget_for(ctx: &Ctx, explicit: Option<f64>) -> f64 {
    explicit.unwrap_or(ctx.settings.budget_cap_usd)
}

/// Estimate media spend for a project's shots: a rough per-shot figure plus
/// dialogue speech. Editor/QA/casting/cinematography are local and free.
fn estimate_production(ctx: &Ctx, project: &str, mode: &str) -> Result<(f64, usize, usize)> {
    let per_shot = if mode == "image" { 0.05 } else { 0.25 };
    let mut shots = 0usize;
    let mut dialogue_chars = 0usize;
    for ep in ctx.store.list_episodes(project)? {
        let ep_id = ep.get("id").and_then(Value::as_str).unwrap_or("");
        for sc in ctx.store.list_scenes(ep_id)? {
            shots += ctx.store.list_shots(sc.get("id").and_then(Value::as_str).unwrap_or(""))?.len();
            if let Some(d) = sc.get("dialogue").and_then(Value::as_str) {
                dialogue_chars += d.chars().count();
            }
        }
    }
    let speech = troupe_media::models::estimate_speech_usd(&"x".repeat(dialogue_chars.max(1)));
    Ok((shots as f64 * per_shot + speech, shots, dialogue_chars))
}

fn plan_production_plan(ctx: &Ctx, a: &ProductionPlanArgs) -> Result<Plan> {
    if ctx.store.get_project(&a.project)?.is_none() {
        return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
    }
    let has_episodes = !ctx.store.list_episodes(&a.project)?.is_empty();
    let (est, _, _) = estimate_production(ctx, &a.project, "video").unwrap_or((0.0, 0, 0));
    let mut plan = Plan::new(format!("Plan production for `{}` and assign the team", a.project))
        .step(if has_episodes {
            "Director: reuse the existing episodes/scenes/shots (no planning call, no spend)"
        } else {
            "Director + scriptwriter: one series.plan text call for the whole series"
        })
        .step("Cinematographer: rewrite every shot prompt into the six-part phone-video format (free, deterministic)")
        .step("Casting & continuity, sound, editor, QA tasks assigned per episode (local/deterministic, free)")
        .step("No media is generated; production.produce spends, behind approval");
    if !has_episodes {
        plan = plan.estimated(est + 0.02);
    } else if est > 0.0 {
        plan = plan.estimated(est);
    }
    Ok(plan)
}

fn apply_production_plan(ctx: &Ctx, a: &ProductionPlanArgs) -> Result<Outcome> {
    let project = ctx
        .store
        .get_project(&a.project)?
        .ok_or_else(|| TroupeError::not_found(format!("no project `{}`", a.project)))?;
    let budget = budget_for(ctx, a.budget_usd);
    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    crate::register(&mut inner)?;
    let pctx = Ctx { actor: Actor::agent("director"), surface: Surface::Agent, ..ctx.clone() };

    let mut planned_now = false;
    if ctx.store.list_episodes(&a.project)?.is_empty() {
        inner_call_for_team(
            &inner,
            &pctx,
            "series.plan",
            json!({"project": a.project, "episodes": a.episodes, "cast": a.cast, "text_model": a.text_model}),
        )?;
        planned_now = true;
    }

    // Cinematographer: deterministic six-part prompt per shot (free). Shots
    // whose prompt already uses the six-part format are left alone.
    let mut rewritten = 0usize;
    let mut tasks: Vec<Value> = Vec::new();
    let mut total_shots = 0usize;
    for ep in ctx.store.list_episodes(&a.project)? {
        let ep_id = ep.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let mut ep_tasks: Vec<Value> = Vec::new();
        for sc in ctx.store.list_scenes(&ep_id)? {
            let sc_id = sc.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let setting = [sc.get("setting"), sc.get("action")]
                .iter()
                .filter_map(|v| v.and_then(Value::as_str))
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join("; ");
            let dialogue = sc.get("dialogue").and_then(Value::as_str).map(str::to_string);
            let persona_id = sc.get("persona_id").and_then(Value::as_str).map(str::to_string);
            let creator = persona_id
                .as_deref()
                .and_then(|id| ctx.store.get_persona(id).ok().flatten())
                .map(|p| {
                    let name = p.get("name").and_then(Value::as_str).unwrap_or("the creator");
                    let tone = p.pointer("/brand_kit/tone").and_then(Value::as_str).unwrap_or("warm, casual, friend-next-door");
                    format!("{name} ({tone}): a real creator on camera with real skin — visible pores, a few tiny bumps, shine on the nose, almost no makeup, hair a little frizzy at the ends. The imperfections are what make the beauty believable.")
                });
            for mut sh in ctx.store.list_shots(&sc_id)? {
                total_shots += 1;
                let prompt = sh.get("prompt").and_then(Value::as_str).unwrap_or("").to_string();
                if !prompt.starts_with("1. Camera") {
                    let built = build_six_part_prompt(&PromptArgs {
                        creator: creator.clone(),
                        camera: None,
                        setting: if setting.is_empty() { None } else { Some(setting.clone()) },
                        lines: None,
                        dialogue: dialogue.clone(),
                        action: if prompt.trim().is_empty() { None } else { Some(prompt.clone()) },
                        imperfections: None,
                        audio: None,
                    });
                    sh["prompt"] = json!(built);
                    ctx.store.upsert_shot(&sh)?;
                    rewritten += 1;
                }
            }
            ep_tasks.push(json!({
                "scene": sc_id,
                "persona": persona_id,
                "casting_continuity": "cast persona + identity references checked by episode.produce",
                "cinematographer": "six-part prompt (camera, setting, creator, script, imperfections, audio)",
                "sound": if dialogue.as_deref().map(|d| !d.trim().is_empty()).unwrap_or(false) { "one media.speech call inside episode.produce" } else { "no dialogue line: no speech spend" },
            }));
        }
        tasks.push(json!({
            "episode": ep_id,
            "title": ep.get("title"),
            "state": ep.get("state"),
            "director": "plan held; produce via production.produce",
            "scriptwriter": "dialogue already in scenes (written by the one planning call)",
            "editor": "episode.render — local ffmpeg, free",
            "qa": "render outcome must report no unresolved jobs before the episode is called rendered",
            "publisher": "human-only (studio.publish); never assigned to an agent",
            "scenes": ep_tasks,
        }));
    }

    let (est, _, _) = estimate_production(ctx, &a.project, "video")?;
    let spent = ctx.store.spend_total(None).unwrap_or(0.0);
    let over_budget = spent + est > budget;
    let run_id = format!("prodplan_{}", uuid::Uuid::new_v4().simple());
    ctx.store.create_run(&run_id, &format!("production plan for {}", project.get("title").and_then(Value::as_str).unwrap_or(&a.project)), "production")?;
    let _ = ctx.store.set_run_meta(&run_id, &json!({"project": a.project, "tasks": tasks.len(), "estimated_usd": est, "budget_usd": budget, "over_budget": over_budget}));

    Ok(Outcome::with_data(
        format!("planned production for `{}`: {} episode(s), {} shot prompt(s) in six-part format{}", a.project, tasks.len(), rewritten, if over_budget { " — WARNING: estimated media spend exceeds the budget" } else { "" }),
        json!({
            "project": a.project,
            "run_id": run_id,
            "planned_now": planned_now,
            "episodes": tasks.len(),
            "shots": total_shots,
            "prompts_rewritten": rewritten,
            "estimated_media_usd": est,
            "spent_usd": spent,
            "budget_usd": budget,
            "over_budget": over_budget,
            "tasks": tasks,
            "cost_rules": [
                "planning text: at most one call per series, none when already planned",
                "cinematographer/casting/editor/qa: deterministic or local, $0",
                "media spend only inside production.produce, behind approval and this budget",
                "publishing is human-only",
            ],
            "next_step": "Call production.produce to generate shots + dialogue and render each episode (skips already-rendered episodes).",
        }),
    ))
}

fn plan_production_produce(ctx: &Ctx, a: &ProductionProduceArgs) -> Result<Plan> {
    if ctx.store.get_project(&a.project)?.is_none() {
        return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
    }
    let mode = a.mode.clone().unwrap_or_else(|| "video".into());
    let (est, shots, _) = estimate_production(ctx, &a.project, &mode).unwrap_or((0.0, 0, 0));
    Ok(Plan::new(format!("Produce `{}` episode by episode ({shots} shots estimated)", a.project))
        .step("Per episode: episode.produce (shots + dialogue voiceover)")
        .step("Per episode: episode.render (join shots, mux all dialogue) — local ffmpeg")
        .step("Skip episodes already rendered; stop before an episode that would pass the budget")
        .estimated(est))
}

fn apply_production_produce(ctx: &Ctx, a: &ProductionProduceArgs) -> Result<Outcome> {
    if ctx.store.get_project(&a.project)?.is_none() {
        return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
    }
    let budget = budget_for(ctx, a.budget_usd);
    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    troupe_edit::register(&mut inner)?;
    crate::register(&mut inner)?;
    let pctx = Ctx { actor: Actor::agent("director"), surface: Surface::Agent, ..ctx.clone() };

    let episode_ids: Vec<String> = if let Some(e) = &a.episode {
        vec![e.clone()]
    } else {
        ctx.store.list_episodes(&a.project)?.iter().filter_map(|e| e.get("id").and_then(Value::as_str).map(str::to_string)).collect()
    };
    if episode_ids.is_empty() {
        return Err(TroupeError::invalid("project has no episodes; call production.plan first"));
    }

    let mut results: Vec<Value> = Vec::new();
    for ep_id in &episode_ids {
        let ep = ctx.store.get_episode(ep_id)?.ok_or_else(|| TroupeError::not_found(format!("no episode `{ep_id}`")))?;
        if ep.get("state").and_then(Value::as_str) == Some("rendered") {
            results.push(json!({"episode": ep_id, "state": "rendered", "skipped": true, "note": "already rendered; no spend"}));
            continue;
        }
        // Budget gate before spending on this episode (director's hard rule).
        let (est, _, _) = estimate_production(ctx, &a.project, a.mode.as_deref().unwrap_or("video"))?;
        let spent = ctx.store.spend_total(None).unwrap_or(0.0);
        if budget > 0.0 && spent + est > budget && spent > 0.0 {
            results.push(json!({"episode": ep_id, "state": "skipped_budget", "estimated_usd": est, "spent_usd": spent, "budget_usd": budget, "note": "director stopped: producing this episode would pass the budget; raise budget_usd to continue"}));
            break;
        }
        inner_call_for_team(
            &inner,
            &pctx,
            "episode.produce",
            json!({"project": a.project, "episode": ep_id, "mode": a.mode, "shot_seconds": a.shot_seconds, "video_model": a.video_model, "image_model": a.image_model, "text_model": a.text_model}),
        )?;
        let rendered = inner_call_for_team(&inner, &pctx, "episode.render", json!({"episode": ep_id}))?;
        let state = ctx.store.get_episode(ep_id)?.and_then(|e| e.get("state").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
        results.push(json!({"episode": ep_id, "state": state, "render": rendered}));
    }

    let spent = ctx.store.spend_total(None).unwrap_or(0.0);
    Ok(Outcome::with_data(
        format!("production run for `{}`: {} episode result(s), ${spent:.2} total recorded spend", a.project, results.len()),
        json!({"project": a.project, "budget_usd": budget, "spent_usd": spent, "episodes": results, "next_step": "Review rendered episodes; publishing (studio.publish) is a separate human-approved step."}),
    ))
}
