//! Personas: the recurring AI influencer.
//!
//! A persona owns an identity (reference images), a voice (model + voice id),
//! a brand kit (palette, type, tone) and free-form meta. Identity references
//! are what make the same face come back in every new image and video, the way
//! Higgsfield's Soul ID does; a persona is the troupe equivalent.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PersonaArgs {
    /// The persona id. Created on first use when absent.
    pub id: Option<String>,
    /// Display name.
    pub name: Option<String>,
    /// Social handle, e.g. `@maya.makes`.
    pub handle: Option<String>,
    /// Lifecycle: `draft` or `active`.
    pub status: Option<String>,
    /// Identity: `{ reference_images: [url...] }`.
    pub identity: Option<Value>,
    /// Voice: `{ model, voice, instructions }`.
    pub voice: Option<Value>,
    /// Brand kit: `{ palette, type, tone, ... }`.
    pub brand_kit: Option<Value>,
    /// Free-form metadata.
    pub meta: Option<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PersonaIdArgs {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PersonaListArgs {
    /// Optional status filter.
    pub status: Option<String>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<PersonaArgs>("persona.set", "Create or update a persona")
        .description("Creates or updates an influencer persona: identity references, voice, brand kit. A persona is the consistent character every asset is generated for.")
        .group("persona")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(plan_set, apply_set)?;

    registry
        .define::<PersonaIdArgs>("persona.get", "Read a persona")
        .description("Returns one persona by id.")
        .group("persona")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_get, apply_get)?;

    registry
        .define::<PersonaListArgs>("persona.list", "List personas")
        .description("Lists every persona, optionally filtered by status.")
        .group("persona")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(plan_list, apply_list)?;

    registry
        .define::<PersonaIdArgs>("persona.delete", "Delete a persona")
        .description("Deletes a persona. Generated assets are kept but lose their persona link.")
        .group("persona")
        .tier(Tier::Destructive)
        .effect(Effect::Data)
        .agent_safe()
        .handlers(plan_delete, apply_delete)?;

    Ok(())
}

fn plan_set(ctx: &Ctx, a: &PersonaArgs) -> Result<Plan> {
    let id = a.id.clone().unwrap_or_else(|| "new".into());
    let exists = ctx.store.get_persona(&id).ok().flatten().is_some();
    Ok(Plan::new(format!("{} persona {}", if exists { "Update" } else { "Create" }, id))
        .step("Merge the supplied fields into the stored persona")
        .data(json!({"id": id, "exists": exists})))
}

fn apply_set(ctx: &Ctx, a: &PersonaArgs) -> Result<Outcome> {
    let id = a.id.clone().unwrap_or_else(|| format!("persona_{}", uuid::Uuid::new_v4().simple()));
    let mut current = ctx.store.get_persona(&id)?.unwrap_or_else(|| {
        json!({"id": id, "name": "unnamed", "status": "draft", "identity": {}, "voice": {}, "brand_kit": {}, "meta": {}})
    });
    for (key, value) in [
        ("name", a.name.as_ref().map(|s| json!(s))),
        ("handle", a.handle.as_ref().map(|s| json!(s))),
        ("status", a.status.as_ref().map(|s| json!(s))),
        ("identity", a.identity.clone()),
        ("voice", a.voice.clone()),
        ("brand_kit", a.brand_kit.clone()),
        ("meta", a.meta.clone()),
    ] {
        if let Some(v) = value {
            current[key] = v;
        }
    }
    current["id"] = json!(id);
    ctx.store.upsert_persona(&id, &current)?;
    Ok(Outcome::with_data(format!("persona {id} saved"), current))
}

fn plan_get(_: &Ctx, a: &PersonaIdArgs) -> Result<Plan> {
    Ok(Plan::new(format!("Read persona {}", a.id)))
}

fn apply_get(ctx: &Ctx, a: &PersonaIdArgs) -> Result<Outcome> {
    let p = ctx
        .store
        .get_persona(&a.id)?
        .ok_or_else(|| TroupeError::not_found(format!("no persona `{}`", a.id)))?;
    Ok(Outcome::with_data(format!("persona {}", a.id), p))
}

fn plan_list(_: &Ctx, _: &PersonaListArgs) -> Result<Plan> {
    Ok(Plan::new("List personas"))
}

fn apply_list(ctx: &Ctx, a: &PersonaListArgs) -> Result<Outcome> {
    let mut list = ctx.store.list_personas()?;
    if let Some(status) = &a.status {
        list.retain(|p| p.get("status").and_then(Value::as_str) == Some(status.as_str()));
    }
    Ok(Outcome::with_data(format!("{} persona(s)", list.len()), json!({"personas": list})))
}

fn plan_delete(_: &Ctx, a: &PersonaIdArgs) -> Result<Plan> {
    Ok(Plan::new(format!("Delete persona {}", a.id))
        .step("The persona row is removed")
        .step("Generated assets are kept, with their persona link cleared")
        .destructive())
}

fn apply_delete(ctx: &Ctx, a: &PersonaIdArgs) -> Result<Outcome> {
    if ctx.store.get_persona(&a.id)?.is_none() {
        return Err(TroupeError::not_found(format!("no persona `{}`", a.id)));
    }
    ctx.store.delete_persona(&a.id)?;
    Ok(Outcome::with_data(format!("persona {} deleted", a.id), json!({"id": a.id})))
}
