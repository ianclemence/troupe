//! User hook formats and recommendations.
//!
//! The ten built-in hook formats ship in `hook_formats.rs`. A person can add
//! their own formats (saved as JSON under `TROUPE_HOME/hooks/<id>.json`) and
//! ask for recommendations based on what they are working on (product, topic,
//! audience, project brief, assets): pure keyword scoring, no model call, no
//! spend.

use serde_json::{json, Value};
use troupe_core::{Ctx, Result, TroupeError};

use crate::hook_formats;

/// The shape of a user format, saved under TROUPE_HOME/hooks/<id>.json.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UserHookFormat {
    pub id: String,
    pub name: String,
    /// Template with `[Slots]` in brackets.
    pub template: String,
    /// Slot names in order (derived from the template when omitted).
    pub fields: Vec<String>,
    pub description: String,
    pub examples: Vec<String>,
    pub first_beat: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// What kind of content it suits: ugc, review, product, story, drama, howto, ...
    #[serde(default)]
    pub use_for: Vec<String>,
}

fn dir(ctx: &Ctx) -> std::path::PathBuf {
    ctx.paths.root.join("hooks")
}

pub fn validate_user_format(f: &UserHookFormat) -> std::result::Result<(), String> {
    let id_ok = !f.id.is_empty() && f.id.len() <= 64 && f.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !id_ok {
        return Err("format id must be lowercase letters, digits and hyphens (max 64 chars)".into());
    }
    if f.name.trim().is_empty() {
        return Err("format needs a name".into());
    }
    if f.template.trim().is_empty() {
        return Err("format needs a template".into());
    }
    if slot_names(&f.template).is_empty() {
        return Err("template needs at least one [Slot] in brackets".into());
    }
    if hook_formats::find(&f.id).is_some() {
        return Err(format!("`{}` is a built-in format id; pick a new id", f.id));
    }
    Ok(())
}

/// The `[Slot]` names in a template, in order.
pub fn slot_names(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('[') {
        let after = &rest[start + 1..];
        let Some(end) = after.find(']') else { break };
        let name = after[..end].trim();
        if !name.is_empty() && !out.iter().any(|x| x == name) {
            out.push(name.to_string());
        }
        rest = &after[end + 1..];
    }
    out
}

pub fn list_user(ctx: &Ctx) -> Vec<UserHookFormat> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir(ctx)) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&p) {
                if let Ok(mut f) = serde_json::from_str::<UserHookFormat>(&text) {
                    if f.fields.is_empty() {
                        f.fields = slot_names(&f.template);
                    }
                    out.push(f);
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Built-ins (with `source: "builtin"`) followed by the user's own formats
/// (`source: "user"`), all in the same JSON shape.
pub fn all_json(ctx: &Ctx) -> Vec<Value> {
    let mut out: Vec<Value> = hook_formats::formats_json()
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut v| {
            v["source"] = json!("builtin");
            v
        })
        .collect();
    for f in list_user(ctx) {
        out.push(json!({
            "id": f.id, "name": f.name, "template": f.template, "fields": f.fields,
            "description": f.description, "examples": f.examples, "first_beat": f.first_beat,
            "tags": f.tags, "use_for": f.use_for, "source": "user",
            "benchmark": null,
        }));
    }
    out
}

pub fn get_json(ctx: &Ctx, id: &str) -> Option<Value> {
    all_json(ctx).into_iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id))
}

/// Save a user format. Built-in ids and existing user ids are refused so a
/// person never silently overwrites something; delete first to replace.
pub fn save_user(ctx: &Ctx, f: &UserHookFormat) -> Result<UserHookFormat> {
    validate_user_format(f).map_err(TroupeError::invalid)?;
    let d = dir(ctx);
    std::fs::create_dir_all(&d).map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", d.display())))?;
    let path = d.join(format!("{}.json", f.id));
    if path.exists() {
        return Err(TroupeError::conflict(format!("a hook format `{}` already exists; remove it first", f.id)));
    }
    let mut f = f.clone();
    if f.fields.is_empty() {
        f.fields = slot_names(&f.template);
    }
    std::fs::write(&path, serde_json::to_string_pretty(&f).unwrap_or_default()).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", path.display())))?;
    Ok(f)
}

pub fn delete_user(ctx: &Ctx, id: &str) -> Result<()> {
    if hook_formats::find(id).is_some() {
        return Err(TroupeError::invalid(format!("`{id}` is a built-in hook format and cannot be removed")));
    }
    let path = dir(ctx).join(format!("{id}.json"));
    if !path.exists() {
        return Err(TroupeError::not_found(format!("no user hook format `{id}`")));
    }
    std::fs::remove_file(&path).map_err(|e| TroupeError::internal(format!("cannot remove {}: {e}", path.display())))?;
    Ok(())
}

/// Fill a format (built-in or user) with values; missing slots stay bracketed.
pub fn fill_any(ctx: &Ctx, id: &str, values: &serde_json::Map<String, Value>) -> Result<(String, Value)> {
    if let Some(f) = hook_formats::find(id) {
        return Ok((hook_formats::fill(f, values).clone(), json!({"first_beat": f.first_beat})));
    }
    let f = list_user(ctx).into_iter().find(|f| f.id == id).ok_or_else(|| TroupeError::not_found(format!("no hook format `{id}`")))?;
    let mut out = f.template.clone();
    for field in &f.fields {
        if let Some(v) = values.get(field).and_then(Value::as_str) {
            out = out.replace(&format!("[{field}]"), v);
        }
    }
    Ok((out, json!({"first_beat": f.first_beat})))
}

/// Words in a built-in format's text that make it a fit for a content kind.
const KIND_WORDS: &[(&str, &[&str])] = &[
    ("ugc", &["tiktok", "ugc", "testimonial", "video", "reel"]),
    ("beauty", &["skincare", "hair", "beauty", "makeup", "glow"]),
    ("book", &["book", "reading", "novel"]),
    ("howto", &["how to", "how-to", "step", "guide"]),
    ("product", &["product", "price", "buying", "item", "haul"]),
    ("drama", &["secret", "story", "twist", "nobody"]),
    ("fitness", &["workout", "gym", "diet"]),
    ("food", &["recipe", "food", "coffee", "kitchen"]),
];

fn word_set(s: &str) -> std::collections::BTreeSet<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .map(str::to_string)
        .collect()
}

fn count_hits(f: &Value, words: &std::collections::BTreeSet<String>) -> f64 {
    let mut hay = String::new();
    for k in ["name", "template", "description", "first_beat"] {
        hay.push_str(f.get(k).and_then(Value::as_str).unwrap_or(""));
        hay.push(' ');
    }
    for k in ["tags", "use_for"] {
        if let Some(a) = f.get(k).and_then(Value::as_array) {
            for t in a {
                if let Some(t) = t.as_str() {
                    hay.push_str(t);
                    hay.push(' ');
                }
            }
        }
    }
    let hw = word_set(&hay);
    let overlap = words.iter().filter(|w| hw.contains(*w)).count() as f64;
    let stem = words.iter().filter(|w| w.len() > 4 && hw.iter().any(|h| h.starts_with(w.as_str()) || w.starts_with(h.as_str()))).count() as f64;
    overlap * 2.0 + stem
}

/// Content kinds inferred from the brief text.
fn inferred_kinds(text: &str) -> Vec<&'static str> {
    let t = text.to_lowercase();
    let mut kinds = Vec::new();
    let mut add = |k: &'static str, pats: &[&str]| {
        if pats.iter().any(|p| t.contains(p)) {
            kinds.push(k);
        }
    };
    add("ugc", &["ugc", "testimonial", "review", "try-on", "unboxing", "tiktok", "reel", "shorts"]);
    add("beauty", &["hair", "skincare", "skin", "serum", "makeup", "beauty", "glow", "oil", "cream", "cosmetic"]);
    add("book", &["book", "reading", "novel", "booktok", "author", "kindle", "romance", "mystery", "thriller"]);
    add("tech", &["app", "software", "gadget", "phone", "tech", "device", "tool", "saas"]);
    add("drama", &["drama", "series", "episode", "story", "microdrama", "secret", "betrayal", "revenge", "love"]);
    add("howto", &["how to", "how-to", "tutorial", "guide", "tips", "hack", "routine"]);
    add("product", &["product", "brand", "launch", "sale", "shop", "store", "ad", "campaign"]);
    add("fitness", &["fitness", "workout", "gym", "diet", "weight", "run"]);
    add("food", &["food", "recipe", "cook", "restaurant", "coffee", "drink", "kitchen"]);
    kinds
}

/// Recommend hook formats from a short description of the work (product,
/// topic, audience, project brief, or all of them). Deterministic scoring:
/// words shared with the format plus its `use_for`/tags; built-ins carry a
/// small nudge from their observed reach multiple. No model call.
pub fn recommend(ctx: &Ctx, about: &str, limit: usize) -> Vec<Value> {
    let words = word_set(about);
    let kinds = inferred_kinds(about);
    let all = all_json(ctx);
    let mut scored: Vec<(f64, Value, Vec<String>)> = all
        .into_iter()
        .map(|f| {
            let mut score = count_hits(&f, &words);
            let mut why: Vec<String> = Vec::new();
            let tags: Vec<String> = f.get("tags").and_then(Value::as_array).or_else(|| f.get("use_for").and_then(Value::as_array)).map(|a| a.iter().filter_map(Value::as_str).map(|s| s.to_string()).collect()).unwrap_or_default();
            let body = format!("{} {} {}", f.get("name").and_then(Value::as_str).unwrap_or(""), f.get("description").and_then(Value::as_str).unwrap_or(""), f.get("first_beat").and_then(Value::as_str).unwrap_or("")).to_lowercase();
            let k_hits: Vec<&str> = kinds.iter().filter(|k| tags.iter().any(|t| t == *k) || KIND_WORDS.iter().any(|(kk, words)| kk == *k && words.iter().any(|w| body.contains(w)))).copied().collect();
            if !k_hits.is_empty() {
                score += 2.0 * k_hits.len() as f64;
                why.push(format!("suits: {}", k_hits.join(", ")));
            }
            if f.get("source").and_then(Value::as_str) == Some("builtin") {
                // Small tie-breaker from the observed reach multiple (e.g. "11x").
                if let Some(m) = f.pointer("/benchmark/reach_multiple").and_then(Value::as_str).and_then(|s| s.trim_end_matches('x').parse::<f64>().ok()) {
                    score += (m.max(1.0)).ln() * 0.1;
                }
            }
            if why.is_empty() {
                if score > 1.0 {
                    why.push(format!("matches words in your brief ({} hit{})", score.round() as i64, if (score.round() as i64) == 1 { "" } else { "s" }));
                } else {
                    why.push("a reliable opener for any topic".into());
                }
            }
            (score, f, why)
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored
        .into_iter()
        .take(limit.clamp(1, 20))
        .map(|(score, mut f, why)| {
            f["score"] = json!((score * 100.0).round() / 100.0);
            f["why"] = json!(why);
            f
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use troupe_core::{Paths, Settings, Store};

    fn ctx(dir: &std::path::Path) -> Ctx {
        Ctx::new(Arc::new(Store::open_in_memory().unwrap()), Arc::new(Paths::rooted(dir)), Arc::new(Settings::default()), troupe_core::Actor::human(troupe_core::Surface::Cli), troupe_core::Surface::Cli)
    }

    #[test]
    fn slots_are_read_from_the_template_in_order() {
        assert_eq!(slot_names("I tried [Product] for [Days] days and [Result]"), vec!["Product", "Days", "Result"]);
        assert!(slot_names("no slots here").is_empty());
        assert_eq!(slot_names("[A] and [A] again"), vec!["A"]);
    }

    #[test]
    fn user_formats_round_trip_and_protect_builtins() {
        let d = tempfile::tempdir().unwrap();
        let c = ctx(d.path());
        let f = UserHookFormat { id: "unpopular-opinion".into(), name: "Unpopular opinion".into(), template: "Unpopular opinion: [Opinion]. Here's why.".into(), fields: vec![], description: "A contrarian take".into(), examples: vec!["Unpopular opinion: book quotes are lazy.".into()], first_beat: "Straight to camera, no intro".into(), tags: vec!["opinion".into()], use_for: vec!["book".into(), "ugc".into()] };
        let saved = save_user(&c, &f).unwrap();
        assert_eq!(saved.fields, vec!["Opinion"]);
        assert!(save_user(&c, &f).is_err(), "saving twice must not overwrite");
        let all = all_json(&c);
        assert_eq!(all.len(), 11);
        let (hook, _) = fill_any(&c, "unpopular-opinion", &json!({"Opinion": "book quotes are lazy"}).as_object().unwrap().clone()).unwrap();
        assert_eq!(hook, "Unpopular opinion: book quotes are lazy. Here's why.");
        let builtin = UserHookFormat { id: "pov-relatable".into(), ..f.clone() };
        assert!(save_user(&c, &builtin).is_err(), "built-in ids are protected");
        assert!(delete_user(&c, "pov-relatable").is_err());
        delete_user(&c, "unpopular-opinion").unwrap();
        assert_eq!(all_json(&c).len(), 10);
    }

    #[test]
    fn recommendations_follow_the_brief() {
        let d = tempfile::tempdir().unwrap();
        let c = ctx(d.path());
        let book = recommend(&c, "booktok review of a mystery novel for readers", 3);
        assert_eq!(book.len(), 3);
        let ids: Vec<&str> = book.iter().filter_map(|f| f["id"].as_str()).collect();
        assert!(ids.iter().any(|i| i.contains("before-after") || i.contains("ranking") || i.contains("did-this") || i.contains("if-you") || i.contains("nobody") || i.contains("pov")), "got {ids:?}");
        let hair = recommend(&c, "hair oil ugc testimonial for dry frizzy hair", 3);
        assert_eq!(hair.len(), 3);
        assert!(hair.iter().all(|f| f["why"].as_array().map(|a| !a.is_empty()).unwrap_or(false)), "every recommendation says why: {hair:?}");
        // A user format that suits the brief is recommended too.
        let f = UserHookFormat { id: "booktok-hot-take".into(), name: "BookTok hot take".into(), template: "Hot take: [Take]".into(), fields: vec![], description: "".into(), examples: vec![], first_beat: "".into(), tags: vec!["booktok".into()], use_for: vec!["book".into()] };
        save_user(&c, &f).unwrap();
        let rec = recommend(&c, "booktok review of a novel", 20);
        assert!(rec.iter().any(|x| x["id"] == "booktok-hot-take"), "a fitting user format must be recommended");
    }
}
