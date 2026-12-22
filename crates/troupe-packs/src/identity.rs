//! Character identity resolution: turn a pack + look id into the prompt and
//! the ordered reference images every generation call carries.
//!
//! Rules (from the design):
//! - positive prompt = face + accessories + look.prompt_fragment + scene.hero +
//!   scene.camera + identity_blocks.texture;
//! - negative prompt = character.negative_prompt;
//! - references = [hero_scene, face_lock, look.image] (max 3) and an optional
//!   expression reference when the beat is a reaction.
//! - hero_scene is always first, face_lock second, and the prompt states what
//!   each reference is for.

use serde_json::{json, Value};

use crate::models::{Character, Look};

/// The instruction that tells the model what each reference is for.
pub const REFERENCE_INSTRUCTION: &str =
    "Use ref 1 for face, hair and setting (including this character's own distinctive features from the face block). Use ref 3 for wardrobe only; ignore its studio background.";

/// Resolve a character + look into identity data. `expression` may name an
/// entry in `references.expressions`; when present the expression reference is
/// appended (the pack is capped at 3 stable references plus the reaction ref).
pub fn build_identity(c: &Character, look_id: &str, expression: Option<&str>) -> Result<Value, String> {
    let look_value = c
        .looks
        .get(look_id)
        .ok_or_else(|| format!("character `{}` has no look `{look_id}` (looks: {})", c.id, c.looks.keys().cloned().collect::<Vec<_>>().join(", ")))?;
    let look: Look = serde_json::from_value(look_value.clone()).map_err(|e| format!("look `{look_id}` is malformed: {e}"))?;
    let block = |key: &str| c.identity_blocks.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let scene = |key: &str| c.scene.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();

    let mut parts: Vec<String> = Vec::new();
    for (label, value) in [
        ("face", block("face")),
        ("accessories", block("accessories")),
        ("look", look.prompt_fragment.trim().to_string()),
        ("scene", scene("hero")),
        ("camera", scene("camera")),
        ("texture", block("texture")),
    ] {
        if value.is_empty() {
            continue;
        }
        // `face` and `accessories` are phrases; end them with a semicolon so the
        // joined prompt stays readable.
        let suffix = if label == "texture" { "." } else { ";" };
        parts.push(format!("{value}{suffix}"));
    }
    let positive = format!("{REFERENCE_INSTRUCTION} {}", parts.join(" ")).trim().to_string();

    let hero = c.references.get("hero_scene").and_then(Value::as_str).map(str::to_string);
    let face = c.references.get("face_lock").and_then(Value::as_str).map(str::to_string);
    let mut refs: Vec<String> = Vec::new();
    if let Some(h) = &hero {
        refs.push(h.clone());
    }
    if let Some(f) = &face {
        refs.push(f.clone());
    }
    refs.push(look.image.clone());
    let mut expression_ref = Value::Null;
    if let Some(expr) = expression {
        match c.references.pointer(&format!("/expressions/{expr}")).and_then(Value::as_str) {
            Some(p) => expression_ref = json!(p),
            // A mistyped expression must not silently drop its reference.
            None => {
                return Err(format!(
                    "character `{}` has no expression reference `{expr}` (expressions: {})",
                    c.id,
                    c.references.pointer("/expressions").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default()
                ));
            }
        }
    }

    let mut data = json!({
        "character_id": c.id,
        "look_id": look_id,
        "positive": positive,
        "negative": c.negative_prompt,
        "references": refs,
        "expression": expression,
        "expression_ref": expression_ref,
        "instruction": REFERENCE_INSTRUCTION,
        "pose_refs": c.references.get("angles").cloned().unwrap_or(Value::Null),
    });
    if let Some(obj) = data.as_object_mut() {
        obj.insert(
            "has_hero_scene".into(),
            json!(hero.is_some()),
        );
        obj.insert("has_face_lock".into(), json!(face.is_some()));
    }
    Ok(data)
}

/// Convert a local reference path to something a provider can fetch. Data
/// URIs are used for local files (URL-encoding not needed; base64 only);
/// http(s) URLs pass through untouched.
pub fn to_reference_url(reference: &str) -> Result<String, String> {
    let r = reference.trim();
    if r.starts_with("http://") || r.starts_with("https://") || r.starts_with("data:") {
        return Ok(r.to_string());
    }
    let path = std::path::Path::new(r);
    if !path.is_file() {
        return Err(format!("reference image `{r}` was not found"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read reference `{r}`: {e}"))?;
    let mime = match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    use base64::Engine as _;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pack() -> Character {
        serde_json::from_value(json!({
            "id": "margo", "display_name": "Margo",
            "identity_blocks": {"face": "late 20s female; warm light-olive skin", "accessories": "small gold hoop earrings", "texture": "natural skin texture"},
            "negative_prompt": "different face",
            "references": {"hero_scene": "refs/hero.png", "face_lock": "refs/face.png", "expressions": {"skeptical": "refs/exp_skeptical.png"}},
            "looks": {"look1_knit": {"image": "refs/look1.png", "prompt_fragment": "ribbed olive-green knit cardigan", "use_for": ["rant"]}},
            "scene": {"hero": "cozy bookshop corner", "camera": "handheld iPhone front camera"}
        })).unwrap()
    }

    #[test]
    fn the_positive_prompt_joins_the_identity_blocks_in_order() {
        let id = build_identity(&pack(), "look1_knit", None).unwrap();
        let pos = id["positive"].as_str().unwrap();
        assert!(pos.starts_with(REFERENCE_INSTRUCTION), "{pos}");
        let face = pos.find("late 20s female").unwrap();
        let acc = pos.find("gold hoop earrings").unwrap();
        let look = pos.find("knit cardigan").unwrap();
        let scene = pos.find("cozy bookshop corner").unwrap();
        assert!(face < acc && acc < look && look < scene, "{pos}");
        assert!(pos.ends_with('.'), "{pos}");
        assert_eq!(id["negative"], "different face");
        assert_eq!(id["references"], json!(["refs/hero.png", "refs/face.png", "refs/look1.png"]));
    }

    #[test]
    fn an_unknown_look_is_an_error() {
        let err = build_identity(&pack(), "nope", None).unwrap_err();
        assert!(err.contains("no look `nope`"), "{err}");
    }

    #[test]
    fn an_expression_reference_is_optional_but_unknown_is_an_error() {
        let id = build_identity(&pack(), "look1_knit", Some("skeptical")).unwrap();
        assert_eq!(id["expression_ref"], "refs/exp_skeptical.png");
        let id = build_identity(&pack(), "look1_knit", None).unwrap();
        assert!(id["expression_ref"].is_null());
        let err = build_identity(&pack(), "look1_knit", Some("unknown")).unwrap_err();
        assert!(err.contains("no expression reference `unknown`"), "{err}");
    }
}
