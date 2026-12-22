//! Data contracts for the character-agnostic mini studio.
//!
//! A character is a folder + `character.json` + a reference pack. A clip is a
//! script (`script.json`) that names a character, a look, a hook format and a
//! promo feature by id. Nothing here mentions a specific creator: Margo is
//! just the first pack in `characters/margo/`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use troupe_core::{Result, TroupeError};

/// A wardrobe look: a reference image, the prompt fragment describing it and
/// the beat types it is meant for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Look {
    pub image: String,
    pub prompt_fragment: String,
    #[serde(default)]
    pub use_for: Vec<String>,
}

/// `character.json` — one per creator pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub niche: Option<String>,
    #[serde(default)]
    pub age_range: Option<String>,
    #[serde(default)]
    pub voice_profile: Value,
    #[serde(default)]
    pub identity_blocks: Value,
    #[serde(default)]
    pub negative_prompt: String,
    #[serde(default)]
    pub references: Value,
    #[serde(default)]
    pub looks: serde_json::Map<String, Value>,
    #[serde(default)]
    pub scene: Value,
    #[serde(default)]
    pub generation_defaults: Value,
}

/// One beat of a clip: a span on the timeline, a visual type, the spoken line
/// and the on-screen text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Beat {
    pub t_start: f64,
    pub t_end: f64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub vo: Option<String>,
    #[serde(default)]
    pub on_screen: Option<String>,
    #[serde(default)]
    pub asset: Option<String>,
    /// Free-form extras (e.g. `prompt`, `zoom`, `speed`).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// `script.json` — one per clip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script {
    pub id: String,
    pub character_id: String,
    pub look_id: String,
    #[serde(default)]
    pub hook_format: Option<String>,
    #[serde(default)]
    pub target_duration: Option<f64>,
    #[serde(default)]
    pub promo_feature: Option<String>,
    #[serde(default)]
    pub promo_window: Option<Vec<f64>>,
    #[serde(default)]
    pub beats: Vec<Beat>,
    /// Free-form extras (`title`, `notes`, ...).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// The beat types the router knows how to render.
pub const BEAT_TYPES: &[&str] = &["talking_anchor", "still_push_in", "product_broll", "b_roll"];

/// Parse and structurally validate a character pack.
pub fn validate_character(v: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let c: Character = match serde_json::from_value(v.clone()) {
        Ok(c) => c,
        Err(e) => {
            errors.push(format!("character.json does not match the schema: {e}"));
            return errors;
        }
    };
    let non_empty = |s: &Option<String>| s.as_deref().map(|x| !x.trim().is_empty()).unwrap_or(false);
    if c.id.trim().is_empty() {
        errors.push("`id` is empty".into());
    }
    if c.display_name.trim().is_empty() {
        errors.push("`display_name` is empty".into());
    }
    if !non_empty(&c.identity_blocks.get("face").and_then(Value::as_str).map(str::to_string)) {
        errors.push("`identity_blocks.face` is required: it is the identity lock".into());
    }
    if c.negative_prompt.trim().is_empty() {
        errors.push("`negative_prompt` is empty; drift protection needs one".into());
    }
    for key in ["hero_scene", "face_lock"] {
        match c.references.get(key).and_then(Value::as_str) {
            Some(p) if !p.trim().is_empty() => {}
            _ => errors.push(format!("`references.{key}` is required")),
        }
    }
    if !c.references.get("hero_scene").and_then(Value::as_str).map(|s| s.trim().is_empty()).unwrap_or(true)
        && c.references.get("face_lock").and_then(Value::as_str) == c.references.get("hero_scene").and_then(Value::as_str)
    {
        errors.push("`references.hero_scene` and `references.face_lock` must be different images (hero may not be used as the face crop)".into());
    }
    if c.looks.is_empty() {
        errors.push("`looks` is empty: at least one look is required".into());
    }
    for (id, look) in &c.looks {
        match serde_json::from_value::<Look>(look.clone()) {
            Ok(l) => {
                if l.image.trim().is_empty() {
                    errors.push(format!("look `{id}` has no `image`"));
                }
                if l.prompt_fragment.trim().is_empty() {
                    errors.push(format!("look `{id}` has no `prompt_fragment`"));
                }
            }
            Err(e) => errors.push(format!("look `{id}` is malformed: {e}")),
        }
    }
    if c.scene.get("hero").and_then(Value::as_str).map(|s| s.trim().is_empty()).unwrap_or(true) {
        errors.push("`scene.hero` is required".into());
    }
    if c.generation_defaults.get("aspect_ratio").and_then(Value::as_str).is_none() {
        errors.push("`generation_defaults.aspect_ratio` is required (e.g. 9:16)".into());
    }
    errors
}

/// Parse and structurally validate a clip script. Validation is about the
/// timeline and the contract with the pack; it does not generate anything.
pub fn validate_script(v: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let s: Script = match serde_json::from_value(v.clone()) {
        Ok(s) => s,
        Err(e) => {
            errors.push(format!("script does not match the schema: {e}"));
            return errors;
        }
    };
    if s.id.trim().is_empty() {
        errors.push("`id` is empty".into());
    }
    if s.character_id.trim().is_empty() {
        errors.push("`character_id` is empty".into());
    }
    if s.look_id.trim().is_empty() {
        errors.push("`look_id` is empty".into());
    }
    if s.beats.is_empty() {
        errors.push("`beats` is empty: a clip needs at least one beat".into());
    }
    let mut prev_end = 0.0_f64;
    for (i, b) in s.beats.iter().enumerate() {
        let n = i + 1;
        if !BEAT_TYPES.contains(&b.kind.as_str()) {
            errors.push(format!("beat {n}: unknown type `{}` (known: {})", b.kind, BEAT_TYPES.join(", ")));
        }
        if !(b.t_start.is_finite() && b.t_end.is_finite()) {
            errors.push(format!("beat {n}: timestamps must be finite numbers"));
            continue;
        }
        if b.t_start < 0.0 {
            errors.push(format!("beat {n}: `t_start` is negative ({})", b.t_start));
        }
        if b.t_end <= b.t_start {
            errors.push(format!("beat {n}: `t_end` ({}) must be greater than `t_start` ({})", b.t_end, b.t_start));
        }
        if i > 0 && (b.t_start - prev_end).abs() > 1e-6 {
            errors.push(format!(
                "beat {n}: it starts at {} but the previous beat ended at {}; the timeline must be contiguous",
                b.t_start, prev_end
            ));
        }
        if i == 0 && b.t_start.abs() > 1e-6 {
            errors.push(format!("beat 1: must start at 0, not {}", b.t_start));
        }
        if b.vo.as_deref().map(|x| x.trim().is_empty()).unwrap_or(true)
            && b.on_screen.as_deref().map(|x| x.trim().is_empty()).unwrap_or(true)
            && b.asset.is_none()
            && b.kind != "talking_anchor"
        {
            errors.push(format!("beat {n}: has no `vo`, no `on_screen` and no `asset`"));
        }
        if b.kind == "talking_anchor" && b.vo.as_deref().map(|x| x.trim().is_empty()).unwrap_or(true) {
            errors.push(format!("beat {n}: a talking_anchor needs a `vo` line"));
        }
        if b.kind == "talking_anchor" {
            let dur = b.t_end - b.t_start;
            if dur > 12.0 {
                errors.push(format!("beat {n}: talking_anchor runs {dur:.1}s; anchor clips above 12s are not supported by a single lip-sync take"));
            }
        }
        prev_end = b.t_end;
    }
    if let Some(window) = &s.promo_window {
        if window.len() != 2 {
            errors.push("`promo_window` must be [start, end]".into());
        } else if window[0] >= window[1] {
            errors.push(format!("`promo_window` start ({}) must be before end ({})", window[0], window[1]));
        } else if s.beats.last().map(|b| b.t_end).unwrap_or(0.0) + 1e-6 < window[1] {
            errors.push(format!(
                "`promo_window` end ({}) is beyond the clip end ({})",
                window[1],
                s.beats.last().map(|b| b.t_end).unwrap_or(0.0)
            ));
        }
    }
    errors
}

/// A structural description of what the clip promises, used in QA reports.
pub fn script_summary(s: &Script) -> Value {
    json!({
        "id": s.id,
        "character_id": s.character_id,
        "look_id": s.look_id,
        "hook_format": s.hook_format,
        "target_duration": s.target_duration,
        "promo_feature": s.promo_feature,
        "promo_window": s.promo_window,
        "beats": s.beats.len(),
        "duration": s.beats.last().map(|b| b.t_end).unwrap_or(0.0),
    })
}

/// Read a JSON file with a useful error that names the path.
pub fn read_json(path: &std::path::Path) -> Result<Value> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| TroupeError::not_found(format!("cannot read {}: {e}", path.display())))?;
    serde_json::from_str(&text)
        .map_err(|e| TroupeError::invalid(format!("{} is not valid JSON: {e}", path.display())))
}

/// Parse a script from a JSON value into the typed struct.
pub fn parse_script(v: &Value) -> Result<Script> {
    serde_json::from_value(v.clone()).map_err(|e| TroupeError::invalid(format!("invalid script: {e}")))
}

/// Parse a character pack from a JSON value into the typed struct.
pub fn parse_character(v: &Value) -> Result<Character> {
    serde_json::from_value(v.clone()).map_err(|e| TroupeError::invalid(format!("invalid character pack: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good_script() -> Value {
        json!({
            "id": "margo_happy_place_01",
            "character_id": "margo",
            "look_id": "look1_knit",
            "hook_format": "defence",
            "target_duration": 31,
            "promo_feature": "spoiler_position_lock",
            "promo_window": [24, 31],
            "beats": [
                {"t_start": 0, "t_end": 4, "type": "talking_anchor", "expression": "dead_serious", "vo": "People hate Happy Place and I need you to hear me out.", "on_screen": "People hate Happy Place. Hear me out."},
                {"t_start": 4, "t_end": 14, "type": "still_push_in", "asset": "book_broll_happy_place", "vo": "It's not a cute second-chance romance.", "on_screen": "College friends -> real life"},
                {"t_start": 14, "t_end": 24, "type": "still_push_in", "asset": "margo_still_skeptical", "vo": "Right book, right time.", "on_screen": "Right book, right time"},
                {"t_start": 24, "t_end": 31, "type": "product_broll", "asset": "kindlebox_spoiler_lock_ui", "vo": "Link in bio.", "on_screen": "6 stars. Spoilers stay locked."}
            ]
        })
    }

    #[test]
    fn a_complete_script_validates() {
        assert!(validate_script(&good_script()).is_empty(), "{:?}", validate_script(&good_script()));
    }

    #[test]
    fn a_timeline_gap_is_reported() {
        let mut s = good_script();
        s["beats"][2]["t_start"] = json!(15);
        let errs = validate_script(&s);
        assert!(errs.iter().any(|e| e.contains("contiguous")), "{errs:?}");
    }

    #[test]
    fn an_unknown_beat_type_is_reported() {
        let mut s = good_script();
        s["beats"][1]["type"] = json!("interpretive_dance");
        let errs = validate_script(&s);
        assert!(errs.iter().any(|e| e.contains("unknown type")), "{errs:?}");
    }

    #[test]
    fn a_promo_window_beyond_the_clip_is_reported() {
        let mut s = good_script();
        s["promo_window"] = json!([24, 40]);
        let errs = validate_script(&s);
        assert!(errs.iter().any(|e| e.contains("promo_window")), "{errs:?}");
    }

    #[test]
    fn a_character_pack_helper_checks_required_blocks() {
        let v = json!({"id": "x", "display_name": "X"});
        let errs = validate_character(&v);
        assert!(errs.iter().any(|e| e.contains("identity_blocks.face")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("references.hero_scene")), "{errs:?}");
    }
}
