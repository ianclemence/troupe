//! studio.hooks: the Hook Multiplier - one reel, several opening hooks.
//!
//! Takes a persona and a product/brief, writes N hook options (or uses the
//! hooks the caller supplied), and produces one variant per hook. Each variant
//! is a full run with its own script, visual, voiceover and caption, plus a
//! simple hook score so the best variants can be picked.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Actor, Approval, Ctx, Effect, InvokeRequest, Outcome, Plan, Registry, Result, Surface, Tier, TroupeError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HooksArgs {
    /// The persona to cast.
    pub persona: String,
    /// The product or topic.
    pub product: String,
    /// The angle or job in the user's words.
    pub brief: String,
    /// Explicit hook lines. When omitted, `count` hooks are written by the model.
    pub hooks: Option<Vec<String>>,
    /// How many hooks to write when `hooks` is omitted (default 3).
    pub count: Option<u32>,
    /// Platform: `tiktok`, `reels`, `shorts`.
    pub platform: Option<String>,
    /// Target length in seconds.
    pub seconds: Option<i64>,
    /// `video` or `image` mode for the visual.
    pub mode: Option<String>,
    /// Text model for the hooks/script.
    pub text_model: Option<String>,
    /// Video model override.
    pub video_model: Option<String>,
}

/// One variant produced for a hook.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Variant {
    pub hook: String,
    pub score: f64,
    pub run_id: String,
    pub script: Value,
    pub visual: Value,
    pub voiceover: Value,
    pub caption: Value,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<HooksArgs>("studio.hooks", "Produce hook variants (Hook Multiplier)")
        .description("Generates N complete variants of one reel that differ only in the opening hook. Either pass explicit `hooks` or pass `count` and the model writes them. Each variant is its own run with script, visual, voiceover and caption, ranked by a simple hook score. Spends credits per variant.")
        .group("studio")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .agent_safe()
        .handlers(plan_hooks, apply_hooks)?;
    Ok(())
}

fn plan_hooks(ctx: &Ctx, a: &HooksArgs) -> Result<Plan> {
    if ctx.store.get_persona(&a.persona)?.is_none() {
        return Err(TroupeError::not_found(format!("no persona `{}`", a.persona)));
    }
    let n = a.hooks.as_ref().map(|h| h.len()).unwrap_or(a.count.unwrap_or(3) as usize).max(1);
    Ok(Plan::new(format!("Produce {n} hook variant(s) for `{}`", a.persona))
        .step("Write (or use) the hook lines")
        .step(format!("Run a full reel for each hook across {n} variant(s)"))
        .step("Rank the variants by hook score and return them")
        .estimated(0.6 * n as f64))
}

fn apply_hooks(ctx: &Ctx, a: &HooksArgs) -> Result<Outcome> {
    let persona = ctx
        .store
        .get_persona(&a.persona)?
        .ok_or_else(|| TroupeError::not_found(format!("no persona `{}`", a.persona)))?;

    let mut inner = Registry::new();
    troupe_media::register(&mut inner)?;
    crate::studio::register(&mut inner)?;

    let hooks: Vec<String> = match &a.hooks {
        Some(h) if !h.is_empty() => h.clone(),
        _ => {
            let text_model = a.text_model.clone().unwrap_or_else(|| ctx.settings.text_model.clone());
            let count = a.count.unwrap_or(3).clamp(1, 10);
            let tone = persona.pointer("/brand_kit/tone").and_then(Value::as_str).unwrap_or("warm, casual");
            let prompt = format!(
                "Write {count} different opening hook lines (6-14 words each) for a short-form {platform} video about {product}. \
                 Each hook must take a different angle: problem, curiosity, social proof, contrarian. \
                 Voice: {tone}. Return strict JSON: {{\"hooks\": [\"...\"]}}.",
                platform = a.platform.clone().unwrap_or_else(|| "tiktok".into()),
                product = a.product,
            );
            let raw = inner.dispatch(
                &Ctx { store: ctx.store.clone(), paths: ctx.paths.clone(), settings: ctx.settings.clone(), actor: Actor::agent("studio"), surface: Surface::Agent, run_id: None, dry_run: false, approval_granted: ctx.approval_granted, http: ctx.http.clone() },
                &InvokeRequest::new("media.text").args(json!({"prompt": prompt, "model": text_model})),
                Approval::Granted,
            )?;
            let text = raw.outcome.and_then(|o| o.data.get("text").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
            extract_json(&text)
                .and_then(|v| v.get("hooks").and_then(Value::as_array).cloned())
                .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_else(|| vec![a.product.clone()])
        }
    };

    let mut variants: Vec<Variant> = Vec::new();
    for hook in hooks.into_iter().take(10) {
        let raw = inner.dispatch(
            &Ctx { store: ctx.store.clone(), paths: ctx.paths.clone(), settings: ctx.settings.clone(), actor: Actor::agent("studio"), surface: Surface::Agent, run_id: None, dry_run: false, approval_granted: ctx.approval_granted, http: ctx.http.clone() },
            &InvokeRequest::new("studio.reel").args(json!({
                "persona": a.persona,
                "product": a.product,
                "brief": format!("{} Hook: {}", a.brief, hook),
                "platform": a.platform,
                "seconds": a.seconds,
                "mode": a.mode,
                "text_model": a.text_model,
                "video_model": a.video_model,
            })),
            Approval::Granted,
        )?;
        let data = raw.outcome.map(|o| o.data).unwrap_or(Value::Null);
        variants.push(Variant {
            score: hook_score(&hook),
            hook,
            run_id: data.get("run_id").and_then(Value::as_str).unwrap_or("").to_string(),
            script: data.get("script").cloned().unwrap_or(Value::Null),
            visual: data.get("visual").cloned().unwrap_or(Value::Null),
            voiceover: data.get("voiceover").cloned().unwrap_or(Value::Null),
            caption: data.get("caption").cloned().unwrap_or(Value::Null),
        });
    }

    variants.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    Ok(Outcome::with_data(
        format!("{} hook variant(s)", variants.len()),
        json!({
            "persona": a.persona,
            "product": a.product,
            "variants": variants,
            "next_step": "Pick a variant's run_id and call render.reel, then studio.publish (a human approves publishing).",
        }),
    ))
}

/// A small heuristic hook score (0-1), not a promise of virality: rewards
/// questions, numbers, a strong opener and brevity.
pub fn hook_score(hook: &str) -> f64 {
    let text = hook.trim();
    if text.is_empty() {
        return 0.0;
    }
    let lower = text.to_lowercase();
    let mut score: f64 = 0.3;
    let words = text.split_whitespace().count();
    if lower.contains('?') {
        score += 0.15;
    }
    if text.chars().any(|c| c.is_ascii_digit()) {
        score += 0.15;
    }
    if lower.starts_with("pov") || lower.starts_with("you ") || lower.starts_with("i ") || lower.starts_with("the ") {
        score += 0.1;
    }
    if (6..=14).contains(&words) {
        score += 0.15;
    } else if words > 20 {
        score -= 0.2;
    }
    if text.len() <= 90 {
        score += 0.1;
    }
    score.clamp(0.0, 1.0)
}

fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_score_prefers_questions_and_numbers() {
        let weak = hook_score("this is a product");
        let strong = hook_score("Why do 9 out of 10 mugs crack?");
        assert!(strong > weak, "{strong} should beat {weak}");
        assert!(hook_score("") == 0.0);
        assert!(hook_score("POV: you found your new favorite serum") > 0.5);
    }
}
