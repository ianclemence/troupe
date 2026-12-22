//! Project hierarchy capabilities: create/read/list/update/delete for
//! projects, episodes, scenes and shots.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateProjectArgs {
    /// Project title.
    pub title: String,
    /// `ugc`, `series`, `microdrama`, `campaign` or anything else.
    pub kind: Option<String>,
    /// The brief: what the production is about.
    pub brief: Option<String>,
    /// Free-form metadata (brand kit, platform, language, ...).
    pub meta: Option<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IdArgs {
    /// Project id.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListArgs {
    /// Maximum rows (default 50).
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateProjectArgs {
    /// Project id.
    pub id: String,
    pub title: Option<String>,
    pub state: Option<String>,
    pub brief: Option<String>,
    pub meta: Option<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddEpisodeArgs {
    /// Project id.
    pub project: String,
    /// Episode title.
    pub title: String,
    /// Episode brief (what happens in it).
    pub brief: Option<String>,
    /// Optional explicit sequence number (defaults to next).
    pub seq: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddSceneArgs {
    /// Episode id.
    pub episode: String,
    /// Scene title.
    pub title: Option<String>,
    /// Where the scene takes place.
    pub setting: Option<String>,
    /// What happens.
    pub action: Option<String>,
    /// Dialogue spoken in the scene.
    pub dialogue: Option<String>,
    /// Persona id cast in the scene.
    pub persona: Option<String>,
    /// Explicit sequence (defaults to next).
    pub seq: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddShotArgs {
    /// Scene id.
    pub scene: String,
    /// The visual prompt for this shot.
    pub prompt: String,
    /// Duration in seconds (default 5).
    pub duration: Option<i64>,
    /// Explicit sequence (defaults to next).
    pub seq: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SceneIdArgs {
    /// Scene id.
    pub scene: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EpisodeListArgs {
    /// Project id.
    pub project: String,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<CreateProjectArgs>("project.create", "Create a project")
        .description("Creates a production project: a campaign, a series or a microdrama. A project holds episodes, scenes and shots.")
        .group("project")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Create project `{}`", a.title)).step("Store the project with an id")),
            |ctx, a| {
                let id = format!("proj_{}", uuid::Uuid::new_v4().simple());
                let doc = json!({"id": id, "title": a.title, "kind": a.kind.clone().unwrap_or_else(|| "ugc".into()), "brief": a.brief.clone().unwrap_or_default(), "state": "draft", "meta": a.meta.clone().unwrap_or(json!({}))});
                ctx.store.upsert_project(&id, &doc)?;
                Ok(Outcome::with_data(format!("project {id} created"), doc))
            },
        )?;

    registry
        .define::<IdArgs>("project.get", "Read a project with its episodes")
        .description("Returns a project by id, together with its episodes, scenes and shots.")
        .group("project")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("Read project {}", a.id))),
            |ctx, a| {
                let mut p = ctx.store.get_project(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no project `{}`", a.id)))?;
                let mut eps = ctx.store.list_episodes(&a.id)?;
                for ep in eps.iter_mut() {
                    let eid = ep.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    let mut scenes = ctx.store.list_scenes(&eid)?;
                    for sc in scenes.iter_mut() {
                        let sid = sc.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                        let shots = ctx.store.list_shots(&sid)?;
                        sc["shots"] = json!(shots);
                    }
                    ep["scenes"] = json!(scenes);
                }
                p["episodes"] = json!(eps);
                Ok(Outcome::with_data(format!("project {}", a.id), p))
            },
        )?;

    registry
        .define::<ListArgs>("project.list", "List projects")
        .description("Lists production projects, newest first.")
        .group("project")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List projects")),
            |ctx, a| {
                let list = ctx.store.list_projects(a.limit.unwrap_or(50))?;
                Ok(Outcome::with_data(format!("{} project(s)", list.len()), json!({"projects": list})))
            },
        )?;

    registry
        .define::<UpdateProjectArgs>("project.update", "Update a project")
        .description("Updates a project's title, state, brief or metadata.")
        .group("project")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Update project {}", a.id))),
            |ctx, a| {
                let mut p = ctx.store.get_project(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no project `{}`", a.id)))?;
                if let Some(t) = &a.title { p["title"] = json!(t); }
                if let Some(s) = &a.state { p["state"] = json!(s); }
                if let Some(b) = &a.brief { p["brief"] = json!(b); }
                if let Some(m) = &a.meta { p["meta"] = m.clone(); }
                ctx.store.upsert_project(&a.id, &p)?;
                Ok(Outcome::with_data(format!("project {} updated", a.id), p))
            },
        )?;

    registry
        .define::<IdArgs>("project.delete", "Delete a project")
        .description("Deletes a project and its episodes, scenes and shots. Generated media files are kept.")
        .group("project")
        .tier(Tier::Destructive)
        .effect(Effect::Data)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Delete project {}", a.id)).destructive()),
            |ctx, a| {
                ctx.store.delete_project(&a.id)?;
                Ok(Outcome::with_data(format!("project {} deleted", a.id), json!({"id": a.id})))
            },
        )?;

    registry
        .define::<AddEpisodeArgs>("episode.add", "Add an episode to a project")
        .description("Adds an episode (one deliverable) to a project and returns its id.")
        .group("project")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Add an episode to {}", a.project))),
            |ctx, a| {
                if ctx.store.get_project(&a.project)?.is_none() {
                    return Err(TroupeError::not_found(format!("no project `{}`", a.project)));
                }
                let existing = ctx.store.list_episodes(&a.project)?;
                let seq = a.seq.unwrap_or(existing.len() as i64 + 1);
                let id = format!("ep_{}", uuid::Uuid::new_v4().simple());
                let doc = json!({"id": id, "project_id": a.project, "seq": seq, "title": a.title, "brief": a.brief.clone().unwrap_or_default(), "state": "draft"});
                ctx.store.upsert_episode(&doc)?;
                Ok(Outcome::with_data(format!("episode {id} added"), doc))
            },
        )?;

    registry
        .define::<EpisodeListArgs>("episode.list", "List a project's episodes")
        .description("Lists the episodes of a project in order.")
        .group("project")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("List episodes of {}", a.project))),
            |ctx, a| {
                let eps = ctx.store.list_episodes(&a.project)?;
                Ok(Outcome::with_data(format!("{} episode(s)", eps.len()), json!({"episodes": eps})))
            },
        )?;

    registry
        .define::<AddSceneArgs>("scene.add", "Add a scene to an episode")
        .description("Adds a scene (setting, action, dialogue, cast persona) to an episode.")
        .group("project")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Add a scene to {}", a.episode))),
            |ctx, a| {
                if ctx.store.get_episode(&a.episode)?.is_none() {
                    return Err(TroupeError::not_found(format!("no episode `{}`", a.episode)));
                }
                let seq = a.seq.unwrap_or(ctx.store.list_scenes(&a.episode)?.len() as i64 + 1);
                let id = format!("sc_{}", uuid::Uuid::new_v4().simple());
                let doc = json!({"id": id, "episode_id": a.episode, "seq": seq, "title": a.title.clone().unwrap_or_default(), "setting": a.setting.clone().unwrap_or_default(), "action": a.action.clone().unwrap_or_default(), "dialogue": a.dialogue.clone().unwrap_or_default(), "persona_id": a.persona, "state": "draft"});
                ctx.store.upsert_scene(&doc)?;
                Ok(Outcome::with_data(format!("scene {id} added"), doc))
            },
        )?;

    registry
        .define::<SceneIdArgs>("scene.list", "List the scenes of an episode")
        .description("Lists an episode's scenes with their shots.")
        .group("project")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("List scenes of {}", a.scene))),
            |ctx, a| {
                let mut scenes = ctx.store.list_scenes(&a.scene)?;
                for sc in scenes.iter_mut() {
                    let sid = sc.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    sc["shots"] = json!(ctx.store.list_shots(&sid)?);
                }
                Ok(Outcome::with_data(format!("{} scene(s)", scenes.len()), json!({"scenes": scenes})))
            },
        )?;

    registry
        .define::<AddShotArgs>("shot.add", "Add a shot to a scene")
        .description("Adds a generated-shot request (prompt + duration) to a scene.")
        .group("project")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Add a shot to {}", a.scene))),
            |ctx, a| {
                if ctx.store.get_scene(&a.scene)?.is_none() {
                    return Err(TroupeError::not_found(format!("no scene `{}`", a.scene)));
                }
                let seq = a.seq.unwrap_or(ctx.store.list_shots(&a.scene)?.len() as i64 + 1);
                let id = format!("sh_{}", uuid::Uuid::new_v4().simple());
                let doc = json!({"id": id, "scene_id": a.scene, "seq": seq, "prompt": a.prompt, "duration": a.duration.unwrap_or(5), "state": "draft"});
                ctx.store.upsert_shot(&doc)?;
                Ok(Outcome::with_data(format!("shot {id} added"), doc))
            },
        )?;

    Ok(())
}

/// A helper used by the series pipeline: the next sequence number for an episode.
pub fn next_scene_seq(ctx: &Ctx, episode: &str) -> Result<i64> {
    Ok(ctx.store.list_scenes(episode)?.len() as i64 + 1)
}
