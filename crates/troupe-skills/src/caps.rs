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
            |_, _| Ok(Outcome::with_data("10 hook formats", json!({"formats": crate::hook_formats::formats_json()}))),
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
            |_, a| {
                let f = crate::hook_formats::find(&a.format).ok_or_else(|| TroupeError::not_found(format!("no hook format `{}`", a.format)))?;
                let values = a.values.clone().unwrap_or_default();
                let line = crate::hook_formats::fill(f, &values);
                Ok(Outcome::with_data(line.clone(), json!({"id": f.id, "hook": line, "first_beat": f.first_beat})))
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
