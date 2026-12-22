//! Prompt templates: reusable, tagged shot prompts in the house six-part
//! phone-video format (camera, setting, creator, script, imperfections,
//! audio). The built-in library covers UGC ads, microdrama beats and
//! character sheets; users add their own under
//! `TROUPE_HOME/templates/<id>.json` (or with `template.add`).
//!
//! A template is data, not code: adding one never needs a release.
//! `template.list` filters by category or tag; `template.get` returns one;
//! `template.add` validates and saves a new one.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

const BUILTIN: &[(&str, &str)] = &[
    ("ugc-hair-oil-chinese-bedroom", include_str!("../templates/ugc-hair-oil-chinese-bedroom.json")),
    ("ugc-hair-oil-indian-bedroom", include_str!("../templates/ugc-hair-oil-indian-bedroom.json")),
    ("character-sheet-booktok-margo", include_str!("../templates/character-sheet-booktok-margo.json")),
    ("microdrama-reaction-shot", include_str!("../templates/microdrama-reaction-shot.json")),
];

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListArgs {
    /// Filter by category (e.g. `ugc`, `microdrama`, `character-sheet`, `product`).
    pub category: Option<String>,
    /// Filter by tag (exact, case-insensitive).
    pub tag: Option<String>,
    /// Search in name, description and tags.
    pub query: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IdArgs {
    /// Template id.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddArgs {
    /// Template id (lowercase letters, digits and hyphens). Overwrites a user template of the same id; built-in ids cannot be overwritten.
    pub id: String,
    /// Display name.
    pub name: String,
    /// One-line description of what the template is for.
    pub description: String,
    /// Category: `ugc`, `product`, `microdrama`, `character-sheet`, `thumbnail` or `other`.
    pub category: Option<String>,
    /// Tags for discovery.
    pub tags: Option<Vec<String>>,
    /// The prompt body (six parts in order: camera, setting, creator, script, imperfections, audio).
    pub prompt: String,
    /// Optional negative prompt / avoid line.
    pub negative: Option<String>,
}

fn validate_id(id: &str) -> Result<()> {
    let ok = !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(TroupeError::invalid("template id must be lowercase letters, digits and hyphens (max 64 chars)"))
    }
}

fn parse_template(text: &str, source: &str) -> Option<Value> {
    let mut v: Value = serde_json::from_str(text).ok()?;
    let obj = v.as_object_mut()?;
    if obj.get("id").and_then(Value::as_str).unwrap_or("").is_empty() || obj.get("prompt").and_then(Value::as_str).unwrap_or("").is_empty() {
        return None;
    }
    obj.insert("source".into(), json!(source));
    Some(v)
}

fn builtin_templates() -> Vec<Value> {
    BUILTIN.iter().filter_map(|(_, text)| parse_template(text, "builtin")).collect()
}

fn user_dir(ctx: &Ctx) -> std::path::PathBuf {
    ctx.paths.root.join("templates")
}

fn user_templates(ctx: &Ctx) -> Vec<Value> {
    let mut out = Vec::new();
    let dir = user_dir(ctx);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Some(t) = parse_template(&text, "user") {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// Every template: user templates first (a user id shadows a built-in of the
/// same id), then the built-ins.
pub fn all(ctx: &Ctx) -> Vec<Value> {
    let mut out = user_templates(ctx);
    let shadowed: Vec<String> = out.iter().filter_map(|t| t["id"].as_str().map(str::to_string)).collect();
    for t in builtin_templates() {
        let id = t["id"].as_str().unwrap_or("").to_string();
        if !shadowed.contains(&id) {
            out.push(t);
        }
    }
    out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    out
}

pub fn find(ctx: &Ctx, id: &str) -> Option<Value> {
    all(ctx).into_iter().find(|t| t["id"].as_str() == Some(id))
}

/// Save a user template. Built-in ids are refused so the shipped library
/// cannot be edited by accident; use a new id or a new tag/category.
pub fn add(ctx: &Ctx, a: &AddArgs) -> Result<Value> {
    validate_id(&a.id)?;
    if BUILTIN.iter().any(|(id, _)| *id == a.id) {
        return Err(TroupeError::invalid(format!("template `{}` is a built-in id; pick a new id", a.id)));
    }
    if a.name.trim().is_empty() || a.description.trim().is_empty() || a.prompt.trim().is_empty() {
        return Err(TroupeError::invalid("template needs a name, a description and a prompt"));
    }
    let category = a.category.clone().unwrap_or_else(|| "other".into());
    if !matches!(category.as_str(), "ugc" | "product" | "microdrama" | "character-sheet" | "thumbnail" | "other") {
        return Err(TroupeError::invalid("category must be ugc, product, microdrama, character-sheet, thumbnail or other"));
    }
    let mut tags: Vec<String> = a.tags.clone().unwrap_or_default().into_iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
    tags.sort();
    tags.dedup();
    let t = json!({
        "id": a.id,
        "name": a.name,
        "description": a.description,
        "category": category,
        "tags": tags,
        "prompt": a.prompt,
        "negative": a.negative,
        "source": "user",
        "created_at": troupe_core::now(),
    });
    let dir = user_dir(ctx);
    std::fs::create_dir_all(&dir).map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", dir.display())))?;
    let path = dir.join(format!("{}.json", a.id));
    std::fs::write(&path, serde_json::to_string_pretty(&t).unwrap_or_default()).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", path.display())))?;
    Ok(t)
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<ListArgs>("template.list", "List prompt templates")
        .description("Lists reusable prompt templates (built-in plus your own under TROUPE_HOME/templates), filtered by category, tag or a text query. Built-ins cover the UGC hair-oil examples, a BookTok character sheet and microdrama beats.")
        .group("templates")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List prompt templates")),
            |ctx, a| {
                let q = a.query.as_ref().map(|s| s.to_lowercase());
                let tag = a.tag.as_ref().map(|s| s.to_lowercase());
                let list: Vec<Value> = all(ctx)
                    .into_iter()
                    .filter(|t| a.category.as_ref().map(|c| t["category"].as_str() == Some(c.as_str())).unwrap_or(true))
                    .filter(|t| tag.as_ref().map(|tag| t["tags"].as_array().map(|arr| arr.iter().any(|x| x.as_str() == Some(tag.as_str()))).unwrap_or(false)).unwrap_or(true))
                    .filter(|t| q.as_ref().map(|q| {
                        let hay = format!("{} {} {}", t["name"].as_str().unwrap_or(""), t["description"].as_str().unwrap_or(""), t["tags"].to_string()).to_lowercase();
                        hay.contains(q.as_str())
                    }).unwrap_or(true))
                    .map(|t| json!({"id": t["id"], "name": t["name"], "description": t["description"], "category": t["category"], "tags": t["tags"], "source": t["source"]}))
                    .collect();
                Ok(Outcome::with_data(format!("{} template(s)", list.len()), json!({"templates": list})))
            },
        )?;

    registry
        .define::<IdArgs>("template.get", "Get a prompt template")
        .description("Returns one template in full: the prompt, the negative prompt, category, tags and source.")
        .group("templates")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("Get template `{}`", a.id))),
            |ctx, a| {
                let t = find(ctx, &a.id).ok_or_else(|| TroupeError::not_found(format!("no template `{}`", a.id)))?;
                Ok(Outcome::with_data(format!("template `{}`", a.id), t))
            },
        )?;

    registry
        .define::<AddArgs>("template.add", "Add a prompt template")
        .description("Validates and saves a user prompt template under TROUPE_HOME/templates/<id>.json so template.list/template.get find it next to the built-ins. Built-in ids cannot be overwritten.")
        .group("templates")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| {
                validate_id(&a.id)?;
                Ok(Plan::new(format!("Save template `{}` ({})", a.id, a.category.clone().unwrap_or_else(|| "other".into()))))
            },
            |ctx, a| {
                let t = add(ctx, a)?;
                Ok(Outcome::with_data(format!("template `{}` saved", a.id), t))
            },
        )?;

    Ok(())
}
