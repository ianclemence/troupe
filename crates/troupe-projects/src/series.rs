//! The series / microdrama pipeline.
//!
//! `series.plan` turns a project brief into a structure (episodes → scenes →
//! shots) with the text model. `episode.produce` generates the shots (images
//! or submitted clips with the cast persona's identity) and the dialogue
//! voiceover. It does not render: `episode.render` polls any submitted jobs,
//! downloads the clips, joins them and muxes *all* the dialogue audio.
//! `series.produce` plans if needed and produces every episode (likewise
//! without rendering).

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Actor, Approval, Ctx, Effect, InvokeRequest, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PlanArgs {
    /// Project id.
    pub project: String,
    /// Optional cast persona ids (one or more characters).
    pub cast: Option<Vec<String>>,
    /// Optional episode count (default 1).
    pub episodes: Option<u32>,
    /// Optional scenes per episode (default 3).
    pub scenes: Option<u32>,
    /// Text model to write the plan.
    pub text_model: Option<String>,
    /// Auto-approve spending without asking (only allowed for a human).
    pub auto_approve: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RenderEpisodeArgs {
    /// The episode id.
    pub episode: String,
    /// Crossfade transition seconds between shots (default 0 = hard cuts).
    pub transition_s: Option<f64>,
    /// Poll any still-submitted video jobs and download their clips first.
    pub poll_jobs: Option<bool>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProduceArgs {
    /// Project id.
    pub project: String,
    /// Only produce this episode id (default: every draft episode).
    pub episode: Option<String>,
    /// `video` (generated clips) or `image` (stills).
    pub mode: Option<String>,
    /// Target seconds per shot.
    pub shot_seconds: Option<i64>,
    /// Video model override.
    pub video_model: Option<String>,
    /// Image model override.
    pub image_model: Option<String>,
    /// Text model for narration.
    pub text_model: Option<String>,
    /// When true, ask the LLM to plan first if the project has no episodes.
    pub plan_first: Option<bool>,
    /// Optional episode count to plan.
    pub episodes: Option<u32>,
    /// Optional cast persona ids.
    pub cast: Option<Vec<String>>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<PlanArgs>("series.plan", "Plan a series or microdrama")
        .description("Turns a project brief into episodes, scenes (setting, action, dialogue, cast persona) and shots, using the text model. Spends credits for the text call.")
        .group("series")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_plan, apply_plan)?;

    registry
        .define::<ProduceArgs>("episode.produce", "Produce one episode into a video")
        .description("Generates the shots (submitted clips or stills with the cast persona's identity) and the dialogue voiceover. Does not render: call episode.render afterwards to poll/download clips and assemble the .mp4.")
        .group("series")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_produce, apply_produce)?;

    registry
        .define::<RenderEpisodeArgs>("episode.render", "Render an episode from its shots")
        .description("Assembles an episode into one vertical .mp4: polls any submitted shot jobs to download their clips, then joins the shots in order with an optional crossfade. Costs nothing beyond any still-pending video jobs.")
        .group("series")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(plan_render_episode, apply_render_episode)?;

    registry
        .define::<ProduceArgs>("series.produce", "Produce a whole series start to finish")
        .description("Plans if needed, generates every shot and voiceover for every episode. Does not render: call episode.render per episode afterwards. The full microdrama-from-brief pipeline up to assembly.")
        .group("series")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_produce_series, apply_produce_series)?;

    Ok(())
}

fn text_model(ctx: &Ctx, m: Option<&str>) -> String {
    m.unwrap_or(&ctx.settings.text_model).to_string()
}

/// Call another capability through the registry as the pipeline actor.
fn inner(inner: &Registry, ctx: &Ctx, id: &str, args: Value) -> Result<Outcome> {
    let pipeline_ctx = Ctx {
        store: ctx.store.clone(),
        paths: ctx.paths.clone(),
        settings: ctx.settings.clone(),
        actor: Actor::agent("series"),
        surface: Surface::Agent,
        run_id: ctx.run_id.clone(),
        dry_run: false,
        approval_granted: ctx.approval_granted,
        http: ctx.http.clone(),
    };
    let r = inner.dispatch(&pipeline_ctx, &InvokeRequest::new(id).args(args), Approval::Granted)?;
    r.outcome.ok_or_else(|| TroupeError::internal(format!("`{id}` returned no outcome")))
}

/// Dispatch a capability for the production-team (director) pipelines in
/// `team.rs`, with the same pipeline-actor conventions as `series`.
pub fn inner_call_for_team(registry: &Registry, ctx: &Ctx, id: &str, args: Value) -> Result<Value> {
    Ok(inner(registry, ctx, id, args)?.data)
}

fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok()
}

// ---- series.plan ---------------------------------------------------------

fn plan_plan(ctx: &Ctx, a: &PlanArgs) -> Result<Plan> {
    if ctx.store.get_project(&a.project)?.is_none() {
        return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
    }
    let episodes = a.episodes.unwrap_or(1).clamp(1, 20);
    Ok(Plan::new(format!("Plan {episodes} episode(s) for project {}", a.project))
        .step("Ask the text model for a structured outline (episodes → scenes → shots)")
        .step("Persist the plan")
        .estimated(0.02))
}

fn apply_plan(ctx: &Ctx, a: &PlanArgs) -> Result<Outcome> {
    let mut media = Registry::new();
    troupe_media::register(&mut media)?;
    let project = ctx.store.get_project(&a.project)?.ok_or_else(|| TroupeError::not_found(format!("no project `{}`", a.project)))?;
    let title = project.get("title").and_then(Value::as_str).unwrap_or("Untitled");
    let brief = project.get("brief").and_then(Value::as_str).unwrap_or("");
    let episodes = a.episodes.unwrap_or(1).clamp(1, 20);
    let scenes = a.scenes.unwrap_or(3).clamp(1, 10);
    let cast = a.cast.clone().unwrap_or_default();
    let cast_names: Vec<String> = cast
        .iter()
        .filter_map(|id| ctx.store.get_persona(id).ok().flatten().and_then(|p| p.get("name").and_then(Value::as_str).map(str::to_string)))
        .collect();
    let cast_line = if cast_names.is_empty() { "an original cast of characters".to_string() } else { format!("the cast: {}", cast_names.join(", ")) };

    let prompt = format!(
        "You are a short-form drama showrunner. Plan a {episodes}-episode vertical microdrama titled \"{title}\". Brief: {brief}. \
         Cast: {cast_line}. For each episode give {scenes} scenes; each scene has: setting (where/when), action (what happens), \
         dialogue (1-2 short spoken lines), and shot (a vivid visual prompt for a 5-second AI video clip, with the cast if any). \
         Return strict JSON: {{\"episodes\": [{{\"title\": \"...\", \"brief\": \"...\", \"scenes\": [{{\"setting\": \"...\", \"action\": \"...\", \"dialogue\": \"...\", \"shot\": \"...\"}}]}}]}}.",
    );
    let raw = inner(&media, ctx, "media.text", json!({"prompt": prompt, "model": text_model(ctx, a.text_model.as_deref()), "max_tokens": 3000, "run": ctx.run_id}))?;
    let text = raw.data.get("text").and_then(Value::as_str).unwrap_or("");
    let plan: Value = extract_json(text).ok_or_else(|| TroupeError::provider(format!("the model did not return a JSON plan: {}", text.chars().take(200).collect::<String>())))?;

    let mut created_eps = Vec::new();
    if let Some(eps) = plan.get("episodes").and_then(Value::as_array) {
        for (ei, ep) in eps.iter().enumerate().take(episodes as usize) {
            let ep_doc = json!({
                "id": format!("ep_{}", uuid::Uuid::new_v4().simple()),
                "project_id": a.project,
                "seq": ctx.store.list_episodes(&a.project)?.len() as i64 + 1 + ei as i64,
                "title": ep.get("title").and_then(Value::as_str).unwrap_or("Episode"),
                "brief": ep.get("brief").and_then(Value::as_str).unwrap_or(""),
                "state": "planned",
            });
            ctx.store.upsert_episode(&ep_doc)?;
            let ep_id = ep_doc["id"].as_str().unwrap_or("").to_string();
            let mut scene_ids = Vec::new();
            if let Some(scenes_arr) = ep.get("scenes").and_then(Value::as_array) {
                for (si, sc) in scenes_arr.iter().enumerate() {
                    let sc_doc = json!({
                        "id": format!("sc_{}", uuid::Uuid::new_v4().simple()),
                        "episode_id": ep_id,
                        "seq": si as i64 + 1,
                        "title": "",
                        "setting": sc.get("setting").and_then(Value::as_str).unwrap_or(""),
                        "action": sc.get("action").and_then(Value::as_str).unwrap_or(""),
                        "dialogue": sc.get("dialogue").and_then(Value::as_str).unwrap_or(""),
                        "persona_id": cast.get(si % cast.len().max(1)).cloned(),
                        "state": "planned",
                    });
                    ctx.store.upsert_scene(&sc_doc)?;
                    let sc_id = sc_doc["id"].as_str().unwrap_or("").to_string();
                    let shot_prompt = sc.get("shot").and_then(Value::as_str).unwrap_or("").to_string();
                    let shot_doc = json!({
                        "id": format!("sh_{}", uuid::Uuid::new_v4().simple()),
                        "scene_id": sc_id,
                        "seq": 1,
                        "prompt": shot_prompt,
                        "duration": 5,
                        "state": "planned",
                    });
                    ctx.store.upsert_shot(&shot_doc)?;
                    scene_ids.push(sc_id);
                }
            }
            created_eps.push(json!({"id": ep_id, "title": ep_doc["title"], "scenes": scene_ids}));
        }
    }
    ctx.store.set_project_state(&a.project, "planned")?;
    Ok(Outcome::with_data(
        format!("planned {} episode(s)", created_eps.len()),
        json!({"project": a.project, "episodes": created_eps, "next_step": "Call series.produce (or episode.produce) to generate the shots, voiceover and renders."}),
    ))
}

// ---- episode.produce ----------------------------------------------------

/// Total shots across the given episodes (for honest plan estimates).
fn count_shots(ctx: &Ctx, episode_ids: &[String]) -> Result<usize> {
    let mut n = 0;
    for ep_id in episode_ids {
        for sc in ctx.store.list_scenes(ep_id)? {
            let sc_id = sc.get("id").and_then(Value::as_str).unwrap_or("");
            n += ctx.store.list_shots(sc_id)?.len();
        }
    }
    Ok(n)
}

fn plan_produce(ctx: &Ctx, a: &ProduceArgs) -> Result<Plan> {
    if a.plan_first.unwrap_or(false) {
        return Ok(Plan::new("Plan if needed, then produce the episode").estimated(1.0));
    }
    let eps = if let Some(id) = &a.episode {
        vec![id.clone()]
    } else {
        ctx.store.list_episodes(&a.project)?.iter().filter_map(|e| e.get("id").and_then(Value::as_str).map(str::to_string)).collect()
    };
    if eps.is_empty() {
        return Err(TroupeError::invalid("project has no episodes; call series.plan first or pass plan_first"));
    }
    let shots = count_shots(ctx, &eps)?;
    let per_shot = if a.mode.as_deref() == Some("image") { 0.05 } else { 0.25 };
    Ok(Plan::new(format!("Produce {} episode(s)", eps.len()))
        .step("Generate each shot (clip submitted as a job, or a still) with the cast persona's identity")
        .step("Synthesise the dialogue as voiceover")
        .step("Leave the episode `produced` (awaiting render); episode.render assembles the .mp4")
        .estimated(0.02 + shots as f64 * per_shot))
}

fn apply_produce(ctx: &Ctx, a: &ProduceArgs) -> Result<Outcome> {
    produce(ctx, a, a.plan_first.unwrap_or(false))
}

fn plan_produce_series(ctx: &Ctx, a: &ProduceArgs) -> Result<Plan> {
    if ctx.store.get_project(&a.project)?.is_none() {
        return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
    }
    let eps: Vec<String> = ctx.store.list_episodes(&a.project)?.iter().filter_map(|e| e.get("id").and_then(Value::as_str).map(str::to_string)).collect();
    let shots = count_shots(ctx, &eps).unwrap_or(0);
    let per_shot = if a.mode.as_deref() == Some("image") { 0.05 } else { 0.25 };
    Ok(Plan::new(format!("Produce the whole series for project {}", a.project))
        .step("Plan if the project has no episodes")
        .step("For every episode: generate shots and voiceover")
        .step("Report the episodes; render each with episode.render")
        .estimated(0.05 + shots as f64 * per_shot))
}

fn apply_produce_series(ctx: &Ctx, a: &ProduceArgs) -> Result<Outcome> {
    let empty = ctx.store.list_episodes(&a.project)?.is_empty();
    produce(ctx, a, empty || a.plan_first.unwrap_or(false))
}

/// Shared: plan if needed, then produce each episode.
fn produce(ctx: &Ctx, a: &ProduceArgs, mut plan_first: bool) -> Result<Outcome> {
    let mut media = Registry::new();
    troupe_media::register(&mut media)?;

    if plan_first {
        let plan_args = json!({"project": a.project, "episodes": a.episodes, "cast": a.cast, "text_model": a.text_model});
        let plan_ctx = Ctx { actor: Actor::agent("series"), surface: Surface::Agent, ..ctx.clone() };
        let r = inner(&media_with_series(), &plan_ctx, "series.plan", plan_args)?;
        let _ = r;
        plan_first = false;
    }
    let _ = plan_first;

    let episode_ids: Vec<String> = if let Some(e) = &a.episode {
        vec![e.clone()]
    } else {
        ctx.store.list_episodes(&a.project)?.iter().filter_map(|e| e.get("id").and_then(Value::as_str).map(str::to_string)).collect()
    };
    if episode_ids.is_empty() {
        return Err(TroupeError::invalid("project has no episodes; call series.plan first"));
    }

    let mode = a.mode.clone().unwrap_or_else(|| "video".into());
    let mut results = Vec::new();
    for ep_id in &episode_ids {
        let ep = ctx.store.get_episode(ep_id)?.ok_or_else(|| TroupeError::not_found(format!("no episode `{ep_id}`")))?;
        let scenes = ctx.store.list_scenes(ep_id)?;
        let run_id = format!("eprun_{}", uuid::Uuid::new_v4().simple());
        ctx.store.create_run(&run_id, &format!("episode {}", ep.get("title").and_then(Value::as_str).unwrap_or("")), "series")?;
        // Remember which run this episode was produced in: episode.render uses
        // it to find the shots' downloaded clips and the dialogue voiceover.
        let mut ep_row = ep.clone();
        ep_row["run_id"] = json!(run_id);
        ep_row["state"] = json!("producing");
        ctx.store.upsert_episode(&ep_row)?;
        let mut shot_paths = Vec::new();
        let mut dialogue_audio: Vec<String> = Vec::new();
        let mut visuals: Vec<Value> = Vec::new();
        for sc in &scenes {
            let sc_id = sc.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let persona = sc.get("persona_id").and_then(Value::as_str).map(str::to_string);
            let shots = ctx.store.list_shots(&sc_id)?;
            for sh in &shots {
                let shot_id = sh.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let prompt = sh.get("prompt").and_then(Value::as_str).unwrap_or("").to_string();
                let duration = a.shot_seconds.or(sh.get("duration").and_then(Value::as_i64)).unwrap_or(5).clamp(4, 15);
                let pctx = Ctx { actor: Actor::agent("series"), surface: Surface::Agent, run_id: Some(run_id.clone()), ..ctx.clone() };
                if mode == "image" {
                    let mut ia = json!({"prompt": prompt, "aspect_ratio": "9:16", "resolution": "2K", "n": 1, "persona": persona, "run": run_id});
                    if let Some(m) = &a.image_model {
                        ia["model"] = json!(m);
                    }
                    let out = inner(&media, &pctx, "media.image", ia)?;
                    let files = out.data.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
                    for f in files {
                        if let Some(p) = f.as_str() {
                            shot_paths.push(p.to_string());
                        }
                    }
                    visuals.push(json!({"shot": shot_id, "kind": "image", "files": out.data.get("files")}));
                    let mut sh2 = sh.clone();
                    sh2["state"] = json!("generated");
                    sh2["asset_path"] = out.data.pointer("/files/0").cloned().unwrap_or(Value::Null);
                    ctx.store.upsert_shot(&sh2)?;
                } else {
                    let mut va = json!({"prompt": prompt, "duration": duration, "resolution": "1080p", "aspect_ratio": "9:16", "generate_audio": false, "persona": persona, "run": run_id});
                    if let Some(m) = &a.video_model {
                        va["model"] = json!(m);
                    }
                    let out = inner(&media, &pctx, "media.video", va)?;
                    let job_id = out.data.get("job_id").and_then(Value::as_str).unwrap_or("").to_string();
                    let mut sh2 = sh.clone();
                    sh2["state"] = json!("submitted");
                    sh2["job_id"] = json!(job_id);
                    ctx.store.upsert_shot(&sh2)?;
                    visuals.push(json!({"shot": shot_id, "kind": "video", "job_id": job_id}));
                }
            }
            // Dialogue voiceover for the scene (if any).
            if let Some(dialogue) = sc.get("dialogue").and_then(Value::as_str).filter(|d| !d.trim().is_empty()) {
                let pctx = Ctx { actor: Actor::agent("series"), surface: Surface::Agent, run_id: Some(run_id.clone()), ..ctx.clone() };
                let spe = inner(&media, &pctx, "media.speech", json!({"text": dialogue, "persona": persona, "run": run_id}))?;
                if let Some(f) = spe.data.get("file").and_then(Value::as_str) {
                    dialogue_audio.push(f.to_string());
                }
            }
        }
        // Shots are submitted/generated and dialogue is synthesised; the
        // episode is produced but not rendered until episode.render runs.
        let mut done_row = ep_row.clone();
        done_row["state"] = json!("produced");
        ctx.store.upsert_episode(&done_row)?;
        let result = json!({"episode": ep_id, "title": ep.get("title"), "run_id": run_id, "mode": mode, "state": "produced", "next_step": "Call episode.render to poll/download any video jobs, join the shots and mux all dialogue audio.", "visuals": visuals, "shot_files": shot_paths, "dialogue_audio": dialogue_audio});
        results.push(result);
    }
    Ok(Outcome::with_data(format!("produced {} episode(s)", results.len()), json!({"project": a.project, "episodes": results})))
}

fn plan_render_episode(ctx: &Ctx, a: &RenderEpisodeArgs) -> Result<Plan> {
    if ctx.store.get_episode(&a.episode)?.is_none() {
        return Err(TroupeError::not_found(format!("no episode `{}`", a.episode)));
    }
    Ok(Plan::new(format!("Render episode {}", a.episode))
        .step("Poll any submitted shot jobs and download their clips")
        .step("Join the shots in order (optional crossfade) into one vertical .mp4"))
}

fn apply_render_episode(ctx: &Ctx, a: &RenderEpisodeArgs) -> Result<Outcome> {
    let episode = ctx.store.get_episode(&a.episode)?.ok_or_else(|| TroupeError::not_found(format!("no episode `{}`", a.episode)))?;
    // The run episode.produce recorded for this episode. Its audio assets are
    // this episode's dialogue, not some other production's.
    let episode_run = episode.get("run_id").and_then(Value::as_str).map(str::to_string);
    let scenes = ctx.store.list_scenes(&a.episode)?;
    let poll = a.poll_jobs.unwrap_or(true);
    let mut media = Registry::new();
    troupe_media::register(&mut media)?;
    let mut edit = Registry::new();
    troupe_edit::register(&mut edit)?;

    let mut files: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    // All of this episode's dialogue audio, in production order (assets are
    // listed newest-first, so reverse). Muxing only the first track used to
    // silently discard every scene after the first.
    let mut audio: Option<String> = None;
    if let Some(run) = &episode_run {
        let assets = ctx.store.list_assets_for_run(run, 500)?;
        let mut dialogue: Vec<String> = assets
            .iter()
            .filter(|asset| asset.get("kind").and_then(Value::as_str) == Some("audio"))
            .filter_map(|asset| asset.get("path").and_then(Value::as_str).map(str::to_string))
            .collect();
        dialogue.reverse();
        audio = match dialogue.len() {
            0 => None,
            1 => dialogue.into_iter().next(),
            _ => Some(concat_audio_files(ctx, &dialogue)?),
        };
    }
    for sc in &scenes {
        let sc_id = sc.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        for mut sh in ctx.store.list_shots(&sc_id)? {
            let mut path = sh.get("asset_path").and_then(Value::as_str).map(str::to_string);
            let job = sh.get("job_id").and_then(Value::as_str).map(str::to_string);
            let state = sh.get("state").and_then(Value::as_str).unwrap_or("").to_string();
            if (state == "submitted" || state == "rendering") && poll {
                if let Some(job_id) = &job {
                    let pctx = Ctx { actor: Actor::agent("series"), surface: Surface::Agent, ..ctx.clone() };
                    match inner(&media, &pctx, "media.job", json!({"job_id": job_id})) {
                        Ok(out) => {
                            if let Some(f) = out.data.get("file").and_then(Value::as_str) {
                                path = Some(f.to_string());
                                sh["state"] = json!("downloaded");
                                sh["asset_path"] = json!(f);
                                ctx.store.upsert_shot(&sh)?;
                                files.push(f.to_string());
                            } else {
                                let st = out.data.get("status").and_then(Value::as_str).unwrap_or("unknown");
                                notes.push(format!("shot {} job {job_id} is still {st}; not in this render", sh.get("id").and_then(Value::as_str).unwrap_or("?")));
                                unresolved.push(job_id.clone());
                            }
                        }
                        Err(e) => {
                            notes.push(format!("polling job {job_id} failed: {e}"));
                            unresolved.push(job_id.clone());
                        }
                    }
                }
            } else if (state == "submitted" || state == "rendering") && !poll {
                notes.push(format!("shot {} still submitted (poll_jobs=false); not in this render", sh.get("id").and_then(Value::as_str).unwrap_or("?")));
                unresolved.push(job.clone().unwrap_or_default());
            } else if let Some(p) = &path {
                files.push(p.clone());
            }
        }
    }
    if files.is_empty() {
        return Err(TroupeError::invalid("episode has no downloaded/generated shots yet; call episode.produce first"));
    }
    let mut args = json!({"inputs": files, "transition_s": a.transition_s.unwrap_or(0.0)});
    if let Some(o) = &a.output {
        args["output"] = json!(o);
    }
    if let Some(au) = &audio {
        // Mux the dialogue voiceover episode.produce synthesised.
        args["audio"] = json!(au);
    }
    let out = {
        let pctx = Ctx { actor: Actor::agent("series"), surface: Surface::Agent, ..ctx.clone() };
        inner(&edit, &pctx, "video.concat", args)?
    };
    // Only call the episode rendered when every shot made it in; a partial
    // render stays `produced` with the unresolved jobs named.
    let complete = unresolved.is_empty();
    if complete {
        let mut row = episode.clone();
        row["state"] = json!("rendered");
        row["render_output"] = out.data.get("file").cloned().unwrap_or(Value::Null);
        let _ = ctx.store.upsert_episode(&row);
    }
    let suffix = if complete { String::new() } else { format!(" ({} shot job(s) unresolved; see notes)", unresolved.len()) };
    Ok(Outcome::with_data(
        format!("rendered episode {} from {} shot(s){suffix}", a.episode, files.len()),
        json!({"episode": a.episode, "state": if complete { "rendered" } else { "produced" }, "shots": files.len(), "unresolved_jobs": unresolved, "notes": notes, "voiceover": audio, "output": out.data}),
    ))
}

/// Concatenate per-scene dialogue files into one track with ffmpeg's concat
/// filter (argv array, never a shell), returning the joined file's path.
fn concat_audio_files(ctx: &Ctx, files: &[String]) -> Result<String> {
    let out_path = ctx.paths.outputs().join(format!("episode_dialogue_{}.wav", uuid::Uuid::new_v4().simple()));
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.arg("-y");
    for f in files {
        cmd.arg("-i").arg(f);
    }
    let filter: Vec<String> = (0..files.len()).map(|i| format!("[{i}:a]")).collect();
    cmd.arg("-filter_complex")
        .arg(format!("{}concat=n={}:v=0:a=1[out]", filter.join(""), files.len()))
        .arg("-map").arg("[out]")
        .arg("-c:a").arg("pcm_s16le")
        .arg(&out_path);
    let output = cmd.output().map_err(|e| TroupeError::provider(format!("cannot run ffmpeg to join dialogue audio: {e}")))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).to_string();
        let tail: Vec<&str> = err.lines().rev().take(4).collect();
        return Err(TroupeError::provider(format!("ffmpeg failed joining dialogue audio: {}", tail.join(" | "))));
    }
    Ok(out_path.to_string_lossy().to_string())
}

/// The registry that has both media and the series capabilities, for calling
/// back into `series.plan` from `produce`.
fn media_with_series() -> Registry {
    let mut r = Registry::new();
    let _ = troupe_media::register(&mut r);
    let _ = register(&mut r);
    r
}
