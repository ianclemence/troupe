//! troupe-packs: the character-agnostic mini studio.
//!
//! Three decoupled layers:
//! - **character packs** (`characters/<id>/character.json` + `refs/`): who the
//!   creator is and where they are seen;
//! - **content packs** (`content/<character>/<clip>.json`): what is said, in
//!   beats that name a `character_id`, a `look_id` and a `promo_feature`;
//! - **the shared engine** in this crate: identity resolution, the config-driven
//!   provider router, beat assembly, QA and the cost ledger.
//!
//! Nothing in code names a creator: Margo is only the first pack shipped under
//! `characters/margo`. Onboarding another creator is a folder + JSON + refs.

pub mod assemble;
pub mod beatapi;
pub mod caps;
pub mod cost;
pub mod identity;
pub mod models;
pub mod pack;
pub mod qa;
pub mod render;
pub mod router;
pub mod templates;

use troupe_core::{Registry, Result};

/// Register every cast, script and beat capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    caps::register(registry)?;
    templates::register(registry)
}

/// Seed the built-in character packs, scripts and config into the troupe home
/// if they are not there yet. Safe to call on every start: existing files are
/// never overwritten.
pub fn seed(ctx: &troupe_core::Ctx) -> Result<usize> {
    let n = pack::seed_builtins(&ctx.paths.root)?;
    let _ = character_personas(ctx);
    Ok(n)
}

/// Convert a character pack into the persona row shape so one list shows
/// packs and Elements together. Reference paths are made absolute so the
/// media layer can read them from any working directory.
pub fn pack_as_persona(ctx: &troupe_core::Ctx, c: &models::Character) -> serde_json::Value {
    let abs = |rel: &str| pack::ref_path(ctx, &c.id, rel).display().to_string();
    let title = |s: &str| {
        let mut ch = s.chars();
        match ch.next() {
            Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
            None => String::new(),
        }
    };
    let mut refs: Vec<String> = Vec::new();
    let mut push = |rel: Option<&str>| {
        if let Some(r) = rel {
            // Only keep references whose file exists.
            let p = pack::ref_path(ctx, &c.id, r);
            if p.is_file() {
                refs.push(p.display().to_string());
            }
        }
    };
    push(c.references.get("hero_scene").and_then(serde_json::Value::as_str));
    push(c.references.get("face_lock").and_then(serde_json::Value::as_str));
    for l in c.looks.values() {
        push(l.get("image").and_then(serde_json::Value::as_str));
    }
    if let Some(ex) = c.references.get("expressions").and_then(serde_json::Value::as_object) {
        for v in ex.values() {
            push(v.as_str());
        }
    }
    let looks: Vec<serde_json::Value> = c
        .looks
        .iter()
        .map(|(k, v)| serde_json::json!({"id": k, "image": v.get("image").and_then(serde_json::Value::as_str).map(&abs), "fragment": v.get("prompt_fragment").and_then(serde_json::Value::as_str)}))
        .collect();
    let voice_id = c.voice_profile.get("voice_id").or_else(|| c.voice_profile.get("voice")).and_then(serde_json::Value::as_str).unwrap_or("");
    let tts_model = c.generation_defaults.get("tts_model").and_then(serde_json::Value::as_str).unwrap_or("");
    let voice = if troupe_media::models::is_provider_voice(voice_id) { serde_json::json!(voice_id) } else { serde_json::Value::Null };
    serde_json::json!({
        "id": c.id,
        "name": c.display_name,
        "handle": format!("@{}", c.id),
        "status": "active",
        "identity": {
            "reference_images": refs,
            "face": c.identity_blocks.get("face"),
            "accessories": c.identity_blocks.get("accessories"),
            "texture": c.identity_blocks.get("texture"),
            "scene": c.scene.get("hero"),
            "camera": c.scene.get("camera"),
            "negative_prompt": c.negative_prompt,
            "looks": looks,
            "pack": true,
        },
        "voice": {"model": if tts_model.is_empty() { serde_json::Value::Null } else { serde_json::json!(tts_model) }, "voice": voice, "instructions": c.voice_profile.get("instructions")},
        "brand_kit": {"tone": c.niche, "niche": c.niche, "age_range": c.age_range},
        "meta": {"source": "pack", "niche": c.niche, "age_range": c.age_range, "looks": c.looks.keys().cloned().collect::<Vec<_>>(), "pack_note": "This character comes from a character pack in characters/<id>/. Edit character.json to change its bible; the Element row mirrors it."},
    })
}

/// Upsert every character pack as a persona row (source=pack). A pack row is
/// refreshed from the pack; an Element created by hand is never overwritten.
pub fn character_personas(ctx: &troupe_core::Ctx) -> Result<usize> {
    let mut n = 0;
    let dir = pack::packs_root(ctx).join("characters");
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(0) };
    for e in entries.flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        if id.starts_with('_') || id == "your_character_id" || !e.path().join("character.json").is_file() {
            continue;
        }
        let Ok(c) = pack::load_character(ctx, &id) else { continue };
        let existing = ctx.store.get_persona(&id).ok().flatten();
        let is_pack = existing.as_ref().map(|p| p.pointer("/meta/source").and_then(serde_json::Value::as_str) == Some("pack")).unwrap_or(true);
        if existing.is_some() && !is_pack {
            continue;
        }
        let row = pack_as_persona(ctx, &c);
        let _ = ctx.store.upsert_persona(&id, &row);
        n += 1;
    }
    Ok(n)
}

/// One list of characters: Elements (personas) plus every character pack not
/// already present as an Element. Each item carries `kind`: "pack", "element"
/// or "pack+element" and the persona fields the app already reads.
pub fn list_characters(ctx: &troupe_core::Ctx) -> Vec<serde_json::Value> {
    let _ = character_personas(ctx);
    let mut out: Vec<serde_json::Value> = ctx.store.list_personas().unwrap_or_default();
    // Any pack without a persona row yet (e.g. cards listing failed): include raw.
    let dir = pack::packs_root(ctx).join("characters");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if id.starts_with('_') || id == "your_character_id" || !e.path().join("character.json").is_file() {
                continue;
            }
            if out.iter().any(|p| p.get("id").and_then(serde_json::Value::as_str) == Some(id.as_str())) {
                continue;
            }
            if let Ok(c) = pack::load_character(ctx, &id) {
                out.push(pack_as_persona(ctx, &c));
            }
        }
    }
    out
}
