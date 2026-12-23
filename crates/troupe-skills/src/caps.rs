//! The skills.* capabilities: list, search, get.

use serde::Deserialize;
use serde_json::json;
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

use crate::{self as skills, summary};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Empty {}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NameArgs {
    /// Skill name, e.g. `ugc-reel`.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchArgs {
    /// Free text matched against name, description and body.
    pub query: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FillArgs {
    /// Hook format id, e.g. `pov-relatable`.
    pub format: String,
    /// Slot values keyed by field name, e.g. {"Relatable Situation": "you got a raise"}.
    pub values: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddHookArgs {
    /// Format id (lowercase letters, digits and hyphens). Built-in ids are refused.
    pub id: String,
    /// Display name, e.g. "Unpopular opinion".
    pub name: String,
    /// Template with [Slots] in brackets, e.g. "Unpopular opinion: [Opinion]. Here's why.".
    pub template: String,
    /// What the format does, one line.
    #[serde(default)]
    pub description: String,
    /// Example hook lines using the format.
    #[serde(default)]
    pub examples: Vec<String>,
    /// What the first 1-2 seconds of the video show.
    #[serde(default)]
    pub first_beat: String,
    /// Tags for discovery.
    #[serde(default)]
    pub tags: Vec<String>,
    /// What it suits: ugc, product, story, drama, howto, book, beauty, ...
    #[serde(default)]
    pub use_for: Vec<String>,
}
impl AddHookArgs {
    fn to_format(&self) -> crate::hooks_store::UserHookFormat {
        crate::hooks_store::UserHookFormat {
            id: self.id.trim().to_string(),
            name: self.name.trim().to_string(),
            template: self.template.trim().to_string(),
            fields: crate::hooks_store::slot_names(&self.template),
            description: self.description.trim().to_string(),
            examples: self.examples.clone(),
            first_beat: self.first_beat.trim().to_string(),
            tags: self.tags.clone(),
            use_for: self.use_for.clone(),
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HookIdArgs {
    /// Format id.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RecommendArgs {
    /// What you are working on: product, topic, audience or a brief.
    pub about: String,
    /// How many to recommend (default 3, max 20).
    pub limit: Option<u32>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<Empty>("skills.list", "List the built-in and user skills")
        .description("Lists every skill troupe knows: the built-in ones that ship in the binary and any user skill under <home>/skills/<name>/SKILL.md, with its description and when to use it.")
        .group("skills")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(|_, _| Ok(Plan::new("List skills")), |ctx, _| Ok(list_outcome(ctx)))?;

    registry
        .define::<NameArgs>("skills.get", "Read one skill's instructions")
        .description("Returns the full Markdown body of a skill by name: what it does, which capabilities it uses, and the workflow.")
        .group("skills")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("Read skill `{}`", a.name))),
            |ctx, a| {
                let skill = skills::list(ctx)
                    .into_iter()
                    .find(|s| s.name == a.name)
                    .ok_or_else(|| TroupeError::not_found(format!("no skill `{}`", a.name)))?;
                Ok(Outcome::with_data(format!("skill {}", skill.name), json!({
                    "name": skill.name,
                    "description": skill.description,
                    "source": skill.source,
                    "argument_hint": skill.argument_hint,
                    "body": skill.body,
                })))
            },
        )?;

    registry
        .define::<SearchArgs>("skills.search", "Search skills")
        .description("Finds the skills relevant to a request by matching its words against each skill's name, description and body. Returns names and descriptions.")
        .group("skills")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("Search skills for `{}`", a.query))),
            |ctx, a| {
                let found = skills::search(ctx, &a.query);
                Ok(Outcome::with_data(format!("{} skill(s)", found.len()), json!({
                    "skills": found.iter().map(summary).collect::<Vec<_>>(),
                })))
            },
        )?;

    registry
        .define::<Empty>("hooks.formats", "List the built-in viral hook formats")
        .description("The ten built-in hook formats (POV, Before/After, Day N, Why Do People, Ranking by Tier, I Did This, If You Know This, Nobody Tells You, How To, Item Under Price), each with its template, examples, first visual beat and the observed reach benchmark.")
        .group("hooks")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List hook formats")),
            |ctx, _| {
                let all = crate::hooks_store::all_json(ctx);
                let n = all.len();
                Ok(Outcome::with_data(format!("{n} hook formats"), json!({"formats": all})))
            },
        )?;

    registry
        .define::<FillArgs>("hooks.fill", "Fill a hook format into a hook line")
        .description("Fills the slots of a built-in hook format with the supplied values and returns the hook line, ready to be the opening of a reel.")
        .group("hooks")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("Fill hook format `{}`", a.format))),
            |ctx, a| {
                let values = a.values.clone().unwrap_or_default();
                let (line, extra) = crate::hooks_store::fill_any(ctx, &a.format, &values)?;
                if let Some(f) = crate::hook_formats::find(&a.format) {
                    return Ok(Outcome::with_data(line.clone(), json!({"id": f.id, "hook": line, "first_beat": f.first_beat})));
                }
                Ok(Outcome::with_data(line.clone(), json!({"id": a.format, "hook": line, "first_beat": extra.get("first_beat")})))
            },
        )?;

    registry
        .define::<AddHookArgs>("hooks.add", "Add a hook format of your own")
        .description("Validates and saves a custom hook format under TROUPE_HOME/hooks/<id>.json so hooks.formats, hooks.fill and the Hook formats page list it next to the built-ins. Use [Slots] in the template; built-in ids are protected. Free, local, no approval needed.")
        .group("hooks")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| {
                crate::hooks_store::validate_user_format(&a.to_format()).map_err(TroupeError::invalid)?;
                Ok(Plan::new(format!("Save hook format `{}` ({})", a.id, a.name)))
            },
            |ctx, a| {
                let f = crate::hooks_store::save_user(ctx, &a.to_format())?;
                Ok(Outcome::with_data(format!("hook format `{}` saved", f.id), json!({"id": f.id, "name": f.name, "template": f.template, "fields": f.fields})))
            },
        )?;

    registry
        .define::<HookIdArgs>("hooks.remove", "Remove a hook format of your own")
        .description("Deletes a user hook format from TROUPE_HOME/hooks. Built-in formats cannot be removed.")
        .group("hooks")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Remove hook format `{}`", a.id))),
            |ctx, a| {
                crate::hooks_store::delete_user(ctx, &a.id)?;
                Ok(Outcome::with_data(format!("hook format `{}` removed", a.id), json!({"id": a.id})))
            },
        )?;

    registry
        .define::<RecommendArgs>("hooks.recommend", "Recommend hook formats for what you are working on")
        .description("Scores every hook format (built-ins and your own) against a description of the work — product, topic, audience, or a project brief — and returns the best fits with the reason each was picked. Deterministic, free, no model call.")
        .group("hooks")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Recommend hook formats")),
            |ctx, a| {
                let list = crate::hooks_store::recommend(ctx, &a.about, a.limit.unwrap_or(3) as usize);
                Ok(Outcome::with_data(format!("{} hook format(s) recommended", list.len()), json!({"about": a.about, "formats": list})))
            },
        )?;

    Ok(())
}

fn list_outcome(ctx: &Ctx) -> Outcome {
    let all = skills::list(ctx);
    Outcome::with_data(format!("{} skill(s)", all.len()), json!({
        "skills": all.iter().map(summary).collect::<Vec<_>>(),
    }))
}
