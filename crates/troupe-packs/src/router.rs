//! The generation router: config-driven, character-agnostic. It receives a
//! beat type, the character pack, the script and the beat, and returns what to
//! render and with which provider/model, without knowing any creator by name.

use std::path::PathBuf;

use serde_json::{json, Value};

use troupe_core::{Ctx, Result};

use crate::models::{Beat, Character, Script};
use crate::pack;

/// Asset name resolution for beats that point at local files.
///
/// - `<character>_still_<expression>` -> that expression reference from the pack
/// - `book_broll_<slug>` -> `assets/books/<slug>.(png|jpg|jpeg|webp|mp4)`
/// - a promo feature's `ui_asset` key -> via `pack::promo_feature`
/// - `<slug>_ui` -> `assets/products/<slug>.(mp4|png|jpg|webp)`
/// - anything that is already a path -> as-is when it exists
pub fn resolve_asset(ctx: &Ctx, character: &Character, script: &Script, name: &str) -> Option<PathBuf> {
    let root = pack::packs_root(ctx);
    let exts = ["mp4", "png", "jpg", "jpeg", "webp", "mov"];
    let try_file = |p: PathBuf| -> Option<PathBuf> {
        if p.is_file() {
            return Some(p);
        }
        for e in exts {
            let mut with = p.clone();
            with.set_extension(e);
            if with.is_file() {
                return Some(with);
            }
        }
        None
    };
    // An explicit path.
    let as_path = pack::asset_path(ctx, name);
    if let Some(found) = try_file(as_path.clone()) {
        return Some(found);
    }
    // `<character>_still_<expression>`: an expression reference in the pack.
    if let Some(rest) = name.strip_prefix(&format!("{}_still_", character.id)) {
        if let Some(p) = character.references.pointer(&format!("/expressions/{rest}")).and_then(Value::as_str) {
            return try_file(pack::ref_path(ctx, &character.id, p));
        }
    }
    // `book_broll_<slug>` -> assets/books/<slug>
    if let Some(slug) = name.strip_prefix("book_broll_") {
        if let Some(found) = try_file(root.join("assets/books").join(slug)) {
            return Some(found);
        }
    }
    // `<feature>_ui` where the promo feature names `ui_asset`; or a promo feature id itself.
    if let Some(feature_id) = name.strip_suffix("_ui") {
        if let Ok(f) = pack::promo_feature(ctx, feature_id) {
            if let Some(p) = f.get("ui_asset").and_then(Value::as_str) {
                if let Some(found) = try_file(pack::asset_path(ctx, p)) {
                    return Some(found);
                }
                // Fall back to a same-slug file under assets/products.
                if let Some(found) = try_file(root.join("assets/products").join(feature_id)) {
                    return Some(found);
                }
            }
        }
    }
    if let Ok(f) = pack::promo_feature(ctx, name) {
        if let Some(p) = f.get("ui_asset").and_then(Value::as_str) {
            if let Some(found) = try_file(pack::asset_path(ctx, p)) {
                return Some(found);
            }
        }
    }
    // Loose assets: assets/products/<name>, assets/books/<name>, assets/<name>, assets/sfx/<name>
    for dir in ["assets/products", "assets/books", "assets", "assets/sfx"] {
        if let Some(found) = try_file(root.join(dir).join(name)) {
            return Some(found);
        }
    }
    let _ = script;
    None
}

/// The character's default duration range, if configured.
pub fn duration_range(character: &Character) -> Option<(f64, f64)> {
    let a = character.generation_defaults.get("duration_range").and_then(Value::as_array)?;
    let lo = a.first().and_then(Value::as_f64)?;
    let hi = a.get(1).and_then(Value::as_f64)?;
    Some((lo, hi))
}

fn beat_seconds(b: &Beat) -> f64 {
    (b.t_end - b.t_start).max(0.0)
}

/// Route one beat: decide the provider, model and expected units/cost.
pub fn route_beat(ctx: &Ctx, character: &Character, script: &Script, beat: &Beat, promo: Option<&Value>) -> Result<Value> {
    let providers = pack::providers(ctx).unwrap_or_else(|_| json!({}));
    let defaults = &character.generation_defaults;
    let seconds = beat_seconds(beat);
    let expr = beat.expression.as_deref();
    let asset = beat.asset.as_deref();

    match beat.kind.as_str() {
        "talking_anchor" => {
            let cfg = providers.get("talking_anchor").cloned().unwrap_or_else(|| json!({}));
            let provider = cfg.get("provider").and_then(Value::as_str).unwrap_or("beatapi").to_string();
            let char_model = defaults.get("video_model").and_then(Value::as_str).unwrap_or("");
            let char_provider = defaults.get("video_provider").and_then(Value::as_str).unwrap_or("");
            // The router is config-driven: the config's model wins; otherwise the
            // character's own model when its provider matches the routed provider;
            // otherwise the studio default for that provider.
            let model = match cfg.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()) {
                Some(m) => m.to_string(),
                None if !char_model.is_empty() && char_provider == provider => char_model.to_string(),
                None if provider == "beatapi" => crate::beatapi::VIDEO_MODEL.to_string(),
                None => ctx.settings.video_model.clone(),
            };
            let max_sec = cfg.get("max_sec").and_then(Value::as_f64).unwrap_or(if provider == "beatapi" { 30.0 } else { 8.0 });
            let cost_per_sec = cfg.get("cost_per_sec").and_then(Value::as_f64).unwrap_or(if provider == "beatapi" { crate::beatapi::VIDEO_RATE_PER_SEC_USD } else { 0.01 });
            let takes = (seconds / max_sec).ceil().max(1.0) as u32;
            let est = cost_per_sec * seconds;
            Ok(json!({
                "type": beat.kind,
                "render": "anchor_video",
                "provider": provider,
                "model": model,
                "seconds": seconds,
                "max_take_sec": max_sec,
                "takes": takes,
                "cost_per_sec": cost_per_sec,
                "estimated_usd": (est * 1e6).round() / 1e6,
                "expression": expr,
                "vo": beat.vo,
                "on_screen": beat.on_screen,
            }))
        }
        "still_push_in" => {
            let cfg = providers.get("still_push_in").cloned().unwrap_or_else(|| json!({}));
            // A local still (an expression reference or a book/product asset) costs nothing.
            let local = asset.and_then(|a| resolve_asset(ctx, character, script, a));
            let is_generated_still = asset.is_none() || asset.map(|a| a.starts_with(&format!("{}_still_", character.id))).unwrap_or(false);
            if let Some(p) = &local {
                if !is_generated_still {
                    return Ok(json!({
                        "type": beat.kind,
                        "render": "local_still",
                        "provider": "local",
                        "asset_path": p.display().to_string(),
                        "seconds": seconds,
                        "estimated_usd": 0.0,
                        "vo": beat.vo,
                        "on_screen": beat.on_screen,
                    }));
                }
            }
            if let Some(p) = local.filter(|_| is_generated_still) {
                // The expression reference already exists: use it, no generation.
                return Ok(json!({
                    "type": beat.kind,
                    "render": "local_still",
                    "provider": "local",
                    "asset_path": p.display().to_string(),
                    "seconds": seconds,
                    "estimated_usd": 0.0,
                    "expression": expr,
                    "vo": beat.vo,
                    "on_screen": beat.on_screen,
                }));
            }
            let provider = cfg.get("provider").and_then(Value::as_str).unwrap_or("openrouter").to_string();
            let char_model = defaults.get("image_model").and_then(Value::as_str).unwrap_or("");
            let char_provider = defaults.get("image_provider").and_then(Value::as_str).unwrap_or("openrouter");
            let model = match cfg.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()) {
                Some(m) => m.to_string(),
                None if !char_model.is_empty() && char_provider == provider => char_model.to_string(),
                None => ctx.settings.image_model.clone(),
            };
            let est = cfg.get("cost_per_img").and_then(Value::as_f64).unwrap_or(0.03);
            Ok(json!({
                "type": beat.kind,
                "render": "generated_still",
                "provider": provider,
                "model": model,
                "seconds": seconds,
                "estimated_usd": est,
                "asset": asset,
                "expression": expr,
                "vo": beat.vo,
                "on_screen": beat.on_screen,
            }))
        }
        "product_broll" => {
            let local = asset.and_then(|a| resolve_asset(ctx, character, script, a));
            let ui_asset = promo.and_then(|p| p.get("ui_asset")).and_then(Value::as_str).map(|p| pack::asset_path(ctx, p)).filter(|p| p.is_file());
            let chosen = local.or(ui_asset);
            match chosen {
                Some(p) => Ok(json!({
                    "type": beat.kind,
                    "render": "local_video_or_still",
                    "provider": "local",
                    "asset_path": p.display().to_string(),
                    "seconds": seconds,
                    "estimated_usd": 0.0,
                    "vo": beat.vo,
                    "on_screen": beat.on_screen,
                })),
                None => Ok(json!({
                    "type": beat.kind,
                    "render": "missing_asset",
                    "provider": "local",
                    "asset": asset,
                    "seconds": seconds,
                    "estimated_usd": 0.0,
                    "problem": format!(
                        "no local asset found for product_broll `{}`; add the file under assets/products/ or the promo feature's ui_asset",
                        asset.unwrap_or("(none)")
                    ),
                    "vo": beat.vo,
                    "on_screen": beat.on_screen,
                })),
            }
        }
        "b_roll" => {
            let local = asset.and_then(|a| resolve_asset(ctx, character, script, a));
            match local {
                Some(p) => Ok(json!({
                    "type": beat.kind,
                    "render": "local_video_or_still",
                    "provider": "local",
                    "asset_path": p.display().to_string(),
                    "seconds": seconds,
                    "estimated_usd": 0.0,
                    "vo": beat.vo,
                    "on_screen": beat.on_screen,
                })),
                None => Ok(json!({
                    "type": beat.kind,
                    "render": "missing_asset",
                    "provider": "local",
                    "asset": asset,
                    "seconds": seconds,
                    "estimated_usd": 0.0,
                    "problem": format!("no local asset found for b_roll `{}`", asset.unwrap_or("(none)")),
                    "vo": beat.vo,
                    "on_screen": beat.on_screen,
                })),
            }
        }
        other => Ok(json!({
            "type": other,
            "render": "unknown",
            "provider": "none",
            "problem": format!("unknown beat type `{other}`"),
            "seconds": seconds,
            "estimated_usd": 0.0,
        })),
    }
}

/// Whether a string looks like a real TTS provider voice id (Kokoro voices
/// like `af_bella`, OpenAI-style names like `alloy`/`sarah`, or a long
/// alphanumeric ElevenLabs id) rather than a pack-local label like `margo_v1`.
pub fn is_provider_voice(v: &str) -> bool {
    troupe_media::models::is_provider_voice(v)
}

/// Route the speech calls: one TTS call per beat that has a `vo` line.
pub fn route_tts(ctx: &Ctx, character: &Character, beat: &Beat) -> Result<Value> {
    let providers = pack::providers(ctx).unwrap_or_else(|_| json!({}));
    let cfg = providers.get("tts").cloned().unwrap_or_else(|| json!({}));
    let text = beat.vo.clone().unwrap_or_default();
    let chars = text.chars().count() as f64;
    let per_k = cfg.get("cost_per_1k_chars").and_then(Value::as_f64).unwrap_or(0.015);
    let char_model = character.generation_defaults.get("tts_model").and_then(Value::as_str).unwrap_or("");
    let model = cfg
        .get("model")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .or_else(|| (!char_model.is_empty()).then_some(char_model))
        .or_else(|| Some(ctx.settings.speech_model.as_str()))
        .unwrap_or("")
        .to_string();
    let pack_voice = character
        .voice_profile
        .get("voice_id")
        .and_then(Value::as_str)
        .or_else(|| character.voice_profile.get("voice").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();
    // Pack voice_ids ("margo_v1", "dev_v1") are pack-local labels, not
    // provider voices: sending them verbatim makes TTS fail and the beat go
    // silent. Only values that look like real provider voice ids pass
    // through; everything else falls back to the configured speech voice.
    let voice = if is_provider_voice(&pack_voice) {
        pack_voice
    } else {
        ctx.settings.speech_voice.clone()
    };
    Ok(json!({
        "provider": cfg.get("provider").and_then(Value::as_str).unwrap_or("openrouter_tts"),
        "model": model,
        "voice": voice,
        "instructions": character.voice_profile.get("instructions").and_then(Value::as_str),
        "chars": chars as u64,
        "estimated_usd": ((chars / 1000.0) * per_k * 1e6).round() / 1e6,
        "empty": text.trim().is_empty(),
    }))
}

/// A complete render plan for a script: per-beat routes, TTS routes and totals.
pub fn plan_script(ctx: &Ctx, character: &Character, script: &Script) -> Result<Value> {
    let promo = script.promo_feature.as_deref().and_then(|id| pack::promo_feature(ctx, id).ok());
    let mut beats = Vec::new();
    let mut total_est = 0.0_f64;
    let mut tts_est = 0.0_f64;
    for b in &script.beats {
        let mut route = route_beat(ctx, character, script, b, promo.as_ref())?;
        let tts = route_tts(ctx, character, b)?;
        route["tts"] = tts.clone();
        total_est += route.get("estimated_usd").and_then(Value::as_f64).unwrap_or(0.0);
        if !tts["empty"].as_bool().unwrap_or(true) {
            tts_est += tts["estimated_usd"].as_f64().unwrap_or(0.0);
        }
        beats.push(route);
    }
    Ok(json!({
        "script": script.id,
        "character": character.id,
        "look": script.look_id,
        "beats": beats,
        "estimated": {
            "visuals_usd": (total_est * 1e6).round() / 1e6,
            "tts_usd": (tts_est * 1e6).round() / 1e6,
            "total_usd": ((total_est + tts_est) * 1e6).round() / 1e6,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use troupe_core::{Actor, Paths, Settings, Store, Surface};

    fn ctx_in(dir: &std::path::Path) -> Ctx {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let paths = Arc::new(Paths::rooted(dir));
        let settings = Arc::new(Settings::default());
        Ctx::new(store, paths, settings, Actor::human(Surface::Cli), Surface::Cli)
    }

    fn margo() -> Character {
        serde_json::from_str(pack::builtin("characters/margo/character.json").unwrap()).unwrap()
    }

    fn script_for(dir: &std::path::Path) -> Script {
        let v = serde_json::from_str::<Value>(pack::builtin("content/margo/happy_place_01.json").unwrap()).unwrap();
        let _ = dir;
        crate::models::parse_script(&v).unwrap()
    }

    #[test]
    fn a_talking_anchor_routes_to_a_video_model_with_an_estimate() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path());
        let s = script_for(dir.path());
        let c = margo();
        let r = route_beat(&ctx, &c, &s, &s.beats[0], None).unwrap();
        assert_eq!(r["render"], "anchor_video");
        // BeatAPI is the default talking-anchor provider when no config overrides it.
        assert_eq!(r["provider"], "beatapi");
        assert_eq!(r["model"], crate::beatapi::VIDEO_MODEL);
        assert!(r["seconds"].as_f64().unwrap() == 4.0);
        assert!(r["estimated_usd"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn a_generated_still_routes_to_the_image_model() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path());
        let s = script_for(dir.path());
        let c = margo();
        // beat 2 has a book asset that does not exist locally -> generated still? No: it has an asset name that does not resolve -> generated still.
        let r = route_beat(&ctx, &c, &s, &s.beats[1], None).unwrap();
        assert_eq!(r["provider"], "openrouter");
        assert_eq!(r["model"], "bytedance-seed/seedream-4.5");
        assert!(r["estimated_usd"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn a_local_asset_route_costs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // Seed the builtins so the packs root resolves to this temp home without
        // touching the process-wide TROUPE_PACKS_DIR variable (tests run in parallel).
        pack::seed_builtins(root).unwrap();
        std::fs::create_dir_all(root.join("assets/products")).unwrap();
        std::fs::write(root.join("assets/products/kindlebox_spoiler_lock.mp4"), b"x").unwrap();
        let ctx = ctx_in(root);
        let s = script_for(root);
        let c = margo();
        let promo = pack::promo_feature(&ctx, "spoiler_position_lock").unwrap();
        let r = route_beat(&ctx, &c, &s, &s.beats[3], Some(&promo)).unwrap();
        assert_eq!(r["render"], "local_video_or_still");
        assert_eq!(r["provider"], "local");
        assert_eq!(r["estimated_usd"].as_f64().unwrap(), 0.0);
    }

    #[test]
    fn a_missing_product_asset_is_reported_not_guessed() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path());
        let s = script_for(dir.path());
        let c = margo();
        let r = route_beat(&ctx, &c, &s, &s.beats[3], None).unwrap();
        assert_eq!(r["render"], "missing_asset");
        assert!(r["problem"].as_str().unwrap().contains("assets/products"));
    }

    #[test]
    fn tts_carries_the_characters_voice_profile() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_in(dir.path());
        let c = margo();
        let s = script_for(dir.path());
        let t = route_tts(&ctx, &c, &s.beats[0]).unwrap();
        // A pack-local label is not a provider voice: fall back to settings.
        assert_eq!(t["voice"], ctx.settings.speech_voice);
        assert!(is_provider_voice("af_bella") && !is_provider_voice("margo_v1") && !is_provider_voice(""));
        assert!(t["chars"].as_u64().unwrap() > 0);
        assert!(t["instructions"].as_str().unwrap().contains("Fast"));
    }
}
